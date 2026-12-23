use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use super::*;
use crate::flex::tests::Seeded;
use crate::flex::{
    self, Align, BoxSizing, Constraints, EdgeLengths, FlexDirection, FlexWrap, Length,
    MeasureRequest,
};
use crate::retained::test_documents::{insert, sized};
use crate::retained::{Measurer, Mutation, NodeRef, RetainedError, StylePatch, Text, WaysUp, fields};
use crate::test_alloc::allocations;
use crate::text::{Font, FontMetrics, TextStyle};

/// The text tests' font: 16 px, letters 8, digits 7, space 4; ascent 12, descent -4, line gap 2 (lines of 18).
fn font() -> Arc<Font> {
    static FONT: OnceLock<Arc<Font>> = OnceLock::new();
    Arc::clone(FONT.get_or_init(|| {
        let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0)];
        glyphs.extend(('0'..='9').map(|digit| (digit as u32, 7.0)));
        glyphs.extend(('a'..='z').map(|letter| (letter as u32, 8.0)));
        // Hebrew letters, for the bidi tests.
        glyphs.extend(('א'..='ת').map(|letter| (letter as u32, 8.0)));
        glyphs.sort_unstable_by_key(|&(codepoint, _)| codepoint);
        let metrics = FontMetrics {
            x_height: 0.0, cap_height: 0.0,
            pixel_size: 16.0,
            ascent: 12.0,
            descent: -4.0,
            line_gap: 2.0,
            missing_advance: 0.0,
        };
        Arc::new(Font::new(metrics, &glyphs).unwrap())
    }))
}

const SET: TextStyle = TextStyle {
    orientation: crate::text::TextOrientation::Mixed,
    combine_upright: false,
    autospace: false,
    hollow: false,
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
    align_last: crate::text::TextAlignLast::Auto,
    justify: crate::text::TextJustify::Auto,
};

const INK: u32 = 0x0000_00ff;

fn edges(value: f64) -> Edges {
    Edges {
        left: value,
        top: value,
        right: value,
        bottom: value,
    }
}

fn corners(value: f64) -> Corners {
    Corners {
        top_left: value,
        top_right: value,
        bottom_right: value,
        bottom_left: value,
    }
}

fn padding(value: Length) -> EdgeLengths {
    EdgeLengths {
        left: value,
        top: value,
        right: value,
        bottom: value,
    }
}

/// A text leaf whose string is appended to the batch's `text`.
fn text_leaf(style: Style, font: u32, text: &mut String, string: &str) -> Style {
    let start = text.len() as u32;
    text.push_str(string);
    Style {
        text: Some(Text {
            font,
            style: SET,
            start,
            length: string.len() as u32,
        }),
        text_rgba: INK,
        ..style
    }
}

fn patch(target: NodeId, fields: u32, style: Style) -> Mutation {
    Mutation::Patch {
        target: NodeRef::Existing(target),
        fields: StylePatch {
            fields,
            semantics: 0,
            extras: 0,
            style,
        },
    }
}

/// Host content: a fixed size by key, whatever the request.
fn host_size(key: u64, _request: MeasureRequest) -> flex::Size {
    flex::Size {
        width: 8.0 + (key % 40) as f64,
        height: 6.0 + (key % 16) as f64,
    }
}

struct Host;

impl Measurer for Host {
    fn measure(&mut self, _node: NodeId, key: u64, request: MeasureRequest) -> Option<flex::Size> {
        Some(host_size(key, request))
    }
}

fn document() -> (UiDocument, u32) {
    let mut document = UiDocument::new().unwrap();
    document.verify_measurer = Some(host_size);
    let font = document.add_font(font()).unwrap();
    (document, font)
}

fn apply(document: &mut UiDocument, operations: &[Mutation], text: &str) -> Vec<NodeId> {
    let revision = document.document_revision();
    document
        .apply_batch_text(revision, operations, text, Some(&mut Host))
        .unwrap()
        .inserted_ids
        .into_iter()
        .flatten()
        .collect()
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> PaintRect {
    PaintRect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn backgrounds_borders_and_clips_come_in_tree_order() {
    let (mut document, _) = document();
    let mut root = sized(100.0, 80.0);
    root.rgba = 0x1020_30ff;
    root.border_rgba = 0x0000_00ff;
    root.radii = corners(10.0);
    root.layout.border = edges(2.0);
    root.layout.padding = padding(Length::Points(3.0));
    root.layout.overflow = Overflow::Hidden;
    let mut red = sized(40.0, 20.0);
    red.rgba = 0xff00_00ff;
    // Invisible background (alpha 0), a visible border.
    let mut green = sized(40.0, 20.0);
    green.rgba = 0xffff_ff00;
    green.layout.border = edges(1.0);
    green.border_rgba = 0x00ff_00ff;
    // Neither background nor border is visible: no command at all.
    let mut blank = sized(10.0, 10.0);
    blank.layout.border = edges(1.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), red),
            insert(Some(0), green),
            insert(Some(0), blank),
        ],
        "",
    );
    let list = document.display_list();
    assert_eq!(
        list.commands,
        vec![
            PaintCommand::Fill {
                node: ids[0],
                rect: rect(0.0, 0.0, 100.0, 80.0),
                radii: Radii::circular(corners(10.0)),
                rgba: 0x1020_30ff,
            },
            PaintCommand::Border {
                node: ids[0],
                rect: rect(0.0, 0.0, 100.0, 80.0),
                radii: Radii::circular(corners(10.0)),
                widths: edges(2.0),
                rgba: 0x0000_00ff,
            },
            PaintCommand::PushClip {
                node: ids[0],
                rect: rect(2.0, 2.0, 96.0, 76.0),
                radii: Radii::circular(corners(8.0)),
            },
            PaintCommand::Fill {
                node: ids[1],
                rect: rect(5.0, 5.0, 40.0, 20.0),
                radii: Radii::default(),
                rgba: 0xff00_00ff,
            },
            PaintCommand::Border {
                node: ids[2],
                rect: rect(45.0, 5.0, 40.0, 20.0),
                radii: Radii::default(),
                widths: edges(1.0),
                rgba: 0x00ff_00ff,
            },
            PaintCommand::PopClip { node: ids[0] },
        ]
    );
    assert!(list.glyphs.is_empty());
    let counts = document.paint(&mut DisplayList::default());
    assert_eq!(
        counts,
        PaintCounts {
            commands: 6,
            glyphs: 0,
            clip_depth: 1,
            over_budget: false,
        }
    );
}

/// CSS Backgrounds 3 §5.5 and §5.2 on elliptical corners (document ABI 45): the horizontal radii along the top and the
/// bottom, the vertical ones along the left and the right, all scaled by the tightest side; a padding box's radii lose
/// their own side's border on each axis (a corner left with 0 on one is square).
#[test]
fn overlapping_radii_scale_down_together() {
    let area = rect(0.0, 0.0, 60.0, 40.0);
    let round = |radius: f64| Radii::circular(corners(radius));
    // Every side holds 100 of radius: the tightest side (40 / 100) scales all four.
    assert_eq!(clamped(round(50.0), area), round(20.0));
    let uneven = Corners {
        top_left: 30.0,
        top_right: 10.0,
        bottom_right: 0.0,
        bottom_left: 0.0,
    };
    assert_eq!(
        clamped(Radii::circular(uneven), rect(0.0, 0.0, 20.0, 100.0)),
        Radii::circular(Corners {
            top_left: 15.0,
            top_right: 5.0,
            bottom_right: 0.0,
            bottom_left: 0.0,
        })
    );
    // Radii that fit are kept; an empty box takes none.
    assert_eq!(clamped(round(5.0), area), round(5.0));
    assert_eq!(clamped(round(5.0), rect(0.0, 0.0, 0.0, 10.0)), round(0.0));
    // Elliptical top corners 40 wide and 10 high: the top's 80 in 60 scales both axes by 0.75.
    let top = |x: f64, y: f64| Radii {
        x: Corners { top_left: x, top_right: x, ..Corners::default() },
        y: Corners { top_left: y, top_right: y, ..Corners::default() },
    };
    assert_eq!(clamped(top(40.0, 10.0), area), top(30.0, 7.5));
    // Inner radii: each axis less its own side's border.
    let border = Edges {
        left: 1.0,
        top: 4.0,
        right: 0.0,
        bottom: 9.0,
    };
    assert_eq!(
        inner(round(6.0), border),
        Radii {
            x: Corners { top_left: 5.0, top_right: 6.0, bottom_right: 6.0, bottom_left: 5.0 },
            y: Corners { top_left: 2.0, top_right: 2.0, bottom_right: 0.0, bottom_left: 0.0 },
        }
    );
    // The vertical radii of the left side alone past the height (the right side's fit): scaled by the left's 40 / 80
    // (the audit of document ABI 45, M31: the tests' radii were the same left and right).
    let left = Radii {
        x: Corners { top_left: 10.0, bottom_left: 10.0, ..Corners::default() },
        y: Corners { top_left: 50.0, bottom_left: 30.0, ..Corners::default() },
    };
    let scaled = clamped(left, area);
    assert_eq!((scaled.y.top_left, scaled.y.bottom_left, scaled.x.top_left), (25.0, 15.0, 5.0));
    // And the right side's alone.
    let right = Radii {
        x: Corners { top_right: 10.0, bottom_right: 10.0, ..Corners::default() },
        y: Corners { top_right: 50.0, bottom_right: 30.0, ..Corners::default() },
    };
    assert_eq!(clamped(right, area).y.top_right, 25.0);
    // A flipped axis scales radii by its size: never negative (F4).
    let flipped = Map { sx: -1.0, sy: 2.0, ..Map::IDENTITY }.corners(Radii { x: corners(3.0), y: corners(4.0) });
    assert_eq!(flipped, Radii { x: corners(3.0), y: corners(8.0) });
    // The vertical axis flipped (`scale(2, -1)`): the vertical radii by its size too.
    let upside_down = Map { sx: 2.0, sy: -1.0, ..Map::IDENTITY }.corners(Radii { x: corners(3.0), y: corners(4.0) });
    assert_eq!(upside_down, Radii { x: corners(6.0), y: corners(4.0) });
    // A side border wider than the top one takes nothing from the vertical radii (it did when each radius lost the
    // wider of its two borders).
    let wide_sides = Edges { left: 5.0, top: 1.0, right: 5.0, bottom: 1.0 };
    assert_eq!(inner(round(6.0), wide_sides), Radii { x: corners(1.0), y: corners(5.0) });
}

/// Document ABI 45: a style's `radii_y` makes its corners elliptical in the display list (its fill, its border, and
/// its clip less the border on each axis), a 0 there taking the horizontal radius; overlapping radii are scaled on both
/// axes by the tightest side (a box 100 by 60: radii 80 by 20 scale by 100 / 160); a patch of the radii lays out
/// nothing and reaches the list. Hit-testing follows the ellipse: a 100 by 60 box with corners 50 by 30 (an ellipse)
/// is missed at (10, 10), which a circle of 30 would hold, and hit at (20, 15).
#[test]
fn elliptical_corners_reach_the_display_list_and_hit_testing() {
    use crate::flex::Position;
    let (mut document, _) = document();
    let mut root = sized(400.0, 400.0);
    root.layout.display = Display::Block;
    root.rgba = 0x1111_11ff;
    let mut boxed = sized(100.0, 60.0);
    boxed.layout.position = Position::Static;
    boxed.layout.border = edges(2.0);
    boxed.layout.overflow = Overflow::Hidden;
    boxed.rgba = 0x2222_22ff;
    boxed.border_rgba = 0x3333_33ff;
    (boxed.radii, boxed.radii_y) = (corners(40.0), corners(10.0));
    // Static: painted inside the clip once (a positioned one would have it pushed again around it).
    let mut child = sized(10.0, 10.0);
    child.layout.position = Position::Static;
    child.rgba = 0x4444_44ff;
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), boxed), insert(Some(1), child)], "");
    let radii_of = |document: &UiDocument| -> Vec<(&str, Radii)> {
        document
            .display_list()
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Fill { node, radii, .. } if node == ids[1] => Some(("fill", radii)),
                PaintCommand::Border { node, radii, .. } if node == ids[1] => Some(("border", radii)),
                PaintCommand::PushClip { node, radii, .. } if node == ids[1] => Some(("clip", radii)),
                _ => None,
            })
            .collect()
    };
    let ellipse = |x: f64, y: f64| Radii { x: corners(x), y: corners(y) };
    assert_eq!(radii_of(&document), [("fill", ellipse(40.0, 10.0)), ("border", ellipse(40.0, 10.0)), ("clip", ellipse(38.0, 8.0))]);
    for ((x, y), drawn, clip) in [
        // 0: circular, scaled by the height's 60 / 160.
        ((80.0, 0.0), ellipse(30.0, 30.0), ellipse(28.0, 28.0)),
        // The width's 100 / 160.
        ((80.0, 20.0), ellipse(50.0, 12.5), ellipse(48.0, 10.5)),
    ] {
        boxed.radii = corners(x);
        boxed.radii_y = corners(y);
        apply(&mut document, &[patch(ids[1], fields::RADII, boxed)], "");
        assert_eq!(radii_of(&document), [("fill", drawn), ("border", drawn), ("clip", clip)], "{x} / {y}");
    }
    assert_eq!(drawn(&document.display_list()), reference(&document));
}

/// The audit of document ABI 45, M23 to M25: a patch of the vertical radii alone, or of the stacking context's marker
/// alone, is a change of paint (the scene revision advances, and not when the patch changes nothing); and a vertical
/// radius of -0 is committed as +0, as every double of a style (a style read back with -0 would be refused: the
/// decoder compares bits).
#[test]
fn vertical_radii_and_the_marker_are_paint() {
    let (mut document, _) = document();
    let mut root = sized(100.0, 60.0);
    root.rgba = 0x1111_11ff;
    root.radii = corners(10.0);
    let ids = apply(&mut document, &[insert(None, root)], "");
    let mut scene = document.scene_revision();
    let mut changed = |document: &mut UiDocument, fields: u32, style: Style| {
        apply(document, &[patch(ids[0], fields, style)], "");
        let now = document.scene_revision();
        let moved = now != scene;
        scene = now;
        moved
    };
    assert!(!changed(&mut document, fields::RADII, root), "the same radii");
    root.radii_y = corners(5.0);
    assert!(changed(&mut document, fields::RADII, root), "radii_y alone");
    assert!(!changed(&mut document, fields::RADII, root), "the same radii_y");
    root.stacking_context = true;
    assert!(changed(&mut document, fields::RGBA, root), "the marker alone");
    assert!(!changed(&mut document, fields::RGBA, root), "the same marker");
    root.radii_y = Corners { top_left: -0.0, top_right: 0.0, bottom_right: -0.0, bottom_left: 5.0 };
    apply(&mut document, &[patch(ids[0], fields::RADII, root)], "");
    let committed = document.style_of(ids[0]).unwrap().radii_y;
    for radius in [committed.top_left, committed.top_right, committed.bottom_right] {
        assert_eq!(radius.to_bits(), 0, "a vertical radius of -0 committed as it came");
    }
}

/// Document ABI 45: hit-testing an elliptical corner (`elliptical_corners_reach_the_display_list_and_hit_testing`).
#[test]
fn hit_testing_follows_elliptical_corners() {
    use crate::flex::Position;
    for (radii_y, outer_hit) in [(30.0, false), (0.0, true)] {
        let (mut document, _) = document();
        let mut root = sized(400.0, 400.0);
        root.layout.display = Display::Block;
        let mut oval = sized(100.0, 60.0);
        oval.layout.position = Position::Static;
        oval.rgba = 0x2222_22ff;
        (oval.radii, oval.radii_y) = if radii_y > 0.0 { (corners(50.0), corners(radii_y)) } else { (corners(30.0), corners(0.0)) };
        let ids = apply(&mut document, &[insert(None, root), insert(Some(0), oval)], "");
        let expected = if outer_hit { ids[1] } else { ids[0] };
        assert_eq!(document.hit_test(10.0, 10.0), Some(expected), "{radii_y}");
        assert_eq!(document.hit_test(20.0, 15.0), Some(ids[1]), "{radii_y}");
    }
}

#[test]
fn hidden_subtrees_and_empty_clips_paint_nothing_inside() {
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(200.0, 100.0);
    root.rgba = 0x0000_00ff;
    let mut hidden = sized(50.0, 50.0);
    hidden.rgba = 0xff00_00ff;
    hidden.layout.display = Display::None;
    let mut shut = sized(50.0, 0.0);
    shut.rgba = 0x00ff_00ff;
    shut.layout.overflow = Overflow::Clip;
    let mut inside = sized(10.0, 10.0);
    inside.rgba = 0x0000_ffff;
    let words = text_leaf(sized(80.0, 20.0), font, &mut text, "never shown");
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), hidden),
            insert(Some(1), inside),
            insert(Some(1), words),
            insert(Some(0), shut),
            insert(Some(4), inside),
        ],
        &text,
    );
    let list = document.display_list();
    // The root's fill only: the hidden subtree and the clipped-away child are not emitted, and the empty
    // clip box has no fill of its own.
    assert_eq!(list.commands.len(), 1, "{:?}", list.commands);
    assert!(matches!(list.commands[0], PaintCommand::Fill { node, .. } if node == ids[0]));
    assert!(list.glyphs.is_empty());

    // Shown again, the subtree paints, text included.
    let shown = Style {
        layout: flex::Style {
            display: Display::Flex,
            ..flex::Style::DEFAULT
        },
        ..Style::default()
    };
    apply(&mut document, &[patch(ids[1], fields::DISPLAY, shown)], "");
    let list = document.display_list();
    assert_eq!(list.glyphs.len(), "nevershown".len());
    assert!(
        list.commands
            .iter()
            .any(|command| matches!(command, PaintCommand::Fill { node, .. } if *node == ids[2]))
    );
}

#[test]
fn a_text_leaf_is_set_in_lines_with_every_glyph_placed() {
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(200.0, 100.0);
    root.layout.padding = padding(Length::Points(10.0));
    // 40 wide: "ab cd" is 36, "ab cd ef" would be 56, so two lines.
    let mut leaf = text_leaf(sized(46.0, 50.0), font, &mut text, "  ab cd\n ef ");
    leaf.layout.padding = EdgeLengths {
        left: Length::Points(3.0),
        top: Length::Points(2.0),
        right: Length::Points(3.0),
        bottom: Length::Points(0.0),
    };
    leaf.text_rgba = 0x3366_99ff;
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), leaf)],
        &text,
    );
    let list = document.display_list();
    // Content box: (10 + 3, 10 + 2), 40 wide. Normal lines are 18; the 16-point content area leaves 1 of half
    // leading above the ascent of 12, so baselines are 13 below each line's top.
    let line = |row: usize, width: f64, first: u32| PaintCommand::Text {
        node: ids[1],
        line: rect(13.0, 12.0 + 18.0 * row as f64, width, 18.0),
        baseline: 12.0 + 18.0 * row as f64 + 13.0,
        font,
        font_size: 16.0,
        rgba: 0x3366_99ff,
        first_glyph: first,
        glyph_count: if row == 0 { 4 } else { 2 },
    };
    assert_eq!(list.commands, vec![line(0, 36.0, 0), line(1, 16.0, 4)]);
    let glyph = |character: char, x: f64| PaintGlyph {
        character,
        x: 13.0 + x,
        upright: false,
    };
    assert_eq!(
        list.glyphs,
        vec![
            glyph('a', 0.0),
            glyph('b', 8.0),
            glyph('c', 20.0),
            glyph('d', 28.0),
            glyph('e', 0.0),
            glyph('f', 8.0),
        ]
    );
    assert_eq!(document.text_of(ids[1]), Some("  ab cd\n ef "));

    // Letter spacing and a line height multiple, scaled to 32 points: advances double, plus 1 after each character.
    let mut text = String::new();
    let mut bigger = text_leaf(Style::default(), font, &mut text, "ab c");
    if let Some(leaf) = bigger.text.as_mut() {
        leaf.style = TextStyle {
            font_size: 32.0,
            line_height: crate::text::LineHeight::Number(1.5),
            letter_spacing: 1.0,
            ..SET
        };
    }
    let (mut document, _) = self::document();
    let ids = apply(
        &mut document,
        &[insert(None, sized(300.0, 100.0)), insert(Some(0), bigger)],
        &text,
    );
    let list = document.display_list();
    let xs: Vec<f64> = list.glyphs.iter().map(|glyph| glyph.x).collect();
    // a: 0; b: 16 + 1; space 8 + 1 after b (17 + 17 = 34): c at 43.
    assert_eq!(xs, vec![0.0, 17.0, 43.0]);
    let PaintCommand::Text {
        node,
        line,
        baseline,
        ..
    } = list.commands[0]
    else {
        panic!("{:?}", list.commands);
    };
    assert_eq!(node, ids[1]);
    // Every character's spacing counts, the last one's too: "ab" 34, the space 9, "c" 17.
    assert_eq!((line.width, line.height), (60.0, 48.0));
    // Content area 32, so half leading 8, then the ascent of 24.
    assert_eq!(baseline - line.y, 32.0);
}

#[test]
fn text_alignment_is_paint_and_nowrap_keeps_one_line() {
    use crate::text::{TextAlign, WhiteSpace};
    let (mut document, font) = document();
    let mut text = String::new();
    // 100 wide: "ab cd ef" is 56, one line 22 from the start when centered.
    let mut leaf = text_leaf(sized(100.0, 50.0), font, &mut text, "ab cd ef");
    let aligned = |leaf: &Style, align| {
        let mut leaf = *leaf;
        leaf.text.as_mut().unwrap().style.align = align;
        leaf
    };
    leaf = aligned(&leaf, TextAlign::Center);
    let ids = apply(
        &mut document,
        &[insert(None, sized(200.0, 100.0)), insert(Some(0), leaf)],
        &text,
    );
    let first_line = |document: &UiDocument| match document.display_list().commands[0] {
        PaintCommand::Text { line, .. } => line,
        ref command => panic!("{command:?}"),
    };
    assert_eq!(first_line(&document), rect(22.0, 0.0, 56.0, 18.0));
    assert_eq!(document.display_list().glyphs[0].x, 22.0);

    // Only the alignment changes: the scene does, layout does not run.
    let invocations = document.layout_invocations;
    let scene = document.scene_revision();
    apply(
        &mut document,
        &[patch(
            ids[1],
            fields::CONTENT,
            aligned(&leaf, TextAlign::End),
        )],
        &text,
    );
    assert_eq!(document.layout_invocations, invocations);
    assert_eq!(document.scene_revision(), scene + 1);
    assert_eq!(first_line(&document), rect(44.0, 0.0, 56.0, 18.0));

    // nowrap in a narrower box: one line, overflowing it at the start, and a box one line tall.
    let mut narrow = aligned(&leaf, TextAlign::End);
    narrow.layout.width = Length::Points(30.0);
    narrow.layout.height = Length::Auto;
    narrow.text.as_mut().unwrap().style.white_space = WhiteSpace::NoWrap;
    apply(
        &mut document,
        &[patch(
            ids[1],
            fields::CONTENT | fields::WIDTH | fields::HEIGHT,
            narrow,
        )],
        &text,
    );
    assert!(document.layout_invocations > invocations);
    assert_eq!(document.snapshot().rects[1].height, 18.0);
    assert_eq!(first_line(&document), rect(0.0, 0.0, 56.0, 18.0));
    assert_eq!(document.display_list().glyphs.len(), 6);
}

#[test]
fn a_text_run_covers_the_white_space_its_line_keeps() {
    // A code line (`white-space: pre`): its indent, the spaces between its tokens and after them are in its run, so its
    // decorations go under them as Edge draws them (Tadpole's underlined code lines). Its glyphs are where they were.
    use crate::text::WhiteSpace;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut leaf = text_leaf(sized(200.0, 50.0), font, &mut text, " ab  cd ");
    leaf.text.as_mut().unwrap().style.white_space = WhiteSpace::Pre;
    apply(&mut document, &[insert(None, sized(300.0, 100.0)), insert(Some(0), leaf)], &text);
    let list = document.display_list();
    let PaintCommand::Text { line, glyph_count, .. } = list.commands[0] else {
        panic!("{:?}", list.commands);
    };
    // A space is 4 wide, a letter 8: from the indent's start to the last space's end.
    assert_eq!((line.x, line.width, glyph_count), (0.0, 48.0, 4));
    let xs: Vec<f64> = list.glyphs.iter().map(|glyph| glyph.x).collect();
    assert_eq!(xs, vec![4.0, 12.0, 28.0, 36.0]);

    // Collapsible white space (`normal`): the space between words is in the run, the one a line ends with is not (it
    // hangs: Edge draws no decoration under it), nor the one it starts with (it goes).
    let (mut document, font) = self::document();
    let mut text = String::new();
    let leaf = text_leaf(sized(200.0, 50.0), font, &mut text, " ab  cd ");
    apply(&mut document, &[insert(None, sized(300.0, 100.0)), insert(Some(0), leaf)], &text);
    let PaintCommand::Text { line, .. } = document.display_list().commands[0] else {
        panic!("{:?}", document.display_list().commands);
    };
    assert_eq!((line.x, line.width), (0.0, 36.0));
}

#[test]
fn text_changes_are_transactional_and_the_same_string_changes_nothing() {
    let (mut document, font) = document();
    let mut text = String::new();
    let leaf = text_leaf(Style::default(), font, &mut text, "one two");
    let ids = apply(
        &mut document,
        &[insert(None, sized(300.0, 100.0)), insert(Some(0), leaf)],
        &text,
    );
    let width = |document: &UiDocument| document.snapshot().rects[1].width;
    assert_eq!(width(&document), 8.0 * 6.0 + 4.0);

    // The same string again, elsewhere in the batch's text: no new revision, no layout.
    let (document_revision, scene_revision) =
        (document.document_revision(), document.scene_revision());
    let mut text = String::from("padding before ");
    let same = text_leaf(Style::default(), font, &mut text, "one two");
    apply(
        &mut document,
        &[patch(ids[1], fields::CONTENT, same)],
        &text,
    );
    assert_eq!(document.document_revision(), document_revision);
    assert_eq!(document.scene_revision(), scene_revision);

    // A longer string, then a failure later in the same batch: nothing changes, the old string stays.
    let mut text = String::new();
    let longer = text_leaf(Style::default(), font, &mut text, "one two three four");
    let revision = document.document_revision();
    let stale = NodeId::from_parts(ids[0].document(), 99, 1);
    let failed = document.apply_batch_text(
        revision,
        &[
            patch(ids[1], fields::CONTENT, longer),
            patch(stale, fields::RGBA, Style::default()),
        ],
        &text,
        Some(&mut Host),
    );
    assert!(failed.is_err());
    assert_eq!(document.text_of(ids[1]), Some("one two"));
    assert_eq!(width(&document), 52.0);
    assert_eq!(document.display_list().glyphs.len(), 6);

    // Committed: the new string is measured and painted.
    apply(
        &mut document,
        &[patch(ids[1], fields::CONTENT, longer)],
        &text,
    );
    assert_eq!(document.text_of(ids[1]), Some("one two three four"));
    assert_eq!(width(&document), 8.0 * 15.0 + 4.0 * 3.0);
    assert_eq!(document.display_list().glyphs.len(), 15);
    assert!(document.scene_revision() > scene_revision);

    // A color is paint only: the scene changes, layout does not run.
    let invocations = document.layout_invocations;
    let blue = Style {
        text_rgba: 0x0000_ffff,
        ..Style::default()
    };
    let scene = document.scene_revision();
    apply(&mut document, &[patch(ids[1], fields::TEXT_RGBA, blue)], "");
    assert_eq!(document.layout_invocations, invocations);
    assert_eq!(document.scene_revision(), scene + 1);

    // Back to host content: the string is gone from the node.
    let host = Style {
        content: Some(7),
        ..Style::default()
    };
    apply(&mut document, &[patch(ids[1], fields::CONTENT, host)], "");
    assert_eq!(document.text_of(ids[1]), None);
    let list = document.display_list();
    assert!(list.glyphs.is_empty());
    assert!(matches!(
        list.commands.last(),
        Some(PaintCommand::Content { key: 7, .. })
    ));
}

#[test]
fn invalid_text_leaves_and_paint_are_refused() {
    let (mut document, font) = document();
    let ids = apply(
        &mut document,
        &[
            insert(None, sized(100.0, 100.0)),
            insert(Some(0), sized(10.0, 10.0)),
        ],
        "",
    );
    let revision = document.document_revision();
    let refused = |document: &mut UiDocument, operations: &[Mutation], text: &str| {
        let error = document
            .apply_batch_text(revision, operations, text, Some(&mut Host))
            .unwrap_err();
        assert_eq!(document.document_revision(), revision);
        error
    };
    let leaf = |font: u32, start: u32, length: u32, style: TextStyle| Style {
        text: Some(Text {
            font,
            style,
            start,
            length,
        }),
        ..Style::default()
    };
    let target = ids[1];
    // Unknown fonts.
    for unknown in [0, 2, u32::MAX] {
        assert_eq!(
            refused(
                &mut document,
                &[patch(target, fields::CONTENT, leaf(unknown, 0, 2, SET))],
                "ab"
            ),
            RetainedError::InvalidFont
        );
    }
    // Ranges outside the batch's text, or inside a character.
    for (start, length) in [(0, 3), (3, 0), (1, 1), (u32::MAX, 2)] {
        assert_eq!(
            refused(
                &mut document,
                &[patch(
                    target,
                    fields::CONTENT,
                    leaf(font, start, length, SET)
                )],
                "é"
            ),
            RetainedError::InvalidText,
            "{start} {length}"
        );
    }
    // Text styles out of range.
    for style in [
        TextStyle {
            font_size: -1.0,
            ..SET
        },
        TextStyle {
            line_height: crate::text::LineHeight::Number(-1.0),
            ..SET
        },
        TextStyle {
            letter_spacing: -1e12,
            ..SET
        },
        TextStyle {
            letter_spacing: f64::NAN,
            ..SET
        },
        TextStyle {
            font_size: 1e12,
            ..SET
        },
    ] {
        assert_eq!(
            refused(
                &mut document,
                &[patch(target, fields::CONTENT, leaf(font, 0, 1, style))],
                "a"
            ),
            RetainedError::InvalidStyle
        );
    }
    // A text leaf with host content too; a container made a text leaf; negative or infinite radii.
    let both = Style {
        content: Some(1),
        ..leaf(font, 0, 1, SET)
    };
    assert_eq!(
        refused(&mut document, &[patch(target, fields::CONTENT, both)], "a"),
        RetainedError::InvalidStyle
    );
    assert_eq!(
        refused(
            &mut document,
            &[patch(ids[0], fields::CONTENT, leaf(font, 0, 1, SET))],
            "a"
        ),
        RetainedError::InvalidStyle
    );
    for radius in [-1.0, f64::INFINITY] {
        let round = Style {
            radii: corners(radius),
            ..Style::default()
        };
        assert_eq!(
            refused(&mut document, &[patch(target, fields::RADII, round)], ""),
            RetainedError::InvalidStyle
        );
    }
    // A document holds a bounded number of fonts.
    while document.add_font(self::font()).is_ok() {}
    assert_eq!(document.fonts.len(), crate::retained::MAX_FONTS);
}

type Boxes = HashMap<u32, (flex::NodeLayout, PaintRect)>;

/// The document's tree as the stateless engine lays it out: every node's layout and absolute border box.
fn stateless(document: &UiDocument) -> Boxes {
    struct Replay<'a> {
        document: &'a UiDocument,
        slots: Vec<u32>,
    }
    impl flex::ContentMeasurer for Replay<'_> {
        fn measure(&mut self, node: flex::NodeId, request: MeasureRequest) -> flex::Size {
            let slot = self.slots[node.0 as usize] as usize;
            let style = &self.document.styles[slot];
            match style.text {
                Some(leaf) => crate::text::measure(
                    self.document.font(leaf.font).unwrap(),
                    &self.document.texts[slot],
                    &leaf.style,
                    request,
                )
                .unwrap(),
                None => host_size(style.content.unwrap(), request),
            }
        }

        fn baseline(&mut self, node: flex::NodeId) -> Option<f64> {
            let slot = self.slots[node.0 as usize] as usize;
            let leaf = self.document.styles[slot].text?;
            crate::text::first_baseline(
                self.document.font(leaf.font).unwrap(),
                &self.document.texts[slot],
                &leaf.style,
            )
        }
    }
    // Preorder, recursively (the paint walk is iterative).
    fn add(
        document: &UiDocument,
        slot: u32,
        parent: Option<flex::NodeId>,
        tree: &mut Option<flex::FlexTree>,
        slots: &mut Vec<u32>,
        tree_ids: &mut HashMap<u32, flex::NodeId>,
    ) {
        let style = &document.styles[slot as usize];
        let measured = style.is_measured();
        let id = match (parent, tree.as_mut()) {
            (None, _) => {
                *tree = Some(if measured {
                    flex::FlexTree::new_measured(style.layout)
                } else {
                    flex::FlexTree::new(style.layout)
                });
                flex::NodeId::ROOT
            }
            (Some(parent), Some(tree)) if measured => {
                tree.add_measured(parent, style.layout).unwrap()
            }
            (Some(parent), Some(tree)) => tree.add(parent, style.layout).unwrap(),
            _ => unreachable!(),
        };
        if crate::retained::replaced(style, &document.slots[slot as usize].node.unwrap()) {
            tree.as_mut().unwrap().set_replaced(id).unwrap();
        }
        slots.push(slot);
        tree_ids.insert(slot, id);
        let mut child = document.slots[slot as usize].node.unwrap().first_child;
        while let Some(next) = child {
            add(document, next, Some(id), tree, slots, tree_ids);
            child = document.slots[next as usize].node.unwrap().next_sibling;
        }
    }
    fn place(
        document: &UiDocument,
        layout: &flex::FlexLayout,
        tree_ids: &HashMap<u32, flex::NodeId>,
        slot: u32,
        origin: (f64, f64),
        result: &mut Boxes,
    ) {
        let node = *layout.node(tree_ids[&slot]);
        // A contents node is an empty box at the origin; what it holds is placed in its parent.
        let contents = document.styles[slot as usize].layout.display == Display::Contents
            && document.slots[slot as usize].node.unwrap().parent.is_some();
        let absolute = if contents {
            rect(0.0, 0.0, 0.0, 0.0)
        } else {
            rect(
                origin.0 + node.bounds.x,
                origin.1 + node.bounds.y,
                node.bounds.width,
                node.bounds.height,
            )
        };
        result.insert(slot, (node, absolute));
        let inner = if contents {
            origin
        } else {
            (absolute.x, absolute.y)
        };
        let mut child = document.slots[slot as usize].node.unwrap().first_child;
        while let Some(next) = child {
            place(document, layout, tree_ids, next, inner, result);
            child = document.slots[next as usize].node.unwrap().next_sibling;
        }
    }
    let root = document.root.unwrap();
    let mut tree = None;
    let mut replay = Replay {
        document,
        slots: Vec::new(),
    };
    let mut tree_ids = HashMap::new();
    add(
        document,
        root,
        None,
        &mut tree,
        &mut replay.slots,
        &mut tree_ids,
    );
    let tree = tree.unwrap();
    let layout = flex::compute_layout(&tree, Constraints::default(), Some(&mut replay)).unwrap();
    let mut result = HashMap::new();
    place(document, &layout, &tree_ids, root, (0.0, 0.0), &mut result);
    result
}

/// Collects a set text's glyphs and lines.
#[derive(Default)]
struct Collect {
    glyphs: Vec<(char, f64)>,
    lines: Vec<(f64, f64, usize)>,
    first: usize,
}

impl LineSink for Collect {
    fn glyph(&mut self, character: char, x: f64) {
        self.glyphs.push((character, x));
    }

    fn end_line(&mut self, x: f64, width: f64) {
        self.lines.push((x, width, self.glyphs.len() - self.first));
        self.first = self.glyphs.len();
    }
}

/// CSS 2 Appendix E, written again as lists (not as the painter's walks): the committed nodes in painter order.
/// Each stacking context lists the boxes it holds (those inside it and not inside a context it holds), with the
/// nearest of their ancestors that is the context or a positioned box (their owner); then paints itself, its
/// negative contexts sorted by z, the in-flow boxes it owns, its positioned boxes (each followed by the in-flow boxes
/// it owns) and its contexts at 0 in tree order, and its positive contexts sorted by z.
pub(crate) fn reference_order(document: &UiDocument) -> Vec<u32> {
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Flow,
        Positioned,
        Context(i32),
    }
    let children = |slot: u32| {
        let mut list = Vec::new();
        let mut child = document.slots[slot as usize].node.unwrap().first_child;
        while let Some(next) = child {
            list.push(next);
            child = document.slots[next as usize].node.unwrap().next_sibling;
        }
        list
    };
    let shown = |slot: u32| {
        document.styles[slot as usize].layout.display != Display::None
            && document.slots[slot as usize].node.unwrap().rect.is_some()
    };
    // A clip with no room: nothing inside it is painted.
    let clips_away = |slot: u32| {
        let style = &document.styles[slot as usize];
        let node = document.slots[slot as usize].node.unwrap();
        let area = node.rect.unwrap();
        let border = style.layout.border;
        let inside = node.first_child.is_some() || style.is_measured();
        style.layout.overflow != Overflow::Visible
            && inside
            && !(area.width - border.horizontal() > 0.0 && area.height - border.vertical() > 0.0)
    };
    let kind = |slot: u32| {
        let style = &document.styles[slot as usize];
        let positioned = !matches!(style.layout.position, Position::Static);
        let parent = document.slots[slot as usize].node.unwrap().parent;
        let in_flex = parent
            .is_some_and(|parent| document.styles[parent as usize].layout.display == Display::Flex)
            && !style.layout.position.out_of_flow();
        match style.z_index {
            // A fixed or sticky box always makes a context (as Chromium), and so does one the host marks (document
            // ABI 45).
            z if matches!(style.layout.position, Position::Fixed | Position::Sticky) || style.stacking_context => {
                Kind::Context(z.unwrap_or(0))
            }
            Some(z) if positioned || in_flex => Kind::Context(z),
            _ if positioned => Kind::Positioned,
            _ => Kind::Flow,
        }
    };
    // In a clip with no room: one of the boxes it is held by (`holders`) is one.
    let hidden = |slot: u32| holders(document, slot).into_iter().any(clips_away);
    // Each held box with its owner, and whether it is in a clip with no room.
    fn members(
        slot: u32,
        owner: u32,
        out: &mut Vec<(u32, u32, bool)>,
        children: &dyn Fn(u32) -> Vec<u32>,
        shown: &dyn Fn(u32) -> bool,
        hidden: &dyn Fn(u32) -> bool,
        kind: &dyn Fn(u32) -> Kind,
    ) {
        for child in children(slot) {
            if !shown(child) {
                continue;
            }
            out.push((child, owner, hidden(child)));
            match kind(child) {
                Kind::Context(_) => {}
                Kind::Positioned => members(child, child, out, children, shown, hidden, kind),
                Kind::Flow => members(child, owner, out, children, shown, hidden, kind),
            }
        }
    }
    fn order(
        context: u32,
        out: &mut Vec<u32>,
        children: &dyn Fn(u32) -> Vec<u32>,
        shown: &dyn Fn(u32) -> bool,
        hidden: &dyn Fn(u32) -> bool,
        kind: &dyn Fn(u32) -> Kind,
    ) {
        out.extend((!hidden(context)).then_some(context));
        let mut held = Vec::new();
        members(context, context, &mut held, children, shown, hidden, kind);
        let sorted = |negative: bool| {
            let mut layer: Vec<(i32, usize, u32)> = held
                .iter()
                .enumerate()
                .filter_map(|(index, &(slot, _, _))| match kind(slot) {
                    Kind::Context(z) if (negative && z < 0) || (!negative && z > 0) => {
                        Some((z, index, slot))
                    }
                    _ => None,
                })
                .collect();
            layer.sort();
            layer
        };
        for (_, _, slot) in sorted(true) {
            order(slot, out, children, shown, hidden, kind);
        }
        let owned = |owner: u32, out: &mut Vec<u32>| {
            for &(slot, by, hidden) in &held {
                if by == owner && kind(slot) == Kind::Flow && !hidden {
                    out.push(slot);
                }
            }
        };
        owned(context, out);
        for &(slot, _, away) in &held {
            match kind(slot) {
                Kind::Positioned => {
                    out.extend((!away).then_some(slot));
                    owned(slot, out);
                }
                Kind::Context(0) => order(slot, out, children, shown, hidden, kind),
                _ => {}
            }
        }
        for (_, _, slot) in sorted(false) {
            order(slot, out, children, shown, hidden, kind);
        }
    }
    let mut out = Vec::new();
    if let Some(root) = document.root
        && shown(root)
    {
        order(root, &mut out, &children, &shown, &hidden, &kind);
    }
    out
}

/// The boxes a box is held by, the nearest first: its containing block, that one's, and so on (CSS 2 §10.1): a fixed
/// box's is the root, an absolute one's its nearest ancestor that is not static (or the root), any other's is found from
/// its parent. Their clips and their scroll offsets are its own (§11.1.1), no other box's.
pub(crate) fn holders(document: &UiDocument, slot: u32) -> Vec<u32> {
    let parent = |slot: u32| document.slots[slot as usize].node.unwrap().parent;
    let position = |slot: u32| document.styles[slot as usize].layout.position;
    let mut out = Vec::new();
    let mut current = slot;
    while let Some(mut holder) = parent(current) {
        while (position(current) == Position::Fixed || position(current) == Position::Absolute && position(holder) == Position::Static)
            && let Some(above) = parent(holder)
        {
            holder = above;
        }
        out.push(holder);
        current = holder;
    }
    out
}

/// One drawing command of a display list, with its glyphs and the clips in force (`PushClip` commands, outermost
/// first): how two display lists draw the same, whatever way they push their clips.
#[derive(Clone, Debug, PartialEq)]
struct Drawn {
    command: PaintCommand,
    glyphs: Vec<PaintGlyph>,
    clips: Vec<PaintCommand>,
}

/// What a display list draws, checking that its clips nest.
fn drawn(list: &DisplayList) -> Vec<Drawn> {
    let mut clips: Vec<PaintCommand> = Vec::new();
    let mut out = Vec::new();
    for &command in &list.commands {
        match command {
            PaintCommand::PushClip { .. } => clips.push(command),
            PaintCommand::PopClip { node } => match clips.pop() {
                Some(PaintCommand::PushClip { node: pushed, .. }) => assert_eq!(pushed, node),
                other => panic!("PopClip {node:?} closes {other:?}"),
            },
            PaintCommand::Text {
                first_glyph,
                glyph_count,
                ..
            } => {
                let glyphs = list.glyphs
                    [first_glyph as usize..(first_glyph + glyph_count) as usize]
                    .to_vec();
                let command = match command {
                    PaintCommand::Text { .. } => {
                        let PaintCommand::Text {
                            node,
                            line,
                            baseline,
                            font,
                            font_size,
                            rgba,
                            glyph_count,
                            ..
                        } = command
                        else {
                            unreachable!()
                        };
                        PaintCommand::Text {
                            node,
                            line,
                            baseline,
                            font,
                            font_size,
                            rgba,
                            first_glyph: 0,
                            glyph_count,
                        }
                    }
                    _ => unreachable!(),
                };
                out.push(Drawn {
                    command,
                    glyphs,
                    clips: clips.clone(),
                });
            }
            _ => out.push(Drawn {
                command,
                glyphs: Vec::new(),
                clips: clips.clone(),
            }),
        }
    }
    assert!(clips.is_empty(), "unclosed clips {clips:?}");
    out
}

/// An independent painter over the stateless engine's boxes, paddings and borders, in `reference_order`: what it
/// draws, each command with the clips of its node's ancestors (and of the node itself for its content).
fn reference(document: &UiDocument) -> Vec<Drawn> {
    fn clip_of(document: &UiDocument, boxes: &Boxes, slot: u32) -> Option<PaintCommand> {
        let style = &document.styles[slot as usize];
        let node = document.slots[slot as usize].node.unwrap();
        let inside = node.first_child.is_some() || style.is_measured();
        if style.layout.overflow == Overflow::Visible || !inside {
            return None;
        }
        let (layout, area) = boxes[&slot];
        let border = layout.border;
        Some(PaintCommand::PushClip {
            node: document.id_of(slot),
            rect: rect(
                area.x + border.left,
                area.y + border.top,
                (area.width - border.horizontal()).max(0.0),
                (area.height - border.vertical()).max(0.0),
            ),
            radii: inner(clamped(style.border_radii(), area), border),
        })
    }
    fn visit(document: &UiDocument, boxes: &Boxes, slot: u32, list: &mut DisplayList) {
        let style = &document.styles[slot as usize];
        if style.layout.display == Display::None {
            return;
        }
        let (layout, area) = boxes[&slot];
        let id = document.id_of(slot);
        let radii = clamped(style.border_radii(), area);
        let empty = !(area.width > 0.0 && area.height > 0.0);
        if style.rgba & 0xff != 0 && !empty {
            list.commands.push(PaintCommand::Fill {
                node: id,
                rect: area,
                radii,
                rgba: style.rgba,
            });
        }
        let border = layout.border;
        if style.border_rgba & 0xff != 0 && !empty && border.horizontal() + border.vertical() > 0.0
        {
            list.commands.push(PaintCommand::Border {
                node: id,
                rect: area,
                radii,
                widths: border,
                rgba: style.border_rgba,
            });
        }
        let inside = layout.content_bounds();
        // In the document painter's order: the padding box's corner, then the padding.
        let content = rect(
            area.x + layout.border.left + layout.padding.left,
            area.y + layout.border.top + layout.padding.top,
            inside.width,
            inside.height,
        );
        let mut children = Vec::new();
        let mut child = document.slots[slot as usize].node.unwrap().first_child;
        while let Some(next) = child {
            children.push(next);
            child = document.slots[next as usize].node.unwrap().next_sibling;
        }
        let clips = style.layout.overflow != Overflow::Visible
            && (!children.is_empty() || style.is_measured());
        if clips {
            let padding_box = rect(
                area.x + border.left,
                area.y + border.top,
                (area.width - border.horizontal()).max(0.0),
                (area.height - border.vertical()).max(0.0),
            );
            if !(padding_box.width > 0.0 && padding_box.height > 0.0) {
                return;
            }
            list.commands.push(PaintCommand::PushClip {
                node: id,
                rect: padding_box,
                radii: inner(radii, border),
            });
        }
        if let Some(leaf) = style.text {
            if style.text_rgba & 0xff != 0 {
                let font = document.font(leaf.font).unwrap();
                let metrics = crate::text::line_metrics(font, &leaf.style);
                let mut collect = Collect::default();
                crate::text::set(
                    font,
                    &document.texts[slot as usize],
                    &leaf.style,
                    content.width,
                    &mut collect,
                );
                let mut next = 0;
                for (row, &(x, width, count)) in collect.lines.iter().enumerate() {
                    let first = list.glyphs.len();
                    for &(character, x) in &collect.glyphs[next..next + count] {
                        list.glyphs.push(PaintGlyph {
                            character,
                            x: content.x + x,
                            upright: false,
                        });
                    }
                    next += count;
                    let top = content.y + row as f64 * metrics.height;
                    list.commands.push(PaintCommand::Text {
                        node: id,
                        line: rect(content.x + x, top, width, metrics.height),
                        baseline: top + metrics.baseline,
                        font: leaf.font,
                        font_size: leaf.style.font_size,
                        rgba: style.text_rgba,
                        first_glyph: first as u32,
                        glyph_count: count as u32,
                    });
                }
            }
        } else if let Some(key) = style.content {
            list.commands.push(PaintCommand::Content {
                node: id,
                rect: content,
                key,
            });
        }
        let _ = children;
        if clips {
            list.commands.push(PaintCommand::PopClip { node: id });
        }
    }
    let boxes = stateless(document);
    let mut out = Vec::new();
    for slot in reference_order(document) {
        let mut ancestors: Vec<PaintCommand> =
            holders(document, slot).into_iter().filter_map(|holder| clip_of(document, &boxes, holder)).collect();
        ancestors.reverse();
        // The node's own commands: its box under its ancestors' clips, its content under its own too.
        let mut list = DisplayList::default();
        visit(document, &boxes, slot, &mut list);
        let mut clips = ancestors.clone();
        for item in drawn(&list) {
            let Drawn {
                command,
                glyphs,
                clips: own,
            } = item;
            clips.truncate(ancestors.len());
            clips.extend(own);
            out.push(Drawn {
                command,
                glyphs,
                clips: clips.clone(),
            });
        }
    }
    out
}

const WORDS: [&str; 8] = ["a", "flex", "box", "lily", "frame", "of", "text", "1234567"];

fn random_style(random: &mut Seeded, leaf: bool, font: u32, text: &mut String) -> Style {
    let length = |random: &mut Seeded, scale: f64| match random.next(0, 4) {
        0 => Length::Auto,
        1 => Length::Percent(random.next(0, 60) as f64),
        _ => Length::Points(random.next(0, 40) as f64 * scale),
    };
    let mut style = Style::default();
    let layout = &mut style.layout;
    layout.direction = [FlexDirection::Row, FlexDirection::Column][random.next(0, 2) as usize];
    layout.wrap = [FlexWrap::NoWrap, FlexWrap::Wrap][random.next(0, 2) as usize];
    layout.width = length(random, 4.0);
    layout.height = length(random, 2.0);
    layout.box_sizing = [BoxSizing::ContentBox, BoxSizing::BorderBox][random.next(0, 2) as usize];
    let side = match random.next(0, 3) {
        0 => Length::Points(0.0),
        1 => Length::Points(random.next(0, 8) as f64),
        _ => Length::Percent(random.next(0, 10) as f64),
    };
    layout.padding = EdgeLengths {
        left: side,
        top: Length::Points(random.next(0, 5) as f64),
        right: side,
        bottom: Length::Points(0.0),
    };
    layout.border = Edges {
        left: random.next(0, 3) as f64,
        top: random.next(0, 3) as f64,
        right: 0.0,
        bottom: random.next(0, 2) as f64,
    };
    layout.overflow = [
        Overflow::Visible,
        Overflow::Visible,
        Overflow::Hidden,
        Overflow::Clip,
    ][random.next(0, 4) as usize];
    if random.next(0, 12) == 0 {
        layout.display = Display::None;
    }
    layout.position = match random.next(0, 10) {
        0 => Position::Absolute,
        1 | 2 => Position::Static,
        _ => Position::Relative,
    };
    if random.next(0, 5) == 0 {
        style.z_index = Some(random.next(0, 5) as i32 - 2);
    }
    style.rgba = [0, 0x1122_33ff, 0x8899_aa80][random.next(0, 3) as usize];
    style.border_rgba = [0, 0x0000_00ff][random.next(0, 2) as usize];
    style.radii = Corners {
        top_left: random.next(0, 30) as f64,
        top_right: 0.0,
        bottom_right: random.next(0, 5) as f64,
        bottom_left: 0.0,
    };
    if leaf {
        match random.next(0, 3) {
            0 => {
                let count = random.next(0, 7);
                let mut string = String::new();
                for index in 0..count {
                    if index > 0 {
                        string.push_str([" ", "  ", "\n"][random.next(0, 3) as usize]);
                    }
                    string.push_str(WORDS[random.next(0, WORDS.len() as u64) as usize]);
                }
                style = text_leaf(style, font, text, &string);
                if random.next(0, 4) == 0 {
                    style.text_rgba = 0;
                }
                use crate::text::{LineHeight, TextAlign, WhiteSpace};
                let set = &mut style.text.as_mut().unwrap().style;
                set.align = [
                    TextAlign::Start,
                    TextAlign::End,
                    TextAlign::Center,
                    TextAlign::Justify,
                ][random.next(0, 4) as usize];
                set.white_space = [WhiteSpace::Normal, WhiteSpace::Normal, WhiteSpace::NoWrap]
                    [random.next(0, 3) as usize];
                set.letter_spacing = [0.0, 0.0, 1.0, -1.5][random.next(0, 4) as usize];
                set.line_height = [
                    LineHeight::Normal,
                    LineHeight::Normal,
                    LineHeight::Number(0.0),
                    LineHeight::Number(1.25),
                    LineHeight::Length(21.0),
                ][random.next(0, 5) as usize];
            }
            1 => style.content = Some(random.next(0, 1000)),
            _ => {}
        }
    }
    style
}

#[test]
fn seeded_documents_paint_like_an_independent_painter_over_the_stateless_layout() {
    let mut random = Seeded(0x5eed_9a17);
    let (mut lines, mut contents, mut clips) = (0usize, 0usize, 0usize);
    // Steps whose painter order is not tree order, and whose document holds a context with a z-index other than 0.
    let (mut reordered, mut layered) = (0usize, 0usize);
    for _document in 0..12 {
        let (mut document, font) = document();
        let mut text = String::new();
        // A random tree: each node's parent is an earlier node.
        let count = random.next(2, 40) as usize;
        let mut parents: Vec<Option<usize>> = vec![None];
        for index in 1..count {
            parents.push(Some(random.next(0, index as u64) as usize));
        }
        let has_child: Vec<bool> = (0..count)
            .map(|index| parents.contains(&Some(index)))
            .collect();
        let mut operations = Vec::new();
        for index in 0..count {
            let mut style = random_style(&mut random, !has_child[index], font, &mut text);
            if index == 0 {
                style.layout.width = Length::Points(320.0);
                style.layout.position = Position::Relative;
                style.layout.display = Display::Flex;
            }
            operations.push(insert(parents[index], style));
        }
        let ids = apply(&mut document, &operations, &text);
        for step in 0..30 {
            let list = document.display_list();
            assert_eq!(drawn(&list), reference(&document), "step {step}");
            let order = reference_order(&document);
            let mut tree = order.clone();
            tree.sort_by_key(|&slot| {
                document
                    .snapshot()
                    .rects
                    .iter()
                    .position(|rect| rect.id.slot() == slot)
            });
            reordered += usize::from(order != tree);
            layered += usize::from(
                document
                    .styles
                    .iter()
                    .any(|style| style.z_index.is_some_and(|z| z != 0)),
            );
            for command in &list.commands {
                match command {
                    PaintCommand::Text { .. } => lines += 1,
                    PaintCommand::Content { .. } => contents += 1,
                    PaintCommand::PushClip { .. } => clips += 1,
                    _ => {}
                }
            }

            // A few random patches: content, paint, box edges or size.
            let mut text = String::new();
            let mut operations = Vec::new();
            for _ in 0..random.next(1, 4) {
                let index = random.next(1, count as u64) as usize;
                let style = random_style(&mut random, !has_child[index], font, &mut text);
                let fields = match random.next(0, 5) {
                    4 => fields::POSITION | fields::INSET,
                    0 => fields::CONTENT,
                    1 => fields::RGBA | fields::BORDER_RGBA | fields::RADII | fields::TEXT_RGBA,
                    2 => fields::PADDING | fields::BORDER | fields::OVERFLOW,
                    _ => fields::WIDTH | fields::HEIGHT | fields::DISPLAY,
                };
                operations.push(patch(ids[index], fields, style));
            }
            let revision = document.document_revision();
            document
                .apply_batch_text(revision, &operations, &text, Some(&mut Host))
                .unwrap();
        }
    }
    // The documents exercised every kind of command.
    assert!(
        lines > 100 && contents > 50 && clips > 50,
        "{lines} {contents} {clips}"
    );
    assert!(
        reordered > 150 && layered > 150,
        "{reordered} {layered} of 360 steps"
    );
}

/// Writes into preallocated buffers, as the C ABI does.
struct Bounded {
    commands: Vec<PaintCommand>,
    glyphs: Vec<PaintGlyph>,
}

impl PaintSink for Bounded {
    fn command(&mut self, command: PaintCommand) {
        if self.commands.len() < self.commands.capacity() {
            self.commands.push(command);
        }
    }

    fn glyph(&mut self, glyph: PaintGlyph) {
        if self.glyphs.len() < self.glyphs.capacity() {
            self.glyphs.push(glyph);
        }
    }
}

#[test]
fn painting_allocates_nothing() {
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(400.0, 4000.0);
    root.layout.overflow = Overflow::Hidden;
    root.radii = corners(4.0);
    let mut operations = vec![insert(None, root)];
    for index in 0..200 {
        let mut row = sized(400.0, 18.0);
        row.rgba = 0x2020_20ff;
        row.layout.border = edges(1.0);
        row.border_rgba = INK;
        operations.push(insert(Some(0), row));
        let parent = operations.len() - 1;
        let leaf = text_leaf(
            Style::default(),
            font,
            &mut text,
            &format!("row {index} of the list"),
        );
        operations.push(insert(Some(parent), leaf));
    }
    apply(&mut document, &operations, &text);
    let counts = document.paint(&mut DisplayList::default());
    let mut bounded = Bounded {
        commands: Vec::with_capacity(counts.commands),
        glyphs: Vec::with_capacity(counts.glyphs),
    };
    let before = allocations();
    for _ in 0..20 {
        bounded.commands.clear();
        bounded.glyphs.clear();
        assert_eq!(document.paint(&mut bounded), counts);
    }
    assert_eq!(allocations(), before);
    assert_eq!(bounded.commands, document.display_list().commands);
    // "row", "of", "the", "list" and the row number: 12 letters per row, 490 digits in 0..200.
    assert_eq!(counts.glyphs, 200 * 12 + 490);
}

/// CSS 2 Appendix E in a document from the HTML compiler: static blocks, a fixed bar (here absolute) with
/// `z-index: 1030` first in the tree, a positioned badge inside a clipping section, a negative layer and a flex item
/// with a z-index.
#[test]
fn boxes_are_painted_in_stacking_order() {
    use crate::flex::Position;
    let (mut document, _) = document();
    let block = |width: f64, height: f64, rgba: u32| {
        let mut style = sized(width, height);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.rgba = rgba;
        style
    };
    let mut bar = sized(400.0, 50.0);
    bar.layout.position = Position::Absolute;
    bar.z_index = Some(1030);
    bar.rgba = 0x0000_00ff;
    let mut clipping = block(400.0, 100.0, 0x2222_22ff);
    clipping.layout.overflow = Overflow::Hidden;
    let mut badge = sized(30.0, 30.0);
    badge.layout.position = Position::Relative;
    badge.rgba = 0x3333_33ff;
    let mut under = sized(400.0, 300.0);
    under.layout.position = Position::Absolute;
    under.z_index = Some(-1);
    under.rgba = 0x4444_44ff;
    // A flex row whose static first item has z-index 1: a context over its static sibling, painted after it.
    let mut row = block(400.0, 40.0, 0x5555_55ff);
    row.layout.display = Display::Flex;
    let mut raised = sized(20.0, 20.0);
    raised.layout.position = Position::Static;
    raised.z_index = Some(1);
    raised.rgba = 0x6666_66ff;
    let mut flat = sized(20.0, 20.0);
    flat.layout.position = Position::Static;
    flat.rgba = 0x7777_77ff;
    let ids = apply(
        &mut document,
        &[
            insert(None, block(400.0, 400.0, 0x1111_11ff)),
            insert(Some(0), bar),
            insert(Some(0), clipping),
            insert(Some(2), badge),
            insert(Some(0), under),
            insert(Some(0), row),
            insert(Some(5), raised),
            insert(Some(5), flat),
        ],
        "",
    );
    let order: Vec<(NodeId, &str)> = document
        .display_list()
        .commands
        .iter()
        .map(|command| match *command {
            PaintCommand::Fill { node, .. } => (node, "fill"),
            PaintCommand::PushClip { node, .. } => (node, "push"),
            PaintCommand::PopClip { node } => (node, "pop"),
            ref other => panic!("{other:?}"),
        })
        .collect();
    let [body, bar, clipping, badge, under, row, raised, flat] = ids[..] else {
        panic!("{ids:?}");
    };
    assert_eq!(
        order,
        [
            // The root context's own box, then its negative layer.
            (body, "fill"),
            (under, "fill"),
            // Its in-flow, unpositioned boxes in tree order: the clipping section (its clip pushed, nothing in
            // flow inside it), the flex row and its unpositioned item without a z-index.
            (clipping, "fill"),
            (clipping, "push"),
            (clipping, "pop"),
            (row, "fill"),
            (flat, "fill"),
            // Its positioned boxes: the badge, under its section's clip again.
            (clipping, "push"),
            (badge, "fill"),
            (clipping, "pop"),
            // Its positive layers, from the lowest: the raised flex item, then the bar.
            (raised, "fill"),
            (bar, "fill"),
        ]
    );
    // Moving the bar to z-index auto puts it back in tree order among the positioned boxes, before the badge.
    let mut auto = Style::default();
    auto.layout.position = Position::Absolute;
    apply(&mut document, &[patch(bar, fields::POSITION, auto)], "");
    let fills: Vec<NodeId> = document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Fill { node, .. } => Some(node),
            _ => None,
        })
        .collect();
    assert_eq!(
        fills,
        [body, under, clipping, row, flat, bar, badge, raised]
    );
    assert_eq!(drawn(&document.display_list()), reference(&document));
}

/// The audit of document ABI 45, H1: a paint's layer walks visit each context a bounded number of times, whatever the
/// number of layers. n positioned boxes of n different z-indices under the root (half negative): at most 8 visits a
/// box at 10 000 and at 40 000 (a walk of the context for each layer visited each n times: 3.5 s and 54 s a paint), the
/// boxes painted from the lowest z-index to the highest, and a second paint allocates nothing.
#[test]
fn a_paint_visits_each_stacking_context_a_bounded_number_of_times() {
    use crate::flex::Position;
    for count in [10_000usize, 40_000] {
        let (mut document, _) = document();
        let mut root = sized(400.0, 400.0);
        root.layout.display = Display::Block;
        let ids = apply(&mut document, &[insert(None, root)], "");
        // A batch holds 10 000 operations at most.
        for batch in 0..count / 5_000 {
            let operations: Vec<Mutation> = (batch * 5_000..(batch + 1) * 5_000)
                .map(|index| {
                    let mut boxed = sized(3.0, 1.0);
                    boxed.layout.position = Position::Relative;
                    boxed.rgba = 0x2222_22ff;
                    // Different z-indices, not in tree order.
                    boxed.z_index = Some(((index * 7_919) % count) as i32 - (count / 2) as i32);
                    Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: boxed }
                })
                .collect();
            apply(&mut document, &operations, "");
        }
        let list = document.display_list();
        let visits = LAYER_VISITS.with(|visits| visits.get());
        assert!(visits <= 8 * count, "{count} contexts: {visits} visits");
        let painted: Vec<i32> = list
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Fill { node, .. } if node != ids[0] => document.style_of(node).and_then(|style| style.z_index),
                _ => None,
            })
            .collect();
        assert_eq!(painted.len(), count);
        assert!(painted.windows(2).all(|pair| pair[0] < pair[1]), "{count}: layers out of order");
        let mut again = DisplayList::default();
        document.paint(&mut again);
        again.commands.clear();
        again.glyphs.clear();
        let before = allocations();
        document.paint(&mut again);
        assert_eq!(allocations(), before, "{count}");
        assert_eq!(again.commands, list.commands);
    }
}

/// A display list less each clip popped and pushed again at once (the same node's, nothing between) and each clip
/// pushed and popped around nothing: what is drawn, clipped as it was. `layers_of` leaves a clip open from one layer
/// to the next, and closes it around a fixed box inside it; a walk for each layer opens it for each layer.
fn without_reopened_clips(commands: &[PaintCommand]) -> Vec<PaintCommand> {
    let mut kept: Vec<PaintCommand> = Vec::new();
    for command in commands {
        match (command, kept.last()) {
            (PaintCommand::PushClip { node, .. }, Some(PaintCommand::PopClip { node: popped })) if node == popped => {
                kept.pop();
            }
            (PaintCommand::PopClip { node }, Some(PaintCommand::PushClip { node: pushed, .. })) if node == pushed => {
                kept.pop();
            }
            _ => kept.push(*command),
        }
    }
    kept
}

/// `layers_of` (the contexts gathered once and sorted) gives the commands of a walk of the context for each layer
/// (`layers_by_walks`), but for the clips it keeps open from a layer to the next: seeded trees of clipping and plain wrappers three
/// deep, positioned or not, holding contexts of z-indices from -3 to 3 (several a layer, under the same wrapper and
/// under different ones), fixed boxes and nested contexts.
#[test]
fn gathered_layers_paint_as_a_walk_for_each_layer() {
    use crate::flex::Position;
    let mut random = Seeded(0x1a_7e25);
    let (mut contexts, mut clips, mut shorter) = (0, 0, 0);
    for _ in 0..300 {
        let (mut document, _) = document();
        let mut root = sized(400.0, 400.0);
        root.layout.display = Display::Block;
        let mut operations = vec![insert(None, root)];
        // (operation, depth) of the boxes that may take children.
        let mut parents = vec![(0usize, 0u32)];
        for _ in 0..random.next(4, 40) {
            let (parent, depth) = parents[random.next(0, parents.len() as u64) as usize];
            let mut boxed = sized(random.next(5, 60) as f64, random.next(5, 40) as f64);
            boxed.rgba = 0x1000_00ff + (operations.len() as u32) * 0x100;
            boxed.layout.position = match random.next(0, 6) {
                0 => Position::Relative,
                1 => Position::Absolute,
                2 => Position::Fixed,
                _ => Position::Static,
            };
            if random.next(0, 3) == 0 {
                boxed.layout.overflow = Overflow::Hidden;
                clips += 1;
            }
            if random.next(0, 2) == 0 {
                boxed.z_index = Some(random.next(0, 7) as i32 - 3);
                contexts += 1;
            }
            operations.push(insert(Some(parent), boxed));
            if depth < 4 {
                parents.push((operations.len() - 1, depth + 1));
            }
        }
        apply(&mut document, &operations, "");
        let gathered = document.display_list();
        LAYERS_BY_WALKS.with(|walks| walks.set(true));
        let walked = document.display_list();
        LAYERS_BY_WALKS.with(|walks| walks.set(false));
        assert_eq!(without_reopened_clips(&gathered.commands), without_reopened_clips(&walked.commands));
        shorter += usize::from(gathered.commands.len() < walked.commands.len());
    }
    assert!(contexts > 1_000 && clips > 500 && shorter > 20, "{contexts} contexts, {clips} clips, {shorter} shorter");
}

/// Contexts of as many z-indices under the same clipping ancestors push those clips once, not once each: 2 000
/// positioned boxes of different z-indices under 60 nested clipping boxes are 60 clips pushed and popped, and a fill
/// each (they were 60 pushed and popped for each box: 240 000 commands).
#[test]
fn contexts_of_different_layers_share_their_ancestors_clips() {
    use crate::flex::Position;
    let (mut document, _) = document();
    let mut root = sized(400.0, 400.0);
    root.layout.display = Display::Block;
    let mut operations = vec![insert(None, root)];
    for depth in 0..60 {
        let mut wrapper = sized(300.0, 300.0);
        wrapper.layout.display = Display::Block;
        wrapper.layout.overflow = Overflow::Hidden;
        operations.push(insert(Some(depth), wrapper));
    }
    for index in 0..2_000 {
        let mut boxed = sized(10.0, 10.0);
        boxed.rgba = 0x1000_00ff;
        boxed.layout.position = Position::Relative;
        boxed.z_index = Some(index + 1);
        operations.push(insert(Some(60), boxed));
    }
    apply(&mut document, &operations, "");
    let list = document.display_list();
    let count = |wanted: fn(&PaintCommand) -> bool| list.commands.iter().filter(|command| wanted(command)).count();
    let pushed = count(|command| matches!(command, PaintCommand::PushClip { .. }));
    assert_eq!(pushed, count(|command| matches!(command, PaintCommand::PopClip { .. })));
    // Each wrapper's clip once for what is in flow inside it, once for the layers.
    assert!((60..=120).contains(&pushed), "{pushed} clips");
    assert_eq!(count(|command| matches!(command, PaintCommand::Fill { .. })), 2_000);
    LAYERS_BY_WALKS.with(|walks| walks.set(true));
    // A walk for each layer asks for 60 clips pushed and popped for each box: refused, its walk stopped at the budget.
    let walked = document.paint(&mut DisplayList::default());
    LAYERS_BY_WALKS.with(|walks| walks.set(false));
    assert!(walked.over_budget && walked.commands == document.command_budget().others + 1, "{walked:?}");
    assert!(list.commands.len() * 10 < document.command_budget().others);
}

/// Document ABI 45: a box the host marks as a stacking context (`isolation: isolate`, opacity, a filter...:
/// `Style::stacking_context`) is one, as a sticky box is: a positioned box with z-index auto holding a cover of
/// z-index -1 and one of 1, then a sibling of z-index 0. Unmarked, the covers are the root context's: the negative one
/// under the box's background, the positive one over the sibling. Marked or sticky, the box is a context of z-index 0: both stay
/// in it, after its background, under the later sibling. Hit-testing follows: the positive cover is under the sibling
/// at the point they share once the box is a context.
#[test]
fn a_marked_or_sticky_box_is_a_stacking_context() {
    use crate::flex::Position;
    for (marked, position, contained) in [
        (false, Position::Relative, false),
        (true, Position::Relative, true),
        (false, Position::Sticky, true),
        (true, Position::Static, true),
    ] {
        let (mut document, _) = document();
        let mut root = sized(400.0, 400.0);
        root.layout.display = Display::Block;
        root.rgba = 0x1111_11ff;
        let mut boxed = sized(100.0, 100.0);
        boxed.layout.position = position;
        boxed.rgba = 0x2222_22ff;
        boxed.stacking_context = marked;
        let cover = |z: i32, rgba: u32| {
            let mut style = sized(100.0, 100.0);
            style.layout.position = Position::Absolute;
            style.layout.inset =
                EdgeLengths { left: Length::Points(0.0), top: Length::Points(0.0), ..EdgeLengths::AUTO };
            style.z_index = Some(z);
            style.rgba = rgba;
            style
        };
        let mut sibling = sized(100.0, 100.0);
        sibling.layout.position = Position::Relative;
        sibling.layout.margin.top = Length::Points(-100.0);
        sibling.z_index = Some(0);
        sibling.rgba = 0x5555_55ff;
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), boxed),
                insert(Some(1), cover(-1, 0x3333_33ff)),
                insert(Some(1), cover(1, 0x4444_44ff)),
                insert(Some(0), sibling),
            ],
            "",
        );
        let [body, boxed, under, over, sibling] = ids[..] else { panic!("{ids:?}") };
        let fills: Vec<NodeId> = document
            .display_list()
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Fill { node, .. } => Some(node),
                _ => None,
            })
            .collect();
        let label = format!("marked {marked}, {position:?}");
        if contained {
            assert_eq!(fills, [body, boxed, under, over, sibling], "{label}");
        } else {
            assert_eq!(fills, [body, under, boxed, sibling, over], "{label}");
        }
        assert_eq!(drawn(&document.display_list()), reference(&document), "{label}");
        let hit = document.hit_test(50.0, 50.0);
        assert_eq!(hit, Some(if contained { sibling } else { over }), "{label}");
    }
}

/// Documents that never say static, or always do, and set no z-index paint in tree order, as before.
#[test]
fn documents_without_mixed_positions_paint_in_tree_order() {
    use crate::flex::Position;
    for position in [Position::Relative, Position::Static] {
        let (mut document, _) = document();
        let boxed = |rgba: u32| {
            let mut style = sized(50.0, 50.0);
            style.layout.position = position;
            style.rgba = rgba;
            style.layout.overflow = Overflow::Hidden;
            style
        };
        let ids = apply(
            &mut document,
            &[
                insert(None, boxed(1)),
                insert(Some(0), boxed(2)),
                insert(Some(1), boxed(3)),
                insert(Some(0), boxed(4)),
            ],
            "",
        );
        let nodes: Vec<(NodeId, bool)> = document
            .display_list()
            .commands
            .iter()
            .map(|command| match *command {
                PaintCommand::Fill { node, .. } => (node, true),
                PaintCommand::PushClip { node, .. } | PaintCommand::PopClip { node } => {
                    (node, false)
                }
                ref other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            nodes,
            [
                (ids[0], true),
                (ids[0], false),
                (ids[1], true),
                (ids[1], false),
                (ids[2], true),
                (ids[1], false),
                (ids[3], true),
                (ids[0], false),
            ],
            "{position:?}"
        );
    }
}

/// An inline formatting context: a block with its font's strut holds a text run, an inline-block, another run, a
/// forced break and a last run. They share line boxes on one baseline; the runs' text is set in the lines.
#[test]
fn a_block_lays_inline_boxes_out_in_lines() {
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let inline = |style: Style| {
        let mut style = style;
        style.layout.display = Display::Block;
        style.layout.inline = true;
        style.layout.shrink = 1.0;
        style
    };
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let first = inline(text_leaf(Style::default(), font, &mut text, "ab cd"));
    let mut boxed = sized(20.0, 30.0);
    boxed.layout.display = Display::FlowRoot;
    boxed.layout.inline = true;
    boxed.rgba = 0x0000_ffff;
    let second = inline(text_leaf(Style::default(), font, &mut text, " ef"));
    let mut line_break = inline(Style::default());
    line_break.line_break = true;
    let last = inline(text_leaf(Style::default(), font, &mut text, "gh"));
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), first),
            insert(Some(0), boxed),
            insert(Some(0), second),
            insert(Some(0), line_break),
            insert(Some(0), last),
        ],
        &text,
    );
    let rects = document.snapshot().rects.to_vec();
    let rect_of = |index: usize| {
        let rect = rects.iter().find(|rect| rect.id == ids[index]).unwrap();
        (rect.x, rect.y, rect.width, rect.height)
    };
    // Line 1: the box rises 30 above the baseline, the text and the strut 13 (and go 5 below): 35 tall, baseline 30.
    // "ab cd" (36), the box right after it (no space between), then a space and "ef". Line 2 is the strut's 18.
    assert_eq!(rect_of(0), (0.0, 0.0, 300.0, 53.0));
    assert_eq!(rect_of(1), (0.0, 18.0, 36.0, 16.0));
    assert_eq!(rect_of(2), (36.0, 0.0, 20.0, 30.0));
    assert_eq!(rect_of(3), (60.0, 18.0, 16.0, 16.0));
    assert_eq!(rect_of(5), (0.0, 36.0, 16.0, 16.0));
    let list = document.display_list();
    let lines: Vec<(NodeId, PaintRect, f64)> = list
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Text {
                node,
                line,
                baseline,
                ..
            } => Some((node, line, baseline)),
            _ => None,
        })
        .collect();
    // " ef"'s run covers its space (from 56: `Sink::space`), its decorations drawn under it as Edge draws them.
    assert_eq!(
        lines,
        [
            (ids[1], rect(0.0, 17.0, 36.0, 18.0), 30.0),
            (ids[3], rect(56.0, 17.0, 20.0, 18.0), 30.0),
            (ids[5], rect(0.0, 35.0, 16.0, 18.0), 48.0),
        ]
    );
    let xs: Vec<f64> = list.glyphs.iter().map(|glyph| glyph.x).collect();
    assert_eq!(xs, [0.0, 8.0, 20.0, 28.0, 60.0, 68.0, 0.0, 8.0]);
    // The inline-block is painted as a box.
    assert!(list.commands.iter().any(|command| matches!(
        command,
        PaintCommand::Fill { node, rect: area, .. } if *node == ids[2] && *area == rect(36.0, 0.0, 20.0, 30.0)
    )));
    // A narrower block breaks the first line before the box and after it.
    let mut narrow = Style::default();
    narrow.layout.width = Length::Points(40.0);
    apply(&mut document, &[patch(ids[0], fields::WIDTH, narrow)], "");
    let rects = document.snapshot().rects.to_vec();
    let rect_of = |index: usize| {
        let rect = rects.iter().find(|rect| rect.id == ids[index]).unwrap();
        (rect.x, rect.y, rect.width, rect.height)
    };
    // "ab cd" (36) alone; the box with " ef" would be 40 wide: "ef" goes on, overflowing? No: 20 + 4 + 16 = 40 fits.
    assert_eq!(rect_of(2), (0.0, 18.0, 20.0, 30.0));
    assert_eq!(rect_of(3), (24.0, 36.0, 16.0, 16.0));
}

/// An inline-level copy of `style`: `display: inline`, or `inline-block` over `FlowRoot`.
fn inline_level(style: Style) -> Style {
    let mut style = style;
    if style.layout.display == Display::Flex {
        style.layout.display = Display::Block;
    }
    style.layout.inline = true;
    style
}

/// A paragraph: "ab cd", a 20 x 30 inline-block right after it, " ef", a break and "gh".
fn paragraph(
    operations: &mut Vec<Mutation>,
    parent: usize,
    font: u32,
    text: &mut String,
    strut: bool,
) {
    use crate::retained::Strut;
    let mut block = Style::default();
    block.layout.display = Display::Block;
    block.layout.align_items = Align::FlexStart;
    block.strut = strut.then_some(Strut { font, style: SET });
    operations.push(insert(Some(parent), block));
    let at = operations.len() - 1;
    operations.push(insert(
        Some(at),
        inline_level(text_leaf(Style::default(), font, text, "ab cd")),
    ));
    let mut boxed = sized(20.0, 30.0);
    boxed.layout.display = Display::FlowRoot;
    boxed.rgba = 0x0000_ffff;
    operations.push(insert(Some(at), inline_level(boxed)));
    operations.push(insert(
        Some(at),
        inline_level(text_leaf(Style::default(), font, text, " ef")),
    ));
    let mut line_break = inline_level(Style::default());
    line_break.line_break = true;
    operations.push(insert(Some(at), line_break));
    operations.push(insert(
        Some(at),
        inline_level(text_leaf(Style::default(), font, text, "gh")),
    ));
}

/// A block's intrinsic sizes come from its lines: its max-content width is its longest line, its min-content width
/// its widest unbreakable piece (a word, or the inline-block: a line may break on either side of it).
#[test]
fn a_block_of_inline_content_sizes_to_its_lines() {
    let (mut document, font) = document();
    let mut text = String::new();
    let mut row = sized(400.0, 400.0);
    row.layout.align_items = Align::FlexStart;
    let mut operations = vec![insert(None, row)];
    paragraph(&mut operations, 0, font, &mut text, false);
    let ids = apply(&mut document, &operations, &text);
    let size_of = |document: &UiDocument| {
        let rects = document.snapshot().rects.to_vec();
        let rect = rects.iter().find(|rect| rect.id == ids[1]).unwrap();
        (rect.width, rect.height)
    };
    // Max-content: "ab cd" (36), the box (20), " ef" (20); then "gh". No strut: line 1 is the box's 30 above the
    // baseline and the text's 5 below, line 2 the text's 18.
    assert_eq!(size_of(&document), (76.0, 53.0));
    // In a row too narrow for anything, the flex item keeps its automatic minimum size, the min-content width: the
    // box (20) is the widest piece; one word, the box or "ef" per line.
    let mut narrow = Style::default();
    narrow.layout.width = Length::Points(10.0);
    let mut shrinking = Style::default();
    shrinking.layout.shrink = 1.0;
    apply(
        &mut document,
        &[
            patch(ids[0], fields::WIDTH, narrow),
            patch(ids[1], fields::SHRINK, shrinking),
        ],
        "",
    );
    assert_eq!(size_of(&document), (20.0, 18.0 + 18.0 + 30.0 + 18.0 + 18.0));
}

/// The new style rules: a break is a bare leaf, and a strut's font is one of the document's.
#[test]
fn breaks_and_struts_are_validated() {
    use crate::retained::Strut;
    let (mut document, font) = document();
    let root = apply(&mut document, &[insert(None, sized(100.0, 100.0))], "")[0];
    let revision = document.document_revision();
    let mut line_break = inline_level(Style::default());
    line_break.line_break = true;
    let mut text = String::new();
    let failure = document
        .apply_batch_text(
            revision,
            &[
                Mutation::Insert {
                    parent: Some(NodeRef::Existing(root)),
                    before: None,
                    style: line_break,
                },
                insert(
                    Some(0),
                    inline_level(text_leaf(Style::default(), font, &mut text, "a")),
                ),
            ],
            &text,
            Some(&mut Host),
        )
        .unwrap_err();
    assert_eq!(failure, RetainedError::InvalidStyle);
    let mut block = Style::default();
    block.layout.display = Display::Block;
    block.strut = Some(Strut {
        font: font + 1,
        style: SET,
    });
    let failure = document
        .apply_batch_text(
            revision,
            &[Mutation::Insert {
                parent: Some(NodeRef::Existing(root)),
                before: None,
                style: block,
            }],
            "",
            Some(&mut Host),
        )
        .unwrap_err();
    assert_eq!(failure, RetainedError::InvalidFont);
    // Alignment alone (font 0) needs no font.
    block.strut = Some(Strut {
        font: 0,
        style: TextStyle {
            align: crate::text::TextAlign::Center,
            align_last: Default::default(),
            justify: Default::default(),
            ..TextStyle::default()
        },
    });
    apply(
        &mut document,
        &[Mutation::Insert {
            parent: Some(NodeRef::Existing(root)),
            before: None,
            style: block,
        }],
        "",
    );
}

/// Laying lines out again (at three widths) and painting them allocate nothing once warm.
#[test]
fn inline_content_lays_out_and_paints_without_allocating() {
    let (mut document, font) = document();
    // The test-only commit verifier allocates (it lays the document out again from scratch).
    document.verify_commits = false;
    let mut text = String::new();
    let mut root = sized(300.0, 4000.0);
    root.layout.display = Display::Block;
    let mut operations = vec![insert(None, root)];
    for index in 0..60 {
        let at = operations.len();
        paragraph(&mut operations, 0, font, &mut text, index % 2 == 0);
        // And an inline box with padding and a background around "ij", whose fragments are painted.
        let mut boxed = inline_level(Style::default());
        boxed.layout.padding = padding(Length::Points(2.0));
        boxed.rgba = 0xff00_00ff;
        operations.push(insert(Some(at), boxed));
        let boxed = operations.len() - 1;
        operations.push(insert(
            Some(boxed),
            inline_level(text_leaf(Style::default(), font, &mut text, "ij")),
        ));
        // And an inline-block of two lines, on its last one (its last baseline in the pool).
        let mut two = Style::default();
        two.layout.display = Display::FlowRoot;
        two.layout.inline = true;
        two.layout.width = Length::Points(20.0);
        operations.push(insert(Some(at), two));
        let two = operations.len() - 1;
        operations.push(insert(Some(two), block_text(font, &mut text, "kl mn")));
    }
    let root = apply(&mut document, &operations, &text)[0];
    let widths = [300.0, 50.0, 25.0];
    let mut bounded = Bounded {
        commands: Vec::with_capacity(4096),
        glyphs: Vec::with_capacity(8192),
    };
    let run = |document: &mut UiDocument, bounded: &mut Bounded| {
        for width in widths {
            let mut style = Style::default();
            style.layout.width = Length::Points(width);
            let revision = document.document_revision();
            document
                .apply_batch_text(
                    revision,
                    &[patch(root, fields::WIDTH, style)],
                    "",
                    Some(&mut Host),
                )
                .unwrap();
            bounded.commands.clear();
            bounded.glyphs.clear();
            document.paint(bounded);
        }
    };
    for _ in 0..4 {
        run(&mut document, &mut bounded);
    }
    let before = allocations();
    for _ in 0..10 {
        run(&mut document, &mut bounded);
    }
    assert_eq!(allocations(), before);
    // 60 paragraphs of 14 letters, set at the last width (25: a word per line).
    assert_eq!(bounded.glyphs.len(), 60 * 14);
    // Each paragraph's box paints one fragment.
    let fills = bounded
        .commands
        .iter()
        .filter(|command| {
            matches!(
                command,
                PaintCommand::Fill {
                    rgba: 0xff00_00ff,
                    ..
                }
            )
        })
        .count();
    assert_eq!(fills, 60);
}

/// An inline box with margins (3), borders (1) and padding (2) left and right, a background and its own font: its edges
/// take room on the lines it starts and ends on, its fragments are painted before the text with the borders of the
/// edges they hold, and its text is set once (by its container's lines, not by the box).
#[test]
fn an_inline_box_paints_its_fragments_and_its_text_once() {
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut boxed = inline_level(Style::default());
    boxed.layout.margin = EdgeLengths {
        left: Length::Points(3.0),
        right: Length::Points(3.0),
        ..padding(Length::Points(0.0))
    };
    boxed.layout.border = edges(1.0);
    boxed.layout.padding = padding(Length::Points(2.0));
    boxed.rgba = 0xff00_00ff;
    boxed.border_rgba = INK;
    boxed.strut = Some(Strut { font, style: SET });
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(
                Some(0),
                inline_level(text_leaf(Style::default(), font, &mut text, "ab ")),
            ),
            insert(Some(0), boxed),
            insert(
                Some(2),
                inline_level(text_leaf(Style::default(), font, &mut text, "cd ef")),
            ),
            insert(
                Some(0),
                inline_level(text_leaf(Style::default(), font, &mut text, "gh")),
            ),
        ],
        &text,
    );
    let rect_of = |document: &UiDocument, index: usize| {
        let rects = document.snapshot().rects.to_vec();
        let rect = rects.iter().find(|rect| rect.id == ids[index]).unwrap();
        (rect.x, rect.y, rect.width, rect.height)
    };
    let fragments = |document: &UiDocument| {
        let list = document.display_list();
        let fills: Vec<PaintRect> = list
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Fill { node, rect, .. } if node == ids[2] => Some(rect),
                _ => None,
            })
            .collect();
        let borders: Vec<(PaintRect, Edges)> = list
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Border {
                    node, rect, widths, ..
                } if node == ids[2] => Some((rect, widths)),
                _ => None,
            })
            .collect();
        let texts = list
            .commands
            .iter()
            .filter(|command| matches!(command, PaintCommand::Text { .. }))
            .count();
        (fills, borders, texts)
    };
    // "ab" (16), a space (4), the start edge (6: its border box from 23), "cd" (26), a space, "ef" (46), the end edge
    // (6: its border box to 65), "gh" (68). The box's content area (16, baseline 13) within its padding and borders
    // rises above the line's top.
    assert_eq!(rect_of(&document, 0), (0.0, 0.0, 300.0, 18.0));
    assert_eq!(rect_of(&document, 2), (23.0, -2.0, 42.0, 22.0));
    assert_eq!(rect_of(&document, 3), (26.0, 1.0, 36.0, 16.0));
    assert_eq!(rect_of(&document, 4), (68.0, 1.0, 16.0, 16.0));
    let (fills, borders, texts) = fragments(&document);
    assert_eq!(fills, [rect(23.0, -2.0, 42.0, 22.0)]);
    assert_eq!(borders, [(rect(23.0, -2.0, 42.0, 22.0), edges(1.0))]);
    assert_eq!(texts, 3);

    // At 50, "ef", the end edge and "gh" go to the next line: two fragments, the first with the left border, the
    // second with the right one.
    let mut narrow = Style::default();
    narrow.layout.width = Length::Points(50.0);
    apply(&mut document, &[patch(ids[0], fields::WIDTH, narrow)], "");
    assert_eq!(rect_of(&document, 0), (0.0, 0.0, 50.0, 36.0));
    assert_eq!(rect_of(&document, 2), (0.0, -2.0, 42.0, 40.0));
    assert_eq!(rect_of(&document, 4), (22.0, 19.0, 16.0, 16.0));
    let (fills, borders, texts) = fragments(&document);
    assert_eq!(
        fills,
        [rect(23.0, -2.0, 19.0, 22.0), rect(0.0, 16.0, 19.0, 22.0)]
    );
    assert_eq!(
        borders,
        [
            (
                rect(23.0, -2.0, 19.0, 22.0),
                Edges {
                    right: 0.0,
                    ..edges(1.0)
                }
            ),
            (
                rect(0.0, 16.0, 19.0, 22.0),
                Edges {
                    left: 0.0,
                    ..edges(1.0)
                }
            ),
        ]
    );
    // "ab", "cd", "ef" and "gh".
    assert_eq!(texts, 4);
}

/// Patching a block-level box's alignment (`fields::ALIGN_SELF`) changes its `justify-self` too, and a block
/// container's (`fields::ALIGN_ITEMS`) its `justify-items`.
#[test]
fn patches_carry_justify_self_and_justify_items() {
    use crate::flex::{Justify, JustifyAlign};
    let (mut document, _) = document();
    let mut block = sized(100.0, 100.0);
    block.layout.display = Display::Block;
    let ids = apply(
        &mut document,
        &[insert(None, block), insert(Some(0), sized(40.0, 10.0))],
        "",
    );
    let x_of = |document: &UiDocument| {
        let rects = document.snapshot().rects.to_vec();
        rects.iter().find(|rect| rect.id == ids[1]).unwrap().x
    };
    assert_eq!(x_of(&document), 0.0);
    let center = |value: Justify| JustifyAlign { value, safe: false };
    let mut items = sized(100.0, 100.0);
    items.layout.justify_items = center(Justify::End);
    apply(
        &mut document,
        &[patch(ids[0], fields::ALIGN_ITEMS, items)],
        "",
    );
    assert_eq!(x_of(&document), 60.0);
    let mut own = sized(40.0, 10.0);
    own.layout.justify_self = center(Justify::Center);
    apply(&mut document, &[patch(ids[1], fields::ALIGN_SELF, own)], "");
    assert_eq!(x_of(&document), 30.0);
}

/// `vertical-align` through the document: an inline-block in the middle and superscript text grow the line, the
/// layout's boxes and the painted baselines agree, and patching the alignment (with the align-self mask) lays the line
/// out again.
#[test]
fn vertical_align_moves_inline_boxes_in_the_document() {
    use crate::flex::VerticalAlign;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut middle = sized(20.0, 10.0);
    middle.layout.display = Display::FlowRoot;
    middle.layout.vertical_align = VerticalAlign::Middle;
    let mut sup = inline_level(text_leaf(Style::default(), font, &mut text, "cd"));
    sup.layout.vertical_align = VerticalAlign::Super;
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(
                Some(0),
                inline_level(text_leaf(Style::default(), font, &mut text, "ab")),
            ),
            insert(Some(0), inline_level(middle)),
            insert(Some(0), sup),
        ],
        &text,
    );
    let round = |value: f64| (value * 1e9).round() / 1e9;
    let rect_of = |document: &UiDocument, index: usize| {
        let rects = document.snapshot().rects.to_vec();
        let rect = rects.iter().find(|rect| rect.id == ids[index]).unwrap();
        (
            round(rect.x),
            round(rect.y),
            round(rect.width),
            round(rect.height),
        )
    };
    let baselines = |document: &UiDocument| -> Vec<f64> {
        document
            .display_list()
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Text { baseline, .. } => Some(round(baseline)),
                _ => None,
            })
            .collect()
    };
    // The superscript (raised 16 / 3 in 64ths, truncated, and 1: 405 64ths) sets the line's ascent; the inline-block's
    // middle sits 4 above the baseline (its baseline 1 below it).
    let raise = 405.0 / 64.0;
    let baseline = 13.0 + raise;
    assert_eq!(
        rect_of(&document, 0),
        (0.0, 0.0, 300.0, round(baseline + 5.0))
    );
    assert_eq!(
        rect_of(&document, 1),
        (0.0, round(baseline - 12.0), 16.0, 16.0)
    );
    assert_eq!(
        rect_of(&document, 2),
        (16.0, round(baseline + 1.0 - 10.0), 20.0, 10.0)
    );
    assert_eq!(rect_of(&document, 3), (36.0, 1.0, 16.0, 16.0));
    assert_eq!(baselines(&document), [round(baseline), 13.0]);
    // Back on the baseline: the line is the strut's 18 again.
    let mut plain = Style::default();
    plain.layout.vertical_align = VerticalAlign::Baseline;
    apply(
        &mut document,
        &[patch(ids[3], fields::ALIGN_SELF, plain)],
        "",
    );
    assert_eq!(rect_of(&document, 0), (0.0, 0.0, 300.0, 18.0));
    assert_eq!(rect_of(&document, 2), (16.0, 4.0, 20.0, 10.0));
    assert_eq!(baselines(&document), [13.0, 13.0]);
}

/// A text area's value, `pre-wrap`, set by its container's lines and on its own: one `Text` command a line, its
/// empty line included, each at its line's height.
#[test]
fn a_pre_wrap_value_keeps_its_lines_in_the_document() {
    use crate::retained::Strut;
    use crate::text::WhiteSpace;
    let (mut document, font) = document();
    let mut text = String::new();
    let pre_wrap = |style: Style| {
        let mut style = style;
        style.text.as_mut().unwrap().style.white_space = WhiteSpace::PreWrap;
        style
    };
    let mut field = sized(200.0, 0.0);
    field.layout.display = Display::Block;
    field.layout.height = Length::Auto;
    field.strut = Some(Strut { font, style: SET });
    let mut alone = sized(200.0, 0.0);
    alone.layout.height = Length::Auto;
    let ids = apply(
        &mut document,
        &[
            insert(None, sized(400.0, 400.0)),
            insert(Some(0), field),
            insert(
                Some(1),
                inline_level(pre_wrap(text_leaf(
                    Style::default(),
                    font,
                    &mut text,
                    "ab\n\n  cd",
                ))),
            ),
            insert(
                Some(0),
                pre_wrap(text_leaf(alone, font, &mut text, "ab\n\n  cd")),
            ),
        ],
        &text,
    );
    let height_of = |index: usize| {
        let rects = document.snapshot().rects.to_vec();
        rects
            .iter()
            .find(|rect| rect.id == ids[index])
            .unwrap()
            .height
    };
    assert_eq!(height_of(1), 54.0);
    assert_eq!(height_of(3), 54.0);
    let list = document.display_list();
    let lines = |node: NodeId| -> Vec<(f64, u32)> {
        list.commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Text {
                    node: of,
                    baseline,
                    glyph_count,
                    ..
                } if of == node => Some((baseline, glyph_count)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(lines(ids[2]), [(13.0, 2), (31.0, 0), (49.0, 2)]);
    assert_eq!(lines(ids[3]), [(13.0, 2), (31.0, 0), (49.0, 2)]);
    // "cd" is indented by its two kept spaces in both.
    let xs: Vec<f64> = list.glyphs.iter().map(|glyph| glyph.x).collect();
    assert_eq!(xs, [0.0, 8.0, 8.0, 16.0, 200.0, 208.0, 208.0, 216.0]);
}

/// An inline box with a font of its own is as tall as its content area, however tall what it holds is, and as wide as
/// what it holds (Chromium's bounding box of `<a>ab <img></a>`).
#[test]
fn an_inline_box_is_as_tall_as_its_font() {
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut link = inline_level(Style::default());
    link.strut = Some(Strut { font, style: SET });
    let mut image = sized(100.0, 50.0);
    image.layout.display = Display::FlowRoot;
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), link),
            insert(
                Some(1),
                inline_level(text_leaf(Style::default(), font, &mut text, "ab ")),
            ),
            insert(Some(1), inline_level(image)),
        ],
        &text,
    );
    let rect_of = |index: usize| {
        let rects = document.snapshot().rects.to_vec();
        let rect = rects.iter().find(|rect| rect.id == ids[index]).unwrap();
        (rect.x, rect.y, rect.width, rect.height)
    };
    // The image sits on the baseline (its bottom): the line is 50 above the baseline and 5 below.
    assert_eq!(rect_of(0), (0.0, 0.0, 300.0, 55.0));
    assert_eq!(rect_of(3), (20.0, 0.0, 100.0, 50.0));
    // The link: from "ab" to the image's right, its font's content area (12 above the baseline, 4 below).
    assert_eq!(rect_of(1), (0.0, 38.0, 120.0, 16.0));
}

/// Empty pieces where Chromium puts them: an empty inline box on no line at the aligned start of an empty line, one
/// between words where the line puts it (its font's height), a `<br>`'s box at the end of its line's text; an
/// inline box with a width and a height is an inline box all the same (they do not apply to it, CSS 2.1 §10.2 and
/// §10.5; Edge 158, WPT CSS2 `width-applies-to-008`, `height-applies-to-008`: an empty `display: inline` div of
/// 1in by 1in leaves no box and no line), while an inline-block has its size.
#[test]
fn empty_boxes_breaks_and_sized_leaves_in_lines() {
    use crate::retained::Strut;
    use crate::text::TextAlign;
    let (mut document, font) = document();
    let mut text = String::new();
    let with_font = |style: Style| Style {
        strut: Some(Strut { font, style: SET }),
        ..style
    };
    let block = |align: TextAlign| {
        let mut block = sized(300.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut {
            font,
            style: TextStyle { align, ..SET },
        });
        block
    };
    let mut line_break = with_font(inline_level(Style::default()));
    line_break.line_break = true;
    let mut root = sized(400.0, 400.0);
    root.layout.display = Display::Block;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            // 1, 2: a centered block with only an empty span.
            insert(Some(0), block(TextAlign::Center)),
            insert(Some(1), with_font(inline_level(Style::default()))),
            // 3 to 7: "ab", an empty span, "cd", then a sized empty inline box.
            insert(Some(0), block(TextAlign::Start)),
            insert(
                Some(3),
                inline_level(text_leaf(Style::default(), font, &mut text, "ab")),
            ),
            insert(Some(3), with_font(inline_level(Style::default()))),
            insert(
                Some(3),
                inline_level(text_leaf(Style::default(), font, &mut text, "cd")),
            ),
            insert(Some(3), inline_level(sized(30.0, 10.0))),
            // 8 to 10: "one", a break, "two".
            insert(Some(0), block(TextAlign::Start)),
            insert(
                Some(8),
                inline_level(text_leaf(Style::default(), font, &mut text, "one")),
            ),
            insert(Some(8), line_break),
            insert(
                Some(8),
                inline_level(text_leaf(Style::default(), font, &mut text, "two")),
            ),
            // 12 to 14: a block with only a sized empty inline box; one with only a sized inline-block.
            insert(Some(0), block(TextAlign::Start)),
            insert(Some(12), with_font(inline_level(sized(96.0, 96.0)))),
            insert(Some(0), block(TextAlign::Start)),
            insert(Some(14), {
                let mut atomic = inline_level(sized(96.0, 96.0));
                atomic.layout.display = Display::FlowRoot;
                atomic
            }),
        ],
        &text,
    );
    let rects = document.snapshot().rects.to_vec();
    let rect_of = |index: usize| {
        let rect = rects.iter().find(|rect| rect.id == ids[index]).unwrap();
        (rect.x, rect.y, rect.width, rect.height)
    };
    // No line: the block is empty, the span at its middle with no size (Edge: 0 x 0 at x 150).
    assert_eq!(rect_of(1), (0.0, 0.0, 300.0, 0.0));
    assert_eq!(rect_of(2), (150.0, 0.0, 0.0, 0.0));
    // Between "ab" and "cd" (glued): at 16, on the baseline (13).
    assert_eq!(rect_of(3), (0.0, 0.0, 300.0, 18.0));
    assert_eq!(rect_of(5), (16.0, 1.0, 0.0, 16.0));
    assert_eq!(rect_of(6), (16.0, 1.0, 16.0, 16.0));
    // The sized inline box: an empty inline box right after "cd", on the baseline (it has no font).
    assert_eq!(rect_of(7), (32.0, 13.0, 0.0, 0.0));
    // The break: after "one" (24), its font's content area; "two" on the next line.
    assert_eq!(rect_of(8), (0.0, 18.0, 300.0, 36.0));
    assert_eq!(rect_of(10), (24.0, 19.0, 0.0, 16.0));
    assert_eq!(rect_of(11), (0.0, 37.0, 24.0, 16.0));
    // The sized inline box alone: no line, no size; the inline-block: its size.
    assert_eq!(rect_of(12), (0.0, 54.0, 300.0, 0.0));
    assert_eq!(rect_of(13), (0.0, 54.0, 0.0, 0.0));
    assert_eq!(rect_of(15), (0.0, 54.0, 96.0, 96.0));
}

/// A collapsible space after start edges alone is at its line's start and takes no room, whatever the edges' padding
/// (Edge 158, WPT CSS2 `inlines-016`: `<span> XX</span>` with a left padding of 1em is as wide as the padding and
/// the two letters); after a word, it stays.
#[test]
fn a_space_after_a_padded_start_edge_is_at_the_line_s_start() {
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let block = || {
        let mut block = sized(300.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        block
    };
    let span = || {
        let mut span = inline_level(Style::default());
        span.layout.padding.left = Length::Points(40.0);
        span.strut = Some(Strut { font, style: SET });
        span
    };
    let mut root = sized(400.0, 400.0);
    root.layout.display = Display::Block;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), block()),
            insert(Some(1), span()),
            insert(Some(2), inline_level(text_leaf(Style::default(), font, &mut text, " cd"))),
            insert(Some(0), block()),
            insert(Some(4), inline_level(text_leaf(Style::default(), font, &mut text, "ab"))),
            insert(Some(4), span()),
            insert(Some(6), inline_level(text_leaf(Style::default(), font, &mut text, " cd"))),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[2].0, rects[2].2), (0.0, 56.0));
    assert_eq!((rects[3].0, rects[3].2), (40.0, 16.0));
    // After "ab": the padding, the space (4) and the letters.
    assert_eq!((rects[6].0, rects[6].2), (16.0, 60.0));
}

/// A table's parts, built as a host sends them: the operations and the text, each node's index its insert's.
struct Tables {
    operations: Vec<Mutation>,
    text: String,
    font: u32,
}

impl Tables {
    fn new(font: u32, width: f64) -> Tables {
        let mut root = sized(width, 400.0);
        root.layout.display = Display::Block;
        Tables {
            operations: vec![insert(None, root)],
            text: String::new(),
            font,
        }
    }

    fn add(&mut self, parent: usize, style: Style) -> usize {
        self.operations.push(insert(Some(parent), style));
        self.operations.len() - 1
    }

    fn table(&mut self, parent: usize, spacing: f64) -> usize {
        let mut table = Style::default();
        table.layout.display = Display::Table;
        table.layout.table.spacing_x = spacing;
        table.layout.table.spacing_y = spacing;
        self.add(parent, table)
    }

    fn part(&mut self, parent: usize, display: Display) -> usize {
        let mut style = Style::default();
        style.layout.display = display;
        self.add(parent, style)
    }

    /// A cell holding a text leaf (its spans 0 are 1).
    fn cell(&mut self, row: usize, words: &str, columns: u32, rows: u32) -> usize {
        let mut cell = Style::default();
        cell.layout.display = Display::TableCell;
        cell.layout.table.column_span = columns;
        cell.layout.table.row_span = rows;
        let index = self.add(row, cell);
        let mut leaf = Style::default();
        leaf.layout.display = Display::Block;
        let leaf = text_leaf(leaf, self.font, &mut self.text, words);
        self.add(index, leaf);
        index
    }
}

fn table_rects(tables: &Tables) -> (UiDocument, Vec<NodeId>) {
    let (mut document, _) = document();
    let ids = apply(&mut document, &tables.operations, &tables.text);
    (document, ids)
}

fn rect_in(document: &UiDocument, ids: &[NodeId], index: usize) -> (f64, f64, f64, f64) {
    let rects = document.snapshot().rects.to_vec();
    let rect = rects.iter().find(|rect| rect.id == ids[index]).unwrap();
    (rect.x, rect.y, rect.width, rect.height)
}

/// The style of the node inserted at `index`.
fn table_style(tables: &mut Tables, index: usize) -> &mut flex::Style {
    match &mut tables.operations[index] {
        Mutation::Insert { style, .. } => &mut style.layout,
        _ => unreachable!(),
    }
}

/// A table's last baseline is its last row's, its first baseline its first row's (Chromium 152, probed: two rows of
/// cells 50 high aligned to their tops, each row's baseline at its bottom). Beside a block 10 high in a flex row lined
/// up by last baselines, the block ends at the second row's bottom, 100 down: with a caption 20 high below the rows
/// too, and the table in a grid or in a block; by first baselines, at the first row's, 50 down; an inline table sits
/// on its line by its first row's too.
#[test]
fn a_table_s_last_baseline_is_its_last_row_s() {
    use crate::flex::VerticalAlign;
    // In a flex row aligned `align` (none: an inline table on a line), the table in a box of `holder`: where the block
    // beside it is.
    let laid = |align: Option<Align>, holder: Option<Display>, caption: bool| {
        let (_, font) = document();
        let mut tables = Tables::new(font, 400.0);
        let parent = match align {
            Some(align) => {
                let mut row = sized(300.0, 0.0);
                row.layout.height = Length::Auto;
                row.layout.align_items = align;
                tables.add(0, row)
            }
            None => 0,
        };
        // (On a line, an inline-block: `flow-root`, inline.)
        let mut beside = sized(10.0, 10.0);
        beside.layout.display = if align.is_none() { Display::FlowRoot } else { Display::Block };
        beside.layout.inline = align.is_none();
        let beside = tables.add(parent, beside);
        let parent = holder.map_or(parent, |display| tables.part(parent, display));
        let table = tables.table(parent, 0.0);
        table_style(&mut tables, table).inline = align.is_none();
        if caption {
            let caption = tables.part(table, Display::TableCaption);
            table_style(&mut tables, caption).table.caption_bottom = true;
            let mut block = sized(20.0, 20.0);
            block.layout.display = Display::Block;
            tables.add(caption, block);
        }
        for _ in 0..2 {
            let row = tables.part(table, Display::TableRow);
            cell_with_block(&mut tables, row, VerticalAlign::Top, 50.0, 10.0);
        }
        let (document, ids) = table_rects(&tables);
        (rect_in(&document, &ids, table).3, rect_in(&document, &ids, beside).1)
    };
    assert_eq!(laid(Some(Align::LastBaseline), None, false), (100.0, 90.0));
    assert_eq!(laid(Some(Align::LastBaseline), None, true), (120.0, 90.0));
    assert_eq!(laid(Some(Align::LastBaseline), Some(Display::Grid), false), (100.0, 90.0));
    assert_eq!(laid(Some(Align::LastBaseline), Some(Display::Block), false), (100.0, 90.0));
    assert_eq!(laid(Some(Align::Baseline), None, false), (100.0, 40.0));
    assert_eq!(laid(None, None, false), (100.0, 40.0));
}

/// A cell that holds no box takes no part in its row's baseline: an empty cell 26 high beside a line of text makes a
/// row 26 high (not the text's ascent above the empty cell's 26).
#[test]
fn an_empty_cell_does_not_set_its_rows_baseline() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let row = tables.part(table, Display::TableRow);
    let empty = tables.part(row, Display::TableCell);
    table_style(&mut tables, empty).height = Length::Points(26.0);
    let ab = tables.cell(row, "ab", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(row), (0.0, 0.0, 16.0, 26.0));
    assert_eq!(at(empty), (0.0, 0.0, 0.0, 26.0));
    assert_eq!(at(ab), (0.0, 0.0, 16.0, 26.0));
}

/// A table's baseline is its first row's, the top of a row without cells: in a cell beside a line of text, a table of
/// one empty row 16 high hangs from the text's baseline.
#[test]
fn a_table_of_an_empty_row_has_its_top_as_baseline() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let row = tables.part(table, Display::TableRow);
    let holder = tables.part(row, Display::TableCell);
    let inner = tables.table(holder, 0.0);
    let empty = tables.part(inner, Display::TableRow);
    table_style(&mut tables, empty).height = Length::Points(16.0);
    let ab = tables.cell(row, "ab", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    // The text's line at the row's top; the inner table from its baseline down to the row's bottom.
    assert_eq!(at(ab + 1).1, 0.0);
    assert!(at(inner).1 > 0.0 && at(inner).1 < 18.0);
    assert_eq!(at(inner).3, 16.0);
    assert_eq!(at(inner).1 + 16.0, at(row).3);
}

/// A grid without columns places its rows without spacing, across the table's content box, at the heights the spacing
/// left them; a row group without rows is as high as its own height.
#[test]
fn rows_and_groups_of_a_grid_without_columns() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 10.0);
    table_style(&mut tables, table).width = Length::Points(60.0);
    table_style(&mut tables, table).height = Length::Points(60.0);
    let first = tables.part(table, Display::TableRow);
    let second = tables.part(table, Display::TableRow);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 60.0, 60.0));
    assert_eq!(at(first), (0.0, 0.0, 60.0, 15.0));
    assert_eq!(at(second), (0.0, 15.0, 60.0, 15.0));

    let mut groups = Tables::new(font, 400.0);
    let table = groups.table(0, 2.0);
    let group = groups.part(table, Display::TableRowGroup);
    table_style(&mut groups, group).height = Length::Points(16.0);
    let (document, ids) = table_rects(&groups);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 0.0, 16.0));
    assert_eq!(at(group), (0.0, 0.0, 0.0, 16.0));
}

/// A table without columns is measured with its spacing on both sides and laid out without: an empty table with a
/// spacing of 2 makes its cell 4 wide and is 0 wide itself.
#[test]
fn an_empty_table_is_measured_with_its_spacing() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let row = tables.part(table, Display::TableRow);
    let cell = tables.part(row, Display::TableCell);
    let inner = tables.table(cell, 2.0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(cell), (0.0, 0.0, 4.0, 0.0));
    assert_eq!(at(inner), (0.0, 0.0, 0.0, 0.0));
}

/// An absolute box directly in a row is in an anonymous cell, which is no containing block: its insets are from the
/// positioned table's padding box, and without insets it stays at its anonymous cell's place, whatever the row's
/// baseline.
#[test]
fn an_absolute_box_in_a_row_is_placed_in_the_positioned_table() {
    use crate::flex::Position;
    let (_, font) = document();
    let absolute = |tables: &mut Tables, row: usize| {
        let mut style = sized(10.0, 10.0);
        style.layout.position = Position::Absolute;
        tables.add(row, style)
    };
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 16.0);
    let row = tables.part(table, Display::TableRow);
    table_style(&mut tables, row).position = Position::Static;
    let boxed = absolute(&mut tables, row);
    table_style(&mut tables, boxed).inset.left = Length::Points(32.0);
    table_style(&mut tables, boxed).inset.top = Length::Points(64.0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(boxed), (32.0, 64.0, 10.0, 10.0));

    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let row = tables.part(table, Display::TableRow);
    table_style(&mut tables, row).position = Position::Static;
    let ab = tables.cell(row, "ab", 0, 0);
    let boxed = absolute(&mut tables, row);
    let cd = tables.cell(row, "cd", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(ab), (0.0, 0.0, 16.0, 18.0));
    assert_eq!(at(boxed), (16.0, 0.0, 10.0, 10.0));
    assert_eq!(at(cd), (16.0, 0.0, 16.0, 18.0));
}

/// A 2 x 2 table with a spacing of 2: as wide as its content (its columns' max-content, 16 and 32, and three
/// spacings), its rows as tall as their text, the row group and rows over the columns, the cells in their slots.
#[test]
fn a_table_sizes_its_columns_to_its_cells() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 2.0);
    let body = tables.part(table, Display::TableRowGroup);
    let first = tables.part(body, Display::TableRow);
    let ab = tables.cell(first, "ab", 0, 0);
    let cdef = tables.cell(first, "cdef", 0, 0);
    let second = tables.part(body, Display::TableRow);
    let g = tables.cell(second, "g", 0, 0);
    let hi = tables.cell(second, "hi", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 54.0, 42.0));
    assert_eq!(at(body), (2.0, 2.0, 50.0, 38.0));
    assert_eq!(at(first), (2.0, 2.0, 50.0, 18.0));
    assert_eq!(at(second), (2.0, 22.0, 50.0, 18.0));
    assert_eq!(at(ab), (2.0, 2.0, 16.0, 18.0));
    assert_eq!(at(cdef), (20.0, 2.0, 32.0, 18.0));
    assert_eq!(at(g), (2.0, 22.0, 16.0, 18.0));
    assert_eq!(at(hi), (20.0, 22.0, 32.0, 18.0));
}

/// `visibility: collapse` on a column and a row (Chromium 158 `ComputeLocationsFromColumns` with `shrink_collapsed`,
/// `ComputeRows`; Edge 158, WPT CSS2 `column-visibility-001`, `row-visibility-001`): the collapsed column is 0 wide
/// where the one before it ends, takes no spacing, and the table is as wide as the others, its record 0 by 0 at the
/// table's top (`column-visibility-003`); the collapsed row is 0 high at the bottom of the row before it, takes no
/// spacing, and the table is shorter by it (`row-visibility-003`), its cells 0 high. A cell that spans down into the
/// collapsed row ends with the row above it.
#[test]
fn collapsed_columns_and_rows_take_no_room() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 2.0);
    let first_column = tables.part(table, Display::TableColumn);
    let collapsed_column = tables.part(table, Display::TableColumn);
    table_style(&mut tables, collapsed_column).table.track_collapsed = true;
    tables.part(table, Display::TableColumn);
    let first = tables.part(table, Display::TableRow);
    let ab = tables.cell(first, "ab", 0, 0);
    let cd = tables.cell(first, "cd", 0, 0);
    let ef = tables.cell(first, "ef", 0, 2);
    let collapsed = tables.part(table, Display::TableRow);
    table_style(&mut tables, collapsed).table.track_collapsed = true;
    let gh = tables.cell(collapsed, "gh", 0, 0);
    tables.cell(collapsed, "ij", 0, 0);
    let last = tables.part(table, Display::TableRow);
    let mn = tables.cell(last, "mn", 0, 0);
    let op = tables.cell(last, "op", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    // Columns 16 wide at 2, (18) and 20; rows 18 high at 2, (20) and 22.
    assert_eq!(at(table), (0.0, 0.0, 38.0, 42.0));
    assert_eq!(at(first_column), (2.0, 2.0, 16.0, 38.0));
    assert_eq!(at(collapsed_column), (18.0, 0.0, 0.0, 0.0));
    assert_eq!(at(ab), (2.0, 2.0, 16.0, 18.0));
    assert_eq!(at(cd), (18.0, 2.0, 0.0, 18.0));
    assert_eq!(at(ef), (20.0, 2.0, 16.0, 18.0));
    assert_eq!(at(collapsed), (2.0, 20.0, 34.0, 0.0));
    assert_eq!(at(gh), (2.0, 20.0, 16.0, 0.0));
    assert_eq!(at(last), (2.0, 22.0, 34.0, 18.0));
    assert_eq!(at(mn), (2.0, 22.0, 16.0, 18.0));
    assert_eq!(at(op), (18.0, 22.0, 0.0, 18.0));
}

/// A cell spanning two columns widens both (in proportion to their widths); a table wider than its content gives its
/// auto columns the rest in proportion to their widths. A cell spanning two rows takes the slot below it, and the next
/// row's cell the next free column.
#[test]
fn spanning_cells_and_a_wide_table() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let first = tables.part(table, Display::TableRow);
    let wide = tables.cell(first, "abcdefgh", 2, 0);
    let second = tables.part(table, Display::TableRow);
    let ab = tables.cell(second, "ab", 0, 0);
    let cd = tables.cell(second, "cd", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    // Columns 16 and 16; the spanning cell needs 64: 32 each.
    assert_eq!(at(table), (0.0, 0.0, 64.0, 36.0));
    assert_eq!(at(wide), (0.0, 0.0, 64.0, 18.0));
    assert_eq!(at(ab), (0.0, 18.0, 32.0, 18.0));
    assert_eq!(at(cd), (32.0, 18.0, 32.0, 18.0));
    // At 200, the auto columns share the rest evenly (equal widths).
    let mut wide_table = Tables::new(font, 400.0);
    let table = wide_table.table(0, 0.0);
    if let Mutation::Insert { style, .. } = &mut wide_table.operations[table] {
        style.layout.width = Length::Points(200.0);
    }
    let first = wide_table.part(table, Display::TableRow);
    wide_table.cell(first, "abcdefgh", 2, 0);
    let second = wide_table.part(table, Display::TableRow);
    let ab = wide_table.cell(second, "ab", 0, 0);
    let cd = wide_table.cell(second, "cd", 0, 0);
    let (document, ids) = table_rects(&wide_table);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table).2, 200.0);
    assert_eq!(at(ab), (0.0, 18.0, 100.0, 18.0));
    assert_eq!(at(cd), (100.0, 18.0, 100.0, 18.0));

    let mut spans = Tables::new(font, 400.0);
    let table = spans.table(0, 0.0);
    let first = spans.part(table, Display::TableRow);
    let tall = spans.cell(first, "a", 0, 2);
    let b = spans.cell(first, "b", 0, 0);
    let second = spans.part(table, Display::TableRow);
    let c = spans.cell(second, "c", 0, 0);
    let (document, ids) = table_rects(&spans);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(tall), (0.0, 0.0, 8.0, 36.0));
    assert_eq!(at(b), (8.0, 0.0, 8.0, 18.0));
    assert_eq!(at(c), (8.0, 18.0, 8.0, 18.0));
}

/// A cell's `vertical-align` places its content in its row: middle in a row 50 tall (its other cell's height); a
/// caption goes above the grid, the table as tall as both.
#[test]
fn cells_align_their_content_and_captions_go_above() {
    use crate::flex::VerticalAlign;
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let caption = tables.part(table, Display::TableCaption);
    let mut words = Style::default();
    words.layout.display = Display::Block;
    let caption_text = {
        let leaf = text_leaf(words, font, &mut tables.text, "caption");
        tables.add(caption, leaf)
    };
    let row = tables.part(table, Display::TableRow);
    let mut tall = Style::default();
    tall.layout.display = Display::TableCell;
    tall.layout.height = Length::Points(50.0);
    tall.layout.width = Length::Points(30.0);
    let tall = tables.add(row, tall);
    let middle = tables.cell(row, "ab", 0, 0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[middle] {
        style.layout.vertical_align = VerticalAlign::Middle;
    }
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    // The caption ("caption": 56) makes the table at least that wide; the columns (30 and 16) share the rest.
    assert_eq!(at(caption).1, 0.0);
    assert_eq!(at(caption_text).3, 18.0);
    assert_eq!(at(table).3, 18.0 + 50.0);
    assert_eq!(at(tall).1, 18.0);
    assert_eq!(at(tall).3, 50.0);
    // The cell is the row's height; its text sits in its middle: (50 - 18) / 2 down.
    assert_eq!(at(middle).3, 50.0);
    assert_eq!(at(middle + 1).1, 18.0 + 16.0);
}

/// A table is a flex item as wide as its max-content (its columns' and spacing), and a narrow container shrinks it no
/// further than its min-content.
#[test]
fn a_table_has_intrinsic_sizes() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[0] {
        style.layout.display = Display::Flex;
        style.layout.align_items = Align::FlexStart;
    }
    let table = tables.table(0, 2.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.shrink = 1.0;
    }
    let row = tables.part(table, Display::TableRow);
    tables.cell(row, "ab cd", 0, 0);
    tables.cell(row, "efgh", 0, 0);
    let (document, ids) = table_rects(&tables);
    // Max-content: "ab cd" (36) and "efgh" (32), three spacings.
    assert_eq!(rect_in(&document, &ids, table).2, 36.0 + 32.0 + 6.0);
    let mut narrow = tables;
    if let Mutation::Insert { style, .. } = &mut narrow.operations[0] {
        style.layout.width = Length::Points(10.0);
    }
    let (document, ids) = table_rects(&narrow);
    // Min-content: "cd" or "ab" (16) and "efgh" (32), three spacings; the first cell on two lines.
    assert_eq!(
        rect_in(&document, &ids, table),
        (0.0, 0.0, 16.0 + 32.0 + 6.0, 36.0 + 4.0)
    );
}

/// Laying a table out again at three widths allocates nothing once warm.
#[test]
fn tables_lay_out_without_allocating() {
    for collapse in [false, true] {
        tables_lay_out_without_allocating_with(collapse);
    }
}

fn tables_lay_out_without_allocating_with(collapse: bool) {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 2.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.table.collapse = collapse;
        style.layout.border = edges(2.0);
    }
    let body = tables.part(table, Display::TableRowGroup);
    for row in 0..20 {
        let row_node = tables.part(body, Display::TableRow);
        let mut cells =
            vec![tables.cell(row_node, "ab cd ef", if row % 5 == 0 { 2 } else { 0 }, 0)];
        if row % 5 != 0 {
            cells.push(tables.cell(row_node, "gh", 0, if row % 7 == 1 { 2 } else { 0 }));
        }
        for (index, cell) in cells.into_iter().enumerate() {
            if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
                style.layout.border = edges(1.0 + ((row + index) % 3) as f64);
                style.border_rgba = INK;
            }
        }
    }
    let (mut document, ids) = table_rects(&tables);
    document.verify_commits = false;
    let root = ids[0];
    let run = |document: &mut UiDocument| {
        for width in [400.0, 60.0, 30.0] {
            let mut style = Style::default();
            style.layout.width = Length::Points(width);
            let revision = document.document_revision();
            document
                .apply_batch_text(
                    revision,
                    &[patch(root, fields::WIDTH, style)],
                    "",
                    Some(&mut Host),
                )
                .unwrap();
        }
    };
    for _ in 0..4 {
        run(&mut document);
    }
    let before = allocations();
    for _ in 0..10 {
        run(&mut document);
    }
    assert_eq!(allocations(), before);
}

/// A cell of a fixed table is as wide as its column, narrower than its padding if it is (Edge 158, WPT CSS2
/// `fixed-table-layout-003a01`): in a 400 wide table, cells with 60 px side padding and the middle one 80 wide make
/// columns of 100, 200 and 100; the empty side cells are 100 wide, not 120.
#[test]
fn a_fixed_table_s_cell_is_as_wide_as_its_column() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 1000.0);
    let table = tables.table(0, 0.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.table.fixed = true;
        style.layout.width = Length::Points(400.0);
    }
    let row = tables.part(table, Display::TableRow);
    let cells = [tables.cell(row, "", 0, 0), tables.cell(row, "a", 0, 0), tables.cell(row, "", 0, 0)];
    for (index, &cell) in cells.iter().enumerate() {
        if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
            (style.layout.padding.left, style.layout.padding.right) = (Length::Points(60.0), Length::Points(60.0));
            if index == 1 {
                style.layout.width = Length::Points(80.0);
            }
        }
    }
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(
        cells.map(|cell| (at(cell).0, at(cell).2)),
        [(0.0, 100.0), (100.0, 200.0), (300.0, 100.0)]
    );
}

/// `table-layout: fixed` with a width: the first row's cell widths and the columns' own, the others sharing the rest
/// evenly whatever their content; fixed columns falling short grow in proportion; columns wider than the table widen
/// it; without a width, the table is laid out as auto.
#[test]
fn the_fixed_table_layout() {
    let (_, font) = document();
    let fixed = |tables: &mut Tables, table: usize, width: Option<f64>| {
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.table.fixed = true;
            if let Some(width) = width {
                style.layout.width = Length::Points(width);
            }
        }
    };
    let width_of = |tables: &mut Tables, node: usize, width: f64| {
        if let Mutation::Insert { style, .. } = &mut tables.operations[node] {
            style.layout.width = Length::Points(width);
        }
    };
    // A first row of a 50 wide cell and two auto ones, one holding a long word.
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    fixed(&mut tables, table, Some(300.0));
    let row = tables.part(table, Display::TableRow);
    let a = tables.cell(row, "x", 0, 0);
    width_of(&mut tables, a, 50.0);
    let b = tables.cell(row, "abcdefghijklmnopqrstuvwxyzabcdefgh", 0, 0);
    let c = tables.cell(row, "c", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table).2, 300.0);
    assert_eq!((at(a).0, at(a).2), (0.0, 50.0));
    assert_eq!((at(b).0, at(b).2), (50.0, 125.0));
    assert_eq!((at(c).0, at(c).2), (175.0, 125.0));

    // Columns: one of 100, one auto (the rest).
    let mut columns = Tables::new(font, 400.0);
    let table = columns.table(0, 0.0);
    fixed(&mut columns, table, Some(300.0));
    let group = columns.part(table, Display::TableColumnGroup);
    let first_column = columns.part(group, Display::TableColumn);
    width_of(&mut columns, first_column, 100.0);
    columns.part(group, Display::TableColumn);
    let row = columns.part(table, Display::TableRow);
    let a = columns.cell(row, "a", 0, 0);
    let b = columns.cell(row, "b", 0, 0);
    let (document, ids) = table_rects(&columns);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!((at(a).2, at(b).0, at(b).2), (100.0, 100.0, 200.0));
    // The column boxes over them.
    assert_eq!((at(first_column).0, at(first_column).2), (0.0, 100.0));
    assert_eq!(at(group).2, 300.0);

    // Every column with a width, falling short: they grow in proportion (50 and 100 to 100 and 200); wider than the
    // table: the table widens.
    for (widths, expected, table_width) in [
        ([50.0, 100.0], [100.0, 200.0], 300.0),
        ([200.0, 200.0], [200.0, 200.0], 400.0),
    ] {
        let mut grown = Tables::new(font, 500.0);
        let table = grown.table(0, 0.0);
        fixed(&mut grown, table, Some(300.0));
        let row = grown.part(table, Display::TableRow);
        let a = grown.cell(row, "a", 0, 0);
        width_of(&mut grown, a, widths[0]);
        let b = grown.cell(row, "b", 0, 0);
        width_of(&mut grown, b, widths[1]);
        let (document, ids) = table_rects(&grown);
        let at = |index| rect_in(&document, &ids, index);
        assert_eq!(
            (at(a).2, at(b).2, at(table).2),
            (expected[0], expected[1], table_width)
        );
    }

    // Fixed without a width: auto (as wide as its content).
    let mut auto = Tables::new(font, 400.0);
    let table = auto.table(0, 0.0);
    fixed(&mut auto, table, None);
    let row = auto.part(table, Display::TableRow);
    auto.cell(row, "abcd", 0, 0);
    let (document, ids) = table_rects(&auto);
    assert_eq!(rect_in(&document, &ids, table).2, 32.0);
}

/// `border-collapse: collapse`: no spacing, each edge as wide as the widest border on it, a cell laid out with half
/// of each of its edges and the table with half its widest outer edges; a cell draws its whole border centred on its
/// edges.
#[test]
fn collapsed_borders_share_the_grid_lines() {
    let (_, font) = document();
    let build = |table_border: f64, wide: f64| {
        let mut tables = Tables::new(font, 400.0);
        let table = tables.table(0, 2.0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.table.collapse = true;
            style.layout.border = edges(table_border);
        }
        let first = tables.part(table, Display::TableRow);
        let mut cells = vec![
            tables.cell(first, "ab", 0, 0),
            tables.cell(first, "cdef", 0, 0),
        ];
        let second = tables.part(table, Display::TableRow);
        cells.push(tables.cell(second, "g", 0, 0));
        cells.push(tables.cell(second, "hi", 0, 0));
        for (index, &cell) in cells.iter().enumerate() {
            if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
                style.layout.border = edges(if index == 1 { wide } else { 1.0 });
                style.border_rgba = INK;
            }
        }
        (tables, table, cells)
    };
    // Every edge 1 wide: cells with 0.5 inside each edge, the table with 0.5, no spacing.
    let (tables, table, cells) = build(0.0, 1.0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 51.0, 39.0));
    assert_eq!(at(cells[0]), (0.5, 0.5, 17.0, 19.0));
    assert_eq!(at(cells[1]), (17.5, 0.5, 33.0, 19.0));
    assert_eq!(at(cells[2]), (0.5, 19.5, 17.0, 19.0));
    assert_eq!(at(cells[3]), (17.5, 19.5, 33.0, 19.0));
    // "ab" inside its half border.
    assert_eq!(at(cells[0] + 1), (1.0, 1.0, 16.0, 18.0));
    let borders: Vec<PaintRect> = document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Border {
                node, rect, widths, ..
            } if node == ids[cells[0]] => {
                assert_eq!(widths, edges(1.0));
                Some(rect)
            }
            _ => None,
        })
        .collect();
    assert_eq!(borders, [rect(0.0, 0.0, 18.0, 20.0)]);

    // The table's 2 wide border wins its outer edges: the table has 1 of it, the outer cells 1 inside those edges.
    let (tables, table, cells) = build(2.0, 1.0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 53.0, 41.0));
    assert_eq!(at(cells[0]), (1.0, 1.0, 17.5, 19.5));
    assert_eq!(at(cells[1]), (18.5, 1.0, 33.5, 19.5));
    assert_eq!(at(cells[0] + 1), (2.0, 2.0, 16.0, 18.0));

    // The top right cell's 3 wide border wins every edge it is on: its column is 32 + 3 wide, the first column
    // 16 + 0.5 + 1.5, the first row 18 + 3 high, the second row 18 + 1.5 + 0.5; the table has 1.5 on its top and
    // right, 0.5 on its left and bottom.
    let (tables, table, cells) = build(0.0, 3.0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 55.0, 43.0));
    assert_eq!(at(cells[0]), (0.5, 1.5, 18.0, 21.0));
    assert_eq!(at(cells[1]), (18.5, 1.5, 35.0, 21.0));
    assert_eq!(at(cells[2]), (0.5, 22.5, 18.0, 20.0));
    assert_eq!(at(cells[3]), (18.5, 22.5, 35.0, 20.0));
    // "cdef" 1.5 inside its cell, "hi" 1.5 below its top edge.
    assert_eq!(at(cells[1] + 1), (20.0, 3.0, 32.0, 18.0));
    assert_eq!(at(cells[3] + 1).0, 19.0);
    // Each cell draws its own border, centred on the cell's edges.
    let border_of = |cell: usize| {
        document
            .display_list()
            .commands
            .iter()
            .find_map(|command| match *command {
                PaintCommand::Border { node, rect, .. } if node == ids[cell] => Some(rect),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(border_of(cells[1]), rect(17.0, 0.0, 38.0, 24.0));
    assert_eq!(border_of(cells[0]), rect(0.0, 1.0, 19.0, 22.0));
}

/// A collapsing table of two rows of two cells ("ab": 16 by 18) whose `build` styles the table and its first cell,
/// with a column element before the rows: the indices of the table, the column, the rows and the cells.
fn collapsing_table(
    build: impl FnOnce(&mut Style, &mut Style, &mut Style),
) -> (Tables, usize, usize, [usize; 2], [usize; 4]) {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 2.0);
    let column = tables.part(table, Display::TableColumn);
    let first = tables.part(table, Display::TableRow);
    let mut cells = [tables.cell(first, "ab", 0, 0), tables.cell(first, "ab", 0, 0), 0, 0];
    let second = tables.part(table, Display::TableRow);
    cells[2] = tables.cell(second, "ab", 0, 0);
    cells[3] = tables.cell(second, "ab", 0, 0);
    let mut styles = [table, column, cells[0]].map(|index| match &tables.operations[index] {
        Mutation::Insert { style, .. } => style.clone(),
        _ => unreachable!(),
    });
    styles[0].layout.table.collapse = true;
    let [table_style, column_style, cell_style] = &mut styles;
    build(table_style, column_style, cell_style);
    for (index, new) in [table, column, cells[0]].into_iter().zip(styles) {
        if let Mutation::Insert { style, .. } = &mut tables.operations[index] {
            *style = new;
        }
    }
    (tables, table, column, [first, second], cells)
}

/// A column's border collapses on the four edges of its column, and Blink keeps only the edges the boxes with a
/// border need, reading past a row's end in the next row (`TableBorders::GetCellBorders`): a table whose only
/// border is its first column's, 5 wide, has it after the second column of every row but the last, and half of it as
/// its own right border (Edge 158, WPT CSS2 `column-border-001`).
#[test]
fn a_column_border_collapses_as_blink_keeps_its_edges() {
    let (tables, table, _, rows, cells) = collapsing_table(|_, column, _| {
        column.layout.border = edges(5.0);
    });
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    // Both columns 16 + 2.5 + 2.5; the rows 18 + 2.5 (the column's top, then its bottom).
    assert_eq!(at(table), (0.0, 0.0, 47.0, 46.0));
    assert_eq!(at(rows[0]), (2.5, 2.5, 42.0, 20.5));
    assert_eq!(at(cells[0]), (2.5, 2.5, 21.0, 20.5));
    assert_eq!(at(cells[1]), (23.5, 2.5, 21.0, 20.5));
    assert_eq!(at(cells[2]), (2.5, 23.0, 21.0, 20.5));
    assert_eq!(at(cells[3]), (23.5, 23.0, 21.0, 20.5));
    // "ab" in the second column: after the shared edge's half.
    assert_eq!(at(cells[1] + 1).0, 26.0);
}

/// Collapsed borders are read in the table's direction: in `rtl` the first cell is the rightmost one, and its left
/// border, 4 wide, is on the edge between the two columns, not on the table's.
#[test]
fn collapsed_borders_follow_the_table_direction() {
    let (mut tables, table, _, _, cells) = collapsing_table(|_, _, cell| {
        cell.layout.border.left = 4.0;
    });
    // The table's parts inherit its direction.
    for operation in &mut tables.operations[table..] {
        if let Mutation::Insert { style, .. } = operation {
            style.layout.text_direction = crate::flex::Direction::Rtl;
        }
    }
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table).2, 36.0);
    assert_eq!(at(cells[0]), (18.0, 0.0, 18.0, 18.0));
    assert_eq!(at(cells[1]), (0.0, 0.0, 18.0, 18.0));
}

/// A `border-style: hidden` side wins every conflict of collapsed borders and leaves its edge 0 wide (CSS 2 §17.6.2.1,
/// document ABI 50; Edge 158, WPT CSS2 `border-conflict-w-002`): cells with borders 4 wide, the second's left one 10
/// wide, the first's hidden on every side; the edges around the first are 0 wide, the second column 16 + 2 wide as
/// its last cell is 16 + 2 + 2, not 16 + 5 + 2.
#[test]
fn a_hidden_border_side_wins_its_collapsed_edges() {
    let (mut tables, table, _, _, cells) = collapsing_table(|_, _, cell| {
        cell.layout.border = edges(0.0);
        cell.layout.table.hidden_borders = 0xf;
    });
    for (at, &cell) in cells.iter().enumerate().skip(1) {
        if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
            style.layout.border = edges(4.0);
            if at == 1 {
                style.layout.border.left = 10.0;
            }
        }
    }
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 44.0, 48.0));
    assert_eq!(at(cells[0]), (2.0, 2.0, 20.0, 22.0));
    assert_eq!(at(cells[1]), (22.0, 2.0, 20.0, 22.0));
    assert_eq!(at(cells[2]), (2.0, 24.0, 20.0, 22.0));
    assert_eq!(at(cells[3]), (22.0, 24.0, 20.0, 22.0));
}

/// A collapsing table has no padding, and its border is the collapsed one (CSS 2.1 §17.6.2): its `width` and
/// `height`, of its content box, make a border box with half its outer edges only (Edge 158, WPT CSS2
/// `collapsing-border-model-011`).
#[test]
fn a_collapsing_table_is_sized_without_its_padding() {
    let (tables, table, _, _, cells) = collapsing_table(|table, _, cell| {
        table.layout.padding = padding(Length::Points(10.0));
        table.layout.border = edges(6.0);
        table.layout.width = Length::Points(100.0);
        table.layout.height = Length::Points(80.0);
        cell.layout.border = edges(2.0);
    });
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    // Its border is 3 on every side: 100 + 6 by 80 + 6.
    assert_eq!(at(table), (0.0, 0.0, 106.0, 86.0));
    assert_eq!((at(cells[0]).0, at(cells[0]).1), (3.0, 3.0));
}

/// A row group without rows is where the next rows would start, without the spacing before them (Edge 158, WPT CSS2
/// `border-collapse-005`): at the grid's top before the first rows, below the rows before it after them.
#[test]
fn an_empty_row_group_is_where_the_next_would_start() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 2.0);
    let before = tables.part(table, Display::TableRowGroup);
    let body = tables.part(table, Display::TableRowGroup);
    let row = tables.part(body, Display::TableRow);
    tables.cell(row, "ab", 0, 0);
    let after = tables.part(table, Display::TableRowGroup);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 20.0, 22.0));
    assert_eq!(at(body), (2.0, 2.0, 16.0, 18.0));
    assert_eq!(at(before), (2.0, 0.0, 16.0, 0.0));
    assert_eq!(at(after), (2.0, 20.0, 16.0, 0.0));
}

/// A float fits a collapsing table at the table's own width without its padding (Edge 158, WPT CSS2
/// `collapsing-border-model-013`).
#[test]
fn a_float_fits_a_collapsing_table_without_its_padding() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let mut block = Style::default();
    block.layout.display = Display::Block;
    block.layout.float = crate::flex::Float::Left;
    let block = tables.add(0, block);
    let table = tables.table(block, 0.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.table.collapse = true;
        style.layout.padding = padding(Length::Points(10.0));
        style.layout.width = Length::Points(100.0);
    }
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(block).2, 100.0);
    assert_eq!(at(table).2, 100.0);
}

/// A table without columns has no spacing before its row groups (Edge 158, WPT css-tables
/// `toggle-row-display-property-001`: a row group of hidden rows is at the table's corner).
#[test]
fn a_row_group_of_a_table_without_columns_has_no_spacing_before_it() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 2.0);
    let body = tables.part(table, Display::TableRowGroup);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 0.0, 0.0));
    assert_eq!(at(body), (0.0, 0.0, 0.0, 0.0));
}

/// A box's x, y, width and height.
type Rect4 = (f64, f64, f64, f64);

/// A 300 wide block with its font's strut holding "ab", `boxed` (an inline-block) whose children `build` adds
/// (`build` gets the operations, the box's index, the font and the text), a break and "gh"; the rects of "ab" and of
/// the box. The painted lines must agree with the boxes.
fn beside_ab(
    boxed: impl FnOnce(u32, &mut String) -> Style,
    build: impl FnOnce(&mut Vec<Mutation>, usize, u32, &mut String),
) -> (Rect4, Rect4) {
    beside_ab_as(Display::FlowRoot, boxed, build)
}

/// `beside_ab`, the box of that display (`Display::Flex`: an inline-flex).
fn beside_ab_as(
    display: Display,
    boxed: impl FnOnce(u32, &mut String) -> Style,
    build: impl FnOnce(&mut Vec<Mutation>, usize, u32, &mut String),
) -> (Rect4, Rect4) {
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut operations = vec![insert(None, block)];
    let ab = inline_level(text_leaf(Style::default(), font, &mut text, "ab"));
    operations.push(insert(Some(0), ab));
    let mut boxed = boxed(font, &mut text);
    boxed.layout.display = display;
    boxed.layout.inline = true;
    boxed.layout.width = Length::Points(20.0);
    boxed.layout.height = Length::Auto;
    operations.push(insert(Some(0), boxed));
    let mut line_break = inline_level(Style::default());
    line_break.line_break = true;
    operations.push(insert(Some(0), line_break));
    let gh = inline_level(text_leaf(Style::default(), font, &mut text, "gh"));
    operations.push(insert(Some(0), gh));
    build(&mut operations, 2, font, &mut text);
    let ids = apply(&mut document, &operations, &text);
    let rects = document.snapshot().rects.to_vec();
    let rect_of = |index: usize| {
        let rect = rects.iter().find(|rect| rect.id == ids[index]).unwrap();
        (rect.x, rect.y, rect.width, rect.height)
    };
    // The painter sets the lines again on the same baselines: glyphs sit 12 below their content area's top.
    let list = document.display_list();
    let painted = |index: usize| {
        list.commands.iter().find_map(|command| match *command {
            PaintCommand::Text { node, baseline, .. } if node == ids[index] => Some(baseline),
            _ => None,
        })
    };
    assert_eq!(painted(1), Some(rect_of(1).1 + 12.0));
    assert_eq!(painted(4), Some(rect_of(4).1 + 12.0));
    (rect_of(1), rect_of(2))
}

/// A block-level text leaf of `string` (its display `Block`).
fn block_text(font: u32, text: &mut String, string: &str) -> Style {
    let mut style = text_leaf(Style::default(), font, text, string);
    style.layout.display = Display::Block;
    style
}

/// A table in an inline-block gives it no baseline (Blink's `PropagateBaselineFromBlockChild`): an inline-block whose
/// only child is a table of one cell of "cd" (one 18 px line, its baseline 13 down) sits on its bottom edge, 18 down,
/// so "ab" beside it is 6 down (its content area from 12 above its baseline), not 1.
#[test]
fn a_table_gives_an_inline_block_no_baseline() {
    let plain = |_: u32, _: &mut String| Style::default();
    let (ab, boxed) = beside_ab(plain, |operations, at, font, text| {
        let mut table = Style::default();
        table.layout.display = Display::Table;
        operations.push(insert(Some(at), table));
        let table_at = operations.len() - 1;
        let mut cell = Style::default();
        cell.layout.display = Display::TableCell;
        operations.push(insert(Some(table_at), cell));
        let cell_at = operations.len() - 1;
        operations.push(insert(Some(cell_at), block_text(font, text, "cd")));
    });
    assert_eq!(ab, (0.0, 6.0, 16.0, 16.0));
    assert_eq!((boxed.1, boxed.3), (0.0, 18.0));
}

/// An inline-block's baseline is its last line box's in the normal flow (CSS 2.1 §10.8.1, as Chromium takes it):
/// its last line of text, a scroll container child's bottom margin edge, a flex child's first baseline, a nested
/// flex container's last line's endmost item's; a text leaf that is an inline-block, its last line's. The text sits
/// 13 above its baseline and 5 below in 18 px lines, its 16 px content area from 12 above; "cd ef" in 20 is two
/// lines.
#[test]
fn an_inline_block_sits_on_its_last_line() {
    let plain = |_: u32, _: &mut String| Style::default();
    // Two lines of text: its baseline 31 down its 36, so the line is 31 above its baseline and 5 below.
    let (ab, boxed) = beside_ab(plain, |operations, at, font, text| {
        operations.push(insert(Some(at), block_text(font, text, "cd ef")));
    });
    assert_eq!(ab, (0.0, 19.0, 16.0, 16.0));
    assert_eq!(boxed, (16.0, 0.0, 20.0, 36.0));

    // The text clips its content and has a 4 bottom margin, a 10 high block follows: the baseline is the text's
    // bottom margin edge, 40 down the box's 50.
    let (ab, boxed) = beside_ab(plain, |operations, at, font, text| {
        let mut clipped = block_text(font, text, "cd ef");
        clipped.layout.overflow = Overflow::Hidden;
        clipped.layout.margin = EdgeLengths {
            bottom: Length::Points(4.0),
            ..padding(Length::Points(0.0))
        };
        operations.push(insert(Some(at), clipped));
        let mut after = sized(20.0, 10.0);
        after.layout.display = Display::Block;
        operations.push(insert(Some(at), after));
    });
    assert_eq!(ab, (0.0, 28.0, 16.0, 16.0));
    assert_eq!(boxed, (16.0, 0.0, 20.0, 50.0));

    // The clipping text alone: the baseline is the box's bottom, so the line is 36 above it and 5 below.
    let (ab, boxed) = beside_ab(plain, |operations, at, font, text| {
        let mut clipped = block_text(font, text, "cd ef");
        clipped.layout.overflow = Overflow::Hidden;
        operations.push(insert(Some(at), clipped));
    });
    assert_eq!(ab, (0.0, 24.0, 16.0, 16.0));
    assert_eq!(boxed, (16.0, 0.0, 20.0, 36.0));

    // A row of "cd ef" (two lines) and "g" 10 down its padding: a flex child gives its first baseline (13, the
    // first item's); in a block, the flex container gives its last line's endmost item's last baseline (23).
    let row = |operations: &mut Vec<Mutation>, parent: usize, font: u32, text: &mut String| {
        let mut flex = Style::default();
        flex.layout.display = Display::Flex;
        operations.push(insert(Some(parent), flex));
        let at = operations.len() - 1;
        let mut first = text_leaf(Style::default(), font, text, "cd ef");
        first.layout.width = Length::Points(20.0);
        first.layout.shrink = 0.0;
        operations.push(insert(Some(at), first));
        let mut second = text_leaf(Style::default(), font, text, "g");
        second.layout.padding = EdgeLengths {
            top: Length::Points(10.0),
            ..padding(Length::Points(0.0))
        };
        operations.push(insert(Some(at), second));
    };
    let (ab, boxed) = beside_ab(plain, |operations, at, font, text| {
        row(operations, at, font, text);
    });
    assert_eq!(ab, (0.0, 1.0, 16.0, 16.0));
    assert_eq!(boxed, (16.0, 0.0, 20.0, 36.0));
    let (ab, boxed) = beside_ab(plain, |operations, at, font, text| {
        let mut block = Style::default();
        block.layout.display = Display::Block;
        operations.push(insert(Some(at), block));
        row(operations, operations.len() - 1, font, text);
    });
    assert_eq!(ab, (0.0, 11.0, 16.0, 16.0));
    assert_eq!(boxed, (16.0, 0.0, 20.0, 36.0));

    // An inline-block that is a text leaf: its last line.
    let (ab, boxed) = beside_ab(
        |font, text| text_leaf(Style::default(), font, text, "cd ef"),
        |_, _, _, _| {},
    );
    assert_eq!(ab, (0.0, 19.0, 16.0, 16.0));
    assert_eq!(boxed, (16.0, 0.0, 20.0, 36.0));
}

/// An inline-block with `overflow: clip` is no scroll container and keeps its last line's baseline; one that hides
/// its overflow sits on its bottom margin edge (Blink 158's `UseBlockEndMarginEdgeForInlineBlockBaseline`; Edge 158,
/// WPT css-viewport `zoom/column-rule-width`: an `overflow: clip` multicol inline-block on its lines). Its two lines
/// 36 high: "ab" 19 down on the last, 24 on the edge.
#[test]
fn an_inline_block_that_clips_keeps_its_baseline() {
    for (overflow, ab_top) in [(Overflow::Clip, 19.0), (Overflow::Hidden, 24.0)] {
        let (ab, boxed) = beside_ab(
            |font, text| {
                let mut style = text_leaf(Style::default(), font, text, "cd ef");
                style.layout.overflow = overflow;
                style
            },
            |_, _, _, _| {},
        );
        assert_eq!(ab, (0.0, ab_top, 16.0, 16.0), "{overflow:?}");
        assert_eq!(boxed, (16.0, 0.0, 20.0, 36.0), "{overflow:?}");
    }
}

/// Its baseline stays where its last line is when the box is shorter than its lines (10 high): 19 down with
/// `overflow: clip`, which does not keep it in the box as a scroll container's is kept (Chromium 152, WPT css-contain
/// `contain-paint-baseline-001`); with `hidden`, on its bottom edge, 13 down as "ab"'s baseline (1 down).
#[test]
fn an_inline_block_shorter_than_its_lines_that_clips_keeps_its_baseline() {
    for (overflow, ab_top, box_top) in [(Overflow::Clip, 19.0, 0.0), (Overflow::Hidden, 1.0, 3.0)] {
        let (ab, boxed) = beside_ab(
            |font, text| {
                let mut style = text_leaf(Style::default(), font, text, "cd ef");
                style.layout.overflow = overflow;
                style
            },
            |operations, at, _, _| {
                if let Mutation::Insert { style, .. } = &mut operations[at] {
                    style.layout.height = Length::Points(10.0);
                }
            },
        );
        assert_eq!((ab.1, boxed.1, boxed.3), (ab_top, box_top, 10.0), "{overflow:?}");
    }
}

/// A block's "ab" and a ruby column, a break, "gh" and another column: a column 20 wide, its line of "cd" 18 high under an
/// annotation of 12, which its margin takes out of its line. In `around`, with a top margin when it is a block's.
fn ruby_lines(document: &mut UiDocument, font: u32, around: Style, margin: f64, padding_top: f64) -> Vec<NodeId> {
    use crate::retained::Strut;
    let mut text = String::new();
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.layout.padding.top = Length::Points(padding_top);
    block.layout.margin.top = Length::Points(margin);
    block.strut = Some(Strut { font, style: SET });
    let mut operations = vec![insert(None, around), insert(Some(0), block)];
    for string in ["ab", "gh"] {
        operations.push(insert(Some(1), inline_level(text_leaf(Style::default(), font, &mut text, string))));
        let mut column = Style::default();
        column.layout.display = Display::FlowRoot;
        column.layout.inline = true;
        column.layout.width = Length::Points(20.0);
        column.layout.height = Length::Auto;
        column.layout.margin.top = Length::Points(-12.0);
        column.layout.contain = crate::flex::contain::RUBY_COLUMN;
        column.strut = Some(Strut { font, style: SET });
        operations.push(insert(Some(1), column));
        let at = operations.len() - 1;
        let mut annotation = sized(20.0, 12.0);
        annotation.layout.display = Display::Block;
        operations.push(insert(Some(at), annotation));
        operations.push(insert(Some(at), block_text(font, &mut text, "cd")));
        if string == "ab" {
            let mut line_break = inline_level(Style::default());
            line_break.line_break = true;
            operations.push(insert(Some(1), line_break));
        }
    }
    apply(document, &operations, &text)
}

/// The tops of "ab", its column, "gh" and its column, and the block's top and bottom; the painter sets the two texts on
/// the same lines (their baseline 12 under their boxes' tops).
fn ruby_tops(document: &UiDocument, ids: &[NodeId]) -> [f64; 6] {
    let rects = document.snapshot().rects.to_vec();
    let rect = |index: usize| *rects.iter().find(|rect| rect.id == ids[index]).unwrap();
    let list = document.display_list();
    for index in [2, 7] {
        let painted = list.commands.iter().find_map(|command| match *command {
            PaintCommand::Text { node, baseline, .. } if node == ids[index] => Some(baseline),
            _ => None,
        });
        assert_eq!(painted, Some(rect(index).y + 12.0));
    }
    [rect(2).y, rect(3).y, rect(7).y, rect(8).y, rect(1).y, rect(1).y + rect(1).height]
}

fn formatting_context() -> Style {
    let mut around = sized(300.0, 0.0);
    around.layout.display = Display::FlowRoot;
    around.layout.height = Length::Auto;
    around
}

/// A line goes down by what its ruby annotations need more than the room above it: the padding over the first line, the
/// margins above the block when nothing parts them from it, and under a line, the pixel its text leaves there (18 px
/// lines of 16 px text, one over it and one under it).
#[test]
fn ruby_annotations_push_their_line_down_where_there_is_no_room() {
    let tops = |margin: f64, padding_top: f64| {
        let (mut document, font) = document();
        let ids = ruby_lines(&mut document, font, formatting_context(), margin, padding_top);
        ruby_tops(&document, &ids)
    };
    // 12 of annotation in no room, then in 1 under the first line's text.
    assert_eq!(tops(0.0, 0.0), [13.0, 0.0, 42.0, 29.0, 0.0, 59.0]);
    assert_eq!(tops(0.0, 8.0), [13.0, 0.0, 42.0, 29.0, 0.0, 59.0]);
    assert_eq!(tops(0.0, 20.0), [21.0, 8.0, 50.0, 37.0, 0.0, 67.0]);
    // In the margin above the block, whose own top does not move.
    assert_eq!(tops(8.0, 0.0), [13.0, 0.0, 42.0, 29.0, 8.0, 59.0]);
    assert_eq!(tops(20.0, 0.0), [21.0, 8.0, 50.0, 37.0, 20.0, 67.0]);
}

/// The annotations of a line's ruby columns are on one baseline, clear of the tallest base and of the deepest annotation
/// (Chromium 152: a base of 16 px and one of 32 beside it), over the lines and under them; the text beside counts for
/// nothing. A column's own room is its base's line.
#[test]
fn the_ruby_annotations_of_a_line_share_a_baseline() {
    use crate::retained::Strut;
    // A column 20 wide of a line 18 high (its baseline 13 down) and an annotation `height` high, `foot` from its baseline
    // to the edge that faces its base: `texts` of the base past the baseline, `near` and `far` of the annotation.
    let lay_out = |under: bool, columns: &[(f64, [Option<f64>; 4])]| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(300.0, 0.0);
        block.layout.display = Display::FlowRoot;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut operations = vec![insert(None, block)];
        let (mut boxes, mut annotations) = (Vec::new(), Vec::new());
        for &(height, [texts, near, far, foot]) in columns {
            let mut column = Style::default();
            column.layout.display = Display::FlowRoot;
            column.layout.inline = true;
            column.layout.width = Length::Points(20.0);
            column.layout.height = Length::Auto;
            *(if under { &mut column.layout.margin.bottom } else { &mut column.layout.margin.top }) = Length::Points(-height);
            column.layout.position = crate::flex::Position::Static;
            column.layout.contain = crate::flex::contain::RUBY_COLUMN;
            let points = |given: Option<f64>| given.map_or(Length::Auto, Length::Points);
            column.layout.inset = EdgeLengths { left: points(texts), right: points(near), top: points(far), bottom: points(foot) };
            column.strut = Some(Strut { font, style: SET });
            operations.push(insert(Some(0), column));
            let at = operations.len() - 1;
            boxes.push(at);
            let mut annotation = sized(20.0, height);
            annotation.layout.display = Display::Block;
            let base = block_text(font, &mut text, "cd");
            if under {
                annotation.layout.contain = crate::flex::contain::NO_BASELINE;
                operations.push(insert(Some(at), base));
            }
            annotations.push(operations.len());
            operations.push(insert(Some(at), annotation));
            if !under {
                operations.push(insert(Some(at), base));
            }
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = document.snapshot().rects.to_vec();
        let rect = |index: usize| *rects.iter().find(|rect| rect.id == ids[index]).unwrap();
        let tops = |of: &[usize]| of.iter().map(|&at| rect(at).y).collect::<Vec<f64>>();
        (rect(0).height, tops(&boxes), tops(&annotations))
    };
    let column = |height: f64, texts: Option<f64>, near: f64| (height, [texts, Some(near), Some(height - 3.0), Some(2.0)]);
    // One alone: its annotation's baseline 14 over its base's, 20 with the annotation: 7 more than its line has.
    assert_eq!(lay_out(false, &[column(9.0, Some(12.0), 2.0)]), (25.0, vec![-2.0], vec![-1.0]));
    // Beside one whose base reaches 25 up: 27 over the baseline both, 20 more than the line has.
    assert_eq!(lay_out(false, &[column(9.0, Some(12.0), 2.0), column(9.0, Some(25.0), 2.0)]), (38.0, vec![11.0, 11.0], vec![-1.0, -1.0]));
    // The deepest of two annotations moves the other, and the tallest makes the room.
    assert_eq!(lay_out(false, &[column(9.0, Some(12.0), 2.0), column(15.0, Some(12.0), 4.0)]), (33.0, vec![6.0, 0.0], vec![5.0, -1.0]));
    // Without text in any base, over the line.
    assert_eq!(lay_out(false, &[column(9.0, None, 2.0)]), (26.0, vec![-1.0], vec![-1.0]));
    // Under the lines, the other way round.
    assert_eq!(lay_out(true, &[column(9.0, Some(3.0), 2.0), column(9.0, Some(25.0), 2.0)]), (46.0, vec![0.0, 0.0], vec![38.0, 38.0]));
}

/// Emphasis marks push their lines as a ruby's annotations do, a text's and an inline-block's (over all of it), where the
/// painter sets them too.
#[test]
fn emphasis_marks_push_their_line_down_where_there_is_no_room() {
    let tops = |over: f64, padding_top: f64, boxed: bool| {
        let (mut document, plain) = document();
        let traits = crate::text::FontTraits { over, ..Default::default() };
        let marked = document.add_font(Arc::new(crate::text::Font::clone(&font()).with(traits).unwrap())).unwrap();
        let mut text = String::new();
        let mut block = Style::default();
        block.layout.display = Display::Block;
        block.layout.padding.top = Length::Points(padding_top);
        block.strut = Some(crate::retained::Strut { font: marked, style: SET });
        let mut operations = vec![insert(None, formatting_context()), insert(Some(0), block)];
        let text_font = if boxed { plain } else { marked };
        operations.push(insert(Some(1), inline_level(text_leaf(Style::default(), text_font, &mut text, "ab"))));
        if boxed {
            let mut inline_block = sized(20.0, 18.0);
            inline_block.layout.display = Display::FlowRoot;
            inline_block.layout.inline = true;
            inline_block.strut = Some(crate::retained::Strut { font: marked, style: SET });
            operations.push(insert(Some(1), inline_block));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = document.snapshot().rects.to_vec();
        let rect = |index: usize| *rects.iter().find(|rect| rect.id == ids[index]).unwrap();
        let painted = document.display_list().commands.iter().find_map(|command| match *command {
            PaintCommand::Text { node, baseline, .. } if node == ids[2] => Some(baseline),
            _ => None,
        });
        assert_eq!(painted, Some(rect(2).y + 12.0));
        (rect(2).y, rect(1).height)
    };
    // A text a pixel under its line's top.
    assert_eq!(tops(0.0, 0.0, false), (1.0, 18.0));
    assert_eq!(tops(8.0, 0.0, false), (8.0, 25.0));
    assert_eq!(tops(8.0, 5.0, false), (8.0, 25.0));
    assert_eq!(tops(8.0, 20.0, false), (21.0, 38.0));
    // A box 18 high on the baseline, 5 over the text's line, and its marks over it.
    assert_eq!(tops(0.0, 0.0, true), (6.0, 23.0));
    assert_eq!(tops(8.0, 0.0, true), (14.0, 31.0));
}

/// The margins above a block are not in its layout's key: one whose annotations took them is laid out again when they
/// change, though nothing in it did.
#[test]
fn ruby_annotations_follow_the_margins_above_their_block() {
    let (mut document, font) = document();
    let mut outer = formatting_context();
    outer.layout.padding.top = Length::Points(0.0);
    let ids = ruby_lines(&mut document, font, outer, 4.0, 0.0);
    assert_eq!(ruby_tops(&document, &ids)[0], 13.0);
    let mut before = sized(300.0, 5.0);
    before.layout.display = Display::Block;
    before.layout.margin.bottom = Length::Points(20.0);
    let inserted = Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: Some(NodeRef::Existing(ids[1])), style: before };
    apply(&mut document, &[inserted], "");
    // 5 of block and 20 of margins: room for the 12.
    assert_eq!(ruby_tops(&document, &ids), [26.0, 13.0, 55.0, 42.0, 25.0, 72.0]);
}

/// An inline-flex that clips its content sits on its first item's baseline as one that does not (Blink: only a block
/// container's inline box takes its bottom margin edge for its overflow; Wikipedia's icon buttons, `inline-flex` with
/// `overflow: hidden`, made their lines 3 px taller).
#[test]
fn an_inline_flex_keeps_its_baseline_whatever_its_overflow() {
    for overflow in [Overflow::Visible, Overflow::Hidden, Overflow::Auto] {
        let (ab, boxed) = beside_ab_as(
            Display::Flex,
            |_, _| {
                let mut style = Style::default();
                style.layout.overflow = overflow;
                style
            },
            |operations, at, font, text| {
                let mut item = text_leaf(Style::default(), font, text, "cd ef");
                item.layout.width = Length::Points(20.0);
                item.layout.shrink = 0.0;
                operations.push(insert(Some(at), item));
            },
        );
        assert_eq!(ab, (0.0, 1.0, 16.0, 16.0), "{overflow:?}");
        assert_eq!(boxed, (16.0, 0.0, 20.0, 36.0), "{overflow:?}");
    }
}

/// A box whose baseline ignores its overflow (document ABI 45, `InlineBaseline`, as Blink's user agent style sets it on
/// a `<button>`: `html_button_element.cc`, `HTMLButtonElement::AdjustStyle`, @158.0.8127.100) sits on its last line
/// though it clips its content, as the inline-block or as the block child it ends with (36 high, its last baseline 31
/// down, "ab" 12 above its own); without a line, its baseline is its style's edge's bottom: the margin box's by default
/// (an empty box with a 2 border, a 4 padding and a 3 bottom margin: 15 down), the border box's (12), the content box's
/// (6). The painted lines agree (`beside_ab`).
#[test]
fn a_button_sits_on_its_last_line_whatever_its_overflow() {
    use crate::flex::{BaselineEdge, InlineBaseline};
    let button = InlineBaseline {
        ignores_overflow: true,
        edge: BaselineEdge::Content,
    };
    for (baseline, ab_top) in [(InlineBaseline::default(), 24.0), (button, 19.0)] {
        // The inline-block clips its two lines.
        let (ab, boxed) = beside_ab(
            |_, _| {
                let mut style = Style::default();
                style.layout.overflow = Overflow::Hidden;
                style.layout.inline_baseline = baseline;
                style
            },
            |operations, at, font, text| operations.push(insert(Some(at), block_text(font, text, "cd ef"))),
        );
        assert_eq!(ab, (0.0, ab_top, 16.0, 16.0), "{baseline:?}");
        assert_eq!(boxed, (16.0, 0.0, 20.0, 36.0), "{baseline:?}");
        // Its block child does.
        let (ab, boxed) = beside_ab(
            |_, _| Style::default(),
            |operations, at, font, text| {
                let mut clipped = block_text(font, text, "cd ef");
                clipped.layout.overflow = Overflow::Hidden;
                clipped.layout.inline_baseline = baseline;
                operations.push(insert(Some(at), clipped));
            },
        );
        assert_eq!(ab, (0.0, ab_top, 16.0, 16.0), "child {baseline:?}");
        assert_eq!(boxed, (16.0, 0.0, 20.0, 36.0), "child {baseline:?}");
    }
    // Empty: (edge, "ab"'s top, the box's top); the strut's baseline is 13 down the line, lower when the box's is.
    for (edge, ab_top, box_top) in
        [(BaselineEdge::Margin, 3.0, 0.0), (BaselineEdge::Border, 1.0, 1.0), (BaselineEdge::Content, 1.0, 7.0)]
    {
        for ignores_overflow in [false, true] {
            let (ab, boxed) = beside_ab(
                |_, _| {
                    let mut style = Style::default();
                    style.layout.border = Edges::all(2.0);
                    style.layout.padding = padding(Length::Points(4.0));
                    style.layout.margin = EdgeLengths {
                        bottom: Length::Points(3.0),
                        ..padding(Length::Points(0.0))
                    };
                    style.layout.inline_baseline = InlineBaseline { ignores_overflow, edge };
                    style
                },
                |_, _, _, _| {},
            );
            assert_eq!(ab, (0.0, ab_top, 16.0, 16.0), "{edge:?}");
            assert_eq!(boxed, (16.0, box_top, 32.0, 12.0), "{edge:?}");
        }
    }
}

/// A cell's own height is the least its row gets, and its content is aligned in the row by the height that content
/// takes (CSS 2.1 §17.5.3, as Chromium): three cells 60 high holding one 18 px line, top, middle and bottom aligned,
/// put it at 0, 21 and 42; collapsed 1 px borders make them 61 high (60 and half of each edge) with the text 1 down
/// from where it would be, past half a border of the table and half of the cell's.
#[test]
fn a_cell_with_a_height_aligns_its_content_in_it() {
    use crate::flex::VerticalAlign;
    let (_, font) = document();
    let build = |collapse: bool| {
        let mut tables = Tables::new(font, 400.0);
        let table = tables.table(0, 0.0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.table.collapse = collapse;
        }
        let row = tables.part(table, Display::TableRow);
        let mut cells = Vec::new();
        for align in [
            VerticalAlign::Top,
            VerticalAlign::Middle,
            VerticalAlign::Bottom,
        ] {
            let cell = tables.cell(row, "ab", 0, 0);
            if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
                style.layout.height = Length::Points(60.0);
                style.layout.vertical_align = align;
                if collapse {
                    style.layout.border = edges(1.0);
                }
            }
            cells.push(cell);
        }
        (tables, table, cells)
    };
    let (tables, table, cells) = build(false);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 48.0, 60.0));
    assert_eq!(at(cells[0]), (0.0, 0.0, 16.0, 60.0));
    assert_eq!(at(cells[0] + 1), (0.0, 0.0, 16.0, 18.0));
    assert_eq!(at(cells[1] + 1), (16.0, 21.0, 16.0, 18.0));
    assert_eq!(at(cells[2] + 1), (32.0, 42.0, 16.0, 18.0));

    let (tables, table, cells) = build(true);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 52.0, 62.0));
    assert_eq!(at(cells[1]), (17.5, 0.5, 17.0, 61.0));
    assert_eq!(at(cells[0] + 1), (1.0, 1.0, 16.0, 18.0));
    assert_eq!(at(cells[1] + 1), (18.0, 22.0, 16.0, 18.0));
    assert_eq!(at(cells[2] + 1), (35.0, 43.0, 16.0, 18.0));
}

/// Captions are outside the table's border (in CSS, in its wrapper box), as wide as its border box: a table with a 2
/// border and 3 padding around one cell of "cdef" (32) is 42 wide, its caption "ab" above it and "g" below it 18
/// high each, its grid box 28 high between them; it paints its background and border around that box only. A
/// caption wider than the grid makes the table as wide as it is, not that and the border.
#[test]
fn captions_are_outside_the_tables_border() {
    let (_, font) = document();
    let caption = |tables: &mut Tables, table: usize, words: &str, bottom: bool| {
        let caption = tables.part(table, Display::TableCaption);
        if let Mutation::Insert { style, .. } = &mut tables.operations[caption] {
            style.layout.table.caption_bottom = bottom;
        }
        let mut leaf = Style::default();
        leaf.layout.display = Display::Block;
        let leaf = text_leaf(leaf, tables.font, &mut tables.text, words);
        tables.add(caption, leaf);
        caption
    };
    let build = |top_words: &str, cell_words: &str| {
        let mut tables = Tables::new(font, 400.0);
        let table = tables.table(0, 0.0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.border = edges(2.0);
            style.layout.padding = padding(Length::Points(3.0));
            style.rgba = 0x00ff_00ff;
            style.border_rgba = INK;
        }
        let top = caption(&mut tables, table, top_words, false);
        let row = tables.part(table, Display::TableRow);
        let cell = tables.cell(row, cell_words, 0, 0);
        let bottom = caption(&mut tables, table, "g", true);
        (tables, table, top, cell, bottom)
    };
    let (tables, table, top, cell, bottom) = build("ab", "cdef");
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 42.0, 64.0));
    assert_eq!(at(top), (0.0, 0.0, 42.0, 18.0));
    assert_eq!(at(cell), (5.0, 23.0, 32.0, 18.0));
    assert_eq!(at(bottom), (0.0, 46.0, 42.0, 18.0));
    let painted: Vec<(u32, PaintRect)> = document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Fill { node, rect, .. } if node == ids[table] => Some((1, rect)),
            PaintCommand::Border { node, rect, .. } if node == ids[table] => Some((2, rect)),
            _ => None,
        })
        .collect();
    assert_eq!(
        painted,
        [
            (1, rect(0.0, 18.0, 42.0, 28.0)),
            (2, rect(0.0, 18.0, 42.0, 28.0))
        ]
    );

    // "abcdefghij" is 80 wide: the table too (its column 70, inside the border and padding).
    let (tables, table, top, cell, _) = build("abcdefghij", "cd");
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table).2, 80.0);
    assert_eq!(at(top), (0.0, 0.0, 80.0, 18.0));
    assert_eq!(at(cell), (5.0, 23.0, 70.0, 18.0));
}

/// Grid strings (document ABI 16): the node keeps them, checked when they are applied (a string the grammar refuses
/// is `InvalidStyle`, a range outside the batch's text `InvalidText`, and the batch changes nothing), patched
/// with the display: the same strings change nothing, new ones change the style.
#[test]
fn grid_strings_are_held_checked_and_patched() {
    use crate::retained::{GridText, Label, grid_part};
    fn put(text: &mut String, string: &str) -> Label {
        let start = text.len() as u32;
        text.push_str(string);
        Label {
            start,
            length: string.len() as u32,
        }
    }
    fn grid(text: &mut String, columns: &str, areas: &str) -> Option<GridText> {
        let mut parts = [Label::default(); grid_part::COUNT];
        parts[grid_part::TEMPLATE_COLUMNS] = put(text, columns);
        parts[grid_part::TEMPLATE_AREAS] = put(text, areas);
        Some(GridText { parts })
    }
    let (mut document, _) = document();
    let mut text = String::new();
    let mut container = sized(300.0, 100.0);
    container.layout.display = Display::Grid;
    container.grid = grid(&mut text, "1fr 4fr", "\"a b\"");
    let mut item = sized(10.0, 10.0);
    item.layout.grid.column_start = flex::GridLine::Line {
        number: 0,
        named: true,
    };
    let mut parts = [Label::default(); grid_part::COUNT];
    parts[grid_part::COLUMN_START] = put(&mut text, "b");
    item.grid = Some(GridText { parts });
    let ids = apply(
        &mut document,
        &[insert(None, container), insert(Some(0), item)],
        &text,
    );
    assert_eq!(
        document.grid_of(ids[0]),
        Some(["1fr 4fr", "", "\"a b\"", "", "", "", "", "", "", ""])
    );
    assert_eq!(
        document.grid_of(ids[1]),
        Some(["", "", "", "", "", "", "", "b", "", ""])
    );
    let patched = |text: &mut String, columns: &str| {
        let mut style = Style::default();
        style.layout.display = Display::Grid;
        style.grid = grid(text, columns, "\"a b\"");
        patch(ids[0], fields::DISPLAY, style)
    };
    // The same strings, elsewhere in the batch's text: nothing changes.
    let revision = document.document_revision();
    let mut text = String::from("xyz");
    let same = patched(&mut text, "1fr 4fr");
    document
        .apply_batch_text(revision, &[same], &text, Some(&mut Host))
        .unwrap();
    assert_eq!(document.document_revision(), revision);
    // New columns.
    let mut text = String::new();
    let new = patched(&mut text, "repeat(2, [c] minmax(10px, 1fr))");
    document
        .apply_batch_text(revision, &[new], &text, Some(&mut Host))
        .unwrap();
    assert_ne!(document.document_revision(), revision);
    assert_eq!(
        document.grid_of(ids[0]).unwrap()[0],
        "repeat(2, [c] minmax(10px, 1fr))"
    );
    // Refused: the batch changes nothing.
    for (columns, error) in [
        ("1fr 4", RetainedError::InvalidStyle),
        ("repeat(auto-fill, 1fr)", RetainedError::InvalidStyle),
    ] {
        let revision = document.document_revision();
        let mut text = String::new();
        let bad = patched(&mut text, columns);
        assert_eq!(
            document
                .apply_batch_text(revision, &[bad], &text, Some(&mut Host))
                .unwrap_err(),
            error
        );
        assert_eq!(
            document.grid_of(ids[0]).unwrap()[0],
            "repeat(2, [c] minmax(10px, 1fr))"
        );
    }
    let mut style = Style::default();
    style.layout.display = Display::Grid;
    let mut parts = [Label::default(); grid_part::COUNT];
    parts[grid_part::TEMPLATE_ROWS] = Label {
        start: 2,
        length: 9,
    };
    style.grid = Some(GridText { parts });
    let revision = document.document_revision();
    assert_eq!(
        document
            .apply_batch_text(
                revision,
                &[patch(ids[0], fields::DISPLAY, style)],
                "abc",
                Some(&mut Host)
            )
            .unwrap_err(),
        RetainedError::InvalidText
    );
    // A line name that is not a name.
    let mut item = Style::default();
    let mut text = String::new();
    let mut parts = [Label::default(); grid_part::COUNT];
    parts[grid_part::ROW_END] = put(&mut text, "1x");
    item.layout.grid.row_end = flex::GridLine::Span {
        count: 1,
        named: true,
    };
    item.grid = Some(GridText { parts });
    let revision = document.document_revision();
    assert_eq!(
        document
            .apply_batch_text(
                revision,
                &[patch(ids[1], fields::DISPLAY, item)],
                &text,
                Some(&mut Host)
            )
            .unwrap_err(),
        RetainedError::InvalidStyle
    );
}

/// A height the parent gives a table (a flex item stretched in a 100 high row, flexed to its 100 width) is its
/// wrapper's, captions included (CSS Tables 3: the wrapper box is the flex item): captions 10 and 20 high leave its
/// grid 70, as Edge lays it out. A table's own height is a minimum: one shorter than its content leaves it at its
/// content's height.
#[test]
fn a_table_given_a_height_shares_it_with_its_captions() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 100.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[0] {
        style.layout.display = Display::Flex;
        style.layout.height = Length::Points(100.0);
        style.layout.align_items = Align::Stretch;
    }
    let table = tables.table(0, 0.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.grow = 1.0;
    }
    let caption = |tables: &mut Tables, height: f64, bottom: bool| {
        let caption = tables.part(table, Display::TableCaption);
        if let Mutation::Insert { style, .. } = &mut tables.operations[caption] {
            style.layout.height = Length::Points(height);
            style.layout.table.caption_bottom = bottom;
        }
        caption
    };
    let top = caption(&mut tables, 10.0, false);
    let bottom = caption(&mut tables, 20.0, true);
    let row = tables.part(table, Display::TableRow);
    let cell = tables.part(row, Display::TableCell);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 100.0, 100.0));
    assert_eq!(at(top), (0.0, 0.0, 100.0, 10.0));
    assert_eq!(at(row), (0.0, 10.0, 100.0, 70.0));
    assert_eq!(at(cell), (0.0, 10.0, 100.0, 70.0));
    assert_eq!(at(bottom), (0.0, 80.0, 100.0, 20.0));

    // Its own height, 5, below its one line of text: 18.
    let mut tables = Tables::new(font, 100.0);
    let table = tables.table(0, 0.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.height = Length::Points(5.0);
    }
    let row = tables.part(table, Display::TableRow);
    tables.cell(row, "ab", 0, 0);
    let (document, ids) = table_rects(&tables);
    assert_eq!(rect_in(&document, &ids, table), (0.0, 0.0, 16.0, 18.0));
}

/// A table cell holding one block `height` high (20 wide), its `vertical-align` and own height (NaN for none): the
/// cell and the block.
fn cell_with_block(
    tables: &mut Tables,
    row: usize,
    align: crate::flex::VerticalAlign,
    own: f64,
    height: f64,
) -> (usize, usize) {
    let mut cell = Style::default();
    cell.layout.display = Display::TableCell;
    cell.layout.vertical_align = align;
    if !own.is_nan() {
        cell.layout.height = Length::Points(own);
    }
    let cell = tables.add(row, cell);
    let mut block = sized(20.0, height);
    block.layout.display = Display::Block;
    (cell, tables.add(cell, block))
}

/// A row's baseline as Edge 158 finds it (WPT CSS2 `table-height-algorithm-012`, `-021`, `table-valign-001`,
/// css-tables `baseline-empty-cell-001`, `table-cell-baseline-static-position`): `text-top` is the baseline for a
/// cell; a cell's own height is a floor for its row and adds nothing below the baseline; a cell that spans rows is
/// on its first row's baseline and lowers it; an empty cell has no part in it; an absolute box alone in a cell
/// keeps its static position.
#[test]
fn a_rows_baseline_is_its_cells_that_hold_something() {
    use crate::flex::{Position, VerticalAlign};
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let row = tables.part(table, Display::TableRow);
    // A block without a line has its bottom as baseline: 10, 30 and (spanning two rows) 40 down.
    let (own, short) = cell_with_block(&mut tables, row, VerticalAlign::TextTop, 100.0, 10.0);
    let (_, tall) = cell_with_block(&mut tables, row, VerticalAlign::Baseline, f64::NAN, 30.0);
    let (spanning, deep) = cell_with_block(&mut tables, row, VerticalAlign::Baseline, f64::NAN, 40.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[spanning] {
        style.layout.table.row_span = 2;
    }
    let mut empty = Style::default();
    empty.layout.display = Display::TableCell;
    empty.layout.height = Length::Points(60.0);
    let empty = tables.add(row, empty);
    let mut alone = Style::default();
    alone.layout.display = Display::TableCell;
    let alone = tables.add(row, alone);
    let mut absolute = sized(5.0, 5.0);
    absolute.layout.display = Display::Block;
    absolute.layout.position = Position::Absolute;
    let absolute = tables.add(alone, absolute);
    let second = tables.part(table, Display::TableRow);
    let (_, below) = cell_with_block(&mut tables, second, VerticalAlign::Top, f64::NAN, 7.0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    // The baseline is 40 down (the spanning cell's); the first row stays 100 high, the cell's own height.
    assert_eq!(at(row).3, 100.0);
    assert_eq!(at(own).3, 100.0);
    assert_eq!(at(short).1, 30.0);
    assert_eq!(at(tall).1, 10.0);
    assert_eq!(at(deep).1, 0.0);
    assert_eq!(at(empty).3, 100.0);
    assert_eq!(at(absolute).1, 0.0);
    assert_eq!(at(second).1, 100.0);
    assert_eq!(at(below).1, 100.0);
    assert_eq!(at(table).3, 107.0);
}

/// A cell's percentage padding is of its row's width: the table's content width less its first and last spacing
/// (Edge 158, WPT css-tables `tentative/padding-percentage`: a column 100 wide between spacings of 10, the cell's
/// `padding-left: 100%` is 100).
#[test]
fn a_cells_percentage_padding_is_of_its_rows_width() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 10.0);
    let row = tables.part(table, Display::TableRow);
    let mut cell = Style::default();
    cell.layout.display = Display::TableCell;
    cell.layout.padding.left = Length::Percent(100.0);
    let cell = tables.add(row, cell);
    let mut block = sized(100.0, 25.0);
    block.layout.display = Display::Block;
    let block = tables.add(cell, block);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 120.0, 45.0));
    assert_eq!(at(cell), (10.0, 10.0, 100.0, 25.0));
    assert_eq!(at(block).0, 110.0);
}

/// A cell's rows are sized with its percentage padding taken of the table's whole content width, and the cell is
/// then padded by the percentage of its row's width (Edge 158, WPT css-tables `tentative/element-sizing`:
/// `padding: 30%` in a table 120 wide with spacings of 10: the row 18 + 2 x 36 high, the cell padded by 30).
#[test]
fn a_cells_percentage_padding_sizes_its_row_with_the_tables_width() {
    use crate::flex::VerticalAlign;
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 10.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.width = Length::Points(120.0);
    }
    let row = tables.part(table, Display::TableRow);
    let mut cell = Style::default();
    cell.layout.display = Display::TableCell;
    cell.layout.vertical_align = VerticalAlign::Top;
    let side = Length::Percent(30.0);
    (cell.layout.padding.left, cell.layout.padding.right) = (side, side);
    (cell.layout.padding.top, cell.layout.padding.bottom) = (side, side);
    let cell = tables.add(row, cell);
    let mut block = sized(40.0, 18.0);
    block.layout.display = Display::Block;
    let block = tables.add(cell, block);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 120.0, 110.0));
    assert_eq!(at(cell), (10.0, 10.0, 100.0, 90.0));
    assert_eq!(at(block), (40.0, 40.0, 40.0, 18.0));
}

/// A cell's children's percentage heights are of its height only when it has one of its own, or when its rows made
/// it taller than its content in a table that has a height (Edge 158, WPT css-tables
/// `percent-height-table-cell-child` and `height-distribution/percentage-sizing-of-table-cell-children-006`).
#[test]
fn a_cells_children_take_percentages_of_a_height_it_was_given() {
    let (_, font) = document();
    // The cell and its block of 50% around a block 100 high, in a table `table_height` high (NaN: none) beside a
    // cell `beside` high: the block of 50%'s height.
    let half = |table_height: f64, own: f64, beside: f64| {
        let mut tables = Tables::new(font, 400.0);
        let table = tables.table(0, 0.0);
        if let (false, Mutation::Insert { style, .. }) = (table_height.is_nan(), &mut tables.operations[table]) {
            style.layout.height = Length::Points(table_height);
        }
        let row = tables.part(table, Display::TableRow);
        let mut cell = Style::default();
        cell.layout.display = Display::TableCell;
        if !own.is_nan() {
            cell.layout.height = Length::Points(own);
        }
        let cell = tables.add(row, cell);
        let mut outer = Style::default();
        outer.layout.display = Display::Block;
        outer.layout.height = Length::Percent(50.0);
        let outer = tables.add(cell, outer);
        let mut inner = sized(20.0, 100.0);
        inner.layout.display = Display::Block;
        tables.add(outer, inner);
        let mut other = Style::default();
        other.layout.display = Display::TableCell;
        other.layout.height = Length::Points(beside);
        tables.add(row, other);
        let (document, ids) = table_rects(&tables);
        (rect_in(&document, &ids, cell).3, rect_in(&document, &ids, outer).3)
    };
    // Its content's height, 100: nothing to take half of. Taller beside a cell 300 high, in a table without a
    // height: nothing either.
    assert_eq!(half(f64::NAN, f64::NAN, 0.0), (100.0, 100.0));
    assert_eq!(half(f64::NAN, f64::NAN, 300.0), (300.0, 100.0));
    // In a table 300 high, the cell grown to 300: 150. With 300 of its own: 150.
    assert_eq!(half(300.0, f64::NAN, 0.0), (300.0, 150.0));
    assert_eq!(half(f64::NAN, 300.0, 0.0), (300.0, 150.0));
}

/// A table's height above its rows' goes to its bodies when it has one, its header keeping its height; a row
/// group's own height goes to its rows without a height of their own, and its rows' percentages are of it (Edge
/// 158, WPT css-tables `height-distribution/extra-height-given-to-all-row-groups-004` and
/// `tentative/tbody-height-redistribution`).
#[test]
fn a_tables_height_goes_to_its_bodies_and_a_groups_to_its_free_rows() {
    use crate::flex::VerticalAlign;
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.height = Length::Points(100.0);
    }
    let head = tables.part(table, Display::TableHeaderGroup);
    let head_row = tables.part(head, Display::TableRow);
    cell_with_block(&mut tables, head_row, VerticalAlign::Top, f64::NAN, 10.0);
    let body = tables.part(table, Display::TableRowGroup);
    let body_row = tables.part(body, Display::TableRow);
    cell_with_block(&mut tables, body_row, VerticalAlign::Top, f64::NAN, 10.0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table).3, 100.0);
    assert_eq!((at(head).1, at(head).3), (0.0, 10.0));
    assert_eq!((at(body).1, at(body).3), (10.0, 90.0));
    assert_eq!(at(body_row).3, 90.0);

    // A group 100 high: its 10 high row stays, the other takes 90.
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let body = tables.part(table, Display::TableRowGroup);
    if let Mutation::Insert { style, .. } = &mut tables.operations[body] {
        style.layout.height = Length::Points(100.0);
    }
    let fixed = tables.part(body, Display::TableRow);
    if let Mutation::Insert { style, .. } = &mut tables.operations[fixed] {
        style.layout.height = Length::Points(10.0);
    }
    tables.part(fixed, Display::TableCell);
    let free = tables.part(body, Display::TableRow);
    cell_with_block(&mut tables, free, VerticalAlign::Top, f64::NAN, 18.0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(body).3, 100.0);
    assert_eq!(at(fixed).3, 10.0);
    assert_eq!((at(free).1, at(free).3), (10.0, 90.0));

    // Rows of 25% and 50% of a group 100 high, and one without a height: 25, 50 and 25.
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let body = tables.part(table, Display::TableRowGroup);
    if let Mutation::Insert { style, .. } = &mut tables.operations[body] {
        style.layout.height = Length::Points(100.0);
    }
    let rows: Vec<usize> = [25.0, 50.0, f64::NAN]
        .into_iter()
        .map(|percent: f64| {
            let row = tables.part(body, Display::TableRow);
            if let (false, Mutation::Insert { style, .. }) = (percent.is_nan(), &mut tables.operations[row]) {
                style.layout.height = Length::Percent(percent);
            }
            cell_with_block(&mut tables, row, VerticalAlign::Top, f64::NAN, 18.0);
            row
        })
        .collect();
    let (document, ids) = table_rects(&tables);
    let heights: Vec<f64> = rows.iter().map(|&row| rect_in(&document, &ids, row).3).collect();
    assert_eq!(heights, [25.0, 50.0, 25.0]);
}

/// The lines beside a float with a `shape-outside` come up to its shape (a triangle: 60 wide at its top, nothing 54
/// lower), and to its margin box again once it has none; a word too wide for the room goes down until it has it; another
/// float keeps to the margin box.
#[test]
fn lines_come_up_to_the_shape_of_a_float() {
    use crate::flex::{Float, Position};
    use crate::retained::{Strut, grid_part};
    let triangle = "m 0 0 p 0 0 0 0 60 0 0 0 0 0 54 0";
    let lay_out = |words: &[&str]| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(100.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut float = sized(60.0, 54.0);
        float.layout.display = Display::Block;
        float.layout.float = Float::Left;
        let mut second = float;
        second.layout.width = Length::Points(10.0);
        float.grid = grid_text(&mut text, &[(grid_part::SHAPE, triangle)]);
        let mut operations = vec![insert(None, block), insert(Some(0), float), insert(Some(0), second)];
        for word in words {
            let mut style = text_leaf(Style::default(), font, &mut text, word);
            style.layout.display = Display::Block;
            style.layout.inline = true;
            style.layout.shrink = 1.0;
            operations.push(insert(Some(0), style));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        let places: Vec<(f64, f64)> = rects[2..].iter().map(|rect| (rect.0, rect.1)).collect();
        (document, ids, float, places)
    };
    // (The second float is beside the first one's margin box, and lines are beside both: where the shape leaves more room
    // than the second float, the second float is what they keep to.)
    let (.., places) = lay_out(&["aaa ", "bbb "]);
    assert_eq!(places, [(60.0, 0.0), (70.0, 1.0), (70.0, 19.0)]);

    let alone = |words: &[&str], shape: bool| {
        let (mut document, ids, mut float, _) = lay_out(words);
        // Without the second float, the lines are as far as the shape; without the shape, as far as the float.
        let mut hidden = float;
        hidden.grid = None;
        hidden.layout.display = Display::None;
        let mut text = String::new();
        float.grid = if shape { grid_text(&mut text, &[(grid_part::SHAPE, triangle)]) } else { None };
        apply(
            &mut document,
            &[patch(ids[2], fields::DISPLAY, hidden), patch(ids[1], fields::DISPLAY, float)],
            &text,
        );
        rects_of(&document, &ids)[3..].iter().map(|rect| (rect.0, rect.1)).collect::<Vec<_>>()
    };
    let words = ["aaaa ", "bbbb ", "cccc ", "dddd"];
    assert_eq!(alone(&words, true), [(60.0, 1.0), (40.0, 19.0), (20.0, 37.0), (56.0, 37.0)]);
    assert_eq!(alone(&words, false), [(60.0, 1.0), (60.0, 19.0), (60.0, 37.0), (0.0, 55.0)]);
    // 88 wide: there is room for it 43.2 lower, looked for a pixel at a time.
    assert_eq!(alone(&["aaaabbbbccc"], true), [(60.0 * (1.0 - 44.0 / 54.0), 45.0)]);
}

/// `text-box-trim` and `text-box-edge` (CSS Inline 3 §5): lines of 18, their text from 1 to 17 with its baseline at 13. A
/// block's first line starts, and its last ends, at the edge its own block says; through its first and last children, but
/// not past a border; what comes after it follows, and its glyphs are where its lines are.
#[test]
fn the_ends_of_a_blocks_lines_are_trimmed() {
    use crate::flex::text_box::{ALPHABETIC, BOTH, END, EX, START};
    use crate::flex::Position;
    use crate::retained::Strut;
    let block = |font: u32, text_box: u8| {
        let mut block = sized(100.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.layout.text_box = text_box;
        block.strut = Some(Strut { font, style: SET });
        block
    };
    // A root with two trimmed blocks of these styles around each other, two lines in the inner one's first child and
    // one in its second, then a block after them.
    let lay_out = |outer: u8, inner: u8, line: u8, border: f64| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut word = |string: &str| {
            let mut style = text_leaf(Style::default(), font, &mut text, string);
            style.layout.display = Display::Block;
            style.layout.inline = true;
            style.layout.shrink = 1.0;
            style
        };
        let words = [word("aaaabbbb "), word("ccccdddd"), word("e"), word("f")];
        let mut bordered = block(font, inner);
        bordered.layout.border.top = border;
        let operations = [
            insert(None, block(font, 0)),
            insert(Some(0), block(font, outer)),
            insert(Some(1), bordered),
            insert(Some(2), block(font, line)),
            insert(Some(3), words[0]),
            insert(Some(3), words[1]),
            insert(Some(2), block(font, line)),
            insert(Some(6), words[2]),
            insert(Some(0), block(font, line)),
            insert(Some(8), words[3]),
        ];
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        let list = document.display_list();
        let baselines: Vec<f64> = list
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Text { baseline, .. } => Some(baseline),
                _ => None,
            })
            .collect();
        ([rects[1].3, rects[2].3, rects[3].3, rects[6].3], rects[8].1, baselines)
    };
    assert_eq!(lay_out(0, 0, 0, 0.0), ([54.0, 54.0, 36.0, 18.0], 54.0, vec![13.0, 31.0, 49.0, 67.0]));
    // To the text: a pixel at each end.
    assert_eq!(lay_out(BOTH, 0, 0, 0.0), ([52.0, 52.0, 35.0, 17.0], 52.0, vec![12.0, 30.0, 48.0, 65.0]));
    // To the x-height (8, half the font's size) and the baseline, which the blocks of the lines say.
    let edges = EX | ALPHABETIC;
    assert_eq!(lay_out(START, 0, edges, 0.0), ([49.0, 49.0, 31.0, 18.0], 49.0, vec![8.0, 26.0, 44.0, 62.0]));
    assert_eq!(lay_out(START, END, edges, 0.0), ([44.0, 44.0, 31.0, 13.0], 44.0, vec![8.0, 26.0, 44.0, 57.0]));
    // A border between them keeps the first line whole, not one inside the block that trims.
    assert_eq!(lay_out(BOTH, 0, edges, 3.0), ([52.0, 52.0, 36.0, 13.0], 52.0, vec![16.0, 34.0, 52.0, 65.0]));
    assert_eq!(lay_out(0, START, edges, 3.0).0, [52.0, 52.0, 31.0, 18.0]);
}

/// A grid's strings in the batch's text: `parts` by `grid_part` (empty for none).
fn grid_text(text: &mut String, parts: &[(usize, &str)]) -> Option<crate::retained::GridText> {
    use crate::retained::{GridText, Label, grid_part};
    let mut labels = [Label::default(); grid_part::COUNT];
    for &(part, string) in parts {
        let start = text.len() as u32;
        text.push_str(string);
        labels[part] = Label {
            start,
            length: string.len() as u32,
        };
    }
    Some(GridText { parts: labels })
}

/// A grid container `width` wide (its height automatic) with `parts` and gaps.
fn grid_container(
    text: &mut String,
    width: f64,
    gaps: (f64, f64),
    parts: &[(usize, &str)],
) -> Style {
    let mut grid = sized(width, 0.0);
    grid.layout.display = Display::Grid;
    grid.layout.height = Length::Auto;
    grid.layout.align_items = Align::Stretch;
    grid.layout.justify_content = flex::JustifyContent::Stretch;
    grid.layout.column_gap = Length::Points(gaps.0);
    grid.layout.row_gap = Length::Points(gaps.1);
    grid.grid = grid_text(text, parts);
    grid
}

/// A grid item `height` high, its width automatic (stretched), at `columns` and `rows`.
fn grid_item(
    height: f64,
    columns: (flex::GridLine, flex::GridLine),
    rows: (flex::GridLine, flex::GridLine),
) -> Style {
    let mut item = sized(0.0, height);
    item.layout.width = Length::Auto;
    item.layout.align_self = Align::Auto;
    (item.layout.grid.column_start, item.layout.grid.column_end) = columns;
    (item.layout.grid.row_start, item.layout.grid.row_end) = rows;
    item
}

mod grid_a;
mod grid_e;

fn rects_of(document: &UiDocument, ids: &[NodeId]) -> Vec<(f64, f64, f64, f64)> {
    let rects = document.snapshot().rects.to_vec();
    ids.iter()
        .map(|id| {
            let rect = rects.iter().find(|rect| rect.id == *id).unwrap();
            (rect.x, rect.y, rect.width, rect.height)
        })
        .collect()
}

/// A length in points, `auto` for none.
fn length(value: Option<f64>) -> Length {
    value.map_or(Length::Auto, Length::Points)
}

/// A block box of that content size (`auto` where none), static, content-box, shrinking, its items aligned as normal:
/// the box the layout tests compare with Edge build their pages of.
fn block_of(width: Option<f64>, height: Option<f64>) -> Style {
    let mut style = sized(0.0, 0.0);
    style.layout.display = crate::flex::Display::Block;
    style.layout.position = crate::flex::Position::Static;
    style.layout.box_sizing = BoxSizing::ContentBox;
    style.layout.shrink = 1.0;
    style.layout.align_items = Align::Normal;
    style.layout.width = length(width);
    style.layout.height = length(height);
    style
}

/// Nodes as (parent index in the list, style) in a block of 1000 by 600, the first the box measured from: their rects
/// (x, y, width, height), as Edge gives them.
fn lay_out(nodes: &[(Option<usize>, Style)]) -> Vec<[f64; 4]> {
    let (mut document, _) = document();
    let mut operations = vec![insert(None, block_of(Some(1000.0), Some(600.0)))];
    for &(parent, style) in nodes {
        operations.push(insert(Some(parent.map_or(0, |parent| parent + 1)), style));
    }
    let ids = apply(&mut document, &operations, "");
    rects_of(&document, &ids)[1..]
        .iter()
        .map(|rect| [rect.0, rect.1, rect.2, rect.3])
        .collect()
}

/// `grid-template-columns: 1fr 4fr 1fr` in 620 with gaps of 10 and 5 (the cheatsheet's wide layout): columns 100,
/// 400 and 100; an item across the three columns on the first row, the others auto-placed in the second.
#[test]
fn a_grid_shares_its_width_among_fr_columns() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        620.0,
        (10.0, 5.0),
        &[(grid_part::TEMPLATE_COLUMNS, "1fr 4fr 1fr")],
    );
    let auto = (GridLine::Auto, GridLine::Auto);
    let wide = (
        GridLine::Line {
            number: 1,
            named: false,
        },
        GridLine::Span {
            count: 3,
            named: false,
        },
    );
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), grid_item(20.0, wide, auto)),
            insert(Some(0), grid_item(20.0, auto, auto)),
            insert(Some(0), grid_item(20.0, auto, auto)),
            insert(Some(0), grid_item(20.0, auto, auto)),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 620.0, 45.0),
            (0.0, 0.0, 620.0, 20.0),
            (0.0, 25.0, 100.0, 20.0),
            (110.0, 25.0, 400.0, 20.0),
            (520.0, 25.0, 100.0, 20.0),
        ]
    );
}

/// Template areas name lines: `grid-area: main` is the area `main`; the explicit grid is as large as the areas.
#[test]
fn grid_areas_place_their_items() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        300.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "100px 1fr"),
            (grid_part::TEMPLATE_AREAS, "\"head head\" \"nav main\""),
        ],
    );
    let named = GridLine::Line {
        number: 0,
        named: true,
    };
    let area = |text: &mut String, name: &str| {
        let mut item = grid_item(10.0, (named, named), (named, named));
        item.grid = grid_text(
            text,
            &[
                (grid_part::ROW_START, name),
                (grid_part::ROW_END, name),
                (grid_part::COLUMN_START, name),
                (grid_part::COLUMN_END, name),
            ],
        );
        item
    };
    let main = area(&mut text, "main");
    let nav = area(&mut text, "nav");
    let head = area(&mut text, "head");
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), main),
            insert(Some(0), nav),
            insert(Some(0), head),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids[1..]),
        [
            (100.0, 10.0, 200.0, 10.0),
            (0.0, 10.0, 100.0, 10.0),
            (0.0, 0.0, 300.0, 10.0)
        ]
    );
}

/// `repeat(auto-fill, 100px)` in 350: three columns; five items fill two rows.
#[test]
fn auto_fill_repeats_as_many_tracks_as_fit() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        350.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "repeat(auto-fill, 100px)")],
    );
    let auto = (GridLine::Auto, GridLine::Auto);
    let mut operations = vec![insert(None, grid)];
    for _ in 0..5 {
        operations.push(insert(Some(0), grid_item(10.0, auto, auto)));
    }
    let ids = apply(&mut document, &operations, &text);
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 350.0, 20.0),
            (0.0, 0.0, 100.0, 10.0),
            (100.0, 0.0, 100.0, 10.0),
            (200.0, 0.0, 100.0, 10.0),
            (0.0, 10.0, 100.0, 10.0),
            (100.0, 10.0, 100.0, 10.0),
        ]
    );
}

/// A grid with a ratio and a minimum height only repeats `auto-fill` columns to fill the minimum width the ratio
/// transfers (CSS Sizing 4 §5.2.1; Edge 158, WPT css-grid `grid-definition/grid-auto-repeat-aspect-ratio-001`): an
/// inline grid `aspect-ratio: 1/1; min-height: 60px` of `repeat(auto-fill, 50px)` has two columns, 100 by 100.
#[test]
fn auto_fill_repeats_to_a_minimum_a_ratio_transfers() {
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut grid = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "repeat(auto-fill, 50px)")],
    );
    grid.layout.inline = true;
    grid.layout.width = Length::Auto;
    grid.layout.min_height = Length::Points(60.0);
    grid.layout.aspect_ratio = Some(1.0);
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), grid)], &text);
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].2, rects[1].3), (100.0, 100.0));
}

/// A grid whose height comes from its ratio is never shorter than its rows (CSS Sizing 4 §5.1, its automatic minimum;
/// Edge 158, WPT css-sizing `aspect-ratio/grid-aspect-ratio-039`): 100 wide, `aspect-ratio: 2/1`, it is 50 high empty
/// and 100 high around a 100 high item; `min-height: 0` keeps it at 50.
#[test]
fn a_grid_s_ratio_height_is_never_below_its_rows() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    for (item, min_height, expected) in [
        (false, Length::Auto, 50.0),
        (true, Length::Auto, 100.0),
        (true, Length::Points(0.0), 50.0),
    ] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut grid = grid_container(&mut text, 100.0, (0.0, 0.0), &[(grid_part::TEMPLATE_COLUMNS, "auto")]);
        grid.layout.aspect_ratio = Some(2.0);
        grid.layout.min_height = min_height;
        let mut operations = vec![insert(None, root), insert(Some(0), grid)];
        if item {
            let auto = (GridLine::Auto, GridLine::Auto);
            operations.push(insert(Some(1), grid_item(100.0, auto, auto)));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[1].2, rects[1].3), (100.0, expected), "{item} {min_height:?}");
    }
}

/// A grid flex item of two `auto` columns holding "ab" (16) and "cdef" (32), 4 apart, is its max-content wide (52).
#[test]
fn a_grid_has_intrinsic_widths() {
    use crate::retained::grid_part;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut row = sized(400.0, 100.0);
    row.layout.align_items = Align::FlexStart;
    let mut grid = grid_container(
        &mut text,
        0.0,
        (4.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "auto auto")],
    );
    grid.layout.width = Length::Auto;
    grid.layout.justify_content = flex::JustifyContent::FlexStart;
    let mut ab = text_leaf(Style::default(), font, &mut text, "ab");
    ab.layout.display = Display::Block;
    let mut cdef = text_leaf(Style::default(), font, &mut text, "cdef");
    cdef.layout.display = Display::Block;
    let ids = apply(
        &mut document,
        &[
            insert(None, row),
            insert(Some(0), grid),
            insert(Some(1), ab),
            insert(Some(1), cdef),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids[1..]),
        [
            (0.0, 0.0, 52.0, 18.0),
            (0.0, 0.0, 16.0, 18.0),
            (20.0, 0.0, 32.0, 18.0)
        ]
    );
}

/// A grid of 30 items laid out again at three widths allocates nothing once warm.
#[test]
fn grids_lay_out_without_allocating() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    document.verify_commits = false;
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        400.0,
        (4.0, 4.0),
        &[
            (
                grid_part::TEMPLATE_COLUMNS,
                "[a] minmax(20px, 1fr) repeat(auto-fill, minmax(30px, 1fr)) [b]",
            ),
            (grid_part::AUTO_ROWS, "minmax(10px, auto)"),
        ],
    );
    let auto = (GridLine::Auto, GridLine::Auto);
    let mut operations = vec![insert(None, grid)];
    for index in 0..30 {
        let span = (
            GridLine::Auto,
            GridLine::Span {
                count: 1 + index % 3,
                named: false,
            },
        );
        operations.push(insert(Some(0), grid_item(5.0 + index as f64, span, auto)));
    }
    let root = apply(&mut document, &operations, &text)[0];
    let run = |document: &mut UiDocument| {
        for width in [400.0, 180.0, 90.0] {
            let mut style = Style::default();
            style.layout.width = Length::Points(width);
            let revision = document.document_revision();
            document
                .apply_batch_text(
                    revision,
                    &[patch(root, fields::WIDTH, style)],
                    "",
                    Some(&mut Host),
                )
                .unwrap();
        }
    };
    for _ in 0..4 {
        run(&mut document);
    }
    let before = allocations();
    for _ in 0..10 {
        run(&mut document);
    }
    assert_eq!(allocations(), before);
}

/// A grid whose height is automatic sizes its rows again in the height they give it: a `0.5fr` row holding an item of
/// no minimum height with 100 of content makes the grid 50 high (its fraction a max-content one: the content's 100,
/// half of it), then takes half of that, 25 (CSS Grid 1 §7.2.1, §11.7, as Chromium).
#[test]
fn a_grid_sizes_its_rows_again_in_its_height() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        20.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "20px"),
            (grid_part::TEMPLATE_ROWS, "0.5fr"),
        ],
    );
    let mut item = grid_item(
        0.0,
        (GridLine::Auto, GridLine::Auto),
        (GridLine::Auto, GridLine::Auto),
    );
    item.layout.height = Length::Auto;
    item.layout.min_height = Length::Points(0.0);
    item.layout.display = Display::Block;
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), item),
            insert(Some(1), sized(20.0, 100.0)),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 20.0, 50.0),
            (0.0, 0.0, 20.0, 25.0),
            (0.0, 0.0, 20.0, 100.0)
        ]
    );
}

/// An absolutely positioned child of a grid is positioned in the area its lines name (CSS Grid 1 §9): `2 / 3` and row
/// `2` of 100 px columns and 50 px rows, in a grid with 10 of padding, put its insets 5 from (110, 60); with `auto`
/// lines its containing block is the padding box.
#[test]
fn an_absolute_child_of_a_grid_sits_in_its_area() {
    use crate::flex::{GridLine, Position};
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        320.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "100px 100px 100px"),
            (grid_part::TEMPLATE_ROWS, "50px 50px"),
        ],
    );
    grid.layout.padding = padding(Length::Points(10.0));
    grid.layout.box_sizing = flex::BoxSizing::ContentBox;
    grid.layout.width = Length::Points(300.0);
    let absolute = |columns: (GridLine, GridLine), rows: (GridLine, GridLine)| {
        let mut item = sized(20.0, 20.0);
        item.layout.position = Position::Absolute;
        item.layout.inset.left = Length::Points(5.0);
        item.layout.inset.top = Length::Points(5.0);
        (item.layout.grid.column_start, item.layout.grid.column_end) = columns;
        (item.layout.grid.row_start, item.layout.grid.row_end) = rows;
        item
    };
    let line = |number| GridLine::Line {
        number,
        named: false,
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(
                Some(0),
                absolute((line(2), line(3)), (line(2), GridLine::Auto)),
            ),
            insert(
                Some(0),
                absolute(
                    (GridLine::Auto, GridLine::Auto),
                    (GridLine::Auto, GridLine::Auto),
                ),
            ),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 320.0, 120.0),
            (115.0, 65.0, 20.0, 20.0),
            (5.0, 5.0, 20.0, 20.0)
        ]
    );
}

/// A percentage row gap in a grid of indefinite height is none for the grid's height, then that height's between the
/// rows (Edge 158, WPT css-grid `alignment/grid-gutters-014`): two rows of 50 make a grid 100 high, 15% then opens 15
/// between them, the second row at 65, overflowing.
#[test]
fn a_percentage_row_gap_resolves_against_the_height_it_gives() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut grid = grid_container(
        &mut text,
        100.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "100px"), (grid_part::TEMPLATE_ROWS, "auto auto")],
    );
    grid.layout.row_gap = Length::Percent(15.0);
    let line = |number: i32| GridLine::Line { number, named: false };
    let item = |row: i32| grid_item(50.0, (line(1), GridLine::Auto), (line(row), GridLine::Auto));
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), grid), insert(Some(1), item(1)), insert(Some(1), item(2))],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1].3, 100.0);
    assert_eq!((rects[2].1, rects[3].1), (0.0, 65.0));
}

/// An item whose content's width follows its height sizes its column again once its rows are sized (CSS Grid 2 §12.1
/// step 3; Edge 158, WPT css-grid `grid-items/grid-item-inline-contribution-002`, `-003`): in a grid of no width with
/// two `auto` columns, a 10 by 10 canvas `height: 100%` in an item `height: 100%`, or stretched, beside a 100 high
/// block makes its column 100 wide, the canvas 100 by 100.
#[test]
fn an_item_s_content_width_follows_the_height_its_rows_give() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    for (percent, align) in [(true, Align::Auto), (false, Align::Auto), (false, Align::Normal)] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut grid = grid_container(
            &mut text,
            0.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, "auto auto"), (grid_part::TEMPLATE_ROWS, "auto")],
        );
        grid.layout.align_items = if align == Align::Normal { Align::Normal } else { Align::Stretch };
        let line = |number: i32| GridLine::Line { number, named: false };
        let mut first = grid_item(0.0, (line(1), GridLine::Auto), (line(1), GridLine::Auto));
        first.layout.display = Display::Block;
        first.layout.height = if percent { Length::Percent(100.0) } else { Length::Auto };
        let mut canvas = sized(0.0, 0.0);
        canvas.layout.display = Display::FlowRoot;
        canvas.layout.inline = true;
        canvas.layout.box_sizing = BoxSizing::ContentBox;
        canvas.layout.width = Length::Auto;
        canvas.layout.height = Length::Percent(100.0);
        canvas.layout.aspect_ratio = Some(1.0);
        let mut second = grid_item(0.0, (line(2), GridLine::Auto), (line(1), GridLine::Auto));
        second.layout.display = Display::Block;
        second.layout.height = Length::Auto;
        let mut tall = sized(0.0, 100.0);
        tall.layout.display = Display::Block;
        tall.layout.width = Length::Auto;
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), grid),
                insert(Some(1), first),
                insert(Some(2), canvas),
                insert(Some(1), second),
                insert(Some(4), tall),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[2].2, rects[2].3), (100.0, 100.0), "{percent} {align:?}");
        assert_eq!((rects[3].2, rects[3].3), (100.0, 100.0), "{percent} {align:?}");
        assert_eq!(rects[4].0, 100.0, "{percent} {align:?}");
    }
}

/// `align-items: baseline` in a grid (CSS Grid 1 §10.6, §11.5): two `auto` columns of 50 high grids without a baseline
/// (their bottom, 50) and 20 high grids whose baseline is their 10 high item's bottom. The first row shares 50, so the
/// 20 high grid goes down 40 and the row is 60 (its shim counted); the second row starts there, its 20 high grid at 100.
#[test]
fn grid_items_share_their_row_baseline() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        100.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "auto auto")],
    );
    grid.layout.height = Length::Points(100.0);
    grid.layout.align_items = Align::Baseline;
    let auto = (GridLine::Auto, GridLine::Auto);
    let inner = |height: f64| {
        let mut style = grid_item(height, auto, auto);
        style.layout.display = Display::Grid;
        style.layout.width = Length::Points(50.0);
        style
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), inner(50.0)),
            insert(Some(0), inner(20.0)),
            insert(Some(2), inner(10.0)),
            insert(Some(0), inner(20.0)),
            insert(Some(4), inner(10.0)),
            insert(Some(0), inner(50.0)),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 100.0, 100.0),
            (0.0, 0.0, 50.0, 50.0),
            (50.0, 40.0, 50.0, 20.0),
            (50.0, 40.0, 50.0, 10.0),
            (0.0, 100.0, 50.0, 20.0),
            (0.0, 100.0, 50.0, 10.0),
            (50.0, 60.0, 50.0, 50.0),
        ]
    );
}

/// `safe` in a grid (CSS Box Alignment 3 §4.4): tracks that overflow their container with `safe center` content
/// alignment start at its content box (Chromium 158, grid_track_sizing_algorithm.cc `ComputeFirstSetGeometry`, the
/// free space clamped to zero), and an item too big for its area with `safe center` self alignment starts at the
/// area's start (layout_utils.cc `AlignmentOffset`). A 150 px track in a 100 px grid: -25 unsafe, 0 safe; a 150 × 150
/// item in a 100 px area the same, across and along; one that fits (50) is centered either way.
#[test]
fn safe_grid_alignment_starts_what_overflows_at_the_start() {
    use crate::flex::{AlignContent, GridLine, Justify, JustifyAlign, JustifyContent};
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    for safe in [false, true] {
        let edge = if safe { 0.0 } else { -25.0 };
        // Content alignment of the tracks.
        let (mut tracks, _) = document();
        let mut text = String::new();
        let mut grid = grid_container(
            &mut text,
            100.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, "150px"), (grid_part::TEMPLATE_ROWS, "150px")],
        );
        grid.layout.height = Length::Points(100.0);
        grid.layout.justify_content = JustifyContent::Center;
        grid.layout.align_content = AlignContent::Center;
        grid.layout.justify_content_safe = safe;
        grid.layout.align_content_safe = safe;
        let ids = apply(
            &mut tracks,
            &[insert(None, grid), insert(Some(0), grid_item(20.0, auto, auto))],
            &text,
        );
        assert_eq!(rects_of(&tracks, &ids)[1], (edge, edge, 150.0, 20.0), "tracks, safe: {safe}");
        // Self alignment of the items.
        for size in [150.0, 50.0] {
            let (mut items, _) = document();
            let mut text = String::new();
            let mut grid = grid_container(
                &mut text,
                100.0,
                (0.0, 0.0),
                &[(grid_part::TEMPLATE_COLUMNS, "100px"), (grid_part::TEMPLATE_ROWS, "100px")],
            );
            grid.layout.height = Length::Points(100.0);
            let mut item = grid_item(size, auto, auto);
            item.layout.width = Length::Points(size);
            item.layout.align_self = Align::Center;
            item.layout.align_self_safe = safe;
            item.layout.justify_self = JustifyAlign { value: Justify::Center, safe };
            let ids = apply(&mut items, &[insert(None, grid), insert(Some(0), item)], &text);
            let at = if size > 100.0 { edge } else { 25.0 };
            assert_eq!(rects_of(&items, &ids)[1], (at, at, size, size), "item {size}, safe: {safe}");
        }
        // An absolute child at its static position, its area the grid's 20 × 20 padding box (WPT css-grid
        // `abspos/grid-abspos-staticpos-align-self-safe-001`, `-justify-self-safe-001`; Chromium 158,
        // absolute_utils.cc `ComputeInsets`): a 30 box `safe end` or `safe center` starts at the start, -10 or -5
        // without `safe`; a 10 box fits and is at the end (10) or centered (5).
        for (size, value, align, unsafe_at, fits_at) in [
            (30.0, Justify::End, Align::FlexEnd, -10.0, 10.0),
            (30.0, Justify::Center, Align::Center, -5.0, 5.0),
            (10.0, Justify::End, Align::FlexEnd, 10.0, 10.0),
            (10.0, Justify::Center, Align::Center, 5.0, 5.0),
        ] {
            let (mut statics, _) = document();
            let mut text = String::new();
            let mut grid = grid_container(&mut text, 20.0, (0.0, 0.0), &[]);
            grid.layout.height = Length::Points(20.0);
            grid.layout.position = crate::flex::Position::Relative;
            let mut item = grid_item(size, auto, auto);
            item.layout.position = crate::flex::Position::Absolute;
            item.layout.width = Length::Points(size);
            item.layout.align_self = align;
            item.layout.align_self_safe = safe;
            item.layout.justify_self = JustifyAlign { value, safe };
            let ids = apply(&mut statics, &[insert(None, grid), insert(Some(0), item)], &text);
            let at = if size > 20.0 && safe { 0.0 } else if size > 20.0 { unsafe_at } else { fits_at };
            assert_eq!(rects_of(&statics, &ids)[1], (at, at, size, size), "absolute {size} {value:?}, safe: {safe}");
        }
    }
}

/// Items whose widths follow their rows' height (a ratio and a percentage height) make the columns sized again once
/// the rows are (CSS Grid 2 §12.1, as Chromium): `auto auto auto` holding a 10 × 100 item, one 50% high of ratio 1 and
/// one 100% high of ratio 2 are 10, 50 and 200 wide, so the grid is 260 at its max-content width.
#[test]
fn a_grid_sizes_its_columns_again_for_ratios() {
    use crate::flex::{GridLine, Justify, JustifyAlign};
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut row = sized(400.0, 300.0);
    row.layout.align_items = Align::FlexStart;
    let mut grid = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "auto auto auto")],
    );
    grid.layout.width = Length::Auto;
    grid.layout.justify_content = flex::JustifyContent::FlexStart;
    let auto = (GridLine::Auto, GridLine::Auto);
    let ratio = |height: f64, ratio: f64| {
        let mut item = grid_item(0.0, auto, auto);
        item.layout.height = Length::Percent(height);
        item.layout.aspect_ratio = Some(ratio);
        item.layout.justify_self = JustifyAlign {
            value: Justify::Start,
            safe: false,
        };
        item
    };
    let mut fixed = grid_item(100.0, auto, auto);
    fixed.layout.width = Length::Points(10.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, row),
            insert(Some(0), grid),
            insert(Some(1), fixed),
            insert(Some(1), ratio(50.0, 1.0)),
            insert(Some(1), ratio(100.0, 2.0)),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids[1..]),
        [
            (0.0, 0.0, 260.0, 100.0),
            (0.0, 0.0, 10.0, 100.0),
            (10.0, 0.0, 50.0, 50.0),
            (60.0, 0.0, 200.0, 100.0),
        ]
    );
}

/// The cursor at a point (document ABI 17): the node hit there and its computed cursor, inherited from its nearest
/// ancestor with one (the root's default `auto`), `auto` resolved as Chromium: `text` over selectable text or
/// editable content, else `default`; an image comes with its keyword; `pointer-events: none` lets the point through.
#[test]
fn the_cursor_at_a_point_is_inherited_and_resolved() {
    use crate::retained::{cursor, pointer_flags, user_select};
    let (mut document, font) = document();
    let mut text = String::new();
    let mut row = sized(500.0, 50.0);
    row.layout.align_items = Align::FlexStart;
    let plain = sized(50.0, 50.0);
    let words = text_leaf(sized(50.0, 50.0), font, &mut text, "ab");
    let mut unselectable = text_leaf(sized(50.0, 50.0), font, &mut text, "cd");
    unselectable.user_select = user_select::NONE;
    let mut editable = sized(50.0, 50.0);
    editable.pointer = pointer_flags::EDITABLE;
    let mut link = sized(50.0, 50.0);
    link.cursor = cursor::POINTER;
    link.cursor_image = 9;
    let inside = text_leaf(sized(20.0, 20.0), font, &mut text, "ef");
    let mut wrapper = sized(50.0, 50.0);
    wrapper.user_select = user_select::NONE;
    let nested = text_leaf(sized(20.0, 20.0), font, &mut text, "gh");
    let mut ghost = sized(50.0, 50.0);
    ghost.pointer = pointer_flags::NONE;
    ghost.cursor = cursor::WAIT;
    let ids = apply(
        &mut document,
        &[
            insert(None, row),
            insert(Some(0), plain),
            insert(Some(0), words),
            insert(Some(0), unselectable),
            insert(Some(0), editable),
            insert(Some(0), link),
            insert(Some(5), inside),
            insert(Some(0), wrapper),
            insert(Some(7), nested),
            insert(Some(0), ghost),
        ],
        &text,
    );
    let at = |x: f64, y: f64| {
        let found = document.cursor_at(x, y);
        (found.node, found.keyword, found.image)
    };
    assert_eq!(at(10.0, 10.0), (Some(ids[1]), cursor::DEFAULT, 0));
    assert_eq!(at(60.0, 10.0), (Some(ids[2]), cursor::TEXT, 0));
    assert_eq!(at(110.0, 10.0), (Some(ids[3]), cursor::DEFAULT, 0));
    assert_eq!(at(160.0, 10.0), (Some(ids[4]), cursor::TEXT, 0));
    // The link's own cursor and image, and its text's, inherited.
    assert_eq!(at(240.0, 40.0), (Some(ids[5]), cursor::POINTER, 9));
    assert_eq!(at(210.0, 10.0), (Some(ids[6]), cursor::POINTER, 9));
    // Text in a user-select: none box: not selectable.
    assert_eq!(at(260.0, 10.0), (Some(ids[8]), cursor::DEFAULT, 0));
    // pointer-events: none: the row beneath, its cursor auto over no text.
    assert_eq!(at(310.0, 10.0), (Some(ids[0]), cursor::DEFAULT, 0));
    assert_eq!(document.hit_test(310.0, 10.0), Some(ids[0]));
    // Over nothing.
    assert_eq!(at(600.0, 10.0), (None, cursor::DEFAULT, 0));
}

/// Grids as large as Chromium's (CSS leaves the limit to the user agent; Chromium's `kGridMaxTracks`: 10,000,000
/// explicit tracks, lines as far on either side): repeats of any count, lines and spans far past 10,000, names in huge
/// repeats, auto-placement in a huge explicit grid; the boxes Edge 158 gives them (measured with these strings), at no
/// cost in the tracks' number.
#[test]
fn huge_grids_lay_out_as_chromium_does() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let line = |number| GridLine::Line {
        number,
        named: false,
    };
    let named = |number| GridLine::Line {
        number,
        named: true,
    };
    let span = |count| GridLine::Span {
        count,
        named: false,
    };
    let auto = GridLine::Auto;
    // A grid `width` wide with template and auto columns, rows of 5; each item's column lines and their names; the
    // items' x and width.
    type Columns<'a> = ((GridLine, GridLine), (&'a str, &'a str));
    let lay = |width: f64, columns: &str, autos: &str, items: &[Columns]| -> Vec<(f64, f64)> {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut parts = vec![
            (grid_part::TEMPLATE_COLUMNS, columns),
            (grid_part::AUTO_ROWS, "5px"),
        ];
        if !autos.is_empty() {
            parts.push((grid_part::AUTO_COLUMNS, autos));
        }
        let grid = grid_container(&mut text, width, (0.0, 0.0), &parts);
        let mut operations = vec![insert(None, grid)];
        for &(lines, (start, end)) in items {
            let mut item = grid_item(5.0, lines, (auto, auto));
            let mut names = vec![];
            if !start.is_empty() {
                names.push((grid_part::COLUMN_START, start));
            }
            if !end.is_empty() {
                names.push((grid_part::COLUMN_END, end));
            }
            if !names.is_empty() {
                item.grid = grid_text(&mut text, &names);
            }
            operations.push(insert(Some(0), item));
        }
        let ids = apply(&mut document, &operations, &text);
        rects_of(&document, &ids[1..])
            .into_iter()
            .map(|(x, _, width, _)| (x, width))
            .collect()
    };
    let none = ("", "");
    let last = ((line(-2), line(-1)), none);
    // Lines past 10,000, clamped at 10,000,000; a span to the limit.
    assert_eq!(
        lay(756.0, "", "1px", &[((line(20_000), auto), none)]),
        [(19_999.0, 1.0)]
    );
    assert_eq!(
        lay(756.0, "", "1px", &[((line(10_000_005), auto), none)]),
        [(9_999_999.0, 1.0)]
    );
    assert_eq!(
        lay(
            756.0,
            "1px",
            "1px",
            &[((line(-20_000), auto), none), ((line(1), auto), none)]
        ),
        [(0.0, 1.0), (19_998.0, 1.0)]
    );
    assert_eq!(
        lay(756.0, "", "1px", &[((line(1), span(20_000_000)), none)]),
        [(0.0, 10_000_000.0)]
    );
    // Repeats of any count; the explicit grid stops at 10,000,000 tracks.
    for columns in [
        "repeat(10000001, 1px)",
        "repeat(4294967296, 1px)",
        "repeat(99999999999999, 1px)",
    ] {
        assert_eq!(
            lay(756.0, columns, "", &[last]),
            [(9_999_999.0, 1.0)],
            "{columns}"
        );
    }
    assert_eq!(
        lay(756.0, "repeat(3000000, 1px 2px)", "", &[last]),
        [(8_999_998.0, 2.0)]
    );
    assert_eq!(
        lay(756.0, "repeat(6000000, 1px 2px)", "", &[last]),
        [(14_999_998.0, 2.0)]
    );
    assert_eq!(
        lay(
            756.0,
            "repeat(10001, 1px)",
            "",
            &[((line(10_001), line(10_002)), none)]
        ),
        [(10_000.0, 1.0)]
    );
    // Names in huge repeats, from the start, the end, and spans.
    assert_eq!(
        lay(
            756.0,
            "repeat(100000, [a] 1px)",
            "",
            &[((named(50_000), auto), ("a", ""))]
        ),
        [(49_999.0, 1.0)]
    );
    let named_span = GridLine::Span {
        count: 2,
        named: true,
    };
    assert_eq!(
        lay(
            756.0,
            "repeat(100000, [a] 1px [b] 2px)",
            "",
            &[
                ((named(-3), auto), ("a", "")),
                ((named(7), named_span), ("b", "b"))
            ]
        ),
        [(299_991.0, 1.0), (19.0, 6.0)]
    );
    // Auto-placement in 10,000,000 explicit columns.
    assert_eq!(
        lay(
            756.0,
            "repeat(10000000, 1px)",
            "",
            &[
                ((auto, auto), none),
                ((auto, auto), none),
                ((span(3), auto), none)
            ]
        ),
        [(0.0, 1.0), (1.0, 1.0), (2.0, 3.0)]
    );
    // Automatic repeats after 10,000 tracks, and of 21,000 tracks (Taffy's `grid_overlarge_auto_repeat_*` fixtures).
    assert_eq!(
        lay(
            100.0,
            "repeat(10000, 0px) repeat(auto-fill, 1px 1px)",
            "",
            &[last]
        ),
        [(99.0, 1.0)]
    );
    let long = format!("repeat(auto-fill, {})", "1px ".repeat(21_000).trim_end());
    assert_eq!(
        lay(100.0, &long, "10px", &[((line(9_000), line(9_001)), none)]),
        [(8_999.0, 1.0)]
    );
    let after = format!("repeat(10000, 0px) {long}");
    assert_eq!(
        lay(100.0, &after, "", &[((auto, auto), none)]),
        [(0.0, 0.0)]
    );
}

/// A repeat lays out as its tracks written out one by one, names included (the grid holds a repeat's tracks once per
/// distinct size and range); placing against the items lays out as placing in an occupancy grid. Random grids.
#[test]
fn repeats_lay_out_as_their_tracks_written_out() {
    use crate::flex::{GridLine, JustifyContent};
    use crate::retained::grid_part;
    const SIZES: [&str; 10] = [
        "10px",
        "auto",
        "1fr",
        "minmax(5px, 20px)",
        "min-content",
        "max-content",
        "fit-content(30px)",
        "20%",
        "2fr",
        "minmax(0px, 1fr)",
    ];
    const NAMES: [&str; 3] = ["a", "b", "a b"];
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = move |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % below
    };
    for case in 0..400 {
        // Runs of one to three sizes repeated one to six times, lines named `a` or `b`: the list with repeats, and
        // written out (each line's names in one list).
        let mut compact = String::new();
        let mut lines: Vec<String> = vec![String::new()];
        let mut sizes: Vec<&str> = vec![];
        for _ in 0..1 + random(4) {
            let times = 1 + random(6);
            let mut pattern: Vec<(&str, &str)> = vec![];
            for _ in 0..1 + random(3) {
                let names = if random(3) == 0 {
                    NAMES[random(3) as usize]
                } else {
                    ""
                };
                pattern.push((names, SIZES[random(SIZES.len() as u64) as usize]));
            }
            let trailing = if random(4) == 0 { "a" } else { "" };
            let bracket = |names: &str| {
                if names.is_empty() {
                    String::new()
                } else {
                    format!("[{names}] ")
                }
            };
            let body: String = pattern
                .iter()
                .map(|(names, size)| format!("{}{size} ", bracket(names)))
                .collect::<String>()
                + &bracket(trailing);
            compact += &format!("repeat({times}, {}) ", body.trim_end());
            for _ in 0..times {
                for (names, size) in &pattern {
                    let at = lines.last_mut().unwrap();
                    if !names.is_empty() {
                        *at = format!("{at} {names}");
                    }
                    sizes.push(size);
                    lines.push(String::new());
                }
                if !trailing.is_empty() {
                    let at = lines.last_mut().unwrap();
                    *at = format!("{at} {trailing}");
                }
            }
        }
        let written: String = lines
            .iter()
            .enumerate()
            .map(|(index, names)| {
                let names = names.trim();
                let bracket = if names.is_empty() {
                    String::new()
                } else {
                    format!("[{names}] ")
                };
                format!("{bracket}{} ", sizes.get(index).copied().unwrap_or(""))
            })
            .collect();
        let tracks = sizes.len() as i64;
        let pick_line = |random: &mut dyn FnMut(u64) -> u64| -> (GridLine, &'static str) {
            match random(7) {
                0 | 1 => (GridLine::Auto, ""),
                2 | 3 => {
                    let number = random(2 * tracks as u64 + 5) as i32 - tracks as i32 - 2;
                    let number = if number == 0 { 1 } else { number };
                    (
                        GridLine::Line {
                            number,
                            named: false,
                        },
                        "",
                    )
                }
                4 => (
                    GridLine::Span {
                        count: 1 + random(4) as u32,
                        named: false,
                    },
                    "",
                ),
                5 => {
                    let number = random(7) as i32 - 3;
                    (
                        GridLine::Line {
                            number,
                            named: true,
                        },
                        ["a", "b"][random(2) as usize],
                    )
                }
                _ => (
                    GridLine::Span {
                        count: random(3) as u32,
                        named: true,
                    },
                    ["a", "b"][random(2) as usize],
                ),
            }
        };
        let width = 100.0 + random(300) as f64;
        let gap = [0.0, 5.0][random(2) as usize];
        let justify = [
            JustifyContent::Stretch,
            JustifyContent::FlexStart,
            JustifyContent::Center,
            JustifyContent::SpaceBetween,
            JustifyContent::SpaceEvenly,
        ][random(5) as usize];
        let (flow_column, dense) = (random(4) == 0, random(3) == 0);
        let mut items = vec![];
        for _ in 0..1 + random(8) {
            let (start, start_name) = pick_line(&mut random);
            let (end, end_name) = pick_line(&mut random);
            let row = match random(3) {
                0 => GridLine::Line {
                    number: 1 + random(3) as i32,
                    named: false,
                },
                _ => GridLine::Auto,
            };
            let item_width = if random(2) == 0 {
                None
            } else {
                Some(5.0 + random(40) as f64)
            };
            items.push((start, start_name, end, end_name, row, item_width));
        }
        let lay = |columns: &str, against_items: bool| {
            let (mut document, _) = document();
            let mut text = String::new();
            let mut grid = grid_container(
                &mut text,
                width,
                (gap, gap),
                &[(grid_part::TEMPLATE_COLUMNS, columns)],
            );
            grid.layout.justify_content = justify;
            grid.layout.grid.flow_column = flow_column;
            grid.layout.grid.dense = dense;
            let mut operations = vec![insert(None, grid)];
            for &(start, start_name, end, end_name, row, item_width) in &items {
                let mut item = grid_item(10.0, (start, end), (row, GridLine::Auto));
                if let Some(item_width) = item_width {
                    item.layout.width = Length::Points(item_width);
                }
                let mut names = vec![];
                if !start_name.is_empty() {
                    names.push((grid_part::COLUMN_START, start_name));
                }
                if !end_name.is_empty() {
                    names.push((grid_part::COLUMN_END, end_name));
                }
                if !names.is_empty() {
                    item.grid = grid_text(&mut text, &names);
                }
                operations.push(insert(Some(0), item));
            }
            crate::flex::pass::PLACE_AGAINST_ITEMS.with(|force| force.set(against_items));
            let ids = apply(&mut document, &operations, &text);
            crate::flex::pass::PLACE_AGAINST_ITEMS.with(|force| force.set(false));
            rects_of(&document, &ids)
        };
        let repeated = lay(&compact, false);
        let one_by_one = lay(&written, false);
        // Within a few 64ths: Chromium shares a spanning item's space and the free space out to sets of tracks (a
        // repeat's tracks between the lines items take), each set's share in 1/64 px, where written out the tracks
        // take theirs one by one (Edge 158: `repeat(4, auto)` with two tracks under a 643 64ths item has them
        // `5.01562px 5.01562px`, `auto auto auto auto` `5.01562px 5.03125px`).
        let close = |a: &[(f64, f64, f64, f64)], b: &[(f64, f64, f64, f64)]| {
            a.iter().zip(b).all(|(a, b)| {
                (a.0 - b.0).abs() < 0.25
                    && (a.1 - b.1).abs() < 0.25
                    && (a.2 - b.2).abs() < 0.25
                    && (a.3 - b.3).abs() < 0.25
            })
        };
        assert!(
            close(&repeated, &one_by_one),
            "case {case}: {compact} | {written}\n{repeated:?}\n{one_by_one:?}"
        );
        let placed = lay(&compact, true);
        assert_eq!(
            repeated, placed,
            "case {case}: {compact} placed against the items"
        );
    }
}

/// Times grid layouts (release: `cargo test --release grid_timings -- --ignored --nocapture`): each case's document
/// built and laid out, best of several rounds.
#[test]
#[ignore]
fn grid_timings() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    let span = |count| {
        (
            GridLine::Span {
                count,
                named: false,
            },
            GridLine::Auto,
        )
    };
    let time = |name: &str, columns: &str, items: usize, spans: bool, rounds: usize| {
        let mut best = f64::INFINITY;
        for _ in 0..5 {
            let start = std::time::Instant::now();
            for _ in 0..rounds {
                let (mut document, _) = document();
                let mut text = String::new();
                let grid = grid_container(
                    &mut text,
                    900.0,
                    (10.0, 5.0),
                    &[(grid_part::TEMPLATE_COLUMNS, columns)],
                );
                let mut operations = vec![insert(None, grid)];
                for index in 0..items {
                    let columns = if spans && index % 5 == 0 {
                        span(2)
                    } else {
                        auto
                    };
                    let mut item = grid_item(10.0 + (index % 7) as f64, columns, auto);
                    if index % 3 == 0 {
                        item.layout.width = Length::Points(20.0 + (index % 11) as f64);
                    }
                    operations.push(insert(Some(0), item));
                }
                let ids = apply(&mut document, &operations, &text);
                assert_eq!(ids.len(), items + 1);
            }
            best = best.min(start.elapsed().as_secs_f64() * 1e3 / rounds as f64);
        }
        println!("{name}: {best:.3} ms");
    };
    time("fr columns, 300 items", "1fr 4fr 1fr", 300, false, 20);
    time(
        "12 flexible columns, 300 items, spans",
        "repeat(12, minmax(0px, 1fr))",
        300,
        true,
        20,
    );
    time(
        "auto-fill 100px, 300 items",
        "repeat(auto-fill, minmax(100px, 1fr))",
        300,
        false,
        20,
    );
    time(
        "intrinsic columns, 300 items",
        "auto min-content max-content fit-content(80px) 1fr",
        300,
        true,
        20,
    );
    time("10 columns, 3000 items", "repeat(10, 50px)", 3000, false, 3);
    time(
        "10,000,000 columns, 300 items",
        "repeat(10000000, 1px)",
        300,
        true,
        20,
    );
    let long = format!("[a] {}", "1px [b] 2px ".repeat(21_000));
    time("42,000 columns written out, 300 items", &long, 300, true, 5);
}

/// Scroll offsets (document ABI 18), as Chromium scrolls: a scroll container draws its descendants moved by its
/// offset, its own box and clip staying; offsets are clamped to its scrollable overflow (its children, the in-flow ones
/// with its end padding, less its scrollport: its padding box less its scrollbars); hit-testing, cursors, pointer
/// events, the display list and the accessibility tree see the boxes where they are drawn; a batch that shrinks the
/// content clamps the offset again; removed nodes forget theirs.
#[test]
fn scroll_containers_draw_and_hit_their_content_where_it_scrolls() {
    use crate::flex::{FlexDirection, Overflow};
    use crate::retained::{PaintCommand, PointerAction, PointerInput, ScrollState, cursor};
    let (mut document, font) = document();
    let mut text = String::new();
    // A 300 × 200 page with 10 of padding scrolling a column: a, b (text), then c scrolling d.
    let mut page = sized(300.0, 200.0);
    page.layout.direction = FlexDirection::Column;
    page.layout.overflow = Overflow::Auto;
    page.layout.padding = padding(Length::Points(10.0));
    page.rgba = 0x0102_03ff;
    let mut a = sized(200.0, 150.0);
    a.rgba = INK;
    let b = text_leaf(sized(200.0, 150.0), font, &mut text, "b");
    let mut c = sized(100.0, 100.0);
    c.layout.overflow = Overflow::Hidden;
    c.rgba = INK;
    let mut d = sized(100.0, 300.0);
    d.rgba = INK;
    let ids = apply(
        &mut document,
        &[
            insert(None, page),
            insert(Some(0), a),
            insert(Some(0), b),
            insert(Some(0), c),
            insert(Some(3), d),
        ],
        &text,
    );
    let state = |x: f64, y: f64, max_x: f64, max_y: f64| Some(ScrollState { x, y, max_x, max_y });
    // c ends at 410, the page's end padding 10 after it: 220 past the scrollport's 200; nothing across.
    assert_eq!(document.scroll(ids[0]), state(0.0, 0.0, 0.0, 220.0));
    assert_eq!(
        document.set_scroll(ids[0], 50.0, 1000.0),
        Ok(state(0.0, 220.0, 0.0, 220.0))
    );
    // d is 200 taller than c, which has no padding.
    assert_eq!(
        document.set_scroll(ids[3], 0.0, 50.0),
        Ok(state(0.0, 50.0, 0.0, 200.0))
    );
    // A box that does not scroll stays at 0; a non-finite offset is refused.
    assert_eq!(
        document.set_scroll(ids[1], 10.0, 10.0),
        Ok(state(0.0, 0.0, 0.0, 0.0))
    );
    assert_eq!(
        document.set_scroll(ids[0], f64::NAN, 0.0),
        Err(crate::retained::ScrollError::Malformed)
    );
    // Drawn: a at -210, b at -60, c at 90 (its clip there), d at 310 - 220 - 50 = 40; the page and its clip stay.
    let list = document.display_list();
    let fill = |node: NodeId| {
        list.commands.iter().find_map(|command| match command {
            PaintCommand::Fill { node: of, rect, .. } if *of == node => Some((rect.x, rect.y)),
            _ => None,
        })
    };
    let clip = |node: NodeId| {
        list.commands.iter().find_map(|command| match command {
            PaintCommand::PushClip { node: of, rect, .. } if *of == node => Some((rect.x, rect.y)),
            _ => None,
        })
    };
    assert_eq!(fill(ids[0]), Some((0.0, 0.0)));
    assert_eq!(clip(ids[0]), Some((0.0, 0.0)));
    assert_eq!(fill(ids[1]), Some((10.0, -210.0)));
    assert_eq!(fill(ids[3]), Some((10.0, 90.0)));
    assert_eq!(clip(ids[3]), Some((10.0, 90.0)));
    assert_eq!(fill(ids[4]), Some((10.0, 40.0)));
    let line = list.commands.iter().find_map(|command| match command {
        PaintCommand::Text {
            node,
            line,
            baseline,
            ..
        } if *node == ids[2] => Some((line.y, *baseline)),
        _ => None,
    });
    let (line_y, baseline) = line.unwrap();
    assert!(
        line_y == -60.0 && baseline > -60.0 && baseline < 90.0,
        "{line_y} {baseline}"
    );
    // Hit where drawn: b at y 20, d inside c's clip, the page past c's clip.
    assert_eq!(document.hit_test(20.0, 20.0), Some(ids[2]));
    assert_eq!(document.hit_test(20.0, 150.0), Some(ids[4]));
    assert_eq!(document.hit_test(20.0, 195.0), Some(ids[0]));
    assert_eq!(document.cursor_at(20.0, 20.0).keyword, cursor::TEXT);
    // A pointer's position in its target where the target is drawn.
    let events = document
        .dispatch_pointer(&[PointerInput {
            action: PointerAction::Down,
            pointer: 0,
            button: 0,
            x: 20.0,
            y: 100.0,
        }])
        .unwrap()
        .to_vec();
    let down = events
        .iter()
        .find(|event| event.kind == crate::retained::PointerEventKind::Down)
        .unwrap();
    assert_eq!(
        (down.target, down.local_x, down.local_y),
        (ids[4], 10.0, 60.0)
    );
    // The accessibility tree's bounds, where drawn.
    let tree = document.accessibility_tree();
    let bounds = tree
        .nodes
        .iter()
        .find(|entry| entry.node == ids[2])
        .unwrap()
        .bounds;
    assert_eq!((bounds.x, bounds.y), (10.0, -60.0));
    // A shorter a: the page scrolls 100 less, and its offset follows.
    let mut short = sized(200.0, 50.0);
    short.rgba = INK;
    apply(
        &mut document,
        &[patch(ids[1], fields::HEIGHT, short)],
        &text,
    );
    assert_eq!(document.scroll(ids[0]), state(0.0, 120.0, 0.0, 120.0));
    // Scrollbars take from the scrollport: 15 more to scroll down, still nothing across.
    let mut barred = sized(300.0, 200.0);
    barred.layout.overflow = Overflow::Scroll;
    barred.layout.scrollbar_width = 15.0;
    apply(
        &mut document,
        &[patch(ids[0], fields::OVERFLOW, barred)],
        &text,
    );
    assert_eq!(document.scroll(ids[0]).unwrap().max_y, 135.0);
    // Back to 0: nothing moves.
    assert_eq!(
        document.set_scroll(ids[0], 0.0, 0.0),
        Ok(state(0.0, 0.0, 0.0, 135.0))
    );
    assert_eq!(document.hit_test(20.0, 20.0), Some(ids[1]));
    // A removed node forgets its offset.
    apply(
        &mut document,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(ids[3]),
        }],
        &text,
    );
    assert_eq!(document.scroll(ids[3]), None);
    assert_eq!(document.set_scroll(ids[3], 0.0, 10.0), Ok(None));
}

/// A patch of the overflow carries the scrollbars' width, which document ABI 9 put under that mask: a box patched to
/// `overflow: scroll` with 15-point scrollbars gives its child 15 less.
#[test]
fn overflow_patches_carry_the_scrollbar_width() {
    use crate::flex::Overflow;
    let (mut document, _) = document();
    let mut child = sized(0.0, 10.0);
    child.layout.width = Length::Auto;
    child.layout.align_self = Align::Stretch;
    let mut column = sized(100.0, 100.0);
    column.layout.direction = crate::flex::FlexDirection::Column;
    let ids = apply(
        &mut document,
        &[insert(None, column), insert(Some(0), child)],
        "",
    );
    assert_eq!(rects_of(&document, &ids[1..])[0].2, 100.0);
    let mut scrolling = column;
    scrolling.layout.overflow = Overflow::Scroll;
    scrolling.layout.scrollbar_width = 15.0;
    apply(
        &mut document,
        &[patch(ids[0], fields::OVERFLOW, scrolling)],
        "",
    );
    assert_eq!(rects_of(&document, &ids[1..])[0].2, 85.0);
    // The patch carries the second axis too (lot 48): set, then given back to `overflow-x`'s value.
    scrolling.layout.overflow_y = Some(Overflow::Hidden);
    apply(&mut document, &[patch(ids[0], fields::OVERFLOW, scrolling)], "");
    assert_eq!(document.style_of(ids[0]).unwrap().layout.overflow_y, Some(Overflow::Hidden));
    scrolling.layout.overflow_y = None;
    apply(&mut document, &[patch(ids[0], fields::OVERFLOW, scrolling)], "");
    assert_eq!(document.style_of(ids[0]).unwrap().layout.overflow_y(), Overflow::Scroll);
}

/// `position: fixed` (document ABI 19), the root as the viewport, with the boxes Edge 158 gives (a 756 × 488 page):
/// without insets at its static position whatever is scrolled, with insets and percentages from the root's padding box
/// whatever its parent, clipped by no ancestor but the root, painted with the positioned boxes in tree order; a
/// scroll moves the page's content but not it.
#[test]
fn fixed_boxes_stay_where_the_root_puts_them() {
    use crate::flex::{Display, Overflow, Position};
    use crate::retained::PaintCommand;
    let page = || {
        // A block page, as the body is.
        let mut page = sized(756.0, 488.0);
        page.layout.display = Display::Block;
        page.layout.overflow = Overflow::Auto;
        page
    };
    // In flow, as CSS's initial position (this core's is relative).
    let block = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.position = Position::Static;
        style
    };
    let fixed = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.position = Position::Fixed;
        style.rgba = INK;
        style
    };
    let at = |left: f64, top: f64, mut style: Style| {
        style.layout.inset.left = Length::Points(left);
        style.layout.inset.top = Length::Points(top);
        style
    };
    let fill = |document: &UiDocument, node: NodeId| {
        document
            .display_list()
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Fill { node: of, rect, .. } if *of == node => Some((rect.x, rect.y)),
                _ => None,
            })
    };
    // Static position after 150, and insets, the page scrolled 100.
    let (mut document, _) = super::tests::document();
    let ids = apply(
        &mut document,
        &[
            insert(None, page()),
            insert(Some(0), block(100.0, 150.0)),
            insert(Some(0), fixed(50.0, 20.0)),
            insert(Some(0), at(10.0, 10.0, fixed(50.0, 20.0))),
            insert(Some(0), block(100.0, 3000.0)),
        ],
        "",
    );
    assert_eq!(
        document.set_scroll(ids[0], 0.0, 100.0).unwrap().unwrap().y,
        100.0
    );
    assert_eq!(fill(&document, ids[2]), Some((0.0, 150.0)));
    assert_eq!(fill(&document, ids[3]), Some((10.0, 10.0)));
    assert_eq!(document.hit_test(5.0, 155.0), Some(ids[2]));
    assert_eq!(document.hit_test(15.0, 15.0), Some(ids[3]));
    // The tall block, scrolled up by 100, is under them elsewhere.
    assert_eq!(document.hit_test(5.0, 200.0), Some(ids[4]));
    // Fixed boxes do not scroll: the page scrolls past its content only.
    assert_eq!(document.scroll(ids[0]).unwrap().max_y, 3150.0 - 488.0);
    // Out of an overflow: hidden box (100 × 100) at x 200: drawn and hit there.
    let (mut document, _) = super::tests::document();
    let mut hidden = block(100.0, 100.0);
    hidden.layout.overflow = Overflow::Hidden;
    let ids = apply(
        &mut document,
        &[
            insert(None, page()),
            insert(Some(0), hidden),
            insert(Some(1), at(200.0, 0.0, fixed(50.0, 20.0))),
        ],
        "",
    );
    assert_eq!(rects_of(&document, &ids[2..])[0], (200.0, 0.0, 50.0, 20.0));
    assert_eq!(document.hit_test(210.0, 5.0), Some(ids[2]));
    // Insets and percentages from the page, inside a relative box at (300, 40).
    let (mut document, _) = super::tests::document();
    let mut relative = sized(100.0, 100.0);
    relative.layout.inset.left = Length::Points(300.0);
    relative.layout.inset.top = Length::Points(40.0);
    let mut share = fixed(0.0, 0.0);
    share.layout.inset.left = Length::Points(10.0);
    share.layout.width = Length::Percent(50.0);
    share.layout.height = Length::Percent(10.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, page()),
            insert(Some(0), relative),
            insert(Some(1), share),
        ],
        "",
    );
    let rect = rects_of(&document, &ids[2..])[0];
    // 10 % of 488 in 1/64 px, truncated (as Edge 158).
    assert_eq!(rect, (10.0, 40.0, 378.0, 48.796875));
    // In a box scrolled 50: at its static position, 80 down, still.
    let (mut document, _) = super::tests::document();
    let mut scroller = block(756.0, 100.0);
    scroller.layout.display = Display::Block;
    scroller.layout.overflow = Overflow::Auto;
    let ids = apply(
        &mut document,
        &[
            insert(None, page()),
            insert(Some(0), scroller),
            insert(Some(1), block(100.0, 80.0)),
            insert(Some(1), fixed(50.0, 20.0)),
            insert(Some(1), block(100.0, 500.0)),
        ],
        "",
    );
    assert_eq!(
        document.set_scroll(ids[1], 0.0, 50.0).unwrap().unwrap().y,
        50.0
    );
    assert_eq!(fill(&document, ids[3]), Some((0.0, 80.0)));
    assert_eq!(document.hit_test(5.0, 85.0), Some(ids[3]));
    // Tree order: under a later relative sibling, over a later static one.
    let (mut document, _) = super::tests::document();
    let mut later = sized(50.0, 50.0);
    later.layout.position = Position::Relative;
    let mut flow = sized(50.0, 50.0);
    flow.layout.position = Position::Static;
    let ids = apply(
        &mut document,
        &[
            insert(None, page()),
            insert(Some(0), at(0.0, 0.0, fixed(50.0, 50.0))),
            insert(Some(0), later),
        ],
        "",
    );
    assert_eq!(document.hit_test(10.0, 10.0), Some(ids[2]));
    let (mut document, _) = super::tests::document();
    let ids = apply(
        &mut document,
        &[
            insert(None, page()),
            insert(Some(0), at(0.0, 0.0, fixed(50.0, 50.0))),
            insert(Some(0), flow),
        ],
        "",
    );
    assert_eq!(document.hit_test(10.0, 10.0), Some(ids[1]));
}

/// A fixed box in a clip with no room is painted and hit as in one with room (Chromium 152; Google's consent dialog, in
/// a `height: 0; overflow: hidden` box): in the flow, in a positioned box, in a context, at every layer, and through
/// boxes that are clipped away themselves, whose clips are not pushed for it. What is not fixed there is not, nor is a
/// fixed box a transformed box in the clip contains.
#[test]
fn a_fixed_box_is_out_of_a_clip_with_no_room() {
    use crate::flex::{Display, Overflow, Position};
    use crate::retained::{PaintCommand, Transform};
    let page = || {
        let mut page = sized(400.0, 300.0);
        page.layout.display = Display::Block;
        page.layout.overflow = Overflow::Auto;
        page
    };
    let collapsed = |position: Position, z: Option<i32>| {
        let mut style = sized(400.0, 0.0);
        style.layout.overflow = Overflow::Hidden;
        style.layout.position = position;
        style.z_index = z;
        style
    };
    let filled = |position: Position, z: Option<i32>| {
        let mut style = sized(50.0, 40.0);
        style.layout.position = position;
        style.layout.inset.left = Length::Points(100.0);
        style.layout.inset.top = Length::Points(60.0);
        style.rgba = INK;
        style.z_index = z;
        style
    };
    let drawn = |document: &UiDocument, ids: &[NodeId]| -> Vec<(char, usize)> {
        let at = |node: &NodeId| ids.iter().position(|id| id == node).unwrap();
        document
            .display_list()
            .commands
            .iter()
            .map(|command| match command {
                PaintCommand::Fill { node, .. } => ('f', at(node)),
                PaintCommand::PushClip { node, .. } => ('(', at(node)),
                PaintCommand::PopClip { node } => (')', at(node)),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    for (around, around_z) in [
        (Position::Static, None),
        (Position::Relative, None),
        (Position::Relative, Some(0)),
        (Position::Absolute, Some(2)),
        (Position::Relative, Some(-1)),
    ] {
        for z in [None, Some(-3), Some(0), Some(7)] {
            let (mut document, _) = super::tests::document();
            let ids = apply(
                &mut document,
                &[
                    insert(None, page()),
                    insert(Some(0), collapsed(around, around_z)),
                    // Not fixed: clipped away, and so is what it holds but the fixed box.
                    insert(Some(1), filled(Position::Relative, z)),
                    insert(Some(2), filled(Position::Fixed, z)),
                    insert(Some(3), filled(Position::Static, None)),
                ],
                "",
            );
            let what = format!("{around:?} {around_z:?} {z:?}");
            assert_eq!(drawn(&document, &ids), [('(', 0), ('f', 3), ('f', 4), (')', 0)], "{what}");
            assert_eq!(document.hit_test(110.0, 70.0), Some(ids[4]), "{what}");
            assert_eq!(document.hit_test(10.0, 10.0), Some(ids[0]), "{what}");
        }
    }
    // Between two clips with room: closed around it, and opened again after for what follows; the empty one never pushed.
    let (mut document, _) = super::tests::document();
    let mut roomy = sized(80.0, 80.0);
    roomy.layout.display = Display::Block;
    roomy.layout.overflow = Overflow::Hidden;
    let ids = apply(
        &mut document,
        &[
            insert(None, page()),
            insert(Some(0), roomy),
            insert(Some(1), collapsed(Position::Relative, None)),
            insert(Some(2), filled(Position::Fixed, None)),
            insert(Some(1), filled(Position::Relative, None)),
        ],
        "",
    );
    assert_eq!(
        drawn(&document, &ids),
        [('(', 0), ('(', 1), (')', 1), ('f', 3), ('(', 1), ('f', 4), (')', 1), (')', 0)]
    );
    // The empty box transformed, or a transformed box in it: the containing block of the fixed box, clipped away with it.
    for transformed in [1, 2] {
        let (mut document, _) = super::tests::document();
        let mut styles = [collapsed(Position::Relative, None), filled(Position::Relative, None)];
        styles[transformed - 1].transform = Some(Transform { e: 1.0, ..Transform::IDENTITY });
        let [outer, inner] = styles;
        let ids = apply(
            &mut document,
            &[insert(None, page()), insert(Some(0), outer), insert(Some(1), inner), insert(Some(2), filled(Position::Fixed, None))],
            "",
        );
        assert_eq!(drawn(&document, &ids), [('(', 0), (')', 0)], "{transformed}");
        for x in (0..400).step_by(20) {
            for y in (0..300).step_by(20) {
                assert_eq!(document.hit_test(x as f64, y as f64), Some(ids[0]), "{transformed} at {x}, {y}");
            }
        }
    }
}

/// An absolute box whose containing block is a grid but whose parent is not (a static box between them) takes the
/// area its lines name all the same (CSS Grid 1 §9.1, Taffy's `grid_absolute_hoisted_descendant_grid_area`, boxes from
/// Edge 158): rows 2 / 3 and columns 2 / 4 of 40-point tracks, the grid's padding 10 20 30 40, insets 1 2 3 4.
#[test]
fn a_hoisted_absolute_box_takes_its_grid_area() {
    use crate::flex::{GridLine, Position};
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "40px 40px 40px"),
            (grid_part::TEMPLATE_ROWS, "40px 40px 40px"),
        ],
    );
    grid.layout.width = Length::Auto;
    grid.layout.padding = EdgeLengths {
        left: Length::Points(40.0),
        top: Length::Points(10.0),
        right: Length::Points(20.0),
        bottom: Length::Points(30.0),
    };
    let mut between = grid_item(
        0.0,
        (GridLine::Auto, GridLine::Auto),
        (GridLine::Auto, GridLine::Auto),
    );
    between.layout.height = Length::Auto;
    between.layout.position = Position::Static;
    let line = |number| GridLine::Line {
        number,
        named: false,
    };
    let mut hoisted = grid_item(0.0, (line(2), line(4)), (line(2), line(3)));
    hoisted.layout.height = Length::Auto;
    hoisted.layout.position = Position::Absolute;
    hoisted.layout.inset = EdgeLengths {
        left: Length::Points(3.0),
        top: Length::Points(1.0),
        right: Length::Points(4.0),
        bottom: Length::Points(2.0),
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), between),
            insert(Some(1), hoisted),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 180.0, 160.0),
            (40.0, 10.0, 40.0, 40.0),
            (83.0, 51.0, 73.0, 37.0)
        ]
    );
}

/// A relatively positioned inline box moves with what it holds (CSS 2 §9.4.3), its percentages against its container's
/// content box (WPT css-position `position-relative-003` and `-005`): a span at top: 100%; left: 100% of a 100 × 100
/// block moves 100 down and right, a span inside it at -20 comes back by 20, and the text inside is laid out and painted
/// with them.
#[test]
fn relative_inline_boxes_move_what_they_hold() {
    use crate::flex::Position;
    use crate::retained::{PaintCommand, Strut};
    let lay = |moved: bool| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(100.0, 100.0);
        block.layout.display = Display::Block;
        block.strut = Some(Strut { font, style: SET });
        let inline = |style: Style| {
            let mut style = style;
            style.layout.display = Display::Block;
            style.layout.inline = true;
            style.layout.width = Length::Auto;
            style.layout.height = Length::Auto;
            style.layout.shrink = 1.0;
            style.layout.position = Position::Static;
            style
        };
        let mut outer = inline(Style::default());
        outer.strut = Some(Strut { font, style: SET });
        let mut inner = outer;
        if moved {
            outer.layout.position = Position::Relative;
            outer.layout.inset.top = Length::Percent(100.0);
            outer.layout.inset.left = Length::Percent(100.0);
            inner.layout.position = Position::Relative;
            inner.layout.inset.top = Length::Points(-20.0);
            inner.layout.inset.left = Length::Points(-20.0);
        }
        let words = inline(text_leaf(Style::default(), font, &mut text, "ab"));
        let ids = apply(
            &mut document,
            &[
                insert(None, block),
                insert(Some(0), outer),
                insert(Some(1), inner),
                insert(Some(2), words),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        let line = document
            .display_list()
            .commands
            .iter()
            .find_map(|command| match command {
                PaintCommand::Text { node, line, .. } if *node == ids[3] => Some((line.x, line.y)),
                _ => None,
            })
            .unwrap();
        (rects, line)
    };
    let (still, still_line) = lay(false);
    let (moved, moved_line) = lay(true);
    let by = |index: usize| {
        (
            moved[index].0 - still[index].0,
            moved[index].1 - still[index].1,
        )
    };
    assert_eq!(by(0), (0.0, 0.0));
    assert_eq!(by(1), (100.0, 100.0));
    assert_eq!(by(2), (80.0, 80.0));
    assert_eq!(by(3), (80.0, 80.0));
    assert_eq!(
        (moved_line.0 - still_line.0, moved_line.1 - still_line.1),
        (80.0, 80.0)
    );
}

/// A fixed box inside an absolute box that waits for the root itself (a static box between them) is laid out with it,
/// at its static position (WPT CSS2 `absolute-non-replaced-max-height-001`, Edge 158's box: 96 × 48 at the absolute
/// box's content start).
#[test]
fn a_fixed_box_in_a_pending_absolute_box_is_laid_out() {
    use crate::flex::Position;
    let (mut document, _) = document();
    let mut page = sized(1000.0, 600.0);
    page.layout.display = Display::Block;
    page.layout.position = Position::Static;
    let mut body = sized(1000.0, 0.0);
    body.layout.display = Display::Block;
    body.layout.height = Length::Auto;
    body.layout.position = Position::Static;
    let mut absolute = sized(198.0, 198.0);
    absolute.layout.display = Display::Block;
    absolute.layout.position = Position::Absolute;
    absolute.layout.border = edges(3.0);
    absolute.layout.inset.top = Length::Points(18.0);
    let mut fixed = sized(96.0, 96.0);
    fixed.layout.display = Display::Block;
    fixed.layout.position = Position::Fixed;
    fixed.layout.box_sizing = BoxSizing::ContentBox;
    fixed.layout.max_height = Length::Points(48.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, page),
            insert(Some(0), body),
            insert(Some(1), absolute),
            insert(Some(2), fixed),
        ],
        "",
    );
    assert_eq!(rects_of(&document, &ids[3..])[0], (3.0, 21.0, 96.0, 48.0));
}

/// A table's `min-height` above its content gives its rows the rest, and its `max-height` never makes it shorter than
/// its content (WPT css-tables `min-height-table`, `max-height-table`; Edge 158: a 312 box with a 300 row, a 17 box).
#[test]
fn a_table_min_height_grows_its_rows_and_max_height_never_shrinks_it() {
    use crate::flex::BoxSizing;
    let (_, font) = document();
    for (limit, row_height, table_height) in [(Some(312.0), 300.0, 312.0), (None, 5.0, 17.0)] {
        let mut tables = Tables::new(font, 400.0);
        let mut table = Style::default();
        table.layout.display = Display::Table;
        table.layout.box_sizing = BoxSizing::BorderBox;
        table.layout.border = edges(1.0);
        table.layout.padding = flex::EdgeLengths::all(Length::Points(5.0));
        match limit {
            Some(min) => table.layout.min_height = Length::Points(min),
            None => table.layout.max_height = Length::Points(0.0),
        }
        let table = tables.add(0, table);
        let row = tables.part(table, Display::TableRow);
        let cell = tables.part(row, Display::TableCell);
        let mut block = sized(if limit.is_some() { 300.0 } else { 5.0 }, 5.0);
        block.layout.display = Display::Block;
        tables.add(cell, block);
        let (document, ids) = table_rects(&tables);
        let at = |index| rect_in(&document, &ids, index);
        assert_eq!(at(table).3, table_height);
        assert_eq!(at(row).3, row_height);
        assert_eq!(at(cell).3, row_height);
    }
}

/// `margin-trim` on block containers (CSS Box 4 §3), the boxes Edge 158 gives WPT css-box `margin-trim` pages:
/// block-start trims the first children's top margins with those collapsing through before them
/// (`block-container-block-start-self-collapsing-item-larger-block-start`), block-end the last ones' bottom margins and
/// puts the boxes collapsing through at the end at the content's end (`-block-end-self-collapsing-item-has-larger-
/// block-start`, `-block-end-self-collapsing-children-offsets`), even past padding (`-non-adjoining-item`); the
/// container's own margins stay.
#[test]
fn margin_trim_drops_the_margins_at_a_block_container_s_edges() {
    use crate::flex::{Position, margin_trim};
    let block = |width: f64, height: Option<f64>, top: f64, bottom: f64| {
        let mut style = sized(width, height.unwrap_or(0.0));
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        if height.is_none() {
            style.layout.height = Length::Auto;
        }
        style.layout.margin.top = Length::Points(top);
        style.layout.margin.bottom = Length::Points(bottom);
        style
    };
    let trimmed = |style: Style, trim: u8| {
        let mut style = style;
        style.layout.margin_trim = trim;
        style
    };
    let lay_out = |operations: &[Mutation]| {
        let (mut document, _) = document();
        let ids = apply(&mut document, operations, "");
        rects_of(&document, &ids)
    };
    let both = margin_trim::BLOCK_START | margin_trim::BLOCK_END;
    // block-start: a box collapsing through (top 100) then a box (top 40) start where the container does, 10 below
    // the 50 box before it.
    let rects = lay_out(&[
        insert(None, block(1000.0, None, 0.0, 0.0)),
        insert(Some(0), block(50.0, Some(50.0), 0.0, 0.0)),
        insert(Some(0), trimmed(block(1000.0, None, 10.0, 0.0), both)),
        insert(Some(2), block(50.0, Some(0.0), 100.0, 0.0)),
        insert(Some(2), block(50.0, Some(50.0), 40.0, 0.0)),
    ]);
    assert_eq!((rects[2].1, rects[2].3), (60.0, 50.0));
    assert_eq!((rects[3].1, rects[4].1), (60.0, 60.0));
    // block-end: the 50 box's bottom 40 and the box collapsing through after it (top 100) go, the container's own 10
    // stays; boxes collapsing through at the end sit at the content's end.
    let rects = lay_out(&[
        insert(None, block(1000.0, None, 0.0, 0.0)),
        insert(Some(0), trimmed(block(1000.0, None, 0.0, 10.0), both)),
        insert(Some(1), block(50.0, Some(50.0), 0.0, 40.0)),
        insert(Some(1), block(50.0, Some(0.0), 100.0, 40.0)),
        insert(Some(1), block(50.0, Some(0.0), 50.0, 40.0)),
        insert(Some(0), block(50.0, Some(50.0), 0.0, 40.0)),
    ]);
    assert_eq!(rects[1].3, 50.0);
    assert_eq!((rects[3].1, rects[4].1), (50.0, 50.0));
    assert_eq!(rects[5].1, 60.0);
    // Past padding: the child's 50 above and 200 below go, the padding (50) and the container's 100 stay.
    let mut padded = trimmed(block(100.0, None, 0.0, 100.0), both);
    padded.layout.padding.bottom = Length::Points(50.0);
    let rects = lay_out(&[
        insert(None, block(1000.0, None, 0.0, 0.0)),
        insert(Some(0), padded),
        insert(Some(1), block(100.0, Some(50.0), 50.0, 200.0)),
        insert(Some(0), block(100.0, Some(10.0), 0.0, 0.0)),
    ]);
    assert_eq!((rects[1].1, rects[1].3, rects[2].1), (0.0, 100.0, 0.0));
    assert_eq!(rects[3].1, 200.0);
    // Without margin-trim, the same container keeps them.
    let mut padded = block(100.0, None, 0.0, 100.0);
    padded.layout.padding.bottom = Length::Points(50.0);
    let rects = lay_out(&[
        insert(None, block(1000.0, None, 0.0, 0.0)),
        insert(Some(0), padded),
        insert(Some(1), block(100.0, Some(50.0), 50.0, 200.0)),
    ]);
    assert_eq!((rects[1].1, rects[1].3), (50.0, 300.0));
    // block-end, every child collapsing through: their margins are trimmed, the ones joining the container's top
    // margin too (`-block-end-self-collapsing-block-start-margin`): the container at its own 70, the next box there.
    let rects = lay_out(&[
        insert(None, block(1000.0, None, 0.0, 0.0)),
        insert(
            Some(0),
            trimmed(block(100.0, None, 70.0, 0.0), margin_trim::BLOCK_END),
        ),
        insert(Some(1), block(100.0, Some(0.0), 222.0, 0.0)),
        insert(Some(0), block(100.0, Some(30.0), 0.0, 0.0)),
    ]);
    assert_eq!((rects[1].1, rects[1].3, rects[3].1), (70.0, 0.0, 70.0));
    // block-end reaches the margins that adjoin the container's end through its last children's ends (Edge 158,
    // WPT css-box `margin-trim/block-container-block-end-nested-last-child-with-border`, `-self-collapsing-children-
    // offsets-nested-multiple-times`): the box collapsing through inside the last child's last child sits where
    // the 10 box before it ends, without that box's 25 nor its own margins; the container is 60 high.
    let rects = lay_out(&[
        insert(None, block(1000.0, None, 0.0, 0.0)),
        insert(Some(0), trimmed(block(1000.0, None, 0.0, 0.0), both)),
        insert(Some(1), block(1000.0, None, 0.0, 0.0)),
        insert(Some(2), block(50.0, Some(50.0), 0.0, 0.0)),
        insert(Some(2), block(1000.0, None, 0.0, 300.0)),
        insert(Some(4), block(50.0, Some(10.0), 0.0, 25.0)),
        insert(Some(4), block(50.0, Some(0.0), 10.0, 10.0)),
        insert(Some(1), block(50.0, Some(0.0), 40.0, 23.0)),
    ]);
    assert_eq!((rects[1].3, rects[4].1, rects[5].1), (60.0, 50.0, 50.0));
    assert_eq!((rects[6].1, rects[7].1), (60.0, 60.0));
    // A border under the last child's content ends the reach: the margins inside it stay (the box collapsing through
    // 20 below the 10 box, its own 10 within those 20).
    let mut bordered = block(1000.0, None, 0.0, 25.0);
    bordered.layout.border.bottom = 10.0;
    let rects = lay_out(&[
        insert(None, block(1000.0, None, 0.0, 0.0)),
        insert(Some(0), trimmed(block(1000.0, None, 0.0, 0.0), both)),
        insert(Some(1), bordered),
        insert(Some(2), block(50.0, Some(10.0), 0.0, 20.0)),
        insert(Some(2), block(50.0, Some(0.0), 10.0, 10.0)),
        insert(Some(1), block(50.0, Some(0.0), 10.0, 10.0)),
    ]);
    assert_eq!((rects[2].3, rects[4].1, rects[5].1), (40.0, 30.0, 40.0));
}

/// A patch of the margins carries `margin-trim` (document ABI 20) and lays out again.
#[test]
fn margin_patches_carry_margin_trim() {
    use crate::flex::{Position, margin_trim};
    let (mut document, _) = document();
    let mut container = sized(100.0, 0.0);
    container.layout.display = Display::Block;
    container.layout.position = Position::Static;
    container.layout.height = Length::Auto;
    container.layout.padding.top = Length::Points(1.0);
    let mut child = sized(100.0, 50.0);
    child.layout.display = Display::Block;
    child.layout.margin.top = Length::Points(20.0);
    let ids = apply(
        &mut document,
        &[insert(None, container), insert(Some(0), child)],
        "",
    );
    assert_eq!(rects_of(&document, &ids[1..])[0].1, 21.0);
    let mut trimmed = container;
    trimmed.layout.margin_trim = margin_trim::BLOCK_START;
    apply(&mut document, &[patch(ids[0], fields::MARGIN, trimmed)], "");
    assert_eq!(rects_of(&document, &ids[1..])[0].1, 1.0);
}

/// The html element of a quirks-mode document and its body fill the viewport (`margin_trim::FILLS`, Quirks Mode §3.5 and
/// §3.6), with the boxes Chromium 152 gives: the html element's border box the viewport's height less its margins, the
/// body's the html element's content box less its own margins as they collapse (WPT CSS2 `margin-collapse-quirks-mode-
/// 001`: a first child's 16 above, the body's 8 below), empty or not; a definite html height is the body's room; the
/// body's maximum bounds it; without the bit, a body is as tall as its content; the room follows the viewport.
#[test]
fn a_quirks_mode_html_element_and_body_fill_the_viewport() {
    use crate::flex::{Position, margin_trim};
    let block = |display: Display, height: Option<f64>, top: f64, bottom: f64, fills: bool| {
        let mut style = sized(1000.0, height.unwrap_or(0.0));
        style.layout.display = display;
        style.layout.position = Position::Static;
        style.layout.width = Length::Auto;
        if height.is_none() {
            style.layout.height = Length::Auto;
        }
        style.layout.margin.top = Length::Points(top);
        style.layout.margin.bottom = Length::Points(bottom);
        if fills {
            style.layout.margin_trim = margin_trim::FILLS;
        }
        style
    };
    let mut viewport = sized(1000.0, 1000.0);
    viewport.layout.display = Display::Block;
    let html = block(Display::FlowRoot, None, 3.0, 9.0, true);
    let body = block(Display::Block, None, 8.0, 8.0, true);
    let child = block(Display::Block, Some(20.0), 16.0, 0.0, false);
    let lay_out = |operations: &[Mutation]| {
        let (mut document, _) = document();
        let ids = apply(&mut document, operations, "");
        rects_of(&document, &ids)
    };
    let rects = lay_out(&[
        insert(None, viewport),
        insert(Some(0), html),
        insert(Some(1), body),
        insert(Some(2), child),
    ]);
    assert_eq!((rects[1].1, rects[1].3), (3.0, 988.0));
    assert_eq!((rects[2].1, rects[2].3), (19.0, 964.0));
    assert_eq!((rects[3].1, rects[3].3), (19.0, 20.0));
    // Empty: its own margins, each counted.
    let rects = lay_out(&[insert(None, viewport), insert(Some(0), html), insert(Some(1), body)]);
    assert_eq!((rects[2].1, rects[2].3), (11.0, 972.0));
    // An html element 500 high does not fill; its body fills its 500.
    let rects = lay_out(&[
        insert(None, viewport),
        insert(Some(0), block(Display::FlowRoot, Some(500.0), 3.0, 9.0, true)),
        insert(Some(1), body),
    ]);
    assert_eq!((rects[1].3, rects[2].3), (500.0, 484.0));
    // Within its maximum; without the bit, its content's height.
    let mut bounded = body;
    bounded.layout.max_height = Length::Points(100.0);
    let rects = lay_out(&[insert(None, viewport), insert(Some(0), html), insert(Some(1), bounded)]);
    assert_eq!((rects[1].3, rects[2].3), (988.0, 100.0));
    let rects = lay_out(&[
        insert(None, viewport),
        insert(Some(0), html),
        insert(Some(1), block(Display::Block, None, 8.0, 8.0, false)),
        insert(Some(2), child),
    ]);
    assert_eq!((rects[1].3, rects[2].3), (988.0, 20.0));
    // A shorter viewport: both laid out again, not taken from the cache.
    let (mut document, _) = document();
    let ids = apply(
        &mut document,
        &[insert(None, viewport), insert(Some(0), html), insert(Some(1), body), insert(Some(2), child)],
        "",
    );
    apply(&mut document, &[patch(ids[0], fields::HEIGHT, sized(1000.0, 600.0))], "");
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].3, rects[2].1, rects[2].3), (588.0, 19.0, 564.0));
}

/// Floats (CSS 2.1 §9.5) with the boxes Edge 158 gives the same blocks in a 300 wide container: side by side and at
/// the right, a block under them, a flow root beside them (narrowed), `clear` below them; a float that does not fit
/// goes down, and none goes above an earlier one; a flow root holds its floats, a block does not; float margins; a
/// nested block's floats push a later flow root, lower when it does not fit beside them; clearance swallows a margin
/// it exceeds; a float shrinks to its content; a float in a block whose first child's margin collapses out of it goes
/// down with it.
#[test]
fn floats_lay_out_as_edge_places_them() {
    use crate::flex::{Clear, Float, Position};
    #[derive(Clone, Copy)]
    enum B {
        Block(Option<f64>, Option<f64>),
        Float(Float, Option<f64>, Option<f64>),
        Root(Option<f64>, Option<f64>),
    }
    let style = |shape: B| {
        let (width, height) = match shape {
            B::Block(width, height) | B::Float(_, width, height) | B::Root(width, height) => {
                (width, height)
            }
        };
        let mut style = sized(width.unwrap_or(0.0), height.unwrap_or(0.0));
        style.layout.display = match shape {
            B::Root(..) => Display::FlowRoot,
            _ => Display::Block,
        };
        style.layout.position = Position::Static;
        if width.is_none() {
            style.layout.width = Length::Auto;
        }
        if height.is_none() {
            style.layout.height = Length::Auto;
        }
        if let B::Float(side, ..) = shape {
            style.layout.float = side;
        }
        style
    };
    let lay_out = |operations: Vec<Mutation>| {
        let (mut document, _) = document();
        let ids = apply(&mut document, &operations, "");
        rects_of(&document, &ids)
    };
    let tree = |children: &[(usize, Style)]| {
        let mut operations = vec![
            insert(None, style(B::Block(Some(1000.0), Some(600.0)))),
            insert(Some(0), style(B::Block(Some(300.0), None))),
        ];
        for &(parent, child) in children {
            operations.push(insert(Some(parent), child));
        }
        lay_out(operations)
    };
    let (left, right) = (Float::Left, Float::Right);
    let cleared = |mut style: Style, clear: Clear| {
        style.layout.clear = clear;
        style
    };
    let margins = |mut style: Style, top: f64, right: f64, bottom: f64, left: f64| {
        style.layout.margin = EdgeLengths {
            left: Length::Points(left),
            top: Length::Points(top),
            right: Length::Points(right),
            bottom: Length::Points(bottom),
        };
        style
    };
    let rects = tree(&[
        (1, style(B::Float(left, Some(100.0), Some(50.0)))),
        (1, style(B::Float(left, Some(80.0), Some(30.0)))),
        (1, style(B::Float(right, Some(50.0), Some(70.0)))),
        (1, style(B::Block(None, Some(20.0)))),
        (1, style(B::Root(None, Some(20.0)))),
        (1, cleared(style(B::Block(None, Some(10.0))), Clear::Left)),
    ]);
    assert_eq!(
        &rects[1..],
        &[
            (0.0, 0.0, 300.0, 60.0),
            (0.0, 0.0, 100.0, 50.0),
            (100.0, 0.0, 80.0, 30.0),
            (250.0, 0.0, 50.0, 70.0),
            (0.0, 0.0, 300.0, 20.0),
            (180.0, 20.0, 70.0, 20.0),
            (0.0, 50.0, 300.0, 10.0),
        ]
    );
    let rects = lay_out(vec![
        insert(None, style(B::Block(Some(1000.0), Some(600.0)))),
        insert(Some(0), style(B::Block(Some(200.0), None))),
        insert(Some(1), style(B::Float(left, Some(150.0), Some(40.0)))),
        insert(Some(1), style(B::Float(left, Some(100.0), Some(20.0)))),
        insert(Some(1), style(B::Float(right, Some(40.0), Some(10.0)))),
    ]);
    assert_eq!(
        &rects[1..],
        &[
            (0.0, 0.0, 200.0, 0.0),
            (0.0, 0.0, 150.0, 40.0),
            (0.0, 40.0, 100.0, 20.0),
            (160.0, 40.0, 40.0, 10.0),
        ]
    );
    let rects = tree(&[
        (1, style(B::Root(Some(200.0), None))),
        (2, style(B::Float(left, Some(50.0), Some(80.0)))),
        (1, style(B::Block(Some(200.0), None))),
        (4, style(B::Float(left, Some(50.0), Some(80.0)))),
        (1, cleared(style(B::Block(None, None)), Clear::Both)),
    ]);
    assert_eq!(
        (rects[1], rects[2], rects[4], rects[6]),
        (
            (0.0, 0.0, 300.0, 160.0),
            (0.0, 0.0, 200.0, 80.0),
            (0.0, 80.0, 200.0, 0.0),
            (0.0, 160.0, 300.0, 0.0)
        )
    );
    let rects = tree(&[
        (
            1,
            margins(style(B::Block(None, Some(10.0))), 0.0, 0.0, 20.0, 0.0),
        ),
        (
            1,
            margins(
                style(B::Float(left, Some(50.0), Some(50.0))),
                10.0,
                10.0,
                10.0,
                10.0,
            ),
        ),
        (
            1,
            margins(
                style(B::Float(right, Some(50.0), Some(50.0))),
                5.0,
                15.0,
                5.0,
                15.0,
            ),
        ),
    ]);
    assert_eq!(
        &rects[1..],
        &[
            (0.0, 0.0, 300.0, 10.0),
            (0.0, 0.0, 300.0, 10.0),
            (10.0, 40.0, 50.0, 50.0),
            (235.0, 35.0, 50.0, 50.0),
        ]
    );
    let rects = tree(&[
        (1, style(B::Block(None, None))),
        (2, style(B::Float(left, Some(60.0), Some(60.0)))),
        (1, style(B::Root(None, Some(10.0)))),
        (1, style(B::Root(Some(280.0), Some(10.0)))),
    ]);
    assert_eq!(
        (rects[1], rects[2], rects[4], rects[5]),
        (
            (0.0, 0.0, 300.0, 70.0),
            (0.0, 0.0, 300.0, 0.0),
            (60.0, 0.0, 240.0, 10.0),
            (0.0, 60.0, 280.0, 10.0)
        )
    );
    let rects = tree(&[
        (1, style(B::Float(left, Some(50.0), Some(50.0)))),
        (
            1,
            cleared(
                margins(style(B::Block(None, Some(10.0))), 10.0, 0.0, 0.0, 0.0),
                Clear::Both,
            ),
        ),
        (
            1,
            cleared(
                margins(style(B::Block(None, Some(10.0))), 80.0, 0.0, 0.0, 0.0),
                Clear::Both,
            ),
        ),
    ]);
    assert_eq!(
        (rects[1], rects[3], rects[4]),
        (
            (0.0, 0.0, 300.0, 150.0),
            (0.0, 50.0, 300.0, 10.0),
            (0.0, 140.0, 300.0, 10.0)
        )
    );
    let rects = tree(&[
        (1, style(B::Float(right, None, None))),
        (2, style(B::Block(Some(70.0), Some(10.0)))),
        (2, style(B::Block(Some(40.0), Some(10.0)))),
    ]);
    assert_eq!(rects[2], (230.0, 0.0, 70.0, 20.0));
    let rects = tree(&[
        (1, style(B::Block(None, Some(5.0)))),
        (1, style(B::Block(None, None))),
        (3, style(B::Float(left, Some(20.0), Some(20.0)))),
        (
            3,
            margins(style(B::Block(None, Some(10.0))), 30.0, 0.0, 0.0, 0.0),
        ),
    ]);
    assert_eq!(
        (rects[3], rects[4], rects[5]),
        (
            (0.0, 35.0, 300.0, 10.0),
            (0.0, 35.0, 20.0, 20.0),
            (0.0, 35.0, 300.0, 10.0)
        )
    );
    let rects = tree(&[
        (1, style(B::Float(left, Some(200.0), Some(40.0)))),
        (1, style(B::Root(Some(150.0), Some(10.0)))),
    ]);
    assert_eq!((rects[1].3, rects[3]), (50.0, (0.0, 40.0, 150.0, 10.0)));
}

/// Lines beside floats are shortened (CSS 2.1 §9.5): beside a 40 × 30 left float in a 100 wide block, "aaaa" and
/// "bbbb" (32 each, a space 4) each take a 60 wide line at its right, the third line is the block's whole width; a word
/// wider than the room beside an 80 wide float goes below it; a float between two words of a run goes at the run's
/// first line, which keeps both words beside it, and the block (the root, a formatting context) holds it.
#[test]
fn lines_are_shortened_beside_floats() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let word = |text: &mut String, string: &str| {
        let mut style = text_leaf(Style::default(), font, text, string);
        style.layout.display = Display::Block;
        style.layout.inline = true;
        style.layout.shrink = 1.0;
        style
    };
    let block = || {
        let mut block = sized(100.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        block
    };
    let float = |side: Float, width: f64, height: f64| {
        let mut float = sized(width, height);
        float.layout.display = Display::Block;
        float.layout.float = side;
        float
    };
    let operations = [
        insert(None, block()),
        insert(Some(0), float(Float::Left, 40.0, 30.0)),
        insert(Some(0), word(&mut text, "aaaa ")),
        insert(Some(0), word(&mut text, "bbbb ")),
        insert(Some(0), word(&mut text, "cccc ")),
        insert(Some(0), word(&mut text, "dddd")),
    ];
    let ids = apply(&mut document, &operations, &text);
    let rects = rects_of(&document, &ids);
    let at = |index: usize| (rects[index].0, rects[index].1);
    assert_eq!(rects[0].3, 54.0);
    assert_eq!(
        (at(2), at(3), at(4), at(5)),
        ((40.0, 1.0), (40.0, 19.0), (0.0, 37.0), (36.0, 37.0))
    );
    // The painter sets the same lines: the glyphs go where the layout put the words, and again once the layout is
    // reused (a patch that only paints).
    let glyphs = |document: &UiDocument| -> Vec<(f64, f64)> {
        let list = document.display_list();
        let mut xs: Vec<(f64, f64)> = Vec::new();
        for command in list.commands.iter() {
            if let PaintCommand::Text {
                baseline,
                first_glyph,
                glyph_count,
                ..
            } = *command
            {
                for glyph in
                    &list.glyphs[first_glyph as usize..(first_glyph + glyph_count) as usize]
                {
                    xs.push((glyph.x, baseline));
                }
            }
        }
        xs
    };
    let expected: Vec<(f64, f64)> = [(40.0, 13.0), (40.0, 31.0), (0.0, 49.0), (36.0, 49.0)]
        .iter()
        .flat_map(|&(x, baseline)| (0..4).map(move |glyph| (x + 8.0 * glyph as f64, baseline)))
        .collect();
    assert_eq!(glyphs(&document), expected);
    let mut ink = operations[2];
    if let Mutation::Insert { style, .. } = &mut ink {
        style.text_rgba = 0x1122_33ff;
        apply(
            &mut document,
            &[patch(ids[2], fields::TEXT_RGBA, *style)],
            &text,
        );
    }
    assert_eq!(glyphs(&document), expected);

    let (mut document, _) = self::document();
    let mut text = String::new();
    let operations = [
        insert(None, block()),
        insert(Some(0), float(Float::Left, 80.0, 30.0)),
        insert(Some(0), word(&mut text, "aaaa")),
    ];
    let ids = apply(&mut document, &operations, &text);
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[0].3, rects[2].0, rects[2].1), (48.0, 0.0, 31.0));

    let (mut document, _) = self::document();
    let mut text = String::new();
    let operations = [
        insert(None, block()),
        insert(Some(0), word(&mut text, "aaaa ")),
        insert(Some(0), float(Float::Right, 30.0, 20.0)),
        insert(Some(0), word(&mut text, "bbbb")),
    ];
    let ids = apply(&mut document, &operations, &text);
    let rects = rects_of(&document, &ids);
    assert_eq!(
        (rects[0].3, at_of(&rects, 1), rects[2], at_of(&rects, 3)),
        (20.0, (0.0, 1.0), (70.0, 0.0, 30.0, 20.0), (36.0, 1.0))
    );
}

fn at_of(rects: &[(f64, f64, f64, f64)], index: usize) -> (f64, f64) {
    (rects[index].0, rects[index].1)
}

/// A column's item is as high as its layout when it holds floats, however deep: they go beside its blocks (Chromium:
/// lobste.rs' list, a float in each item, is not higher than its items), and end below the last one or not.
#[test]
fn a_column_item_is_not_higher_for_the_floats_beside_its_blocks() {
    use crate::flex::{Float, Position};
    let boxed = |width: Option<f64>, height: Option<f64>, float: Float| {
        let mut style = sized(0.0, 0.0);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.layout.width = width.map_or(Length::Auto, Length::Points);
        style.layout.height = height.map_or(Length::Auto, Length::Points);
        style.layout.float = float;
        style
    };
    let block = |height| boxed(None, height, Float::None);
    let float = |height| boxed(Some(30.0), Some(height), Float::Left);
    for (last, height) in [(15.0, 90.0), (45.0, 105.0)] {
        let (mut document, _) = document();
        let mut column = block(None);
        column.layout.display = Display::Flex;
        column.layout.direction = FlexDirection::Column;
        // The column, its item, a list in it, and three rows of a float beside 30 high.
        let mut operations =
            vec![insert(None, sized(1000.0, 600.0)), insert(Some(0), column), insert(Some(1), block(None)), insert(Some(2), block(None))];
        for float_height in [15.0, 15.0, last] {
            let row = operations.len();
            operations.extend([insert(Some(3), block(None)), insert(Some(row), float(float_height)), insert(Some(row), block(Some(30.0)))]);
        }
        let ids = apply(&mut document, &operations, "");
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[1].3, rects[2].3, rects[3].3), (height, height, 90.0), "{last}");
    }
}

/// A float's shrink-to-fit width with floats in it, as Edge 158 sizes it: floats side by side add up (50 and 60 make
/// 110, left or right), a `clear` starts again (60, two rows); a flow root, an inline-block and a run with a float in
/// it go beside them (80, 80, 30 + 50 + 20), a block does not (50); the min-content width is the widest float (60).
#[test]
fn floats_add_up_in_a_shrink_to_fit_width() {
    use crate::flex::{Clear, Float, Position};
    enum K {
        Float(Float, Clear),
        Root,
        Block,
        InlineBlock,
    }
    let child = |kind: K, width: f64| {
        let mut style = sized(width, 10.0);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        match kind {
            K::Float(side, clear) => {
                style.layout.float = side;
                style.layout.clear = clear;
            }
            K::Root => style.layout.display = Display::FlowRoot,
            K::Block => {}
            K::InlineBlock => {
                style.layout.display = Display::FlowRoot;
                style.layout.inline = true;
            }
        }
        style
    };
    let size_of = |parent_width: f64, children: Vec<Style>| {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut parent = sized(parent_width, 600.0);
        parent.layout.display = Display::Block;
        parent.layout.height = Length::Auto;
        let mut outer = sized(0.0, 0.0);
        outer.layout.display = Display::Block;
        outer.layout.width = Length::Auto;
        outer.layout.height = Length::Auto;
        outer.layout.float = Float::Left;
        let mut operations = vec![
            insert(None, root),
            insert(Some(0), parent),
            insert(Some(1), outer),
        ];
        for style in children {
            operations.push(insert(Some(2), style));
        }
        let ids = apply(&mut document, &operations, "");
        let rect = rects_of(&document, &ids)[2];
        (rect.2, rect.3)
    };
    let left = || K::Float(Float::Left, Clear::None);
    assert_eq!(
        size_of(1000.0, vec![child(left(), 50.0), child(left(), 60.0)]),
        (110.0, 10.0)
    );
    assert_eq!(
        size_of(
            1000.0,
            vec![
                child(left(), 50.0),
                child(K::Float(Float::Right, Clear::None), 60.0)
            ]
        )
        .0,
        110.0
    );
    assert_eq!(
        size_of(
            1000.0,
            vec![
                child(left(), 50.0),
                child(K::Float(Float::Left, Clear::Left), 60.0)
            ]
        ),
        (60.0, 20.0)
    );
    assert_eq!(
        size_of(1000.0, vec![child(left(), 50.0), child(K::Root, 30.0)]).0,
        80.0
    );
    assert_eq!(
        size_of(1000.0, vec![child(left(), 50.0), child(K::Block, 30.0)]).0,
        50.0
    );
    assert_eq!(
        size_of(
            1000.0,
            vec![child(left(), 50.0), child(K::InlineBlock, 30.0)]
        )
        .0,
        80.0
    );
    assert_eq!(
        size_of(
            1000.0,
            vec![
                child(K::InlineBlock, 30.0),
                child(left(), 50.0),
                child(K::InlineBlock, 20.0)
            ]
        )
        .0,
        100.0
    );
    assert_eq!(
        size_of(0.0, vec![child(left(), 50.0), child(left(), 60.0)]),
        (60.0, 20.0)
    );
}

/// A replaced box (measured content with a ratio, as a host sends a canvas) with a percentage width or maximum width contributes
/// as if they resolved against zero to its container's min-content width (CSS Sizing 3 §5.2.2), as Edge 158 sizes WPT
/// css-sizing `intrinsic-percent-replaced-028`: an inline-block around it in a block of no width is its borders alone.
#[test]
fn percentage_widths_of_replaced_boxes_compress_to_nothing() {
    use crate::flex::Position;
    for (width, max_width) in [
        (Length::Points(100.0), Length::Percent(50.0)),
        (Length::Percent(50.0), Length::Points(100.0)),
    ] {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut narrow = sized(0.0, 0.0);
        narrow.layout.display = Display::Block;
        narrow.layout.position = Position::Static;
        narrow.layout.height = Length::Auto;
        let mut wrapper = sized(0.0, 0.0);
        wrapper.layout.display = Display::FlowRoot;
        wrapper.layout.inline = true;
        wrapper.layout.width = Length::Auto;
        wrapper.layout.height = Length::Auto;
        wrapper.layout.border = edges(3.0);
        let mut canvas = sized(0.0, 0.0);
        canvas.content = Some(7);
        canvas.layout.replaced = true;
        canvas.layout.display = Display::FlowRoot;
        canvas.layout.inline = true;
        canvas.layout.box_sizing = BoxSizing::ContentBox;
        canvas.layout.width = width;
        canvas.layout.height = Length::Auto;
        canvas.layout.max_width = max_width;
        canvas.layout.aspect_ratio = Some(2.0);
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), narrow),
                insert(Some(1), wrapper),
                insert(Some(2), canvas),
            ],
            "",
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(
            (rects[2].2, rects[3].2),
            (6.0, 0.0),
            "{width:?} {max_width:?}"
        );
    }
}

/// A table cell's, row's or row group's min-height and max-height do nothing (Edge 158, WPT CSS2
/// `min-height-applies-to-*`): an empty cell with a min-height of 50 is 0 tall, its row and group with it; a cell
/// with a 50 tall child and a max-height of 10 is 50 tall; a row with a height of 40 and a max-height of 10 is 40.
#[test]
fn table_parts_ignore_min_and_max_heights() {
    let part = |display: Display| {
        let mut style = Style::default();
        style.layout.display = display;
        style
    };
    let lay_out = |cell: Style, row: Style, group: Style, child: Option<Style>| {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut operations = vec![
            insert(None, root),
            insert(Some(0), part(Display::Table)),
            insert(Some(1), group),
            insert(Some(2), row),
            insert(Some(3), cell),
        ];
        if let Some(child) = child {
            operations.push(insert(Some(4), child));
        }
        let ids = apply(&mut document, &operations, "");
        let rects = rects_of(&document, &ids);
        (rects[2].3, rects[3].3, rects[4].3)
    };
    let mut cell = part(Display::TableCell);
    cell.layout.width = Length::Points(20.0);
    let mut tall = cell;
    tall.layout.min_height = Length::Points(50.0);
    let mut row = part(Display::TableRow);
    let mut group = part(Display::TableRowGroup);
    assert_eq!(lay_out(tall, row, group, None), (0.0, 0.0, 0.0));
    row.layout.min_height = Length::Points(50.0);
    group.layout.min_height = Length::Points(50.0);
    assert_eq!(lay_out(cell, row, group, None), (0.0, 0.0, 0.0));
    let mut capped = cell;
    capped.layout.max_height = Length::Points(10.0);
    let mut child = sized(20.0, 50.0);
    child.layout.display = Display::Block;
    let (row, group) = (part(Display::TableRow), part(Display::TableRowGroup));
    assert_eq!(lay_out(capped, row, group, Some(child)), (50.0, 50.0, 50.0));
    let mut fixed = part(Display::TableRow);
    fixed.layout.height = Length::Points(40.0);
    fixed.layout.max_height = Length::Points(10.0);
    assert_eq!(lay_out(cell, fixed, group, None), (40.0, 40.0, 40.0));
}

/// `display: contents` (document ABI 22) as Edge 158 lays it out: in a 300 wide flex row after a 50 wide item, a
/// contents node (a background, padding and margins of its own, all ignored) holding a 60 × 20 block and a 24 × 20
/// box: they are the row's items at 50 and 110, and the contents node is an empty box at the origin. It paints
/// nothing and is never hit; what it holds is. Made a block, it is an item holding them.
#[test]
fn contents_nodes_give_their_children_to_their_parent() {
    let (mut document, _) = document();
    let mut row = sized(300.0, 40.0);
    row.layout.display = Display::Flex;
    let mut contents = sized(0.0, 0.0);
    contents.layout.display = Display::Contents;
    contents.layout.width = Length::Auto;
    contents.layout.height = Length::Auto;
    contents.layout.padding = flex::EdgeLengths::all(Length::Points(5.0));
    contents.layout.margin = flex::EdgeLengths::all(Length::Points(7.0));
    contents.rgba = 0xff00_00ff;
    let ids = apply(
        &mut document,
        &[
            insert(None, row),
            insert(Some(0), sized(50.0, 10.0)),
            insert(Some(0), contents),
            insert(Some(2), sized(60.0, 20.0)),
            insert(Some(2), sized(24.0, 20.0)),
            insert(Some(0), sized(10.0, 10.0)),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[2], (0.0, 0.0, 0.0, 0.0));
    assert_eq!(
        (rects[1].0, rects[3], rects[4], rects[5].0),
        (
            0.0,
            (50.0, 0.0, 60.0, 20.0),
            (110.0, 0.0, 24.0, 20.0),
            134.0
        )
    );
    let list = document.display_list();
    assert!(!list.commands.iter().any(|command| matches!(
        command,
        PaintCommand::Fill { node, .. } if *node == ids[2]
    )));
    assert_eq!(document.hit_test(60.0, 5.0), Some(ids[3]));
    assert_eq!(document.hit_test(120.0, 5.0), Some(ids[4]));
    // A block now: one item holding both, as wide as they are (a block's content stacks them: 60), with its padding.
    let mut block = contents;
    block.layout.display = Display::Block;
    apply(&mut document, &[patch(ids[2], fields::DISPLAY, block)], "");
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[2].0, rects[2].2), (57.0, 70.0));
    assert_eq!((rects[3].0, rects[3].1), (62.0, 12.0));
}

/// A contents node's inline children join their block's lines: "ab " then, inside it, "cd " and an inline box holding
/// "ef", then " gh" make one line (8 a letter, a space 4): the box's text starts at 40.
#[test]
fn contents_nodes_in_lines_put_their_children_on_the_line() {
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let inline = |text: &mut String, string: &str| {
        let mut style = text_leaf(Style::default(), font, text, string);
        style.layout.display = Display::Block;
        style.layout.inline = true;
        style.layout.shrink = 1.0;
        style
    };
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut contents = Style::default();
    contents.layout.display = Display::Contents;
    let mut boxed = Style::default();
    boxed.layout.display = Display::Block;
    boxed.layout.inline = true;
    let first = inline(&mut text, "ab ");
    let second = inline(&mut text, "cd ");
    let third = inline(&mut text, "ef");
    let last = inline(&mut text, " gh");
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), first),
            insert(Some(0), contents),
            insert(Some(2), second),
            insert(Some(2), boxed),
            insert(Some(4), third),
            insert(Some(0), last),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[0].3, 18.0);
    assert_eq!(rects[2], (0.0, 0.0, 0.0, 0.0));
    assert_eq!(
        (rects[3].0, rects[4].0, rects[5].0, rects[6].0),
        (20.0, 40.0, 40.0, 60.0)
    );
    assert_eq!((rects[3].1, rects[5].1, rects[6].1), (1.0, 1.0, 1.0));
    // The painter sets the same line: "cd" and "ef" glyphs where the layout put them.
    let list = document.display_list();
    let xs: Vec<f64> = list.glyphs.iter().map(|glyph| glyph.x).collect();
    assert_eq!(xs, [0.0, 8.0, 20.0, 28.0, 40.0, 48.0, 60.0, 68.0]);
}

/// The size keywords (document ABI 23) with the boxes Edge 158 gives a block holding two inline-blocks (40 and 30
/// wide, 10 tall): `min-content` 40 (two lines; 50 with 5 of padding each side), `max-content` 70 (74 with a 2 border),
/// `fit-content` 70 in a 300 room and 50 in a 50 one; as limits, `min-width: max-content` over a 10 width gives 70,
/// `max-width: min-content` 40, `max-width: fit-content` 70; flex items sized and based by them; an absolute box with
/// both insets sized by them; `stretch` fills the room less the margins.
#[test]
fn size_keywords_size_boxes_as_edge_does() {
    use crate::flex::Position;
    let pair = |operations: &mut Vec<Mutation>, parent: usize| {
        for width in [40.0, 30.0] {
            let mut inline = sized(width, 10.0);
            inline.layout.display = Display::FlowRoot;
            inline.layout.inline = true;
            operations.push(insert(Some(parent), inline));
        }
    };
    let block = |configure: &dyn Fn(&mut flex::Style)| {
        let mut style = Style::default();
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        configure(&mut style.layout);
        style
    };
    // Each case: the container's width and display, and its children's styles; the children's boxes.
    let lay_out = |width: f64, flex_row: bool, children: Vec<Style>| {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = sized(width, 0.0);
        container.layout.display = if flex_row {
            Display::Flex
        } else {
            Display::Block
        };
        container.layout.align_items = Align::Stretch;
        container.layout.height = Length::Auto;
        container.layout.position = Position::Relative;
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        let mut indices = Vec::new();
        for child in children {
            operations.push(insert(Some(1), child));
            let index = operations.len() - 1;
            indices.push(index);
            pair(&mut operations, index);
        }
        let ids = apply(&mut document, &operations, "");
        let rects = rects_of(&document, &ids);
        indices
            .iter()
            .map(|&index| (rects[index].2, rects[index].3))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        lay_out(
            300.0,
            false,
            vec![
                block(&|style| {
                    style.width = Length::MinContent;
                    style.padding.left = Length::Points(5.0);
                    style.padding.right = Length::Points(5.0);
                }),
                block(&|style| {
                    style.width = Length::MaxContent;
                    style.border = edges(2.0);
                }),
                block(&|style| style.width = Length::FitContent),
            ]
        ),
        [(50.0, 20.0), (74.0, 14.0), (70.0, 10.0)]
    );
    assert_eq!(
        lay_out(
            50.0,
            false,
            vec![
                block(&|style| style.width = Length::FitContent),
                block(&|style| style.width = Length::MaxContent),
            ]
        ),
        [(50.0, 20.0), (70.0, 10.0)]
    );
    assert_eq!(
        lay_out(
            300.0,
            false,
            vec![
                block(&|style| {
                    style.min_width = Length::MaxContent;
                    style.width = Length::Points(10.0);
                }),
                block(&|style| style.max_width = Length::MinContent),
                block(&|style| style.max_width = Length::FitContent),
            ]
        ),
        [(70.0, 10.0), (40.0, 20.0), (70.0, 10.0)]
    );
    assert_eq!(
        lay_out(
            300.0,
            true,
            vec![
                block(&|style| style.width = Length::MinContent),
                block(&|style| style.width = Length::MaxContent),
                block(&|style| style.basis = Length::MinContent),
            ]
        ),
        [(40.0, 20.0), (70.0, 20.0), (40.0, 20.0)]
    );
    let absolute = |width: Length| {
        block(&move |style| {
            style.position = Position::Absolute;
            style.inset.left = Length::Points(0.0);
            style.inset.right = Length::Points(0.0);
            style.width = width;
        })
    };
    assert_eq!(
        lay_out(
            300.0,
            false,
            vec![absolute(Length::MinContent), absolute(Length::FitContent)]
        ),
        [(40.0, 20.0), (70.0, 10.0)]
    );
    assert_eq!(
        lay_out(
            300.0,
            false,
            vec![block(&|style| {
                style.width = Length::Stretch;
                style.margin.left = Length::Points(10.0);
            })]
        ),
        [(290.0, 10.0)]
    );
}

/// A memory audit (`cargo test -- --ignored --nocapture memory_of_a_large_document`): a document of 2,401 nodes (400
/// paragraphs of five words, as a page's text), what it holds after one batch, by store.
#[test]
#[ignore]
fn memory_of_a_large_document() {
    use crate::retained::Strut;
    use crate::test_alloc::live_bytes;
    let (mut document, font) = document();
    // What a host holds: no second copy of the arena for the tests' rollback checks.
    document.verify_commits = false;
    let before = live_bytes();
    let mut text = String::new();
    let mut root = sized(1000.0, 1000.0);
    root.layout.display = Display::Block;
    let mut operations = vec![insert(None, root)];
    for _ in 0..400 {
        let mut paragraph = sized(1000.0, 0.0);
        paragraph.layout.display = Display::Block;
        paragraph.layout.height = Length::Auto;
        paragraph.strut = Some(Strut { font, style: SET });
        operations.push(insert(Some(0), paragraph));
        let index = operations.len() - 1;
        for word in ["alpha ", "beta ", "gamma ", "delta ", "epsilon"] {
            let mut leaf = text_leaf(Style::default(), font, &mut text, word);
            leaf.layout.display = Display::Block;
            leaf.layout.inline = true;
            operations.push(insert(Some(index), leaf));
        }
    }
    let batch = live_bytes();
    let count = operations.len();
    apply(&mut document, &operations, &text);
    drop(operations);
    let after = live_bytes();
    println!(
        "nodes {count}: {} KB live after the batch ({} KB of it the batch's own input), {} B a node",
        (after - before) / 1024,
        (batch - before) / 1024,
        (after - before) / count as i64
    );
    for (name, bytes) in document.heap_report() {
        println!(
            "  {name:20} {:8} KB  {:6} B a node",
            bytes / 1024,
            bytes / count
        );
    }
    // A small batch after it: the first batch's outputs are given back.
    let ids: Vec<NodeId> = document
        .snapshot()
        .rects
        .iter()
        .map(|rect| rect.id)
        .collect();
    let mut narrower = sized(900.0, 1000.0);
    narrower.layout.display = Display::Block;
    apply(&mut document, &[patch(ids[0], fields::WIDTH, narrower)], "");
    drop(ids);
    println!(
        "after a second batch: {} KB live, {} B a node",
        (live_bytes() - before) / 1024,
        (live_bytes() - before) / count as i64
    );
}

/// A box with a ratio and a definite height has the width the ratio gives as its intrinsic widths: a flex item with
/// `flex-basis: content` (max-content), a 20 width, a 100 height and a 1/1 ratio is 100 wide, as Edge 158 lays out
/// WPT css-sizing `aspect-ratio/flex-aspect-ratio-021`.
#[test]
fn keyword_sizes_of_a_box_with_a_ratio_come_from_its_height() {
    let (mut document, _) = document();
    let mut row = sized(984.0, 0.0);
    row.layout.height = Length::Auto;
    row.layout.align_items = Align::Stretch;
    let mut item = sized(20.0, 100.0);
    item.layout.display = Display::Block;
    item.layout.basis = Length::MaxContent;
    item.layout.aspect_ratio = Some(1.0);
    item.layout.min_width = Length::Points(0.0);
    item.layout.shrink = 1.0;
    let ids = apply(
        &mut document,
        &[insert(None, row), insert(Some(0), item)],
        "",
    );
    assert_eq!(rects_of(&document, &ids)[1], (0.0, 0.0, 100.0, 100.0));
}

/// `stretch` (document ABI 23) as Edge 158 sizes the Taffy fixtures `block_height_stretch_margins_*` and
/// `block_absolute_width_stretch_inset_margin`: in a block 100 tall, a stretch height with 10 margins takes the whole
/// 100 where no border or padding separates its margins from the block's edges (they collapse through), 85 with a
/// bottom border of 5 (border-box) or a top padding of 5; an absolute box's stretch width is its containing block less
/// its insets (an auto one counts 0) and margins.
#[test]
fn stretch_sizes_fill_the_room_their_margins_leave() {
    use crate::flex::Position;
    let stretched = |border_bottom: f64, padding_top: f64| {
        let (mut document, _) = document();
        let mut root = sized(100.0, 0.0);
        root.layout.display = Display::Block;
        root.layout.height = Length::Auto;
        let mut parent = sized(100.0, 100.0);
        parent.layout.display = Display::Block;
        parent.layout.position = Position::Static;
        parent.layout.border.bottom = border_bottom;
        parent.layout.padding.top = Length::Points(padding_top);
        let mut child = Style::default();
        child.layout.display = Display::Block;
        child.layout.height = Length::Stretch;
        child.layout.margin = flex::EdgeLengths::all(Length::Points(10.0));
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), parent),
                insert(Some(1), child),
            ],
            "",
        );
        rects_of(&document, &ids)[2].3
    };
    assert_eq!(
        (
            stretched(0.0, 0.0),
            stretched(5.0, 0.0),
            stretched(0.0, 5.0)
        ),
        (100.0, 85.0, 85.0)
    );
    let (mut document, _) = document();
    let mut root = sized(120.0, 120.0);
    root.layout.display = Display::Block;
    let absolute = |left: Length, right: Length, margin_right: f64| {
        let mut style = Style::default();
        style.layout.display = Display::Block;
        style.layout.position = Position::Absolute;
        style.layout.inset.top = Length::Points(0.0);
        style.layout.inset.left = left;
        style.layout.inset.right = right;
        style.layout.margin.right = Length::Points(margin_right);
        style.layout.width = Length::Stretch;
        style.layout.height = Length::Points(10.0);
        style
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), absolute(Length::Points(10.0), Length::Auto, 5.0)),
            insert(Some(0), absolute(Length::Auto, Length::Points(20.0), 0.0)),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(
        ((rects[1].0, rects[1].2), (rects[2].0, rects[2].2)),
        ((10.0, 105.0), (0.0, 100.0))
    );
}

/// A float after content in a run goes on the line that content ends on when it fits beside it, else below it (as
/// Edge 158 lays out WPT CSS2 `float-nowrap-*`): after a 96 wide word in an 80 wide block, a 40 wide right float goes
/// below the line (18); after a 32 wide one, on it (the next word, 52 with the first, wraps under the first).
#[test]
fn a_float_in_a_run_goes_on_its_line_or_below_it() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    let lay_out = |first: &str| {
        let (mut document, font) = document();
        let mut text = String::new();
        let word = |text: &mut String, string: &str| {
            let mut style = text_leaf(Style::default(), font, text, string);
            style.layout.display = Display::Block;
            style.layout.inline = true;
            style
        };
        let mut block = sized(80.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut float = sized(40.0, 20.0);
        float.layout.display = Display::Block;
        float.layout.float = Float::Right;
        let operations = [
            insert(None, block),
            insert(Some(0), word(&mut text, first)),
            insert(Some(0), float),
            insert(Some(0), word(&mut text, "bb")),
        ];
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        (rects[2].0, rects[2].1, rects[3].0, rects[3].1)
    };
    assert_eq!(lay_out("aaaaaaaaaaaa "), (40.0, 18.0, 0.0, 19.0));
    assert_eq!(lay_out("aaaa "), (40.0, 0.0, 0.0, 19.0));
}

/// A column flex container sized by its content takes its items' intrinsic contributions, before they are flexed, as
/// Edge 158 lays out WPT css-sizing `aspect-ratio/flex-aspect-ratio-013` (an inline-flex column wrap 100 tall whose
/// 1/1 item is 50 tall and grows to 100: the container is 50 wide, the item 100) and css-flexbox
/// `flex-item-transferred-sizes-padding-border-sizing` (a floated column: an item's min-height of 100 transfers
/// through its ratio to a min-width of 100, the container is 100 wide).
#[test]
fn column_containers_take_their_items_contributions() {
    use crate::flex::{FlexDirection, FlexWrap, Float, Position};
    let lay_out = |container: Style, item: Style| {
        let (mut document, _) = document();
        let mut root = sized(984.0, 600.0);
        root.layout.display = Display::Block;
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), container),
                insert(Some(1), item),
            ],
            "",
        );
        let rects = rects_of(&document, &ids);
        (rects[1].2, rects[1].3, rects[2].2, rects[2].3)
    };
    let mut wrap = Style::default();
    wrap.layout.display = Display::Flex;
    wrap.layout.inline = true;
    wrap.layout.position = Position::Static;
    wrap.layout.direction = FlexDirection::Column;
    wrap.layout.wrap = FlexWrap::Wrap;
    wrap.layout.height = Length::Points(100.0);
    let mut grows = Style::default();
    grows.layout.display = Display::Block;
    grows.layout.aspect_ratio = Some(1.0);
    grows.layout.min_height = Length::Points(0.0);
    grows.layout.height = Length::Points(50.0);
    grows.layout.grow = 1.0;
    assert_eq!(lay_out(wrap, grows), (50.0, 100.0, 100.0, 100.0));
    let mut floated = Style::default();
    floated.layout.display = Display::Flex;
    floated.layout.position = Position::Static;
    floated.layout.direction = FlexDirection::Column;
    floated.layout.float = Float::Left;
    let mut padded = Style::default();
    padded.layout.display = Display::Block;
    padded.layout.box_sizing = BoxSizing::BorderBox;
    padded.layout.padding.left = Length::Points(25.0);
    padded.layout.padding.right = Length::Points(25.0);
    padded.layout.min_height = Length::Points(100.0);
    padded.layout.aspect_ratio = Some(1.0);
    assert_eq!(lay_out(floated, padded), (100.0, 100.0, 100.0, 100.0));
}

/// A float wider than its containing block stays where it comes when no float narrows its room (CSS 2.1 §9.5.1 rules
/// 3 and 7, WPT CSS2 `floats-rule3-outside-left-001`): in a 500 wide float holding a 50 × 300 right float, a block
/// with a 100 right margin (400 wide) holds a 425 wide left float, at its top: it reaches 425, short of the right
/// float at 450.
#[test]
fn a_float_wider_than_its_block_stays_when_no_float_narrows_it() {
    use crate::flex::{Float, Position};
    let (mut document, _) = document();
    let mut root = sized(984.0, 600.0);
    root.layout.display = Display::Block;
    let mut context = sized(500.0, 500.0);
    context.layout.display = Display::Block;
    context.layout.float = Float::Left;
    let mut right = sized(50.0, 300.0);
    right.layout.display = Display::Block;
    right.layout.float = Float::Right;
    let mut block = Style::default();
    block.layout.display = Display::Block;
    block.layout.position = Position::Static;
    block.layout.margin.right = Length::Points(100.0);
    let mut wide = sized(425.0, 10.0);
    wide.layout.display = Display::Block;
    wide.layout.float = Float::Left;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), context),
            insert(Some(1), right),
            insert(Some(1), block),
            insert(Some(3), wide),
        ],
        "",
    );
    assert_eq!(rects_of(&document, &ids)[4], (0.0, 0.0, 425.0, 10.0));
}

/// The boxes of a tree of blocks under a 1000 × 600 root: each entry its parent's index (the root is 0) and its style.
#[cfg(test)]
fn float_tree(children: &[(usize, Style)]) -> Vec<(f64, f64, f64, f64)> {
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut operations = vec![insert(None, root)];
    for &(parent, child) in children {
        operations.push(insert(Some(parent), child));
    }
    let ids = apply(&mut document, &operations, "");
    rects_of(&document, &ids)
}

/// A block (`None`: automatic) for the float tests: static, with margins (top, right, bottom, left).
#[cfg(test)]
fn float_block(width: Option<f64>, height: Option<f64>, margins: [f64; 4]) -> Style {
    let mut style = sized(width.unwrap_or(0.0), height.unwrap_or(0.0));
    style.layout.display = Display::Block;
    style.layout.position = crate::flex::Position::Static;
    if width.is_none() {
        style.layout.width = Length::Auto;
    }
    if height.is_none() {
        style.layout.height = Length::Auto;
    }
    style.layout.margin = EdgeLengths {
        top: Length::Points(margins[0]),
        right: Length::Points(margins[1]),
        bottom: Length::Points(margins[2]),
        left: Length::Points(margins[3]),
    };
    style
}

/// A float whose margin box is narrower than nothing (a negative margin wider than the box) is placed with that
/// width, as Chromium 158 places it (`floats_utils.cc`, `PositionFloat`; Edge 158, WPT CSS2
/// `negative-margin-float-positioning` and `floats-152`): in a 100 wide block, after a left float whose margin box
/// is 150 wide, a 50 wide left float with a -150 left margin stays on its line, back at 0; a 30 wide right float
/// with a -100 left margin ends at its block's right edge.
#[test]
fn a_float_with_a_negative_margin_box_is_placed_with_it() {
    use crate::flex::Float;
    let float = |side: Float, width: f64, margins: [f64; 4]| {
        let mut style = float_block(Some(width), Some(100.0), margins);
        style.layout.float = side;
        style
    };
    let rects = float_tree(&[
        (0, float_block(Some(100.0), None, [0.0; 4])),
        (1, float(Float::Left, 50.0, [0.0, 50.0, 0.0, 50.0])),
        (1, float(Float::Left, 50.0, [0.0, 0.0, 0.0, -150.0])),
    ]);
    assert_eq!((rects[2], rects[3]), ((50.0, 0.0, 50.0, 100.0), (0.0, 0.0, 50.0, 100.0)));
    let rects = float_tree(&[
        (0, float_block(Some(200.0), None, [0.0; 4])),
        (1, float(Float::Right, 30.0, [0.0, 0.0, 0.0, -100.0])),
    ]);
    assert_eq!(rects[2], (170.0, 0.0, 30.0, 100.0));
}

/// A box that avoids floats takes the layout opportunities in Chromium 158's order and with its rules for margins
/// (`block_layout_algorithm.cc`, `LayoutNewFormattingContext`), as Edge 158 lays out WPT CSS2 `new-fc-relayout`,
/// `floats-wrap-bfc-with-margin-006.tentative`, `zero-width-floats-positioning.tentative` and
/// `floats-wrap-top-below-bfc-001r`:
/// - beside a 50 × 50 right float with a 75 × 50 one under it in 100, a flow root 60 high does not go below the
///   first float: it stays at the top, 25 wide (the narrower opportunity at the same height comes before a lower one);
/// - a flow root with a -50 left margin beside a 25 wide right float in a 50 wide block (50 in) has 25 of room and
///   would be 50 wide: it goes below the float, where its margin is its own (100 wide from 0);
/// - a float of no width narrows nothing: the root with the -50 margin stays at the top, but the right float lower
///   down narrows its opportunity, so its negative margin no longer widens it (100 wide from 0);
/// - an automatic left margin is resolved in the opportunity the box ends in: 200 wide in 400 beside right floats of
///   50 then 100, the second root ends at 300.
#[test]
fn a_box_that_avoids_floats_takes_the_opportunities_in_chromium_s_order() {
    use crate::flex::{Clear, Float};
    let float = |side: Float, clear: Clear, width: f64, height: f64| {
        let mut style = float_block(Some(width), Some(height), [0.0; 4]);
        style.layout.float = side;
        style.layout.clear = clear;
        style
    };
    let root = |width: Option<f64>, height: f64, left: Length| {
        let mut style = float_block(width, Some(height), [0.0; 4]);
        style.layout.display = Display::FlowRoot;
        style.layout.margin.left = left;
        style
    };
    let (left, right) = (Float::Left, Float::Right);
    let rects = float_tree(&[
        (0, float_block(Some(100.0), None, [0.0; 4])),
        (1, float(right, Clear::None, 50.0, 50.0)),
        (1, float(right, Clear::None, 75.0, 50.0)),
        (1, root(None, 60.0, Length::Points(0.0))),
    ]);
    assert_eq!((rects[3], rects[4]), ((25.0, 50.0, 75.0, 50.0), (0.0, 0.0, 25.0, 60.0)));
    let rects = float_tree(&[
        (0, float_block(Some(50.0), None, [0.0, 0.0, 0.0, 50.0])),
        (1, float(right, Clear::Right, 25.0, 50.0)),
        (1, root(None, 50.0, Length::Points(-50.0))),
        (1, float(right, Clear::Right, 25.0, 50.0)),
        (1, root(Some(75.0), 50.0, Length::Points(-50.0))),
    ]);
    assert_eq!(
        &rects[2..],
        &[
            (75.0, 0.0, 25.0, 50.0),
            (0.0, 50.0, 100.0, 50.0),
            (75.0, 100.0, 25.0, 50.0),
            (0.0, 150.0, 75.0, 50.0),
        ]
    );
    let rects = float_tree(&[
        (0, float_block(Some(125.0), None, [0.0; 4])),
        (1, float(left, Clear::None, 0.0, 50.0)),
        (1, float(right, Clear::Left, 25.0, 50.0)),
        (1, root(None, 100.0, Length::Points(-50.0))),
    ]);
    assert_eq!((rects[3], rects[4]), ((100.0, 50.0, 25.0, 50.0), (0.0, 0.0, 100.0, 100.0)));
    let rects = float_tree(&[
        (0, float_block(Some(400.0), None, [0.0; 4])),
        (1, float(right, Clear::Right, 50.0, 75.0)),
        (1, float(right, Clear::Right, 100.0, 75.0)),
        (1, root(Some(200.0), 50.0, Length::Auto)),
        (1, root(Some(200.0), 50.0, Length::Auto)),
    ]);
    assert_eq!((rects[4], rects[5]), ((150.0, 0.0, 200.0, 50.0), (100.0, 50.0, 200.0, 50.0)));
}

/// `clear` applies to block-level boxes only (CSS 2.1 §9.5.2): a table caption no table holds, laid out among a
/// block's children, stays beside the float before it whatever its `clear` (Edge 158, WPT CSS2
/// `clear-applies-to-015`: 96 × 96 beside a 320 wide left float).
#[test]
fn clear_does_not_apply_to_a_table_part() {
    use crate::flex::{Clear, Float};
    let mut float = float_block(Some(320.0), Some(72.0), [0.0; 4]);
    float.layout.float = Float::Left;
    let mut caption = float_block(Some(96.0), Some(96.0), [0.0; 4]);
    caption.layout.display = Display::TableCaption;
    caption.layout.clear = Clear::Both;
    let rects = float_tree(&[(0, float), (0, caption)]);
    assert_eq!(rects[2], (320.0, 0.0, 96.0, 96.0));
    // A block with the same `clear` goes below the float.
    let mut block = caption;
    block.layout.display = Display::Block;
    let rects = float_tree(&[(0, float), (0, block)]);
    assert_eq!(rects[2], (0.0, 72.0, 96.0, 96.0));
}

/// An empty inline box on no line is where an empty line would start beside the floats (Chromium 158 gives a line
/// its layout opportunity's offset; Edge 158, WPT CSS2 `new-fc-separates-from-float-4` and
/// `float-in-inline-anonymous-block-with-overflow-hidden`): after a 100 wide left float in a 300 wide block, 100 in.
#[test]
fn an_empty_inline_box_is_beside_the_floats() {
    use crate::flex::Float;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut block = float_block(Some(300.0), None, [0.0; 4]);
    block.strut = Some(Strut { font, style: SET });
    let mut float = float_block(Some(100.0), Some(50.0), [0.0; 4]);
    float.layout.float = Float::Left;
    let mut span = Style::default();
    span.layout.display = Display::Block;
    span.layout.inline = true;
    span.layout.position = crate::flex::Position::Static;
    span.strut = Some(Strut { font, style: SET });
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), block), insert(Some(1), float), insert(Some(1), span)],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[2], rects[3]), ((0.0, 0.0, 100.0, 50.0), (100.0, 0.0, 0.0, 0.0)));
}

/// A float after content in a run is anchored by the lines as the floats before it leave them (Chromium places each
/// float while it breaks the lines; Edge 158, WPT CSS2 `floats-137`). In an 80 wide block: "a", a 16 × 36 left
/// float, a 72 wide word, then left floats 8 × 36 and 8 × 90. The first float pushes the word down to 36, where the
/// second float fits beside it (72 + 8) and the third does not: it goes below that line, at 54, beside the second
/// (anchored by the lines broken without floats, on the line at 18, it went to 36 over the word).
#[test]
fn a_float_after_content_is_anchored_around_the_floats_before_it() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut word = |string: &str| {
        let mut style = text_leaf(Style::default(), font, &mut text, string);
        style.layout.display = Display::Block;
        style.layout.inline = true;
        style
    };
    let mut block = sized(80.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.position = Position::Static;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let float = |width: f64, height: f64| {
        let mut float = sized(width, height);
        float.layout.display = Display::Block;
        float.layout.float = Float::Left;
        float
    };
    let operations = [
        insert(None, block),
        insert(Some(0), word("a ")),
        insert(Some(0), float(16.0, 36.0)),
        insert(Some(0), word("aaaaaaaaa ")),
        insert(Some(0), float(8.0, 36.0)),
        insert(Some(0), float(8.0, 90.0)),
    ];
    let ids = apply(&mut document, &operations, &text);
    let rects = rects_of(&document, &ids);
    assert_eq!(
        (rects[2], rects[4], rects[5]),
        ((0.0, 0.0, 16.0, 36.0), (0.0, 36.0, 8.0, 36.0), (8.0, 54.0, 8.0, 90.0))
    );
    assert_eq!((rects[3].0, rects[3].1), (8.0, 37.0));
}

/// Clearance and collapsing margins as Chromium 158 has them (`block_layout_algorithm.cc`: `FinishInflow`,
/// `ComputeInflowPosition`, `FinishLayout`), as Edge 158 lays out WPT CSS2 `no-clearance-due-to-large-margin`,
/// `no-clearance-adjoining-opposite-float`, `margin-collapse-033` and `margin-collapse-clear-012`:
/// - a `clear: left` block with a 150 top margin, the first child of a block without border or padding, below a 100
///   high float: its margin takes it past the float, no clearance, and it collapses through its parent (both at 151,
///   under a 1 px padding);
/// - the same with a right float in an earlier sibling the margins collapse through: that float goes down with the
///   margin (to 168 after an 18 high block), not cleared by `clear: left`;
/// - an empty `clear: left` block after a 1 high float, then an empty block with a 99 top margin: the margins after
///   the clearance stay in their parent, 100 high;
/// - under a 1 px border, a 100 high float, an empty `clear: left` block with margins of 40 and 80, an empty block
///   with a 140 bottom margin: the second one is 40 below the float, the parent 201 high.
#[test]
fn clearance_counts_the_margins_that_adjoin_and_keeps_those_after_it() {
    use crate::flex::{Clear, Float};
    let float = |side: Float, width: f64, height: f64| {
        let mut style = float_block(Some(width), Some(height), [0.0; 4]);
        style.layout.float = side;
        style
    };
    let cleared = |top: f64, bottom: f64, height: Option<f64>| {
        let mut style = float_block(None, height, [top, 0.0, bottom, 0.0]);
        style.layout.clear = Clear::Left;
        style
    };
    let plain = || float_block(None, None, [0.0; 4]);
    let mut padded = plain();
    padded.layout.padding.top = Length::Points(1.0);
    let rects = float_tree(&[
        (0, float(Float::Left, 100.0, 100.0)),
        (0, padded),
        (2, plain()),
        (3, cleared(150.0, 0.0, Some(10.0))),
    ]);
    assert_eq!((rects[3].1, rects[4].1, rects[2].3), (151.0, 151.0, 161.0));
    let rects = float_tree(&[
        (0, float_block(None, Some(18.0), [0.0, 0.0, 16.0, 0.0])),
        (0, float(Float::Left, 10.0, 100.0)),
        (0, plain()),
        (3, plain()),
        (4, float(Float::Right, 10.0, 200.0)),
        (3, plain()),
        (6, cleared(150.0, 0.0, None)),
    ]);
    assert_eq!((rects[2].1, rects[3].1, rects[5].1, rects[7].1), (34.0, 168.0, 168.0, 168.0));
    let rects = float_tree(&[
        (0, float_block(Some(100.0), None, [0.0; 4])),
        (1, float(Float::Left, 10.0, 1.0)),
        (1, cleared(0.0, 0.0, None)),
        (1, float_block(None, None, [99.0, 0.0, 0.0, 0.0])),
    ]);
    assert_eq!((rects[1].3, rects[3].1), (100.0, 1.0));
    let mut bordered = float_block(Some(500.0), None, [0.0; 4]);
    bordered.layout.border.top = 1.0;
    let rects = float_tree(&[
        (0, bordered),
        (1, float(Float::Left, 100.0, 100.0)),
        (1, cleared(40.0, 80.0, None)),
        (1, float_block(None, None, [0.0, 0.0, 140.0, 0.0])),
        (0, float_block(None, Some(100.0), [0.0; 4])),
    ]);
    assert_eq!((rects[1].3, rects[3].1, rects[4].1, rects[5].1), (201.0, 101.0, 141.0, 201.0));
}

/// A column-wrap flex container's max-content width is its columns side by side (Edge 158, WPT css-flexbox
/// `intrinsic-size/col-wrap-001`): 100 tall, `width: max-content`, two 50 wide items of 100 base size make two columns:
/// 100 wide, the items at 0 and 50.
#[test]
fn a_column_wrap_container_is_as_wide_as_its_columns() {
    use crate::flex::{FlexDirection, FlexWrap, Position};
    let (mut document, _) = document();
    let mut root = sized(984.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = Style::default();
    container.layout.display = Display::Flex;
    container.layout.position = Position::Static;
    container.layout.direction = FlexDirection::Column;
    container.layout.wrap = FlexWrap::Wrap;
    container.layout.height = Length::Points(100.0);
    container.layout.width = Length::MaxContent;
    let item = || {
        let mut item = Style::default();
        item.layout.display = Display::Block;
        item.layout.width = Length::Points(50.0);
        item.layout.min_height = Length::Points(0.0);
        item.layout.basis = Length::Points(100.0);
        item.layout.shrink = 0.0;
        item
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), container),
            insert(Some(1), item()),
            insert(Some(1), item()),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].2, rects[2].0, rects[3].0), (100.0, 0.0, 50.0));
}

/// `align-self: normal` and `stretch` in a grid area (document ABI 24), as Edge 158 lays out WPT css-sizing
/// `aspect-ratio/grid-aspect-ratio-014`, `-028` and `-034`: an empty 1/1 box in a 100 × 100 area with
/// `justify-self: stretch` is 100 × 100; in a 200 × 100 one with `align-self: stretch`, 100 × 100 (its width from its
/// stretched height); a 2/1 box 100% wide with `align-self: stretch` 100 × 100 (stretched both ways); with `normal`
/// in both axes, a box with a ratio is stretched in width only, its height from its ratio (50 × 50 in a 50 × 100
/// area), unless it has a height of its own (`-001`: 100 high, 100 wide in a 984 wide area; a percentage only once
/// the rows are sized, `subgrid/.../row-auto-placed-subgrid-inherited-tracks-001`), and one without a ratio
/// fills the area.
#[test]
fn grid_items_with_a_ratio_stretch_only_when_told() {
    use crate::flex::{Justify, JustifyAlign};
    use crate::retained::{GridText, Label, grid_part};
    let lay_out = |columns: &str, rows: &str, item: Style| {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut parts = [Label::default(); grid_part::COUNT];
        for (part, string) in [
            (grid_part::TEMPLATE_COLUMNS, columns),
            (grid_part::TEMPLATE_ROWS, rows),
        ] {
            let start = text.len() as u32;
            text.push_str(string);
            parts[part] = Label {
                start,
                length: string.len() as u32,
            };
        }
        let mut grid = sized(984.0, 0.0);
        grid.layout.display = Display::Grid;
        grid.layout.height = Length::Auto;
        grid.layout.align_items = Align::Normal;
        grid.grid = Some(GridText { parts });
        let ids = apply(
            &mut document,
            &[insert(None, grid), insert(Some(0), item)],
            &text,
        );
        let rect = rects_of(&document, &ids)[1];
        (rect.2, rect.3)
    };
    let item = |ratio: Option<f64>| {
        let mut style = Style::default();
        style.layout.display = Display::Block;
        style.layout.aspect_ratio = ratio;
        style.layout.align_self = Align::Auto;
        style
    };
    let mut justified = item(Some(1.0));
    justified.layout.justify_self = JustifyAlign {
        value: Justify::Stretch,
        safe: false,
    };
    assert_eq!(lay_out("100px", "100px", justified), (100.0, 100.0));
    let mut aligned = item(Some(1.0));
    aligned.layout.align_self = Align::Stretch;
    assert_eq!(lay_out("200px", "100px", aligned), (100.0, 100.0));
    let mut wide = item(Some(2.0));
    wide.layout.align_self = Align::Stretch;
    wide.layout.width = Length::Percent(100.0);
    assert_eq!(lay_out("100px", "100px", wide), (100.0, 100.0));
    // `normal` stretches its width (it is not replaced), its height from its ratio (as Edge 158).
    assert_eq!(lay_out("100px", "100px", item(Some(1.0))), (100.0, 100.0));
    assert_eq!(lay_out("50px 50px", "100px", item(Some(1.0))), (50.0, 50.0));
    let mut high = item(Some(1.0));
    high.layout.height = Length::Points(100.0);
    assert_eq!(lay_out("984px", "", high), (100.0, 100.0));
    // 100% high in an automatic row: no height of its own while the row is sized, so as wide as its column.
    let mut full = item(Some(1.0));
    full.layout.height = Length::Percent(100.0);
    assert_eq!(lay_out("100px", "", full), (100.0, 100.0));
    assert_eq!(lay_out("100px", "100px", item(None)), (100.0, 100.0));
}

/// Writing modes (CSS Writing Modes 3) as Edge 158 lays them out: a vertical box lays its content out with its axes
/// turned (vertical-rl stacking blocks from the right); a box whose writing mode is not its parent's is a formatting
/// context of its own, sized in its parent's axes, its auto inline size fitting its content within its containing
/// block's block size; percentages and absolute insets stay physical, margins resolve against the inline size.
#[test]
fn writing_modes_lay_out_as_edge_does() {
    use crate::flex::{Position, WritingMode};
    let (rl, lr, tb) = (
        WritingMode::VerticalRl,
        WritingMode::VerticalLr,
        WritingMode::HorizontalTb,
    );
    let mode = |mut style: Style, mode: WritingMode| {
        style.layout.writing_mode = mode;
        style
    };
    let flex = |mut style: Style| {
        style.layout.display = Display::Flex;
        style
    };
    let points = |[top, right, bottom, left]: [f64; 4]| EdgeLengths {
        left: Length::Points(left),
        top: Length::Points(top),
        right: Length::Points(right),
        bottom: Length::Points(bottom),
    };
    let margins = |mut style: Style, edges: [f64; 4]| {
        style.layout.margin = points(edges);
        style
    };
    let absolute = |mut style: Style| {
        style.layout.position = Position::Absolute;
        style
    };
    let relative = |mut style: Style| {
        style.layout.position = Position::Relative;
        style
    };
    let c = Some(0);
    let mut percent = block_of(None, None);
    percent.layout.width = Length::Percent(10.0);
    percent.layout.height = Length::Percent(50.0);
    percent.layout.margin.top = Length::Percent(10.0);
    percent.layout.padding.left = Length::Percent(5.0);
    let mut padded = mode(block_of(Some(300.0), Some(200.0)), rl);
    padded.layout.padding = points([1.0, 2.0, 3.0, 4.0]);
    let mut wrap = flex(mode(block_of(Some(300.0), Some(100.0)), rl));
    wrap.layout.wrap = crate::flex::FlexWrap::Wrap;
    let mut column = flex(mode(block_of(Some(300.0), Some(100.0)), lr));
    column.layout.direction = crate::flex::FlexDirection::Column;
    let mut grows = mode(block_of(Some(50.0), None), lr);
    grows.layout.grow = 1.0;
    let mut grows_down = mode(block_of(None, Some(50.0)), lr);
    grows_down.layout.grow = 1.0;
    let mut inset = absolute(mode(block_of(Some(50.0), Some(60.0)), lr));
    inset.layout.inset = EdgeLengths {
        right: Length::Points(10.0),
        bottom: Length::Points(20.0),
        ..EdgeLengths::AUTO
    };
    let mut across = absolute(mode(block_of(None, Some(10.0)), lr));
    across.layout.inset = EdgeLengths {
        left: Length::Points(0.0),
        right: Length::Points(0.0),
        ..EdgeLengths::AUTO
    };
    let mut placed = absolute(mode(block_of(Some(50.0), Some(60.0)), rl));
    placed.layout.inset = EdgeLengths {
        top: Length::Points(10.0),
        left: Length::Points(20.0),
        ..EdgeLengths::AUTO
    };
    // Percentage padding (zero where 0).
    let edged = |mut style: Style, [top, right, bottom, left]: [f64; 4]| {
        let percent = |value: f64| {
            if value == 0.0 {
                Length::Points(0.0)
            } else {
                Length::Percent(value)
            }
        };
        style.layout.padding = EdgeLengths {
            left: percent(left),
            top: percent(top),
            right: percent(right),
            bottom: percent(bottom),
        };
        style
    };
    let mut shifted = relative(block_of(Some(100.0), Some(100.0)));
    shifted.layout.inset = EdgeLengths {
        left: Length::Points(15.0),
        ..EdgeLengths::AUTO
    };
    // Inline replaced content the host measures 15 wide and 13 tall.
    let mut image = mode(block_of(None, None), lr);
    image.content = Some(7);
    image.layout.inline = true;
    let mut half = mode(block_of(Some(20.0), None), rl);
    half.layout.height = Length::Percent(50.0);
    let mut shrink_root = mode(block_of(None, Some(200.0)), rl);
    shrink_root.layout.display = Display::FlowRoot;
    shrink_root.layout.inline = true;
    type Case = (&'static str, Vec<(Option<usize>, Style)>, Vec<[f64; 4]>);
    let cases: Vec<Case> = vec![
        (
            "vertical-rl blocks",
            vec![
                (None, mode(block_of(Some(300.0), Some(200.0)), rl)),
                (
                    c,
                    margins(
                        mode(block_of(Some(50.0), Some(100.0)), rl),
                        [0.0, 10.0, 0.0, 0.0],
                    ),
                ),
                (c, mode(block_of(Some(30.0), None), rl)),
                (c, margins(half, [5.0, 0.0, 0.0, 0.0])),
            ],
            vec![
                [0.0, 0.0, 300.0, 200.0],
                [240.0, 0.0, 50.0, 100.0],
                [210.0, 0.0, 30.0, 200.0],
                [190.0, 5.0, 20.0, 100.0],
            ],
        ),
        (
            "vertical-lr blocks",
            vec![
                (None, mode(block_of(Some(300.0), Some(200.0)), lr)),
                (
                    c,
                    margins(
                        mode(block_of(Some(50.0), Some(100.0)), lr),
                        [0.0, 0.0, 0.0, 10.0],
                    ),
                ),
                (c, mode(block_of(Some(30.0), None), lr)),
            ],
            vec![
                [0.0, 0.0, 300.0, 200.0],
                [10.0, 0.0, 50.0, 100.0],
                [60.0, 0.0, 30.0, 200.0],
            ],
        ),
        (
            "vertical-rl inline-block sized by its content",
            vec![
                (None, shrink_root),
                (c, mode(block_of(Some(50.0), Some(100.0)), rl)),
                (c, mode(block_of(Some(30.0), None), rl)),
            ],
            vec![
                [0.0, 0.0, 80.0, 200.0],
                [30.0, 0.0, 50.0, 100.0],
                [0.0, 0.0, 30.0, 200.0],
            ],
        ),
        (
            "orthogonal child in a horizontal block",
            vec![
                (None, block_of(Some(300.0), None)),
                (c, mode(block_of(None, Some(100.0)), rl)),
                (Some(1), mode(block_of(Some(40.0), None), rl)),
                (Some(1), mode(block_of(Some(20.0), None), rl)),
                (c, block_of(None, Some(10.0))),
            ],
            vec![
                [0.0, 0.0, 300.0, 110.0],
                [0.0, 0.0, 60.0, 100.0],
                [20.0, 0.0, 40.0, 100.0],
                [0.0, 0.0, 20.0, 100.0],
                [0.0, 100.0, 300.0, 10.0],
            ],
        ),
        (
            "vertical-lr flex row",
            vec![
                (None, flex(mode(block_of(Some(100.0), Some(200.0)), lr))),
                (c, grows_down),
                (c, mode(block_of(None, Some(30.0)), lr)),
            ],
            vec![
                [0.0, 0.0, 100.0, 200.0],
                [0.0, 0.0, 100.0, 170.0],
                [0.0, 170.0, 100.0, 30.0],
            ],
        ),
        (
            "vertical-rl margins collapse",
            vec![
                (None, mode(block_of(Some(300.0), Some(200.0)), rl)),
                (
                    c,
                    margins(mode(block_of(Some(50.0), None), rl), [0.0, 0.0, 0.0, 20.0]),
                ),
                (
                    c,
                    margins(mode(block_of(Some(50.0), None), rl), [0.0, 30.0, 0.0, 0.0]),
                ),
            ],
            vec![
                [0.0, 0.0, 300.0, 200.0],
                [250.0, 0.0, 50.0, 200.0],
                [170.0, 0.0, 50.0, 200.0],
            ],
        ),
        (
            "vertical-rl absolute boxes",
            vec![
                (None, relative(mode(block_of(Some(300.0), Some(200.0)), rl))),
                (c, absolute(mode(block_of(Some(50.0), Some(60.0)), rl))),
                (c, placed),
            ],
            vec![
                [0.0, 0.0, 300.0, 200.0],
                [250.0, 0.0, 50.0, 60.0],
                [20.0, 10.0, 50.0, 60.0],
            ],
        ),
        (
            "orthogonal box fits its content",
            vec![
                (None, block_of(Some(300.0), None)),
                (c, mode(block_of(None, None), rl)),
                (Some(1), mode(block_of(Some(40.0), Some(50.0)), rl)),
            ],
            vec![
                [0.0, 0.0, 300.0, 50.0],
                [0.0, 0.0, 40.0, 50.0],
                [0.0, 0.0, 40.0, 50.0],
            ],
        ),
        (
            "orthogonal box wider than the viewport",
            vec![
                (None, block_of(Some(300.0), None)),
                (c, mode(block_of(None, None), rl)),
                (Some(1), mode(block_of(Some(40.0), Some(2000.0)), rl)),
            ],
            vec![
                [0.0, 0.0, 300.0, 2000.0],
                [0.0, 0.0, 40.0, 2000.0],
                [0.0, 0.0, 40.0, 2000.0],
            ],
        ),
        (
            "orthogonal box in a definite height",
            vec![
                (None, block_of(Some(300.0), Some(200.0))),
                (c, mode(block_of(None, None), rl)),
                (Some(1), mode(block_of(Some(40.0), Some(50.0)), rl)),
            ],
            vec![
                [0.0, 0.0, 300.0, 200.0],
                [0.0, 0.0, 40.0, 50.0],
                [0.0, 0.0, 40.0, 50.0],
            ],
        ),
        (
            "horizontal boxes in vertical-rl",
            vec![
                (None, mode(block_of(Some(300.0), Some(200.0)), rl)),
                (c, mode(block_of(None, None), tb)),
                (Some(1), block_of(Some(50.0), Some(20.0))),
                (
                    c,
                    margins(mode(block_of(None, None), tb), [5.0, 6.0, 7.0, 8.0]),
                ),
                (Some(3), block_of(Some(500.0), Some(20.0))),
            ],
            vec![
                [0.0, 0.0, 300.0, 200.0],
                [250.0, 0.0, 50.0, 20.0],
                [250.0, 0.0, 50.0, 20.0],
                [-256.0, 5.0, 500.0, 20.0],
                [-256.0, 5.0, 500.0, 20.0],
            ],
        ),
        (
            "flex column in vertical-lr",
            vec![
                (None, column),
                (c, grows),
                (c, mode(block_of(Some(30.0), None), lr)),
            ],
            vec![
                [0.0, 0.0, 300.0, 100.0],
                [0.0, 0.0, 270.0, 100.0],
                [270.0, 0.0, 30.0, 100.0],
            ],
        ),
        (
            "wrapping flex row in vertical-rl",
            vec![
                (None, wrap),
                (c, mode(block_of(Some(20.0), Some(60.0)), rl)),
                (c, mode(block_of(Some(30.0), Some(60.0)), rl)),
                (c, mode(block_of(None, Some(30.0)), rl)),
            ],
            vec![
                [0.0, 0.0, 300.0, 100.0],
                [280.0, 0.0, 20.0, 60.0],
                [125.0, 0.0, 30.0, 60.0],
                [0.0, 60.0, 155.0, 30.0],
            ],
        ),
        (
            "orthogonal flex item",
            vec![
                (None, flex(block_of(Some(300.0), Some(100.0)))),
                (c, mode(block_of(None, None), rl)),
                (Some(1), mode(block_of(Some(40.0), Some(30.0)), rl)),
                (c, block_of(Some(20.0), None)),
            ],
            vec![
                [0.0, 0.0, 300.0, 100.0],
                [0.0, 0.0, 40.0, 100.0],
                [0.0, 0.0, 40.0, 30.0],
                [40.0, 0.0, 20.0, 100.0],
            ],
        ),
        (
            "vertical-rl percentages and padding",
            vec![(None, padded), (c, mode(percent, rl))],
            vec![[0.0, 0.0, 306.0, 204.0], [264.0, 21.0, 40.0, 100.0]],
        ),
        (
            "an orthogonal box's percentage padding, against its containing block's inline size",
            vec![
                (None, mode(block_of(Some(101.0), None), rl)),
                (
                    c,
                    flex(mode(edged(block_of(None, None), [0.0, 5.0, 0.0, 0.0]), rl)),
                ),
                (Some(1), edged(block_of(None, None), [0.0, 10.0, 0.0, 0.0])),
                (Some(2), shifted),
            ],
            vec![
                [0.0, 0.0, 101.0, 100.0],
                [-14.0, 0.0, 115.0, 100.0],
                [-14.0, 0.0, 110.0, 100.0],
                [1.0, 0.0, 100.0, 100.0],
            ],
        ),
        (
            "an image keeps its natural size in vertical-lr",
            vec![
                (None, mode(block_of(Some(300.0), Some(200.0)), lr)),
                (c, image),
            ],
            vec![[0.0, 0.0, 300.0, 200.0], [0.0, 0.0, 15.0, 13.0]],
        ),
        (
            "vertical-lr absolute insets",
            vec![
                (None, relative(mode(block_of(Some(300.0), Some(200.0)), lr))),
                (c, inset),
                (c, across),
            ],
            vec![
                [0.0, 0.0, 300.0, 200.0],
                [240.0, 120.0, 50.0, 60.0],
                [0.0, 0.0, 300.0, 10.0],
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (name, nodes, expected) in cases {
        let laid_out = lay_out(&nodes);
        if laid_out != expected {
            failures.push(format!("{name}: {laid_out:?}, Edge {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The principal writing mode (CSS Writing Modes 3 §8) as Edge 158 lays it out (WPT css-writing-modes
/// `background-position-vlr-003`, `wm-propagation-body-032`): a layout root that scrolls is a viewport, and its first
/// block the root element, which is not orthogonal in it. Its auto inline size fills the viewport's height, its
/// block size fits its content, and with blocks stacking from the right it starts at the viewport's right edge. In a
/// root that does not scroll the same box is an orthogonal one, as high as its content.
#[test]
fn a_viewport_takes_its_root_elements_writing_mode() {
    use crate::flex::{Overflow, Position, WritingMode};
    let block = |width: Option<f64>, height: Option<f64>, mode: WritingMode| {
        let mut style = sized(0.0, 0.0);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.layout.box_sizing = BoxSizing::ContentBox;
        style.layout.shrink = 1.0;
        style.layout.align_items = Align::Normal;
        style.layout.width = width.map_or(Length::Auto, Length::Points);
        style.layout.height = height.map_or(Length::Auto, Length::Points);
        style.layout.writing_mode = mode;
        style
    };
    let wide = std::cell::Cell::new(100.0);
    let lay_out = |mode: WritingMode, overflow: Overflow, sideways_height: Option<f64>| -> Vec<[f64; 4]> {
        let (mut document, _) = document();
        let mut viewport = block(Some(1000.0), Some(600.0), WritingMode::HorizontalTb);
        viewport.layout.overflow = overflow;
        viewport.layout.scrollbar_width = 15.0;
        let mut body = block(None, sideways_height, mode);
        let margin = Length::Points(8.0);
        body.layout.margin = EdgeLengths {
            left: margin,
            top: margin,
            right: margin,
            bottom: margin,
        };
        let ids = apply(
            &mut document,
            &[
                insert(None, viewport),
                insert(Some(0), block(None, None, mode)),
                insert(Some(1), body),
                insert(Some(2), block(Some(wide.get()), Some(50.0), mode)),
            ],
            "",
        );
        rects_of(&document, &ids)[1..]
            .iter()
            .map(|rect| [rect.0, rect.1, rect.2, rect.3])
            .collect()
    };
    assert_eq!(
        lay_out(WritingMode::VerticalLr, Overflow::Auto, None),
        [
            [0.0, 0.0, 116.0, 600.0],
            [8.0, 8.0, 100.0, 584.0],
            [8.0, 8.0, 100.0, 50.0]
        ]
    );
    assert_eq!(
        lay_out(WritingMode::VerticalRl, Overflow::Auto, None),
        [
            [884.0, 0.0, 116.0, 600.0],
            [892.0, 8.0, 100.0, 584.0],
            [892.0, 8.0, 100.0, 50.0]
        ]
    );
    // sideways-lr: lines run upwards, a body 180 high starts at the bottom (`block-flow-direction-slr-043`).
    assert_eq!(
        lay_out(WritingMode::SidewaysLr, Overflow::Auto, Some(180.0)),
        [
            [0.0, 0.0, 116.0, 600.0],
            [8.0, 412.0, 100.0, 180.0],
            [8.0, 542.0, 100.0, 50.0]
        ]
    );
    // Not a viewport: an orthogonal box, its inline size fitting its content.
    assert_eq!(
        lay_out(WritingMode::VerticalLr, Overflow::Visible, None),
        [
            [0.0, 0.0, 116.0, 66.0],
            [8.0, 8.0, 100.0, 50.0],
            [8.0, 8.0, 100.0, 50.0]
        ]
    );
    // The body filling the viewport's height is within it: no scrollbar (above). A root element wider than the
    // viewport overflows its left edge when its blocks stack from the right, and the viewport scrolls to it: a
    // horizontal scrollbar takes 15 of the height.
    wide.set(1200.0);
    assert_eq!(
        lay_out(WritingMode::VerticalRl, Overflow::Auto, None),
        [
            [-216.0, 0.0, 1216.0, 585.0],
            [-208.0, 8.0, 1200.0, 569.0],
            [-208.0, 8.0, 1200.0, 50.0]
        ]
    );
    assert_eq!(
        lay_out(WritingMode::VerticalLr, Overflow::Auto, None),
        [
            [0.0, 0.0, 1216.0, 585.0],
            [8.0, 8.0, 1200.0, 569.0],
            [8.0, 8.0, 1200.0, 50.0]
        ]
    );
}

/// An orthogonal box's available inline size (CSS Writing Modes 3 §7.3.1) as Edge 158 gives it: its containing
/// block's block size less its own margins, else the initial containing block's (the layout root's) within its
/// parent's fixed maximum block size; its percentage inline size resolves against the same (WPT css-writing-modes
/// `sizing-orthog-vlr-in-htb-001`, `sizing-orthogonal-percentage-margin-001`, `sizing-orthog-prct-vlr-in-htb-001`,
/// `available-size-001`, `two-levels-of-orthogonal-flows-percentage`).
#[test]
fn an_orthogonal_box_fits_the_room_edge_gives_it() {
    use crate::flex::WritingMode;
    let mode = |mut style: Style, mode: WritingMode| {
        style.layout.writing_mode = mode;
        style
    };
    let lr = WritingMode::VerticalLr;
    // A word of a vertical line: 10 across, `length` along.
    let word = |length: f64| {
        let mut style = mode(block_of(Some(10.0), Some(length)), lr);
        style.layout.display = Display::FlowRoot;
        style.layout.inline = true;
        style
    };
    let c = Some(0);
    let words = |count: usize, length: f64| -> Vec<(Option<usize>, Style)> {
        (0..count).map(|_| (Some(1), word(length))).collect()
    };
    // Five words of 200 in an auto height: the root's 600 holds three a line.
    let mut nodes = vec![
        (None, block_of(Some(300.0), None)),
        (c, mode(block_of(None, None), lr)),
    ];
    nodes.extend(words(5, 200.0));
    let rects = lay_out(&nodes);
    assert_eq!(rects[1][3], 600.0, "the initial containing block's height: {rects:?}");
    assert_eq!(rects[5][1], 0.0, "the fourth word starts a line: {rects:?}");
    // Margins of 10% of the containing block's width (500) leave 100 of its 200.
    let mut margined = mode(block_of(None, None), lr);
    margined.layout.margin = EdgeLengths {
        left: Length::Percent(10.0),
        top: Length::Percent(10.0),
        right: Length::Percent(10.0),
        bottom: Length::Percent(10.0),
    };
    let mut nodes = vec![(None, block_of(Some(500.0), Some(200.0))), (c, margined)];
    nodes.extend(words(3, 60.0));
    let rects = lay_out(&nodes);
    assert_eq!(rects[1][..2], [50.0, 50.0], "{rects:?}");
    assert_eq!(rects[1][3], 100.0, "200 less the margins: {rects:?}");
    // A percentage inline size in an auto height resolves against the root's.
    let mut half = mode(block_of(None, None), lr);
    half.layout.height = Length::Percent(50.0);
    let mut nodes = vec![(None, block_of(Some(300.0), None)), (c, half)];
    nodes.extend(words(5, 200.0));
    let rects = lay_out(&nodes);
    assert_eq!(rects[1][3], 300.0, "{rects:?}");
    // The parent's fixed maximum height bounds the fallback.
    let mut capped = block_of(Some(300.0), None);
    capped.layout.max_height = Length::Points(400.0);
    let mut nodes = vec![(None, capped), (c, mode(block_of(None, None), lr))];
    nodes.extend(words(5, 200.0));
    let rects = lay_out(&nodes);
    assert_eq!(rects[1][3], 400.0, "{rects:?}");
    // Two levels: a horizontal box in a vertical one of an auto block size takes half the root's width.
    let mut inner = block_of(None, Some(20.0));
    inner.layout.width = Length::Percent(50.0);
    let rects = lay_out(&[
        (None, block_of(None, None)),
        (c, mode(block_of(None, None), WritingMode::VerticalRl)),
        (Some(1), inner),
    ]);
    assert_eq!(rects[2][2..], [500.0, 20.0], "{rects:?}");
    assert_eq!(rects[1][2..], [500.0, 20.0], "{rects:?}");
    // A scrolling root: the page overflows downwards, and the vertical scrollbar it gets takes nothing of the
    // height the orthogonal box falls back on (WPT `sizing-orthog-vlr-in-htb-001`: 1000 high in a 1000 high window).
    let (mut document, _) = document();
    let mut page = block_of(Some(1000.0), Some(600.0));
    page.layout.overflow = Overflow::Auto;
    page.layout.scrollbar_width = 15.0;
    let mut body = block_of(None, None);
    body.layout.margin.top = Length::Points(100.0);
    let mut operations = vec![
        insert(None, page),
        insert(Some(0), body),
        insert(Some(1), mode(block_of(None, None), lr)),
    ];
    operations.extend((0..5).map(|_| insert(Some(2), word(200.0))));
    let ids = apply(&mut document, &operations, "");
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].2, rects[2].3), (985.0, 600.0), "{rects:?}");
    // A float around such a box is as wide as the two lines the root's 600 give it.
    let mut float = block_of(None, None);
    float.layout.float = crate::flex::Float::Left;
    let mut nodes = vec![(None, float), (c, mode(block_of(None, None), lr))];
    nodes.extend(words(5, 200.0));
    let rects = lay_out(&nodes);
    assert_eq!((rects[0][2], rects[1][3]), (rects[1][2], 600.0), "{rects:?}");
    // An inline-block's baseline is its last line's, not the bottom margin edge of an orthogonal scroll container
    // after it (WPT `baseline-with-orthogonal-flow-001`): the word beside it sits on that line.
    let horizontal_word = || {
        let mut style = block_of(Some(10.0), Some(10.0));
        style.layout.display = Display::FlowRoot;
        style.layout.inline = true;
        style
    };
    let mut inline_block = block_of(None, None);
    inline_block.layout.display = Display::FlowRoot;
    inline_block.layout.inline = true;
    let mut clipped = mode(block_of(Some(18.0), Some(24.0)), WritingMode::VerticalRl);
    clipped.layout.overflow = Overflow::Hidden;
    let rects = lay_out(&[
        (None, block_of(Some(300.0), None)),
        (c, inline_block),
        (Some(1), horizontal_word()),
        (Some(1), clipped),
        (c, horizontal_word()),
    ]);
    assert_eq!((rects[1][1], rects[4][1]), (0.0, 0.0), "{rects:?}");
    assert_eq!(rects[1][3], 34.0, "{rects:?}");
}

/// A grid item whose writing mode is across its grid's (Chromium's `ContributionSizeForGridItem`): its block size is
/// along the columns, so its column takes the block size it has at the inline size its rows give it, and its rows take
/// its own min-content and max-content inline sizes. As Edge 158 sizes WPT css-grid
/// `layout-algorithm/grid-relayout-orthogonal-items-same-result-001` (rows of one length), `grid-item-sizing-
/// orthogonal-flows-001` (rows sized in the grid's height) and `grid-intrinsic-size-with-orthogonal-items` (an
/// inline grid's own width).
#[test]
fn an_orthogonal_grid_item_sizes_its_column_from_its_rows() {
    use crate::flex::{Position, WritingMode};
    use crate::retained::grid_part;
    let block = |width: Option<f64>, height: Option<f64>| {
        let mut style = sized(0.0, 0.0);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.layout.box_sizing = BoxSizing::ContentBox;
        style.layout.shrink = 1.0;
        style.layout.align_items = Align::Normal;
        style.layout.width = width.map_or(Length::Auto, Length::Points);
        style.layout.height = height.map_or(Length::Auto, Length::Points);
        style
    };
    // A vertical item around `count` inline-blocks, each `across` wide and `along` high: a line of them is `across`
    // wide, and they are `along` apart down it.
    let lay_out = |grid: Style, text: &str, count: usize, (across, along): (f64, f64)| {
        let (mut document, _) = document();
        let mut item = block(None, None);
        item.layout.writing_mode = WritingMode::VerticalLr;
        let mut word = block(Some(across), Some(along));
        word.layout.display = Display::FlowRoot;
        let mut operations = vec![
            insert(None, block(Some(1000.0), Some(600.0))),
            insert(Some(0), grid),
            insert(Some(1), item),
        ];
        for _ in 0..count {
            operations.push(insert(Some(2), inline_level(word)));
        }
        let ids = apply(&mut document, &operations, text);
        let rects = rects_of(&document, &ids);
        (rects[1], rects[2])
    };
    let grid = |text: &mut String, width: Option<f64>, height: Option<f64>, columns: &str, rows: &str| {
        let mut grid = block(width, height);
        grid.layout.display = Display::Grid;
        grid.layout.justify_content = flex::JustifyContent::FlexStart;
        grid.grid = grid_text(
            text,
            &[
                (grid_part::TEMPLATE_COLUMNS, columns),
                (grid_part::TEMPLATE_ROWS, rows),
            ],
        );
        grid
    };
    // Rows of one length: two 30 high words do not fit down a 50 high row, so two lines of 25 make the column 50.
    let mut text = String::new();
    let fixed = grid(&mut text, Some(300.0), None, "auto", "50px");
    assert_eq!(
        lay_out(fixed, &text, 2, (25.0, 30.0)).1,
        (0.0, 0.0, 50.0, 50.0)
    );
    // A row between the item's min-content (30) and max-content (90) inline sizes takes the grid's 80, where the
    // three words make two lines: the column is sized again once the row is.
    let mut text = String::new();
    let sizes = "minmax(min-content, max-content)";
    let mut high = grid(&mut text, Some(300.0), Some(80.0), sizes, sizes);
    high.layout.align_items = Align::FlexStart;
    assert_eq!(
        lay_out(high, &text, 3, (10.0, 30.0)).1,
        (0.0, 0.0, 20.0, 80.0)
    );
    // An inline grid's own width: its rows are sized in its height (60) before its column is, two lines again.
    let mut text = String::new();
    let inline = inline_level(grid(&mut text, None, Some(60.0), "", ""));
    let (grid, item) = lay_out(inline, &text, 3, (10.0, 30.0));
    assert_eq!((grid.2, grid.3), (20.0, 60.0));
    assert_eq!((item.2, item.3), (20.0, 60.0));
}

/// A replaced grid item keeps its natural size under `normal` in both axes, and fills its area in an axis with an
/// explicit `stretch` (CSS Grid 2 §6.2; Chromium's `AxisEdgeFromItemPosition` in `grid_item.cc`: `normal` is
/// fit-content for a replaced item). As Edge 158 lays out WPT css-grid
/// `alignment/grid-item-no-aspect-ratio-stretch-1`: an `<svg>` in a 350 by 250 area is 300 by 150, 300 by 250 with
/// `align-self: stretch`, 350 by 150 with `justify-self: stretch`.
#[test]
fn a_replaced_grid_item_is_stretched_by_stretch_only() {
    use crate::flex::{Justify, JustifyAlign, Position};
    use crate::retained::grid_part;
    // Replaced content the host measures 15 wide and 13 tall.
    let lay_out = |align: Align, justify: Justify| {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut grid = sized(350.0, 250.0);
        grid.layout.display = Display::Grid;
        grid.layout.align_items = Align::Normal;
        grid.layout.justify_content = flex::JustifyContent::Stretch;
        grid.grid = grid_text(
            &mut text,
            &[
                (grid_part::TEMPLATE_COLUMNS, "100%"),
                (grid_part::TEMPLATE_ROWS, "100%"),
            ],
        );
        let mut image = Style {
            content: Some(7),
            ..Style::default()
        };
        image.layout.display = Display::Block;
        image.layout.position = Position::Static;
        image.layout.replaced = true;
        image.layout.align_self = align;
        image.layout.justify_self = JustifyAlign {
            value: justify,
            safe: false,
        };
        let ids = apply(
            &mut document,
            &[insert(None, grid), insert(Some(0), image)],
            &text,
        );
        let rect = rects_of(&document, &ids)[1];
        (rect.2, rect.3)
    };
    assert_eq!(lay_out(Align::Auto, Justify::Auto), (15.0, 13.0));
    assert_eq!(lay_out(Align::Stretch, Justify::Auto), (15.0, 250.0));
    assert_eq!(lay_out(Align::Auto, Justify::Stretch), (350.0, 13.0));
    assert_eq!(lay_out(Align::Stretch, Justify::Stretch), (350.0, 250.0));
}

/// What an emulated DOM reads of the layout (document ABI 26): a box where it is drawn in a scrolled container, its
/// offset parent and offsets as laid out, its client and scroll sizes, used auto margins, and nothing for a node
/// without a box.
#[test]
fn boxes_read_as_the_cssom_view_reads_them() {
    use crate::flex::Position;
    use crate::retained::{NodeBoxes, box_flags};
    let points = |value: f64| Length::Points(value);
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut scroller = sized(200.0, 100.0);
    scroller.layout.display = Display::Block;
    scroller.layout.margin.left = points(10.0);
    scroller.layout.border = edges(2.0);
    scroller.layout.padding = EdgeLengths {
        left: points(5.0),
        top: points(5.0),
        right: points(5.0),
        bottom: points(5.0),
    };
    scroller.layout.overflow = Overflow::Hidden;
    let mut content = sized(300.0, 400.0);
    content.layout.display = Display::Block;
    content.layout.position = Position::Static;
    let mut hidden = content;
    hidden.layout.display = Display::None;
    let mut centered = sized(100.0, 10.0);
    centered.layout.display = Display::Block;
    centered.layout.margin.left = Length::Auto;
    centered.layout.margin.right = Length::Auto;
    let mut fixed = sized(20.0, 20.0);
    fixed.layout.position = Position::Fixed;
    let (mut document, _) = document();
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), scroller),
            insert(Some(1), content),
            insert(Some(1), hidden),
            insert(Some(0), centered),
            insert(Some(0), fixed),
        ],
        "",
    );
    let scrolled = document.set_scroll(ids[1], 30.0, 40.0).unwrap().unwrap();
    assert_eq!(
        (scrolled.x, scrolled.y, scrolled.max_x, scrolled.max_y),
        (30.0, 40.0, 114.0, 314.0)
    );
    let boxes = |index: usize| document.node_boxes(ids[index]).unwrap();
    let rect = |boxes: NodeBoxes| {
        let rect = boxes.border_box;
        (rect.x, rect.y, rect.width, rect.height)
    };

    let container = boxes(1);
    assert_eq!(container.flags, box_flags::LAID_OUT | box_flags::SCROLLS);
    assert_eq!(rect(container), (10.0, 0.0, 200.0, 100.0));
    assert_eq!(
        (
            container.margin.left,
            container.border.top,
            container.padding.right
        ),
        (10.0, 2.0, 5.0)
    );
    assert_eq!(container.client, (196.0, 96.0));
    assert_eq!(container.scroll_size, (310.0, 410.0));
    assert_eq!(container.scroll, (30.0, 40.0));
    assert_eq!(container.offset_parent, Some(ids[0]));
    assert_eq!(container.offset, (10.0, 0.0));

    // Drawn where the scroll moved it; its offsets as laid out, from its positioned container's padding edge.
    let inner = boxes(2);
    assert_eq!(inner.flags, box_flags::LAID_OUT);
    assert_eq!(rect(inner), (17.0 - 30.0, 7.0 - 40.0, 300.0, 400.0));
    assert_eq!(inner.offset_parent, Some(ids[1]));
    assert_eq!(inner.offset, (5.0, 5.0));
    assert_eq!(
        (inner.client, inner.scroll_size),
        ((300.0, 400.0), (300.0, 400.0))
    );

    assert_eq!(boxes(3), NodeBoxes::default());
    // Auto margins as the layout distributed them.
    let middle = boxes(4);
    assert_eq!((middle.margin.left, middle.margin.right), (450.0, 450.0));
    assert_eq!(rect(middle).0, 450.0);
    let pinned = boxes(5);
    assert_eq!(pinned.flags, box_flags::LAID_OUT | box_flags::FIXED);
    assert_eq!(pinned.offset_parent, None);
    places_as_boxes(&document, &ids);

    // A removed node is no longer live.
    apply(
        &mut document,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(ids[3]),
        }],
        "",
    );
    assert_eq!(document.node_boxes(ids[3]), None);
    assert_eq!(document.node_place(ids[3], &mut WaysUp::default()), None);
}

/// The place alone of each node is the boxes' own, whatever was read before it: alone, down the tree, and up it.
#[track_caller]
fn places_as_boxes(document: &UiDocument, ids: &[NodeId]) {
    let (mut down, mut up) = (WaysUp::default(), WaysUp::default());
    let check = |index: usize, ways: &mut WaysUp, order: &str| {
        let (all, place) = (document.node_boxes(ids[index]).unwrap(), document.node_place(ids[index], ways).unwrap());
        assert_eq!(
            (place.flags, place.border_box, place.drawn_box, place.border, place.client),
            (all.flags, all.border_box, all.drawn_box, all.border, all.client),
            "box {index}, {order}"
        );
    };
    for index in 0..ids.len() {
        check(index, &mut WaysUp::default(), "alone");
        check(index, &mut down, "down");
        check(ids.len() - 1 - index, &mut up, "up");
    }
}

/// Trees of boxes in the flow, absolute, fixed, scrolled, transformed, hidden and without a box of their own: a place
/// read after others is the one read alone.
#[test]
fn a_place_read_after_others_is_the_one_read_alone() {
    use crate::flex::Position;
    use crate::retained::Transform;
    let mut seeded = Seeded(0x91ace);
    let mut scrolled = 0;
    for _ in 0..200 {
        let (mut document, _) = document();
        let mut operations = vec![insert(None, static_block(400.0, 400.0))];
        for index in 1..40_usize {
            let mut style = static_block(20.0 + seeded.next(0, 100) as f64, 10.0 + seeded.next(0, 60) as f64);
            style.layout.position = match seeded.next(0, 10) {
                0 => Position::Absolute,
                1 => Position::Fixed,
                2 | 3 => Position::Relative,
                _ => Position::Static,
            };
            style.layout.inset.left = Length::Points(seeded.next(0, 9) as f64);
            if seeded.next(0, 3) == 0 {
                style.layout.overflow = Overflow::Hidden;
            }
            match seeded.next(0, 12) {
                0 => style.transform = Some(Transform { a: 2.0, d: 2.0, e: 5.0, ..Transform::IDENTITY }),
                1 => style.layout.display = Display::None,
                2 => style.layout.display = Display::Contents,
                _ => {}
            }
            // (Mostly deep: the last few boxes hold the next.)
            operations.push(insert(Some(index - 1 - seeded.next(0, index.min(4) as u64) as usize), style));
        }
        let ids = apply(&mut document, &operations, "");
        for &id in &ids {
            if seeded.next(0, 2) == 0 && matches!(document.set_scroll(id, 7.0, seeded.next(1, 31) as f64), Ok(Some(_))) {
                scrolled += 1;
            }
        }
        places_as_boxes(&document, &ids);
    }
    assert!(scrolled > 200, "{scrolled} boxes scrolled");
}

/// What overflows a box that is no scroll container counts in its scroll size, without its end padding, up to a box that
/// clips it (measured in Chromium 149: `scrollWidth` and `scrollHeight`).
#[test]
fn what_overflows_a_visible_box_counts_in_its_scroll_size() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut visible = sized(200.0, 100.0);
    visible.layout.display = Display::Block;
    visible.layout.border = edges(2.0);
    visible.layout.padding = EdgeLengths {
        left: Length::Points(5.0),
        top: Length::Points(5.0),
        right: Length::Points(5.0),
        bottom: Length::Points(5.0),
    };
    let mut content = sized(300.0, 400.0);
    content.layout.display = Display::Block;
    content.layout.position = crate::flex::Position::Static;
    let mut clipping = visible;
    clipping.layout.overflow = Overflow::Hidden;
    let (mut document, _) = document();
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), visible),
            insert(Some(1), content),
            insert(Some(0), clipping),
            insert(Some(3), content),
        ],
        "",
    );
    let sizes = |index: usize| document.node_boxes(ids[index]).map(|boxes| (boxes.client, boxes.scroll_size)).unwrap();
    assert_eq!(sizes(1), ((196.0, 96.0), (305.0, 405.0)));
    assert_eq!(sizes(3), ((196.0, 96.0), (310.0, 410.0)));
    // (The visible box's 400 from 7 down, more than the clipping one's 100 from 100 down.)
    assert_eq!(sizes(0), ((1000.0, 600.0), (1000.0, 600.0)));
    // Nothing of it scrolls.
    let state = document.scroll(ids[1]).unwrap();
    assert_eq!((state.max_x, state.max_y), (0.0, 0.0));
}

/// A transformed box is read where it is drawn (document ABI 37), as Edge 158's `getBoundingClientRect` gives it: moved,
/// scaled about its centre, turned (the bounds of its corners), inside a translated box, and inside a box that scrolls
/// inside a scaled one (the scroll first, the scale about the outer box after). Its offsets stay as laid out.
#[test]
fn transformed_boxes_read_where_they_are_drawn() {
    use crate::flex::Position;
    use crate::retained::Transform;
    let block = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style
    };
    let mut root = block(1000.0, 600.0);
    root.layout.position = Position::Relative;
    // translate(30px, 40px)
    let mut moved = block(100.0, 50.0);
    moved.transform = Some(Transform { e: 30.0, f: 40.0, ..Transform::IDENTITY });
    // scale(2) about the centre: x' = 2 x - w / 2, y' = 2 y - h / 2.
    let mut scaled = block(100.0, 50.0);
    scaled.transform = Some(Transform { a: 2.0, d: 2.0, ew: -0.5, fh: -0.5, ..Transform::IDENTITY });
    // rotate(45deg) about the centre.
    let (sin, cos) = std::f64::consts::FRAC_PI_4.sin_cos();
    let mut turned = block(100.0, 100.0);
    turned.transform = Some(Transform {
        a: cos,
        b: sin,
        c: -sin,
        d: cos,
        ew: 0.5 - 0.5 * cos,
        eh: 0.5 * sin,
        fw: -0.5 * sin,
        fh: 0.5 - 0.5 * cos,
        ..Transform::IDENTITY
    });
    // translate(0, 100px) around a box translated (5px, 5px) itself.
    let mut outer = block(300.0, 100.0);
    outer.transform = Some(Transform { f: 100.0, ..Transform::IDENTITY });
    let mut inner = block(100.0, 50.0);
    inner.transform = Some(Transform { e: 5.0, f: 5.0, ..Transform::IDENTITY });
    // scale(0.5) about its top left corner, around a box that scrolls.
    let mut shrunk = block(300.0, 200.0);
    shrunk.transform = Some(Transform { a: 0.5, d: 0.5, ..Transform::IDENTITY });
    let mut scroller = block(200.0, 100.0);
    scroller.layout.overflow = Overflow::Hidden;
    let (mut document, _) = document();
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), moved),
            insert(Some(0), scaled),
            insert(Some(0), turned),
            insert(Some(0), outer),
            insert(Some(4), inner),
            insert(Some(0), shrunk),
            insert(Some(6), scroller),
            insert(Some(7), block(100.0, 150.0)),
            insert(Some(7), block(100.0, 50.0)),
            insert(Some(7), block(100.0, 300.0)),
        ],
        "",
    );
    document.set_scroll(ids[7], 0.0, 100.0).unwrap().unwrap();
    let round = |value: f64| (value * 100.0).round() / 100.0;
    let rect = |index: usize| {
        let rect = document.node_boxes(ids[index]).unwrap().drawn_box;
        (round(rect.x), round(rect.y), round(rect.width), round(rect.height))
    };
    let laid = |index: usize| {
        let rect = document.node_boxes(ids[index]).unwrap().border_box;
        (rect.x, rect.y, rect.width, rect.height)
    };
    // The border box stays as laid out (offsetWidth, ResizeObserver), the scroll offsets counted.
    assert_eq!(laid(2), (0.0, 50.0, 100.0, 50.0));
    assert_eq!(laid(3), (0.0, 100.0, 100.0, 100.0));
    assert_eq!(laid(9), (0.0, 350.0, 100.0, 50.0));
    // The root and what nothing transforms: the border box itself.
    let root = document.node_boxes(ids[0]).unwrap();
    assert_eq!(root.drawn_box, root.border_box);
    assert_eq!(rect(1), (30.0, 40.0, 100.0, 50.0));
    assert_eq!(rect(2), (-50.0, 25.0, 200.0, 100.0));
    assert_eq!(rect(3), (-20.71, 79.29, 141.42, 141.42));
    assert_eq!(rect(4), (0.0, 300.0, 300.0, 100.0));
    assert_eq!(rect(5), (5.0, 305.0, 100.0, 50.0));
    assert_eq!(rect(6), (0.0, 300.0, 150.0, 100.0));
    assert_eq!(rect(7), (0.0, 300.0, 100.0, 50.0));
    // Laid out at 450, scrolled up 100 in its box, then halved about the outer box's corner at 300.
    assert_eq!(rect(9), (0.0, 325.0, 50.0, 25.0));
    // Offsets ignore transformations.
    let moved = document.node_boxes(ids[1]).unwrap();
    assert_eq!((moved.offset, moved.client), ((0.0, 0.0), (100.0, 50.0)));
    // From the root (its parent is static), as laid out: not moved 100 + 5 down.
    assert_eq!(document.node_boxes(ids[5]).unwrap().offset, (0.0, 200.0));
}

/// Hostile transformations (audit of 2026-11-25, F5, for the drawn box): finite ones compose to infinities through a
/// deep tree, and a scale of 0 after one makes 0 times infinity. The drawn box stays finite, within the limit, never NaN;
/// the border box stays as laid out.
#[test]
fn hostile_transformations_keep_the_drawn_box_finite() {
    // Deep trees: on a stack of the size the depth limit is held to, 1 MiB in release (the hosts' bound) and
    // 4 MiB in debug, whose frames went past a test thread's 2 MiB on main 3fdc464.
    let size = if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 };
    let worker = std::thread::Builder::new().stack_size(size).spawn(deep_hostile_transformations_keep_the_drawn_box_finite).unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

fn deep_hostile_transformations_keep_the_drawn_box_finite() {
    use crate::flex::Position;
    use crate::retained::{DRAWN_LIMIT, Transform};
    let block = |transform: Option<Transform>| {
        let mut style = sized(10.0, 10.0);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.transform = transform;
        style
    };
    let huge = Transform { a: 1e300, d: 1e300, e: 1e300, f: -1e300, ..Transform::IDENTITY };
    let flat = Transform { a: 0.0, b: 0.0, c: 0.0, d: 0.0, ..Transform::IDENTITY };
    let turned = Transform { a: f64::MAX, b: -f64::MAX, c: f64::MAX, d: f64::MAX, ..Transform::IDENTITY };
    let (mut document, _) = document();
    let mut operations = vec![insert(None, block(None))];
    // 120 levels each scaled by 1e300, then one flattened to a point and a turned one inside it.
    for level in 0..120 {
        operations.push(insert(Some(level), block(Some(huge))));
    }
    operations.push(insert(Some(120), block(Some(flat))));
    operations.push(insert(Some(121), block(Some(turned))));
    operations.push(insert(Some(122), block(None)));
    let ids = apply(&mut document, &operations, "");
    for (index, id) in ids.iter().enumerate() {
        let boxes = document.node_boxes(*id).unwrap();
        let drawn = boxes.drawn_box;
        for value in [drawn.x, drawn.y, drawn.width, drawn.height] {
            assert!(value.is_finite(), "node {index}: {drawn:?}");
        }
        assert!(drawn.x.abs() <= DRAWN_LIMIT && drawn.y.abs() <= DRAWN_LIMIT, "node {index}: {drawn:?}");
        assert!(drawn.width >= 0.0 && drawn.height >= 0.0, "node {index}: {drawn:?}");
        assert_eq!((boxes.border_box.width, boxes.border_box.height), (10.0, 10.0));
    }
}

/// Each step of the way to the drawn box is kept within the limit, NaN as 0 (audit of 2026-11-25, mutants C01, C03,
/// C08): a box pushed to the limit, then through a transformation that makes infinity less infinity of it, reads 0; one
/// pushed past the limit by the outermost box's transformation (no step after it to bound it) stays at the limit; one at
/// the limit moved further by the scroll of the box around it (200 past -1e18) stays at the limit. Its edges are what is
/// bounded (F4): from one limit to the other, it is twice the limit wide.
#[test]
fn every_step_of_the_drawn_box_stays_within_the_limit() {
    use crate::retained::{DRAWN_LIMIT, Transform};
    let block = |width: f64, height: f64, transform: Option<Transform>| {
        let mut style = static_block(width, height);
        style.transform = transform;
        style
    };
    // Each corner of a box at 0, 0 sent past 1e300 (to the limit).
    let push = Transform { a: 1e300, d: 1e300, e: 1e300, f: 1e300, ..Transform::IDENTITY };
    // x' = MAX x - MAX y: at (1e18, 1e18), infinity less infinity.
    let cancel = Transform { a: f64::MAX, b: f64::MAX, c: -f64::MAX, d: -f64::MAX, ..Transform::IDENTITY };
    let drawn_of = |document: &UiDocument, id: NodeId| {
        let r = document.node_boxes(id).unwrap().drawn_box;
        (r.x, r.y, r.width, r.height)
    };
    let fresh = || document().0;
    let mut document = fresh();
    let ids = apply(
        &mut document,
        &[insert(None, block(100.0, 100.0, None)), insert(Some(0), block(10.0, 10.0, Some(cancel))), insert(Some(1), block(10.0, 10.0, Some(push))), insert(Some(2), block(10.0, 10.0, None))],
        "",
    );
    assert_eq!(drawn_of(&document, ids[3]), (0.0, 0.0, 0.0, 0.0), "infinity less infinity");
    assert_eq!(drawn_of(&document, ids[2]), (0.0, 0.0, 0.0, 0.0), "infinity less infinity");

    let mut document = fresh();
    let huge = Transform { a: 1e300, d: 1e300, ..Transform::IDENTITY };
    let ids = apply(
        &mut document,
        &[insert(None, block(100.0, 100.0, Some(huge))), insert(Some(0), block(10.0, 10.0, Some(push))), insert(Some(1), block(10.0, 10.0, None))],
        "",
    );
    for index in 1..3 {
        assert_eq!(drawn_of(&document, ids[index]), (DRAWN_LIMIT, DRAWN_LIMIT, 0.0, 0.0), "outermost, node {index}");
    }

    let mut document = fresh();
    let mut scroller = block(100.0, 100.0, None);
    scroller.layout.overflow = Overflow::Hidden;
    let down = Transform { f: -1e300, ..Transform::IDENTITY };
    let ids = apply(
        &mut document,
        &[insert(None, block(100.0, 100.0, None)), insert(Some(0), scroller), insert(Some(1), block(10.0, 300.0, Some(down)))],
        "",
    );
    document.set_scroll(ids[1], 0.0, 200.0).unwrap().unwrap();
    assert_eq!(drawn_of(&document, ids[2]), (0.0, -DRAWN_LIMIT, 10.0, 0.0), "scrolled at the limit");

    // The edges are what is bounded (audit F4): a box whose corners go to both limits is twice the limit wide and high,
    // its right and bottom edges at the limit.
    let mut document = fresh();
    let spread = Transform { a: 1e300, d: 1e300, e: -5e300, f: -5e300, ..Transform::IDENTITY };
    let ids = apply(&mut document, &[insert(None, block(100.0, 100.0, None)), insert(Some(0), block(10.0, 10.0, Some(spread)))], "");
    assert_eq!(drawn_of(&document, ids[1]), (-DRAWN_LIMIT, -DRAWN_LIMIT, 2.0 * DRAWN_LIMIT, 2.0 * DRAWN_LIMIT), "both limits");
}

/// The deepest box the core lays out (127 ancestors) is read through the root's transformation: the walk up goes the
/// whole depth (audit of 2026-11-25, mutant C05: 64 ancestors only).
#[test]
fn the_deepest_box_is_read_through_the_roots_transformation() {
    use crate::retained::Transform;
    // On a stack of its own: the layout recurses once per level.
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| {
            let (mut document, _) = document();
            let mut root = static_block(10.0, 10.0);
            root.transform = Some(Transform { e: 1000.0, f: 2000.0, ..Transform::IDENTITY });
            let mut operations = vec![insert(None, root)];
            for level in 0..127 {
                operations.push(insert(Some(level), static_block(10.0, 10.0)));
            }
            let ids = apply(&mut document, &operations, "");
            assert_eq!(ids.len(), 128);
            let deepest = document.node_boxes(ids[127]).unwrap();
            let drawn = deepest.drawn_box;
            assert_eq!((drawn.x, drawn.y, drawn.width, drawn.height), (1000.0, 2000.0, 10.0, 10.0));
            assert_eq!((deepest.border_box.x, deepest.border_box.y), (0.0, 0.0));
        })
        .unwrap()
        .join()
        .unwrap();
}

/// A fixed box is read where the core draws and hit-tests it, through its own transformation and that of the box that
/// contains it (audit of 2026-11-25, F5, mutant C06). In a box that scrolls, as Edge 158 has it: the scroll (50) does
/// not move it. In a translated box, which contains it (CSS Transforms 1 §2: laid out in its padding box, as Edge does),
/// it is drawn and hit through the translation. Edge 158 (measured, the same page): 10, 10, 80 × 40 without the
/// translation, 110, 60, 80 × 40 with it.
#[test]
fn a_fixed_box_is_read_through_its_own_transformation_and_its_containing_block_s() {
    use crate::flex::Position;
    use crate::retained::Transform;
    for translated in [false, true] {
        let (mut document, _) = document();
        let mut root = static_block(400.0, 400.0);
        root.layout.position = Position::Relative;
        let mut around = static_block(300.0, 300.0);
        if translated {
            around.transform = Some(Transform { e: 100.0, f: 50.0, ..Transform::IDENTITY });
        }
        let mut scroller = static_block(200.0, 100.0);
        scroller.layout.overflow = Overflow::Hidden;
        // 10, 10 from its containing block, scaled by 2 about its top left corner.
        let mut fixed = sized(40.0, 20.0);
        fixed.layout.display = Display::Block;
        fixed.layout.position = Position::Fixed;
        fixed.layout.inset.left = Length::Points(10.0);
        fixed.layout.inset.top = Length::Points(10.0);
        fixed.transform = Some(Transform { a: 2.0, d: 2.0, ..Transform::IDENTITY });
        fixed.rgba = 0xff00_00ff;
        let mut inside = static_block(10.0, 10.0);
        inside.rgba = 0x0000_ffff;
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), around),
                insert(Some(1), scroller),
                insert(Some(2), fixed),
                insert(Some(3), inside),
                insert(Some(2), static_block(10.0, 300.0)),
            ],
            "",
        );
        document.set_scroll(ids[2], 0.0, 50.0).unwrap().unwrap();
        let drawn = |index: usize| {
            let r = document.node_boxes(ids[index]).unwrap().drawn_box;
            (r.x, r.y, r.width, r.height)
        };
        let (x, y) = if translated { (110.0, 60.0) } else { (10.0, 10.0) };
        assert_eq!(drawn(3), (x, y, 80.0, 40.0), "translated {translated}");
        assert_eq!(drawn(4), (x, y, 20.0, 20.0), "translated {translated}");
        assert_eq!(fills_of_node(&document, ids[3]), [drawn(3)], "translated {translated}");
        assert_eq!(fills_of_node(&document, ids[4]), [drawn(4)], "translated {translated}");
        assert_eq!(document.hit_test(x + 75.0, y + 35.0), Some(ids[3]), "translated {translated}");
        assert_eq!(document.hit_test(x + 15.0, y + 15.0), Some(ids[4]), "translated {translated}");
    }
}

/// `clear` on a forced break (`br { clear: both }`, WPT css-flexbox `image-as-flexitem-size-*`): the line after it goes
/// below the floats it clears, and the floats after it with it.
#[test]
fn a_clearing_break_puts_the_next_line_below_the_floats() {
    use crate::flex::{Clear, Float, Position};
    use crate::retained::Strut;
    let (mut first, font) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let float = |height: f64| {
        let mut style = sized(40.0, height);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.layout.float = Float::Left;
        style
    };
    let mut line_break = Style::default();
    line_break.layout.display = Display::Block;
    line_break.layout.inline = true;
    line_break.layout.shrink = 1.0;
    line_break.line_break = true;
    line_break.layout.clear = Clear::Both;
    let ids = apply(
        &mut first,
        &[
            insert(None, root),
            insert(Some(0), block),
            insert(Some(1), float(40.0)),
            insert(Some(1), float(60.0)),
            insert(Some(1), line_break),
            insert(Some(1), float(40.0)),
            insert(Some(1), float(40.0)),
        ],
        "",
    );
    let rects = rects_of(&first, &ids);
    assert_eq!(rects[2], (0.0, 0.0, 40.0, 40.0));
    assert_eq!(rects[3], (40.0, 0.0, 40.0, 60.0));
    // The float after the break, at the top of the line below the floats (Edge 158: the block 60 tall).
    assert_eq!(rects[5], (0.0, 60.0, 40.0, 40.0));
    assert_eq!(rects[1], (0.0, 0.0, 300.0, 60.0));
    // The next float beside it: the break clears once (WPT `image-as-flexitem-size-*`).
    assert_eq!(rects[6], (40.0, 60.0, 40.0, 40.0));
    // Without `clear`, beside them on the line after the break (the block one line tall).
    let mut kept = line_break;
    kept.layout.clear = Clear::None;
    let (mut again, _) = document();
    let ids = apply(
        &mut again,
        &[
            insert(None, root),
            insert(Some(0), block),
            insert(Some(1), float(40.0)),
            insert(Some(1), float(60.0)),
            insert(Some(1), kept),
            insert(Some(1), float(40.0)),
        ],
        "",
    );
    let rects = rects_of(&again, &ids);
    assert_eq!((rects[5].0, rects[5].1), (80.0, 18.0));
    assert_eq!(rects[1], (0.0, 0.0, 300.0, 18.0));
}

/// Spaces between a forced break and a float collapse away: the float is still after the break, on the next line
/// (WPT css-flexbox `image-as-flexitem-size-*`: floats, `<br>`, white space, floats).
#[test]
fn a_float_after_a_break_and_spaces_goes_on_the_next_line() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut float = sized(40.0, 40.0);
    float.layout.display = Display::Block;
    float.layout.position = Position::Static;
    float.layout.float = Float::Left;
    let inline = |mut style: Style| {
        style.layout.display = Display::Block;
        style.layout.inline = true;
        style.layout.shrink = 1.0;
        style
    };
    let mut line_break = inline(Style::default());
    line_break.line_break = true;
    let spaces = inline(text_leaf(Style::default(), font, &mut text, "\n    "));
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), block),
            insert(Some(1), float),
            insert(Some(1), line_break),
            insert(Some(1), spaces),
            insert(Some(1), float),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[5].0, rects[5].1), (40.0, 18.0));
}

/// `stretch` limits and widths as Edge 158 lays them out (WPT css-sizing `stretch/block-height-001`,
/// `stretch/bfc-next-to-float-1`): a `min-height: stretch` fills a definite containing block (nothing in an indefinite
/// one), a `max-height: stretch` caps a taller content there, and a `width: stretch` flow root beside a float takes the
/// room beside it, as `auto` does.
#[test]
fn stretch_limits_fill_a_definite_containing_block() {
    use crate::flex::Position;
    let block = |width: Option<f64>, height: Option<f64>| {
        let mut style = sized(width.unwrap_or(0.0), height.unwrap_or(0.0));
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.layout.box_sizing = BoxSizing::ContentBox;
        style.layout.width = width.map_or(Length::Auto, Length::Points);
        style.layout.height = height.map_or(Length::Auto, Length::Points);
        style
    };
    let lay_out = |operations: &[Mutation]| {
        let (mut document, _) = document();
        let ids = apply(&mut document, operations, "");
        rects_of(&document, &ids)
    };
    let root = block(Some(1000.0), Some(600.0));
    let mut minimum = block(None, None);
    minimum.layout.min_height = Length::Stretch;
    let mut maximum = block(None, None);
    maximum.layout.max_height = Length::Stretch;
    for (container, child, content, expected) in [
        (Some(100.0), minimum, 20.0, 100.0),
        (None, minimum, 20.0, 20.0),
        (Some(100.0), maximum, 120.0, 100.0),
        (None, maximum, 120.0, 120.0),
    ] {
        let rects = lay_out(&[
            insert(None, root),
            insert(Some(0), block(None, container)),
            insert(Some(1), child),
            insert(Some(2), block(Some(20.0), Some(content))),
        ]);
        assert_eq!(rects[2].3, expected, "{container:?} {content}");
    }
    let mut float = block(Some(100.0), Some(100.0));
    float.layout.float = crate::flex::Float::Left;
    let mut root_beside = block(None, Some(100.0));
    root_beside.layout.display = Display::FlowRoot;
    root_beside.layout.width = Length::Stretch;
    let rects = lay_out(&[
        insert(None, root),
        insert(Some(0), block(Some(200.0), None)),
        insert(Some(1), float),
        insert(Some(1), root_beside),
    ]);
    assert_eq!(rects[3], (100.0, 0.0, 100.0, 100.0));
}

/// `direction: rtl` as Edge 158 lays it out: the inline axis reversed (blocks, auto margins, flex lines, grid columns,
/// static positions and inline-blocks from the right; in vertical-rl from the bottom), floats and insets physical,
/// margins collapsing through a box in another direction.
#[test]
fn rtl_lays_out_as_edge_does() {
    use crate::flex::{Direction, Float, Position, WritingMode};
    let rtl = |mut style: Style| {
        style.layout.text_direction = Direction::Rtl;
        style
    };
    let margin = |mut style: Style, left: Length, top: f64, right: f64| {
        style.layout.margin = EdgeLengths {
            left,
            top: Length::Points(top),
            right: Length::Points(right),
            bottom: Length::Points(0.0),
        };
        rtl(style)
    };
    let c = Some(0);
    let points = Length::Points;
    let mut flex = rtl(block_of(Some(300.0), Some(50.0)));
    flex.layout.display = Display::Flex;
    let mut end = flex;
    end.layout.justify_content = crate::flex::JustifyContent::FlexEnd;
    let mut relative = rtl(block_of(Some(300.0), Some(100.0)));
    relative.layout.position = Position::Relative;
    relative.layout.padding = EdgeLengths {
        left: points(5.0),
        top: points(0.0),
        right: points(5.0),
        bottom: points(0.0),
    };
    let absolute = |left: Option<f64>, right: Option<f64>, width: Option<f64>| {
        let mut style = rtl(block_of(width, Some(20.0)));
        style.layout.position = Position::Absolute;
        style.layout.inset = EdgeLengths {
            left: length(left),
            right: length(right),
            ..EdgeLengths::AUTO
        };
        style
    };
    let inline_block = |width: f64| {
        let mut style = rtl(block_of(Some(width), Some(10.0)));
        style.layout.display = Display::FlowRoot;
        style.layout.inline = true;
        style
    };
    let float = |side: Float, width: f64| {
        let mut style = rtl(block_of(Some(width), Some(20.0)));
        style.layout.float = side;
        style
    };
    let mut flow_root = rtl(block_of(None, Some(10.0)));
    flow_root.layout.display = Display::FlowRoot;
    let mut ltr = block_of(None, None);
    ltr.layout.margin.top = points(10.0);
    let mut inner = block_of(Some(100.0), Some(10.0));
    inner.layout.margin.top = points(20.0);
    let vertical = |mut style: Style| {
        style.layout.writing_mode = WritingMode::VerticalRl;
        rtl(style)
    };
    let mut lower = vertical(block_of(Some(30.0), Some(20.0)));
    lower.layout.margin.bottom = points(10.0);
    type Case = (&'static str, Vec<(Option<usize>, Style)>, Vec<[f64; 4]>);
    let cases: Vec<Case> = vec![
        (
            "blocks",
            vec![
                (None, rtl(block_of(Some(300.0), None))),
                (
                    c,
                    margin(block_of(Some(100.0), Some(10.0)), points(0.0), 0.0, 20.0),
                ),
                (
                    c,
                    margin(block_of(None, Some(10.0)), points(30.0), 0.0, 0.0),
                ),
                (
                    c,
                    margin(block_of(Some(50.0), Some(10.0)), Length::Auto, 0.0, 0.0),
                ),
            ],
            vec![
                [0.0, 0.0, 300.0, 30.0],
                [180.0, 0.0, 100.0, 10.0],
                [30.0, 10.0, 270.0, 10.0],
                [250.0, 20.0, 50.0, 10.0],
            ],
        ),
        (
            "flex row",
            vec![
                (None, flex),
                (c, rtl(block_of(Some(100.0), None))),
                (
                    c,
                    margin(block_of(Some(50.0), None), points(10.0), 0.0, 0.0),
                ),
            ],
            vec![
                [0.0, 0.0, 300.0, 50.0],
                [200.0, 0.0, 100.0, 50.0],
                [150.0, 0.0, 50.0, 50.0],
            ],
        ),
        (
            "flex-end",
            vec![(None, end), (c, rtl(block_of(Some(100.0), None)))],
            vec![[0.0, 0.0, 300.0, 50.0], [0.0, 0.0, 100.0, 50.0]],
        ),
        (
            "absolute boxes",
            vec![
                (None, relative),
                (c, absolute(None, None, Some(50.0))),
                (c, absolute(Some(10.0), None, Some(50.0))),
                (c, absolute(Some(0.0), Some(0.0), None)),
            ],
            vec![
                [0.0, 0.0, 310.0, 100.0],
                [255.0, 0.0, 50.0, 20.0],
                [10.0, 0.0, 50.0, 20.0],
                [0.0, 0.0, 310.0, 20.0],
            ],
        ),
        (
            "inline-blocks",
            vec![
                (None, rtl(block_of(Some(300.0), None))),
                (c, inline_block(100.0)),
                (c, inline_block(150.0)),
                (c, inline_block(100.0)),
            ],
            vec![
                [0.0, 0.0, 300.0, 20.0],
                [200.0, 0.0, 100.0, 10.0],
                [50.0, 0.0, 150.0, 10.0],
                [200.0, 10.0, 100.0, 10.0],
            ],
        ),
        (
            "floats",
            vec![
                (None, rtl(block_of(Some(300.0), None))),
                (c, float(Float::Left, 50.0)),
                (c, float(Float::Right, 60.0)),
                (c, flow_root),
            ],
            vec![
                [0.0, 0.0, 300.0, 10.0],
                [0.0, 0.0, 50.0, 20.0],
                [240.0, 0.0, 60.0, 20.0],
                [50.0, 0.0, 190.0, 10.0],
            ],
        ),
        (
            "margins collapse through a box in another direction",
            vec![
                (None, rtl(block_of(Some(300.0), None))),
                (c, ltr),
                (Some(1), inner),
            ],
            vec![
                [0.0, 20.0, 300.0, 10.0],
                [0.0, 20.0, 300.0, 10.0],
                [0.0, 20.0, 100.0, 10.0],
            ],
        ),
        (
            "vertical-rl",
            vec![
                (None, vertical(block_of(Some(300.0), Some(200.0)))),
                (c, vertical(block_of(Some(50.0), Some(100.0)))),
                (c, lower),
            ],
            vec![
                [0.0, 0.0, 300.0, 200.0],
                [250.0, 100.0, 50.0, 100.0],
                [220.0, 170.0, 30.0, 20.0],
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (name, nodes, expected) in cases {
        let laid_out = lay_out(&nodes);
        if laid_out != expected {
            failures.push(format!("{name}: {laid_out:?}, Edge {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `align-items: last baseline` as Edge 158 lays it out: in a flex row and a grid row the items' last baselines meet
/// (boxes without lines synthesize theirs at their border box's bottom) with the group at the end, the line or row as
/// tall as the largest distance above that baseline plus the largest below; in a flex column, at the end.
#[test]
fn last_baseline_alignment_lays_out_as_edge_does() {
    use crate::retained::{GridText, Label, grid_part};
    let item = |height: f64, top: f64, bottom: f64| {
        let mut style = sized(40.0, height);
        style.layout.display = Display::Block;
        style.layout.margin.top = Length::Points(top);
        style.layout.margin.bottom = Length::Points(bottom);
        style
    };
    let lay_out = |container: Style, text: &str| {
        let (mut document, _) = document();
        let ids = apply(
            &mut document,
            &[
                insert(None, container),
                insert(Some(0), item(50.0, 0.0, 5.0)),
                insert(Some(0), item(30.0, 0.0, 0.0)),
                insert(Some(0), item(20.0, 10.0, 0.0)),
            ],
            text,
        );
        rects_of(&document, &ids)
            .iter()
            .map(|rect| [rect.0, rect.1, rect.2, rect.3])
            .collect::<Vec<_>>()
    };
    let flex = |height: Option<f64>, column: bool| {
        let mut style = sized(300.0, height.unwrap_or(0.0));
        style.layout.height = height.map_or(Length::Auto, Length::Points);
        style.layout.align_items = Align::LastBaseline;
        if column {
            style.layout.direction = crate::flex::FlexDirection::Column;
        }
        style
    };
    assert_eq!(
        lay_out(flex(None, false), ""),
        vec![
            [0.0, 0.0, 300.0, 55.0],
            [0.0, 0.0, 40.0, 50.0],
            [40.0, 20.0, 40.0, 30.0],
            [80.0, 30.0, 40.0, 20.0],
        ]
    );
    assert_eq!(
        lay_out(flex(Some(100.0), false), ""),
        vec![
            [0.0, 0.0, 300.0, 100.0],
            [0.0, 45.0, 40.0, 50.0],
            [40.0, 65.0, 40.0, 30.0],
            [80.0, 75.0, 40.0, 20.0],
        ]
    );
    assert_eq!(
        lay_out(flex(None, true), ""),
        vec![
            [0.0, 0.0, 300.0, 115.0],
            [260.0, 0.0, 40.0, 50.0],
            [260.0, 55.0, 40.0, 30.0],
            [260.0, 95.0, 40.0, 20.0],
        ]
    );
    let grid = |rows: &str| {
        let mut text = String::new();
        let mut parts = [Label::default(); grid_part::COUNT];
        for (part, string) in [
            (grid_part::TEMPLATE_COLUMNS, "50px 50px 50px"),
            (grid_part::TEMPLATE_ROWS, rows),
        ] {
            if string.is_empty() {
                continue;
            }
            let start = text.len() as u32;
            text.push_str(string);
            parts[part] = Label {
                start,
                length: string.len() as u32,
            };
        }
        let mut style = sized(300.0, 0.0);
        style.layout.display = Display::Grid;
        style.layout.height = Length::Auto;
        style.layout.align_items = Align::LastBaseline;
        style.grid = Some(GridText { parts });
        (style, text)
    };
    let (auto, text) = grid("");
    assert_eq!(
        lay_out(auto, &text),
        vec![
            [0.0, 0.0, 300.0, 55.0],
            [0.0, 0.0, 40.0, 50.0],
            [50.0, 20.0, 40.0, 30.0],
            [100.0, 30.0, 40.0, 20.0],
        ]
    );
    let (tall, text) = grid("100px");
    assert_eq!(
        lay_out(tall, &text),
        vec![
            [0.0, 0.0, 300.0, 100.0],
            [0.0, 45.0, 40.0, 50.0],
            [50.0, 65.0, 40.0, 30.0],
            [100.0, 75.0, 40.0, 20.0],
        ]
    );
}

/// Size containment as Edge 158 lays it out (CSS Contain 2 §3.2): a contained box sizes as if it had no content (its
/// `contain-intrinsic-size`, else nothing, and its padding and border), then lays its children out in it; `inline-size`
/// contains the inline axis only. A block's width still fills its line.
#[test]
fn size_containment_lays_out_as_edge_does() {
    use crate::flex::{Float, contain};
    let contained = |mut style: Style, bits: u8| {
        style.layout.contain = bits;
        style
    };
    let c = Some(0);
    let kid = block_of(Some(80.0), Some(40.0));
    let mut padded = contained(block_of(None, None), contain::SIZE);
    padded.layout.padding = EdgeLengths {
        left: Length::Points(5.0),
        top: Length::Points(5.0),
        right: Length::Points(5.0),
        bottom: Length::Points(5.0),
    };
    padded.layout.border = edges(2.0);
    let mut inline_block = contained(block_of(None, None), contain::SIZE);
    inline_block.layout.display = Display::FlowRoot;
    inline_block.layout.inline = true;
    inline_block.layout.padding = EdgeLengths {
        left: Length::Points(5.0),
        top: Length::Points(5.0),
        right: Length::Points(5.0),
        bottom: Length::Points(5.0),
    };
    let mut inline_only = inline_block;
    inline_only.layout.contain = contain::INLINE_SIZE;
    let mut float = contained(block_of(None, None), contain::SIZE);
    float.layout.float = Float::Left;
    float.layout.contain_intrinsic_width = Length::Points(100.0);
    float.layout.contain_intrinsic_height = Length::Points(60.0);
    let mut flex = contained(block_of(None, None), contain::SIZE);
    flex.layout.display = Display::Flex;
    let mut row = block_of(Some(300.0), None);
    row.layout.display = Display::Flex;
    row.layout.align_items = Align::FlexStart;
    type Case = (&'static str, Vec<(Option<usize>, Style)>, Vec<[f64; 4]>);
    let cases: Vec<Case> = vec![
        (
            "a block",
            vec![
                (None, block_of(Some(300.0), None)),
                (c, padded),
                (Some(1), kid),
            ],
            vec![
                [0.0, 0.0, 300.0, 14.0],
                [0.0, 0.0, 300.0, 14.0],
                [7.0, 7.0, 80.0, 40.0],
            ],
        ),
        (
            "an inline-block",
            vec![
                (None, block_of(Some(300.0), None)),
                (c, inline_block),
                (Some(1), kid),
            ],
            vec![
                [0.0, 0.0, 300.0, 10.0],
                [0.0, 0.0, 10.0, 10.0],
                [5.0, 5.0, 80.0, 40.0],
            ],
        ),
        (
            "an inline-block, inline-size",
            vec![
                (None, block_of(Some(300.0), None)),
                (c, inline_only),
                (Some(1), kid),
            ],
            vec![
                [0.0, 0.0, 300.0, 50.0],
                [0.0, 0.0, 10.0, 50.0],
                [5.0, 5.0, 80.0, 40.0],
            ],
        ),
        (
            "a float with contain-intrinsic-size",
            vec![
                (None, block_of(Some(300.0), None)),
                (c, float),
                (Some(1), kid),
            ],
            vec![
                [0.0, 0.0, 300.0, 0.0],
                [0.0, 0.0, 100.0, 60.0],
                [0.0, 0.0, 80.0, 40.0],
            ],
        ),
        (
            "a flex container",
            vec![
                (None, block_of(Some(300.0), None)),
                (c, flex),
                (Some(1), kid),
            ],
            vec![
                [0.0, 0.0, 300.0, 0.0],
                [0.0, 0.0, 300.0, 0.0],
                [0.0, 0.0, 80.0, 40.0],
            ],
        ),
        (
            "a flex item",
            vec![
                (None, row),
                (c, contained(block_of(None, None), contain::SIZE)),
                (Some(1), kid),
                (c, block_of(Some(10.0), Some(10.0))),
            ],
            vec![
                [0.0, 0.0, 300.0, 10.0],
                [0.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 80.0, 40.0],
                [0.0, 0.0, 10.0, 10.0],
            ],
        ),
        (
            "a block, inline-size",
            vec![
                (None, block_of(Some(300.0), None)),
                (c, contained(block_of(None, None), contain::INLINE_SIZE)),
                (Some(1), kid),
            ],
            vec![
                [0.0, 0.0, 300.0, 40.0],
                [0.0, 0.0, 300.0, 40.0],
                [0.0, 0.0, 80.0, 40.0],
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (name, nodes, expected) in cases {
        let laid_out = lay_out(&nodes);
        if laid_out != expected {
            failures.push(format!("{name}: {laid_out:?}, Edge {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `position: sticky` as Edge 158 lays it out at a scroll of 0: each set inset keeps the box that far inside its
/// scrollport less its scroll container's padding (the root's box without one), its margin box within its containing
/// block.
#[test]
fn sticky_boxes_lay_out_as_edge_does() {
    use crate::flex::Position;
    let scroller = |width: f64, height: f64| {
        let mut style = block_of(Some(width), Some(height));
        style.layout.overflow = Overflow::Auto;
        style.layout.scrollbar_width = 15.0;
        style
    };
    let sticky = |width: Option<f64>, top: Option<f64>, bottom: Option<f64>, left: Option<f64>| {
        let mut style = block_of(width, Some(10.0));
        style.layout.position = Position::Sticky;
        style.layout.inset = EdgeLengths {
            left: length(left),
            top: length(top),
            right: Length::Auto,
            bottom: length(bottom),
        };
        style
    };
    let c = Some(0);
    let mut padded = scroller(200.0, 100.0);
    padded.layout.border = edges(2.0);
    padded.layout.padding = EdgeLengths {
        left: Length::Points(3.0),
        top: Length::Points(3.0),
        right: Length::Points(3.0),
        bottom: Length::Points(3.0),
    };
    let mut row = block_of(Some(600.0), Some(50.0));
    row.layout.display = Display::Flex;
    row.layout.align_items = Align::FlexStart;
    let mut margined = sticky(None, Some(20.0), None, None);
    margined.layout.margin.top = Length::Points(5.0);
    // An automatic margin is used (the box is at the far end of its 600 wide block) but does not hold it there:
    // Chromium takes the specified margins, `auto` as 0 (`ComputeStickyPositionConstraints`; WPT css-position
    // `sticky/position-sticky-margins-003`).
    let mut pushed = sticky(Some(20.0), None, None, None);
    pushed.layout.inset.right = Length::Points(0.0);
    pushed.layout.margin.left = Length::Auto;
    let mut percent_bottom = sticky(None, None, None, None);
    percent_bottom.layout.inset.bottom = Length::Percent(10.0);
    type Case = (&'static str, Vec<(Option<usize>, Style)>, Vec<[f64; 4]>);
    let cases: Vec<Case> = vec![
        (
            "right with an automatic left margin",
            vec![
                (None, scroller(200.0, 100.0)),
                (c, block_of(Some(600.0), Some(50.0))),
                (Some(1), pushed),
            ],
            vec![
                [0.0, 0.0, 200.0, 100.0],
                [0.0, 0.0, 600.0, 50.0],
                [180.0, 0.0, 20.0, 10.0],
            ],
        ),
        (
            "top in a scroller with padding",
            vec![
                (None, padded),
                (c, block_of(None, Some(300.0))),
                (Some(1), sticky(None, Some(20.0), None, None)),
            ],
            vec![
                [0.0, 0.0, 210.0, 110.0],
                [5.0, 5.0, 185.0, 300.0],
                [5.0, 25.0, 185.0, 10.0],
            ],
        ),
        (
            "top within its containing block",
            vec![
                (None, scroller(200.0, 100.0)),
                (c, block_of(None, Some(25.0))),
                (Some(1), sticky(None, Some(20.0), None, None)),
                (c, block_of(None, Some(300.0))),
            ],
            vec![
                [0.0, 0.0, 200.0, 100.0],
                [0.0, 0.0, 185.0, 25.0],
                [0.0, 15.0, 185.0, 10.0],
                [0.0, 25.0, 185.0, 300.0],
            ],
        ),
        // Its containing block is the scroller itself: as far as what it holds reaches, not its height (Chromium
        // takes the scroll container's scrollable overflow; WPT css-position `sticky/position-sticky-large-top`).
        (
            "top past the scroller's height, within its content",
            vec![
                (None, scroller(200.0, 100.0)),
                (c, sticky(None, Some(150.0), None, None)),
                (c, block_of(None, Some(300.0))),
            ],
            vec![
                [0.0, 0.0, 200.0, 100.0],
                [0.0, 150.0, 185.0, 10.0],
                [0.0, 10.0, 185.0, 300.0],
            ],
        ),
        // A percentage is of the scrollport (100 high), not of the scroller's 460 of content (WPT css-position
        // `sticky/position-sticky-top-and-bottom-003`).
        (
            "a percentage bottom",
            vec![
                (None, scroller(200.0, 100.0)),
                (c, block_of(None, Some(150.0))),
                (c, percent_bottom),
                (c, block_of(None, Some(300.0))),
            ],
            vec![
                [0.0, 0.0, 200.0, 100.0],
                [0.0, 0.0, 185.0, 150.0],
                [0.0, 80.0, 185.0, 10.0],
                [0.0, 160.0, 185.0, 300.0],
            ],
        ),
        (
            "bottom",
            vec![
                (None, scroller(200.0, 100.0)),
                (c, block_of(None, Some(300.0))),
                (Some(1), block_of(None, Some(150.0))),
                (Some(1), sticky(None, None, Some(10.0), None)),
            ],
            vec![
                [0.0, 0.0, 200.0, 100.0],
                [0.0, 0.0, 185.0, 300.0],
                [0.0, 0.0, 185.0, 150.0],
                [0.0, 80.0, 185.0, 10.0],
            ],
        ),
        (
            "left in a flex row",
            vec![
                (None, scroller(200.0, 100.0)),
                (c, row),
                (Some(1), sticky(Some(20.0), None, None, Some(30.0))),
            ],
            vec![
                [0.0, 0.0, 200.0, 100.0],
                [0.0, 0.0, 600.0, 50.0],
                [30.0, 0.0, 20.0, 10.0],
            ],
        ),
        (
            "top without a scroll container",
            vec![
                (None, block_of(None, Some(300.0))),
                (c, sticky(None, Some(40.0), None, None)),
            ],
            vec![[0.0, 0.0, 1000.0, 300.0], [0.0, 40.0, 1000.0, 10.0]],
        ),
        (
            "a margin on the sticky box",
            vec![
                (None, scroller(200.0, 100.0)),
                (c, block_of(None, Some(300.0))),
                (Some(1), margined),
            ],
            vec![
                [0.0, 0.0, 200.0, 100.0],
                [0.0, 5.0, 185.0, 300.0],
                [0.0, 20.0, 185.0, 10.0],
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (name, nodes, expected) in cases {
        let laid_out = lay_out(&nodes);
        if laid_out != expected {
            failures.push(format!("{name}: {laid_out:?}, Edge {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An inline box that a block splits is bounded as Chromium bounds it (Edge 158, probed in 1000 with a 20 px block):
/// the union of its pieces that are not empty: the block's line, as wide as the line and as tall as the block (a
/// 100 wide block too), its lines where it holds text or has an inline edge that takes room (padding-left: that line
/// too; a line where it only opens, after text outside it, does not count), nothing for an empty block (no size,
/// where the block is).
#[test]
fn an_inline_box_split_by_a_block_is_bounded_by_its_pieces() {
    use crate::flex::Position;
    use crate::retained::Strut;
    // (text before the span, its padding-left, the block's width and height) -> the span's box.
    for (before, padding, block_width, block_height, expected) in [
        (false, 0.0, None, 20.0, (0.0, 0.0, 300.0, 20.0)),
        (false, 0.0, Some(100.0), 20.0, (0.0, 0.0, 300.0, 20.0)),
        (true, 0.0, None, 20.0, (0.0, 18.0, 300.0, 20.0)),
        (false, 0.0, None, 0.0, (0.0, 0.0, 0.0, 0.0)),
        // The line before the block holds its padding: 1 to 17 (the font's content area), then the block from 18.
        (false, 10.0, None, 20.0, (0.0, 1.0, 300.0, 37.0)),
    ] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = sized(300.0, 0.0);
        container.layout.display = Display::Block;
        container.layout.height = Length::Auto;
        container.strut = Some(Strut { font, style: SET });
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        span.layout.shrink = 1.0;
        span.layout.position = Position::Static;
        span.layout.padding.left = Length::Points(padding);
        span.strut = Some(Strut { font, style: SET });
        let mut block = sized(0.0, block_height);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.width = block_width.map_or(Length::Auto, Length::Points);
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        if before {
            let mut leaf = text_leaf(Style::default(), font, &mut text, "ab");
            leaf.layout.inline = true;
            operations.push(insert(Some(1), leaf));
        }
        let at = operations.len();
        operations.push(insert(Some(1), span));
        operations.push(insert(Some(at), block));
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[at], expected, "before {before}, padding {padding}, block {block_width:?} x {block_height}");
    }
}

/// The containing block a positioned inline box split by a block is: from its first fragment's start padding edge to
/// its last one's end padding edge, the block's line being a fragment as wide as the lines and as tall as the block
/// (Chromium 152, probed; WPT css-position `position-absolute-in-inline-003`): after "ab", the box's `inset: 0` child
/// goes from 16 in on the first line to the block's end corner, or to the end of what follows the block.
#[test]
fn an_inline_box_split_by_a_block_holds_its_absolute_boxes() {
    use crate::flex::{EdgeLengths, Position};
    use crate::retained::Strut;
    for (after, expected) in [(None, (16.0, 1.0, 284.0, 37.0)), (Some("cdefg"), (16.0, 1.0, 24.0, 54.0))] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut container = sized(300.0, 0.0);
        container.layout.display = Display::Block;
        container.layout.height = Length::Auto;
        container.strut = Some(Strut { font, style: SET });
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        span.layout.position = Position::Relative;
        span.strut = Some(Strut { font, style: SET });
        let mut block = sized(0.0, 20.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.width = Length::Auto;
        let mut absolute = Style::default();
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        let zero = Length::Points(0.0);
        absolute.layout.inset = EdgeLengths { left: zero, top: zero, right: zero, bottom: zero };
        let mut operations = vec![
            insert(None, container),
            insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, "ab"))),
            insert(Some(0), span),
            insert(Some(2), block),
        ];
        if let Some(after) = after {
            operations.push(insert(Some(2), inline_level(text_leaf(Style::default(), font, &mut text, after))));
        }
        operations.push(insert(Some(2), absolute));
        let ids = apply(&mut document, &operations, &text);
        assert_eq!(rects_of(&document, &ids)[operations.len() - 1], expected, "after: {after:?}");
    }
}

/// Among lines, an absolute box's own `align-self` and `justify-self` align it in a rectangle without width at its static
/// position, as tall as the line it is on (Chromium 152, probed; WPT css-align `abspos/align-self-static-position-003`):
/// here after "ab", 16 in, on a line 18 high; a block-level one, below the line, by that height too.
#[test]
fn an_absolute_box_is_aligned_on_its_line() {
    use crate::flex::{Align, Justify, JustifyAlign, Position};
    use crate::retained::Strut;
    for (align, justify, inline, expected) in [
        (Align::Auto, Justify::Auto, true, (16.0, 0.0)),
        (Align::FlexEnd, Justify::End, true, (-14.0, -22.0)),
        (Align::Center, Justify::Center, true, (1.0, -11.0)),
        (Align::Auto, Justify::Auto, false, (0.0, 18.0)),
        (Align::FlexEnd, Justify::End, false, (-30.0, -4.0)),
        (Align::Center, Justify::Center, false, (-15.0, 7.0)),
    ] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut container = sized(300.0, 100.0);
        container.layout.display = Display::Block;
        container.layout.position = Position::Relative;
        container.strut = Some(Strut { font, style: SET });
        let mut absolute = sized(30.0, 40.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inline = inline;
        absolute.layout.align_self = align;
        absolute.layout.justify_self = JustifyAlign { value: justify, safe: false };
        let operations = [
            insert(None, container),
            insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, "ab"))),
            insert(Some(0), absolute),
        ];
        let ids = apply(&mut document, &operations, &text);
        let placed = rects_of(&document, &ids)[2];
        assert_eq!((placed.0, placed.1), expected, "{align:?} {justify:?} inline: {inline}");
    }
}

/// An absolute box alone after a forced break is on the line the break starts, which nothing else is on, in an inline
/// box as in the block (Chromium 152, probed; WPT CSS2 `abspos/hypothetical-inline-alone-on-second-line`).
#[test]
fn an_absolute_box_alone_after_a_break_is_below_it() {
    use crate::flex::Position;
    use crate::retained::Strut;
    for in_span in [false, true] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(300.0, 100.0);
        block.layout.display = Display::Block;
        block.strut = Some(Strut { font, style: SET });
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        span.strut = Some(Strut { font, style: SET });
        let mut line_break = inline_level(Style::default());
        line_break.line_break = true;
        let mut absolute = sized(30.0, 40.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inline = true;
        let mut operations = vec![insert(None, block)];
        let parent = if in_span {
            operations.push(insert(Some(0), span));
            1
        } else {
            0
        };
        operations.push(insert(Some(parent), inline_level(text_leaf(Style::default(), font, &mut text, "ab"))));
        operations.push(insert(Some(parent), line_break));
        operations.push(insert(Some(parent), absolute));
        let ids = apply(&mut document, &operations, &text);
        let placed = *rects_of(&document, &ids).last().unwrap();
        assert_eq!((placed.0, placed.1), (0.0, 18.0), "in an inline box: {in_span}");
    }
}

/// A forced break has no side to widen its inline box to: right to left it is at the other end of its line from the
/// box's text (Chromium 152, probed: `abc<span>de<br>fghi</span>` is as wide as its second line).
#[test]
fn a_break_right_to_left_does_not_widen_its_inline_box() {
    use crate::flex::Direction;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(300.0, 100.0);
    block.layout.display = Display::Block;
    block.layout.text_direction = Direction::Rtl;
    block.strut = Some(Strut { font, style: SET });
    let mut span = Style::default();
    span.layout.display = Display::Block;
    span.layout.inline = true;
    span.layout.text_direction = Direction::Rtl;
    span.strut = Some(Strut { font, style: SET });
    let mut line_break = inline_level(Style::default());
    line_break.line_break = true;
    let leaf = |text: &mut String, string: &str| inline_level(text_leaf(Style::default(), font, text, string));
    let operations = [
        insert(None, block),
        insert(Some(0), leaf(&mut text, "abc")),
        insert(Some(0), span),
        insert(Some(2), leaf(&mut text, "de")),
        insert(Some(2), line_break),
        insert(Some(2), leaf(&mut text, "fghi")),
    ];
    let ids = apply(&mut document, &operations, &text);
    assert_eq!(rects_of(&document, &ids)[2], (268.0, 1.0, 32.0, 34.0));
}

/// The margins of a block on the first or last line of an inline box collapse as a block child's would (Edge 158,
/// probed): alone in a span in a container, its 10 px margins go above and below the container; after a block with a
/// 30 px bottom margin, its 20 px top margin collapses into the 30; its 20 px bottom margin collapses with the 30 px
/// top margin of the block after it.
#[test]
fn a_block_s_margins_collapse_out_of_an_inline_box() {
    use crate::flex::Position;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let block = |height: f64, top: f64, bottom: f64| {
        let mut block = sized(0.0, height);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.width = Length::Auto;
        block.layout.margin.top = Length::Points(top);
        block.layout.margin.bottom = Length::Points(bottom);
        block
    };
    let span = || {
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        span.layout.shrink = 1.0;
        span.layout.position = Position::Static;
        span.strut = Some(Strut { font, style: SET });
        span
    };
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = block(0.0, 0.0, 0.0);
    container.layout.height = Length::Auto;
    container.strut = Some(Strut { font, style: SET });
    let mut alone = container;
    alone.layout.margin.top = Length::Points(0.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            // A container holding only the span: the block at its top, the margins outside it.
            insert(Some(0), alone),
            insert(Some(1), span()),
            insert(Some(2), block(20.0, 10.0, 10.0)),
            // A block with a 30 bottom margin, then a span with a block of 20 margins, then a block with a 30 top
            // margin.
            insert(Some(0), block(10.0, 0.0, 30.0)),
            insert(Some(0), span()),
            insert(Some(5), block(20.0, 20.0, 20.0)),
            insert(Some(0), block(10.0, 30.0, 0.0)),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    // The container at 10 (its margin collapsed with the block's), 20 tall; the block at its top.
    assert_eq!(rects[1], (0.0, 10.0, 1000.0, 20.0));
    assert_eq!(rects[3], (0.0, 10.0, 1000.0, 20.0));
    // After the container (ending at 30, its bottom margin 10): 10 + 30 collapses to 30, the block at 60; then 30
    // again before the block inside the span (at 100), and 30 after it.
    assert_eq!(rects[4].1, 40.0);
    assert_eq!(rects[6].1, 80.0);
    assert_eq!(rects[7].1, 130.0);
}

/// The margins of a block's first child in an inline box collapse through the block as in its container's flow (Edge
/// 158, probed: `<div><span><div><div style="margin-top: 15px; height: 10px">` puts the inner block at the top of
/// the outer one, which is 10 tall, the 15 above the div).
#[test]
fn a_block_s_child_margins_collapse_through_it_in_an_inline_box() {
    use crate::flex::Position;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let block = |height: f64, top: f64| {
        let mut block = sized(0.0, height);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.width = Length::Auto;
        block.layout.margin.top = Length::Points(top);
        block
    };
    let mut span = Style::default();
    span.layout.display = Display::Block;
    span.layout.inline = true;
    span.layout.shrink = 1.0;
    span.layout.position = Position::Static;
    span.strut = Some(Strut { font, style: SET });
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut outer = block(0.0, 0.0);
    outer.layout.height = Length::Auto;
    let mut container = outer;
    container.strut = Some(Strut { font, style: SET });
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), container),
            insert(Some(1), span),
            insert(Some(2), outer),
            insert(Some(3), block(10.0, 15.0)),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 15.0, 1000.0, 10.0));
    assert_eq!(rects[3], (0.0, 15.0, 1000.0, 10.0));
    assert_eq!(rects[4], (0.0, 15.0, 1000.0, 10.0));
}

/// A block-start `margin-trim` trims the top margin of a block on the first line of an inline box, as its first block
/// child's (Edge 158, WPT css-box `margin-trim/block-container-block-in-inline-001`): the block at the container's top,
/// the container no lower.
#[test]
fn a_block_start_margin_trim_trims_a_block_in_an_inline_box() {
    use crate::flex::{Position, margin_trim};
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = sized(0.0, 0.0);
    container.layout.display = Display::Block;
    container.layout.position = Position::Static;
    (container.layout.width, container.layout.height) = (Length::Auto, Length::Auto);
    container.layout.margin_trim = margin_trim::BLOCK_START;
    container.strut = Some(Strut { font, style: SET });
    let mut span = Style::default();
    span.layout.display = Display::Block;
    span.layout.inline = true;
    span.layout.shrink = 1.0;
    span.layout.position = Position::Static;
    span.strut = Some(Strut { font, style: SET });
    let mut block = sized(0.0, 50.0);
    block.layout.display = Display::Block;
    block.layout.position = Position::Static;
    block.layout.width = Length::Auto;
    block.layout.margin.top = Length::Points(30.0);
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), container), insert(Some(1), span), insert(Some(2), block)],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 1000.0, 50.0));
    assert_eq!(rects[3], (0.0, 0.0, 1000.0, 50.0));
}

/// Blocks in inline boxes are laid out as block children (Chromium's block-in-inline), each on a line of its own:
/// - on lines in a row their margins collapse (CSS 2.1 §8.3.1; Edge 158, WPT CSS2
///   `block-in-inlines-in-different-spans-margin-collapse`): a 20 bottom margin, then a 30 top one, 30 between them;
/// - such a line is the whole line beside floats (WPT CSS2 `block-in-inline-margins-004`);
/// - one that clears a float goes below it, its top margin then not its container's (WPT CSS2
///   `clearance-covers-the-margin-of-a-collapsed-through-block-in-inline`);
/// - a float in the inline box after it goes below its line (Edge 158, probed: `<span><div style="height: 10px">
///   </div><div style="float: left">` puts the float 10 down).
#[test]
fn blocks_in_inline_boxes_collapse_their_margins_and_meet_floats_as_blocks() {
    use crate::flex::{Clear, Float, Position};
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = float_block(None, None, [0.0; 4]);
    container.layout.display = Display::FlowRoot;
    container.strut = Some(Strut { font, style: SET });
    let mut span = Style::default();
    span.layout.display = Display::Block;
    span.layout.inline = true;
    span.layout.shrink = 1.0;
    span.layout.position = Position::Static;
    span.strut = Some(Strut { font, style: SET });
    let float = |width: f64, height: f64| {
        let mut float = float_block(Some(width), Some(height), [0.0; 4]);
        float.layout.float = Float::Left;
        float
    };
    let mut cleared = float_block(None, Some(10.0), [20.0, 0.0, 0.0, 0.0]);
    cleared.layout.clear = Clear::Both;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            // 1: two spans, a block in each.
            insert(Some(0), container),
            insert(Some(1), span),
            insert(Some(2), float_block(None, Some(10.0), [0.0, 0.0, 20.0, 0.0])),
            insert(Some(1), span),
            insert(Some(4), float_block(None, Some(10.0), [30.0, 0.0, 0.0, 0.0])),
            // 6: a float, then a span around a block.
            insert(Some(0), container),
            insert(Some(6), float(100.0, 50.0)),
            insert(Some(6), span),
            insert(Some(8), float_block(None, Some(10.0), [0.0; 4])),
            // 10: a float, then a span around a block that clears it.
            insert(Some(0), container),
            insert(Some(10), float(100.0, 50.0)),
            insert(Some(10), span),
            insert(Some(12), cleared),
            // 14: a span around a block, then a float.
            insert(Some(0), container),
            insert(Some(14), span),
            insert(Some(15), float_block(None, Some(10.0), [0.0; 4])),
            insert(Some(15), float(30.0, 30.0)),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 1000.0, 50.0));
    assert_eq!(rects[5], (0.0, 40.0, 1000.0, 10.0));
    assert_eq!(rects[6], (0.0, 50.0, 1000.0, 50.0));
    assert_eq!(rects[9], (0.0, 50.0, 1000.0, 10.0));
    assert_eq!(rects[10], (0.0, 100.0, 1000.0, 60.0));
    assert_eq!(rects[13], (0.0, 150.0, 1000.0, 10.0));
    assert_eq!(rects[14].1, 160.0);
    assert_eq!(rects[17], (0.0, 170.0, 30.0, 30.0));
}

/// An inline box's vertical margins move nothing (CSS 2.1 §10.6.1), the block in it included: Pico's `nav
/// details.dropdown { display: inline; margin: -1rem 0 }` around its block <summary> (Edge 158: the summary at the
/// top of its container, which is as tall as it).
#[test]
fn an_inline_box_s_vertical_margins_do_not_move_the_block_in_it() {
    use crate::flex::Position;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = float_block(None, None, [0.0; 4]);
    container.strut = Some(Strut { font, style: SET });
    let mut span = Style::default();
    span.layout.display = Display::Block;
    span.layout.inline = true;
    span.layout.shrink = 1.0;
    span.layout.position = Position::Static;
    span.layout.margin.top = Length::Points(-16.0);
    span.layout.margin.bottom = Length::Points(-16.0);
    span.strut = Some(Strut { font, style: SET });
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), container),
            insert(Some(1), span),
            insert(Some(2), float_block(None, Some(10.0), [0.0; 4])),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 1000.0, 10.0));
    assert_eq!(rects[3], (0.0, 0.0, 1000.0, 10.0));
}

/// A block in an inline box gives its line its own baselines, none when it has no line box (Chromium 158,
/// `BlockLayoutAlgorithm::PropagateBaselineFromLineBox`; WPT CSS2 `block-in-inline-baseline-001`): an inline-block of
/// two lines of text and, after them, an empty block in an inline box sits on its text's last line, as without it.
#[test]
fn a_block_in_an_inline_box_without_lines_gives_no_baseline() {
    let plain = |_: u32, _: &mut String| Style::default();
    let (ab, boxed) = beside_ab(plain, |operations, at, font, text| {
        operations.push(insert(Some(at), block_text(font, text, "cd ef")));
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        span.layout.shrink = 1.0;
        span.layout.position = crate::flex::Position::Static;
        operations.push(insert(Some(at), span));
        let span_at = operations.len() - 1;
        operations.push(insert(Some(span_at), float_block(None, Some(10.0), [0.0; 4])));
    });
    assert_eq!(ab, (0.0, 19.0, 16.0, 16.0));
    assert_eq!(boxed, (16.0, 0.0, 20.0, 46.0));
}

/// A block scroll container's baseline does not leave its border box (Chromium clamps it; Edge 158, WPT css-flexbox
/// `alignment/flex-align-baseline-overflow-001`): an `overflow: hidden` item 40 tall whose text is 100 px down aligns on
/// its bottom border edge, the other item's first baseline (13) at 40; 100 px up, on its top one.
#[test]
fn a_scroll_container_s_baseline_stays_in_its_box() {
    use crate::flex::Position;
    use crate::retained::Strut;
    for (shift, expected) in [(100.0, 27.0), (-100.0, 0.0)] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut row = sized(1000.0, 600.0);
        row.layout.align_items = Align::Baseline;
        let block = |height: Option<f64>| {
            let mut block = sized(100.0, height.unwrap_or(0.0));
            block.layout.display = Display::Block;
            block.layout.position = Position::Static;
            if height.is_none() {
                block.layout.height = Length::Auto;
            }
            block.strut = Some(Strut { font, style: SET });
            block
        };
        let mut scroller = block(Some(40.0));
        scroller.layout.overflow = Overflow::Hidden;
        let mut moved = block(None);
        moved.layout.margin.top = Length::Points(shift);
        let leaf = |text: &mut String, string: &str| {
            let mut leaf = text_leaf(Style::default(), font, text, string);
            leaf.layout.inline = true;
            leaf
        };
        let ids = apply(
            &mut document,
            &[
                insert(None, row),
                insert(Some(0), block(None)),
                insert(Some(1), leaf(&mut text, "ab")),
                insert(Some(0), scroller),
                insert(Some(3), moved),
                insert(Some(4), leaf(&mut text, "cd")),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[1].1, rects[3].1), (expected, if shift < 0.0 { 13.0 } else { 0.0 }), "shift {shift}");
    }
}

/// `calc()` lengths (document ABI 41) lay out as Chromium evaluates them: in a 300 wide block, `width: calc(50% -
/// 20px)` is 130 and `margin-left: calc(10% - 100px)` -70; `padding-left` of the same is 0, never negative; a flex
/// item's `flex-basis: calc(25% + 5px)` is 80.
#[test]
fn calc_lengths_lay_out_as_chromium_evaluates_them() {
    use crate::flex::Position;
    let calc = |px: f32, percent: f32, nonnegative: bool| Length::Calc { px, percent, nonnegative };
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = sized(300.0, 100.0);
    container.layout.display = Display::Block;
    let block = || {
        let mut block = sized(0.0, 10.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.width = Length::Auto;
        block
    };
    let mut narrow = block();
    narrow.layout.width = calc(-20.0, 50.0, true);
    narrow.layout.margin.left = calc(-100.0, 10.0, false);
    let mut padded = block();
    padded.layout.padding.left = calc(-100.0, 10.0, true);
    let mut row = sized(300.0, 20.0);
    row.layout.position = Position::Static;
    let mut item = sized(0.0, 20.0);
    item.layout.width = Length::Auto;
    item.layout.basis = calc(5.0, 25.0, true);
    item.layout.shrink = 0.0;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), container),
            insert(Some(1), narrow),
            insert(Some(1), padded),
            insert(Some(0), row),
            insert(Some(4), item),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[2].0, rects[2].2), (-70.0, 130.0));
    assert_eq!((rects[3].0, rects[3].2), (0.0, 300.0));
    assert_eq!(rects[5].2, 80.0);
}

/// In a run of lines, `overflow-wrap: break-word` breaks a word that does not fit a line of its own where it overflows
/// (CSS Text 3 §5.5, document ABI 41), also inside an inline box that starts the line: "abcdefghij" in 30 (letters 8
/// wide) takes four lines of 18, 24 wide; `word-break: break-all` fills each line ("ab cdefgh": three lines).
#[test]
fn a_run_breaks_a_word_that_overflows_its_line() {
    use crate::flex::Position;
    use crate::retained::Strut;
    use crate::text::{OverflowWrap, TextWrap, WordBreak};
    for (wrap, string, in_span, lines) in [
        (TextWrap { overflow: OverflowWrap::BreakWord, word_break: WordBreak::Normal, ..TextWrap::NORMAL }, "abcdefghij", false, 4.0),
        (TextWrap { overflow: OverflowWrap::BreakWord, word_break: WordBreak::Normal, ..TextWrap::NORMAL }, "abcdefghij", true, 4.0),
        (TextWrap::NORMAL, "abcdefghij", false, 1.0),
        (TextWrap { overflow: OverflowWrap::Normal, word_break: WordBreak::BreakAll, ..TextWrap::NORMAL }, "ab cdefgh", false, 3.0),
    ] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = sized(30.0, 0.0);
        container.layout.display = Display::Block;
        container.layout.height = Length::Auto;
        container.strut = Some(Strut { font, style: SET });
        let mut leaf = text_leaf(Style::default(), font, &mut text, string);
        leaf.layout.inline = true;
        if let Some(leaf_text) = leaf.text.as_mut() {
            leaf_text.style.wrap = wrap;
        }
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        if in_span {
            let mut span = Style::default();
            span.layout.display = Display::Block;
            span.layout.inline = true;
            span.layout.shrink = 1.0;
            span.layout.position = Position::Static;
            span.strut = Some(Strut { font, style: SET });
            operations.push(insert(Some(1), span));
            operations.push(insert(Some(2), leaf));
        } else {
            operations.push(insert(Some(1), leaf));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].3, lines * 18.0, "{wrap:?} {string} {in_span}: {rects:?}");
    }
}

/// A run's min-content size counts a word that may break anywhere letter by letter (`overflow-wrap: anywhere`,
/// Edge 158 probed): a flex item of "abcdefghij" (letters 8) shrinks to its 30 wide row and takes four lines;
/// with `break-word` its min-content keeps the word whole, 80, on one line.
#[test]
fn a_run_s_min_content_breaks_an_anywhere_word() {
    use crate::flex::Position;
    use crate::retained::Strut;
    use crate::text::{OverflowWrap, TextWrap, WordBreak};
    for (overflow, expected) in [(OverflowWrap::Anywhere, (30.0, 72.0)), (OverflowWrap::BreakWord, (80.0, 18.0))] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut row = sized(30.0, 0.0);
        row.layout.height = Length::Auto;
        row.layout.position = Position::Static;
        let mut item = sized(0.0, 0.0);
        item.layout.display = Display::Block;
        (item.layout.width, item.layout.height) = (Length::Auto, Length::Auto);
        item.layout.shrink = 1.0;
        item.strut = Some(Strut { font, style: SET });
        let mut leaf = text_leaf(Style::default(), font, &mut text, "abcdefghij");
        leaf.layout.inline = true;
        if let Some(leaf_text) = leaf.text.as_mut() {
            leaf_text.style.wrap = TextWrap { overflow, word_break: WordBreak::Normal, ..TextWrap::NORMAL };
        }
        let ids = apply(
            &mut document,
            &[insert(None, root), insert(Some(0), row), insert(Some(1), item), insert(Some(2), leaf)],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[2].2, rects[2].3), expected, "{overflow:?}");
    }
}

/// A box whose width comes from its height through its ratio is never narrower than its min-content size (CSS Sizing 4
/// §5.1, its automatic minimum; Edge 158, WPT css-sizing `aspect-ratio/block-aspect-ratio-015`): `height: 100px;
/// aspect-ratio: 1/2` is 50 wide alone, 100 wide around a 100 wide child; `min-width: 0` or overflow keeps it at 50.
#[test]
fn a_ratio_width_is_never_below_the_min_content_size() {
    use crate::flex::Position;
    for (child, min_zero, overflow, expected) in [
        (false, false, Overflow::Visible, 50.0),
        (true, false, Overflow::Visible, 100.0),
        (true, true, Overflow::Visible, 50.0),
        (true, false, Overflow::Hidden, 50.0),
    ] {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut ratio = sized(0.0, 100.0);
        ratio.layout.display = Display::Block;
        ratio.layout.position = Position::Static;
        ratio.layout.width = Length::Auto;
        ratio.layout.aspect_ratio = Some(0.5);
        ratio.layout.overflow = overflow;
        if min_zero {
            ratio.layout.min_width = Length::Points(0.0);
        }
        let mut inner = sized(100.0, 10.0);
        inner.layout.display = Display::Block;
        inner.layout.position = Position::Static;
        let mut operations = vec![insert(None, root), insert(Some(0), ratio)];
        if child {
            operations.push(insert(Some(1), inner));
        }
        let ids = apply(&mut document, &operations, "");
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].2, expected, "child {child}, min-width 0 {min_zero}, {overflow:?}");
    }
}

/// A block inside an inline box (CSS 2.1 §9.2.1.1), as Edge 158 lays it out: the line before it ends, the block takes
/// a line of its own as wide as the line and as tall as its margin box (no strut), the line after it holds the rest; the
/// inline box spans them all, as wide as the line; a block alone in an inline box makes no line before or after it.
#[test]
fn a_block_inside_an_inline_box_takes_a_line_of_its_own() {
    use crate::flex::Position;
    use crate::retained::Strut;
    let (mut split, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = sized(300.0, 0.0);
    container.layout.display = Display::Block;
    container.layout.height = Length::Auto;
    container.strut = Some(Strut { font, style: SET });
    let inline = |style: Style| {
        let mut style = style;
        style.layout.display = Display::Block;
        style.layout.inline = true;
        style.layout.shrink = 1.0;
        style
    };
    let mut span = inline(Style::default());
    span.layout.position = Position::Static;
    let mut block = sized(0.0, 10.0);
    block.layout.display = Display::Block;
    block.layout.position = Position::Static;
    block.layout.width = Length::Auto;
    block.layout.margin.top = Length::Points(5.0);
    block.layout.margin.bottom = Length::Points(5.0);
    let before = inline(text_leaf(Style::default(), font, &mut text, "ab "));
    let first = inline(text_leaf(Style::default(), font, &mut text, "cd "));
    let last = inline(text_leaf(Style::default(), font, &mut text, " ef"));
    let after = inline(text_leaf(Style::default(), font, &mut text, " gh"));
    let ids = apply(
        &mut split,
        &[
            insert(None, root),
            insert(Some(0), container),
            insert(Some(1), before),
            insert(Some(1), span),
            insert(Some(3), first),
            insert(Some(3), block),
            insert(Some(3), last),
            insert(Some(1), after),
        ],
        &text,
    );
    let rects = rects_of(&split, &ids);
    // Two lines of the strut's 18 and the block's line of 20 between them.
    assert_eq!(rects[1], (0.0, 0.0, 300.0, 56.0));
    assert_eq!(rects[5], (0.0, 23.0, 300.0, 10.0));
    // The inline box spans the block's line, as wide as the line.
    assert_eq!((rects[3].0, rects[3].2), (0.0, 300.0));
    assert!(rects[3].1 < 18.0 && rects[3].1 + rects[3].3 > 38.0);
    // The text after the block is on the third line.
    assert!(rects[6].1 >= 38.0, "{:?}", rects[6]);

    // A block alone in an inline box: no line before or after it.
    let (mut document, _) = document();
    let mut alone = sized(0.0, 10.0);
    alone.layout.display = Display::Block;
    alone.layout.position = Position::Static;
    alone.layout.width = Length::Auto;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), container),
            insert(Some(1), span),
            insert(Some(2), alone),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 300.0, 10.0));
    assert_eq!(rects[3], (0.0, 0.0, 300.0, 10.0));

    // A table cell in an inline box is in an anonymous `inline-table` (CSS Tables 3 §3.9): it stays on the line.
    let (mut cells, font) = self::document();
    let mut text = String::new();
    let mut cell = sized(40.0, 10.0);
    cell.layout.display = Display::TableCell;
    cell.layout.position = Position::Static;
    let before = inline(text_leaf(Style::default(), font, &mut text, "ab "));
    let ids = apply(
        &mut cells,
        &[
            insert(None, root),
            insert(Some(0), container),
            insert(Some(1), before),
            insert(Some(1), span),
            insert(Some(3), cell),
        ],
        &text,
    );
    let rects = rects_of(&cells, &ids);
    assert_eq!(rects[1].3, 18.0, "{:?}", rects[1]);
    assert!(rects[4].0 > 0.0 && rects[4].1 < 18.0, "{:?}", rects[4]);
}

/// Subgrids (CSS Grid 2 §9) as Edge 158 lays them out: a row subgrid's items in its parent's rows, its own gap
/// centered in its parent's gutter (items 30 apart in rows of 30 with a gap of 10: at 0 and 35) and its bottom border
/// on its last row though no item is there (40); a subgrid in both axes sizes its parent's columns with its items, its
/// padding and half the difference of its gap from its parent's as extra margins (columns 40 and 45 for items 30 and
/// 40, padding 5, gaps 20 in 10); its lines take its parent's names beside its own.
#[test]
fn subgrids_lay_out_as_edge_does() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let line = |number| GridLine::Line {
        number,
        named: false,
    };
    let auto = (GridLine::Auto, GridLine::Auto);
    // Rows: a gap of its own, a border on a row no item is in.
    let (mut document, _) = self::document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        100.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "auto auto"),
            (grid_part::TEMPLATE_ROWS, "auto auto auto"),
        ],
    );
    grid.layout.justify_content = flex::JustifyContent::FlexStart;
    grid.layout.align_content = flex::AlignContent::FlexStart;
    let x = |row| grid_item(30.0, (line(1), GridLine::Auto), (line(row), GridLine::Auto));
    let mut rows = grid_container(
        &mut text,
        0.0,
        (0.0, 10.0),
        &[(grid_part::TEMPLATE_ROWS, "subgrid")],
    );
    rows.layout.width = Length::Auto;
    rows.layout.column_gap = Length::Auto;
    (rows.layout.grid.column_start, rows.layout.grid.column_end) = (line(2), GridLine::Auto);
    (rows.layout.grid.row_start, rows.layout.grid.row_end) = (
        line(1),
        GridLine::Span {
            count: 3,
            named: false,
        },
    );
    rows.layout.border.bottom = 40.0;
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), x(1)),
            insert(Some(0), x(2)),
            insert(Some(0), rows),
            insert(Some(3), grid_item(10.0, auto, auto)),
            insert(Some(3), grid_item(10.0, auto, auto)),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 100.0, 100.0),
            (0.0, 0.0, 0.0, 30.0),
            (0.0, 30.0, 0.0, 30.0),
            (0.0, 0.0, 0.0, 100.0),
            (0.0, 0.0, 0.0, 10.0),
            (0.0, 35.0, 0.0, 10.0),
        ]
    );

    // Both axes: the parent's columns from the subgrid's items, padding and gap difference.
    let (mut document, _) = self::document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        300.0,
        (10.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "auto auto auto")],
    );
    grid.layout.justify_content = flex::JustifyContent::FlexStart;
    let fixed = |width: f64| {
        let mut item = grid_item(10.0, auto, auto);
        item.layout.width = Length::Points(width);
        item
    };
    let mut first = fixed(15.0);
    (first.layout.grid.column_start, first.layout.grid.column_end) = (line(1), GridLine::Auto);
    let mut both = grid_container(
        &mut text,
        0.0,
        (20.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "subgrid"),
            (grid_part::TEMPLATE_ROWS, "subgrid"),
        ],
    );
    both.layout.width = Length::Auto;
    both.layout.row_gap = Length::Auto;
    both.layout.padding.left = Length::Points(5.0);
    (both.layout.grid.column_start, both.layout.grid.column_end) = (line(2), line(4));
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), first),
            insert(Some(0), both),
            insert(Some(2), fixed(30.0)),
            insert(Some(2), fixed(40.0)),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 300.0, 10.0),
            (0.0, 0.0, 15.0, 10.0),
            (25.0, 0.0, 95.0, 10.0),
            (30.0, 0.0, 30.0, 10.0),
            (80.0, 0.0, 40.0, 10.0),
        ]
    );

    // Names: `[a] 50 [b] 50 [a] 50 [b]` with `subgrid [x] [] [y]` across it: `b / a` is the first track, `x / y` the
    // first two, `span b / -1` the last two.
    let (mut document, _) = self::document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        300.0,
        (0.0, 0.0),
        &[(
            grid_part::TEMPLATE_COLUMNS,
            "[a] 50px [b] 50px [a] 50px [b]",
        )],
    );
    let mut names = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "subgrid [x] [] [y]")],
    );
    names.layout.width = Length::Auto;
    names.layout.align_self = Align::Auto;
    (names.layout.grid.column_start, names.layout.grid.column_end) = (line(1), line(4));
    let named = GridLine::Line {
        number: 0,
        named: true,
    };
    let between = |text: &mut String, (start, end): (GridLine, GridLine), names: (&str, &str)| {
        let mut item = grid_item(10.0, (start, end), auto);
        item.grid = grid_text(
            text,
            &[
                (grid_part::COLUMN_START, names.0),
                (grid_part::COLUMN_END, names.1),
            ],
        );
        item
    };
    let one = between(&mut text, (named, named), ("b", "a"));
    let two = between(&mut text, (named, named), ("x", "y"));
    let three = between(
        &mut text,
        (
            GridLine::Span {
                count: 1,
                named: true,
            },
            line(-1),
        ),
        ("b", ""),
    );
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), names),
            insert(Some(1), one),
            insert(Some(1), two),
            insert(Some(1), three),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 300.0, 30.0),
            (0.0, 0.0, 150.0, 30.0),
            (0.0, 0.0, 50.0, 10.0),
            (0.0, 10.0, 100.0, 10.0),
            (50.0, 20.0, 100.0, 10.0),
        ]
    );

    // A row subgrid's width follows the rows it takes (WPT `row-subgrid-intrinsic-size-transfer-001`): an item of
    // ratio 1 and 100% high in a row of 100 makes the subgrid, and its parent at its max-content width, 100 wide.
    let (mut document, _) = self::document();
    let mut text = String::new();
    let mut row = sized(1000.0, 600.0);
    row.layout.align_items = Align::FlexStart;
    let mut grid = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "auto"),
            (grid_part::TEMPLATE_ROWS, "100px"),
        ],
    );
    grid.layout.width = Length::Auto;
    let mut rows = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_ROWS, "subgrid")],
    );
    rows.layout.width = Length::Auto;
    rows.layout.row_gap = Length::Auto;
    let mut square = grid_item(0.0, auto, auto);
    square.layout.height = Length::Percent(100.0);
    square.layout.aspect_ratio = Some(1.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, row),
            insert(Some(0), grid),
            insert(Some(1), rows),
            insert(Some(2), square),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(
        rects[1..],
        [
            (0.0, 0.0, 100.0, 100.0),
            (0.0, 0.0, 100.0, 100.0),
            (0.0, 0.0, 100.0, 100.0),
        ]
    );

    // Baselines shared with the parent's row (as Edge): a 16 × 16 item and a subgrid's, below its margin, border and
    // padding (15, 9, 6), both at 30; a 40 high item and a subgrid's 16 high one below a padding of 6, at 0 and 24.
    for (edges, tall, expected) in [
        (
            (15.0, 9.0, 6.0),
            16.0,
            [
                (0.0, 0.0, 50.0, 55.0),
                (0.0, 30.0, 16.0, 16.0),
                (16.0, 15.0, 34.0, 40.0),
                (25.0, 30.0, 16.0, 16.0),
            ],
        ),
        (
            (0.0, 0.0, 6.0),
            40.0,
            [
                (0.0, 0.0, 32.0, 40.0),
                (0.0, 0.0, 16.0, 40.0),
                (16.0, 0.0, 16.0, 40.0),
                (16.0, 24.0, 16.0, 16.0),
            ],
        ),
    ] {
        let (mut document, _) = self::document();
        let mut text = String::new();
        let mut row = sized(1000.0, 600.0);
        row.layout.align_items = Align::FlexStart;
        let mut grid = grid_container(
            &mut text,
            0.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, "auto auto")],
        );
        grid.layout.width = Length::Auto;
        let based = |height: f64| {
            let mut item = grid_item(height, auto, auto);
            item.layout.width = Length::Points(16.0);
            item.layout.align_self = Align::Baseline;
            item
        };
        let mut rows = grid_container(
            &mut text,
            0.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_ROWS, "subgrid")],
        );
        rows.layout.width = Length::Auto;
        rows.layout.row_gap = Length::Auto;
        let (margin, border, padding) = edges;
        rows.layout.margin.top = Length::Points(margin);
        rows.layout.border = flex::Edges::all(border);
        rows.layout.padding.top = Length::Points(padding);
        let ids = apply(
            &mut document,
            &[
                insert(None, row),
                insert(Some(0), grid),
                insert(Some(1), based(tall)),
                insert(Some(1), rows),
                insert(Some(3), based(16.0)),
            ],
            &text,
        );
        assert_eq!(rects_of(&document, &ids)[1..], expected);
    }
}

/// A subgrid in the other direction than its parent's (CSS Grid 2 §9; Edge 158, WPT css-grid
/// `subgrid/line-names-005`, `subgrid/writing-directions-001`): an `rtl` column subgrid across the three columns of an
/// `ltr` grid `[a] 50px [b] 50px [a] 50px [b]` takes them from the right, its first track is its parent's last, and the
/// names it inherits are counted from its own start: its line 1 is its parent's line 4 (`b`), its line 2 its parent's
/// line 3 (`a`). Its items `1`, `a` and `b` are at 100, 50 and 100.
#[test]
fn a_subgrid_in_the_other_direction_maps_its_lines() {
    use crate::flex::{Direction, GridLine};
    use crate::retained::grid_part;
    let (mut document, _) = self::document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        300.0,
        (0.0, 0.0),
        &[(
            grid_part::TEMPLATE_COLUMNS,
            "[a] 50px [b] 50px [a] 50px [b]",
        )],
    );
    let mut subgrid = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "subgrid")],
    );
    subgrid.layout.width = Length::Auto;
    subgrid.layout.align_self = Align::Auto;
    subgrid.layout.text_direction = Direction::Rtl;
    let line = |number| GridLine::Line {
        number,
        named: false,
    };
    (subgrid.layout.grid.column_start, subgrid.layout.grid.column_end) = (line(1), line(4));
    let auto = (GridLine::Auto, GridLine::Auto);
    let item = |text: &mut String, start: GridLine, name: &str| {
        let mut item = grid_item(10.0, (start, GridLine::Auto), auto);
        item.layout.text_direction = Direction::Rtl;
        item.grid = grid_text(text, &[(grid_part::COLUMN_START, name)]);
        item
    };
    let named = GridLine::Line {
        number: 0,
        named: true,
    };
    let first = item(&mut text, line(1), "");
    let a = item(&mut text, named, "a");
    let b = item(&mut text, named, "b");
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), subgrid),
            insert(Some(1), first),
            insert(Some(1), a),
            insert(Some(1), b),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 300.0, 20.0),
            (0.0, 0.0, 150.0, 20.0),
            (100.0, 0.0, 50.0, 10.0),
            (50.0, 0.0, 50.0, 10.0),
            (100.0, 10.0, 50.0, 10.0),
        ]
    );
}

/// An area only partly over a subgrid is cut to it (CSS Grid 2 §9.2; Edge 158, WPT css-grid `subgrid/line-names-005`):
/// `a a a .` over four columns of 50 and a subgrid on lines 2 to 5, `grid-column: a` there is its first two tracks
/// (its `a-start` on its first line), at 50, 100 wide.
#[test]
fn a_subgrid_cuts_the_areas_it_is_partly_over() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = self::document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        200.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "50px 50px 50px 50px"),
            (grid_part::TEMPLATE_AREAS, "\"a a a .\""),
        ],
    );
    let mut subgrid = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "subgrid")],
    );
    subgrid.layout.width = Length::Auto;
    subgrid.layout.align_self = Align::Auto;
    let line = |number| GridLine::Line {
        number,
        named: false,
    };
    (subgrid.layout.grid.column_start, subgrid.layout.grid.column_end) = (line(2), line(5));
    let named = GridLine::Line {
        number: 0,
        named: true,
    };
    let mut item = grid_item(10.0, (named, named), (GridLine::Auto, GridLine::Auto));
    item.grid = grid_text(
        &mut text,
        &[(grid_part::COLUMN_START, "a"), (grid_part::COLUMN_END, "a")],
    );
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), subgrid),
            insert(Some(1), item),
        ],
        &text,
    );
    assert_eq!(rects_of(&document, &ids)[2], (50.0, 0.0, 100.0, 10.0));

    // Its own areas end at its last line (`subgrid/line-names-006`): `. a a a` in a subgrid of two tracks puts its
    // last `a-end` on its line 2, an item from there in its last track (at 100).
    let (mut document, _) = self::document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        200.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "50px 50px 50px 50px")],
    );
    let mut subgrid = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "subgrid"),
            (grid_part::TEMPLATE_AREAS, "\". a a a\""),
        ],
    );
    subgrid.layout.width = Length::Auto;
    subgrid.layout.align_self = Align::Auto;
    (subgrid.layout.grid.column_start, subgrid.layout.grid.column_end) = (line(2), line(4));
    let mut item = grid_item(
        10.0,
        (
            GridLine::Line {
                number: -1,
                named: true,
            },
            GridLine::Auto,
        ),
        (GridLine::Auto, GridLine::Auto),
    );
    item.grid = grid_text(&mut text, &[(grid_part::COLUMN_START, "a-end")]);
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), subgrid),
            insert(Some(1), item),
        ],
        &text,
    );
    assert_eq!(rects_of(&document, &ids)[2], (100.0, 0.0, 50.0, 10.0));
}

/// A subgrid nested in one of the other direction is turned back (Edge 158, WPT css-grid `subgrid/line-names-012`): in
/// ten columns of 30, a right-to-left subgrid `[][][a]` on lines 2 to 7 and in it a left-to-right one `[a][][]` on its
/// lines 2 to 4 (from 90 to 150), its `a` is its first line (at 90) and its last `a` its parent's (at 120).
#[test]
fn a_subgrid_in_a_subgrid_of_the_other_direction_keeps_its_own() {
    use crate::flex::{Direction, GridLine};
    use crate::retained::grid_part;
    let (mut document, _) = self::document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        300.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "repeat(10, 30px)")],
    );
    let line = |number| GridLine::Line {
        number,
        named: false,
    };
    let subgrid = |text: &mut String, list: &str, rtl: bool, (start, end): (i32, i32)| {
        let mut subgrid = grid_container(text, 0.0, (0.0, 0.0), &[(grid_part::TEMPLATE_COLUMNS, list)]);
        subgrid.layout.width = Length::Auto;
        subgrid.layout.align_self = Align::Auto;
        subgrid.layout.text_direction = if rtl { Direction::Rtl } else { Direction::Ltr };
        (subgrid.layout.grid.column_start, subgrid.layout.grid.column_end) = (line(start), line(end));
        subgrid
    };
    let outer = subgrid(&mut text, "subgrid [] [] [a]", true, (2, 7));
    let inner = subgrid(&mut text, "subgrid [a] [] []", false, (2, 4));
    let item = |text: &mut String, number: i32| {
        let mut item = grid_item(
            10.0,
            (GridLine::Line { number, named: true }, GridLine::Auto),
            (line(1), GridLine::Auto),
        );
        item.grid = grid_text(text, &[(grid_part::COLUMN_START, "a")]);
        item
    };
    let first = item(&mut text, 1);
    let last = item(&mut text, -1);
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), outer),
            insert(Some(1), inner),
            insert(Some(2), first),
            insert(Some(2), last),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (30.0, 0.0, 150.0, 10.0));
    assert_eq!(rects[2], (90.0, 0.0, 60.0, 10.0));
    assert_eq!(rects[3], (90.0, 0.0, 30.0, 10.0));
    assert_eq!(rects[4], (120.0, 0.0, 30.0, 10.0));
}

/// A vertical-rl subgrid in both axes of a horizontal grid lies across it (CSS Grid 2 §9; Edge 158, WPT css-grid
/// `subgrid/orthogonal-writing-mode-003`): its columns are its parent's rows, its rows its parent's columns from the
/// right. In columns `10px 40px` and rows `10px 20px`, its item on its row 1 and column 2 fills the second column and
/// row; with `auto` tracks there, a 30 × 15 item makes them 30 and 15.
#[test]
fn an_orthogonal_subgrid_lies_across_its_parent() {
    use crate::flex::{GridLine, WritingMode};
    use crate::retained::grid_part;
    let line = |number| GridLine::Line {
        number,
        named: false,
    };
    let lay_out = |columns: &str, rows: &str, width: f64, size: Option<(f64, f64)>| {
        let (mut document, _) = self::document();
        let mut text = String::new();
        let grid = grid_container(
            &mut text,
            width,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, columns), (grid_part::TEMPLATE_ROWS, rows)],
        );
        let mut subgrid = grid_container(
            &mut text,
            0.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, "subgrid"), (grid_part::TEMPLATE_ROWS, "subgrid")],
        );
        subgrid.layout.width = Length::Auto;
        subgrid.layout.align_self = Align::Auto;
        subgrid.layout.writing_mode = WritingMode::VerticalRl;
        (subgrid.layout.grid.column_start, subgrid.layout.grid.column_end) = (line(1), line(3));
        (subgrid.layout.grid.row_start, subgrid.layout.grid.row_end) = (line(1), line(3));
        let mut item = grid_item(0.0, (line(2), GridLine::Auto), (line(1), GridLine::Auto));
        (item.layout.width, item.layout.height) = size.map_or((Length::Auto, Length::Auto), |(width, height)| {
            (Length::Points(width), Length::Points(height))
        });
        let ids = apply(
            &mut document,
            &[insert(None, grid), insert(Some(0), subgrid), insert(Some(1), item)],
            &text,
        );
        let rects = rects_of(&document, &ids);
        (rects[1], rects[2])
    };
    assert_eq!(
        lay_out("10px 40px", "10px 20px", 50.0, None),
        ((0.0, 0.0, 50.0, 30.0), (10.0, 10.0, 40.0, 20.0))
    );
    assert_eq!(
        lay_out("10px auto", "10px auto", 40.0, Some((30.0, 15.0))),
        ((0.0, 0.0, 40.0, 25.0), (10.0, 10.0, 30.0, 15.0))
    );
}

/// A box with a ratio stretched to its row sizes its automatic column from the row's height (as Edge 158): an empty
/// 1/1 box beside a 10 × 100 one makes its column 100 wide; in a subgrid in both axes (WPT
/// `subgrid-item-aspect-ratio-001`), it makes its subgrid and its parent's column 100 wide in a row of 100.
#[test]
fn a_stretched_ratio_sizes_its_column_from_its_row() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    let square = || {
        let mut item = grid_item(0.0, auto, auto);
        item.layout.height = Length::Auto;
        item.layout.aspect_ratio = Some(1.0);
        item.layout.align_self = Align::Stretch;
        item
    };
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        756.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "auto auto")],
    );
    grid.layout.justify_content = flex::JustifyContent::FlexStart;
    let mut sibling = grid_item(100.0, auto, auto);
    sibling.layout.width = Length::Points(10.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), square()),
            insert(Some(0), sibling),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids)[1..],
        [(0.0, 0.0, 100.0, 100.0), (100.0, 0.0, 10.0, 100.0)]
    );

    let (mut document, _) = self::document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        1000.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "auto"),
            (grid_part::TEMPLATE_ROWS, "100px"),
        ],
    );
    grid.layout.justify_content = flex::JustifyContent::FlexStart;
    let mut both = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "subgrid"),
            (grid_part::TEMPLATE_ROWS, "subgrid"),
        ],
    );
    both.layout.width = Length::Auto;
    both.layout.row_gap = Length::Auto;
    both.layout.column_gap = Length::Auto;
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), both),
            insert(Some(1), square()),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 1000.0, 100.0),
            (0.0, 0.0, 100.0, 100.0),
            (0.0, 0.0, 100.0, 100.0),
        ]
    );
}

/// A single-line row flex container sized by its content in less room than it wants is fit-content wide, never below
/// its min-content width (WPT css-flexbox `intrinsic-size/row-001`, as Edge 158): floated in a 0 wide block, around an
/// inflexible item holding two 100 wide floats (min-content 100, max-content 200), it is 100 wide, the item 200.
#[test]
fn a_flex_row_is_never_narrower_than_its_min_content() {
    use crate::flex::{Float, Position};
    let block = |width: Length| {
        let mut style = sized(0.0, 0.0);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.layout.width = width;
        style.layout.height = Length::Auto;
        style
    };
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut float = block(Length::Points(100.0));
    float.layout.float = Float::Left;
    float.layout.height = Length::Points(10.0);
    let mut flex = sized(0.0, 100.0);
    flex.layout.width = Length::Auto;
    flex.layout.float = Float::Left;
    flex.layout.position = Position::Static;
    flex.layout.align_items = Align::Stretch;
    let mut item = block(Length::Auto);
    item.layout.grow = 0.0;
    item.layout.shrink = 0.0;
    item.layout.align_self = Align::Auto;
    let mut zero = block(Length::Points(0.0));
    zero.layout.height = Length::Auto;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), zero),
            insert(Some(1), flex),
            insert(Some(2), item),
            insert(Some(3), float),
            insert(Some(3), float),
        ],
        "",
    );
    assert_eq!(
        rects_of(&document, &ids)[2..4],
        [(0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 200.0, 100.0)]
    );
}

/// A column-wrap flex container's max-content width breaks its items into columns in `order` (WPT css-flexbox
/// `intrinsic-size/col-wrap-006`, as Edge 158): 90, 100 and 10 high items ordered 0, 2, 1 in a column of 100 make
/// two columns of 50 (90 + 10, then 100), not three.
#[test]
fn a_column_wrap_width_follows_order() {
    use crate::flex::{FlexDirection, FlexWrap};
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.align_items = Align::FlexStart;
    let mut column = sized(0.0, 100.0);
    column.layout.width = Length::MaxContent;
    column.layout.direction = FlexDirection::Column;
    column.layout.wrap = FlexWrap::Wrap;
    let item = |height: f64, order: i32| {
        let mut item = sized(50.0, height);
        item.layout.grow = 0.0;
        item.layout.shrink = 0.0;
        item.layout.min_height = Length::Points(0.0);
        item.layout.order = order;
        item
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), column),
            insert(Some(1), item(90.0, 0)),
            insert(Some(1), item(100.0, 2)),
            insert(Some(1), item(10.0, 1)),
        ],
        "",
    );
    assert_eq!(
        rects_of(&document, &ids)[1..],
        [
            (0.0, 0.0, 100.0, 100.0),
            (0.0, 0.0, 50.0, 90.0),
            (50.0, 0.0, 50.0, 100.0),
            (0.0, 90.0, 50.0, 10.0),
        ]
    );
}

/// An absolute child of a flex container is alone on its line for its static position: `space-around` and
/// `space-evenly` center it though it overflows (as Edge 158 lays out WPT css-flexbox
/// `abspos/flex-abspos-staticpos-justify-content-001`): 60 wide in a 40 wide row, at -10; in-flow items overflowing
/// the same way stay at the start.
#[test]
fn space_around_centers_an_absolute_flex_child() {
    use crate::flex::{JustifyContent, Position};
    for justify in [JustifyContent::SpaceAround, JustifyContent::SpaceEvenly] {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut flex = sized(40.0, 10.0);
        flex.layout.position = Position::Relative;
        flex.layout.justify_content = justify;
        let mut absolute = sized(60.0, 5.0);
        absolute.layout.position = Position::Absolute;
        let mut flexed = sized(40.0, 10.0);
        flexed.layout.justify_content = justify;
        let mut item = sized(30.0, 5.0);
        item.layout.shrink = 0.0;
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), flex),
                insert(Some(1), absolute),
                insert(Some(0), flexed),
                insert(Some(3), item),
                insert(Some(3), item),
            ],
            "",
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[2], (-10.0, 0.0, 60.0, 5.0), "{justify:?}");
        assert_eq!((rects[4].0, rects[5].0), (0.0, 30.0), "{justify:?}");
    }
}

/// In a multi-line column flex container, an item not stretched fits in its line, not in the container (WPT
/// css-flexbox `align-self-016`, as Edge 158): beside a 200 wide sibling in a 100 wide column, a start-aligned item
/// holding two 100 wide floats is 200 wide, its floats side by side, its height its flex base size (200, the floats
/// stacked at 100).
#[test]
fn a_column_wrap_item_fits_in_its_line() {
    use crate::flex::{FlexDirection, FlexWrap, Float, Position};
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut column = sized(100.0, 0.0);
    column.layout.height = Length::Auto;
    column.layout.direction = FlexDirection::Column;
    column.layout.wrap = FlexWrap::Wrap;
    column.layout.position = Position::Static;
    column.layout.border.right = 100.0;
    column.layout.box_sizing = flex::BoxSizing::ContentBox;
    let mut item = sized(0.0, 0.0);
    item.layout.display = Display::Block;
    item.layout.width = Length::Auto;
    item.layout.height = Length::Auto;
    item.layout.align_self = Align::FlexStart;
    let mut float = sized(100.0, 100.0);
    float.layout.display = Display::Block;
    float.layout.position = Position::Static;
    float.layout.float = Float::Left;
    let mut wide = sized(200.0, 0.0);
    wide.layout.align_self = Align::Auto;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), column),
            insert(Some(1), item),
            insert(Some(2), float),
            insert(Some(2), float),
            insert(Some(1), wide),
        ],
        "",
    );
    assert_eq!(
        rects_of(&document, &ids)[1..],
        [
            (0.0, 0.0, 200.0, 200.0),
            (0.0, 0.0, 200.0, 200.0),
            (0.0, 0.0, 100.0, 100.0),
            (100.0, 0.0, 100.0, 100.0),
            (0.0, 200.0, 200.0, 0.0),
        ]
    );
}

/// Paint text runs separated by forced breaks. The face uses 8 px letters,
/// 4 px spaces and a 12 px ellipsis or three 4 px dots.
fn painted_clamp(
    width: f64,
    lines: u32,
    height: Length,
    style: TextStyle,
    ellipsis: bool,
    runs: &[&str],
) -> DisplayList {
    use crate::retained::Strut;
    let (mut document, _) = document();
    let mut glyphs = vec![(32, 4.0), (46, 4.0)];
    glyphs.extend(('a'..='z').map(|c| (c as u32, 8.0)));
    if ellipsis {
        glyphs.push(('…' as u32, 12.0));
    }
    let face = Font::new(font().metrics(), &glyphs).unwrap();
    let font = document.add_font(Arc::new(face)).unwrap();
    let mut block = static_block(width, 0.0);
    block.layout.display = Display::FlowRoot;
    block.layout.height = height;
    block.layout.line_clamp = lines;
    block.strut = Some(Strut { font, style });
    let mut br = inline_level(Style::default());
    br.line_break = true;
    let mut text = String::new();
    let mut ops = vec![insert(None, static_block(400.0, 200.0)), insert(Some(0), block)];
    for (index, run) in runs.iter().enumerate() {
        if index > 0 {
            ops.push(insert(Some(1), br));
        }
        if !run.is_empty() {
            let mut word = inline_level(text_leaf(Style::default(), font, &mut text, run));
            word.text.as_mut().unwrap().style = style;
            ops.push(insert(Some(1), word));
        }
    }
    apply(&mut document, &ops, &text);
    let list = document.display_list();
    assert_eq!(list, document.display_list());
    list
}

/// The marker only appears when another line follows. A final break alone
/// and trailing collapsible whitespace do not count as additional lines.
#[test]
fn line_clamp_paints_the_last_visible_line() {
    for (width, lines, height, tail, expected, marker) in [
        (84.0, 2, Length::Auto, Some("third"), "secondli…", Some(68.0)),
        (96.0, 2, Length::Auto, Some("third"), "secondline…", Some(84.0)),
        (84.0, 2, Length::Auto, None, "secondline", None),
        (84.0, 2, Length::Auto, Some(""), "secondline", None),
        (84.0, 2, Length::Auto, Some(" "), "secondline", None),
        (84.0, 3, Length::Auto, Some("third"), "secondline", None),
        (84.0, 0, Length::Auto, Some("third"), "secondline", None),
        (84.0, 2, Length::Points(90.0), Some("third"), "secondline", None),
    ] {
        let mut runs = vec!["first", "second line"];
        runs.extend(tail);
        let list = painted_clamp(width, lines, height, SET, true, &runs);
        let run = list.commands.iter().find_map(|command| match *command {
            PaintCommand::Text { first_glyph, glyph_count, line, .. } if line.y == 18.0 => {
                assert!(line.width <= width);
                Some(&list.glyphs[first_glyph as usize..(first_glyph + glyph_count) as usize])
            }
            _ => None,
        }).unwrap();
        assert_eq!(run.iter().map(|glyph| glyph.character).collect::<String>(), expected);
        assert_eq!(run.iter().find(|glyph| glyph.character == '…').map(|glyph| glyph.x), marker);
    }
}

#[test]
fn line_clamp_accounts_for_alignment_and_indent() {
    use crate::text::TextIndent;
    for (width, align, indent, expected, x) in [
        (40.0, TextAlign::Center, 0.0, "abc…", 28.0),
        (40.0, TextAlign::End, 0.0, "ab…", 24.0),
        (64.0, TextAlign::Center, 0.0, "abcd…", 48.0),
        (40.0, TextAlign::Start, 8.0, "ab…", 24.0),
    ] {
        let indent = TextIndent { value: indent, percent: false };
        let style = TextStyle { align, indent, ..SET };
        let list = painted_clamp(width, 1, Length::Auto, style, true, &["abcd", "e"]);
        let marker = list.glyphs.iter().position(|g| g.character == '…').unwrap();
        let shown = list.glyphs[..=marker].iter().map(|g| g.character).collect::<String>();
        assert_eq!(shown, expected, "{width}, {align:?}, {indent:?}");
        assert_eq!(list.glyphs[marker].x, x);
        assert!(x + 12.0 <= width);
    }
}

#[test]
fn line_clamp_keeps_clusters_and_preserved_spaces() {
    use crate::text::WhiteSpace;
    for (width, first, white_space, ellipsis, expected, x) in [
        (28.0, "aa\u{301}bc", WhiteSpace::Normal, true, "aa\u{301}…", 16.0),
        (40.0, "abcd", WhiteSpace::Normal, false, "abc...", 24.0),
        (84.0, "abc  ", WhiteSpace::Normal, true, "abc…", 24.0),
        (84.0, "abc  ", WhiteSpace::Pre, true, "abc…", 32.0),
    ] {
        let style = TextStyle { white_space, ..SET };
        let list = painted_clamp(width, 1, Length::Auto, style, ellipsis, &[first, "d"]);
        let glyphs = &list.glyphs[..expected.chars().count()];
        assert_eq!(glyphs.iter().map(|glyph| glyph.character).collect::<String>(), expected);
        assert_eq!(glyphs.iter().find(|g| matches!(g.character, '…' | '.')).unwrap().x, x);
    }
    let soft = painted_clamp(36.0, 1, Length::Auto, SET, true, &["abcd e"]);
    assert_eq!(soft.glyphs.iter().take(4).map(|g| g.character).collect::<String>(), "abc…");
    let blank = painted_clamp(40.0, 2, Length::Auto, SET, true, &["a", "", "b"]);
    assert_eq!(blank.glyphs.iter().map(|g| g.character).collect::<String>(), "a…b");
}

/// `-webkit-line-clamp` (document ABI 32) as Edge 158 lays it out: a clamping box with an automatic height counts the
/// line boxes of its formatting context (into its in-flow blocks, not into a flex box) and ends after the Nth, its
/// bottom padding after it; a block holding that line ends there too; what comes after keeps its place and overflows;
/// a definite height, or more lines than the content has, changes nothing.
#[test]
fn line_clamp_lays_out_as_edge_does() {
    use crate::flex::Position;
    let line = || {
        let mut style = sized(50.0, 20.0);
        style.layout.display = Display::FlowRoot;
        style.layout.inline = true;
        style.layout.position = Position::Static;
        style.layout.align_self = Align::FlexStart;
        style
    };
    let block = |height: Length| {
        let mut style = sized(0.0, 0.0);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.layout.width = Length::Auto;
        style.layout.height = height;
        style.strut = Some(crate::retained::Strut {
            font: 0,
            style: SET,
        });
        style
    };
    let clamping = |lines: u32| {
        let mut style = block(Length::Auto);
        style.layout.display = Display::FlowRoot;
        style.layout.width = Length::Points(60.0);
        style.layout.line_clamp = lines;
        style
    };
    let lay_out = |ops: Vec<Mutation>| {
        let (mut document, _) = self::document();
        let ids = apply(&mut document, &ops, "");
        rects_of(&document, &ids)
    };
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    // Four lines clamped to two: 40 high, the lines after where they were.
    let rects = lay_out(vec![
        insert(None, root),
        insert(Some(0), clamping(2)),
        insert(Some(1), line()),
        insert(Some(1), line()),
        insert(Some(1), line()),
        insert(Some(1), line()),
    ]);
    assert_eq!(rects[1], (0.0, 0.0, 60.0, 40.0));
    assert_eq!((rects[4].1, rects[5].1), (40.0, 60.0));
    // Three lines into two blocks of two: the second block ends after its first line, the block after it follows.
    let rects = lay_out(vec![
        insert(None, root),
        insert(Some(0), clamping(3)),
        insert(Some(1), block(Length::Auto)),
        insert(Some(2), line()),
        insert(Some(2), line()),
        insert(Some(1), block(Length::Auto)),
        insert(Some(5), line()),
        insert(Some(5), line()),
        insert(Some(1), block(Length::Points(7.0))),
    ]);
    assert_eq!(rects[1], (0.0, 0.0, 60.0, 60.0));
    assert_eq!(rects[5], (0.0, 40.0, 60.0, 20.0));
    assert_eq!(rects[7].1, 60.0);
    assert_eq!(rects[8], (0.0, 60.0, 60.0, 7.0));
    // Padding and a margin: 5 + 20 + 3 + 20 + 5.
    let mut padded = clamping(2);
    padded.layout.padding = flex::EdgeLengths::all(Length::Points(5.0));
    padded.layout.box_sizing = flex::BoxSizing::ContentBox;
    let mut spaced = block(Length::Auto);
    spaced.layout.margin.bottom = Length::Points(3.0);
    let rects = lay_out(vec![
        insert(None, root),
        insert(Some(0), padded),
        insert(Some(1), spaced),
        insert(Some(2), line()),
        insert(Some(1), block(Length::Auto)),
        insert(Some(4), line()),
        insert(Some(4), line()),
    ]);
    assert_eq!(rects[1], (0.0, 0.0, 70.0, 53.0));
    assert_eq!(rects[4], (5.0, 28.0, 60.0, 20.0));
    // A flex box is no line: 15 + 20 + 20.
    let mut flexed = sized(0.0, 15.0);
    flexed.layout.width = Length::Auto;
    flexed.layout.position = Position::Static;
    let rects = lay_out(vec![
        insert(None, root),
        insert(Some(0), clamping(2)),
        insert(Some(1), flexed),
        insert(Some(1), line()),
        insert(Some(1), line()),
        insert(Some(1), line()),
    ]);
    assert_eq!(rects[1], (0.0, 0.0, 60.0, 55.0));
    // A definite height, or more lines than there are: as without a clamp.
    let mut tall = clamping(2);
    tall.layout.height = Length::Points(100.0);
    for (clamp, height) in [(tall, 100.0), (clamping(9), 80.0)] {
        let rects = lay_out(vec![
            insert(None, root),
            insert(Some(0), clamp),
            insert(Some(1), line()),
            insert(Some(1), line()),
            insert(Some(1), line()),
            insert(Some(1), line()),
        ]);
        assert_eq!(rects[1].3, height);
    }
}

/// A grid's baselines come from the first and last rows that hold items (CSS Grid 1 §10.8, as Edge 158): an
/// inline-grid of two 20 high rows beside a 50 high inline-block, its one item in its second row with a 6 high
/// inline-block on its line, has its baseline 26 down (20 + 6), so it sits 24 down; without items, at its bottom.
#[test]
fn a_grid_baseline_comes_from_its_first_row_with_items() {
    use crate::flex::{GridLine, Position};
    use crate::retained::{Strut, grid_part};
    let inline_block = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = Display::FlowRoot;
        style.layout.inline = true;
        style.layout.position = Position::Static;
        style
    };
    for (with_item, grid_top) in [(true, 24.0), (false, 10.0)] {
        let (mut document, _) = self::document();
        let mut text = String::new();
        let mut root = sized(756.0, 600.0);
        root.layout.display = Display::Block;
        root.strut = Some(Strut {
            font: 0,
            style: SET,
        });
        let mut grid = grid_container(
            &mut text,
            30.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_ROWS, "20px 20px")],
        );
        grid.layout.inline = true;
        grid.layout.position = Position::Static;
        let mut item = grid_item(
            10.0,
            (GridLine::Auto, GridLine::Auto),
            (
                GridLine::Line {
                    number: 2,
                    named: false,
                },
                GridLine::Auto,
            ),
        );
        item.layout.display = Display::Block;
        item.strut = Some(Strut {
            font: 0,
            style: SET,
        });
        let mut ops = vec![
            insert(None, root),
            insert(Some(0), inline_block(10.0, 50.0)),
            insert(Some(0), grid),
        ];
        if with_item {
            ops.push(insert(Some(2), item));
            ops.push(insert(Some(3), inline_block(5.0, 6.0)));
        }
        let ids = apply(&mut document, &ops, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[2], (10.0, grid_top, 30.0, 40.0), "{with_item}");
        if with_item {
            assert_eq!(rects[3].1, 44.0);
        }
    }
}

/// `flex-wrap: balance` (document ABI 33) as Edge 158 breaks lines: as many as `wrap` makes, the items shared so that
/// the squares of what each line leaves add up to the least (the last line's too), a tie to the earlier lines' holding
/// more: five 40 wide items in 170 make 3 and 2 (not 4 and 1), ten 20 wide ones in 90 make 4, 3 and 3 (not 4, 4 and 2),
/// seven 40 wide ones in 170 make 4 and 3, and 30, 90 and 30 in 120 make 2 and 1; a gap counts.
#[test]
fn balanced_flex_lines_break_as_edge_does() {
    use crate::flex::FlexWrap;
    let lay_out = |widths: &[f64], width: f64, gap: f64| {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut flex = sized(width, 0.0);
        flex.layout.height = Length::Auto;
        flex.layout.wrap = FlexWrap::Balance;
        flex.layout.column_gap = Length::Points(gap);
        flex.layout.align_content = flex::AlignContent::FlexStart;
        let mut ops = vec![insert(None, root), insert(Some(0), flex)];
        for &item_width in widths {
            let mut item = sized(item_width, 10.0);
            item.layout.grow = 0.0;
            item.layout.shrink = 0.0;
            ops.push(insert(Some(1), item));
        }
        let ids = apply(&mut document, &ops, "");
        rects_of(&document, &ids)[2..]
            .iter()
            .map(|rect| (rect.0, rect.1))
            .collect::<Vec<_>>()
    };
    let rows = |lines: &[usize], width: f64, step: f64| {
        let mut out = Vec::new();
        for (line, &count) in lines.iter().enumerate() {
            for at in 0..count {
                out.push((at as f64 * (width + step), line as f64 * 10.0));
            }
        }
        out
    };
    assert_eq!(lay_out(&[40.0; 5], 170.0, 0.0), rows(&[3, 2], 40.0, 0.0));
    assert_eq!(lay_out(&[20.0; 10], 90.0, 0.0), rows(&[4, 3, 3], 20.0, 0.0));
    assert_eq!(lay_out(&[40.0; 7], 170.0, 0.0), rows(&[4, 3], 40.0, 0.0));
    assert_eq!(lay_out(&[40.0; 5], 200.0, 10.0), rows(&[3, 2], 40.0, 10.0));
    assert_eq!(
        lay_out(&[30.0, 90.0, 30.0], 120.0, 0.0),
        [(0.0, 0.0), (30.0, 0.0), (0.0, 10.0)]
    );
    assert_eq!(
        lay_out(&[50.0, 30.0, 30.0, 30.0, 60.0], 120.0, 0.0),
        [
            (0.0, 0.0),
            (50.0, 0.0),
            (80.0, 0.0),
            (0.0, 10.0),
            (30.0, 10.0)
        ]
    );
    // An item counts at nothing at least (WPT `balance/balance-negative-margin-001`): 0 wide with margins of -50 it does
    // not share the line of a 150 wide one in 100, and grows to 200 on its own.
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut flex = sized(100.0, 100.0);
    flex.layout.wrap = FlexWrap::Balance;
    flex.layout.align_content = flex::AlignContent::FlexStart;
    let mut wide = sized(150.0, 50.0);
    wide.layout.grow = 1.0;
    wide.layout.shrink = 1.0;
    let mut thin = sized(0.0, 50.0);
    thin.layout.grow = 1.0;
    thin.layout.shrink = 1.0;
    thin.layout.margin.left = Length::Points(-50.0);
    thin.layout.margin.right = Length::Points(-50.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), flex),
            insert(Some(1), wide),
            insert(Some(1), thin),
        ],
        "",
    );
    assert_eq!(
        rects_of(&document, &ids)[2..],
        [(0.0, 0.0, 100.0, 50.0), (-50.0, 50.0, 200.0, 50.0)]
    );
}

/// An automatic repeat counts the tracks of a `repeat(<count>, ...)` beside it as often as they repeat (as Edge 158,
/// WPT css-grid `subgrid/parent-repeat-auto-fit-001`): `repeat(auto-fit, 10px) repeat(100, 10px)` in 50 repeats once
/// (the hundred others overflow already), so an item at column 3 starts after its collapsed track and one of 10.
#[test]
fn an_automatic_repeat_counts_the_repeats_beside_it() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        50.0,
        (0.0, 0.0),
        &[(
            grid_part::TEMPLATE_COLUMNS,
            "repeat(auto-fit, 10px) repeat(100, 10px)",
        )],
    );
    let item = grid_item(
        10.0,
        (
            GridLine::Line {
                number: 3,
                named: false,
            },
            GridLine::Auto,
        ),
        (GridLine::Auto, GridLine::Auto),
    );
    let ids = apply(
        &mut document,
        &[insert(None, grid), insert(Some(0), item)],
        &text,
    );
    assert_eq!(rects_of(&document, &ids)[1], (10.0, 0.0, 10.0, 10.0));
}

/// A subgrid's item with a ratio stretched to rows that are not fixed sizes nothing in its parent's columns (as Edge
/// 158, WPT css-grid `subgrid/subgrid-item-aspect-ratio-001`): in `auto auto` columns and an automatic row a 10 × 100
/// sibling sizes, the subgrid is 0 wide and its item 100 × 100 overflows it.
#[test]
fn a_subgrid_ratio_item_follows_only_fixed_rows() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        1000.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "auto auto")],
    );
    grid.layout.justify_content = flex::JustifyContent::FlexStart;
    let mut both = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "subgrid"),
            (grid_part::TEMPLATE_ROWS, "subgrid"),
        ],
    );
    both.layout.width = Length::Auto;
    both.layout.row_gap = Length::Auto;
    both.layout.column_gap = Length::Auto;
    let mut square = grid_item(0.0, auto, auto);
    square.layout.height = Length::Auto;
    square.layout.aspect_ratio = Some(1.0);
    square.layout.align_self = Align::Stretch;
    let mut sizer = grid_item(
        100.0,
        (
            GridLine::Line {
                number: 2,
                named: false,
            },
            GridLine::Auto,
        ),
        auto,
    );
    sizer.layout.width = Length::Points(10.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), both),
            insert(Some(1), square),
            insert(Some(0), sizer),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids)[1..],
        [
            (0.0, 0.0, 0.0, 100.0),
            (0.0, 0.0, 100.0, 100.0),
            (0.0, 0.0, 10.0, 100.0)
        ]
    );
}

/// A grid item whose lines run down its grid's rows (`writing-mode: vertical-lr` in a horizontal grid) is as wide as
/// the lines its rows' height breaks its content into, so the columns are sized again once the rows are (CSS Grid 2
/// §12.1; Edge 158, WPT css-grid `subgrid/standalone-axis-size-010` and
/// `grid-lanes/subgrid/grid-subgridded-to-grid-lanes/track-sizing/column-subgrid-with-row-standalone-axis-size-001`,
/// `-006`): four 25 × 25 inline boxes in a 25 high row make four lines, a column 100 wide. It gives its rows its
/// min-content and max-content inline sizes: `repeat(4, 1fr)` rows in 100 are 25 each, not as high as its one line.
/// The same for a column subgrid's item in rows of that subgrid's own.
#[test]
fn an_orthogonal_grid_item_s_column_follows_its_rows() {
    use crate::flex::{GridLine, WritingMode};
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    for (rows, height, nested) in [
        ("25px", None, false),
        ("repeat(4, 1fr)", Some(100.0), false),
        ("25px", None, true),
        ("repeat(4, 1fr)", Some(100.0), true),
    ] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let own: &[(usize, &str)] = &[(grid_part::TEMPLATE_ROWS, rows)];
        let outer: &[(usize, &str)] = &[];
        let mut grid = grid_container(&mut text, 0.0, (0.0, 0.0), if nested { outer } else { own });
        grid.layout.width = Length::MinContent;
        let inner: &[(usize, &str)] =
            &[(grid_part::TEMPLATE_COLUMNS, "subgrid"), (grid_part::TEMPLATE_ROWS, rows)];
        let mut subgrid = grid_container(&mut text, 0.0, (0.0, 0.0), inner);
        subgrid.layout.width = Length::Auto;
        subgrid.layout.align_self = Align::Auto;
        if let Some(height) = height {
            let sized = if nested { &mut subgrid } else { &mut grid };
            sized.layout.height = Length::Points(height);
        }
        let mut item = grid_item(0.0, auto, auto);
        item.layout.display = Display::Block;
        item.layout.height = Length::Auto;
        item.layout.writing_mode = WritingMode::VerticalLr;
        let mut glyph = sized(25.0, 25.0);
        glyph.layout.display = Display::FlowRoot;
        glyph.layout.inline = true;
        glyph.layout.writing_mode = WritingMode::VerticalLr;
        let mut operations = vec![insert(None, root), insert(Some(0), grid)];
        let parent = if nested {
            operations.push(insert(Some(1), subgrid));
            2
        } else {
            1
        };
        operations.push(insert(Some(parent), item));
        for _ in 0..4 {
            operations.push(insert(Some(parent + 1), glyph));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[1].2, rects[1].3), (100.0, height.unwrap_or(25.0)), "{rows} {nested}");
        assert_eq!(rects[parent + 1], (0.0, 0.0, 100.0, 25.0), "{rows} {nested}");
    }
}

/// An empty subgrid's padding in a subgrid whose gap is narrower than its parent's: half the difference comes off it
/// (CSS Grid 2 §9; Edge 158, WPT css-grid
/// `grid-lanes/subgrid/grid-subgridded-to-grid-lanes/track-sizing/row-subgrid-extra-margin-009`). Rows `auto auto`
/// 20 apart, a row subgrid across both with 10 of top padding and a gap of 15, in its first row an empty row subgrid
/// with 13 of padding: the first row is 13 + 10 - 2.5 = 20.5 high, the grid 40.5.
#[test]
fn a_nested_empty_subgrid_s_edges_take_the_gutter_difference() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(&mut text, 100.0, (0.0, 20.0), &[(grid_part::TEMPLATE_ROWS, "auto auto")]);
    grid.layout.align_content = flex::AlignContent::FlexStart;
    let mut inner = grid_container(&mut text, 0.0, (0.0, 15.0), &[(grid_part::TEMPLATE_ROWS, "subgrid")]);
    inner.layout.width = Length::Auto;
    inner.layout.align_self = Align::Auto;
    inner.layout.box_sizing = BoxSizing::ContentBox;
    inner.layout.padding.top = Length::Points(10.0);
    (inner.layout.grid.row_start, inner.layout.grid.row_end) =
        (GridLine::Auto, GridLine::Span { count: 2, named: false });
    let mut leaf = grid_container(&mut text, 0.0, (0.0, 0.0), &[(grid_part::TEMPLATE_ROWS, "subgrid")]);
    leaf.layout.width = Length::Auto;
    leaf.layout.align_self = Align::Auto;
    leaf.layout.row_gap = Length::Auto;
    leaf.layout.box_sizing = BoxSizing::ContentBox;
    leaf.layout.padding.top = Length::Points(11.0);
    leaf.layout.padding.bottom = Length::Points(2.0);
    let ids = apply(
        &mut document,
        &[insert(None, grid), insert(Some(0), inner), insert(Some(1), leaf)],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[0].3, 40.5);
    assert_eq!((rects[2].1, rects[2].3), (10.0, 13.0));
}

/// A subgrid's items on lines past its last row are placed where those lines put them, then clamped into it (Chromium's
/// `GridPlacement::RunAutoPlacementAlgorithm`; Edge 158, WPT css-grid `subgrid/parent-repeat-auto-fit-002`): two items
/// on rows 5 and 6 of a subgrid of two rows both end in its last row's first column, one over the other; two on row 5
/// sit side by side.
#[test]
fn a_subgrid_s_items_are_clamped_after_they_are_placed() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let line = |number| GridLine::Line { number, named: false };
    let span = GridLine::Span { count: 2, named: false };
    for (second, x) in [(6, 0.0), (5, 20.0)] {
        let (mut document, _) = document();
        let mut text = String::new();
        let grid = grid_container(
            &mut text,
            40.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, "20px 20px"), (grid_part::TEMPLATE_ROWS, "10px 10px")],
        );
        let mut subgrid = grid_container(
            &mut text,
            0.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, "subgrid"), (grid_part::TEMPLATE_ROWS, "subgrid")],
        );
        subgrid.layout.width = Length::Auto;
        subgrid.layout.align_self = Align::Auto;
        (subgrid.layout.grid.column_start, subgrid.layout.grid.column_end) = (line(1), span);
        (subgrid.layout.grid.row_start, subgrid.layout.grid.row_end) = (line(1), span);
        let item = |row| {
            let mut item = grid_item(0.0, (GridLine::Auto, GridLine::Auto), (line(row), GridLine::Auto));
            item.layout.height = Length::Auto;
            item
        };
        let ids = apply(
            &mut document,
            &[insert(None, grid), insert(Some(0), subgrid), insert(Some(1), item(5)), insert(Some(1), item(second))],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[2], (0.0, 10.0, 20.0, 10.0), "{second}");
        assert_eq!(rects[3], (x, 10.0, 20.0, 10.0), "{second}");
    }
}

/// A subgrid fills its area in its subgridded axis whatever its own size and limits there (CSS Grid 2 §9: it is always
/// stretched; Edge 158, WPT css-grid `subgrid/subgrid-stretch`): in a 100 px row or column, a subgrid with a size of
/// 50 or 150, a maximum of 50 or a minimum of 150 is 100.
#[test]
fn a_subgrid_fills_its_area_whatever_its_limits() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    for rows in [true, false] {
        for case in 0..4 {
            let (mut document, _) = document();
            let mut text = String::new();
            let mut grid = grid_container(
                &mut text,
                100.0,
                (0.0, 0.0),
                &[(grid_part::TEMPLATE_COLUMNS, "100px"), (grid_part::TEMPLATE_ROWS, "100px")],
            );
            grid.layout.align_items = Align::FlexStart;
            let part = if rows { grid_part::TEMPLATE_ROWS } else { grid_part::TEMPLATE_COLUMNS };
            let mut subgrid = grid_container(&mut text, 0.0, (0.0, 0.0), &[(part, "subgrid")]);
            subgrid.layout.width = Length::Auto;
            subgrid.layout.align_self = Align::Auto;
            let (size, minimum, maximum) = if rows {
                (&mut subgrid.layout.height, &mut subgrid.layout.min_height, &mut subgrid.layout.max_height)
            } else {
                (&mut subgrid.layout.width, &mut subgrid.layout.min_width, &mut subgrid.layout.max_width)
            };
            match case {
                0 => *size = Length::Points(50.0),
                1 => *size = Length::Points(150.0),
                2 => *maximum = Length::Points(50.0),
                _ => *minimum = Length::Points(150.0),
            }
            let ids = apply(
                &mut document,
                &[insert(None, grid), insert(Some(0), subgrid), insert(Some(1), grid_item(10.0, auto, auto))],
                &text,
            );
            let rect = rects_of(&document, &ids)[1];
            let filled = if rows { rect.3 } else { rect.2 };
            assert_eq!(filled, 100.0, "rows {rows}, case {case}");
        }
    }
}

/// A block-level replaced box (measured content) with an automatic width takes its natural width, not its line
/// (CSS 2.1 §10.3.4, as Edge 158 lays out WPT CSS2 `normal-flow/block-replaced-width-001`): 15 × 13 in a 192 wide
/// block, its automatic margins centering it at 88.5.
#[test]
fn a_block_level_replaced_box_keeps_its_natural_width() {
    use crate::flex::Position;
    let (mut document, _) = document();
    let mut root = sized(192.0, 600.0);
    root.layout.display = Display::Block;
    let mut image = Style {
        content: Some(7),
        ..Style::default()
    };
    image.layout.display = Display::Block;
    image.layout.position = Position::Static;
    image.layout.margin.left = Length::Auto;
    image.layout.margin.right = Length::Auto;
    image.layout.replaced = true;
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), image)],
        "",
    );
    assert_eq!(rects_of(&document, &ids)[1], (88.5, 0.0, 15.0, 13.0));
}

/// A block-level replaced box in an inline box (`<picture><img style="display: block">`, an image in a link) keeps its
/// natural width too, its automatic margins sharing the room left on its line, as in its container's flow (Chromium 152).
#[test]
fn a_block_level_replaced_box_in_an_inline_box_keeps_its_natural_width() {
    use crate::flex::Position;
    let lay_out = |left: Length, right: Length, width: Length| {
        let (mut document, _) = document();
        let mut root = sized(192.0, 600.0);
        root.layout.display = Display::Block;
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        span.layout.shrink = 1.0;
        span.layout.position = Position::Static;
        let mut image = Style {
            content: Some(7),
            ..Style::default()
        };
        image.layout.display = Display::Block;
        image.layout.position = Position::Static;
        image.layout.margin.left = left;
        image.layout.margin.right = right;
        image.layout.width = width;
        image.layout.replaced = true;
        let ids = apply(
            &mut document,
            &[insert(None, root), insert(Some(0), span), insert(Some(1), image)],
            "",
        );
        let (x, _, width, height) = rects_of(&document, &ids)[2];
        (x, width, height)
    };
    let none = Length::Points(0.0);
    assert_eq!(lay_out(none, none, Length::Auto), (0.0, 15.0, 13.0));
    assert_eq!(lay_out(Length::Auto, Length::Auto, Length::Auto), (88.5, 15.0, 13.0));
    assert_eq!(lay_out(Length::Auto, Length::Points(7.0), Length::Auto), (170.0, 15.0, 13.0));
    assert_eq!(lay_out(none, none, Length::Percent(100.0)).1, 192.0);
}

/// A replaced box keeps its natural width past the room its block offers (CSS 2.1 §10.3.2, §10.3.4; Edge 158 lays an
/// `<svg height="50">` out 300 wide in a 288 wide block, WPT CSS2 `normal-flow/block-replaced-width-002`), its
/// automatic margins 0 when it does not fit; the measurer's answer is not cut to the width the request allows.
#[test]
fn a_replaced_box_keeps_its_natural_width_past_its_block() {
    use crate::flex::Position;
    fn natural(_key: u64, _request: MeasureRequest) -> flex::Size {
        flex::Size {
            width: 300.0,
            height: 50.0,
        }
    }
    struct Natural;
    impl Measurer for Natural {
        fn measure(&mut self, _node: NodeId, key: u64, request: MeasureRequest) -> Option<flex::Size> {
            Some(natural(key, request))
        }
    }
    for height in [Length::Points(50.0), Length::Auto] {
        let mut document = UiDocument::new().unwrap();
        document.verify_measurer = Some(natural);
        let mut root = sized(288.0, 288.0);
        root.layout.display = Display::Block;
        let mut image = Style {
            content: Some(7),
            ..Style::default()
        };
        image.layout.display = Display::Block;
        image.layout.position = Position::Static;
        image.layout.margin.left = Length::Auto;
        image.layout.margin.right = Length::Auto;
        image.layout.height = height;
        image.layout.replaced = true;
        let revision = document.document_revision();
        let ids: Vec<NodeId> = document
            .apply_batch_text(revision, &[insert(None, root), insert(Some(0), image)], "", Some(&mut Natural))
            .unwrap()
            .inserted_ids
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(rects_of(&document, &ids)[1], (0.0, 0.0, 300.0, 50.0), "{height:?}");
    }
}

/// A replaced box's automatic height follows its used width through its ratio, its width's limits included (CSS 2.1
/// §10.4, as Edge 158), whatever its measurer answers: 200 × 200 under max-width 100 is 100 × 100, 200 × 100 under it
/// 100 × 50, 20 × 10 over min-width 60 is 60 × 30.
#[test]
fn a_replaced_box_height_follows_its_limited_width() {
    use crate::flex::Position;
    struct Natural;
    impl Measurer for Natural {
        fn measure(
            &mut self,
            _node: NodeId,
            key: u64,
            _request: MeasureRequest,
        ) -> Option<flex::Size> {
            Some(natural(key, _request))
        }
    }
    fn natural(key: u64, _request: MeasureRequest) -> flex::Size {
        let (width, height) = match key {
            1 => (200.0, 200.0),
            2 => (200.0, 100.0),
            _ => (20.0, 10.0),
        };
        flex::Size { width, height }
    }
    for (key, limit, expected) in [
        (1, Length::Points(100.0), (100.0, 100.0)),
        (2, Length::Points(100.0), (100.0, 50.0)),
        (3, Length::Auto, (60.0, 30.0)),
    ] {
        let mut document = UiDocument::new().unwrap();
        document.verify_measurer = Some(natural);
        let mut root = sized(300.0, 600.0);
        root.layout.display = Display::Block;
        let mut image = Style {
            content: Some(key),
            ..Style::default()
        };
        image.layout.display = Display::Block;
        image.layout.position = Position::Static;
        image.layout.aspect_ratio = Some(if key == 1 { 1.0 } else { 2.0 });
        image.layout.max_width = limit;
        image.layout.replaced = true;
        if key == 3 {
            image.layout.min_width = Length::Points(60.0);
        }
        let revision = document.document_revision();
        let ids: Vec<NodeId> = document
            .apply_batch_text(
                revision,
                &[insert(None, root), insert(Some(0), image)],
                "",
                Some(&mut Natural),
            )
            .unwrap()
            .inserted_ids
            .into_iter()
            .flatten()
            .collect();
        let rect = rects_of(&document, &ids)[1];
        assert_eq!((rect.2, rect.3), expected, "{key}");
    }
}

/// An absolutely positioned replaced box keeps its natural size between its insets (CSS 2.1 §10.3.8, §10.6.5, as Edge
/// 158, WPT CSS2 `positioning/absolute-replaced-height-018`): 15 × 13 with top and bottom (or left and right) set,
/// at its top (left) inset.
#[test]
fn an_absolute_replaced_box_keeps_its_natural_size() {
    use crate::flex::Position;
    for vertical in [true, false] {
        let (mut document, _) = document();
        let mut root = sized(300.0, 300.0);
        root.layout.display = Display::Block;
        root.layout.position = Position::Relative;
        let mut image = Style {
            content: Some(7),
            ..Style::default()
        };
        image.layout.display = Display::Block;
        image.layout.position = Position::Absolute;
        image.layout.replaced = true;
        if vertical {
            image.layout.inset.top = Length::Points(10.0);
            image.layout.inset.bottom = Length::Points(10.0);
        } else {
            image.layout.inset.left = Length::Points(10.0);
            image.layout.inset.right = Length::Points(10.0);
        }
        let ids = apply(
            &mut document,
            &[insert(None, root), insert(Some(0), image)],
            "",
        );
        let expected = if vertical {
            (0.0, 10.0, 15.0, 13.0)
        } else {
            (10.0, 0.0, 15.0, 13.0)
        };
        assert_eq!(rects_of(&document, &ids)[1], expected, "{vertical}");
    }
}

/// Fonts given back (document ABI 34): refused while a committed node's text or strut names them, their numbers given
/// out again by `add_font`, a replacement laid out by the next batch that names it, a removed font refused in a batch.
#[test]
fn fonts_are_removed_and_replaced_once_no_node_names_them() {
    use crate::retained::Strut;
    let wide = {
        let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 5.0)];
        glyphs.extend(('a'..='z').map(|letter| (letter as u32, 10.0)));
        let metrics = FontMetrics {
            x_height: 0.0, cap_height: 0.0,
            pixel_size: 16.0,
            ascent: 12.0,
            descent: -4.0,
            line_gap: 2.0,
            missing_advance: 0.0,
        };
        Arc::new(Font::new(metrics, &glyphs).unwrap())
    };
    let (mut document, first) = document();
    let second = document.add_font(font()).unwrap();
    let third = document.add_font(font()).unwrap();
    assert_eq!((first, second, third), (1, 2, 3));
    let mut text = String::new();
    let mut root = sized(400.0, 100.0);
    root.strut = Some(Strut {
        font: third,
        style: SET,
    });
    let leaf = text_leaf(Style::default(), first, &mut text, "hello");
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), leaf)],
        &text,
    );
    assert_eq!(document.snapshot().rects[1].width, 40.0);

    // Named by the leaf's text and the root's strut.
    assert_eq!(document.remove_font(first), Err(RetainedError::FontInUse));
    assert_eq!(
        document.replace_font(first, Arc::clone(&wide)),
        Err(RetainedError::FontInUse)
    );
    assert_eq!(document.remove_font(third), Err(RetainedError::FontInUse));
    assert_eq!(document.remove_font(0), Err(RetainedError::InvalidFont));
    assert_eq!(document.remove_font(9), Err(RetainedError::InvalidFont));

    // Font 2 is named by nothing: removed once, its number given out again.
    assert_eq!(document.remove_font(second), Ok(()));
    assert!(document.font(second).is_none());
    assert_eq!(
        document.remove_font(second),
        Err(RetainedError::InvalidFont)
    );
    let mut renamed = text.clone();
    let named = text_leaf(Style::default(), second, &mut renamed, "hello");
    let revision = document.document_revision();
    assert_eq!(
        document
            .apply_batch_text(
                revision,
                &[patch(ids[1], fields::CONTENT, named)],
                &renamed,
                Some(&mut Host)
            )
            .unwrap_err(),
        RetainedError::InvalidFont
    );
    assert_eq!(document.add_font(Arc::clone(&wide)), Ok(second));
    apply(
        &mut document,
        &[patch(ids[1], fields::CONTENT, named)],
        &renamed,
    );
    assert_eq!(document.snapshot().rects[1].width, 50.0);

    // Font 1 is free now: replaced in place, then named again and laid out in its replacement.
    assert_eq!(document.replace_font(first, Arc::clone(&wide)), Ok(()));
    let mut again = renamed.clone();
    let back = text_leaf(Style::default(), first, &mut again, "hello");
    apply(
        &mut document,
        &[patch(ids[1], fields::CONTENT, back)],
        &again,
    );
    assert_eq!(document.snapshot().rects[1].width, 50.0);
    assert!(Arc::ptr_eq(document.font(first).unwrap(), &wide));

    // A removed node names nothing.
    apply(
        &mut document,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(ids[1]),
        }],
        "",
    );
    assert_eq!(document.remove_font(first), Ok(()));
    assert_eq!(document.remove_font(second), Ok(()));
    assert_eq!(document.add_font(font()), Ok(second));
    assert_eq!(document.add_font(font()), Ok(first));
    assert_eq!(document.add_font(font()), Ok(4));
}

/// `justify-items: baseline` and `last baseline` in a grid (document ABI 36), as Edge 158: a box parallel to its grid
/// has no baseline in its columns' axis but its border box's left edge, so a column's items share it at their largest
/// left margin (20 wide items with left margins 3 and 0 both at 3 in a 100 column, 0 and 9 both at 109 in the next),
/// an item spanning from the same line in its group (5 and 0 both at 5); `last baseline` puts the group at the column's
/// end (both at 80 and 180; a 20 wide item with a right margin of 6 and a 30 wide one with a left margin of 4 both at
/// 70 in a 100 column).
#[test]
fn baseline_justified_grid_items_share_their_left_border_edges() {
    use crate::flex::{GridLine, Justify, JustifyAlign};
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    let both = (
        GridLine::Line {
            number: 1,
            named: false,
        },
        GridLine::Line {
            number: 3,
            named: false,
        },
    );
    // Items as (width, left margin, right margin, spanning both columns): their border boxes' left edges.
    let lay_out = |columns: &str, justify: Justify, items: &[(f64, f64, f64, bool)]| {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut grid = grid_container(
            &mut text,
            200.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, columns)],
        );
        grid.layout.justify_items = JustifyAlign {
            value: justify,
            safe: false,
        };
        let mut operations = vec![insert(None, grid)];
        for &(width, left, right, span) in items {
            let mut item = grid_item(10.0, if span { both } else { auto }, auto);
            item.layout.width = Length::Points(width);
            item.layout.margin.left = Length::Points(left);
            item.layout.margin.right = Length::Points(right);
            operations.push(insert(Some(0), item));
        }
        let ids = apply(&mut document, &operations, &text);
        rects_of(&document, &ids)[1..]
            .iter()
            .map(|rect| rect.0)
            .collect::<Vec<_>>()
    };
    let four = [
        (20.0, 3.0, 0.0, false),
        (20.0, 0.0, 0.0, false),
        (20.0, 0.0, 0.0, false),
        (20.0, 9.0, 0.0, false),
    ];
    assert_eq!(
        lay_out("100px 100px", Justify::Baseline, &four),
        [3.0, 109.0, 3.0, 109.0]
    );
    assert_eq!(
        lay_out(
            "50px 50px",
            Justify::Baseline,
            &[(20.0, 5.0, 0.0, true), (20.0, 0.0, 0.0, false)]
        ),
        [5.0, 5.0]
    );
    assert_eq!(
        lay_out("100px 100px", Justify::LastBaseline, &four),
        [80.0, 180.0, 80.0, 180.0]
    );
    assert_eq!(
        lay_out(
            "100px",
            Justify::LastBaseline,
            &[(20.0, 0.0, 6.0, false), (30.0, 4.0, 0.0, false)]
        ),
        [70.0, 70.0]
    );
}

/// A table of content only holds it in an anonymous cell in an anonymous row, and so does a row of no cell (CSS 2.1
/// §17.2.1, as Edge 158): a table with a spacing of 2 around a 10 × 100 block and a 30 × 20 one is 34 × 124, the
/// blocks stacked from (2, 2); a row holding a 25 × 10 block is as large as it. A table flex item of content only
/// (WPT css-flexbox `table-as-item-narrow-content`) takes its flexed width, its block in it.
#[test]
fn a_table_of_content_only_holds_it_in_an_anonymous_cell() {
    let block = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = Display::Block;
        style
    };
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 2.0);
    let tall = tables.add(table, block(10.0, 100.0));
    let wide = tables.add(table, block(30.0, 20.0));
    let other = tables.table(0, 0.0);
    let row = tables.part(other, Display::TableRow);
    let inside = tables.add(row, block(25.0, 10.0));
    let (laid, ids) = table_rects(&tables);
    let at = |index| rect_in(&laid, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 34.0, 124.0));
    assert_eq!(at(tall), (2.0, 2.0, 10.0, 100.0));
    assert_eq!(at(wide), (2.0, 102.0, 30.0, 20.0));
    assert_eq!(at(other), (0.0, 124.0, 25.0, 10.0));
    assert_eq!(at(row), (0.0, 124.0, 25.0, 10.0));
    assert_eq!(at(inside), (0.0, 124.0, 25.0, 10.0));
    // In a flex row 200 wide beside an item that flexes as much.
    let (mut document, _) = document();
    let mut flex = sized(200.0, 0.0);
    flex.layout.height = Length::Auto;
    flex.layout.align_items = Align::Stretch;
    let mut item = Style::default();
    item.layout.display = Display::Table;
    item.layout.grow = 1.0;
    item.layout.basis = Length::Points(0.0);
    let mut beside = Style::default();
    beside.layout.display = Display::Block;
    beside.layout.grow = 1.0;
    beside.layout.basis = Length::Points(0.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, flex),
            insert(Some(0), item),
            insert(Some(1), block(10.0, 100.0)),
            insert(Some(0), beside),
        ],
        "",
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 200.0, 100.0),
            (0.0, 0.0, 100.0, 100.0),
            (0.0, 0.0, 10.0, 100.0),
            (100.0, 0.0, 100.0, 100.0)
        ]
    );
}

/// Cells that no row holds, directly in a table or in a row group, make an anonymous row while they follow one another
/// (CSS 2.1 §17.2.1, as Edge 158): a 20 × 10 and a 30 × 15 cell in a table are one row 50 × 15; a 20 × 10 cell in a
/// group before a row with a 40 × 5 cell is the group's first row, both cells 40 wide.
#[test]
fn cells_no_row_holds_make_an_anonymous_row() {
    let cell = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = Display::TableCell;
        style.layout.box_sizing = BoxSizing::ContentBox;
        style
    };
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let first = tables.add(table, cell(20.0, 10.0));
    let second = tables.add(table, cell(30.0, 15.0));
    let other = tables.table(0, 0.0);
    let group = tables.part(other, Display::TableRowGroup);
    let loose = tables.add(group, cell(20.0, 10.0));
    let row = tables.part(other, Display::TableRow);
    let held = tables.add(row, cell(40.0, 5.0));
    let (laid, ids) = table_rects(&tables);
    let at = |index| rect_in(&laid, &ids, index);
    assert_eq!(at(table), (0.0, 0.0, 50.0, 15.0));
    assert_eq!(at(first), (0.0, 0.0, 20.0, 15.0));
    assert_eq!(at(second), (20.0, 0.0, 30.0, 15.0));
    assert_eq!(at(other), (0.0, 15.0, 40.0, 15.0));
    assert_eq!(at(group), (0.0, 15.0, 40.0, 10.0));
    assert_eq!(at(loose), (0.0, 15.0, 40.0, 10.0));
    assert_eq!(at(row), (0.0, 25.0, 40.0, 5.0));
    assert_eq!(at(held), (0.0, 25.0, 40.0, 5.0));
}

/// An absolute grid child shares no baseline: `justify-self: last baseline` falls back to the end of its area, past
/// its start when it overflows, and `baseline` to the start (as Edge 158, WPT css-grid
/// `abspos/grid-abspos-staticpos-justify-self-last-baseline-001`: a 6 wide box at 14 in a 20 wide area, at -4 in a 2
/// wide one).
#[test]
fn an_absolute_grid_child_justified_to_its_last_baseline_goes_to_the_end() {
    use crate::flex::{GridLine, Justify, JustifyAlign, Position};
    use crate::retained::grid_part;
    for (columns, justify, x) in [
        ("20px", Justify::LastBaseline, 14.0),
        ("2px", Justify::LastBaseline, -4.0),
        ("20px", Justify::Baseline, 0.0),
    ] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut grid = grid_container(
            &mut text,
            100.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, columns)],
        );
        grid.layout.position = Position::Relative;
        let line = |number| GridLine::Line {
            number,
            named: false,
        };
        let mut item = grid_item(8.0, (line(1), line(2)), (GridLine::Auto, GridLine::Auto));
        item.layout.position = Position::Absolute;
        item.layout.width = Length::Points(6.0);
        item.layout.justify_self = JustifyAlign {
            value: justify,
            safe: false,
        };
        let ids = apply(
            &mut document,
            &[insert(None, grid), insert(Some(0), item)],
            &text,
        );
        assert_eq!(rects_of(&document, &ids)[1].0, x, "{columns} {justify:?}");
    }
}

/// Table parts that no table holds, in a block of them only (white space between them aside), make one anonymous
/// table (CSS 2.1 §17.2.1, as Edge 158): a 20 × 10 and a 30 × 15 cell with a space between them are side by side in
/// a 400 wide block 15 high; two rows of a 20 × 10 and a 40 × 5 cell are 40 wide, one below the other; the block's
/// padding stays around the table.
#[test]
fn table_parts_no_table_holds_make_an_anonymous_table() {
    let cell = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = Display::TableCell;
        style.layout.box_sizing = BoxSizing::ContentBox;
        style
    };
    let block = |padding: f64| {
        let mut style = sized(400.0, 0.0);
        style.layout.display = Display::Block;
        style.layout.height = Length::Auto;
        style.layout.box_sizing = BoxSizing::ContentBox;
        style.layout.padding.top = Length::Points(padding);
        style.layout.padding.left = Length::Points(padding);
        style
    };
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let cells = tables.add(0, block(0.0));
    let first = tables.add(cells, cell(20.0, 10.0));
    let mut space = Style::default();
    space.layout.display = Display::Block;
    space.layout.inline = true;
    let space = text_leaf(space, font, &mut tables.text, " ");
    tables.add(cells, space);
    let second = tables.add(cells, cell(30.0, 15.0));
    let rows = tables.add(0, block(0.0));
    let upper = tables.part(rows, Display::TableRow);
    let short = tables.add(upper, cell(20.0, 10.0));
    let lower = tables.part(rows, Display::TableRow);
    let long = tables.add(lower, cell(40.0, 5.0));
    let padded = tables.add(0, block(3.0));
    let inside = tables.add(padded, cell(20.0, 10.0));
    let (laid, ids) = table_rects(&tables);
    let at = |index| rect_in(&laid, &ids, index);
    assert_eq!(at(cells), (0.0, 0.0, 400.0, 15.0));
    assert_eq!(at(first), (0.0, 0.0, 20.0, 15.0));
    assert_eq!(at(second), (20.0, 0.0, 30.0, 15.0));
    assert_eq!(at(rows), (0.0, 15.0, 400.0, 15.0));
    assert_eq!(at(upper), (0.0, 15.0, 40.0, 10.0));
    assert_eq!(at(short), (0.0, 15.0, 40.0, 10.0));
    assert_eq!(at(lower), (0.0, 25.0, 40.0, 5.0));
    assert_eq!(at(long), (0.0, 25.0, 40.0, 5.0));
    assert_eq!(at(padded), (0.0, 30.0, 403.0, 13.0));
    assert_eq!(at(inside), (3.0, 33.0, 20.0, 10.0));
}

/// A content keyword as the minimum or maximum height is the block size the box's content gives it (CSS Sizing 3
/// §3.2, as Edge 158 since CSS WG issue 3973, WPT css-sizing `block-size-with-min-or-max-content-2` and `-4`): a 100
/// wide block `height: 0; min-height: max-content` around a 100 high child is 100 high, so is a grid of one 100px row;
/// `height: 200px; max-height: min-content` around it is 100 high.
#[test]
fn a_content_keyword_height_limit_is_the_content_height() {
    use crate::retained::grid_part;
    let lay_out = |height: f64, min: Length, max: Length, grid: bool| {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut root = sized(400.0, 400.0);
        root.layout.display = Display::Block;
        let mut boxed = if grid {
            grid_container(
                &mut text,
                100.0,
                (0.0, 0.0),
                &[(grid_part::TEMPLATE_ROWS, "100px")],
            )
        } else {
            let mut style = sized(100.0, height);
            style.layout.display = Display::Block;
            style
        };
        boxed.layout.height = Length::Points(height);
        boxed.layout.min_height = min;
        boxed.layout.max_height = max;
        let mut operations = vec![insert(None, root), insert(Some(0), boxed)];
        if !grid {
            let mut child = sized(100.0, 100.0);
            child.layout.display = Display::Block;
            operations.push(insert(Some(1), child));
        }
        let ids = apply(&mut document, &operations, &text);
        rects_of(&document, &ids)[1].3
    };
    assert_eq!(lay_out(0.0, Length::MaxContent, Length::Auto, false), 100.0);
    assert_eq!(lay_out(0.0, Length::MinContent, Length::Auto, true), 100.0);
    assert_eq!(
        lay_out(200.0, Length::Auto, Length::MinContent, false),
        100.0
    );
    assert_eq!(lay_out(0.0, Length::Auto, Length::Auto, false), 0.0);
}

/// A float of table parts only (a cell, a row holding a table, a cell) is one anonymous table of three rows, as Edge
/// 158 lays out CSS2 `border-spacing-initial-002`: the float 40 × 22, its cells 40 wide (the nested table's width),
/// rows 10, 5 and 7 high. Its intrinsic width reads the anonymous table's `clear` as its own (it crashed before).
#[test]
fn a_float_of_table_parts_is_one_anonymous_table() {
    use crate::flex::Float;
    let block = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = Display::Block;
        style
    };
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let mut float = Style::default();
    float.layout.display = Display::Block;
    float.layout.float = Float::Left;
    let float = tables.add(0, float);
    let first = tables.part(float, Display::TableCell);
    tables.add(first, block(30.0, 10.0));
    let row = tables.part(float, Display::TableRow);
    let table = tables.table(row, 0.0);
    let left = tables.part(table, Display::TableCell);
    tables.add(left, block(20.0, 5.0));
    let right = tables.part(table, Display::TableCell);
    tables.add(right, block(20.0, 5.0));
    let last = tables.part(float, Display::TableCell);
    tables.add(last, block(10.0, 7.0));
    let (laid, ids) = table_rects(&tables);
    let at = |index| rect_in(&laid, &ids, index);
    assert_eq!(at(float), (0.0, 0.0, 40.0, 22.0));
    assert_eq!(at(first), (0.0, 0.0, 40.0, 10.0));
    assert_eq!(at(row), (0.0, 10.0, 40.0, 5.0));
    assert_eq!(at(table), (0.0, 10.0, 40.0, 5.0));
    assert_eq!(at(left), (0.0, 10.0, 20.0, 5.0));
    assert_eq!(at(right), (20.0, 10.0, 20.0, 5.0));
    assert_eq!(at(last), (0.0, 15.0, 40.0, 7.0));
}

/// A flex item's content keyword minimum or maximum in its main axis is its content's size there (as Edge 158, WPT
/// css-flexbox `flex-item-min-height-min-content`): in a column 0 high, an item with a basis of 0 and `min-height:
/// min-content` around a 100 high child is 100 high; in a row 200 wide, one with a basis of 200 and `max-width:
/// min-content` around a 100 wide child is 100 wide.
#[test]
fn a_flex_item_content_keyword_limit_is_its_content_size() {
    use crate::flex::FlexDirection;
    let lay_out = |column: bool| {
        let (mut document, _) = document();
        let mut flex = sized(
            if column { 100.0 } else { 200.0 },
            if column { 0.0 } else { 100.0 },
        );
        flex.layout.direction = if column {
            FlexDirection::Column
        } else {
            FlexDirection::Row
        };
        let mut item = Style::default();
        item.layout.display = Display::Block;
        item.layout.basis = Length::Points(if column { 0.0 } else { 200.0 });
        item.layout.shrink = 1.0;
        if column {
            item.layout.min_height = Length::MinContent;
        } else {
            item.layout.max_width = Length::MinContent;
        }
        let mut child = sized(100.0, 100.0);
        child.layout.display = Display::Block;
        let ids = apply(
            &mut document,
            &[
                insert(None, flex),
                insert(Some(0), item),
                insert(Some(1), child),
            ],
            "",
        );
        let rect = rects_of(&document, &ids)[1];
        (rect.2, rect.3)
    };
    assert_eq!(lay_out(true).1, 100.0);
    assert_eq!(lay_out(false).0, 100.0);
}

/// An absolute box `height: stretch` fills its containing block's padding box less its margins and insets, and with
/// both block insets automatic, from its static position to the far edge (as Edge 158, WPT css-sizing
/// `stretch/stretch-block-size-001`): in a relative block 50 high with 5 of padding above and below, a box with
/// margins 2 and 3 is 55 high with zero insets, 50 with none (its static position is the content box's top).
#[test]
fn an_absolute_stretch_height_fills_from_its_static_position() {
    use crate::flex::Position;
    let lay_out = |zero: bool| {
        let (mut document, _) = document();
        let mut root = sized(400.0, 400.0);
        root.layout.display = Display::Block;
        let mut cb = sized(40.0, 50.0);
        cb.layout.display = Display::Block;
        cb.layout.box_sizing = BoxSizing::ContentBox;
        cb.layout.position = Position::Relative;
        cb.layout.padding.top = Length::Points(5.0);
        cb.layout.padding.bottom = Length::Points(5.0);
        let mut child = sized(20.0, 0.0);
        child.layout.display = Display::Block;
        child.layout.position = Position::Absolute;
        child.layout.height = Length::Stretch;
        if zero {
            child.layout.inset.top = Length::Points(0.0);
            child.layout.inset.bottom = Length::Points(0.0);
        }
        child.layout.margin.top = Length::Points(2.0);
        child.layout.margin.bottom = Length::Points(3.0);
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), cb),
                insert(Some(1), child),
            ],
            "",
        );
        rects_of(&document, &ids)[2].3
    };
    assert_eq!(lay_out(true), 55.0);
    assert_eq!(lay_out(false), 50.0);
}

/// An absolute table is not stretched between its insets: its width is its own, and auto margins center it (as Edge
/// 158 lays out WPT css-position `position-absolute-center-006`: 100 wide at 50 in a 200 wide block). An absolute box
/// its flex parent centers at its static position fits twice the room from that position's center to the nearer
/// edge of its containing block (CSS Position 3 §4.1, `position-absolute-center-001`: centered at 30 in a 100 wide
/// block, a text of min-content 32 and max-content 68 is 60 wide at 0).
#[test]
fn absolute_tables_and_centered_static_positions_keep_their_width() {
    use crate::flex::{JustifyContent, Position};
    let block = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = Display::Block;
        style
    };
    // The table between zero insets, auto margins.
    let (mut tabled, _) = document();
    let mut cb = block(200.0, 100.0);
    cb.layout.position = Position::Relative;
    let mut table = Style::default();
    table.layout.display = Display::Table;
    table.layout.position = Position::Absolute;
    table.layout.inset.left = Length::Points(0.0);
    table.layout.inset.right = Length::Points(0.0);
    table.layout.margin.left = Length::Auto;
    table.layout.margin.right = Length::Auto;
    let ids = apply(
        &mut tabled,
        &[
            insert(None, cb),
            insert(Some(0), table),
            insert(Some(1), block(100.0, 100.0)),
        ],
        "",
    );
    let rects = rects_of(&tabled, &ids);
    assert_eq!((rects[1].0, rects[1].2), (50.0, 100.0));
    // Without insets, a table still fits the room its containing block leaves (`absolute-tables-010`): a text of
    // min-content 32 and max-content 68 in a 40 wide block, 40 wide.
    let (mut fitted, font) = document();
    let mut text = String::new();
    let mut cb = block(40.0, 100.0);
    cb.layout.position = Position::Relative;
    let mut table = Style::default();
    table.layout.display = Display::Table;
    table.layout.position = Position::Absolute;
    let mut cell = Style::default();
    cell.layout.display = Display::Block;
    let mut leaf = Style::default();
    leaf.layout.display = Display::Block;
    leaf.layout.inline = true;
    let leaf = text_leaf(leaf, font, &mut text, "aaaa bbbb");
    let ids = apply(
        &mut fitted,
        &[
            insert(None, cb),
            insert(Some(0), table),
            insert(Some(1), cell),
            insert(Some(2), leaf),
        ],
        &text,
    );
    let rects = rects_of(&fitted, &ids);
    assert_eq!((rects[1].0, rects[1].2), (0.0, 40.0));
    // The centered static position, a text of min-content 32 and max-content 68.
    let (mut document, font) = document();
    let mut text = String::new();
    let mut cb = block(100.0, 100.0);
    cb.layout.position = Position::Relative;
    let mut parent = sized(40.0, 100.0);
    parent.layout.justify_content = JustifyContent::Center;
    parent.layout.margin.left = Length::Points(10.0);
    parent.layout.position = Position::Static;
    let mut boxed = Style::default();
    boxed.layout.display = Display::Block;
    boxed.layout.position = Position::Absolute;
    boxed.layout.inset.top = Length::Points(0.0);
    let mut leaf = Style::default();
    leaf.layout.display = Display::Block;
    leaf.layout.inline = true;
    let leaf = text_leaf(leaf, font, &mut text, "aaaa bbbb");
    let ids = apply(
        &mut document,
        &[
            insert(None, cb),
            insert(Some(0), parent),
            insert(Some(1), boxed),
            insert(Some(2), leaf),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[2].0, rects[2].2), (0.0, 60.0));
}

// ---- Transforms (document ABI 37) ----

#[test]
fn a_translated_box_and_what_is_inside_it_are_drawn_and_hit_where_it_moved() {
    let (mut document, _) = document();
    let root = sized(200.0, 100.0);
    let mut card = sized(50.0, 40.0);
    card.rgba = 0xff00_00ff;
    card.layout.position = Position::Static;
    // translateX(100%) translateY(10px): the box's own width across, 10 points down.
    card.transform = Some(crate::retained::Transform {
        ew: 1.0,
        f: 10.0,
        ..crate::retained::Transform::IDENTITY
    });
    let mut inner = sized(20.0, 10.0);
    inner.rgba = 0x00ff_00ff;
    let mut after = sized(30.0, 30.0);
    after.rgba = 0x0000_ffff;
    // In flow (static, where the core's initial position is relative).
    after.layout.position = Position::Static;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), card),
            insert(Some(1), inner),
            insert(Some(0), after),
        ],
        "",
    );
    // The box after it in flow comes first: a transformed box is a stacking context, painted with the positioned
    // boxes (CSS Transforms 1 §3).
    assert_eq!(
        document.display_list().commands,
        vec![
            PaintCommand::Fill {
                node: ids[3],
                rect: rect(50.0, 0.0, 30.0, 30.0),
                radii: Radii::default(),
                rgba: 0x0000_ffff,
            },
            PaintCommand::Fill {
                node: ids[1],
                rect: rect(50.0, 10.0, 50.0, 40.0),
                radii: Radii::default(),
                rgba: 0xff00_00ff,
            },
            PaintCommand::Fill {
                node: ids[2],
                rect: rect(50.0, 10.0, 20.0, 10.0),
                radii: Radii::default(),
                rgba: 0x00ff_00ff,
            },
        ]
    );
    assert_eq!(document.hit_test(60.0, 15.0), Some(ids[2]));
    assert_eq!(document.hit_test(75.0, 45.0), Some(ids[1]));
    assert_eq!(document.hit_test(60.0, 5.0), Some(ids[3]));
    // Where it is laid out, nothing of it is left.
    assert_eq!(document.hit_test(5.0, 5.0), Some(ids[0]));
}

#[test]
fn a_scaled_box_is_drawn_about_its_centre_with_its_text_at_the_drawn_size() {
    let (mut document, font) = document();
    let mut text = String::new();
    let root = sized(200.0, 100.0);
    let mut button = sized(40.0, 20.0);
    button.rgba = 0xff00_00ff;
    button.border_rgba = 0x0000_00ff;
    button.layout.border = edges(2.0);
    button.radii = corners(4.0);
    // scale(2) about the centre (transform-origin 50% 50%): translate(50%, 50%) scale(2) translate(-50%, -50%).
    button.transform = Some(crate::retained::Transform {
        a: 2.0,
        d: 2.0,
        ew: -0.5,
        fh: -0.5,
        ..crate::retained::Transform::IDENTITY
    });
    let label = text_leaf(Style::default(), font, &mut text, "ab");
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), button),
            insert(Some(1), label),
        ],
        &text,
    );
    let list = document.display_list();
    assert_eq!(
        list.commands[..2],
        [
            PaintCommand::Fill {
                node: ids[1],
                rect: rect(-20.0, -10.0, 80.0, 40.0),
                radii: Radii::circular(corners(8.0)),
                rgba: 0xff00_00ff,
            },
            PaintCommand::Border {
                node: ids[1],
                rect: rect(-20.0, -10.0, 80.0, 40.0),
                radii: Radii::circular(corners(8.0)),
                widths: edges(4.0),
                rgba: 0x0000_00ff,
            },
        ]
    );
    let Some(PaintCommand::Text { font_size, .. }) = list.commands.get(2) else {
        panic!("a Text command after the box's own: {:?}", list.commands);
    };
    assert_eq!(*font_size, 32.0);
    // Its content box starts at 2 (inside the border): a at 2 and b at 10 are drawn at 2 x - 20.
    let xs: Vec<f64> = list.glyphs.iter().map(|glyph| glyph.x).collect();
    assert_eq!(xs, vec![-16.0, 0.0]);
    assert_eq!(document.hit_test(55.0, 25.0), Some(ids[1]));
    assert_eq!(document.hit_test(65.0, 25.0), Some(ids[0]));
}

#[test]
fn a_rotated_box_is_pushed_as_a_matrix_drawn_as_laid_out_inside_and_hit_through_it() {
    let (mut document, _) = document();
    let root = sized(200.0, 100.0);
    let mut turned = sized(50.0, 40.0);
    turned.rgba = 0xff00_00ff;
    turned.layout.position = Position::Static;
    // rotate(90deg) about the top left corner: (x, y) drawn at (-y, x).
    turned.transform = Some(crate::retained::Transform {
        a: 0.0,
        b: 1.0,
        c: -1.0,
        d: 0.0,
        ..crate::retained::Transform::IDENTITY
    });
    let mut after = sized(30.0, 30.0);
    after.rgba = 0x0000_ffff;
    after.layout.position = Position::Static;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), turned),
            insert(Some(0), after),
        ],
        "",
    );
    assert_eq!(
        document.display_list().commands,
        vec![
            PaintCommand::Fill {
                node: ids[2],
                rect: rect(50.0, 0.0, 30.0, 30.0),
                radii: Radii::default(),
                rgba: 0x0000_ffff,
            },
            PaintCommand::PushTransform {
                node: ids[1],
                matrix: [0.0, 1.0, -1.0, 0.0, 0.0, 0.0],
            },
            PaintCommand::Fill {
                node: ids[1],
                rect: rect(0.0, 0.0, 50.0, 40.0),
                radii: Radii::default(),
                rgba: 0xff00_00ff,
            },
            PaintCommand::PopTransform { node: ids[1] },
        ]
    );
    // Where it is drawn now, left of the root: (-20, 25) is its (25, 20).
    assert_eq!(document.hit_test(-20.0, 25.0), Some(ids[1]));
    assert_eq!(document.hit_test(5.0, 5.0), Some(ids[0]));
}

#[test]
fn a_transformation_patched_in_is_drawn_and_patched_out_is_gone() {
    let (mut document, _) = document();
    let root = sized(200.0, 100.0);
    let mut card = sized(50.0, 40.0);
    card.rgba = 0xff00_00ff;
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), card)],
        "",
    );
    let moved = Style {
        transform: Some(crate::retained::Transform {
            e: 30.0,
            ..crate::retained::Transform::IDENTITY
        }),
        ..card
    };
    let fill = |document: &UiDocument| match document.display_list().commands[0] {
        PaintCommand::Fill { rect: r, .. } => r,
        ref other => panic!("a fill: {other:?}"),
    };
    let scene = document.scene_revision();
    apply(&mut document, &[patch(ids[1], fields::POSITION, moved)], "");
    assert_eq!(fill(&document), rect(30.0, 0.0, 50.0, 40.0));
    assert_ne!(document.scene_revision(), scene);
    apply(&mut document, &[patch(ids[1], fields::POSITION, card)], "");
    assert_eq!(fill(&document), rect(0.0, 0.0, 50.0, 40.0));
}

/// A font size of 0 (CSS `font-size: 0`, document ABI 40) closes the gaps between inline-blocks: the space between
/// them advances by nothing and the line's strut has no height (Edge 158, WPT css-sizing
/// `fit-content-length-percentage-003`: two 50 wide inline-blocks at 0 and 50, on the block's top).
#[test]
fn a_font_size_of_zero_closes_the_gaps_between_inline_blocks() {
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let zero = TextStyle {
        font_size: 0.0,
        ..SET
    };
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: zero });
    let inline_block = || {
        let mut style = sized(50.0, 10.0);
        style.layout.display = Display::FlowRoot;
        style.layout.inline = true;
        style
    };
    let mut space = inline_level(text_leaf(Style::default(), font, &mut text, " "));
    if let Some(leaf) = space.text.as_mut() {
        leaf.style = zero;
    }
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), inline_block()),
            insert(Some(0), space),
            insert(Some(0), inline_block()),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].0, rects[1].1), (0.0, 0.0));
    assert_eq!((rects[3].0, rects[3].1), (50.0, 0.0));
    assert_eq!(rects[0].3, 10.0);
}

/// A float inside an inline box goes where the content before it ends, in its container's block formatting context,
/// and the line is broken around it (CSS 2.1 §9.5.1, as Edge 158 lays out WPT CSS2 `float-in-inline-001`): a 100 x
/// 50 left float first in a span with a 40 start margin is at the line's start, the span after it at 140, its text
/// at 140; a right float after "aaaa" in a 200 wide block is at its right edge on that line.
#[test]
fn a_float_inside_an_inline_box_goes_where_the_content_before_it_ends() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    let lay_out = |side: Float, before: &str| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(200.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut span = inline_level(Style::default());
        span.layout.display = Display::Block;
        span.layout.margin.left = Length::Points(40.0);
        let mut float = sized(100.0, 50.0);
        float.layout.display = Display::Block;
        float.layout.float = side;
        let mut operations = vec![insert(None, block), insert(Some(0), span)];
        if !before.is_empty() {
            operations.push(insert(
                Some(1),
                inline_level(text_leaf(Style::default(), font, &mut text, before)),
            ));
        }
        let float_at = operations.len();
        operations.push(insert(Some(1), float));
        operations.push(insert(
            Some(1),
            inline_level(text_leaf(Style::default(), font, &mut text, "ab")),
        ));
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        (rects[1], rects[float_at], rects[float_at + 1])
    };
    let (span, float, after) = lay_out(Float::Left, "");
    assert_eq!((float.0, float.1), (0.0, 0.0));
    assert_eq!((span.0, after.0), (140.0, 140.0));
    let (_, float, _) = lay_out(Float::Right, "aaaa ");
    assert_eq!((float.0, float.1), (100.0, 0.0));
}

/// In a table's cells, an `overflow: auto` box's scrollbar does not count in its min- and max-content widths (Edge
/// 158, WPT css-overflow `table-max-content-with-scrollable-descendant`): a 10 wide, 80 high content in a 79 high
/// scroller with 15 px bars makes a 10 wide table, as an inline-block around the same scroller is 25 wide.
#[test]
fn an_auto_scrollbar_does_not_count_in_a_table_cell_s_widths() {
    use crate::flex::Overflow;
    let (_, font) = document();
    let scroller = || {
        let mut style = Style::default();
        style.layout.display = Display::Block;
        style.layout.overflow = Overflow::Auto;
        style.layout.scrollbar_width = 15.0;
        style.layout.height = Length::Points(79.0);
        style
    };
    let content = || {
        let mut style = sized(10.0, 80.0);
        style.layout.display = Display::Block;
        style
    };
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let row = tables.part(table, Display::TableRow);
    let cell = tables.part(row, Display::TableCell);
    let inner = tables.add(cell, scroller());
    tables.add(inner, content());
    let mut wrapper = Style::default();
    wrapper.layout.display = Display::FlowRoot;
    wrapper.layout.inline = true;
    let inline_block = tables.add(0, wrapper);
    let other = tables.add(inline_block, scroller());
    tables.add(other, content());
    let (laid, ids) = table_rects(&tables);
    assert_eq!(rect_in(&laid, &ids, table).2, 10.0);
    assert_eq!(rect_in(&laid, &ids, inline_block).2, 25.0);
}

/// In the fixed table layout, a cell's percentage width is of the room for its box as `box-sizing` says: a content
/// box's padding and border come on top (Edge 158: `width: 50%` with 1 of padding on each side, first in a 200 wide
/// table without spacing, is 102 wide, the two auto cells 49; WPT css-tables `calc-percent-plus-0px-fixed`).
#[test]
fn a_fixed_table_s_percentage_widths_are_of_the_cell_s_box() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.table.fixed = true;
        style.layout.width = Length::Points(200.0);
    }
    let row = tables.part(table, Display::TableRow);
    let a = tables.cell(row, "x", 0, 0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[a] {
        style.layout.width = Length::Percent(50.0);
        style.layout.box_sizing = BoxSizing::ContentBox;
        style.layout.padding.left = Length::Points(1.0);
        style.layout.padding.right = Length::Points(1.0);
    }
    let b = tables.cell(row, "y", 0, 0);
    let c = tables.cell(row, "z", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(
        (at(a).2, at(b).0, at(b).2, at(c).2),
        (102.0, 102.0, 49.0, 49.0)
    );
}

/// A line is as narrow as the floats beside any of its height leave it, not only those beside its strut (as Edge 158
/// lays out WPT CSS2 `floats-wrap-top-below-inline-001l`): under a 50 x 75 left float and a 100 x 75 one that clears
/// it, two 200 x 50 top-aligned inline-blocks in a 400 wide block go at 50 on the first line, and at 100 on the second
/// (50 to 100 high, beside both floats).
#[test]
fn a_line_is_as_narrow_as_the_floats_beside_its_height_leave_it() {
    use crate::flex::{Clear, Float, Position, VerticalAlign};
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut block = sized(400.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.position = Position::Static;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let float = |width: f64, clear: Clear| {
        let mut style = sized(width, 75.0);
        style.layout.display = Display::Block;
        style.layout.float = Float::Left;
        style.layout.clear = clear;
        style
    };
    let inline_block = || {
        let mut style = sized(200.0, 50.0);
        style.layout.display = Display::FlowRoot;
        style.layout.inline = true;
        style.layout.vertical_align = VerticalAlign::Top;
        style
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), float(50.0, Clear::Left)),
            insert(Some(0), float(100.0, Clear::Left)),
            insert(Some(0), inline_block()),
            insert(Some(0), inline_block()),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[3].0, rects[3].1), (50.0, 0.0));
    assert_eq!((rects[4].0, rects[4].1), (100.0, 50.0));
}

/// A float inside an inline box counts in its container's intrinsic sizes as the container's own floats do: beside
/// the lines in a max-content width (an inline-block holding a span with a 50 x 20 left float and "ab" is 66 wide,
/// the float and the text on one line).
#[test]
fn a_float_inside_an_inline_box_counts_in_its_container_s_intrinsic_sizes() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(400.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.position = Position::Static;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut inline_block = Style::default();
    inline_block.layout.display = Display::FlowRoot;
    inline_block.layout.inline = true;
    inline_block.strut = Some(Strut { font, style: SET });
    let mut span = inline_level(Style::default());
    span.layout.display = Display::Block;
    let mut float = sized(50.0, 20.0);
    float.layout.display = Display::Block;
    float.layout.float = Float::Left;
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), inline_block),
            insert(Some(1), span),
            insert(Some(2), float),
            insert(
                Some(2),
                inline_level(text_leaf(Style::default(), font, &mut text, "ab")),
            ),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1].2, 66.0);
    assert_eq!((rects[4].0, rects[4].1), (50.0, 1.0));
}

/// A float of no height narrows the lines whose band holds it (as Edge 158 lays out WPT CSS2
/// `floats-zero-height-wrap-002`): under a 10 x 30 left float and a 100 wide zero-height one clearing it (at 30),
/// three 300 x 20 bottom-aligned inline-blocks in a 500 wide block go at 10 on the first line, at 100 on the second
/// (20 to 40 high, the zero-height float inside it) and at 0 on the third.
#[test]
fn a_float_of_no_height_narrows_the_lines_beside_it() {
    use crate::flex::{Clear, Float, Position, VerticalAlign};
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut block = sized(500.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.position = Position::Static;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let float = |width: f64, height: f64, clear: Clear| {
        let mut style = sized(width, height);
        style.layout.display = Display::Block;
        style.layout.float = Float::Left;
        style.layout.clear = clear;
        style
    };
    let inline_block = || {
        let mut style = sized(300.0, 20.0);
        style.layout.display = Display::FlowRoot;
        style.layout.inline = true;
        style.layout.vertical_align = VerticalAlign::Bottom;
        style
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), float(10.0, 30.0, Clear::None)),
            insert(Some(0), float(100.0, 0.0, Clear::Left)),
            insert(Some(0), inline_block()),
            insert(Some(0), inline_block()),
            insert(Some(0), inline_block()),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    let at = |index: usize| (rects[index].0, rects[index].1);
    assert_eq!(
        (at(2), at(3), at(4), at(5)),
        ((0.0, 30.0), (10.0, 0.0), (100.0, 20.0), (0.0, 40.0))
    );
}

/// A box that avoids floats keeps its border box clear of them, but its margins may overlap them (CSS 2.1 §9.5, as
/// Edge 158 lays out WPT CSS2 `float-avoids-float-with-margin-012` and `new-fc-beside-float-with-margin`): between a
/// 20 px left float and a 20 px right one in a 100 wide block, a 30 wide flow root with a 40 left margin is at 40 on
/// their line; beside a 50 px left float, a 50 wide one with a 1 right margin is at 50, its margin past the block. A
/// negative margin is the box's own where no float reaches into the block: beside a zero-width float, an automatic
/// width with margins of -50 is 200 wide from -50 (`zero-width-floats`).
#[test]
fn a_box_that_avoids_floats_may_overlap_them_with_its_margins() {
    use crate::flex::{Float, Position};
    let lay_out = |floats: &[(Float, f64)], margins: (f64, f64), width: Option<f64>| {
        let (mut document, _) = document();
        let mut block = sized(100.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        let mut operations = vec![insert(None, block)];
        for &(side, float_width) in floats {
            let mut float = sized(float_width, 20.0);
            float.layout.display = Display::Block;
            float.layout.float = side;
            operations.push(insert(Some(0), float));
        }
        let mut root = sized(width.unwrap_or(0.0), 20.0);
        root.layout.display = Display::FlowRoot;
        if width.is_none() {
            root.layout.width = Length::Auto;
        }
        root.layout.margin.left = Length::Points(margins.0);
        root.layout.margin.right = Length::Points(margins.1);
        operations.push(insert(Some(0), root));
        let ids = apply(&mut document, &operations, "");
        let rects = rects_of(&document, &ids);
        let last = rects[rects.len() - 1];
        (last.0, last.1, last.2)
    };
    assert_eq!(
        lay_out(
            &[(Float::Left, 20.0), (Float::Right, 20.0)],
            (40.0, 0.0),
            Some(30.0)
        ),
        (40.0, 0.0, 30.0)
    );
    assert_eq!(
        lay_out(&[(Float::Left, 50.0)], (0.0, 1.0), Some(50.0)),
        (50.0, 0.0, 50.0)
    );
    assert_eq!(
        lay_out(&[(Float::Left, 0.0)], (-50.0, -50.0), None),
        (-50.0, 0.0, 200.0)
    );
    // A float that reaches into the block keeps a negative margin from pulling the box over it
    // (`flexbox_fbfc2`).
    assert_eq!(
        lay_out(&[(Float::Left, 50.0)], (-50.0, 0.0), Some(40.0)),
        (50.0, 0.0, 40.0)
    );
}

/// A box that avoids floats goes beside them over its whole height, not only its top (as Edge 158 lays out WPT CSS2
/// `floats-wrap-top-below-bfc-001l`): under a 50 x 75 left float and a 100 x 75 one that clears it, two 200 x 50 flow
/// roots in a 400 wide block go at 50 (beside the first float) and at 100 (50 to 100 high, beside both).
#[test]
fn a_box_that_avoids_floats_goes_beside_them_over_its_height() {
    use crate::flex::{Clear, Float, Position};
    let (mut document, _) = document();
    let mut block = sized(400.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.position = Position::Static;
    block.layout.height = Length::Auto;
    let float = |width: f64| {
        let mut style = sized(width, 75.0);
        style.layout.display = Display::Block;
        style.layout.float = Float::Left;
        style.layout.clear = Clear::Left;
        style
    };
    let root = || {
        let mut style = sized(200.0, 50.0);
        style.layout.display = Display::FlowRoot;
        style
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), float(50.0)),
            insert(Some(0), float(100.0)),
            insert(Some(0), root()),
            insert(Some(0), root()),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[3].0, rects[3].1), (50.0, 0.0));
    assert_eq!((rects[4].0, rects[4].1), (100.0, 50.0));
}

/// A table beside floats is as wide as its content within the room they leave (as Edge 158 lays out WPT CSS2
/// `floats-wrap-bfc-002-left-table`): beside a 100 x 100 left float in a 300 wide block, a table holding two 150 x 50
/// inline-blocks is 200 wide at 100, the second one on its second line.
#[test]
fn a_table_beside_floats_fits_the_room_they_leave() {
    use crate::flex::{Float, Position, VerticalAlign};
    use crate::retained::Strut;
    let (_, font) = document();
    let mut tables = Tables::new(font, 300.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[0] {
        style.layout.position = Position::Static;
        style.strut = Some(Strut { font, style: SET });
    }
    let mut float = sized(100.0, 100.0);
    float.layout.display = Display::Block;
    float.layout.float = Float::Left;
    tables.add(0, float);
    let table = tables.table(0, 0.0);
    let row = tables.part(table, Display::TableRow);
    let cell = tables.part(row, Display::TableCell);
    if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
        style.strut = Some(Strut { font, style: SET });
    }
    let inline_block = || {
        let mut style = sized(150.0, 50.0);
        style.layout.display = Display::FlowRoot;
        style.layout.inline = true;
        style.layout.vertical_align = VerticalAlign::Bottom;
        style
    };
    tables.add(cell, inline_block());
    let second = tables.add(cell, inline_block());
    let (laid, ids) = table_rects(&tables);
    let table_rect = rect_in(&laid, &ids, table);
    assert_eq!(
        (table_rect.0, table_rect.1, table_rect.2),
        (100.0, 0.0, 200.0)
    );
    assert_eq!(rect_in(&laid, &ids, second).0, 100.0);
}

/// A scroller's end padding goes after its last child's margin box in the block axis, a negative margin pulling it
/// in (as Edge 158 lays out WPT css-overflow `overflow-negative-margin`): a 100 high child with a -10 bottom margin
/// and 10 of padding after it fill a 100 x 100 `overflow: auto` box without a scrollbar, the child 100 wide.
#[test]
fn a_scroller_s_end_padding_goes_after_its_child_s_margin_box() {
    use crate::flex::{Overflow, Position};
    let (mut document, _) = document();
    let mut scroller = sized(100.0, 100.0);
    scroller.layout.display = Display::Block;
    scroller.layout.position = Position::Static;
    scroller.layout.overflow = Overflow::Auto;
    scroller.layout.scrollbar_width = 15.0;
    scroller.layout.padding.bottom = Length::Points(10.0);
    let mut child = sized(0.0, 100.0);
    child.layout.display = Display::Block;
    child.layout.width = Length::Auto;
    child.layout.margin.bottom = Length::Points(-10.0);
    let ids = apply(
        &mut document,
        &[insert(None, scroller), insert(Some(0), child)],
        "",
    );
    assert_eq!(rects_of(&document, &ids)[1].2, 100.0);
}

/// A float met inside a line, as Edge 158 lays out WPT CSS2 `float-nowrap-4`, `-7` and `-9` (Chromium's line
/// breaker): in an 80 wide block, a 40 x 40 right float after "s" in one nowrap line is at that line's top and the
/// line stays there, overflowing it; at the start of a nowrap span that goes to the second line, after "some ", it is
/// that line's (at 18) and the line goes below it (its text at 59); after "text " on the span's line, it is beside it
/// and the line stays at 18 (its text at 19).
#[test]
fn a_float_met_inside_a_line_keeps_that_line_where_it_is() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    use crate::text::WhiteSpace;
    // `before` in the block, then a span with `inside` (nowrap), the float, and `after` (nowrap).
    let lay_out = |before: &str, inside: &str, after: &str| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(80.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let nowrap = |text: &mut String, string: &str| {
            let mut leaf = inline_level(text_leaf(Style::default(), font, text, string));
            leaf.text.as_mut().unwrap().style.white_space = WhiteSpace::NoWrap;
            leaf
        };
        let mut span = inline_level(Style::default());
        span.layout.display = Display::Block;
        let mut float = sized(40.0, 40.0);
        float.layout.display = Display::Block;
        float.layout.float = Float::Right;
        let mut operations = vec![insert(None, block)];
        if !before.is_empty() {
            operations.push(insert(
                Some(0),
                inline_level(text_leaf(Style::default(), font, &mut text, before)),
            ));
        }
        let span_at = operations.len();
        operations.push(insert(Some(0), span));
        if !inside.is_empty() {
            operations.push(insert(Some(span_at), nowrap(&mut text, inside)));
        }
        let float_at = operations.len();
        operations.push(insert(Some(span_at), float));
        operations.push(insert(Some(span_at), nowrap(&mut text, after)));
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        (rects[0].3, rects[float_at], rects[float_at + 1])
    };
    let (height, float, after) = lay_out("", "s", "ome text that overflows");
    assert_eq!((float.0, float.1), (40.0, 0.0));
    assert_eq!((after.0, after.1, height), (8.0, 1.0, 40.0));
    let (height, float, after) = lay_out("some ", "", "text that overflows");
    assert_eq!((float.0, float.1), (40.0, 18.0));
    assert_eq!((after.0, after.1, height), (0.0, 59.0, 76.0));
    let (height, float, after) = lay_out("some ", "text ", "that overflows");
    assert_eq!((float.0, float.1), (40.0, 18.0));
    assert_eq!((after.0, after.1, height), (36.0, 19.0, 58.0));
}

/// With collapsed borders, rows', row groups', columns' and column groups' borders are candidates for the grid's
/// edges too (CSS 2.1 §17.6.2.1, as Edge 158 lays out WPT CSS2 `collapsing-table-borders-003`,
/// `border-conflict-element-*`): a row's top and bottom on its edges, its left and right on the table's; a column's
/// left and right on its edges, its top and bottom on the table's. Cells of 1 wide borders with "ab", "cd" over
/// "g", "hi".
#[test]
fn collapsed_borders_count_rows_groups_and_columns() {
    let (_, font) = document();
    // Border widths of the first row, of the row group around both rows and of the first column.
    let build = |row: f64, group: f64, column: f64| {
        let mut tables = Tables::new(font, 400.0);
        let table = tables.table(0, 0.0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.table.collapse = true;
        }
        let col = tables.part(table, Display::TableColumn);
        let body = tables.part(table, Display::TableRowGroup);
        let first = tables.part(body, Display::TableRow);
        let cells = [
            tables.cell(first, "ab", 0, 0),
            tables.cell(first, "cd", 0, 0),
        ];
        let second = tables.part(body, Display::TableRow);
        let lower = [tables.cell(second, "g", 0, 0), tables.cell(second, "hi", 0, 0)];
        for &cell in cells.iter().chain(&lower) {
            if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
                style.layout.border = edges(1.0);
            }
        }
        for (part, width) in [(first, row), (body, group), (col, column)] {
            if let Mutation::Insert { style, .. } = &mut tables.operations[part] {
                style.layout.border = edges(width);
            }
        }
        let (document, ids) = table_rects(&tables);
        let at = |index| rect_in(&document, &ids, index);
        (at(table), [at(cells[0]), at(cells[1]), at(lower[0]), at(lower[1])])
    };
    // A 10 wide row border: the first row's edges 10 (top, bottom, outer left and right), the second row's sides 1.
    // The table has half the widest outer edges (5, 5, 5, 0.5); each cell half of each of its edges.
    let (table, cells) = build(10.0, 0.0, 0.0);
    assert_eq!(table, (0.0, 0.0, 53.0, 57.0));
    assert_eq!(cells[0], (5.0, 5.0, 21.5, 28.0));
    assert_eq!(cells[1], (26.5, 5.0, 21.5, 28.0));
    assert_eq!(cells[2], (5.0, 33.0, 21.5, 23.5));
    // A 6 wide row group border: its top above the first row, its bottom below the second, its sides on both rows'.
    let (table, cells) = build(0.0, 6.0, 0.0);
    assert_eq!(table, (0.0, 0.0, 45.0, 49.0));
    assert_eq!(cells[0], (3.0, 3.0, 19.5, 21.5));
    assert_eq!(cells[3], (22.5, 24.5, 19.5, 21.5));
    // A 4 wide column border: the first column's left and right edges 4, its top and bottom 4, the second's 1.
    let (table, cells) = build(0.0, 0.0, 4.0);
    assert_eq!(table, (0.0, 0.0, 41.0, 45.0));
    assert_eq!(cells[0], (2.0, 2.0, 20.0, 20.5));
    assert_eq!(cells[1], (22.0, 2.0, 18.5, 20.5));
}

/// Chromium takes each text's part on a line at its width rounded up to 1/64 px (`ShapeResult::SnappedWidth`, as
/// Edge 158 puts what follows a text): with a 0.1 letter spacing, "ab" is 16.2 wide and a 10 x 10 inline-block after
/// it starts at 16.203125, a span around it is that wide; "ab ab" is one item, 36.5 wide (a multiple of 1/64), not
/// rounded word by word.
#[test]
fn what_follows_a_text_starts_after_its_width_rounded_up_to_a_64th() {
    use crate::flex::Position;
    use crate::retained::Strut;
    let lay_out = |words: &str, spanned: bool| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(400.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, words));
        leaf.text.as_mut().unwrap().style.letter_spacing = 0.1;
        let mut span = inline_level(Style::default());
        span.layout.display = Display::Block;
        let mut boxed = sized(10.0, 10.0);
        boxed.layout.display = Display::FlowRoot;
        boxed.layout.inline = true;
        let operations = if spanned {
            vec![
                insert(None, block),
                insert(Some(0), span),
                insert(Some(1), leaf),
                insert(Some(0), boxed),
            ]
        } else {
            vec![insert(None, block), insert(Some(0), leaf), insert(Some(0), boxed)]
        };
        let ids = apply(&mut document, &operations, &text);
        rects_of(&document, &ids)
    };
    let rects = lay_out("ab", false);
    assert_eq!(rects[2].0, 16.203125);
    let rects = lay_out("ab", true);
    assert_eq!((rects[1].2, rects[3].0), (16.203125, 16.203125));
    let rects = lay_out("ab ab", false);
    assert_eq!(rects[2].0, 36.5);
}

/// Lengths are in Chromium's 1/64 px layout unit, as Edge 158 lays them out: a width of 33.999 is 33.984375 and
/// 33.3333 % of 300 is 99.984375 (truncated, the percentage taken in floats); a line height of 1.2 at 16 px is
/// 19.1875 (floored) and one of 19.2 is 19.203125 (rounded).
#[test]
fn lengths_and_line_heights_are_in_64ths_of_a_pixel() {
    use crate::flex::Position;
    use crate::retained::Strut;
    use crate::text::LineHeight;
    let (mut widths, _) = document();
    let mut parent = sized(300.0, 100.0);
    parent.layout.display = Display::Block;
    parent.layout.position = Position::Static;
    let block = |width: Length| {
        let mut style = sized(0.0, 1.0);
        style.layout.display = Display::Block;
        style.layout.width = width;
        style
    };
    let ids = apply(
        &mut widths,
        &[
            insert(None, parent),
            insert(Some(0), block(Length::Points(33.999))),
            insert(Some(0), block(Length::Percent(33.3333))),
        ],
        "",
    );
    let rects = rects_of(&widths, &ids);
    assert_eq!((rects[1].2, rects[2].2), (33.984375, 99.984375));
    let line = |line_height: LineHeight| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(300.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        let style = TextStyle { line_height, ..SET };
        block.strut = Some(Strut { font, style });
        let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, "ab"));
        leaf.text.as_mut().unwrap().style.line_height = line_height;
        let ids = apply(&mut document, &[insert(None, block), insert(Some(0), leaf)], &text);
        rects_of(&document, &ids)[0].3
    };
    assert_eq!(line(LineHeight::Number(1.2)), 19.1875);
    assert_eq!(line(LineHeight::Length(19.2)), 19.203125);
}

/// Each run of a row's children that are not cells is in an anonymous cell of its own, between its cells (CSS 2.1
/// §17.2.1, as Edge 158 lays out WPT CSS2 `table-anonymous-objects-087`): "ab" (a block), a cell with "cd", then
/// "ef" and "gh" make three columns, 16, 16 and 32 + 4 wide, the last one holding both texts on one line.
#[test]
fn a_row_wraps_each_run_of_other_children_in_an_anonymous_cell() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let row = tables.part(table, Display::TableRow);
    let inline = |tables: &mut Tables, words: &str| {
        let leaf = inline_level(text_leaf(Style::default(), font, &mut tables.text, words));
        tables.add(row, leaf)
    };
    let mut block = Style::default();
    block.layout.display = Display::Block;
    let block = text_leaf(block, font, &mut tables.text, "ab");
    let block = tables.add(row, block);
    let cell = tables.cell(row, "cd", 0, 0);
    let ef = inline(&mut tables, "ef ");
    let gh = inline(&mut tables, "gh");
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!((at(block).0, at(block).2), (0.0, 16.0));
    assert_eq!((at(cell).0, at(cell).2), (16.0, 16.0));
    assert_eq!((at(ef).0, at(gh).0, at(gh).1), (32.0, 52.0, at(ef).1));
    assert_eq!(at(table).2, 68.0);
}

/// A size through an aspect ratio is in Chromium's layout unit, truncated as `LayoutUnit::MulDiv` does (Edge 158, as
/// in Taffy's `absolute_aspect_ratio_fill_height`): a 100 wide block with a 3 / 2 ratio is 66.65625 high, not 66.67.
#[test]
fn a_size_through_an_aspect_ratio_is_truncated_to_a_64th() {
    use crate::flex::Position;
    let (mut document, _) = document();
    let mut parent = sized(300.0, 300.0);
    parent.layout.display = Display::Block;
    parent.layout.position = Position::Static;
    let mut block = sized(100.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.layout.aspect_ratio = Some(1.5);
    let ids = apply(&mut document, &[insert(None, parent), insert(Some(0), block)], "");
    assert_eq!(rects_of(&document, &ids)[1].3, 66.65625);
}

/// `fr` tracks get their shares in Chromium's layout unit, track by track with what the tracks before them left
/// over, truncated to 1/64 px (Edge 158): three `1fr` columns of 200 are 4266, 4267 and 4266 64ths wide (the last
/// 64th unused), `1fr 2fr` 4266 and 8534; written as `repeat(3, 1fr)` the same.
#[test]
fn fr_tracks_share_their_space_in_64ths_as_chromium() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    for (columns, items, widths) in [
        ("1fr 1fr 1fr", 3, vec![4266, 4267, 4266]),
        ("repeat(3, 1fr)", 3, vec![4266, 4267, 4266]),
        ("1fr 2fr", 2, vec![4266, 8534]),
    ] {
        let (mut document, _) = document();
        let mut text = String::new();
        let grid = grid_container(
            &mut text,
            200.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, columns)],
        );
        let mut operations = vec![insert(None, grid)];
        for _ in 0..items {
            operations.push(insert(Some(0), grid_item(10.0, auto, auto)));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        let actual: Vec<i64> = rects[1..].iter().map(|rect| (rect.2 * 64.0).round() as i64).collect();
        assert_eq!(actual, widths, "{columns}");
    }
}

/// Stretched `auto` tracks share the free space in Chromium's layout unit: 64ths divided and truncated, the 64ths
/// left one each to the last ones (Edge 158): three auto columns stretched to 200 are 4266, 4267 and 4267 64ths
/// wide, six 2133, 2133, 2133, 2133, 2134 and 2134.
#[test]
fn stretched_auto_tracks_share_the_space_in_64ths_as_chromium() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    for (columns, items, widths) in [
        ("auto auto auto", 3, vec![4266, 4267, 4267]),
        ("repeat(6, auto)", 6, vec![2133, 2133, 2133, 2133, 2134, 2134]),
    ] {
        let (mut document, _) = document();
        let mut text = String::new();
        let grid = grid_container(
            &mut text,
            200.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, columns)],
        );
        let mut operations = vec![insert(None, grid)];
        for _ in 0..items {
            operations.push(insert(Some(0), grid_item(10.0, auto, auto)));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        let actual: Vec<i64> = rects[1..].iter().map(|rect| (rect.2 * 64.0).round() as i64).collect();
        assert_eq!(actual, widths, "{columns}");
    }
}

/// A centered line starts half its room in as Chromium halves its layout unit, truncated (Edge 158): "ab" and a 10 wide
/// inline-block (26) centered in a block 41.015625 wide (15.015625 of room) start at 7.5, not 7.5078125 (as in WPT
/// CSS2 `text-transform-bicameral-009`).
#[test]
fn a_centered_line_starts_half_its_room_in_truncated_to_a_64th() {
    use crate::flex::Position;
    use crate::retained::Strut;
    use crate::text::TextAlign;
    let lay_out = |width: f64, style: TextStyle| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(width, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style });
        let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, "ab"));
        leaf.text.as_mut().unwrap().style = style;
        let mut inline_block = Style::default();
        inline_block.layout.display = Display::FlowRoot;
        inline_block.layout.inline = true;
        inline_block.layout.width = Length::Points(10.0);
        inline_block.layout.height = Length::Points(10.0);
        let ids = apply(
            &mut document,
            &[insert(None, block), insert(Some(0), leaf), insert(Some(0), inline_block)],
            &text,
        );
        rects_of(&document, &ids)
    };
    let centered = TextStyle { align: TextAlign::Center, ..SET };
    // The line is "ab" and a 10 wide inline-block: 26 wide in 41.015625.
    let rects = lay_out(41.015625, centered);
    assert_eq!(rects[2].0, 7.5 + 16.0);
}

/// A block that size containment gives a height (`contain: size`, `contain-intrinsic-size: 111px 222px`) counts in its
/// parent's height, its margins no longer collapsing through it as an empty block's (Edge 158, WPT css-sizing
/// `contain-intrinsic-size-001`: the body is 222 high, not 0).
#[test]
fn a_size_contained_block_counts_in_its_parent_s_height() {
    use crate::flex::{contain, Position};
    let (mut document, _) = document();
    let mut root = sized(984.0, 600.0);
    root.layout.display = Display::Block;
    root.layout.position = Position::Static;
    let mut body = Style::default();
    body.layout.display = Display::Block;
    let mut target = Style::default();
    target.layout.display = Display::Block;
    target.layout.contain = contain::SIZE;
    target.layout.contain_intrinsic_width = Length::Points(111.0);
    target.layout.contain_intrinsic_height = Length::Points(222.0);
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), body), insert(Some(1), target)], "");
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].3, rects[2].3), (222.0, 222.0));
}

/// An absolute grid item shares no baseline: `align-self: last baseline` falls back to the end of its area, as
/// `justify-self` already did (Edge 158, WPT css-grid `grid-abspos-staticpos-align-self-last-baseline-001`): a 6 high
/// box in the second row (20 high, from 2) of a positioned grid sits at 16; in a 2 high row from 0, at -4.
#[test]
fn an_absolute_grid_item_s_last_baseline_falls_back_to_the_end() {
    use crate::flex::{GridLine, Position};
    use crate::retained::grid_part;
    let line = |number: i32| GridLine::Line {
        number,
        named: false,
    };
    for (rows, expected) in [("2px 20px 2px", 16.0), ("0px 2px 0px", -4.0)] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut grid = grid_container(
            &mut text,
            100.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_ROWS, rows)],
        );
        grid.layout.position = Position::Relative;
        let mut item = grid_item(6.0, (line(1), line(2)), (line(2), line(3)));
        item.layout.position = Position::Absolute;
        item.layout.align_self = Align::LastBaseline;
        let ids = apply(&mut document, &[insert(None, grid), insert(Some(0), item)], &text);
        assert_eq!(rects_of(&document, &ids)[1].1, expected, "{rows}");
    }
}

/// An aspect ratio transfers the cross axis's limits to the main size only when the ratio gives that size (Edge 158,
/// WPT css-flexbox `image-as-flexitem-size-001`): a 16 x 16 image in a 40 x 40 row is 30 x 10 with `width: 30px;
/// max-height: 10px` and 10 x 30 with `width: 10px; min-height: 30px`, as with the limits on the main axis. The
/// measurer answers as the hosts do: a side the core fixes gives the other by the ratio.
#[test]
fn a_flex_item_s_ratio_transfers_limits_only_to_a_main_size_it_gives() {
    use crate::flex::MeasureMode;
    fn answer(request: MeasureRequest) -> flex::Size {
        let (w, h) = (request.width, request.height);
        let size = match (w.mode == MeasureMode::Exactly, h.mode == MeasureMode::Exactly) {
            (true, true) => (w.size, h.size),
            (true, false) => (w.size, w.size),
            (false, true) => (h.size, h.size),
            _ => (16.0, 16.0),
        };
        flex::Size { width: size.0, height: size.1 }
    }
    struct Host;
    impl Measurer for Host {
        fn measure(&mut self, _node: NodeId, _key: u64, request: MeasureRequest) -> Option<flex::Size> {
            Some(answer(request))
        }
    }
    let p = Length::Points;
    // (width, height, min w, min h, max w, max h) and Edge's size.
    for (sizes, expected) in [
        ((Length::Auto, Length::Auto, p(30.0), p(0.0), Length::Auto, p(10.0)), (30.0, 10.0)),
        ((Length::Auto, Length::Auto, p(0.0), p(30.0), p(10.0), Length::Auto), (10.0, 30.0)),
        ((Length::Auto, p(10.0), p(30.0), p(0.0), Length::Auto, Length::Auto), (30.0, 10.0)),
        ((p(30.0), Length::Auto, p(0.0), p(0.0), Length::Auto, p(10.0)), (30.0, 10.0)),
        ((Length::Auto, p(30.0), p(0.0), p(0.0), p(10.0), Length::Auto), (10.0, 30.0)),
        ((p(10.0), Length::Auto, p(0.0), p(30.0), Length::Auto, Length::Auto), (10.0, 30.0)),
    ] {
        let mut document = UiDocument::new().unwrap();
        document.verify_measurer = Some(|_, request| answer(request));
        let mut flexbox = sized(40.0, 40.0);
        flexbox.layout.align_items = Align::FlexStart;
        let mut image = Style { content: Some(1), ..Style::default() };
        image.layout.display = Display::Block;
        image.layout.replaced = true;
        image.layout.aspect_ratio = Some(1.0);
        (
            image.layout.width,
            image.layout.height,
            image.layout.min_width,
            image.layout.min_height,
            image.layout.max_width,
            image.layout.max_height,
        ) = sizes;
        let revision = document.document_revision();
        let ids: Vec<NodeId> = document
            .apply_batch_text(revision, &[insert(None, flexbox), insert(Some(0), image)], "", Some(&mut Host))
            .unwrap().inserted_ids.into_iter().flatten().collect();
        let rect = rects_of(&document, &ids)[1];
        assert_eq!((rect.2, rect.3), expected, "{sizes:?}");
    }
}

/// A row group's own height is a minimum for its rows (as Edge 158 lays out WPT CSS2 `height-applies-to-001`): a
/// 96 high group with one row of "ab" makes the row and its cell 96 high.
#[test]
fn a_row_group_s_height_is_a_minimum_for_its_rows() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    let group = tables.part(table, Display::TableRowGroup);
    if let Mutation::Insert { style, .. } = &mut tables.operations[group] {
        style.layout.height = Length::Points(96.0);
    }
    let row = tables.part(group, Display::TableRow);
    let cell = tables.cell(row, "ab", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!((at(group).3, at(row).3, at(cell).3), (96.0, 96.0, 96.0));
}

/// A table laid out as a variant (a flex item sized through a base-size variant) keeps its anonymous cell by its
/// source: the cell's slot was looked up by the variant's id and the core panicked (WPT css-flexbox
/// `table-item-flex-percentage-min-width`). A `display: table` item with `min-width: 100%` and no shrink in a 180
/// wide flex row is 180 wide, its block in its anonymous cell.
#[test]
fn a_table_variant_keeps_its_anonymous_cell_by_its_source() {
    let mut block = sized(10.0, 20.0);
    block.layout.display = Display::Block;
    let (mut document, _) = document();
    let mut flex = sized(180.0, 0.0);
    flex.layout.height = Length::Auto;
    let mut item = Style::default();
    item.layout.display = Display::Table;
    item.layout.shrink = 0.0;
    item.layout.min_width = Length::Percent(100.0);
    let ids = apply(
        &mut document,
        &[insert(None, flex), insert(Some(0), item), insert(Some(1), block)],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].2, rects[1].3), (180.0, 20.0));
    assert_eq!(rects[2], (0.0, 0.0, 10.0, 20.0));
}

/// An item spanning tracks shares its extra space out in Chromium's layout unit (`DistributeExtraSpaceToSets`): each
/// track its part of what is left, in 64ths truncated, the last the rest (Edge 158): a 20 wide item over three `auto`
/// columns makes them 426, 427 and 427 64ths wide, a 100 wide one 2133, 2133 and 2134, also with `fit-content(40px)`
/// first.
#[test]
fn a_spanning_item_shares_its_space_in_64ths_as_chromium() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let line = |number: i32| GridLine::Line { number, named: false };
    for (columns, width, widths) in [
        ("auto auto auto", 20.0, vec![426, 427, 427]),
        ("auto auto auto", 100.0, vec![2133, 2133, 2134]),
        ("fit-content(40px) auto auto", 100.0, vec![2133, 2133, 2134]),
    ] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut grid = grid_container(&mut text, 300.0, (0.0, 0.0), &[(grid_part::TEMPLATE_COLUMNS, columns)]);
        grid.layout.justify_content = flex::JustifyContent::FlexStart;
        let mut wide = grid_item(5.0, (line(1), line(-1)), (line(1), GridLine::Auto));
        wide.layout.width = Length::Points(width);
        let mut operations = vec![insert(None, grid), insert(Some(0), wide)];
        for column in 1..=3 {
            operations.push(insert(
                Some(0),
                grid_item(5.0, (line(column), GridLine::Auto), (line(2), GridLine::Auto)),
            ));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        let actual: Vec<i64> = rects[2..].iter().map(|rect| (rect.2 * 64.0).round() as i64).collect();
        assert_eq!(actual, widths, "{columns} {width}");
    }
}

/// An absolute box with a ratio and one size takes the other from the ratio, not from its insets (Edge 158, WPT
/// css-sizing `aspect-ratio/abspos-005`, `-006`): 100 wide with a 1/1 ratio between a top and a bottom inset 500
/// apart, it is 100 high; 100 high between a left and a right inset 500 apart, 100 wide.
#[test]
fn an_absolute_box_s_ratio_gives_the_size_its_insets_would_stretch() {
    use crate::flex::Position;
    for (width, height) in [(Length::Points(100.0), Length::Auto), (Length::Auto, Length::Points(100.0))] {
        let (mut document, _) = document();
        let mut parent = sized(500.0, 500.0);
        parent.layout.display = Display::Block;
        parent.layout.position = Position::Relative;
        let mut item = sized(0.0, 0.0);
        item.layout.display = Display::Block;
        item.layout.position = Position::Absolute;
        item.layout.width = width;
        item.layout.height = height;
        item.layout.aspect_ratio = Some(1.0);
        for edge in [&mut item.layout.inset.left, &mut item.layout.inset.right] {
            *edge = Length::Points(0.0);
        }
        for edge in [&mut item.layout.inset.top, &mut item.layout.inset.bottom] {
            *edge = Length::Points(0.0);
        }
        let ids = apply(&mut document, &[insert(None, parent), insert(Some(0), item)], "");
        let rect = rects_of(&document, &ids)[1];
        assert_eq!((rect.2, rect.3), (100.0, 100.0), "{width:?} {height:?}");
    }
}

/// The free space goes to the tracks' base sizes in Chromium's layout unit (§11.6 maximize,
/// `DistributeExtraSpaceToSetsEqually`): the tracks by their room, the smallest first, each its part of what is left
/// in 64ths truncated, at most its room (Edge 158): three `minmax(0px, 10px)` columns in 20.046875 are 427, 428 and 428
/// 64ths wide; `minmax(0px, 2px)` first, 128, 577 and 578.
#[test]
fn the_free_space_goes_to_the_tracks_in_64ths_as_chromium() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    for (columns, widths) in [
        ("minmax(0px, 10px) minmax(0px, 10px) minmax(0px, 10px)", vec![427, 428, 428]),
        ("minmax(0px, 2px) minmax(0px, 10px) minmax(0px, 10px)", vec![128, 577, 578]),
    ] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut grid = grid_container(&mut text, 20.046875, (0.0, 0.0), &[(grid_part::TEMPLATE_COLUMNS, columns)]);
        grid.layout.justify_content = flex::JustifyContent::FlexStart;
        let mut operations = vec![insert(None, grid)];
        for _ in 0..3 {
            operations.push(insert(Some(0), grid_item(5.0, auto, auto)));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        let actual: Vec<i64> = rects[1..].iter().map(|rect| (rect.2 * 64.0).round() as i64).collect();
        assert_eq!(actual, widths, "{columns}");
    }
}

/// A box with a ratio that its content sizes (a float, a flex column's item that is not stretched) has its fit-content
/// width and the height its ratio gives it, its maximum height bounding that width through the ratio (Edge 158: a
/// float with `aspect-ratio: 2` around 101 of content is 101 x 50.5, with `max-height: 20px` 40 x 20; Taffy
/// `aspect_ratio_flex_column_fill_max_width`): "ab cd ef gh" (76 wide) makes it 76 x 38, or 40 x 20.
#[test]
fn a_box_its_content_sizes_has_the_height_its_ratio_gives() {
    use crate::flex::{FlexDirection, Float};
    for (float, max_height, expected) in [
        (false, None, (76.0, 38.0)),
        (false, Some(20.0), (40.0, 20.0)),
        (true, None, (76.0, 38.0)),
        (true, Some(20.0), (40.0, 20.0)),
    ] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(100.0, 100.0);
        if float {
            root.layout.display = Display::Block;
        } else {
            root.layout.display = Display::Flex;
            root.layout.direction = FlexDirection::Column;
            root.layout.align_items = Align::FlexStart;
        }
        let mut item = sized(0.0, 0.0);
        item.layout.display = Display::Block;
        (item.layout.width, item.layout.height) = (Length::Auto, Length::Auto);
        item.layout.shrink = 1.0;
        item.layout.box_sizing = BoxSizing::ContentBox;
        item.layout.aspect_ratio = Some(2.0);
        if let Some(value) = max_height {
            item.layout.max_height = Length::Points(value);
        }
        if float {
            item.layout.float = Float::Left;
        }
        let mut words = text_leaf(Style::default(), font, &mut text, "ab cd ef gh");
        words.layout.display = Display::Block;
        words.layout.inline = true;
        let ids = apply(
            &mut document,
            &[insert(None, root), insert(Some(0), item), insert(Some(1), words)],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[1].2, rects[1].3), expected, "float {float}, max-height {max_height:?}");
    }
}

/// A grid item with a ratio whose height stretches to its row has at least the width that height gives through the
/// ratio, its automatic minimum (CSS Grid 1 §6.6), within its maximum width, and within its area when its columns'
/// maximums are fixed (Edge 158: `aspect-ratio: 2` in a 100 wide grid with a 300 high row is 600 x 300, with
/// `max-width: 50px` 50 x 25, with `min-width: 150px` 150 x 75, with `align-items: start` 100 x 50; a 1/1 box in a
/// 50 wide, 100 high grid is 100 x 100 in a `1fr` column, 50 x 50 in a `50px` one).
#[test]
fn a_grid_item_s_ratio_gives_its_stretched_height_s_width_as_its_minimum() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    let cases: [(f64, f64, &str, f64, Length, Length, Align, (f64, f64)); 6] = [
        (100.0, 300.0, "auto", 2.0, Length::Auto, Length::Auto, Align::Normal, (600.0, 300.0)),
        (100.0, 300.0, "auto", 2.0, Length::Auto, Length::Points(50.0), Align::Normal, (50.0, 25.0)),
        (100.0, 300.0, "auto", 2.0, Length::Points(150.0), Length::Auto, Align::Normal, (150.0, 75.0)),
        (100.0, 300.0, "auto", 2.0, Length::Auto, Length::Auto, Align::FlexStart, (100.0, 50.0)),
        (50.0, 100.0, "1fr", 1.0, Length::Auto, Length::Auto, Align::Normal, (100.0, 100.0)),
        (50.0, 100.0, "50px", 1.0, Length::Auto, Length::Auto, Align::Normal, (50.0, 50.0)),
    ];
    for (index, (width, height, columns, ratio, min_width, max_width, align, expected)) in
        cases.into_iter().enumerate()
    {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut grid = grid_container(&mut text, width, (0.0, 0.0), &[(grid_part::TEMPLATE_COLUMNS, columns)]);
        grid.layout.height = Length::Points(height);
        grid.layout.align_items = align;
        grid.layout.justify_items = flex::JustifyAlign::default();
        let mut item = grid_item(0.0, auto, auto);
        item.layout.height = Length::Auto;
        item.layout.aspect_ratio = Some(ratio);
        (item.layout.min_width, item.layout.max_width) = (min_width, max_width);
        let ids = apply(&mut document, &[insert(None, grid), insert(Some(0), item)], &text);
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[1].2, rects[1].3), expected, "case {index}");
    }
}

/// A track's percentage is in Chromium's layout unit, taken in floats and truncated to 1/64 px as a box's is (Edge 158
/// makes a `20%` column of 322 64.390625 wide, not 64.4; Taffy `grid_span_13_most_non_flex_with_minmax_indefinite`).
#[test]
fn a_percentage_track_is_truncated_to_a_64th() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(&mut text, 322.0, (0.0, 0.0), &[(grid_part::TEMPLATE_COLUMNS, "20% 1fr")]);
    grid.layout.justify_content = flex::JustifyContent::FlexStart;
    let line = |number: i32| GridLine::Line { number, named: false };
    let item = grid_item(10.0, (line(1), line(2)), (GridLine::Auto, GridLine::Auto));
    let ids = apply(&mut document, &[insert(None, grid), insert(Some(0), item)], &text);
    assert_eq!(rects_of(&document, &ids)[1].2, 64.390625);
}

/// A grid item whose width or height is `min-content` or `max-content` contributes its min-content size as its
/// minimum, as a length does, not its automatic minimum within the fixed maximum it spans (Chromium; Edge 158 makes a
/// `minmax(auto, 50px)` track 100 for an item of that size, Taffy `grid_minmax_auto_fixed_item_*_content`).
#[test]
fn an_item_sized_by_a_content_keyword_contributes_its_min_content_size_as_its_minimum() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let auto = (GridLine::Auto, GridLine::Auto);
    for (row, keyword) in [(true, Length::MaxContent), (true, Length::MinContent), (false, Length::MaxContent)] {
        let (mut document, _) = document();
        let mut text = String::new();
        let part = if row { grid_part::TEMPLATE_COLUMNS } else { grid_part::TEMPLATE_ROWS };
        let mut grid = grid_container(&mut text, 200.0, (0.0, 0.0), &[(part, "minmax(auto, 50px)")]);
        if !row {
            grid.layout.height = Length::Points(200.0);
        }
        let mut first = grid_item(0.0, auto, auto);
        if row {
            first.layout.width = keyword;
            first.layout.height = Length::Auto;
        } else {
            first.layout.height = keyword;
        }
        let ids = apply(
            &mut document,
            &[
                insert(None, grid),
                insert(Some(0), first),
                insert(Some(1), sized(100.0, if row { 25.0 } else { 100.0 })),
                insert(Some(0), grid_item(0.0, auto, auto)),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        if row {
            assert_eq!((rects[3].1, rects[3].2), (25.0, 100.0), "{keyword:?}");
        } else {
            assert_eq!((rects[1].3, rects[3].1), (100.0, 100.0), "{keyword:?}");
        }
    }
}

/// An inline-level absolute box among block-level boxes, outside any run of lines, has its static position where an
/// empty line there would start: beside the floats at its top, by its container's text alignment (as Chromium; WPT
/// css-position `static-position/inline-level-absolute-in-block-level-context-001` to `-003`): after a block 50 high
/// and a 50 wide left float in a 100 wide block, at 50 (start), 75 (center) or 100 (end), 50 down, alone or between
/// white space that collapses away; a block-level one at the content box's left edge.
#[test]
fn an_inline_absolute_box_among_blocks_starts_where_an_empty_line_would() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    use crate::text::TextAlign;
    for (inline, align, x, spaced) in [
        (true, TextAlign::Start, 50.0, false),
        (true, TextAlign::Center, 75.0, false),
        (true, TextAlign::End, 100.0, false),
        (false, TextAlign::Center, 0.0, false),
        (true, TextAlign::Start, 50.0, true),
        (true, TextAlign::Center, 75.0, true),
    ] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(100.0, 100.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Relative;
        block.strut = Some(Strut {
            font,
            style: TextStyle { align, ..SET },
        });
        let mut inflow = sized(100.0, 50.0);
        inflow.layout.display = Display::Block;
        let mut float = sized(50.0, 50.0);
        float.layout.display = Display::Block;
        float.layout.float = Float::Left;
        let mut absolute = sized(50.0, 50.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inline = inline;
        let mut operations = vec![insert(None, block), insert(Some(0), inflow), insert(Some(0), float)];
        if spaced {
            operations.push(insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, " "))));
        }
        let at = operations.len();
        operations.push(insert(Some(0), absolute));
        if spaced {
            operations.push(insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, " "))));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[at].0, rects[at].1), (x, 50.0), "inline {inline}, {align:?}, spaced {spaced}");
    }
}

/// A box with a transformation is the containing block of its fixed and absolute descendants, positioned or not (CSS
/// Transforms 1 §2; Edge 158 places a `position: fixed; top: 0; left: 0` child of a `transform: scale(1)` box at that
/// box's padding box, WPT css-overflow `line-clamp/line-clamp-with-fixed-pos-005`): in a box 20 from the left and 30
/// down, a fixed one at 0, 0 is at 20, 30, an absolute one at 10, 10 at 30, 40; without the transformation, the fixed
/// one at the root's 0, 0, the absolute one at the positioned root's 10, 10.
#[test]
fn a_transformed_box_contains_its_fixed_and_absolute_descendants() {
    use crate::flex::{EdgeLengths, Position};
    for (transformed, fixed, expected) in [
        (true, true, (20.0, 30.0)),
        (true, false, (30.0, 40.0)),
        (false, true, (0.0, 0.0)),
        (false, false, (10.0, 10.0)),
    ] {
        let (mut document, _) = document();
        let mut root = sized(200.0, 200.0);
        root.layout.display = Display::Block;
        root.layout.position = Position::Relative;
        let mut boxed = sized(100.0, 100.0);
        boxed.layout.display = Display::Block;
        boxed.layout.position = Position::Static;
        boxed.layout.margin.left = Length::Points(20.0);
        boxed.layout.margin.top = Length::Points(30.0);
        boxed.layout.padding = EdgeLengths::all(Length::Points(10.0));
        if transformed {
            boxed.transform = Some(crate::retained::Transform::IDENTITY);
        }
        let mut child = sized(20.0, 20.0);
        child.layout.display = Display::Block;
        child.layout.position = if fixed { Position::Fixed } else { Position::Absolute };
        child.layout.inset.left = Length::Points(10.0);
        child.layout.inset.top = Length::Points(10.0);
        if fixed {
            (child.layout.inset.left, child.layout.inset.top) = (Length::ZERO, Length::ZERO);
        }
        let ids = apply(&mut document, &[insert(None, root), insert(Some(0), boxed), insert(Some(1), child)], "");
        let snapshot = document.snapshot();
        let rect = snapshot.rects.iter().find(|rect| rect.id == ids[2]).unwrap();
        assert_eq!((rect.x, rect.y), expected, "transformed {transformed}, fixed {fixed}");
    }
}

/// A box says it holds its absolute descendants, or its fixed ones too, for a reason only the compiler knows (a filter,
/// `will-change`, containment: `contain::HOLDS_*`, document ABI 52): the boxes of
/// `a_transformed_box_contains_its_fixed_and_absolute_descendants`.
#[test]
fn a_box_that_holds_them_contains_its_fixed_and_absolute_descendants() {
    use crate::flex::{EdgeLengths, Position, contain};
    let both = contain::HOLDS_ABSOLUTES | contain::HOLDS_FIXED;
    for (holds, fixed, expected) in [
        (both, true, (20.0, 30.0)),
        (both, false, (30.0, 40.0)),
        (contain::HOLDS_ABSOLUTES, true, (0.0, 0.0)),
        (contain::HOLDS_ABSOLUTES, false, (30.0, 40.0)),
        (0, true, (0.0, 0.0)),
        (0, false, (10.0, 10.0)),
    ] {
        let (mut document, _) = document();
        let mut root = sized(200.0, 200.0);
        (root.layout.display, root.layout.position) = (Display::Block, Position::Relative);
        let mut boxed = sized(100.0, 100.0);
        (boxed.layout.display, boxed.layout.position) = (Display::Block, Position::Static);
        (boxed.layout.margin.left, boxed.layout.margin.top) = (Length::Points(20.0), Length::Points(30.0));
        boxed.layout.padding = EdgeLengths::all(Length::Points(10.0));
        boxed.layout.contain = holds;
        // (Below a box that holds nothing.)
        let mut between = sized(50.0, 50.0);
        (between.layout.display, between.layout.position) = (Display::Block, Position::Static);
        let mut child = sized(20.0, 20.0);
        child.layout.display = Display::Block;
        child.layout.position = if fixed { Position::Fixed } else { Position::Absolute };
        let inset = Length::Points(if fixed { 0.0 } else { 10.0 });
        (child.layout.inset.left, child.layout.inset.top) = (inset, inset);
        let ids = apply(
            &mut document,
            &[insert(None, root), insert(Some(0), boxed), insert(Some(1), between), insert(Some(2), child)],
            "",
        );
        let snapshot = document.snapshot();
        let rect = snapshot.rects.iter().find(|rect| rect.id == ids[3]).unwrap();
        assert_eq!((rect.x, rect.y), expected, "holds {holds:#x}, fixed {fixed}");
    }
}

/// Layout containment gives a box no baseline (CSS Containment 2 §3.1): beside an empty box 30 high on a flex line
/// aligned to the baselines, a line of text 18 high, its baseline 13 down, is 17 down; contained, its bottom is on the
/// line, 12 down.
#[test]
fn a_contained_box_has_no_baseline() {
    use crate::flex::{Position, contain};
    use crate::retained::Strut;
    for (bits, y) in [(0, 17.0), (contain::NO_BASELINE, 12.0)] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(200.0, 100.0);
        (root.layout.display, root.layout.direction, root.layout.align_items) = (Display::Flex, FlexDirection::Row, Align::Baseline);
        let mut tall = sized(20.0, 30.0);
        (tall.layout.display, tall.layout.position) = (Display::Block, Position::Static);
        let mut line = sized(40.0, 0.0);
        (line.layout.display, line.layout.position, line.layout.height) = (Display::Block, Position::Static, Length::Auto);
        line.layout.contain = bits;
        line.strut = Some(Strut { font, style: SET });
        let mut word = text_leaf(Style::default(), font, &mut text, "ab");
        (word.layout.display, word.layout.inline) = (Display::Block, true);
        let ids = apply(&mut document, &[insert(None, root), insert(Some(0), tall), insert(Some(0), line), insert(Some(2), word)], &text);
        assert_eq!(rects_of(&document, &ids)[2].1, y, "{bits:#x}");
    }
}

/// A right-to-left line is reordered by the bidi algorithm: Latin text in it reads left to right and a period after it
/// goes to its left, as Edge 158 lays out `<span>abc</span> <span>def</span>.` in an `rtl` block (`abc` left of
/// `def`, the period left of both); Hebrew words in a left-to-right line read right to left.
#[test]
fn a_line_is_reordered_by_the_bidi_algorithm() {
    use crate::flex::Direction;
    use crate::retained::Strut;
    for (rtl, words, expected) in [
        // In 300, "abc def." is 52 wide (the test font has no period: it takes nothing): right-aligned from 248, the
        // period first (left of "abc", where it would be at the right end without the bidi algorithm).
        (true, ["abc", "def", "."], [248.0, 276.0, 248.0]),
        // "ab", then two Hebrew words in spans side by side (right to left): they swap places. A word that only starts
        // with a Hebrew letter ("אcd") no longer does: its Latin letters are left to right, as Edge orders them
        // character by character.
        (false, ["ab", "אב", "גד"], [0.0, 0.0, 0.0]),
    ] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(300.0, 100.0);
        block.layout.display = Display::Block;
        block.layout.text_direction = if rtl { Direction::Rtl } else { Direction::Ltr };
        block.strut = Some(Strut { font, style: SET });
        let span = || {
            let mut span = sized(0.0, 0.0);
            span.layout.display = Display::Block;
            (span.layout.width, span.layout.height) = (Length::Auto, Length::Auto);
            span.layout.text_direction = if rtl { Direction::Rtl } else { Direction::Ltr };
            inline_level(span)
        };
        let leaf = |text: &mut String, string: &str| inline_level(text_leaf(Style::default(), font, text, string));
        let mut operations = vec![insert(None, block)];
        let mut spans = vec![];
        for (index, word) in words.iter().enumerate() {
            if index == 1 {
                operations.push(insert(Some(0), leaf(&mut text, " ")));
            }
            spans.push(operations.len());
            operations.push(insert(Some(0), span()));
            let parent = operations.len() - 1;
            operations.push(insert(Some(parent), leaf(&mut text, word)));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        let xs: Vec<f64> = spans.iter().map(|&span| rects[span].0).collect();
        if rtl {
            assert_eq!(xs, expected.to_vec(), "rtl");
        } else {
            // The Hebrew words: the second left of the first.
            assert!(xs[2] < xs[1], "ltr: {xs:?}");
        }
    }
}

/// Text set straight in a block (no inline boxes) is painted where the bidi algorithm puts it, and a right-to-left word
/// is painted right to left, its last letter leftmost, a mark kept after its letter (HarfBuzz gives a right-to-left
/// run's glyphs in visual order; Edge 158 draws `<p dir=rtl>abc def</p>` right-aligned, `صحيفة` right to left).
#[test]
fn text_in_a_right_to_left_line_is_painted_in_visual_order() {
    use crate::flex::Direction;
    use crate::retained::Strut;
    // The test font with three Hebrew letters 10, 11 and 12 wide and a mark (dagesh) of no advance.
    let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0)];
    glyphs.extend(('a'..='z').map(|letter| (letter as u32, 8.0)));
    glyphs.extend([(0x5BC, 0.0), (0x5D0, 10.0), (0x5D1, 11.0), (0x5D2, 12.0)]);
    glyphs.sort_unstable_by_key(|&(codepoint, _)| codepoint);
    let metrics = FontMetrics { pixel_size: 16.0, ascent: 12.0, descent: -4.0, line_gap: 2.0, missing_advance: 0.0, x_height: 0.0, cap_height: 0.0 };
    let hebrew = Arc::new(Font::new(metrics, &glyphs).unwrap());
    for (rtl, string, expected) in [
        // "abc def" (52) right-aligned in 300: from 248, Latin left to right.
        (true, "abc def", vec![('a', 248.0), ('b', 256.0), ('c', 264.0), ('d', 276.0), ('e', 284.0), ('f', 292.0)]),
        // A Hebrew word after "xy" (and a space of 4) in a left-to-right line: gimel, bet, then alef with its dagesh.
        (false, "xy אּבג", vec![('x', 0.0), ('y', 8.0), ('ג', 20.0), ('ב', 32.0), ('א', 43.0), ('\u{5BC}', 53.0)]),
        // A word that mixes Hebrew and Latin is cut into its runs (each as wide as it is set alone): only its Hebrew is
        // reversed, "cd" right of it, as Edge orders `abc אבגdef` character by character.
        (false, "ab אבגcd", vec![('a', 0.0), ('b', 8.0), ('ג', 20.0), ('ב', 32.0), ('א', 43.0), ('c', 53.0), ('d', 61.0)]),
    ] {
        let (mut document, _) = document();
        let font = document.add_font(Arc::clone(&hebrew)).unwrap();
        let mut text = String::new();
        let mut block = sized(300.0, 100.0);
        block.layout.display = Display::Block;
        block.layout.text_direction = if rtl { Direction::Rtl } else { Direction::Ltr };
        block.strut = Some(Strut { font, style: SET });
        let leaf = inline_level(text_leaf(Style::default(), font, &mut text, string));
        apply(&mut document, &[insert(None, block), insert(Some(0), leaf)], &text);
        // Where each glyph is, left to right (a mirrored line gives its words right to left).
        let mut glyphs: Vec<(char, f64)> =
            document.display_list().glyphs.iter().map(|glyph| (glyph.character, glyph.x)).collect();
        glyphs.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(glyphs, expected, "rtl {rtl}");
    }
}

/// An inline box's `unicode-bidi` opens for the bidi algorithm what the explicit characters would (document ABI 41):
/// in an `rtl` block, `<bdo dir=rtl>abc</bdo> 123` (`isolate-override`, right to left) puts 123 left of the box, as
/// Edge 158 does in WPT css-overflow `text-overflow-028`; without it, Latin and digits read left to right, "abc" first.
#[test]
fn an_inline_box_s_unicode_bidi_embeds_its_content() {
    use crate::flex::{Direction, Position};
    use crate::retained::Strut;
    use crate::text::UnicodeBidi;
    for (bidi, box_left) in [(UnicodeBidi::IsolateOverride, false), (UnicodeBidi::Normal, true)] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(300.0, 100.0);
        block.layout.display = Display::Block;
        block.layout.text_direction = Direction::Rtl;
        block.strut = Some(Strut { font, style: SET });
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        span.layout.shrink = 1.0;
        span.layout.position = Position::Static;
        span.layout.text_direction = Direction::Rtl;
        span.strut = Some(Strut { font, style: TextStyle { bidi, ..SET } });
        let leaf = |text: &mut String, string: &str| inline_level(text_leaf(Style::default(), font, text, string));
        let ids = apply(
            &mut document,
            &[
                insert(None, block),
                insert(Some(0), span),
                insert(Some(1), leaf(&mut text, "abc")),
                insert(Some(0), leaf(&mut text, " 123")),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].0 < rects[3].0, box_left, "{bidi:?}: {rects:?}");
    }
}

/// An inline box is rebuilt around its own content once a line is reordered, its borders with it (as Chromium; WPT
/// CSS2 `bidi-span-003`): in an `rtl` block, `<span>abc</span><span>de</span>` with 5 px borders on the first span
/// keeps the first span left of the second with both its borders (250 to 284, then 284), with a space between them too
/// (246 to 280, then 284), and around the second when it holds it (250 to 300, the second at 279 against its right
/// border). A period after Latin text goes to its left alone, not with the end edge of the box before it.
#[test]
fn an_inline_box_is_rebuilt_around_its_reordered_content() {
    use crate::flex::Direction;
    use crate::retained::Strut;
    let span = |border: f64| {
        let mut span = sized(0.0, 0.0);
        span.layout.display = Display::Block;
        (span.layout.width, span.layout.height) = (Length::Auto, Length::Auto);
        span.layout.text_direction = Direction::Rtl;
        span.layout.border = edges(border);
        inline_level(span)
    };
    // (space between the spans, the second inside the first) -> the first span's x and width, the second's x.
    for (space, nested, expected) in [
        (false, false, (250.0, 34.0, 284.0)),
        (true, false, (246.0, 34.0, 284.0)),
        (false, true, (250.0, 50.0, 279.0)),
    ] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(300.0, 100.0);
        block.layout.display = Display::Block;
        block.layout.text_direction = Direction::Rtl;
        block.strut = Some(Strut { font, style: SET });
        let leaf = |text: &mut String, string: &str| inline_level(text_leaf(Style::default(), font, text, string));
        let mut operations = vec![insert(None, block), insert(Some(0), span(5.0)), insert(Some(1), leaf(&mut text, "abc"))];
        if space {
            operations.push(insert(Some(0), leaf(&mut text, " ")));
        }
        let second = operations.len();
        operations.push(insert(Some(if nested { 1 } else { 0 }), span(0.0)));
        operations.push(insert(Some(second), leaf(&mut text, "de")));
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[1].0, rects[1].2, rects[second].0), expected, "space {space}, nested {nested}");
    }
    // "ab " + <span>cd</span> + ".": the span keeps its content's extent, the period goes left of the line.
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(300.0, 100.0);
    block.layout.display = Display::Block;
    block.layout.text_direction = Direction::Rtl;
    block.strut = Some(Strut { font, style: SET });
    let leaf = |text: &mut String, string: &str| inline_level(text_leaf(Style::default(), font, text, string));
    let operations = vec![
        insert(None, block),
        insert(Some(0), leaf(&mut text, "ab ")),
        insert(Some(0), span(0.0)),
        insert(Some(2), leaf(&mut text, "cd")),
        insert(Some(0), leaf(&mut text, ".")),
    ];
    let ids = apply(&mut document, &operations, &text);
    let rects = rects_of(&document, &ids);
    // "ab cd" is 36 wide (the test font has no period): from 264, the span at 284, 16 wide.
    assert_eq!((rects[2].0, rects[2].2, rects[4].0), (284.0, 16.0, 264.0));
}

/// An absolute box among a block's lines has its static position on the line the content before it ends: below it
/// when the box is block-level, at its top when it is inline-level (as Chromium; Edge 158 puts a block-level one after
/// "Line 4" of a pre-formatted block at the top of the fifth line, WPT css-overflow `line-clamp-with-abspos-018`):
/// after "ab", with "cd" and "ef" on two more lines, at 18 or 0, not below the three lines.
#[test]
fn an_absolute_box_among_lines_has_its_static_position_on_its_line() {
    use crate::flex::Position;
    use crate::retained::Strut;
    use crate::text::WhiteSpace;
    for (inline, top) in [(false, 18.0), (true, 0.0)] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(1000.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Relative;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let first = inline_level(text_leaf(Style::default(), font, &mut text, "ab"));
        let mut absolute = sized(10.0, 10.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inline = inline;
        let mut after = inline_level(text_leaf(Style::default(), font, &mut text, "\ncd\nef"));
        after.text.as_mut().unwrap().style.white_space = WhiteSpace::Pre;
        let ids = apply(
            &mut document,
            &[insert(None, block), insert(Some(0), first), insert(Some(0), absolute), insert(Some(0), after)],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[0].3, 54.0, "three lines");
        assert_eq!(rects[2].1, top, "inline: {inline}");
    }
}

/// A flexed item keeps its own main size: its ratio transfers no cross limit to it (Edge 158, WPT css-flexbox
/// `image-as-flexitem-size-005`): a 16 x 16 image with `flex: 1` and no automatic minimum in a 40 x 40 row is 40 x 10
/// with `max-height: 10px`, 10 x 10 with `max-width: 10px`.
#[test]
fn a_flexed_item_s_ratio_transfers_no_limit_to_its_main_size() {
    use crate::flex::MeasureMode;
    fn answer(request: MeasureRequest) -> flex::Size {
        let (w, h) = (request.width, request.height);
        let size = match (w.mode == MeasureMode::Exactly, h.mode == MeasureMode::Exactly) {
            (true, true) => (w.size, h.size),
            (true, false) => (w.size, w.size),
            (false, true) => (h.size, h.size),
            _ => (16.0, 16.0),
        };
        flex::Size { width: size.0, height: size.1 }
    }
    struct Host;
    impl Measurer for Host {
        fn measure(&mut self, _node: NodeId, _key: u64, request: MeasureRequest) -> Option<flex::Size> {
            Some(answer(request))
        }
    }
    for ((max_width, max_height), expected) in [
        ((Length::Auto, Length::Points(10.0)), (40.0, 10.0)),
        ((Length::Points(10.0), Length::Auto), (10.0, 10.0)),
    ] {
        let mut document = UiDocument::new().unwrap();
        document.verify_measurer = Some(|_, request| answer(request));
        let mut flexbox = sized(40.0, 40.0);
        flexbox.layout.align_items = Align::FlexStart;
        let mut image = Style { content: Some(1), ..Style::default() };
        image.layout.display = Display::Block;
        image.layout.replaced = true;
        image.layout.aspect_ratio = Some(1.0);
        image.layout.grow = 1.0;
        image.layout.shrink = 1.0;
        image.layout.basis = Length::Percent(0.0);
        image.layout.min_width = Length::Points(0.0);
        image.layout.min_height = Length::Points(0.0);
        (image.layout.max_width, image.layout.max_height) = (max_width, max_height);
        let revision = document.document_revision();
        let ids: Vec<NodeId> = document
            .apply_batch_text(revision, &[insert(None, flexbox), insert(Some(0), image)], "", Some(&mut Host))
            .unwrap().inserted_ids.into_iter().flatten().collect();
        let rect = rects_of(&document, &ids)[1];
        assert_eq!((rect.2, rect.3), expected, "{max_width:?} {max_height:?}");
    }
}

/// A `stretch` width with both inline insets automatic fills from the static position to the containing block's far
/// edge (Edge 158, WPT css-sizing `stretch/stretch-inline-size-001`): in a 60 wide padding box with 5 of padding on
/// each side, a box with margins of 2 and 3 is 50 wide at 7, where zero insets make it 55.
#[test]
fn an_absolute_stretch_width_fills_from_the_static_position() {
    use crate::flex::Position;
    let (mut document, _) = document();
    let mut parent = sized(60.0, 40.0);
    parent.layout.display = Display::Block;
    parent.layout.position = Position::Relative;
    parent.layout.padding.left = Length::Points(5.0);
    parent.layout.padding.right = Length::Points(5.0);
    let mut child = sized(0.0, 20.0);
    child.layout.display = Display::Block;
    child.layout.position = Position::Absolute;
    child.layout.width = Length::Stretch;
    child.layout.margin.left = Length::Points(2.0);
    child.layout.margin.right = Length::Points(3.0);
    let ids = apply(&mut document, &[insert(None, parent), insert(Some(0), child)], "");
    let rect = rects_of(&document, &ids)[1];
    assert_eq!((rect.0, rect.2), (7.0, 50.0));
}

/// Text of white space only makes no flex item, even preserved (CSS Flexbox 1 §4; Edge 158, WPT css-flexbox
/// `whitespace-in-flexitem-001`): a 30 wide box and a tab with `white-space: pre` in a 200 wide row with
/// `space-around` put the box alone at 85.
#[test]
fn white_space_only_text_makes_no_flex_item() {
    use crate::text::WhiteSpace;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut row = sized(200.0, 20.0);
    row.layout.justify_content = flex::JustifyContent::SpaceAround;
    let mut spaces = text_leaf(Style::default(), font, &mut text, " \t ");
    spaces.text.as_mut().unwrap().style.white_space = WhiteSpace::Pre;
    let ids = apply(
        &mut document,
        &[insert(None, row), insert(Some(0), sized(30.0, 10.0)), insert(Some(0), spaces)],
        &text,
    );
    assert_eq!(rects_of(&document, &ids)[1].0, 85.0);
}

/// An absolute box inside an inline box has its static position where the content before it ends (as Chromium; Edge
/// 158, WPT css-position `static-position/htb-ltr-ltr`): after "abc" and a span's "de", an inline-level one is 40 in
/// on their line; a block-level one is at the start of the line below.
#[test]
fn an_absolute_box_in_an_inline_box_has_its_static_position_after_its_line_content() {
    use crate::flex::Position;
    use crate::retained::Strut;
    for (inline, at) in [(true, (40.0, 0.0)), (false, (0.0, 18.0))] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(400.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Relative;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        let mut absolute = sized(10.0, 10.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inline = inline;
        let ids = apply(
            &mut document,
            &[
                insert(None, block),
                insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, "abc"))),
                insert(Some(0), span),
                insert(Some(2), inline_level(text_leaf(Style::default(), font, &mut text, "de"))),
                insert(Some(2), absolute),
                insert(Some(2), inline_level(text_leaf(Style::default(), font, &mut text, "fg"))),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[4].0, rects[4].1), at, "inline: {inline}");
    }
}

/// The space that ends the text before an inline-level absolute box is before its static position when content
/// follows on the line (Edge 158, WPT CSS2 `positioning/abspos-inline-001`: "PASSED" starts where "FAILED" does, a
/// space after "The test has"): after "abc" and "de " the box is 44 in (the space is 4 wide), where a nested span's
/// "fg" starts. When that span opens with padding, the padding comes after the space and the box stays at 44, where
/// the text item before it ends (Chromium `inline/inline_layout_algorithm.cc`,
/// `InlineLayoutAlgorithm::PlaceOutOfFlowObjects`: the out-of-flow item's own inline offset); after "de" with no space
/// it is where "de" ends, 40, whatever the padding after it.
#[test]
fn an_inline_absolute_box_s_static_position_is_after_the_space_before_it() {
    use crate::flex::Position;
    use crate::retained::Strut;
    for (before, padding, x) in [("de ", 0.0, 44.0), ("de ", 6.0, 44.0), ("de", 6.0, 40.0)] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(400.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Relative;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        let mut nested = span;
        nested.layout.padding.left = Length::Points(padding);
        let mut absolute = sized(10.0, 10.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inline = true;
        let ids = apply(
            &mut document,
            &[
                insert(None, block),
                insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, "abc"))),
                insert(Some(0), span),
                insert(Some(2), inline_level(text_leaf(Style::default(), font, &mut text, before))),
                insert(Some(2), absolute),
                insert(Some(2), nested),
                insert(Some(5), inline_level(text_leaf(Style::default(), font, &mut text, "fg"))),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[4].0, x, "{before:?}, padding: {padding}");
    }
}

/// An inline-level absolute child among a block's lines starts where the content before it ends on its line, as
/// Chromium places it: after "ab" in a block with 5 of padding, 21 in from the block's left; a block-level one stays
/// at the content's start.
#[test]
fn an_inline_absolute_child_starts_where_its_line_s_content_before_it_ends() {
    use crate::flex::Position;
    use crate::retained::Strut;
    for (inline, x) in [(true, 21.0), (false, 5.0)] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(400.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Relative;
        block.layout.height = Length::Auto;
        block.layout.padding = EdgeLengths::all(Length::Points(5.0));
        block.strut = Some(Strut { font, style: SET });
        let mut absolute = sized(10.0, 10.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inline = inline;
        let ids = apply(
            &mut document,
            &[
                insert(None, block),
                insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, "ab"))),
                insert(Some(0), absolute),
                insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, "cd"))),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[2].0, x, "inline: {inline}");
    }
}

/// A percentage `vertical-align` refers to the box's own line height, which a box given no font inherits: its
/// parent's (Chromium: `InlineLayoutStateStack::ApplyBaselineShift`, `kLength`; Edge 158, WPT CSS2
/// `vertical-align-boxes-001`, an image at 50% in 60 px lines is 30 up). A 10 x 10 inline-block at 50% in 18 px
/// lines is 9 up: the line grows to 19 above its baseline and 5 below, the box at its top.
#[test]
fn a_percentage_vertical_align_of_a_box_without_a_font_refers_to_its_parent_s_line_height() {
    use crate::flex::VerticalAlign;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(400.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut boxed = sized(10.0, 10.0);
    boxed.layout.display = Display::FlowRoot;
    boxed.layout.vertical_align = VerticalAlign::Percent(50.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, "ab"))),
            insert(Some(0), inline_level(boxed)),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[0].3, rects[2].1), (24.0, 0.0));
}

/// An inline box is bounded by its pieces that are not empty: one on a line where it holds nothing that takes room
/// (a forced break alone) is left out, as Chromium bounds an inline box by its fragments that are not empty (Edge 158,
/// WPT CSS2 `iframe-in-wrapped-span`: `<span><br><iframe></iframe></span>` is the piece on the iframe's line, as wide
/// as the iframe and as high as the span's font). A break then a 20 x 30 inline-block: the span is the 16 high content
/// area on the second line, whose baseline is 30 below the first line's 18; "ab" then a break, its end edge on the
/// next line before "cd": the span is "ab" on the first line.
#[test]
fn an_inline_box_s_empty_pieces_are_left_out_of_its_bounds() {
    use crate::retained::Strut;
    for (leading, expected) in [(true, (0.0, 36.0, 20.0, 16.0)), (false, (0.0, 1.0, 16.0, 16.0))] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(400.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut span = Style::default();
        span.layout.display = Display::Block;
        span.layout.inline = true;
        span.strut = Some(Strut { font, style: SET });
        let mut line_break = inline_level(Style::default());
        line_break.line_break = true;
        let mut boxed = sized(20.0, 30.0);
        boxed.layout.display = Display::FlowRoot;
        let mut operations = vec![insert(None, block), insert(Some(0), span)];
        if leading {
            operations.push(insert(Some(1), line_break));
            operations.push(insert(Some(1), inline_level(boxed)));
        } else {
            operations.push(insert(Some(1), inline_level(text_leaf(Style::default(), font, &mut text, "ab"))));
            operations.push(insert(Some(1), line_break));
            operations.push(insert(Some(0), inline_level(text_leaf(Style::default(), font, &mut text, "cd"))));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1], expected, "leading break: {leading}");
    }
}

/// So does one whose containing block is not its parent but a box further up (Chromium:
/// `InlineLayoutAlgorithm::PlaceOutOfFlowObjects`; Edge 158, WPT CSS2 `vertical-align-baseline-004a`, an absolute
/// image after a 100 wide inline-block in a static block is 100 in): after "ab" in a static block with a left margin
/// of 7 and 5 of padding, 28 in from the positioned box's left; a block-level one below the line, at the content's
/// start, 12 in.
#[test]
fn an_inline_absolute_child_keeps_its_line_s_static_position_in_a_containing_block_further_up() {
    use crate::flex::Position;
    use crate::retained::Strut;
    for (inline, at) in [(true, (28.0, 5.0)), (false, (12.0, 23.0))] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut outer = sized(400.0, 0.0);
        outer.layout.display = Display::Block;
        outer.layout.position = Position::Relative;
        outer.layout.height = Length::Auto;
        let mut block = Style::default();
        block.layout.display = Display::Block;
        block.layout.margin.left = Length::Points(7.0);
        block.layout.padding = EdgeLengths::all(Length::Points(5.0));
        block.strut = Some(Strut { font, style: SET });
        let mut absolute = sized(10.0, 10.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inline = inline;
        let ids = apply(
            &mut document,
            &[
                insert(None, outer),
                insert(Some(0), block),
                insert(Some(1), inline_level(text_leaf(Style::default(), font, &mut text, "ab"))),
                insert(Some(1), absolute),
                insert(Some(1), inline_level(text_leaf(Style::default(), font, &mut text, "cd"))),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[3].0, rects[3].1), at, "inline: {inline}");
    }
}

/// A line height that is a number is a float percent of the font size rounded to 1/64 px, multiplied and divided by
/// 100 in floats, then truncated, as Chromium's `ComputedLineHeightAsFixed` (Edge 158): 1.3 at 20 px is 26 and 1.4 at
/// 15 px 21, where the number times the size in double floored to 25.984375 and 20.984375; 2.5 at 20.8 px is
/// 51.984375 (of 20.796875), where the float product rounded up to 52; 1.15 at 13 px is 14.9375.
#[test]
fn number_line_heights_are_a_float_percent_of_the_font_size_as_chromium() {
    use crate::flex::Position;
    use crate::retained::Strut;
    use crate::text::LineHeight;
    let line = |multiple: f64, font_size: f64| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(300.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        let style = TextStyle { line_height: LineHeight::Number(multiple), font_size, ..SET };
        block.strut = Some(Strut { font, style });
        let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, "ab"));
        leaf.text.as_mut().unwrap().style = style;
        let ids = apply(&mut document, &[insert(None, block), insert(Some(0), leaf)], &text);
        rects_of(&document, &ids)[0].3
    };
    assert_eq!(line(1.3, 20.0), 26.0);
    assert_eq!(line(1.4, 15.0), 21.0);
    assert_eq!(line(2.5, 20.8), 51.984375);
    assert_eq!(line(1.15, 13.0), 14.9375);
    assert_eq!(line(1.2, 16.0), 19.1875);
}

/// A space at the end of the last line goes, even before an inline box's end padding (as Chromium; Edge 158, WPT
/// CSS2 `inline-formatting-context-007`): a span with 100 of end padding holding "ab " at the block's end is 116 wide,
/// not 120.
#[test]
fn a_space_before_an_inline_box_s_end_edges_at_the_run_s_end_goes() {
    use crate::flex::Position;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(400.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.position = Position::Static;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut span = Style::default();
    span.layout.display = Display::Block;
    span.layout.inline = true;
    span.layout.padding.right = Length::Points(100.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, block),
            insert(Some(0), span),
            insert(Some(1), inline_level(text_leaf(Style::default(), font, &mut text, "ab "))),
        ],
        &text,
    );
    assert_eq!(rects_of(&document, &ids)[1].2, 116.0);
}

/// A fixed table layout's columns that all have a width and fall short of the table share the excess among the
/// columns of a fixed width, in proportion to their widths, the percentage ones keeping theirs (CSS Tables 3; Edge
/// 158, WPT css-tables `fixed-layout-excess-width-distribution-001`): 20px, 10px and 10% cells in 300 are 180, 90 and
/// 30 wide.
#[test]
fn a_fixed_table_s_excess_goes_to_its_fixed_width_columns() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        style.layout.table.fixed = true;
        style.layout.width = Length::Points(300.0);
    }
    let row = tables.part(table, Display::TableRow);
    let mut cells = vec![];
    for width in [Length::Points(20.0), Length::Points(10.0), Length::Percent(10.0)] {
        let cell = tables.cell(row, "", 0, 0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
            style.layout.width = width;
        }
        cells.push(cell);
    }
    let (document, ids) = table_rects(&tables);
    let widths: Vec<f64> = cells.iter().map(|&cell| rect_in(&document, &ids, cell).2).collect();
    assert_eq!(widths, [180.0, 90.0, 30.0]);
}

/// A table deals its room among its columns and rows in 64ths as Chromium does: each its share truncated, the last
/// what is left (Edge 158, WPT CSS2 `tables/border-conflict-element-001`): 187 among three empty columns, or rows, is
/// 62.328125, 62.328125 and 62.34375.
#[test]
fn a_table_deals_its_room_to_columns_and_rows_in_64ths() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let table = tables.table(0, 0.0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
        (style.layout.width, style.layout.height) = (Length::Points(187.0), Length::Points(187.0));
    }
    let mut cells = vec![];
    for _ in 0..3 {
        let row = tables.part(table, Display::TableRow);
        for _ in 0..3 {
            cells.push(tables.cell(row, "", 0, 0));
        }
    }
    let (document, ids) = table_rects(&tables);
    let widths: Vec<f64> = cells[..3].iter().map(|&cell| rect_in(&document, &ids, cell).2).collect();
    let heights: Vec<f64> = [cells[0], cells[3], cells[6]].iter().map(|&cell| rect_in(&document, &ids, cell).3).collect();
    assert_eq!(widths, [62.328125, 62.328125, 62.34375]);
    assert_eq!(heights, [62.328125, 62.328125, 62.34375]);
}

/// In a fixed table layout a column's `min-width` is its width when larger, its `max-width` nothing, and a first-row
/// cell's width is within its `min-width` and `max-width`, its minimum alone a width (Edge 158; WPT CSS2
/// `normal-flow/min-width-applies-to-005` to `-007`, `max-width-applies-to-007`): in a 300 wide table, the first of
/// two columns is 96 wide for a column `min-width: 96px`, with `width: 50px` too, for a cell `min-width: 96px` or
/// `width: 288px; max-width: 96px`, and 200 wide for a column `width: 200px; max-width: 96px`; in an automatic layout
/// and width, a lone cell `min-width: 96px` or `width: 288px; max-width: 96px` makes the table 96 wide.
#[test]
fn fixed_table_columns_take_their_minimum_widths_and_cells_their_limits() {
    let column = |width: Length, minimum: Length, maximum: Length| (Some((width, minimum, maximum)), None);
    let cell = |width: Length, minimum: Length, maximum: Length| (None, Some((width, minimum, maximum)));
    let auto = Length::Auto;
    let px = Length::Points;
    for (index, ((col, first), expected)) in [
        (column(auto, px(96.0), auto), 96.0),
        (column(px(50.0), px(96.0), auto), 96.0),
        (column(px(200.0), auto, px(96.0)), 200.0),
        (cell(auto, px(96.0), auto), 96.0),
        (cell(px(288.0), auto, px(96.0)), 96.0),
    ]
    .into_iter()
    .enumerate()
    {
        let (_, font) = document();
        let mut tables = Tables::new(font, 400.0);
        let table = tables.table(0, 0.0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.table.fixed = true;
            style.layout.width = Length::Points(300.0);
        }
        if let Some((width, minimum, maximum)) = col {
            let part = tables.part(table, Display::TableColumn);
            if let Mutation::Insert { style, .. } = &mut tables.operations[part] {
                (style.layout.width, style.layout.min_width, style.layout.max_width) = (width, minimum, maximum);
            }
        }
        let row = tables.part(table, Display::TableRow);
        let constrained = tables.cell(row, "", 0, 0);
        tables.cell(row, "", 0, 0);
        if let Some((width, minimum, maximum)) = first
            && let Mutation::Insert { style, .. } = &mut tables.operations[constrained]
        {
            (style.layout.width, style.layout.min_width, style.layout.max_width) = (width, minimum, maximum);
        }
        let (document, ids) = table_rects(&tables);
        assert_eq!(rect_in(&document, &ids, constrained).2, expected, "case {index}");
    }
    for (index, (width, minimum, maximum)) in
        [(Length::Auto, Length::Points(96.0), Length::Auto), (Length::Points(288.0), Length::Auto, Length::Points(96.0))]
            .into_iter()
            .enumerate()
    {
        let (_, font) = document();
        let mut tables = Tables::new(font, 400.0);
        let table = tables.table(0, 0.0);
        let row = tables.part(table, Display::TableRow);
        let cell = tables.cell(row, "", 0, 0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
            (style.layout.width, style.layout.min_width, style.layout.max_width) = (width, minimum, maximum);
        }
        let (document, ids) = table_rects(&tables);
        assert_eq!(rect_in(&document, &ids, table).2, 96.0, "automatic case {index}");
    }
}

/// A grid's rows are sized with its columns' areas as `justify-content` spreads them (Edge 158, WPT css-grid
/// `grid-content-distribution-must-account-for-track-sizing-001`): an item spanning two 50 wide columns that
/// `space-between` spreads across 200 holds two 96 wide words on one line, not two.
#[test]
fn grid_rows_see_the_columns_as_justify_content_spreads_them() {
    use crate::flex::GridLine;
    use crate::retained::{Strut, grid_part};
    let (mut document, font) = document();
    let mut text = String::new();
    let mut grid = grid_container(&mut text, 200.0, (0.0, 0.0), &[(grid_part::TEMPLATE_COLUMNS, "50px 50px")]);
    grid.layout.justify_content = flex::JustifyContent::SpaceBetween;
    let line = |number: i32| GridLine::Line { number, named: false };
    let mut item = grid_item(0.0, (line(1), line(-1)), (GridLine::Auto, GridLine::Auto));
    item.layout.height = Length::Auto;
    item.layout.display = Display::Block;
    item.strut = Some(Strut { font, style: SET });
    let words = inline_level(text_leaf(Style::default(), font, &mut text, "aaaaaaaaaaaa aaaaaaaaaaaa"));
    let ids = apply(&mut document, &[insert(None, grid), insert(Some(0), item), insert(Some(1), words)], &text);
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].2, rects[1].3), (200.0, 18.0));
}

/// A wrapping row of automatic width in no room is as wide as its items' widest min-content contribution, their flex
/// bases aside (Edge 158, WPT css-flexbox `intrinsic-size/row-wrap-001`): a float of items `flex: 1 1 200px` and
/// `flex: 1 1 400px`, both `width: 50px` (the first around a 100 wide block), is 50 wide; items `flex: 1 0 50px;
/// width: 200px` and `flex: 2 0 150px; width: 50px; margin-left: 300px` make it 350.
#[test]
fn a_wrapping_row_in_no_room_is_its_widest_min_content_contribution() {
    use crate::flex::{Float, FlexWrap};
    let cases: [([(f64, f64, f64, f64, f64); 2], f64); 2] = [
        ([(200.0, 50.0, 1.0, 1.0, 0.0), (400.0, 50.0, 1.0, 1.0, 0.0)], 50.0),
        ([(50.0, 200.0, 1.0, 0.0, 0.0), (150.0, 50.0, 2.0, 0.0, 300.0)], 350.0),
    ];
    for (items, expected) in cases {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut zero = sized(0.0, 100.0);
        zero.layout.display = Display::Block;
        let mut flex = sized(0.0, 100.0);
        flex.layout.display = Display::Flex;
        flex.layout.width = Length::Auto;
        flex.layout.wrap = FlexWrap::Wrap;
        flex.layout.float = Float::Left;
        flex.layout.align_items = Align::Stretch;
        let mut operations = vec![insert(None, root), insert(Some(0), zero), insert(Some(1), flex)];
        for (basis, width, grow, shrink, margin) in items {
            let mut item = sized(width, 0.0);
            item.layout.display = Display::Block;
            item.layout.height = Length::Auto;
            (item.layout.grow, item.layout.shrink) = (grow, shrink);
            item.layout.basis = Length::Points(basis);
            item.layout.margin.left = Length::Points(margin);
            operations.push(insert(Some(2), item));
            let mut inner = sized(100.0, 0.0);
            inner.layout.display = Display::Block;
            let item = operations.len() - 1;
            operations.push(insert(Some(item), inner));
        }
        let ids = apply(&mut document, &operations, "");
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[2].2, expected, "{items:?}");
    }
}

/// A `pre` space offers no break: a line that starts with one keeps what follows it, overflowing (CSS Text 3 §5.1;
/// Edge 158, WPT css-overflow `text-overflow-014`): in a 20 wide block, a space then a span of "abcdefgh" (64) is one
/// line, the span after the space (4); with `pre-wrap` the span goes on a second line.
#[test]
fn a_pre_space_at_a_line_s_start_keeps_what_follows_it() {
    use crate::flex::Position;
    use crate::retained::Strut;
    use crate::text::WhiteSpace;
    for (white_space, height, at) in [(WhiteSpace::Pre, 18.0, (4.0, 1.0)), (WhiteSpace::PreWrap, 36.0, (0.0, 19.0))] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(20.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut space = inline_level(text_leaf(Style::default(), font, &mut text, " "));
        space.text.as_mut().unwrap().style.white_space = white_space;
        let mut span = inline_level(Style::default());
        span.layout.display = Display::Block;
        let mut word = inline_level(text_leaf(Style::default(), font, &mut text, "abcdefgh"));
        word.text.as_mut().unwrap().style.white_space = white_space;
        let ids = apply(
            &mut document,
            &[insert(None, block), insert(Some(0), space), insert(Some(0), span), insert(Some(2), word)],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[0].3, height, "{white_space:?}");
        assert_eq!((rects[2].0, rects[2].1), at, "{white_space:?}");
    }
}

/// Outlines go where Chromium paints them (document ABI 43, `PaintLayerPainter`): a flex item (painted atomically)
/// right after its own content; the other in-flow boxes' after all the stacking context's in-flow content, in tree
/// order, each inside its ancestors' clips but not its own; then the context's own; then the positioned boxes, each
/// with its own after its content. An outline is paint only: patching it with the background lays nothing out.
#[test]
fn outlines_are_painted_where_chromium_paints_them() {
    use crate::flex::{Overflow, Position};
    let (mut document, _) = document();
    let block = |width: f64, height: f64, outline: bool| {
        let mut style = sized(width, height);
        style.layout.display = Display::Block;
        style.layout.position = Position::Static;
        style.rgba = 0x0000_ffff;
        style.outline = outline;
        style
    };
    let mut root = block(400.0, 400.0, true);
    root.layout.position = Position::Relative;
    let mut clipping = block(100.0, 50.0, true);
    clipping.layout.overflow = Overflow::Clip;
    let mut flex = block(100.0, 50.0, false);
    flex.layout.display = Display::Flex;
    let mut positioned = block(30.0, 30.0, true);
    positioned.layout.position = Position::Relative;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), clipping),
            insert(Some(1), block(200.0, 20.0, true)),
            insert(Some(0), block(100.0, 50.0, false)),
            insert(Some(0), flex),
            insert(Some(4), block(20.0, 20.0, true)),
            insert(Some(0), positioned),
        ],
        "",
    );
    let order = |document: &UiDocument| -> Vec<(&'static str, usize)> {
        let at = |node: NodeId| ids.iter().position(|&id| id == node).unwrap();
        document
            .display_list()
            .commands
            .iter()
            .map(|command| match *command {
                PaintCommand::Fill { node, .. } => ("fill", at(node)),
                PaintCommand::PushClip { node, .. } => ("clip", at(node)),
                PaintCommand::PopClip { node } => ("unclip", at(node)),
                PaintCommand::Outline { node, .. } => ("outline", at(node)),
                ref other => panic!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(
        order(&document),
        [
            ("fill", 0),
            ("fill", 1),
            ("clip", 1),
            ("fill", 2),
            ("unclip", 1),
            ("fill", 3),
            ("fill", 4),
            ("fill", 5),
            ("outline", 5),
            ("outline", 1),
            ("clip", 1),
            ("outline", 2),
            ("unclip", 1),
            ("outline", 0),
            ("fill", 6),
            ("outline", 6),
        ]
    );
    // The outline is the border box, where the box is drawn.
    let rect = document.display_list().commands.iter().find_map(|command| match *command {
        PaintCommand::Outline { node, rect } if node == ids[2] => Some(rect),
        _ => None,
    });
    assert_eq!(rect.map(|r| (r.x, r.y, r.width, r.height)), Some((0.0, 0.0, 200.0, 20.0)));

    // Paint only: an outline given to the second block comes after the first's, layout not run.
    let invocations = document.layout_invocations;
    let outlined = Style {
        rgba: 0x0000_ffff,
        outline: true,
        ..Style::default()
    };
    apply(&mut document, &[patch(ids[3], fields::RGBA, outlined)], "");
    assert_eq!(document.layout_invocations, invocations);
    let after: Vec<_> = order(&document).into_iter().filter(|(kind, _)| *kind == "outline").collect();
    assert_eq!(after, [("outline", 5), ("outline", 1), ("outline", 2), ("outline", 3), ("outline", 0), ("outline", 6)]);

    // Without any outline left, no command and no walk.
    let plain = Style {
        rgba: 0x0000_ffff,
        ..Style::default()
    };
    let operations: Vec<_> = [0, 1, 2, 3, 5, 6].iter().map(|&index| patch(ids[index], fields::RGBA, plain)).collect();
    apply(&mut document, &operations, "");
    assert!(order(&document).iter().all(|(kind, _)| *kind != "outline"));
}

/// The deepest tree, every box static and outlined, paints one outline per painted box, on a stack no deeper than the
/// layout's (the outline walks recurse as the in-flow walk does).
#[test]
fn the_deepest_outlined_tree_paints_one_outline_per_box() {
    let worker = std::thread::Builder::new()
        .stack_size(if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 })
        .spawn(|| {
            use crate::flex::Position;
            let (mut document, _) = document();
            let mut operations = Vec::new();
            for index in 0..crate::layout::MAX_DEPTH as usize {
                let mut style = sized(10.0, 10.0);
                style.layout.display = Display::Block;
                style.layout.position = if index == 0 { Position::Relative } else { Position::Static };
                style.rgba = 0x0000_ffff;
                style.outline = true;
                operations.push(insert(index.checked_sub(1), style));
            }
            apply(&mut document, &operations, "");
            let list = document.display_list();
            let count = |outline: bool| {
                list.commands
                    .iter()
                    .filter(|command| matches!(command, PaintCommand::Outline { .. }) == outline)
                    .count()
            };
            assert!(count(true) > 1);
            assert_eq!(count(true), count(false));
        })
        .unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

/// A box of `width` by `height`, block-level and static.
fn static_block(width: f64, height: f64) -> Style {
    let mut style = sized(width, height);
    style.layout.display = Display::Block;
    style.layout.position = crate::flex::Position::Static;
    style
}

/// A multi-column container (document ABI 44) lays its children out at the width of a column and shares them out,
/// balanced, as Edge 158 does (probed, `column-count: 3; column-gap: 12px` 300 wide): six blocks 20 high with 10 below
/// each make three columns 92 wide at 0, 104 and 208, two blocks in each, the container 60 high (180 / 3).
#[test]
fn a_multicol_container_balances_its_children() {
    use crate::flex::Multicol;
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    let mut operations = vec![insert(None, root), insert(Some(0), container)];
    for _ in 0..6 {
        let mut child = static_block(0.0, 20.0);
        child.layout.width = Length::Auto;
        child.layout.margin.bottom = Length::Points(10.0);
        operations.push(insert(Some(1), child));
    }
    let ids = apply(&mut document, &operations, "");
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 300.0, 60.0));
    let expected = [(0.0, 0.0), (0.0, 30.0), (104.0, 0.0), (104.0, 30.0), (208.0, 0.0), (208.0, 30.0)];
    for (index, (x, y)) in expected.into_iter().enumerate() {
        assert_eq!(rects[2 + index], (x, y, 92.0, 20.0), "child {index}");
    }
}

/// A multi-column container's intrinsic widths (Blink's `ComputeMinMaxSizes`; Edge 158, probed with floats): two
/// columns of an 80 wide content with a 16 gap are 176 wide; `column-width: 100px` alone is 100 wide however wide the
/// content; three columns of at least 60 around a 90 wide child, 8 apart, are 286 wide, its columns 90 wide.
#[test]
fn a_multicol_container_s_intrinsic_widths_are_blink_s() {
    use crate::flex::{Float, Multicol};
    for (multicol, gap, widths, expected_width, second_x) in [
        (Multicol { count: 2, ..Multicol::default() }, 16.0, (80.0, 30.0), 176.0, 96.0),
        (Multicol { width: 100.0, ..Multicol::default() }, 10.0, (250.0, 30.0), 100.0, 0.0),
        (Multicol { count: 3, width: 60.0, ..Multicol::default() }, 8.0, (20.0, 90.0), 286.0, 98.0),
    ] {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = static_block(0.0, 0.0);
        (container.layout.width, container.layout.height) = (Length::Auto, Length::Auto);
        container.layout.float = Float::Left;
        container.layout.column_gap = Length::Points(gap);
        container.multicol = Some(multicol);
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), container),
                insert(Some(1), static_block(widths.0, 20.0)),
                insert(Some(1), static_block(widths.1, 20.0)),
            ],
            "",
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].2, expected_width, "{multicol:?}");
        assert_eq!(rects[3].0, second_x, "{multicol:?}");
    }
}

/// `column-fill: auto` in a definite height fills one column after the other, more columns overflowing to the right
/// (Edge 158, probed): 300 wide, 100 high, two columns 140 wide 20 apart, nine blocks 25 high are four, four and one,
/// the last at 320. A multi-column container holds its first child's top margin (the root of a formatting context;
/// Edge 158 puts a 15 margin under a 2 border and 4 padding at 21).
#[test]
fn column_fill_auto_fills_columns_in_turn_and_overflows() {
    use crate::flex::{Multicol, multicol_flags};
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 100.0);
    container.layout.column_gap = Length::Points(20.0);
    container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut operations = vec![insert(None, root), insert(Some(0), container)];
    for _ in 0..9 {
        let mut child = static_block(0.0, 25.0);
        child.layout.width = Length::Auto;
        operations.push(insert(Some(1), child));
    }
    let ids = apply(&mut document, &operations, "");
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 300.0, 100.0));
    for index in 0..9 {
        let (column, row) = (index / 4, index % 4);
        assert_eq!(
            rects[2 + index],
            (f64::from(column as u32) * 160.0, f64::from(row as u32) * 25.0, 140.0, 25.0),
            "child {index}"
        );
    }

    // Its first child's top margin stays inside it, under its border and padding; an empty block is cut at the
    // columns' ends (Edge 158, probed 2026-11-25: a 40 high block under a 15 margin in three columns 18.34 high is
    // 3.34 high at 21 in the first, then 18.34 in the next two): its box is the union of its fragments.
    let (mut document, _) = self::document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(312.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.border = edges(2.0);
    container.layout.padding = crate::flex::EdgeLengths::all(Length::Points(4.0));
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    let mut child = static_block(0.0, 40.0);
    child.layout.width = Length::Auto;
    child.layout.margin.top = Length::Points(15.0);
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), container), insert(Some(1), child)], "");
    let rects = rects_of(&document, &ids);
    let height = (55.0f64 / 3.0 * 64.0).ceil() / 64.0;
    assert_eq!(rects[1].3, 12.0 + height);
    assert_eq!(rects[2], (6.0, 6.0, 300.0, height));
}

/// An empty block with a ratio is no replaced element: the columns cut it as any empty block (Edge 158, WPT
/// css-sizing `aspect-ratio/block-aspect-ratio-054`: `aspect-ratio: 1/16; width: 25px` in four columns 25 wide and
/// 100 high, `column-fill: auto`, is four fragments of 25 x 100, their union 100 x 100; it was kept whole, 25 x 400).
#[test]
fn an_empty_block_with_a_ratio_breaks_across_columns() {
    use crate::flex::{Multicol, multicol_flags};
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(100.0, 100.0);
    container.layout.column_gap = Length::Points(0.0);
    container.multicol = Some(Multicol { count: 4, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut child = static_block(25.0, 0.0);
    child.layout.height = Length::Auto;
    child.layout.aspect_ratio = Some(1.0 / 16.0);
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), container), insert(Some(1), child)], "");
    assert_eq!(rects_of(&document, &ids)[2], (0.0, 0.0, 100.0, 100.0));
}

/// Column rules (document ABI 44) come after the container's background, one in the middle of each gap between two
/// columns that hold content, as tall as its content box: three 92 wide columns 12 apart with content in all three
/// give two rules 2 wide centred at 98 and 202 (mirrored in `rtl`); two empty blocks 30 high with 10 below each run
/// into the third column, cut at the columns' ends (Edge 158, probed: 26.67 high columns), two rules too; two blocks
/// of a background (kept whole), 90 and 40 high, in two columns give one; a `none` rule none.
#[test]
fn column_rules_are_painted_between_columns_with_content() {
    use crate::flex::{Direction, Multicol, column_rule};
    for (children, rtl, style, expected) in [
        (6, false, column_rule::DASHED, vec![98.0, 202.0]),
        (6, true, column_rule::SOLID, vec![202.0, 98.0]),
        (2, false, column_rule::SOLID, vec![98.0, 202.0]),
        (3, false, column_rule::SOLID, vec![98.0, 202.0]),
        (4, false, column_rule::SOLID, vec![98.0]),
        (6, false, column_rule::NONE, vec![]),
    ] {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = static_block(300.0, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(12.0);
        container.rgba = 0x0000_ffff;
        if rtl {
            container.layout.text_direction = Direction::Rtl;
        }
        container.multicol = Some(Multicol {
            count: 3,
            rule_width: 2.0,
            rule_rgba: 0xff00_00ff,
            rule_style: style,
            ..Multicol::default()
        });
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        // "Four": two whole blocks with an outline, 90 and 40 high, in two of the three columns (90 high).
        let (count, height) = if children == 4 { (2, 40.0) } else { (children, if children == 2 { 30.0 } else { 20.0 }) };
        for index in 0..count {
            let mut child = static_block(0.0, height);
            child.layout.width = Length::Auto;
            child.layout.margin.bottom = Length::Points(10.0);
            if children == 4 {
                // Outlined, so kept whole (step 2c splits a box with a background).
                child.outline = true;
                child.layout.height = Length::Points(if index == 0 { 90.0 } else { 40.0 });
            }
            operations.push(insert(Some(1), child));
        }
        let ids = apply(&mut document, &operations, "");
        let list = document.display_list();
        let rules: Vec<(f64, f64, f64, f64, u32, u32)> = list
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::ColumnRule { node, rect, rgba, style } if node == ids[1] => {
                    Some((rect.x, rect.y, rect.width, rect.height, rgba, style))
                }
                _ => None,
            })
            .collect();
        let height = rects_of(&document, &ids)[1].3;
        let wanted: Vec<_> = expected.iter().map(|&middle| (middle - 1.0, 0.0, 2.0, height, 0xff00_00ff, style)).collect();
        assert_eq!(rules, wanted, "{children} children, rtl {rtl}, style {style}");
        // After the container's fill, before its children's.
        if let Some(first) = list.commands.iter().position(|command| matches!(command, PaintCommand::ColumnRule { .. })) {
            assert!(matches!(list.commands[first - 1], PaintCommand::Fill { node, .. } if node == ids[1]));
        }
    }
}

/// Column rules follow the columns the layout filled, not where the children's boxes went (audit of 2026-11-25, A1):
/// a child pushed far to the right by its margin or by `position: relative` stays in its column and adds no rule.
/// Before, the rules were counted from the children's boxes, and one child 1e7 px to the right of 65 535 columns of
/// 1/64 px made 640 million of them.
#[test]
fn column_rules_follow_the_columns_layout_filled() {
    use crate::flex::{Multicol, Position, column_rule};
    // (count, container width, gap, children's (margin-left, relative left, height), rules)
    let cases: [(u32, f64, f64, Vec<(f64, f64, f64)>, usize); 6] = [
        // Six blocks in three columns, two in each, one pushed right by its margin and one by its inset: two rules.
        (
            3,
            300.0,
            12.0,
            vec![(1000.0, 0.0, 20.0), (0.0, 0.0, 20.0), (0.0, 500.0, 20.0), (0.0, 0.0, 20.0), (0.0, 0.0, 20.0), (0.0, 0.0, 20.0)],
            2,
        ),
        // One child, far to the right: one column, no rule.
        (2, 300.0, 10.0, vec![(1e6, 0.0, 20.0)], 0),
        (2, 300.0, 10.0, vec![(0.0, 1e6, 20.0)], 0),
        // Two children in two columns, the first far to the right: one rule.
        (2, 300.0, 10.0, vec![(0.0, 1e6, 20.0), (0.0, 0.0, 20.0)], 1),
        // The most columns, 1/64 px wide: three children in three of them, the first 1e7 to the right: two rules.
        (Multicol::MAX_COUNT, 1024.0, 0.0, vec![(1e7, 0.0, 20.0), (0.0, 0.0, 20.0), (0.0, 0.0, 20.0)], 2),
        (Multicol::MAX_COUNT, 1024.0, 0.0, vec![(0.0, 1e8, 20.0)], 0),
    ];
    for (count, width, gap, children, expected) in cases {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = static_block(width, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(gap);
        container.multicol = Some(Multicol {
            count,
            rule_width: 1.0,
            rule_rgba: 0xff,
            rule_style: column_rule::SOLID,
            ..Multicol::default()
        });
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        for &(margin, left, height) in &children {
            let mut child = static_block(0.0, height);
            child.layout.width = Length::Auto;
            // Outlined, so kept whole: the columns would cut an empty block (step 2a), one with a background too (2c).
            child.outline = true;
            child.layout.margin.left = Length::Points(margin);
            if left != 0.0 {
                child.layout.position = Position::Relative;
                child.layout.inset.left = Length::Points(left);
            }
            operations.push(insert(Some(1), child));
        }
        let ids = apply(&mut document, &operations, "");
        let rules = document
            .display_list()
            .commands
            .iter()
            .filter(|command| matches!(command, PaintCommand::ColumnRule { node, .. } if *node == ids[1]))
            .count();
        assert_eq!(rules, expected, "{count} columns {width} wide, children {children:?}");
    }
}

/// The Rust API refuses what the C ABI refuses (audit of 2026-11-25, A3): a count past 65 535, NaN, negative, infinite
/// or past-the-limit widths, an unknown flag or rule style are `InvalidStyle`, in an insert as in a patch, and the
/// batch commits nothing. `FlexTree::set_multicol` refuses them too.
#[test]
fn invalid_multicol_records_are_refused_by_the_rust_api() {
    use crate::flex::{Multicol, column_rule, multicol_flags};
    let good = Multicol { count: 3, rule_width: 1.0, rule_rgba: 0xff, rule_style: column_rule::SOLID, ..Multicol::default() };
    let bad = [
        Multicol { count: Multicol::MAX_COUNT + 1, ..good },
        Multicol { count: 100_000_000, ..good },
        Multicol { width: f64::NAN, ..good },
        Multicol { width: -1.0, ..good },
        Multicol { width: f64::INFINITY, ..good },
        Multicol { width: 1e300, ..good },
        Multicol { rule_width: f64::INFINITY, ..good },
        Multicol { rule_width: f64::NAN, ..good },
        Multicol { rule_width: -0.5, ..good },
        Multicol { rule_width: crate::layout::MAX_COORDINATE * 2.0, ..good },
        Multicol { rule_style: 99, ..good },
        Multicol { flags: multicol_flags::ALL + 1, ..good },
    ];
    let (mut document, _) = document();
    let mut root = sized(300.0, 300.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 0.0);
    container.multicol = Some(good);
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), container)], "");
    let before = document.document_revision();
    for multicol in bad {
        assert!(!multicol.is_valid(), "{multicol:?}");
        let mut style = static_block(300.0, 0.0);
        style.multicol = Some(multicol);
        let inserted = Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style };
        let patched = Mutation::Patch {
            target: NodeRef::Existing(ids[1]),
            fields: StylePatch { fields: 0, semantics: 0, extras: crate::retained::extras::MULTICOL, style },
        };
        for operation in [inserted, patched] {
            let result = document.apply_batch_text(before, &[operation], "", Some(&mut Host));
            assert_eq!(result.err(), Some(RetainedError::InvalidStyle), "{multicol:?}");
            assert_eq!(document.document_revision(), before);
        }
        let mut tree = crate::flex::FlexTree::new(crate::flex::Style::DEFAULT);
        let node = crate::flex::NodeId::ROOT;
        assert!(matches!(tree.set_multicol(node, multicol), Err(crate::flex::FlexError::InvalidStyle(_))));
    }
    // The largest values the limits allow are taken.
    let edge = Multicol {
        count: Multicol::MAX_COUNT,
        width: crate::layout::MAX_COORDINATE,
        flags: multicol_flags::ALL & !multicol_flags::WRAP_WRAP,
        rule_width: crate::layout::MAX_COORDINATE,
        rule_style: column_rule::LAST,
        ..good
    };
    assert!(edge.is_valid());
}

/// Multicol step 2a (CSS Fragmentation 3): blocks are split between columns as Edge 158 splits them (probed on
/// 2026-11-25 with `getClientRects`; a box over several columns is the union of its fragments, Edge's
/// `getBoundingClientRect`). An empty block is cut anywhere; a block is split between its children.
#[test]
fn blocks_are_split_between_columns_as_edge_splits_them() {
    use crate::flex::Multicol;
    let h = |content: f64, columns: f64| (content / columns * 64.0).ceil() / 64.0;
    // (count, gap, children as (height, margin below, children's heights), expected container height, rects)
    #[allow(clippy::type_complexity)]
    let cases: [(u32, f64, Vec<(f64, f64, Vec<f64>)>, f64, Vec<(f64, f64, f64, f64)>); 5] = [
        // An empty block 100 high in two columns: 50 and 50.
        (2, 12.0, vec![(100.0, 0.0, vec![])], 50.0, vec![(0.0, 0.0, 300.0, 50.0)]),
        // A block of three 30 high blocks, then one 30 high, in three columns 40 high: the first whole, the second
        // cut 10 + 20, the third 20 + 10, the last at 10 in the third column.
        (
            3,
            12.0,
            vec![(90.0, 0.0, vec![30.0, 30.0, 30.0]), (30.0, 0.0, vec![])],
            40.0,
            vec![
                (0.0, 0.0, 300.0, 40.0),
                (0.0, 0.0, 92.0, 30.0),
                (0.0, 0.0, 196.0, 40.0),
                (104.0, 0.0, 196.0, 40.0),
                (208.0, 10.0, 92.0, 30.0),
            ],
        ),
        // Two empty blocks 30 high with 10 below each: 80 in three columns, both cut.
        (
            3,
            12.0,
            vec![(30.0, 10.0, vec![]), (30.0, 10.0, vec![])],
            h(80.0, 3.0),
            vec![(0.0, 0.0, 196.0, h(80.0, 3.0)), (104.0, 0.0, 196.0, h(80.0, 3.0))],
        ),
        // One 100 high, then two 10 high: 120 in three columns of 40.
        (
            3,
            12.0,
            vec![(100.0, 0.0, vec![]), (10.0, 0.0, vec![]), (10.0, 0.0, vec![])],
            40.0,
            vec![(0.0, 0.0, 300.0, 40.0), (208.0, 20.0, 92.0, 10.0), (208.0, 30.0, 92.0, 10.0)],
        ),
        // Three 40 high in two columns 10 apart: 60 high, the second cut 20 + 20.
        (
            2,
            10.0,
            vec![(40.0, 0.0, vec![]), (40.0, 0.0, vec![]), (40.0, 0.0, vec![])],
            60.0,
            vec![(0.0, 0.0, 145.0, 40.0), (0.0, 0.0, 300.0, 60.0), (155.0, 20.0, 145.0, 40.0)],
        ),
    ];
    for (count, gap, children, height, expected) in cases {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = static_block(300.0, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(gap);
        container.multicol = Some(Multicol { count, ..Multicol::default() });
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        for (own, below, inner) in &children {
            let mut child = static_block(0.0, *own);
            child.layout.width = Length::Auto;
            child.layout.margin.bottom = Length::Points(*below);
            if !inner.is_empty() {
                child.layout.height = Length::Auto;
            }
            let at = operations.len();
            operations.push(insert(Some(1), child));
            for &grand in inner {
                let mut grandchild = static_block(0.0, grand);
                grandchild.layout.width = Length::Auto;
                operations.push(insert(Some(at), grandchild));
            }
        }
        let ids = apply(&mut document, &operations, "");
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1], (0.0, 0.0, 300.0, height), "{children:?}");
        assert_eq!(rects[2..], expected[..], "{children:?}");
    }
}

/// The columns keep whole a box with an outline (drawn once, not in each fragment; steps 2a and 2c) and lay out again
/// when it gains or loses one: a block of three 30 high blocks, then one 30 high, in three columns is split while
/// transparent (40 high), split with a background (drawn in each of its three fragments, step 2c), whole with an
/// outline (90 high), split again without.
#[test]
fn an_outlined_block_stays_whole_and_its_outline_lays_columns_out_again() {
    use crate::flex::Multicol;
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    let mut outer = static_block(0.0, 0.0);
    (outer.layout.width, outer.layout.height) = (Length::Auto, Length::Auto);
    let mut operations = vec![insert(None, root), insert(Some(0), container), insert(Some(1), outer)];
    for _ in 0..3 {
        let mut inner = static_block(0.0, 30.0);
        inner.layout.width = Length::Auto;
        operations.push(insert(Some(2), inner));
    }
    let mut last = static_block(0.0, 30.0);
    last.layout.width = Length::Auto;
    operations.push(insert(Some(1), last));
    let ids = apply(&mut document, &operations, "");
    assert_eq!(rects_of(&document, &ids)[1].3, 40.0);
    // The background and the outline go under one mask.
    let style = |rgba: u32, outline: bool| Style { rgba, outline, ..Style::default() };
    for (rgba, outline, height, outer_rect) in [
        (0x3366_99ff, false, 40.0, (0.0, 0.0, 300.0, 40.0)),
        (0x0000_0000, true, 90.0, (0.0, 0.0, 92.0, 90.0)),
        (0x0000_0000, false, 40.0, (0.0, 0.0, 300.0, 40.0)),
        (0x3366_99ff, true, 90.0, (0.0, 0.0, 92.0, 90.0)),
    ] {
        apply(&mut document, &[patch(ids[2], fields::RGBA, style(rgba, outline))], "");
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].3, height, "{rgba:#x} {outline}");
        assert_eq!(rects[2], outer_rect, "{rgba:#x} {outline}");
        let fills: Vec<(f64, f64, f64, f64)> = document
            .display_list()
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Fill { node, rect, .. } if node == ids[2] => Some((rect.x, rect.y, rect.width, rect.height)),
                _ => None,
            })
            .collect();
        let expected: &[(f64, f64, f64, f64)] = match (rgba != 0, outline) {
            (false, _) => &[],
            (true, false) => &[(0.0, 0.0, 92.0, 40.0), (104.0, 0.0, 92.0, 40.0), (208.0, 0.0, 92.0, 10.0)],
            (true, true) => &[(0.0, 0.0, 92.0, 90.0)],
        };
        assert_eq!(fills, expected, "{rgba:#x} {outline}");
    }
}

/// Paragraphs of 20 px lines for the multicol line tests: each word `aaaaaaaaaa` (80 wide in the test font) alone on
/// its line in a column 92 or 144 wide.
fn column_paragraph(font: u32, text: &mut String, lines: usize) -> (Style, Style) {
    use crate::retained::Strut;
    let style = TextStyle { line_height: crate::text::LineHeight::Number(1.25), ..SET };
    let mut block = static_block(0.0, 0.0);
    (block.layout.width, block.layout.height) = (Length::Auto, Length::Auto);
    block.strut = Some(Strut { font, style });
    let words = vec!["aaaaaaaaaa"; lines].join(" ");
    let mut leaf = text_leaf(Style::default(), font, text, &words);
    if let Some(leaf_text) = leaf.text.as_mut() {
        leaf_text.style = style;
    }
    leaf.layout.display = Display::Block;
    leaf.layout.inline = true;
    leaf.layout.shrink = 1.0;
    (block, leaf)
}

/// The tops and lefts of the lines the display list draws for `node`, in order.
fn drawn_lines(document: &UiDocument, node: NodeId) -> Vec<(f64, f64)> {
    document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Text { node: of, line, .. } if of == node => Some((line.x, line.y)),
            _ => None,
        })
        .collect()
}

/// Multicol step 2b: blocks whose content is a run of text are split between their lines as Edge 158 splits them
/// (probed 2026-11-25 with 20 px line boxes, `orphans` and `widows` 2): seven lines in three columns are 3 + 2 + 2
/// (not 3 + 3 + 1), 60 high; four blocks of three lines in three columns are 100 high, the second block's last line
/// alone at the top of the second column (2 + 1: three lines cannot give two to each side, the break goes where they
/// overflow); a 20 high block then four lines in two columns are 60 high, two lines in each (50 would leave one in the
/// first). Each split block is the union of its fragments; its lines are drawn in their columns.
#[test]
fn lines_are_split_between_columns_as_edge_splits_them() {
    use crate::flex::Multicol;
    // (count, paragraphs' line counts (0: an empty block 20 high), container height, each paragraph's lines (x, y))
    #[allow(clippy::type_complexity)]
    let cases: [(u32, Vec<usize>, f64, Vec<Vec<(f64, f64)>>); 3] = [
        (
            3,
            vec![7],
            60.0,
            vec![vec![(0.0, 0.0), (0.0, 20.0), (0.0, 40.0), (104.0, 0.0), (104.0, 20.0), (208.0, 0.0), (208.0, 20.0)]],
        ),
        (
            3,
            vec![3, 3, 3, 3],
            100.0,
            vec![
                vec![(0.0, 0.0), (0.0, 20.0), (0.0, 40.0)],
                vec![(0.0, 60.0), (0.0, 80.0), (104.0, 0.0)],
                vec![(104.0, 20.0), (104.0, 40.0), (104.0, 60.0)],
                vec![(208.0, 0.0), (208.0, 20.0), (208.0, 40.0)],
            ],
        ),
        (2, vec![0, 4], 60.0, vec![vec![], vec![(0.0, 20.0), (0.0, 40.0), (156.0, 0.0), (156.0, 20.0)]]),
    ];
    for (count, paragraphs, height, expected) in cases {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = static_block(300.0, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(12.0);
        container.multicol = Some(Multicol { count, ..Multicol::default() });
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        let mut leaves = Vec::new();
        for &lines in &paragraphs {
            if lines == 0 {
                let mut empty = static_block(0.0, 20.0);
                empty.layout.width = Length::Auto;
                operations.push(insert(Some(1), empty));
                leaves.push(None);
                continue;
            }
            let (block, leaf) = column_paragraph(font, &mut text, lines);
            let at = operations.len();
            operations.push(insert(Some(1), block));
            leaves.push(Some(operations.len()));
            operations.push(insert(Some(at), leaf));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].3, height, "{paragraphs:?}");
        // Each paragraph's box: Edge's `getBoundingClientRect`, the union of its fragments.
        let boxes: Vec<(f64, f64, f64, f64)> =
            leaves.iter().flatten().map(|&leaf| rects[leaf - 1]).collect();
        let unions: &[(f64, f64, f64, f64)] = match paragraphs.len() {
            1 => &[(0.0, 0.0, 300.0, 60.0)],
            4 => &[(0.0, 0.0, 92.0, 60.0), (0.0, 0.0, 196.0, 100.0), (104.0, 20.0, 92.0, 60.0), (208.0, 0.0, 92.0, 60.0)],
            _ => &[(0.0, 0.0, 300.0, 60.0)],
        };
        assert_eq!(boxes, unions, "{paragraphs:?}");
        for (index, leaf) in leaves.iter().enumerate() {
            if let Some(leaf) = *leaf {
                assert_eq!(drawn_lines(&document, ids[leaf]), expected[index], "{paragraphs:?} paragraph {index}");
            }
        }
    }
}

/// Blink 158 breaks lines that hold atomic inlines between columns as any (WPT css-break `grid/grid-item-fragmentation-010`,
/// `flexbox/single-line-column-flex-fragmentation-007`): four inline-blocks 80 wide, one a line in columns 144 wide,
/// are two lines in each of two columns, the last two moved with their lines to the second column, as far down in it
/// as the first two are in the first.
#[test]
fn atomic_inlines_move_with_their_lines_between_columns() {
    use crate::flex::Position;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let (block, _) = column_paragraph(font, &mut text, 1);
    let mut inline_block = sized(80.0, 20.0);
    inline_block.layout.display = Display::FlowRoot;
    inline_block.layout.inline = true;
    inline_block.layout.position = Position::Static;
    let mut operations = vec![insert(None, root), insert(Some(0), columns_of_count(2)), insert(Some(1), block)];
    operations.extend((0..4).map(|_| insert(Some(2), inline_block.clone())));
    let ids = apply(&mut document, &operations, &text);
    let rects = rects_of(&document, &ids);
    let (first, second) = (rects[3], rects[4]);
    assert!(second.1 > first.1, "one a line: {rects:?}");
    assert_eq!((rects[2].0, rects[2].1, rects[2].2), (0.0, 0.0, 300.0), "the block in both columns");
    assert_eq!(rects[5], (first.0 + 156.0, first.1, 80.0, 20.0), "the third at the second column's top");
    assert_eq!(rects[6], (second.0 + 156.0, second.1, 80.0, 20.0), "the fourth below it");
}

/// A `<br>`'s box is its block's first fragment's origin plus where it is in its own fragment, as Chromium gives a text's
/// box (Edge 158, WPT css-break `widows-001`, `break-inside-avoid-trailing-empty-block-002`): four lines of a block
/// below a block 10 high, two in each of two columns, the third line's break is where the first line's is (10 down in
/// the first column), not 156 right of it at the second column's top; in a container's own lines, the third line's
/// break is at the first column's left, its text in the second column.
#[test]
fn a_line_break_s_box_is_placed_from_its_block_s_first_fragment() {
    use crate::retained::Strut;
    let style = TextStyle { line_height: crate::text::LineHeight::Number(1.25), ..SET };
    for own_lines in [false, true] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = columns_of_count(2);
        let mut block = static_block(0.0, 0.0);
        (block.layout.width, block.layout.height) = (Length::Auto, Length::Auto);
        let mut operations = vec![insert(None, root)];
        if own_lines {
            container.strut = Some(Strut { font, style });
            operations.push(insert(Some(0), container));
        } else {
            block.strut = Some(Strut { font, style });
            operations.extend([insert(Some(0), container), insert(Some(1), column_block(Some(10.0))), insert(Some(1), block)]);
        }
        let parent = operations.len() - 1;
        let first = operations.len();
        for word in ["aa", "bb", "aa", "bb"] {
            let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, word));
            leaf.layout.display = Display::Block;
            if let Some(leaf_text) = leaf.text.as_mut() {
                leaf_text.style = style;
            }
            let mut line_break = inline_level(Style::default());
            line_break.layout.display = Display::Block;
            line_break.strut = Some(Strut { font, style });
            line_break.line_break = true;
            operations.extend([insert(Some(parent), leaf), insert(Some(parent), line_break)]);
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        let (break_1, break_3) = (rects[first + 1], rects[first + 5]);
        assert!(rects[first + 2].1 > break_1.1, "{own_lines}: one word a line: {rects:?}");
        assert_eq!(break_3, break_1, "{own_lines}: {rects:?}");
        if own_lines {
            assert_eq!((rects[first + 4].0, rects[first + 4].1), (rects[first].0 + 156.0, rects[first].1), "{rects:?}");
        } else {
            // (Below the block 10 high: not where the second column's top would put it.)
            assert!(break_1.1 >= 10.0, "{rects:?}");
        }
    }
}

/// A box of a definite height ends where its block size runs out, each fragment but its last taking the rest of its
/// column, not where its content takes it (Blink 158, WPT css-break `flexbox/single-line-column-flex-fragmentation-008`):
/// in two columns 100 high, a box 100 high around a scroll container 50 high and one 100 high, which goes on to the
/// second column, is in the first column only; its height automatic, it grows with its content, 100 down the second.
/// A fragment goes as far as a child overflowing its column.
#[test]
fn a_box_of_a_definite_height_ends_where_its_block_size_runs_out() {
    use crate::flex::{Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(100.0, 100.0);
    container.layout.column_gap = Length::Points(0.0);
    container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let scroller = |height: f64| {
        let mut block = static_block(50.0, height);
        block.layout.overflow = Overflow::Hidden;
        block
    };
    for (height, expected) in [(Some(100.0), (0.0, 0.0, 50.0, 100.0)), (None, (0.0, 0.0, 100.0, 100.0))] {
        let (mut page, _) = document();
        let operations = [
            insert(None, root.clone()),
            insert(Some(0), container.clone()),
            insert(Some(1), column_block(height)),
            insert(Some(2), scroller(50.0)),
            insert(Some(2), scroller(100.0)),
        ];
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        assert_eq!(rects[2], expected, "{height:?}: {rects:?}");
        assert_eq!(rects[4], (50.0, 0.0, 50.0, 100.0), "{height:?}: {rects:?}");
    }
    // A child 300 high overflowing columns 60 high: the box takes its whole height in the first (WPT css-break
    // `monolithic-overflow-005`).
    let mut low = container.clone();
    low.layout.height = Length::Points(60.0);
    let (mut page, _) = document();
    let operations = [
        insert(None, root),
        insert(Some(0), low),
        insert(Some(1), column_block(Some(100.0))),
        insert(Some(2), scroller(300.0)),
        insert(Some(2), scroller(100.0)),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[2..], [(0.0, 0.0, 50.0, 100.0), (0.0, 0.0, 50.0, 300.0), (50.0, 0.0, 50.0, 100.0)], "{rects:?}");
    // Its first fragment at least as high as its block-start border (WPT css-break `fieldset-003`): 10 high between
    // borders 60 high in three columns 40 high, it ends 30 down the third, the first fragment 60 high.
    let mut three = container.clone();
    three.layout.width = Length::Points(150.0);
    three.layout.height = Length::Points(40.0);
    three.multicol = Some(Multicol { count: 3, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut bordered = column_block(Some(10.0));
    (bordered.layout.border.top, bordered.layout.border.bottom) = (60.0, 60.0);
    let mut top = sized(1000.0, 600.0);
    top.layout.display = Display::Block;
    let (mut page, _) = document();
    let operations = [insert(None, top), insert(Some(0), three), insert(Some(1), bordered)];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[2], (0.0, 0.0, 150.0, 60.0), "{rects:?}");
}

/// A block of one line taller than it is broken through its own height as an empty block is (Blink 158; WPT
/// css-multicol `multicol-span-all-children-height-001`): 100 high in two balanced columns, it is in both, 50 high, its
/// line in the first; 10 high, as tall as its line, it stays whole in the first.
#[test]
fn a_block_of_one_line_is_broken_through_its_own_height() {
    use crate::retained::Strut;
    let style = TextStyle { line_height: crate::text::LineHeight::Number(1.25), ..SET };
    for (height, expected) in [(100.0, (0.0, 0.0, 300.0, 50.0)), (10.0, (0.0, 0.0, 144.0, 10.0))] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut block = static_block(0.0, height);
        block.layout.width = Length::Auto;
        block.strut = Some(Strut { font, style });
        let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, "aa"));
        leaf.layout.display = Display::Block;
        if let Some(leaf_text) = leaf.text.as_mut() {
            leaf_text.style = style;
        }
        let operations = [insert(None, root), insert(Some(0), columns_of_count(2)), insert(Some(1), block), insert(Some(2), leaf)];
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[2], expected, "{height}: {rects:?}");
        // (Its line at the first column's top, 2 down for its half-leading.)
        assert_eq!((rects[3].0, rects[3].1), (0.0, 2.0), "{height}: {rects:?}");
    }
}

/// Document ABI 45: each block's own `orphans` and `widows` break its lines between columns as Edge 158 breaks them
/// (probed 2026-11-25, 20 px line boxes in a 300 wide container, a gap of 12). Fewer than `widows` lines left: the
/// break goes before line `max(lines - widows, orphans)` of the column, even when that leaves fewer (`widows: 3`,
/// seven lines in three columns: 3 + 2 + 2, as with 2). A break that violates them makes the balanced columns taller
/// (`orphans: 1000`: all seven lines in one column 140 high; `widows: 1000`: 2 + 5 in columns 100 high), not columns of
/// a definite height filled one after the other.
#[test]
fn orphans_and_widows_break_lines_between_columns_as_edge_does() {
    use crate::flex::{Multicol, multicol_flags};
    let col3 = |column: u32, line: u32| (f64::from(column) * 104.0, f64::from(line) * 20.0);
    let col2 = |column: u32, line: u32| (f64::from(column) * 156.0, f64::from(line) * 20.0);
    let seven_3_2_2 = vec![col3(0, 0), col3(0, 1), col3(0, 2), col3(1, 0), col3(1, 1), col3(2, 0), col3(2, 1)];
    let seven_3_3_1 = vec![col3(0, 0), col3(0, 1), col3(0, 2), col3(1, 0), col3(1, 1), col3(1, 2), col3(2, 0)];
    // (count, paragraphs' line counts (0: an empty block 20 high), orphans, widows, a definite height filled one column
    // after the other, the container's height, each paragraph's lines (x, y))
    #[allow(clippy::type_complexity)]
    let cases: Vec<(u32, Vec<usize>, u16, u16, Option<f64>, f64, Vec<Vec<(f64, f64)>>)> = vec![
        (3, vec![7], 2, 3, None, 60.0, vec![seven_3_2_2]),
        (3, vec![7], 3, 2, None, 60.0, vec![seven_3_3_1.clone()]),
        (3, vec![7], 1, 1, None, 60.0, vec![seven_3_3_1]),
        (
            3,
            vec![3, 3, 3, 3],
            1,
            1,
            None,
            80.0,
            vec![
                vec![col3(0, 0), col3(0, 1), col3(0, 2)],
                vec![col3(0, 3), col3(1, 0), col3(1, 1)],
                vec![col3(1, 2), col3(1, 3), col3(2, 0)],
                vec![col3(2, 1), col3(2, 2), col3(2, 3)],
            ],
        ),
        (2, vec![10], 2, 4, None, 100.0, vec![(0..10).map(|line| col2(line / 5, line % 5)).collect()]),
        (2, vec![0, 4], 3, 2, None, 80.0, vec![vec![col2(0, 1), col2(0, 2), col2(0, 3), col2(1, 0)]]),
        (2, vec![0, 4], 2, 3, None, 60.0, vec![vec![col2(0, 1), col2(0, 2), col2(1, 0), col2(1, 1)]]),
        (
            3,
            vec![7],
            2,
            1000,
            None,
            100.0,
            vec![vec![col3(0, 0), col3(0, 1), col3(1, 0), col3(1, 1), col3(1, 2), col3(1, 3), col3(1, 4)]],
        ),
        (3, vec![7], 1000, 2, None, 140.0, vec![(0..7).map(|line| col3(0, line)).collect()]),
        (
            2,
            vec![7],
            2,
            3,
            Some(100.0),
            100.0,
            vec![vec![col2(0, 0), col2(0, 1), col2(0, 2), col2(0, 3), col2(1, 0), col2(1, 1), col2(1, 2)]],
        ),
        (2, vec![0, 0, 0, 0, 4], 3, 2, Some(100.0), 100.0, vec![(0..4).map(|line| col2(1, line)).collect()]),
        (3, vec![0, 0, 0, 4], 2, 3, Some(100.0), 100.0, vec![vec![col3(0, 3), col3(0, 4), col3(1, 0), col3(1, 1)]]),
    ];
    for (count, paragraphs, orphans, widows, definite, height, expected) in cases {
        let label = format!("{paragraphs:?} in {count}, orphans {orphans}, widows {widows}, {definite:?}");
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = static_block(300.0, 0.0);
        container.layout.height = definite.map_or(Length::Auto, Length::Points);
        container.layout.column_gap = Length::Points(12.0);
        let flags = if definite.is_some() { multicol_flags::FILL_AUTO } else { 0 };
        container.multicol = Some(Multicol { count, flags, ..Multicol::default() });
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        let mut leaves = Vec::new();
        for &lines in &paragraphs {
            if lines == 0 {
                let mut empty = static_block(0.0, 20.0);
                empty.layout.width = Length::Auto;
                operations.push(insert(Some(1), empty));
                continue;
            }
            let (mut block, leaf) = column_paragraph(font, &mut text, lines);
            (block.layout.orphans, block.layout.widows) = (orphans, widows);
            let at = operations.len();
            operations.push(insert(Some(1), block));
            leaves.push(operations.len());
            operations.push(insert(Some(at), leaf));
        }
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].3, height, "{label}");
        let drawn: Vec<Vec<(f64, f64)>> = leaves.iter().map(|&leaf| drawn_lines(&document, ids[leaf])).collect();
        assert_eq!(drawn, expected, "{label}");
    }
    // A patch of the display's members lays the columns out again: `orphans: 1000`, then 2 again, on seven lines.
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    let (mut block, leaf) = column_paragraph(font, &mut text, 7);
    let operations = vec![insert(None, root), insert(Some(0), container), insert(Some(1), block), insert(Some(2), leaf)];
    let ids = apply(&mut document, &operations, &text);
    assert_eq!(rects_of(&document, &ids)[1].3, 60.0);
    for (orphans, height, column) in [(1000, 140.0, 0.0), (2, 60.0, 208.0)] {
        block.layout.orphans = orphans;
        apply(&mut document, &[patch(ids[2], fields::DISPLAY, block)], "");
        assert_eq!(rects_of(&document, &ids)[1].3, height, "orphans {orphans}");
        assert_eq!(drawn_lines(&document, ids[3]).last().map(|line| line.0), Some(column), "orphans {orphans}");
    }
}

/// Step 2b: an inline box over a column break is drawn in each column its lines went to (its fragments move with their
/// lines), and a paragraph holding an atomic inline (an inline-block) is broken between its lines too, the inline-block
/// in the column of its line (Blink 158; WPT css-break `grid/grid-item-fragmentation-010`).
#[test]
fn split_lines_carry_their_inline_boxes_and_atomics_keep_a_block_whole() {
    use crate::flex::Multicol;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    // Seven words, one per line: two, then three in a span with a background, then two.
    let (block, mut leaf) = column_paragraph(font, &mut text, 2);
    let style = leaf.text.unwrap().style;
    let mut span = Style { rgba: 0xff00_00ff, strut: Some(crate::retained::Strut { font, style }), ..Style::default() };
    span.layout.display = Display::Block;
    span.layout.inline = true;
    span.layout.shrink = 1.0;
    let inner = |text: &mut String, words: &str| {
        let mut inner = text_leaf(Style::default(), font, text, words);
        if let Some(inner_text) = inner.text.as_mut() {
            inner_text.style = style;
        }
        inner.layout.display = Display::Block;
        inner.layout.inline = true;
        inner.layout.shrink = 1.0;
        inner
    };
    if let Some(leaf_text) = leaf.text.as_mut() {
        leaf_text.length += 1;
        text.push(' ');
    }
    let middle = inner(&mut text, "aaaaaaaaaa aaaaaaaaaa aaaaaaaaaa ");
    let last = inner(&mut text, "aaaaaaaaaa aaaaaaaaaa");
    let operations = [
        insert(None, root),
        insert(Some(0), container),
        insert(Some(1), block),
        insert(Some(2), leaf),
        insert(Some(2), span),
        insert(Some(4), middle),
        insert(Some(2), last),
    ];
    let ids = apply(&mut document, &operations, &text);
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1].3, 60.0);
    assert_eq!(rects[2], (0.0, 0.0, 300.0, 60.0));
    // The span's three fragments: the third line, at the bottom of the first column, then the first two lines of the
    // second column.
    let fills: Vec<(f64, f64)> = document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Fill { node, rect, .. } if node == ids[4] => Some((rect.x, rect.y)),
            _ => None,
        })
        .collect();
    assert_eq!(fills.len(), 3, "{fills:?}");
    assert_eq!(fills.iter().map(|fill| fill.0).collect::<Vec<_>>(), [0.0, 104.0, 104.0], "{fills:?}");
    assert!((40.0..60.0).contains(&fills[0].1) && (0.0..20.0).contains(&fills[1].1) && (20.0..40.0).contains(&fills[2].1));
    // The lines of all three leaves, in their columns.
    let mut lines = drawn_lines(&document, ids[3]);
    lines.extend(drawn_lines(&document, ids[5]));
    lines.extend(drawn_lines(&document, ids[6]));
    let columns: Vec<f64> = lines.iter().map(|line| line.0).collect();
    assert_eq!(columns, [0.0, 0.0, 0.0, 104.0, 104.0, 208.0, 208.0], "{lines:?}");

    // An inline-block after the words: the paragraph in the three columns, the inline-block in the last, with its line.
    let (mut document, font) = self::document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    let (block, leaf) = column_paragraph(font, &mut text, 6);
    let mut atomic = sized(10.0, 10.0);
    atomic.layout.display = Display::FlowRoot;
    atomic.layout.inline = true;
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), container), insert(Some(1), block), insert(Some(2), leaf), insert(Some(2), atomic)],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[2].2, 300.0, "{:?}", rects[2]);
    let columns: Vec<f64> = drawn_lines(&document, ids[3]).iter().map(|line| line.0).collect();
    assert!(columns.contains(&0.0) && columns.contains(&208.0), "{columns:?}");
    assert!(rects[4].0 >= 208.0, "{:?}", rects[4]);
}

/// A multi-column container whose content is inline-level (text and inline boxes right in it, no block around them)
/// lays it out in a column's width and shares its lines out between its columns, as it does a paragraph's (Blink holds
/// them in an anonymous block): seven lines in three columns are 3 + 2 + 2, 60 high, as
/// `lines_are_split_between_columns_as_edge_splits_them` has a paragraph's. Its inline boxes are where their lines went:
/// one on a line of the first column and two of the second is the union of the two parts. Before, such a container was
/// one column as wide as itself (the corpus's `layout-multicol`: overflow columns of text drawn as one block).
#[test]
fn a_container_s_own_lines_are_shared_out_between_its_columns() {
    use crate::flex::Multicol;
    let build = |spans: bool| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let (block, mut leaf) = column_paragraph(font, &mut text, if spans { 2 } else { 7 });
        let style = leaf.text.unwrap().style;
        let mut container = static_block(300.0, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(12.0);
        container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
        container.strut = block.strut;
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        if spans {
            let mut span = Style { rgba: 0xff00_00ff, strut: block.strut, ..Style::default() };
            span.layout.display = Display::Block;
            span.layout.inline = true;
            span.layout.shrink = 1.0;
            let inner = |text: &mut String, words: &str| {
                let mut inner = text_leaf(Style::default(), font, text, words);
                if let Some(inner_text) = inner.text.as_mut() {
                    inner_text.style = style;
                }
                inner.layout.display = Display::Block;
                inner.layout.inline = true;
                inner.layout.shrink = 1.0;
                inner
            };
            if let Some(leaf_text) = leaf.text.as_mut() {
                leaf_text.length += 1;
                text.push(' ');
            }
            let middle = inner(&mut text, "aaaaaaaaaa aaaaaaaaaa aaaaaaaaaa ");
            let last = inner(&mut text, "aaaaaaaaaa aaaaaaaaaa");
            operations.extend([insert(Some(1), leaf), insert(Some(1), span), insert(Some(3), middle), insert(Some(1), last)]);
        } else {
            operations.push(insert(Some(1), leaf));
        }
        let ids = apply(&mut document, &operations, &text);
        (document, ids)
    };
    let (document, ids) = build(false);
    let rects = rects_of(&document, &ids);

    assert_eq!(rects[1], (0.0, 0.0, 300.0, 60.0));
    assert_eq!(
        drawn_lines(&document, ids[2]),
        [(0.0, 0.0), (0.0, 20.0), (0.0, 40.0), (104.0, 0.0), (104.0, 20.0), (208.0, 0.0), (208.0, 20.0)]
    );
    // The text's box: over the three columns, its content area (16 of a line's 20) in each.
    assert_eq!((rects[2].0, rects[2].1, rects[2].3), (0.0, 2.0, 56.0), "{:?}", rects[2]);
    assert!(rects[2].2 > 208.0 && rects[2].2 <= 300.0, "{:?}", rects[2]);

    let (document, ids) = build(true);
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 300.0, 60.0));
    let mut lines = drawn_lines(&document, ids[2]);
    lines.extend(drawn_lines(&document, ids[4]));
    lines.extend(drawn_lines(&document, ids[5]));
    assert_eq!(
        lines,
        [(0.0, 0.0), (0.0, 20.0), (0.0, 40.0), (104.0, 0.0), (104.0, 20.0), (208.0, 0.0), (208.0, 20.0)]
    );
    // The span: the first column's third line, then the second column's two.
    let fills: Vec<f64> = document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Fill { node, rect, .. } if node == ids[3] => Some(rect.x),
            _ => None,
        })
        .collect();
    assert_eq!(fills, [0.0, 104.0, 104.0]);
    assert_eq!((rects[3].0, rects[3].1, rects[3].3), (0.0, 2.0, 56.0), "{:?}", rects[3]);
    assert!(rects[3].2 > 104.0 && rects[3].2 <= 196.0, "{:?}", rects[3]);
    // The first leaf: the first column's first two lines; the last: the third column's two.
    assert_eq!((rects[2].0, rects[2].1, rects[2].3), (0.0, 2.0, 36.0), "{:?}", rects[2]);
    assert_eq!((rects[5].0, rects[5].1, rects[5].3), (208.0, 2.0, 36.0), "{:?}", rects[5]);
}

/// Text between blocks in columns (Blink's anonymous blocks, `LayoutBlock::CreateAnonymousChild`): each group of its
/// lines is drawn in the column the layout put it in, not where the single column had it. Three lines of text, a
/// paragraph of one line, then five lines of text in three columns are 3 + 3 + 3 lines (60 high): the first text in the
/// first column, the paragraph and the second text's first two lines in the second, its last three in the third. The
/// same in a block the columns split between its children: its text in its columns, broken in a column's width.
#[test]
fn runs_between_blocks_are_drawn_in_their_columns() {
    use crate::flex::Multicol;
    for wrapped in [false, true] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let (paragraph, middle) = column_paragraph(font, &mut text, 1);
        let mut container = static_block(300.0, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(12.0);
        container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
        container.strut = paragraph.strut;
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        let parent = if wrapped {
            let mut wrapper = paragraph;
            wrapper.strut = paragraph.strut;
            operations.push(insert(Some(1), wrapper));
            2
        } else {
            1
        };
        let style = middle.text.unwrap().style;
        let leaf = |text: &mut String, words: usize| {
            let mut leaf = text_leaf(Style::default(), font, text, &vec!["aaaaaaaaaa"; words].join(" "));
            if let Some(leaf_text) = leaf.text.as_mut() {
                leaf_text.style = style;
            }
            leaf.layout.display = Display::Block;
            leaf.layout.inline = true;
            leaf.layout.shrink = 1.0;
            leaf
        };
        let first = operations.len();
        operations.push(insert(Some(parent), leaf(&mut text, 3)));
        let at = operations.len();
        operations.push(insert(Some(parent), paragraph));
        operations.push(insert(Some(at), middle));
        let last = operations.len();
        operations.push(insert(Some(parent), leaf(&mut text, 5)));
        let ids = apply(&mut document, &operations, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].3, 60.0, "wrapped {wrapped}");
        assert_eq!(drawn_lines(&document, ids[first]), [(0.0, 0.0), (0.0, 20.0), (0.0, 40.0)], "wrapped {wrapped}");
        assert_eq!(drawn_lines(&document, ids[at + 1]), [(104.0, 0.0)], "wrapped {wrapped}");
        assert_eq!(
            drawn_lines(&document, ids[last]),
            [(104.0, 20.0), (104.0, 40.0), (208.0, 0.0), (208.0, 20.0), (208.0, 40.0)],
            "wrapped {wrapped}"
        );
    }
}

/// A multi-column container whose own lines went to its columns has the baselines of its columns, not of its single
/// column: its first baseline is the highest column's first line's, its last the lowest of the columns' last lines' (as
/// Blink keeps the least first and the greatest last baseline of its column fragments, `PropagateBaselineFromChild`).
/// An `inline-block` container of six lines in three columns (two lines in each, 40 high) sits on its parent's line by
/// its second line's baseline, not its sixth's: the parent is as tall as it is (WPT css-multicol
/// `multicol-rule-color-inherit-002`: 360 high instead of 120, the baseline five lines below the container's end).
#[test]
fn a_container_s_own_lines_give_it_its_columns_baselines() {
    use crate::flex::Multicol;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut parent = static_block(1000.0, 0.0);
    parent.layout.height = Length::Auto;
    let (block, leaf) = column_paragraph(font, &mut text, 6);
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.display = Display::FlowRoot;
    container.layout.inline = true;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    container.strut = block.strut;
    // The parent's line has a strut of the same font: the container sits on its baseline.
    parent.strut = block.strut;
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), parent), insert(Some(1), container), insert(Some(2), leaf)],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[2].2, rects[2].3), (300.0, 40.0), "{:?}", rects[2]);
    // By its second line's baseline the container's line is as tall as the container; by its sixth's (the single
    // column's last line) it would be four lines taller.
    assert!(rects[1].3 < 60.0, "the parent's line holds the container by its second line's baseline: {rects:?}");
    assert_eq!(rects[2].1, 0.0, "{rects:?}");
}

/// A multi-column container of lines (three columns 92 wide, 12 apart, lines 20 high) with its children, for the
/// tests of the lines a container shares out: `children(font, text)` gives its children, each with its own children
/// (index into the list, or `None` for the container), and `tune` its style. Returns the document and the ids (root,
/// container, then the children in order).
fn lines_container(
    tune: impl FnOnce(&mut Style),
    children: impl FnOnce(u32, &mut String) -> Vec<(Option<usize>, Style)>,
) -> (UiDocument, Vec<NodeId>) {
    use crate::flex::Multicol;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let (block, _) = column_paragraph(font, &mut String::new(), 1);
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    container.strut = block.strut;
    tune(&mut container);
    let mut operations = vec![insert(None, root), insert(Some(0), container)];
    for (parent, style) in children(font, &mut text) {
        operations.push(insert(Some(parent.map_or(1, |parent| parent + 2)), style));
    }
    let ids = apply(&mut document, &operations, &text);
    (document, ids)
}

/// A span of `words` words of 10 letters (one a line in a column 92 wide) in the lines' style, with `padding` above
/// and below: the span and its text.
fn column_span(font: u32, text: &mut String, words: usize, padding: f64) -> (Style, Style) {
    let (block, mut leaf) = column_paragraph(font, text, words);
    if let Some(leaf_text) = leaf.text.as_mut() {
        leaf_text.length += 1;
        text.push(' ');
    }
    let mut span = Style { rgba: 0xff00_00ff, strut: block.strut, ..Style::default() };
    span.layout.display = Display::Block;
    span.layout.inline = true;
    span.layout.shrink = 1.0;
    span.layout.padding.top = Length::Points(padding);
    span.layout.padding.bottom = Length::Points(padding);
    (span, leaf)
}

/// The audit of 9c75922, W1: the lines of a container's inline box are those of its content area, not of its border
/// box, whose block-start and block-end padding make no line taller. Six spans of one word with 100 000 px of padding
/// above and below, in a container 20 high with `column-fill: auto` (a line a column, six columns): each span is in
/// its own column, as wide as itself. They each covered every line, so every column: a walk of boxes × columns (32 000
/// spans took 5.9 s) and boxes as wide as all the columns.
#[test]
fn a_container_s_inline_boxes_are_on_their_content_s_lines() {
    use crate::flex::{Multicol, multicol_flags};
    let (document, ids) = lines_container(
        |container| {
            container.layout.height = Length::Points(20.0);
            container.multicol = Some(Multicol { count: 3, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
        },
        |font, text| {
            let mut children = Vec::new();
            for index in 0..6 {
                let (span, leaf) = column_span(font, text, 1, 100_000.0);
                children.push((None, span));
                children.push((Some(2 * index), leaf));
            }
            children
        },
    );
    let rects = rects_of(&document, &ids);
    for index in 0..6 {
        let span = rects[2 + 2 * index];
        assert_eq!(span.0, 104.0 * index as f64, "span {index}: {rects:?}");
        assert!(span.2 < 92.0, "span {index} is as wide as itself: {span:?}");
    }
}

/// The audit of 9c75922's mutants: a container's lines are shared out only when the lines may be cut. Lines with a
/// block after them are a run between blocks, shared out line by line as Blink's anonymous block around them is (six
/// lines and a block of 20 in three columns 92 wide: three lines a column, the block in the third, 60 high); a run
/// with an atomic inline (painted from its own box, which would have to move with its line) stays one piece, in the
/// first column.
#[test]
fn a_container_s_lines_stay_whole_beside_a_block_or_an_atomic_inline() {
    // Mixed: six words, then a block.
    let (document, ids) = lines_container(
        |_| {},
        |font, text| {
            let (_, leaf) = column_paragraph(font, text, 6);
            let mut block = static_block(0.0, 20.0);
            block.layout.width = Length::Auto;
            vec![(None, leaf), (None, block)]
        },
    );
    let lines = drawn_lines(&document, ids[2]);
    assert_eq!(
        lines,
        [(0.0, 0.0), (0.0, 20.0), (0.0, 40.0), (104.0, 0.0), (104.0, 20.0), (104.0, 40.0)],
        "a column's width, three lines a column"
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[3].0, rects[3].1, rects[3].2), (208.0, 0.0, 92.0), "{rects:?}");
    assert_eq!(rects[1].3, 60.0, "{rects:?}");

    // An inline-block among the words: one piece in the first column.
    let (document, ids) = lines_container(
        |_| {},
        |font, text| {
            let (_, leaf) = column_paragraph(font, text, 6);
            let mut atomic = sized(10.0, 10.0);
            atomic.layout.display = Display::FlowRoot;
            atomic.layout.inline = true;
            vec![(None, leaf), (None, atomic)]
        },
    );
    let lines = drawn_lines(&document, ids[2]);
    assert!(lines.len() >= 6 && lines.iter().all(|line| line.0 == 0.0), "{lines:?}");
    assert!(rects_of(&document, &ids)[1].3 >= 120.0);
}

/// `column-fill: auto` in an automatic height fills a container's own lines in the first column, as Blink does without
/// `balance_columns` and as the container did before its lines were shared out (WPT css-break `widows-orphans-017`):
/// seven lines in three columns are one column 140 high; within a maximum height of 40, two lines a column.
#[test]
fn column_fill_auto_keeps_a_container_s_own_lines_in_turn() {
    use crate::flex::{Multicol, multicol_flags};
    for (maximum, height, columns) in [(None, 140.0, [0.0; 7]), (Some(40.0), 40.0, [0.0, 0.0, 104.0, 104.0, 208.0, 208.0, 312.0])] {
        let (document, ids) = lines_container(
            |container| {
                container.multicol = Some(Multicol { count: 3, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
                if let Some(maximum) = maximum {
                    container.layout.max_height = Length::Points(maximum);
                }
            },
            |font, text| vec![(None, column_paragraph(font, text, 7).1)],
        );
        assert_eq!(rects_of(&document, &ids)[1].3, height, "maximum {maximum:?}");
        let lines: Vec<f64> = drawn_lines(&document, ids[2]).iter().map(|line| line.0).collect();
        assert_eq!(lines, columns, "maximum {maximum:?}");
    }
}

/// A container of lines after an empty decorated block in the same parent: the block is painted once, over its own
/// box, and the container's lines in their columns (their identity is taken past an entry no record counts, so that it
/// is never the empty block's: the audit of step 2c, C2, for lines).
#[test]
fn a_container_of_lines_after_an_empty_block_keeps_its_own_identity() {
    use crate::flex::Multicol;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut empty = static_block(0.0, 10.0);
    empty.layout.width = Length::Auto;
    empty.rgba = 0x00ff_00ff;
    let (block, leaf) = column_paragraph(font, &mut text, 7);
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    container.strut = block.strut;
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), empty), insert(Some(0), container), insert(Some(2), leaf)],
        &text,
    );
    let fills: Vec<(f64, f64, f64, f64)> = document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Fill { node, rect, .. } if node == ids[1] => Some((rect.x, rect.y, rect.width, rect.height)),
            _ => None,
        })
        .collect();
    assert_eq!(fills, [(0.0, 0.0, 1000.0, 10.0)]);
    let columns: Vec<f64> = drawn_lines(&document, ids[3]).iter().map(|line| line.0).collect();
    assert_eq!(columns, [0.0, 0.0, 0.0, 104.0, 104.0, 208.0, 208.0]);
    // The painter finds moved lines by a record's identity: the container's only. Without the entry, the empty
    // block's and the text leaf's (laid out between the two, with no children) are the container's too.
    let finding = document
        .slots
        .iter()
        .filter_map(|slot| slot.node.and_then(|node| node.layout))
        .filter(|identity| document.engine.column_lines(identity.era, identity.children).is_some())
        .count();
    assert_eq!(finding, 1);
}

/// Step 2b with incremental layout: a paragraph split between its lines and laid out again (the column count patched
/// from three to two and back, the container narrowed) gives what a document laid out from scratch gives, display
/// list and boxes alike.
#[test]
fn split_lines_laid_out_again_are_as_laid_out_afresh() {
    use crate::flex::Multicol;
    let build = |count: u32, width: f64| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = static_block(width, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(12.0);
        container.multicol = Some(Multicol { count, ..Multicol::default() });
        let (block, leaf) = column_paragraph(font, &mut text, 7);
        let (second, second_leaf) = column_paragraph(font, &mut text, 4);
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), container),
                insert(Some(1), block),
                insert(Some(2), leaf),
                insert(Some(1), second),
                insert(Some(4), second_leaf),
            ],
            &text,
        );
        (document, ids)
    };
    let picture = |document: &UiDocument, ids: &[NodeId]| {
        let lines: Vec<(f64, f64)> = [ids[3], ids[5]].iter().flat_map(|&leaf| drawn_lines(document, leaf)).collect();
        (rects_of(document, ids), lines)
    };
    let (mut document, ids) = build(3, 300.0);
    for (count, width) in [(2, 300.0), (3, 300.0), (3, 240.0), (5, 600.0)] {
        let mut style = static_block(width, 0.0);
        style.layout.height = Length::Auto;
        style.multicol = Some(Multicol { count, ..Multicol::default() });
        let patch = Mutation::Patch {
            target: NodeRef::Existing(ids[1]),
            fields: StylePatch {
                fields: fields::WIDTH,
                semantics: 0,
                extras: crate::retained::extras::MULTICOL,
                style,
            },
        };
        apply(&mut document, &[patch], "");
        let (fresh, fresh_ids) = build(count, width);
        assert_eq!(picture(&document, &ids), picture(&fresh, &fresh_ids), "{count} columns, {width} wide");
    }
}

/// Step 2b and the layout's era: the painter reads a block's moved lines only from the era its layout identity is of
/// (`column_lines`, as `float_rooms`). A batch refused after staging, then a paint; then 200 batches that lay the
/// columns out again and end eras (the workspace's pools outgrow their base), each followed by one refused at placement
/// after its layout ran: every paint draws the lines where the last committed layout put them (audit of 2a and 2b).
#[test]
fn moved_lines_are_read_from_the_committed_layouts_era_only() {
    use crate::flex::Multicol;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    let (block, leaf) = column_paragraph(font, &mut text, 7);
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), container), insert(Some(1), block), insert(Some(2), leaf)],
        &text,
    );
    let expected = vec![(0.0, 0.0), (0.0, 20.0), (0.0, 40.0), (104.0, 0.0), (104.0, 20.0), (208.0, 0.0), (208.0, 20.0)];
    assert_eq!(drawn_lines(&document, ids[3]), expected);
    // Refused after staging a change that lays the columns out again: nothing commits, the paint is as before.
    let revision = document.document_revision();
    let mut narrower = static_block(240.0, 0.0);
    narrower.layout.height = Length::Auto;
    narrower.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    let mut invalid = static_block(10.0, 10.0);
    invalid.multicol = Some(Multicol { count: Multicol::MAX_COUNT + 1, ..Multicol::default() });
    let refused = document.apply_batch_text(
        revision,
        &[patch(ids[1], fields::WIDTH, narrower), Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: invalid }],
        "",
        Some(&mut Host),
    );
    assert!(refused.is_err());
    assert_eq!(document.document_revision(), revision);
    assert_eq!(drawn_lines(&document, ids[3]), expected);
    // Batches that lay the columns out again until eras end (the workspace's pools outgrow their base), each followed
    // by one refused at placement after its layout ran (a box past the coordinate limit): every paint draws the
    // committed layout's lines, also after a refused batch whose layout ended an era.
    let style_at = |width: f64| {
        let mut style = static_block(width, 0.0);
        style.layout.height = Length::Auto;
        style.multicol = Some(Multicol { count: 3, ..Multicol::default() });
        style
    };
    apply(&mut document, &[patch(ids[1], fields::WIDTH, style_at(240.0))], "");
    let narrow = drawn_lines(&document, ids[3]);
    assert_ne!(narrow, expected);
    let first_era = document.engine.era();
    let mut refused_eras = 0;
    for round in 0..200 {
        let (width, lines) = if round % 2 == 0 { (300.0, &expected) } else { (240.0, &narrow) };
        apply(&mut document, &[patch(ids[1], fields::WIDTH, style_at(width))], "");
        assert_eq!(&drawn_lines(&document, ids[3]), lines, "round {round}");
        let mut far = static_block(0.0, 0.0);
        far.layout.position = crate::flex::Position::Relative;
        far.layout.inset.left = Length::Points(2e9);
        let revision = document.document_revision();
        let other = if round % 2 == 0 { 240.0 } else { 300.0 };
        let era = document.engine.era();
        let refused = document.apply_batch_text(
            revision,
            &[patch(ids[1], fields::WIDTH, style_at(other)), patch(ids[2], fields::POSITION | fields::INSET, far)],
            "",
            Some(&mut Host),
        );
        assert_eq!(refused.err(), Some(RetainedError::GeometryLimit), "round {round}");
        refused_eras += usize::from(document.engine.era() != era);
        assert_eq!(&drawn_lines(&document, ids[3]), lines, "round {round}, after a refused batch");
    }
    assert_ne!(document.engine.era(), first_era, "no era ended");
    // A refused batch leaves the era as it was (its layout is undone with it): committed identities are never of an
    // older era than the workspace, which the filter guards should that change.
    assert_eq!(refused_eras, 0);
}

/// `column-span: all` (CSS Multi-column 1 §6) as Edge 158 lays it out (probed on 2026-11-25 with `getClientRects`): the
/// content before and after a spanner makes rows of columns, each balanced on its own; a spanner goes below the row
/// before it across the content box, its margins its own; `column-fill: auto` fills only the last row, in the height
/// left. Five cases of three columns 92 wide 12 apart in 300: blocks 20 high (empty, so cut at the columns' ends).
#[test]
fn spanners_split_the_columns_into_rows_as_edge_does() {
    use crate::flex::{Multicol, multicol_flags};
    let h = |content: f64| (content / 3.0 * 64.0).ceil() / 64.0;
    // A child: (height, a spanner's top and bottom margins when it is one).
    #[allow(clippy::type_complexity)]
    let cases: [(Vec<(f64, Option<(f64, f64)>)>, Option<f64>, f64, Vec<(f64, f64, f64, f64)>); 5] = [
        // Six blocks, a spanner 30 high with margins of 10, three blocks: rows 40 and 20 high.
        (
            [vec![(20.0, None); 6], vec![(30.0, Some((10.0, 10.0)))], vec![(20.0, None); 3]].concat(),
            None,
            110.0,
            vec![
                (0.0, 0.0, 92.0, 20.0),
                (0.0, 20.0, 92.0, 20.0),
                (104.0, 0.0, 92.0, 20.0),
                (104.0, 20.0, 92.0, 20.0),
                (208.0, 0.0, 92.0, 20.0),
                (208.0, 20.0, 92.0, 20.0),
                (0.0, 50.0, 300.0, 30.0),
                (0.0, 90.0, 92.0, 20.0),
                (104.0, 90.0, 92.0, 20.0),
                (208.0, 90.0, 92.0, 20.0),
            ],
        ),
        // Four blocks, then a spanner last: one row, 80 in three columns.
        (
            [vec![(20.0, None); 4], vec![(30.0, Some((0.0, 0.0)))]].concat(),
            None,
            h(80.0) + 30.0,
            vec![
                (0.0, 0.0, 92.0, 20.0),
                (0.0, 0.0, 196.0, h(80.0)),
                (104.0, 0.0, 196.0, h(80.0)),
                (208.0, 60.0 - 2.0 * h(80.0), 92.0, 20.0),
                (0.0, h(80.0), 300.0, 30.0),
            ],
        ),
        // A spanner first, then five blocks: one row of 100 below it.
        (
            [vec![(30.0, Some((0.0, 0.0)))], vec![(20.0, None); 5]].concat(),
            None,
            30.0 + h(100.0),
            vec![
                (0.0, 0.0, 300.0, 30.0),
                (0.0, 30.0, 92.0, 20.0),
                (0.0, 30.0, 196.0, h(100.0)),
                (104.0, 30.0 + 40.0 - h(100.0), 92.0, 20.0),
                (104.0, 30.0, 196.0, h(100.0)),
                (208.0, 30.0 + 80.0 - 2.0 * h(100.0), 92.0, 20.0),
            ],
        ),
        // `column-fill: auto` 200 high: the row before the spanner balanced, the last one filled in turn.
        (
            [vec![(20.0, None); 4], vec![(30.0, Some((0.0, 0.0)))], vec![(20.0, None); 4]].concat(),
            Some(200.0),
            200.0,
            vec![
                (0.0, 0.0, 92.0, 20.0),
                (0.0, 0.0, 196.0, h(80.0)),
                (104.0, 0.0, 196.0, h(80.0)),
                (208.0, 60.0 - 2.0 * h(80.0), 92.0, 20.0),
                (0.0, h(80.0), 300.0, 30.0),
                (0.0, h(80.0) + 30.0, 92.0, 20.0),
                (0.0, h(80.0) + 50.0, 92.0, 20.0),
                (0.0, h(80.0) + 70.0, 92.0, 20.0),
                (0.0, h(80.0) + 90.0, 92.0, 20.0),
            ],
        ),
        // Two spanners in a row, margins 15 and 5 above them.
        (
            [vec![(20.0, None); 3], vec![(30.0, Some((15.0, 0.0))), (10.0, Some((5.0, 0.0)))], vec![(20.0, None); 3]]
                .concat(),
            None,
            100.0,
            vec![
                (0.0, 0.0, 92.0, 20.0),
                (104.0, 0.0, 92.0, 20.0),
                (208.0, 0.0, 92.0, 20.0),
                (0.0, 35.0, 300.0, 30.0),
                (0.0, 70.0, 300.0, 10.0),
                (0.0, 80.0, 92.0, 20.0),
                (104.0, 80.0, 92.0, 20.0),
                (208.0, 80.0, 92.0, 20.0),
            ],
        ),
    ];
    for (children, fill_height, height, expected) in cases {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = static_block(300.0, 0.0);
        container.layout.height = fill_height.map_or(Length::Auto, Length::Points);
        container.layout.column_gap = Length::Points(12.0);
        container.multicol = Some(Multicol {
            count: 3,
            flags: if fill_height.is_some() { multicol_flags::FILL_AUTO } else { 0 },
            ..Multicol::default()
        });
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        for &(own, span) in &children {
            let mut child = static_block(0.0, own);
            child.layout.width = Length::Auto;
            if let Some((top, bottom)) = span {
                child.layout.margin.top = Length::Points(top);
                child.layout.margin.bottom = Length::Points(bottom);
                child.multicol = Some(Multicol { flags: multicol_flags::SPAN_ALL, ..Multicol::default() });
            }
            operations.push(insert(Some(1), child));
        }
        let ids = apply(&mut document, &operations, "");
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].3, height, "{children:?}");
        assert_eq!(rects[2..], expected[..], "{children:?}");
    }
}

/// With spanners, each row of columns draws its own rules, as tall as the row (Edge 158 paints no rule beside a
/// spanner): the first case above with a rule 2 wide gives two rules 40 high at the top and two 20 high at 90.
#[test]
fn spanners_cut_the_column_rules_into_rows() {
    use crate::flex::{Multicol, column_rule, multicol_flags};
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol {
        count: 3,
        rule_width: 2.0,
        rule_rgba: 0xff00_00ff,
        rule_style: column_rule::SOLID,
        ..Multicol::default()
    });
    let mut operations = vec![insert(None, root), insert(Some(0), container)];
    for index in 0..10 {
        let mut child = static_block(0.0, if index == 6 { 30.0 } else { 20.0 });
        child.layout.width = Length::Auto;
        if index == 6 {
            child.layout.margin = EdgeLengths::all(Length::Points(10.0));
            child.layout.margin.left = Length::Points(0.0);
            child.layout.margin.right = Length::Points(0.0);
            child.multicol = Some(Multicol { flags: multicol_flags::SPAN_ALL, ..Multicol::default() });
        }
        operations.push(insert(Some(1), child));
    }
    let ids = apply(&mut document, &operations, "");
    let rules: Vec<(f64, f64, f64, f64)> = document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::ColumnRule { node, rect, .. } if node == ids[1] => Some((rect.x, rect.y, rect.width, rect.height)),
            _ => None,
        })
        .collect();
    assert_eq!(rules, [(97.0, 0.0, 2.0, 40.0), (201.0, 0.0, 2.0, 40.0), (97.0, 90.0, 2.0, 20.0), (201.0, 90.0, 2.0, 20.0)]);
}

/// Multicol step 2c: a box with a background, a border or padding is split between columns as Edge 158 splits it
/// (probed 2026-11-25 with `getClientRects`, 300 wide, 12 apart), its border and padding sliced at the breaks: the
/// block-start ones in its first fragment, the block-end ones in its last (`box-decoration-break: slice`), and the
/// display list fills and borders each fragment. Six 20 px lines in a box with a border of 2 and padding of 3, three
/// columns: 45 high, two lines in each, at 5 in the first and at the top of the others; four blocks 30 high in such a
/// box: 43.34 high (130 / 3), the second and third cut; an empty block 90 high with a border of 5, two columns: 50 and
/// 50; two blocks 40 high then padding of 30 below them, two columns: 55, the padding in the second; a box with a
/// border of 4 around a block 20 high, a box with a border of 2 and padding of 3 around three blocks 25 high, and a
/// block 20 high: each box in three fragments, the inner one 20.34, 44.34 and 20.31 high; two blocks 30 high in a box
/// with a bottom border of 10, `column-fill: auto` 60 high: the second block goes on to the second column with the
/// border (a break before it is a last resort); a box 10 below the top with a top border of 6 and padding of 4 around
/// a block 8 below it: its first fragment from 10, 54 high.
#[test]
fn decorated_boxes_are_split_between_columns_as_edge_splits_them() {
    use crate::flex::{Multicol, multicol_flags};
    const GRAY: u32 = 0xcccc_ccff;
    type Boxes = Vec<(f64, f64, f64, f64)>;
    let fills_of = |document: &UiDocument, node: NodeId| -> Boxes {
        document
            .display_list()
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Fill { node: of, rect, .. } if of == node => Some((rect.x, rect.y, rect.width, rect.height)),
                _ => None,
            })
            .collect()
    };
    // Each border's top and bottom widths, and that it is drawn around its fill.
    let borders_of = |document: &UiDocument, node: NodeId| -> Vec<(f64, f64)> {
        let fills = fills_of(document, node);
        document
            .display_list()
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Border { node: of, rect, widths, .. } if of == node => {
                    assert!(fills.contains(&(rect.x, rect.y, rect.width, rect.height)), "{rect:?}");
                    Some((widths.top, widths.bottom))
                }
                _ => None,
            })
            .collect()
    };
    let root = || {
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        root
    };
    let container = |count: u32| {
        let mut container = static_block(300.0, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(12.0);
        container.multicol = Some(Multicol { count, ..Multicol::default() });
        container
    };
    let block = |height: Option<f64>| {
        let mut block = static_block(0.0, height.unwrap_or(0.0));
        block.layout.width = Length::Auto;
        if height.is_none() {
            block.layout.height = Length::Auto;
        }
        block
    };
    let decorated = |mut style: Style, border: Edges, padding: EdgeLengths| {
        (style.layout.border, style.layout.padding) = (border, padding);
        (style.rgba, style.border_rgba) = (GRAY, INK);
        // Edge's, as probed.
        style.layout.box_sizing = BoxSizing::ContentBox;
        style
    };
    let none = padding(Length::Points(0.0));
    let only = |top: f64, bottom: f64| Edges { top, bottom, ..Edges::default() };

    // Lines.
    let (mut page, font) = document();
    let mut text = String::new();
    let (paragraph, leaf) = column_paragraph(font, &mut text, 6);
    let paragraph = decorated(paragraph, Edges::all(2.0), padding(Length::Points(3.0)));
    let operations = [insert(None, root()), insert(Some(0), container(3)), insert(Some(1), paragraph), insert(Some(2), leaf)];
    let ids = apply(&mut page, &operations, &text);
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[1].3, rects[2]), (45.0, (0.0, 0.0, 300.0, 45.0)), "lines");
    let lines = [(5.0, 5.0), (5.0, 25.0), (109.0, 0.0), (109.0, 20.0), (213.0, 0.0), (213.0, 20.0)];
    assert_eq!(drawn_lines(&page, ids[3]), lines);
    assert_eq!(fills_of(&page, ids[2]), [(0.0, 0.0, 92.0, 45.0), (104.0, 0.0, 92.0, 45.0), (208.0, 0.0, 92.0, 45.0)]);
    assert_eq!(borders_of(&page, ids[2]), [(2.0, 0.0), (0.0, 0.0), (0.0, 2.0)]);

    // Blocks.
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root()), insert(Some(0), container(3))];
    operations.push(insert(Some(1), decorated(block(None), Edges::all(2.0), padding(Length::Points(3.0)))));
    operations.extend((0..4).map(|_| insert(Some(2), block(Some(30.0)))));
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    let height = 43.343_75;
    assert_eq!((rects[1].3, rects[2]), (height, (0.0, 0.0, 300.0, height)), "blocks");
    let children = [(5.0, 5.0, 82.0, 30.0), (5.0, 0.0, 186.0, height), (109.0, 0.0, 186.0, height), (213.0, 8.3125, 82.0, 30.0)];
    assert_eq!(rects[3..], children);
    assert_eq!(fills_of(&page, ids[2]), [(0.0, 0.0, 92.0, height), (104.0, 0.0, 92.0, height), (208.0, 0.0, 92.0, 43.3125)]);
    assert_eq!(borders_of(&page, ids[2]), [(2.0, 0.0), (0.0, 0.0), (0.0, 2.0)]);

    // An empty block.
    let (mut page, _) = document();
    let empty = decorated(block(Some(90.0)), Edges::all(5.0), none);
    let ids = apply(&mut page, &[insert(None, root()), insert(Some(0), container(2)), insert(Some(1), empty)], "");
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[1].3, rects[2]), (50.0, (0.0, 0.0, 300.0, 50.0)), "empty");
    assert_eq!(fills_of(&page, ids[2]), [(0.0, 0.0, 144.0, 50.0), (156.0, 0.0, 144.0, 50.0)]);
    assert_eq!(borders_of(&page, ids[2]), [(5.0, 0.0), (0.0, 5.0)]);

    // Padding below.
    let (mut page, _) = document();
    let below = EdgeLengths { bottom: Length::Points(30.0), ..none };
    let mut operations = vec![insert(None, root()), insert(Some(0), container(2))];
    operations.push(insert(Some(1), decorated(block(None), Edges::default(), below)));
    operations.extend((0..2).map(|_| insert(Some(2), block(Some(40.0)))));
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[1].3, rects[2], rects[3]), (55.0, (0.0, 0.0, 300.0, 55.0), (0.0, 0.0, 144.0, 40.0)), "padding");
    assert_eq!(fills_of(&page, ids[2]), [(0.0, 0.0, 144.0, 55.0), (156.0, 0.0, 144.0, 55.0)]);
    assert!(borders_of(&page, ids[2]).is_empty());

    // Nested boxes.
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root()), insert(Some(0), container(3))];
    operations.push(insert(Some(1), decorated(block(None), Edges::all(4.0), none)));
    operations.push(insert(Some(2), block(Some(20.0))));
    operations.push(insert(Some(2), decorated(block(None), Edges::all(2.0), padding(Length::Points(3.0)))));
    operations.extend((0..3).map(|_| insert(Some(4), block(Some(25.0)))));
    operations.push(insert(Some(2), block(Some(20.0))));
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    let height = 44.343_75;
    assert_eq!((rects[1].3, rects[8]), (height, (212.0, 20.3125, 84.0, 20.0)), "nested");
    assert_eq!(fills_of(&page, ids[2]), [(0.0, 0.0, 92.0, height), (104.0, 0.0, 92.0, height), (208.0, 0.0, 92.0, 44.3125)]);
    assert_eq!(fills_of(&page, ids[4]), [(4.0, 24.0, 84.0, 20.343_75), (108.0, 0.0, 84.0, height), (212.0, 0.0, 84.0, 20.3125)]);
    assert_eq!(borders_of(&page, ids[4]), [(2.0, 0.0), (0.0, 0.0), (0.0, 2.0)]);

    // A bottom border that does not fit after the last block, `column-fill: auto`.
    let (mut page, _) = document();
    let mut auto = container(2);
    auto.layout.height = Length::Points(60.0);
    auto.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut operations = vec![insert(None, root()), insert(Some(0), auto)];
    operations.push(insert(Some(1), decorated(block(None), only(0.0, 10.0), none)));
    operations.extend((0..2).map(|_| insert(Some(2), block(Some(30.0)))));
    operations.push(insert(Some(1), block(Some(10.0))));
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[4], rects[5]), ((156.0, 0.0, 144.0, 30.0), (156.0, 40.0, 144.0, 10.0)), "bottom border");
    assert_eq!(fills_of(&page, ids[2]), [(0.0, 0.0, 144.0, 60.0), (156.0, 0.0, 144.0, 40.0)]);
    assert_eq!(borders_of(&page, ids[2]), [(0.0, 0.0), (0.0, 10.0)]);

    // A top border and padding, under a margin.
    let (mut page, _) = document();
    let mut boxed = decorated(block(None), only(6.0, 0.0), EdgeLengths { top: Length::Points(4.0), ..none });
    boxed.layout.margin.top = Length::Points(10.0);
    let mut first = block(Some(50.0));
    first.layout.margin.top = Length::Points(8.0);
    let operations = [
        insert(None, root()),
        insert(Some(0), container(2)),
        insert(Some(1), boxed),
        insert(Some(2), first),
        insert(Some(2), block(Some(50.0))),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[1].3, rects[4]), (64.0, (156.0, 14.0, 144.0, 50.0)), "top border");
    assert_eq!(fills_of(&page, ids[2]), [(0.0, 10.0, 144.0, 54.0), (156.0, 0.0, 144.0, 64.0)]);
    assert_eq!(borders_of(&page, ids[2]), [(6.0, 0.0), (0.0, 0.0)]);
}

/// `box-decoration-break: clone` (CSS Fragmentation 3 §5.4, Chromium 152 as probed with `getBoundingClientRect`): each
/// fragment of the box has its block-start and block-end border and padding, so each column holds less of its content.
/// In two columns 50 wide and 100 high filled in turn, a box with borders of 10 around four blocks 30 high: two in the
/// first column, its bottom border at that column's end; the third cut at 90 and its rest at 10 in the second, below the
/// border repeated there; the fourth at 20. An empty box 150 high with borders of 10: 100 high in the first column, 90
/// in the second, each fragment drawn with both borders. Balanced, a box with padding of 10 around four blocks 30 high:
/// 80 high, two blocks in each column. A `slice` box is cut as before: three blocks in the first column.
#[test]
fn clone_boxes_repeat_their_borders_in_each_column() {
    use crate::flex::{Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let columns = |flags: u32, height: Option<f64>| {
        let mut container = static_block(100.0, height.unwrap_or(0.0));
        if height.is_none() {
            container.layout.height = Length::Auto;
        }
        container.layout.column_gap = Length::Points(0.0);
        container.multicol = Some(Multicol { count: 2, flags, ..Multicol::default() });
        container
    };
    let boxed = |clone: bool, border: f64, padded: f64, height: Option<f64>| {
        let mut style = column_block(height);
        style.layout.border = Edges { top: border, bottom: border, ..Edges::default() };
        let mut padded_by = padding(Length::Points(0.0));
        (padded_by.top, padded_by.bottom) = (Length::Points(padded), Length::Points(padded));
        style.layout.padding = padded_by;
        style.layout.box_sizing = BoxSizing::ContentBox;
        (style.rgba, style.border_rgba) = (0xcccc_ccff, INK);
        style.multicol = clone.then_some(Multicol { flags: multicol_flags::DECORATION_CLONE, ..Multicol::default() });
        style
    };
    let four = |operations: &mut Vec<Mutation>, parent: usize| {
        operations.extend((0..4).map(|_| insert(Some(parent), column_block(Some(30.0)))));
    };
    for (clone, expected) in [
        (true, [(0.0, 0.0, 100.0, 100.0), (0.0, 10.0, 50.0, 30.0), (0.0, 40.0, 50.0, 30.0), (0.0, 10.0, 100.0, 80.0), (50.0, 20.0, 50.0, 30.0)]),
        (false, [(0.0, 0.0, 100.0, 100.0), (0.0, 10.0, 50.0, 30.0), (0.0, 40.0, 50.0, 30.0), (0.0, 70.0, 50.0, 30.0), (50.0, 0.0, 50.0, 30.0)]),
    ] {
        let (mut page, _) = document();
        let mut operations =
            vec![insert(None, root.clone()), insert(Some(0), columns(multicol_flags::FILL_AUTO, Some(100.0))), insert(Some(1), boxed(clone, 10.0, 0.0, None))];
        four(&mut operations, 2);
        let ids = apply(&mut page, &operations, "");
        assert_eq!(rects_of(&page, &ids)[2..], expected, "clone {clone}");
    }
    // An empty box cut anywhere: both borders around each cut, in each fragment drawn.
    let (mut page, _) = document();
    let operations =
        vec![insert(None, root.clone()), insert(Some(0), columns(multicol_flags::FILL_AUTO, Some(100.0))), insert(Some(1), boxed(true, 10.0, 0.0, Some(150.0)))];
    let ids = apply(&mut page, &operations, "");
    assert_eq!(rects_of(&page, &ids)[2], (0.0, 0.0, 100.0, 100.0));
    let borders: Vec<_> = page
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Border { node, rect, widths, .. } if node == ids[2] => Some((rect.x, rect.y, rect.width, rect.height, widths.top, widths.bottom)),
            _ => None,
        })
        .collect();
    assert_eq!(borders, [(0.0, 0.0, 50.0, 100.0, 10.0, 10.0), (50.0, 0.0, 50.0, 90.0, 10.0, 10.0)]);
    // Balanced: each column ends with the padding, the second starts with it again.
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root), insert(Some(0), columns(0, None)), insert(Some(1), boxed(true, 0.0, 10.0, None))];
    four(&mut operations, 2);
    let ids = apply(&mut page, &operations, "");
    assert_eq!(
        rects_of(&page, &ids)[1..],
        [(0.0, 0.0, 100.0, 80.0), (0.0, 0.0, 100.0, 80.0), (0.0, 10.0, 50.0, 30.0), (0.0, 40.0, 50.0, 30.0), (50.0, 10.0, 50.0, 30.0), (50.0, 40.0, 50.0, 30.0)]
    );
}
/// The fills the display list draws for `node`.
fn fills_of_node(document: &UiDocument, node: NodeId) -> Vec<(f64, f64, f64, f64)> {
    document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Fill { node: of, rect, .. } if of == node => Some((rect.x, rect.y, rect.width, rect.height)),
            _ => None,
        })
        .collect()
}

/// An empty block `height` high (an automatic one with `None`), auto wide, in flow.
fn column_block(height: Option<f64>) -> Style {
    let mut block = static_block(0.0, height.unwrap_or(0.0));
    block.layout.width = Length::Auto;
    if height.is_none() {
        block.layout.height = Length::Auto;
    }
    block
}

/// A container 300 wide of `count` columns 12 apart, its height automatic.
fn columns_of_count(count: u32) -> Style {
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(crate::flex::Multicol { count, ..crate::flex::Multicol::default() });
    container
}

/// `overflow: clip` makes no formatting context and is not monolithic (Blink 158, `LayoutBox::IsMonolithic`): a box
/// with it around four blocks 30 high is split between two columns as a visible one is, 60 high in each (WPT css-break
/// `overflow-clip-000`); with `overflow: hidden`, a scroll container, it stays whole, 120 high in the first column.
#[test]
fn a_clipping_box_is_split_between_columns() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    for (overflow, fills, last) in [
        (Overflow::Clip, vec![(0.0, 0.0, 144.0, 60.0), (156.0, 0.0, 144.0, 60.0)], (156.0, 30.0, 144.0, 30.0)),
        (Overflow::Visible, vec![(0.0, 0.0, 144.0, 60.0), (156.0, 0.0, 144.0, 60.0)], (156.0, 30.0, 144.0, 30.0)),
        (Overflow::Hidden, vec![(0.0, 0.0, 144.0, 120.0)], (0.0, 90.0, 144.0, 30.0)),
    ] {
        let (mut page, _) = document();
        let mut clipping = column_block(None);
        clipping.layout.overflow = overflow;
        clipping.rgba = 0xcccc_ccff;
        let mut operations = vec![insert(None, root.clone()), insert(Some(0), columns_of_count(2)), insert(Some(1), clipping)];
        operations.extend((0..4).map(|_| insert(Some(2), column_block(Some(30.0)))));
        let ids = apply(&mut page, &operations, "");
        assert_eq!(fills_of_node(&page, ids[2]), fills, "{overflow:?}");
        assert_eq!(rects_of(&page, &ids)[6], last, "{overflow:?}");
    }
}

/// Blink 158 splits a `flow-root` (a fieldset) and a single-line column flex container between columns as a block, its
/// children or items stacked; a box with size containment is monolithic (`LayoutBox::IsMonolithic`) and stays whole
/// (WPT css-break `fieldset-002`, `flexbox/single-line-column-flex-fragmentation-*`, `flexbox/monolithic-overflow-001`):
/// four blocks 30 high in two columns, 60 high in each, or 120 in the first.
#[test]
fn flow_roots_and_column_flex_containers_are_split_between_columns() {
    use crate::flex::{FlexDirection, contain};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let split = (vec![(0.0, 0.0, 144.0, 60.0), (156.0, 0.0, 144.0, 60.0)], (156.0, 30.0, 144.0, 30.0));
    let whole = (vec![(0.0, 0.0, 144.0, 120.0)], (0.0, 90.0, 144.0, 30.0));
    for (case, (fills, last)) in [("flow-root", split.clone()), ("column flex", split), ("size-contained", whole)] {
        let (mut page, _) = document();
        let mut boxed = column_block(None);
        boxed.rgba = 0xcccc_ccff;
        match case {
            "flow-root" => boxed.layout.display = Display::FlowRoot,
            "column flex" => {
                boxed.layout.display = Display::Flex;
                boxed.layout.direction = FlexDirection::Column;
                boxed.layout.align_items = Align::Stretch;
            }
            _ => {
                boxed.layout.contain = contain::SIZE;
                boxed.layout.height = Length::Points(120.0);
            }
        }
        let mut operations = vec![insert(None, root.clone()), insert(Some(0), columns_of_count(2)), insert(Some(1), boxed)];
        operations.extend((0..4).map(|_| insert(Some(2), column_block(Some(30.0)))));
        let ids = apply(&mut page, &operations, "");
        assert_eq!(fills_of_node(&page, ids[2]), fills, "{case}");
        assert_eq!(rects_of(&page, &ids)[6], last, "{case}");
    }
}

/// `column-height` and `column-wrap` (CSS Multi-column 2, document ABI 50), as Chromium 152 lays them out (WPT
/// css-multicol `column-height-*`, css-gaps `multicol-gap-decorations-001`): columns that high in rows of the column
/// count, `row-gap` apart, every row that high; the last row's content balanced in it, its fragments ending where it
/// does (`-014`: 160 px in two columns 25 high, the last row's 10 px 5 high in each); filled in turn with
/// `column-fill: auto` and the content box's height when wrapping without a column height (`-004`); one row with
/// `nowrap`, the content overflowing in columns beside it, the container as high as its columns (`-030`). Rules in
/// each row.
#[test]
fn a_column_height_makes_rows_of_columns() {
    use crate::flex::{Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let painted = |height: f64| {
        let mut block = column_block(Some(height));
        block.rgba = 0xcccc_ccff;
        block
    };
    let with = |mut container: Style, count: u32, height: f64, flags: u32, row_gap: f64| {
        let multicol = container.multicol.unwrap_or_default();
        container.multicol = Some(Multicol { count, height, flags, ..multicol });
        container.layout.row_gap = Length::Points(row_gap);
        container
    };
    // Wrapping (auto, with a height), balanced.
    let (mut page, _) = document();
    let operations = [insert(None, root.clone()), insert(Some(0), with(ruled_columns(2), 2, 25.0, 0, 10.0)), insert(Some(1), painted(160.0))];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[1], rects[2]), ((0.0, 0.0, 300.0, 130.0), (0.0, 0.0, 300.0, 110.0)));
    let rows = [0.0, 35.0, 70.0];
    let mut fills: Vec<_> = rows.iter().flat_map(|&y| [(0.0, y, 144.0, 25.0), (156.0, y, 144.0, 25.0)]).collect();
    fills.extend([(0.0, 105.0, 144.0, 5.0), (156.0, 105.0, 144.0, 5.0)]);
    assert_eq!(fills_of_node(&page, ids[2]), fills);
    assert_eq!(rules_of(&page, ids[1]), [0.0, 35.0, 70.0, 105.0].map(|y| (149.0, y, 2.0, 25.0)));
    // `column-wrap: wrap` and `column-fill: auto` in a content box 30 high: rows 30 high, 5 apart, past the container.
    let (mut page, _) = document();
    let mut container = with(columns_of_count(2), 2, 0.0, multicol_flags::WRAP_WRAP | multicol_flags::FILL_AUTO, 5.0);
    container.layout.height = Length::Points(30.0);
    let ids = apply(&mut page, &[insert(None, root.clone()), insert(Some(0), container), insert(Some(1), painted(180.0))], "");
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[1], rects[2]), ((0.0, 0.0, 300.0, 30.0), (0.0, 0.0, 300.0, 100.0)));
    // `nowrap`: one row of columns 100 high, the content in two more beside it.
    let (mut page, _) = document();
    let container = with(columns_of_count(2), 2, 100.0, multicol_flags::WRAP_NOWRAP, 0.0);
    let ids = apply(&mut page, &[insert(None, root.clone()), insert(Some(0), container), insert(Some(1), painted(400.0))], "");
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[1], rects[2]), ((0.0, 0.0, 300.0, 100.0), (0.0, 0.0, 612.0, 100.0)));
    // Six blocks as high as the columns in rows of three, one in each column.
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root), insert(Some(0), with(columns_of_count(3), 3, 60.0, 0, 10.0))];
    operations.extend((0..6).map(|_| insert(Some(1), painted(60.0))));
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 300.0, 130.0));
    let placed: Vec<_> = [0.0, 70.0].iter().flat_map(|&y| [0.0, 104.0, 208.0].map(|x| (x, y, 92.0, 60.0))).collect();
    assert_eq!(rects[2..], placed);
}

/// An absolute box whose containing block the columns split is broken between them on its own, from where the single
/// column put it (CSS Fragmentation 3, as Blink lays out a fragmentation context's absolute boxes in its
/// fragmentainers; WPT css-break `out-of-flow-in-multicolumn-002`): in two columns 25 wide and 100 high filled in turn,
/// an absolute box 5 by 10 at the top of a relative block holds a child 25 by 400, which runs on into two columns past
/// the container's (the union of its fragments 100 by 100); the absolute box stays 5 by 10, the block 140 high after
/// the relative one is in the first two columns. Without it the child stays 25 by 400 in the first column; so does
/// that child when it is absolute too, broken after the box that laid it out (`-022`). An empty
/// absolute box 30 high, 80 below the top of a block 90 high, is cut as an empty block is (`-001`): 20 at the first
/// column's end, 10 at the second's top, with `break-inside: avoid` or `break-before: column` too (`-004`).
#[test]
fn an_absolute_box_is_broken_between_columns_on_its_own() {
    use crate::flex::{Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(50.0, 100.0);
    container.layout.column_gap = Length::Points(0.0);
    container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut holder = column_block(None);
    holder.layout.width = Length::Points(30.0);
    holder.layout.position = Position::Relative;
    let mut absolute = sized(5.0, 10.0);
    absolute.layout.display = Display::Block;
    absolute.layout.position = Position::Absolute;
    let mut after = column_block(Some(140.0));
    after.layout.width = Length::Points(20.0);
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), container.clone()),
        insert(Some(1), holder.clone()),
        insert(Some(2), absolute.clone()),
        insert(Some(3), static_block(25.0, 400.0)),
        insert(Some(1), after),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[1..], [(0.0, 0.0, 50.0, 100.0), (0.0, 0.0, 30.0, 0.0), (0.0, 0.0, 5.0, 10.0), (0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 45.0, 100.0)]);
    // The child absolute too, laid out by the absolute box: broken after it, in its columns (`-022`).
    let mut inner = static_block(25.0, 400.0);
    inner.layout.position = Position::Absolute;
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), container.clone()),
        insert(Some(1), holder),
        insert(Some(2), absolute),
        insert(Some(3), inner),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[3..], [(0.0, 0.0, 5.0, 10.0), (0.0, 0.0, 100.0, 100.0)]);
    // 80 below the top of a block 90 high: cut at the first column's end.
    let mut tall = column_block(Some(90.0));
    tall.layout.position = Position::Relative;
    let mut low = sized(10.0, 30.0);
    low.layout.display = Display::Block;
    low.layout.position = Position::Absolute;
    low.layout.inset.top = Length::Points(80.0);
    // `break-inside: avoid` and `break-before: column` do not apply to it (`-004`): cut there all the same.
    for flags in [0, multicol_flags::AVOID_BREAK_INSIDE, multicol_flags::BREAK_BEFORE] {
        let mut low = low.clone();
        low.multicol = (flags != 0).then_some(Multicol { flags, ..Multicol::default() });
        let (mut page, _) = document();
        let operations = [insert(None, root.clone()), insert(Some(0), container.clone()), insert(Some(1), tall.clone()), insert(Some(2), low)];
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        assert_eq!(rects[2..], [(0.0, 0.0, 25.0, 90.0), (0.0, 0.0, 35.0, 100.0)], "{flags}");
    }
}

/// A split box's own height past its content is broken between the columns as an empty block's is (Blink fragments a
/// block's block size; WPT css-break `flexbox/single-line-column-flex-fragmentation-005`): a block 400 high around an
/// empty child, in four columns 25 wide and 100 high filled in turn, is in all four (the union of its fragments 100 by
/// 100), not 400 high in the first; so is a column flex container, and a block after it goes on in a fifth column.
#[test]
fn a_split_box_s_own_height_runs_on_into_the_next_columns() {
    use crate::flex::{Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(100.0, 100.0);
    container.layout.column_gap = Length::Points(0.0);
    container.multicol = Some(Multicol { count: 4, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut flex = column_block(Some(400.0));
    flex.layout.display = Display::Flex;
    flex.layout.direction = crate::flex::FlexDirection::Column;
    for tall in [column_block(Some(400.0)), flex] {
        let (mut page, _) = document();
        let operations = [
            insert(None, root.clone()),
            insert(Some(0), container.clone()),
            insert(Some(1), tall),
            insert(Some(2), static_block(25.0, 0.0)),
            insert(Some(1), column_block(Some(10.0))),
        ];
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        assert_eq!(rects[1..], [(0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 25.0, 0.0), (100.0, 0.0, 25.0, 10.0)]);
    }
}

/// A float alone in its band moves between columns as a block does (CSS Fragmentation 3; WPT css-break `float-000`,
/// `float-001`): in two columns 50 wide and 150 high, a float 100 high that avoids breaks after a block 100 high goes to
/// the second column's top and the empty float after it below it, its child pulled up 40 with it; in columns 100 high,
/// a float 200 high is broken in both, the empty float cleared after it at the second's end.
#[test]
fn a_float_alone_in_its_band_moves_between_columns() {
    use crate::flex::{Clear, Float, Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let float_of = |height: f64, flags: u32| {
        let mut float = static_block(50.0, height);
        float.layout.float = Float::Left;
        float.multicol = (flags != 0).then_some(Multicol { flags, ..Multicol::default() });
        float
    };
    let mut pulled = column_block(Some(40.0));
    pulled.layout.margin.top = Length::Points(-40.0);
    for (height, first, avoid) in [(150.0, Some(100.0), multicol_flags::AVOID_BREAK_INSIDE), (100.0, None, 0)] {
        let mut container = static_block(100.0, height);
        container.layout.column_gap = Length::Points(0.0);
        container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
        let (mut page, _) = document();
        let mut operations = vec![insert(None, root.clone()), insert(Some(0), container)];
        if let Some(first) = first {
            operations.push(insert(Some(1), column_block(Some(first))));
        }
        let tall = operations.len();
        operations.push(insert(Some(1), float_of(if first.is_some() { 100.0 } else { 200.0 }, avoid)));
        operations.push(insert(Some(tall), column_block(Some(if first.is_some() { 60.0 } else { 160.0 }))));
        let mut empty = float_of(0.0, 0);
        empty.layout.clear = Clear::Left;
        operations.push(insert(Some(1), empty));
        operations.push(insert(Some(tall + 2), pulled.clone()));
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        if first.is_some() {
            assert_eq!(rects[2..], [(0.0, 0.0, 50.0, 100.0), (50.0, 0.0, 50.0, 100.0), (50.0, 0.0, 50.0, 60.0), (50.0, 100.0, 50.0, 0.0), (50.0, 60.0, 50.0, 40.0)]);
        } else {
            assert_eq!(rects[2..], [(0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 100.0, 100.0), (50.0, 100.0, 50.0, 0.0), (50.0, 60.0, 50.0, 40.0)]);
        }
    }
}

/// Blink 158 breaks a flex line's items side by side, each from the line's top, and goes on below the one that ends
/// lowest (`FlexLayoutAlgorithm`; WPT css-break `flexbox/multi-line-row-flex-fragmentation-001`, `-007`): in four
/// columns 25 wide and 100 high, items 250 and 150 high of a row flex container are in three columns and in two, the
/// container in three, a block after it at 50 in the third; an item grows when its child moves to the next column (two
/// columns 50 wide: a block 100 high after one 20 high, in a line below one 20 high, goes to the second, the item from
/// the first's top to the second's end); a line whose item would break before its first piece moves to the next
/// column whole (a scroll container 50 high in a line at 70: both items at the second's top); and an item of a definite
/// height keeps it when its content moves on, as Blink's fragments consume a box's block size.
#[test]
fn a_flex_line_s_items_are_broken_side_by_side() {
    use crate::flex::{FlexWrap, Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(100.0, 100.0);
    container.layout.column_gap = Length::Points(0.0);
    let mut flex = column_block(None);
    flex.layout.display = Display::Flex;
    // One line: the items in parallel, the next block below the lower.
    container.multicol = Some(Multicol { count: 4, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), container.clone()),
        insert(Some(1), flex.clone()),
        insert(Some(2), static_block(10.0, 250.0)),
        insert(Some(2), static_block(10.0, 150.0)),
        insert(Some(1), column_block(Some(10.0))),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[2..], [(0.0, 0.0, 75.0, 100.0), (0.0, 0.0, 60.0, 100.0), (10.0, 0.0, 35.0, 100.0), (50.0, 50.0, 25.0, 10.0)]);
    // Two lines: the second's item grows as its child moves on.
    container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    flex.layout.wrap = FlexWrap::Wrap;
    let mut monolithic = static_block(50.0, 100.0);
    monolithic.layout.overflow = Overflow::Hidden;
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), container.clone()),
        insert(Some(1), flex.clone()),
        insert(Some(2), static_block(50.0, 20.0)),
        insert(Some(2), column_block(None)),
        insert(Some(4), column_block(Some(20.0))),
        insert(Some(4), monolithic.clone()),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[2..], [(0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 50.0, 20.0), (0.0, 0.0, 100.0, 100.0), (0.0, 20.0, 50.0, 20.0), (50.0, 0.0, 50.0, 100.0)]);
    // A line that would break before an item's first piece: moved whole.
    monolithic.layout.height = Length::Points(50.0);
    monolithic.layout.width = Length::Points(25.0);
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), container.clone()),
        insert(Some(1), flex),
        insert(Some(2), static_block(50.0, 70.0)),
        insert(Some(2), monolithic),
        insert(Some(2), static_block(25.0, 10.0)),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[2..], [(0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 50.0, 70.0), (50.0, 0.0, 25.0, 50.0), (75.0, 0.0, 25.0, 10.0)]);
    // An item 150 high whose second child moves on: still 150 high (100 in the first column, 50 in the second), its
    // child overflowing it, the block after its line at 50 in the second column.
    let mut tall = column_block(Some(150.0));
    tall.layout.width = Length::Points(50.0);
    let mut child = static_block(50.0, 60.0);
    child.layout.overflow = Overflow::Hidden;
    let mut flex = column_block(None);
    flex.layout.display = Display::Flex;
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), container.clone()),
        insert(Some(1), flex),
        insert(Some(2), tall),
        insert(Some(3), child.clone()),
        insert(Some(3), child),
        insert(Some(1), column_block(Some(10.0))),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[3..], [(0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 50.0, 60.0), (50.0, 0.0, 50.0, 60.0), (50.0, 50.0, 50.0, 10.0)]);
}

/// A flex item's block-end margin is placed with it, as Blink places an item, not truncated at a break as a block's:
/// an item 50 high with 10 below it, 40 down in columns 90 high, does not fit there, and its line goes to the next
/// column (WPT css-break `flexbox/increase-fragmentainer-size-flex-item-trailing-margin`); at a column's top, where it
/// cannot move, its margin overflows the column with the container, 200 high there, and the block after it is at the
/// next column's top (`flexbox/single-line-row-flex-fragmentation-040`).
#[test]
fn a_flex_item_s_end_margin_is_placed_with_it_between_columns() {
    use crate::flex::{Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(100.0, 90.0);
    container.layout.column_gap = Length::Points(0.0);
    container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut flex = column_block(None);
    flex.layout.display = Display::Flex;
    let mut item = static_block(50.0, 50.0);
    item.layout.margin.bottom = Length::Points(10.0);
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), container.clone()),
        insert(Some(1), column_block(Some(40.0))),
        insert(Some(1), flex.clone()),
        insert(Some(3), item),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[3..], [(50.0, 0.0, 50.0, 60.0), (50.0, 0.0, 50.0, 50.0)]);
    container.layout.height = Length::Points(100.0);
    let mut item = column_block(None);
    item.layout.margin.bottom = Length::Points(150.0);
    let (mut page, _) = document();
    let operations = [
        insert(None, root),
        insert(Some(0), container),
        insert(Some(1), flex),
        insert(Some(2), item),
        insert(Some(3), static_block(50.0, 50.0)),
        insert(Some(1), static_block(50.0, 100.0)),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[2..], [(0.0, 0.0, 50.0, 200.0), (0.0, 0.0, 50.0, 50.0), (0.0, 0.0, 50.0, 50.0), (50.0, 0.0, 50.0, 100.0)]);
}

/// A row flex container whose items are not laid out in their order (`order`: the first item on the second line) is
/// kept whole, not broken from its first item with the line above it as a flow of the same set, drawn above its column
/// (WPT css-break `grid/grid-item-fragmentation-002`, a grid item placed in an earlier row).
#[test]
fn items_out_of_their_order_keep_their_container_whole_in_columns() {
    use crate::flex::{FlexWrap, Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(100.0, 100.0);
    container.layout.column_gap = Length::Points(0.0);
    container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut flex = column_block(None);
    flex.layout.display = Display::Flex;
    flex.layout.wrap = FlexWrap::Wrap;
    let mut later = static_block(50.0, 150.0);
    later.layout.order = 1;
    let (mut page, _) = document();
    let operations = [
        insert(None, root),
        insert(Some(0), container),
        insert(Some(1), flex),
        insert(Some(2), later),
        insert(Some(2), static_block(50.0, 50.0)),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[2..], [(0.0, 0.0, 50.0, 200.0), (0.0, 50.0, 50.0, 150.0), (0.0, 0.0, 50.0, 50.0)]);
}

/// Blink 158 breaks a table between its rows and inside its cells (`TableLayoutAlgorithm`; WPT css-break
/// `table/break-avoidance-001`, `table/table-cell-expansion-001`): in two columns 100 high, a row whose cell holds a
/// scroll container 60 high does not fit under one 60 high and goes to the second column whole; a cell of two of them
/// is broken between them, the second in the second column, the cell, its row and its table in both.
#[test]
fn a_table_is_broken_between_its_rows_and_inside_its_cells() {
    use crate::flex::{Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(100.0, 100.0);
    container.layout.column_gap = Length::Points(0.0);
    container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut block = static_block(50.0, 60.0);
    block.layout.overflow = Overflow::Hidden;
    let part = |display: Display| {
        let mut style = Style::default();
        style.layout.display = display;
        style
    };
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), container.clone()),
        insert(Some(1), part(Display::Table)),
        insert(Some(2), part(Display::TableRow)),
        insert(Some(3), part(Display::TableCell)),
        insert(Some(4), block.clone()),
        insert(Some(2), part(Display::TableRow)),
        insert(Some(6), part(Display::TableCell)),
        insert(Some(7), block.clone()),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[2], (0.0, 0.0, 100.0, 100.0), "{rects:?}");
    assert_eq!(rects[3..6], [(0.0, 0.0, 50.0, 60.0); 3], "{rects:?}");
    assert_eq!(rects[6..], [(50.0, 0.0, 50.0, 60.0); 3], "{rects:?}");
    let (mut page, _) = document();
    let operations = [
        insert(None, root),
        insert(Some(0), container),
        insert(Some(1), part(Display::Table)),
        insert(Some(2), part(Display::TableRow)),
        insert(Some(3), part(Display::TableCell)),
        insert(Some(4), block.clone()),
        insert(Some(4), block.clone()),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[2..], [(0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 100.0, 100.0), (0.0, 0.0, 50.0, 60.0), (50.0, 0.0, 50.0, 60.0)], "{rects:?}");
}

/// `break-before` and `break-after: avoid` between columns (document ABI 50): Blink 158 breaks at the latest earlier
/// break nothing asks to avoid (WPT css-break `break-between-avoid-000`, `-009`, `flexbox/single-line-row-flex-
/// fragmentation-019`). In two columns 160 high, of four blocks 50 high kept whole, the fourth with `break-before: avoid`
/// goes on with the third; with `break-after: avoid` on the second too, the second goes with them; when each break
/// before the fourth is to avoid, it breaks before the fourth all the same. A box kept whole (`break-inside: avoid`)
/// carries its first child's `break-before: avoid`. A flex line whose second item has `break-before: avoid`, at a column's
/// end after two blocks, takes the second block along to the next column; a flex line before a block with
/// `break-before: avoid` goes with it.
#[test]
fn breaks_to_avoid_go_before_an_earlier_piece() {
    use crate::flex::{Multicol, multicol_flags};
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(100.0, 160.0);
    container.layout.column_gap = Length::Points(0.0);
    container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let square = |flags: u32| {
        let mut block = static_block(50.0, 50.0);
        block.multicol = Some(Multicol { flags: multicol_flags::AVOID_BREAK_INSIDE | flags, ..Multicol::default() });
        block
    };
    let (before, after) = (multicol_flags::AVOID_BREAK_BEFORE, multicol_flags::AVOID_BREAK_AFTER);
    let cases: [([u32; 4], [(f64, f64); 4]); 4] = [
        ([0, 0, 0, 0], [(0.0, 0.0), (0.0, 50.0), (0.0, 100.0), (50.0, 0.0)]),
        ([0, 0, 0, before], [(0.0, 0.0), (0.0, 50.0), (50.0, 0.0), (50.0, 50.0)]),
        ([0, after, 0, before], [(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (50.0, 100.0)]),
        ([after, after, before, before], [(0.0, 0.0), (0.0, 50.0), (0.0, 100.0), (50.0, 0.0)]),
    ];
    for (flags, expected) in cases {
        let (mut page, _) = document();
        let mut operations = vec![insert(None, root.clone()), insert(Some(0), container.clone())];
        operations.extend(flags.iter().map(|&flags| insert(Some(1), square(flags))));
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        let got: Vec<(f64, f64)> = rects[2..].iter().map(|rect| (rect.0, rect.1)).collect();
        assert_eq!(got, expected, "{flags:?}: {rects:?}");
    }
    // Carried by a box kept whole from its first child.
    let mut whole = column_block(None);
    whole.multicol = Some(Multicol { flags: multicol_flags::AVOID_BREAK_INSIDE, ..Multicol::default() });
    let mut first = static_block(50.0, 50.0);
    first.multicol = Some(Multicol { flags: before, ..Multicol::default() });
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), container.clone()),
        insert(Some(1), square(0)),
        insert(Some(1), square(0)),
        insert(Some(1), square(0)),
        insert(Some(1), whole),
        insert(Some(5), first),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[4].0, rects[4].1, rects[5].0, rects[5].1), (50.0, 0.0, 50.0, 50.0), "{rects:?}");
    // A flex line's item's, carried by the line.
    let mut flex = column_block(None);
    flex.layout.display = Display::Flex;
    let mut avoided = static_block(25.0, 50.0);
    avoided.multicol = Some(Multicol { flags: before, ..Multicol::default() });
    let mut short = container.clone();
    short.layout.height = Length::Points(100.0);
    let (mut page, _) = document();
    let operations = [
        insert(None, root.clone()),
        insert(Some(0), short.clone()),
        insert(Some(1), square(0)),
        insert(Some(1), square(0)),
        insert(Some(1), flex),
        insert(Some(4), static_block(25.0, 50.0)),
        insert(Some(4), avoided),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[3..], [(50.0, 0.0, 50.0, 50.0), (50.0, 50.0, 50.0, 50.0), (50.0, 50.0, 25.0, 50.0), (75.0, 50.0, 25.0, 50.0)], "{rects:?}");
    // Before a flex line filled in the column already: it is filled again in the next one (WPT css-break
    // `table/break-avoidance-001`, a table row's).
    let mut line = column_block(None);
    line.layout.display = Display::Flex;
    let (mut page, _) = document();
    let operations = [
        insert(None, root),
        insert(Some(0), short),
        insert(Some(1), square(0)),
        insert(Some(1), line),
        insert(Some(3), static_block(25.0, 50.0)),
        insert(Some(3), static_block(25.0, 50.0)),
        insert(Some(1), square(before)),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    let expected = [(0.0, 0.0, 50.0, 50.0), (50.0, 0.0, 50.0, 50.0), (50.0, 0.0, 25.0, 50.0), (75.0, 0.0, 25.0, 50.0), (50.0, 50.0, 50.0, 50.0)];
    assert_eq!(rects[2..], expected, "{rects:?}");
}

/// Audit of multicol step 2c, C2: a box is painted with its own fragments only. An empty record's layout identity
/// starts where the list of children ends, and so did the next one the columns gave a cut box: a red block 10 high
/// after an empty block cut in two was filled with that block's two fragments, outside the container. In two columns:
/// that case, a split box with a border before the red block, and the case again after an incremental layout of the
/// same era (the cut block made 4 high, so that the red one is cut instead). Each fails without the entry
/// `place_pieces` puts first.
#[test]
fn fragments_belong_to_their_own_box_only() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let painted = |mut style: Style, rgba: u32| {
        style.rgba = rgba;
        style
    };
    // A cut empty block, then the red one.
    let (mut page, _) = document();
    let operations = [
        insert(None, root),
        insert(Some(0), columns_of_count(2)),
        insert(Some(1), painted(column_block(Some(100.0)), 0xcccc_ccff)),
        insert(Some(1), painted(column_block(Some(10.0)), 0xff00_00ff)),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(fills_of_node(&page, ids[3]), [rects[3]], "after a cut block");
    assert_eq!(fills_of_node(&page, ids[2]).len(), 2);
    // The same era, laid out again: the first block whole, the red one cut.
    let era = page.engine.era();
    let mut shorter = painted(column_block(Some(4.0)), 0xcccc_ccff);
    shorter.layout.height = Length::Points(4.0);
    apply(&mut page, &[patch(ids[2], fields::HEIGHT, shorter)], "");
    assert_eq!(page.engine.era(), era);
    let rects = rects_of(&page, &ids);
    assert_eq!(fills_of_node(&page, ids[2]), [rects[2]], "after an incremental layout");
    // A split box with a border, then the red block.
    let (mut page, _) = document();
    let mut boxed = painted(column_block(None), 0xcccc_ccff);
    (boxed.layout.border, boxed.border_rgba) = (Edges::all(2.0), INK);
    let operations = [
        insert(None, root),
        insert(Some(0), columns_of_count(2)),
        insert(Some(1), boxed),
        insert(Some(2), column_block(Some(40.0))),
        insert(Some(2), column_block(Some(40.0))),
        insert(Some(1), painted(column_block(Some(10.0)), 0xff00_00ff)),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(fills_of_node(&page, ids[5]), [rects[5]], "after a split box");
}

/// Audit of multicol step 2c, C3: past the display list's budget of fragments (four for each node and 256), a box is
/// drawn once over the union of its fragments, not left out. A container of ten columns 10 high, filled in turn,
/// holds 300 grey blocks 100 high, each cut into ten (3 000 fragments, past the budget of the 303 nodes), then a red
/// block 100 high with a border of 3, cut into ten too: past the budget, it is filled and bordered once, over its box. A box with more fragments than the whole budget is drawn once too.
#[test]
fn past_the_fragment_budget_a_box_is_drawn_once_over_its_union() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut sequential = columns_of_count(10);
    sequential.layout.height = Length::Points(10.0);
    let multicol = crate::flex::Multicol { count: 10, flags: crate::flex::multicol_flags::FILL_AUTO, ..crate::flex::Multicol::default() };
    sequential.multicol = Some(multicol);
    let mut red = column_block(Some(100.0));
    (red.rgba, red.border_rgba, red.layout.border) = (0xff00_00ff, INK, Edges::all(3.0));
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root), insert(Some(0), sequential)];
    for _ in 0..300 {
        let mut grey = column_block(Some(100.0));
        grey.rgba = 0xcccc_ccff;
        operations.push(insert(Some(1), grey));
    }
    operations.push(insert(Some(1), red));
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    let budget = 4 * operations.len() + 256;
    let grey: usize = ids[2..302].iter().map(|&id| fills_of_node(&page, id).len()).sum();
    assert!(grey > budget && grey <= budget + 300, "{grey} grey fills, budget {budget}");
    let red = ids[ids.len() - 1];
    assert_eq!(fills_of_node(&page, red), [rects[rects.len() - 1]]);
    let borders = page
        .display_list()
        .commands
        .iter()
        .filter(|command| {
            matches!(command, PaintCommand::Border { node, widths, .. } if *node == red && widths.top == 3.0 && widths.bottom == 3.0)
        })
        .count();
    assert_eq!(borders, 1);
    // One block with more fragments than the budget: once.
    let mut root = sized(1024.0, 600.0);
    root.layout.display = Display::Block;
    let mut hostile = columns_of_count(crate::flex::Multicol::MAX_COUNT);
    hostile.layout.width = Length::Points(1024.0);
    hostile.layout.column_gap = Length::Points(0.0);
    let mut grey = column_block(Some(1e4));
    grey.rgba = 0xcccc_ccff;
    let (mut page, _) = document();
    let ids = apply(&mut page, &[insert(None, root), insert(Some(0), hostile), insert(Some(1), grey)], "");
    assert_eq!(fills_of_node(&page, ids[2]), [rects_of(&page, &ids)[2]]);
}

/// Spanners deeper than the container's children (`column-span: all` in the blocks the columns split), as Edge 158
/// lays them out (probed on 2026-11-25 with `getClientRects`, three columns 92 wide 12 apart in 300, empty blocks 20
/// high cut at the columns' ends, spanners 30 high). The spanner goes across the content box, whatever the padding of
/// the blocks it is in; each of them is split around it, in the row before and the row after, its block-end border
/// and padding in the last; its fragment before the spanner ends with its content there, not at the row's end. A box
/// with `overflow: hidden` or a `flow-root` lets no spanner through.
#[test]
fn nested_spanners_split_the_blocks_around_them_as_edge_does() {
    use crate::flex::{Multicol, multicol_flags};
    let root = || {
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        root
    };
    let spanner = |top: f64, bottom: f64| {
        let mut spanner = column_block(Some(30.0));
        (spanner.layout.margin.top, spanner.layout.margin.bottom) = (Length::Points(top), Length::Points(bottom));
        spanner.multicol = Some(Multicol { flags: multicol_flags::SPAN_ALL, ..Multicol::default() });
        spanner
    };
    let b = || column_block(Some(20.0));
    let decorated = |mut style: Style, border: Edges, padding: EdgeLengths| {
        (style.layout.border, style.layout.padding, style.layout.box_sizing) = (border, padding, BoxSizing::ContentBox);
        (style.rgba, style.border_rgba) = (0xcccc_ccff, INK);
        style
    };
    let borders_of = |page: &UiDocument, node: NodeId| -> Vec<(f64, f64)> {
        page.display_list()
            .commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Border { node: of, widths, .. } if of == node => Some((widths.top, widths.bottom)),
                _ => None,
            })
            .collect()
    };
    let (h20, h65, h40, h44) = (20.0, 21.671_875, 13.343_75, 14.671_875);

    // n1: a block of three blocks, a spanner, three blocks; a block after it. Rows 20 and 26.67 high.
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root()), insert(Some(0), columns_of_count(3)), insert(Some(1), column_block(None))];
    operations.extend([insert(Some(2), b()), insert(Some(2), b()), insert(Some(2), b()), insert(Some(2), spanner(0.0, 0.0))]);
    operations.extend([insert(Some(2), b()), insert(Some(2), b()), insert(Some(2), b()), insert(Some(1), b())]);
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    let height = h20 + 30.0 + 26.671_875;
    assert_eq!((rects[1].3, rects[2]), (height, (0.0, 0.0, 300.0, height)), "n1");
    assert_eq!((rects[4], rects[6]), ((104.0, 0.0, 92.0, 20.0), (0.0, 20.0, 300.0, 30.0)), "n1");
    assert_eq!((rects[7], rects[10]), ((0.0, 50.0, 92.0, 20.0), (208.0, 56.656_25, 92.0, 20.0)), "n1");

    // n2: the same block with a border of 2 and padding of 3: its six fragments, sliced at the spanner.
    let (mut page, _) = document();
    let boxed = decorated(column_block(None), Edges::all(2.0), padding(Length::Points(3.0)));
    let mut operations = vec![insert(None, root()), insert(Some(0), columns_of_count(3)), insert(Some(1), boxed)];
    operations.extend([insert(Some(2), b()), insert(Some(2), b()), insert(Some(2), b()), insert(Some(2), spanner(0.0, 0.0))]);
    operations.extend([insert(Some(2), b()), insert(Some(2), b()), insert(Some(2), b())]);
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    let below = h65 + 30.0;
    assert_eq!((rects[1].3, rects[2]), (below + h65, (0.0, 0.0, 300.0, below + h65)), "n2");
    assert_eq!((rects[6], rects[7]), ((0.0, h65, 300.0, 30.0), (5.0, below, 82.0, 20.0)), "n2");
    let fills = [
        (0.0, 0.0, 92.0, h65),
        (104.0, 0.0, 92.0, h65),
        (208.0, 0.0, 92.0, 21.656_25),
        (0.0, below, 92.0, h65),
        (104.0, below, 92.0, h65),
        (208.0, below, 92.0, 21.656_25),
    ];
    assert_eq!(fills_of_node(&page, ids[2]), fills, "n2");
    assert_eq!(borders_of(&page, ids[2]), [(2.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 2.0)], "n2");

    // n3: two levels deep, the spanner's margins of 10 its own.
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root()), insert(Some(0), columns_of_count(3)), insert(Some(1), column_block(None))];
    operations.extend([insert(Some(2), b()), insert(Some(2), column_block(None))]);
    operations.extend([insert(Some(4), b()), insert(Some(4), spanner(10.0, 10.0)), insert(Some(4), b()), insert(Some(2), b())]);
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    let second = h40 + 10.0 + 30.0 + 10.0;
    assert_eq!((rects[1].3, rects[6]), (second + h40, (0.0, h40 + 10.0, 300.0, 30.0)), "n3");
    assert_eq!((rects[4], rects[8]), ((0.0, 0.0, 300.0, second + h40), (104.0, second, 196.0, h40)), "n3");

    // n4 and n5: in a block with `overflow: hidden`, whole in a column, or in a `flow-root`, no spanner. The
    // `flow-root` is split as a block is, what would have spanned with it (Chromium 152 splits a `flow-root` around a
    // `column-span: all` in balanced columns: WPT css-multicol `intrinsic-size-004`; 70 high in three columns).
    let flow_root = (0.0, 0.0, 300.0, 23.343_75);
    for (case, display, overflow, expected) in [
        ("n4", Display::Block, Overflow::Hidden, ((0.0, 0.0, 92.0, 70.0), (0.0, 20.0, 92.0, 30.0))),
        ("n5", Display::FlowRoot, Overflow::Visible, (flow_root, flow_root)),
    ] {
        let (mut page, _) = document();
        let mut inner = column_block(None);
        (inner.layout.display, inner.layout.overflow) = (display, overflow);
        let operations = [
            insert(None, root()),
            insert(Some(0), columns_of_count(3)),
            insert(Some(1), inner),
            insert(Some(2), b()),
            insert(Some(2), spanner(0.0, 0.0)),
            insert(Some(2), b()),
        ];
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        assert_eq!((rects[2], rects[4]), expected, "{case}");
    }

    // n6: a spanner first in a block 5 down (its margin of 4 below that): at 9; the block's bottom margin of 7 is cut
    // where the columns break, the block after it at the third column's top.
    let (mut page, _) = document();
    let mut inner = column_block(None);
    (inner.layout.margin.top, inner.layout.margin.bottom) = (Length::Points(5.0), Length::Points(7.0));
    let operations = [
        insert(None, root()),
        insert(Some(0), columns_of_count(3)),
        insert(Some(1), inner),
        insert(Some(2), spanner(4.0, 0.0)),
        insert(Some(2), b()),
        insert(Some(2), b()),
        insert(Some(1), b()),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!((rects[1].3, rects[3]), (39.0 + 22.343_75, (0.0, 9.0, 300.0, 30.0)), "n6");
    assert_eq!((rects[4], rects[6]), ((0.0, 39.0, 92.0, 20.0), (208.0, 39.0, 92.0, 20.0)), "n6");

    // n7: a spanner last in a block, a block after: rows 6.67 and 6.67 high.
    let (mut page, _) = document();
    let operations = [
        insert(None, root()),
        insert(Some(0), columns_of_count(3)),
        insert(Some(1), column_block(None)),
        insert(Some(2), b()),
        insert(Some(2), spanner(0.0, 0.0)),
        insert(Some(1), b()),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    let row = 6.671_875;
    assert_eq!((rects[1].3, rects[4], rects[5]), (2.0 * row + 30.0, (0.0, row, 300.0, 30.0), (0.0, row + 30.0, 300.0, row)), "n7");

    // n8: a block with a top border of 4 and a bottom padding of 6, a spanner last in it: the padding alone in its
    // fragment of the second row, before the block after it.
    let (mut page, _) = document();
    let below = EdgeLengths { bottom: Length::Points(6.0), ..padding(Length::Points(0.0)) };
    let boxed = decorated(column_block(None), Edges { top: 4.0, ..Edges::default() }, below);
    let operations = [
        insert(None, root()),
        insert(Some(0), columns_of_count(3)),
        insert(Some(1), boxed),
        insert(Some(2), b()),
        insert(Some(2), b()),
        insert(Some(2), spanner(0.0, 0.0)),
        insert(Some(1), b()),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    let after = h44 + 30.0;
    assert_eq!((rects[1].3, rects[5]), (after + 8.671_875, (0.0, h44, 300.0, 30.0)), "n8");
    let fills = [(0.0, 0.0, 92.0, h44), (104.0, 0.0, 92.0, h44), (208.0, 0.0, 92.0, 14.656_25), (0.0, after, 92.0, 6.0)];
    assert_eq!(fills_of_node(&page, ids[2]), fills, "n8");
    assert_eq!(borders_of(&page, ids[2]), [(4.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)], "n8");
}

/// To do 0j (Edge 158, WPT css-tables `col-definite-size-001`): an automatic table drops the columns past its last cell
/// that have neither a width nor a percentage, as Blink trims its mergeable columns: four columns `calc(100px + 1%)`
/// (a column takes such a `calc()` as `auto`) over two cells space only two columns, and the dropped columns' boxes
/// are empty at the first column's left. Columns of 100 px are kept, and so are a fixed table's.
#[test]
fn an_automatic_table_drops_its_undefined_columns_past_its_cells() {
    let (_, font) = document();
    let calc = Length::Calc { px: 100.0, percent: 1.0, nonnegative: true };
    // (column width, fixed layout, the table's width, whether the last two columns are dropped)
    for (width, fixed, table_width, dropped) in [
        (calc, false, 3.0 * 10.0 + 7.0 + 7.0, true),
        (Length::Points(100.0), false, 5.0 * 10.0 + 400.0, false),
        (calc, true, 300.0, false),
    ] {
        let mut tables = Tables::new(font, 900.0);
        let table = tables.table(0, 10.0);
        if fixed && let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.table.fixed = true;
            style.layout.width = Length::Points(300.0);
        }
        let group = tables.part(table, Display::TableColumnGroup);
        let mut columns = Vec::new();
        for _ in 0..4 {
            let column = tables.part(group, Display::TableColumn);
            if let Mutation::Insert { style, .. } = &mut tables.operations[column] {
                style.layout.width = width;
            }
            columns.push(column);
        }
        let row = tables.part(table, Display::TableRow);
        tables.cell(row, "1", 0, 0);
        tables.cell(row, "2", 0, 0);
        let (document, ids) = table_rects(&tables);
        let at = |index| rect_in(&document, &ids, index);
        assert_eq!(at(table).2, table_width, "{width:?} fixed {fixed}");
        for &column in &columns[2..] {
            let (x, _, width, height) = at(column);
            if dropped {
                assert_eq!((x, width, height), (10.0, 0.0, 0.0), "{width:?}");
            } else {
                assert!(width > 0.0 && height > 0.0, "{width:?} fixed {fixed}: {:?}", at(column));
            }
        }
    }
}

/// To do 0j: a cell's `calc(N% + 0px)` is its percentage (Blink's `%+0px` case, WPT css-tables
/// `calc-percent-plus-0px-auto`), and an automatic table is as wide as its columns' percentages ask (Blink's
/// `ComputeGridInlineMinMax`): a cell of 50% beside one of 100 px makes a table of 200 in a block. A flex item keeps its
/// max-content width (Blink measures it without them: `AllowColumnPercentages`), and a `calc()` with a length is no
/// percentage.
#[test]
fn an_automatic_table_is_as_wide_as_its_percentages_ask() {
    let (_, font) = document();
    let half = Length::Percent(50.0);
    let calc = |px: f32| Length::Calc { px, percent: 50.0, nonnegative: true };
    for (width, in_flex, table_width) in [
        (half, false, 200.0),
        (calc(0.0), false, 200.0),
        (calc(1.0), false, 108.0),
        (half, true, 108.0),
        (Length::Auto, false, 108.0),
    ] {
        let mut tables = Tables::new(font, 984.0);
        let parent = if in_flex { tables.part(0, Display::Flex) } else { 0 };
        let table = tables.table(parent, 0.0);
        let row = tables.part(table, Display::TableRow);
        let a = tables.cell(row, "x", 0, 0);
        let b = tables.cell(row, "y", 0, 0);
        for (cell, length) in [(a, width), (b, Length::Points(100.0))] {
            if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
                style.layout.width = length;
            }
        }
        let (document, ids) = table_rects(&tables);
        assert_eq!(rect_in(&document, &ids, table).2, table_width, "{width:?} in flex {in_flex}");
    }
}

/// To do 0j (Edge 158, WPT css-sizing `calc-margins-block`): without a width to resolve against, a margin's percentage
/// is 0 and its `calc()` keeps its length, as Chromium resolves it against 0: a min-content container around a block
/// whose `margin-left` is `calc(10% + 100px)` is 100 wide, and lays the block out 10% of that plus 100 = 110 from its
/// left. An inset keeps its own rule (a `calc()` with a percentage of nothing is none).
#[test]
fn a_calc_margin_keeps_its_length_in_a_min_content_width() {
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(0.0, 100.0);
    container.layout.width = Length::MinContent;
    let mut child = static_block(0.0, 0.0);
    child.layout.width = Length::Auto;
    child.layout.margin.left = Length::Calc { px: 100.0, percent: 10.0, nonnegative: false };
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), container), insert(Some(1), child)], "");
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 100.0, 100.0));
    assert_eq!((rects[2].0, rects[2].2), (110.0, 0.0));
}


/// To do 0j (Edge 158, WPT css-grid `grid-gutters-009`): a gap's `calc()` keeps its length when its percentage has
/// nothing to resolve against: an inline grid of auto size, two tracks of 90 each way, `gap: calc(20px + 5%)`, is
/// 200 x 200 (gaps of 20); its percentage alone is 0 there, as Chromium resolves gaps against an indefinite size.
#[test]
fn a_calc_gap_keeps_its_length_without_a_size() {
    use crate::retained::grid_part;
    for (gap, size) in [
        (Length::Calc { px: 20.0, percent: 5.0, nonnegative: true }, 200.0),
        (Length::Percent(5.0), 180.0),
        (Length::Points(20.0), 200.0),
    ] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut grid = grid_container(
            &mut text,
            0.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, "90px 90px"), (grid_part::TEMPLATE_ROWS, "90px 90px")],
        );
        grid.layout.width = Length::Auto;
        grid.layout.inline = true;
        (grid.layout.column_gap, grid.layout.row_gap) = (gap, gap);
        let ids = apply(&mut document, &[insert(None, root), insert(Some(0), grid)], &text);
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[1].2, rects[1].3), (size, size), "{gap:?}");
    }
}


/// To do 0j (the hosts' agent: an `rtl` line laid out at 541 was painted at 0): the painter sets a right-to-left
/// container's lines as the layout does, in its own frame then mirrored (`MirrorSink`). Two leaves `abc ` and `de` in a
/// block 600 wide are one left-to-right run at the line's right end, `abc` at 556 and `de` at 584 (where the layout
/// puts their boxes, and the order Unicode's bidi gives: neutrals between two left-to-right runs go with them); left to
/// right, at 0 and 28.
#[test]
fn right_to_left_lines_are_painted_where_they_are_laid_out() {
    use crate::retained::Strut;
    for (rtl, abc, de) in [(false, 0.0, 28.0), (true, 556.0, 584.0)] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(600.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        if rtl {
            block.layout.text_direction = crate::flex::Direction::Rtl;
        }
        let inline = |text: &mut String, words: &str| {
            let mut leaf = text_leaf(Style::default(), font, text, words);
            leaf.layout.display = Display::Block;
            leaf.layout.inline = true;
            leaf.layout.shrink = 1.0;
            leaf
        };
        let first = inline(&mut text, "abc ");
        let second = inline(&mut text, "de");
        let ids = apply(&mut document, &[insert(None, block), insert(Some(0), first), insert(Some(0), second)], &text);
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[1].0, rects[2].0), (abc, de), "rtl {rtl}: the layout");
        assert_eq!(drawn_lines(&document, ids[1]), [(abc, 0.0)], "rtl {rtl}");
        assert_eq!(drawn_lines(&document, ids[2]), [(de, 0.0)], "rtl {rtl}");
        let list = document.display_list();
        let glyphs: Vec<f64> = list.glyphs.iter().map(|glyph| glyph.x).collect();
        assert_eq!(glyphs, [abc, abc + 8.0, abc + 16.0, de, de + 8.0], "rtl {rtl}");
    }
}

/// Lengths Chromium's layout unit saturates stay within it in the core too (`LAYOUT_UNIT_MAX`), instead of passing the
/// core's coordinate limit and refusing the batch (WPT css-tables `multicol-table-crash`, CSS2 floats
/// `line-pushed-by-floats-crash`, which Edge 158 lays out): an inline 1.6e17 px above its baseline in two columns, and
/// a float of 65 535 columns 65 536 px apart (4.3e9 of gaps), as wide as that unit's largest value.
#[test]
fn saturated_lengths_lay_out_instead_of_refusing_the_batch() {
    use crate::flex::{Float, Multicol, VerticalAlign};
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut columns = static_block(300.0, 0.0);
    columns.layout.height = Length::Auto;
    columns.multicol = Some(Multicol { count: 2, ..Multicol::default() });
    let mut paragraph = static_block(0.0, 0.0);
    (paragraph.layout.width, paragraph.layout.height) = (Length::Auto, Length::Auto);
    paragraph.strut = Some(Strut { font, style: SET });
    let mut raised = text_leaf(Style::default(), font, &mut text, "foo");
    raised.layout.display = Display::Block;
    raised.layout.inline = true;
    raised.layout.shrink = 1.0;
    raised.layout.vertical_align = VerticalAlign::Length(1.6e17);
    let mut float = static_block(0.0, 10.0);
    float.layout.width = Length::Auto;
    float.layout.float = Float::Left;
    float.layout.column_gap = Length::Points(65_536.0);
    float.multicol = Some(Multicol { count: Multicol::MAX_COUNT, ..Multicol::default() });
    let revision = document.document_revision();
    let result = document.apply_batch_text(
        revision,
        &[
            insert(None, root),
            insert(Some(0), columns),
            insert(Some(1), paragraph),
            insert(Some(2), raised),
            insert(Some(0), float),
        ],
        &text,
        Some(&mut Host),
    );
    let ids: Vec<NodeId> = result.expect("laid out, not refused").inserted_ids.into_iter().flatten().collect();
    let rects = rects_of(&document, &ids);
    assert!(rects.iter().all(|rect| [rect.0, rect.1, rect.2, rect.3].iter().all(|value| value.is_finite())));
    assert_eq!(rects[4].2, crate::flex::LAYOUT_UNIT_MAX);
}

/// Z0 (the verifier of 2026-11-25, critical; on main since 86db62f): content taller than the core's coordinates in
/// columns ends in bounded time, laid out or refused with `GeometryLimit`, in a debug build as in release. Three
/// bordered blocks 3e17 px high in two columns (64ths past `u64`: the balancing search went on forever in release, and
/// overflowed in debug), 2.88e17 in three, 1e300 and `f64::MAX` in two (past `f32`'s range, infinite to the columns'
/// part sizes); a table of three rows 1e300 high and a flex row of items 1e300 wide spread apart (their 64ths summed
/// past `i64`); and two lines in three columns, one raised by `vertical-align: 1e39px`.
#[test]
fn z0_content_past_the_core_s_coordinates_ends_in_bounded_time() {
    use crate::flex::{Multicol, VerticalAlign};
    use crate::retained::Strut;
    let ended = |result: Result<crate::retained::BatchResult, RetainedError>, document: &UiDocument, label: &str| match result {
        Ok(result) => {
            let ids: Vec<NodeId> = result.inserted_ids.into_iter().flatten().collect();
            let rects = rects_of(document, &ids);
            assert!(rects.iter().all(|r| [r.0, r.1, r.2, r.3].iter().all(|value| value.is_finite())), "{label}");
        }
        Err(error) => assert_eq!(error, RetainedError::GeometryLimit, "{label}"),
    };
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    for (height, count) in [(3e17, 2u32), (2.88e17, 3), (1e300, 2), (f64::MAX, 2), (1e39, 3)] {
        let (mut document, _) = document();
        let mut columns = static_block(300.0, 0.0);
        columns.layout.height = Length::Auto;
        columns.multicol = Some(Multicol { count, ..Multicol::default() });
        let mut operations = vec![insert(None, root), insert(Some(0), columns)];
        for _ in 0..3 {
            let mut block = static_block(0.0, height);
            block.layout.width = Length::Auto;
            (block.layout.border, block.border_rgba) = (edges(1.0), INK);
            operations.push(insert(Some(1), block));
        }
        let started = std::time::Instant::now();
        let revision = document.document_revision();
        let result = document.apply_batch_text(revision, &operations, "", Some(&mut Host));
        assert!(started.elapsed().as_secs() < 5, "{height} in {count}: {:?}", started.elapsed());
        ended(result, &document, &format!("{height} in {count}"));
    }
    // A table of three rows 1e300 high, and one 1e300 wide of three cells as wide; a flex row of three items 1e300
    // wide spread apart, and one 1e300 wide spreading three items 10 px wide (its free space past `i64` in 64ths).
    for case in ["table", "wide table", "flex", "wide flex"] {
        let (mut document, _) = document();
        let mut operations = vec![insert(None, root)];
        let mut container = static_block(300.0, 0.0);
        container.layout.height = Length::Auto;
        let wide = case.starts_with("wide");
        if wide {
            container.layout.width = Length::Points(1e300);
        }
        if case.ends_with("table") {
            container.layout.display = Display::Table;
            operations.push(insert(Some(0), container));
            for _ in 0..if wide { 1 } else { 3 } {
                let mut row = sized(0.0, if wide { 10.0 } else { 1e300 });
                (row.layout.display, row.layout.width) = (Display::TableRow, Length::Auto);
                let at = operations.len();
                operations.push(insert(Some(1), row));
                for _ in 0..if wide { 3 } else { 1 } {
                    let mut cell = sized(if wide { 1e300 } else { 10.0 }, 10.0);
                    cell.layout.display = Display::TableCell;
                    operations.push(insert(Some(at), cell));
                }
            }
        } else {
            container.layout.display = Display::Flex;
            container.layout.justify_content = crate::flex::JustifyContent::SpaceBetween;
            operations.push(insert(Some(0), container));
            for _ in 0..3 {
                operations.push(insert(Some(1), sized(if wide { 10.0 } else { 1e300 }, 10.0)));
            }
        }
        let started = std::time::Instant::now();
        let revision = document.document_revision();
        let result = document.apply_batch_text(revision, &operations, "", Some(&mut Host));
        assert!(started.elapsed().as_secs() < 5, "{case}: {:?}", started.elapsed());
        ended(result, &document, case);
    }
    // Two lines in three columns, one raised 1e39 px (past `f32`'s range).
    let (mut document, font) = document();
    let mut text = String::new();
    let mut columns = static_block(300.0, 0.0);
    columns.layout.height = Length::Auto;
    columns.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    let (paragraph, mut leaf) = column_paragraph(font, &mut text, 2);
    leaf.layout.vertical_align = VerticalAlign::Length(1e39);
    let mut strutted = paragraph;
    strutted.strut = Some(Strut { font, style: SET });
    let operations = [insert(None, root), insert(Some(0), columns), insert(Some(1), strutted), insert(Some(2), leaf)];
    let started = std::time::Instant::now();
    let revision = document.document_revision();
    let result = document.apply_batch_text(revision, &operations, &text, Some(&mut Host));
    assert!(started.elapsed().as_secs() < 5, "vertical-align: {:?}", started.elapsed());
    ended(result, &document, "vertical-align");
}

/// Z0, seeded: 300 documents of columns (two to 65 535), tables and flex rows whose boxes are drawn from 1 px to
/// `f64::MAX` high and wide, borders and padding among them, all end in bounded time, laid out with finite boxes or
/// refused with `GeometryLimit`.
#[test]
fn z0_seeded_huge_sizes_end_in_bounded_time() {
    use crate::flex::Multicol;
    let mut random = crate::flex::tests::Seeded(0x5a30);
    let huge = |random: &mut crate::flex::tests::Seeded| -> f64 {
        match random.next(0, 6) {
            0 => random.next(1, 200) as f64,
            1 => 10f64.powi(random.next(9, 40) as i32),
            2 => 10f64.powi(random.next(40, 308) as i32),
            3 => f64::MAX,
            4 => 2.88e17,
            _ => (1u64 << random.next(30, 63)) as f64,
        }
    };
    let started = std::time::Instant::now();
    for case in 0..300 {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut container = static_block(300.0, 0.0);
        container.layout.height = Length::Auto;
        let kind = random.next(0, 3);
        match kind {
            0 => {
                let count = [2, 3, 7, Multicol::MAX_COUNT][random.next(0, 4) as usize];
                container.multicol = Some(Multicol { count, ..Multicol::default() });
            }
            1 => container.layout.display = Display::Table,
            _ => {
                container.layout.display = Display::Flex;
                container.layout.justify_content = crate::flex::JustifyContent::SpaceAround;
            }
        }
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        for _ in 0..random.next(1, 8) {
            let mut child = static_block(0.0, huge(&mut random));
            child.layout.width = if kind == 2 { Length::Points(huge(&mut random)) } else { Length::Auto };
            if random.next(0, 2) == 0 {
                (child.layout.border, child.border_rgba) = (edges(1.0), INK);
                child.layout.padding = padding(Length::Points(2.0));
            }
            if kind == 1 {
                child.layout.display = Display::TableRow;
                let at = operations.len();
                operations.push(insert(Some(1), child));
                let mut cell = sized(10.0, huge(&mut random));
                cell.layout.display = Display::TableCell;
                operations.push(insert(Some(at), cell));
            } else {
                operations.push(insert(Some(1), child));
            }
        }
        let revision = document.document_revision();
        match document.apply_batch_text(revision, &operations, "", Some(&mut Host)) {
            Ok(result) => {
                let ids: Vec<NodeId> = result.inserted_ids.into_iter().flatten().collect();
                let rects = rects_of(&document, &ids);
                assert!(rects.iter().all(|r| [r.0, r.1, r.2, r.3].iter().all(|value| value.is_finite())), "case {case}");
            }
            Err(error) => assert!(
                matches!(error, RetainedError::GeometryLimit | RetainedError::WorkLimit),
                "case {case}: {error:?}"
            ),
        }
        assert!(started.elapsed().as_secs() < 30, "case {case}: {:?}", started.elapsed());
    }
}
/// The column rules the display list draws for `node`: (x, y, width, height).
fn rules_of(document: &UiDocument, node: NodeId) -> Vec<(f64, f64, f64, f64)> {
    document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::ColumnRule { node: of, rect, .. } if of == node => Some((rect.x, rect.y, rect.width, rect.height)),
            _ => None,
        })
        .collect()
}

/// A container 300 wide of `count` columns 12 apart with rules 2 wide, its height automatic.
fn ruled_columns(count: u32) -> Style {
    use crate::flex::Multicol;
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol =
        Some(Multicol { count, rule_width: 2.0, rule_rgba: 0xff00_00ff, rule_style: crate::flex::column_rule::SOLID, ..Multicol::default() });
    container
}

/// A block `height` high, auto wide, in flow; a spanner (`column-span: all`) when `span` with margins of 10.
fn flow_block(height: f64, span: bool) -> Style {
    use crate::flex::{Multicol, multicol_flags};
    let mut block = static_block(0.0, height);
    block.layout.width = Length::Auto;
    if span {
        (block.layout.margin.top, block.layout.margin.bottom) = (Length::Points(10.0), Length::Points(10.0));
        block.multicol = Some(Multicol { flags: multicol_flags::SPAN_ALL, ..Multicol::default() });
    }
    block
}

/// The probed rows (six blocks 20 high, a spanner 30 high with margins of 10, three blocks, in three columns: rows 40
/// and 20 high at 0 and 90): their rules.
const PROBED_RULES: [(f64, f64, f64, f64); 4] =
    [(97.0, 0.0, 2.0, 40.0), (201.0, 0.0, 2.0, 40.0), (97.0, 90.0, 2.0, 20.0), (201.0, 90.0, 2.0, 20.0)];

/// The probed container's operations under `parent` (operation indices from `at`): six blocks, a spanner, three blocks.
fn probed_rows(parent: usize) -> Vec<Mutation> {
    let mut operations = Vec::new();
    for index in 0..10 {
        operations.push(insert(Some(parent), flow_block(if index == 6 { 30.0 } else { 20.0 }, index == 6)));
    }
    operations
}

/// The verification of 939d3e4: a container's rows are its own. C1: an empty multi-column container last in a
/// container with spanners took its record's children for its own (an empty record's), and drew the other's rules;
/// after a refused batch, an empty root drew the rows of the refused layout. C2: an absolute container with spanners in
/// a container with spanners put its rows into the other's entry, still open; a batch refused at `DepthLimit` left an
/// entry open that every later container's rows went into. Each case draws its own rules only.
#[test]
fn column_rows_are_their_own_container_s_only() {
    // Deep trees: on a stack of the size the depth limit is held to, 1 MiB in release (the hosts' bound) and
    // 4 MiB in debug, whose frames went past a test thread's 2 MiB on main 3fdc464.
    let size = if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 };
    let worker = std::thread::Builder::new().stack_size(size).spawn(deep_column_rows_are_their_own_container_s_only).unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

fn deep_column_rows_are_their_own_container_s_only() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    // An empty container with rules, last in one with spanners: no rule of its own.
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root), insert(Some(0), ruled_columns(3))];
    operations.extend(probed_rows(1));
    operations.push(insert(Some(1), ruled_columns(2)));
    let ids = apply(&mut page, &operations, "");
    assert_eq!(rules_of(&page, ids[1]), PROBED_RULES, "with an empty container last");
    assert!(rules_of(&page, ids[12]).is_empty(), "the empty container");
    // An absolute container with spanners in one with spanners: two blocks, a spanner, two blocks, in two columns.
    let (mut page, _) = document();
    let mut outer = ruled_columns(3);
    outer.layout.position = crate::flex::Position::Relative;
    let mut operations = vec![insert(None, root), insert(Some(0), outer)];
    operations.extend(probed_rows(1));
    let mut absolute = ruled_columns(2);
    absolute.layout.position = crate::flex::Position::Absolute;
    let at = operations.len();
    operations.push(insert(Some(1), absolute));
    for index in 0..5 {
        operations.push(insert(Some(at), flow_block(20.0, index == 2)));
    }
    let ids = apply(&mut page, &operations, "");
    assert_eq!(rules_of(&page, ids[1]), PROBED_RULES, "the outer container");
    let inner = rules_of(&page, ids[at]);
    assert_eq!(inner.len(), 2, "{inner:?}");
    assert!(inner.iter().all(|rule| rule.3 == 20.0), "{inner:?}");
    // An empty root container with rules, then a refused batch that fills it with rows: no rule before or after.
    let (mut page, _) = document();
    let ids = apply(&mut page, &[insert(None, ruled_columns(3))], "");
    let mut operations = probed_rows(0)
        .into_iter()
        .map(|operation| match operation {
            Mutation::Insert { style, .. } => {
                Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style }
            }
            other => other,
        })
        .collect::<Vec<_>>();
    let mut far = flow_block(20.0, false);
    far.layout.position = crate::flex::Position::Relative;
    far.layout.inset.left = Length::Points(2e9);
    operations.push(Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: far });
    let revision = page.document_revision();
    assert!(page.apply_batch_text(revision, &operations, "", Some(&mut Host)).is_err());
    assert!(rules_of(&page, ids[0]).is_empty(), "after a refused batch");
    // A batch refused at `DepthLimit` (an absolute chain too deep in the container), then the container laid out again,
    // and another container with spanners: each draws its rows' rules.
    let (mut page, _) = document();
    let mut outer = ruled_columns(3);
    outer.layout.position = crate::flex::Position::Relative;
    let mut operations = vec![insert(None, root), insert(Some(0), outer)];
    operations.extend(probed_rows(1));
    let ids = apply(&mut page, &operations, "");
    assert_eq!(rules_of(&page, ids[1]), PROBED_RULES);
    let mut deep = vec![Mutation::Insert {
        parent: Some(NodeRef::Existing(ids[1])),
        before: None,
        style: {
            let mut first = sized(10.0, 10.0);
            first.layout.position = crate::flex::Position::Absolute;
            first
        },
    }];
    for level in 0..200 {
        deep.push(insert(Some(level), sized(10.0, 10.0)));
    }
    let revision = page.document_revision();
    assert!(page.apply_batch_text(revision, &deep, "", Some(&mut Host)).is_err());
    let mut wider = ruled_columns(3);
    wider.layout.position = crate::flex::Position::Relative;
    apply(&mut page, &[patch(ids[1], fields::WIDTH, wider)], "");
    assert_eq!(rules_of(&page, ids[1]), PROBED_RULES, "after a refused batch");
    let mut operations = vec![Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: ruled_columns(3) }];
    operations.extend(probed_rows(0));
    let more = apply(&mut page, &operations, "");
    let rules: Vec<_> = rules_of(&page, more[0]).iter().map(|rule| (rule.0, rule.3)).collect();
    assert_eq!(rules, [(97.0, 40.0), (201.0, 40.0), (97.0, 20.0), (201.0, 20.0)], "another container");
}

/// The verification of 939d3e4, C3: a relative spanner moves alone (CSS 2.1 §9.4.3, as Edge does): `top: 1000px` left
/// the spanner where the rows put it and moved the next row 1 000 px up; `top: -1e6` made it 333 353 px high. The
/// probed rows, the spanner offset by 1 000 and by -1e6: the container 110 high, the next row at 90 all the same.
#[test]
fn a_relative_spanner_moves_alone() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    for offset in [0.0, 1000.0, -1e6] {
        let (mut page, _) = document();
        let mut operations = vec![insert(None, root), insert(Some(0), ruled_columns(3))];
        operations.extend(probed_rows(1));
        if let Mutation::Insert { style, .. } = &mut operations[8] {
            style.layout.position = crate::flex::Position::Relative;
            style.layout.inset.top = Length::Points(offset);
        }
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        assert_eq!((rects[1].3, rects[8].1, rects[9].1), (110.0, 50.0 + offset, 90.0), "{offset}");
        assert_eq!(rules_of(&page, ids[1]), PROBED_RULES, "{offset}");
    }
}

/// The verification of 939d3e4, C4: only a container's in-flow block children span its columns. A spanner floated,
/// absolute, or not displayed (an inline-block makes the content inline: one column; a grandchild spans,
/// `nested_spanners_split_the_blocks_around_them_as_edge_does`), among six blocks 20 high in three columns: one row 40
/// high, its two rules as tall; the spanner where it would be without the flag. Then a container that `column-fill:
/// auto` makes 50 high, a spanner 40 high (with its margins, past the height): the last row 0 high, no rule taller
/// than its row or negative.
#[test]
fn spanners_are_in_flow_block_children_only() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    for case in ["float", "absolute", "none"] {
        let (mut page, _) = document();
        let mut operations = vec![insert(None, root), insert(Some(0), ruled_columns(3))];
        for _ in 0..6 {
            operations.push(insert(Some(1), flow_block(20.0, false)));
        }
        let mut spanner = flow_block(30.0, true);
        match case {
            "float" => spanner.layout.float = crate::flex::Float::Left,
            "absolute" => spanner.layout.position = crate::flex::Position::Absolute,
            "inline-block" => (spanner.layout.display, spanner.layout.inline) = (Display::FlowRoot, true),
            "none" => spanner.layout.display = Display::None,
            _ => {}
        }
        if case == "grandchild" {
            operations.push(insert(Some(2), spanner));
        } else {
            operations.push(insert(Some(1), spanner));
        }
        let ids = apply(&mut page, &operations, "");
        let rules = rules_of(&page, ids[1]);
        let height = rects_of(&page, &ids)[1].3;
        assert!(!rules.is_empty() && rules.iter().all(|rule| rule.1 == 0.0 && rule.3 == height), "{case}: {rules:?}");
        assert!(rects_of(&page, &ids)[8].2 < 300.0, "{case}");
    }
    // `column-fill: auto` past its height.
    let (mut page, _) = document();
    let mut auto = ruled_columns(3);
    auto.layout.height = Length::Points(50.0);
    if let Some(multicol) = auto.multicol.as_mut() {
        multicol.flags = crate::flex::multicol_flags::FILL_AUTO;
    }
    let operations = [
        insert(None, root),
        insert(Some(0), auto),
        insert(Some(1), flow_block(20.0, false)),
        insert(Some(1), flow_block(20.0, false)),
        insert(Some(1), flow_block(40.0, true)),
        insert(Some(1), flow_block(20.0, false)),
        insert(Some(1), flow_block(20.0, false)),
    ];
    let ids = apply(&mut page, &operations, "");
    let rules = rules_of(&page, ids[1]);
    assert!(!rules.is_empty() && rules.iter().all(|rule| rule.3 >= 0.0 && rule.3.is_finite()), "{rules:?}");
}

/// The layout's era and the rows: the painter reads a container's rows from the era its layout identity is of. The
/// probed rows in a container 300 then 240 wide, 200 times, each followed by a batch refused at placement after its
/// layout ran (a box past the coordinate limit; eras end as the workspace's pools outgrow their base, also in a
/// refused batch's layout, which leaves the committed identities of an ended era: `CommittedEra`, tested on its own
/// by `the_era_before_s_painter_tables_are_read_by_its_identities`): every paint draws the committed layout's rules.
#[test]
fn column_rows_are_read_from_the_committed_layouts_era_only() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root), insert(Some(0), ruled_columns(3))];
    operations.extend(probed_rows(1));
    let ids = apply(&mut page, &operations, "");
    let style_at = |width: f64| {
        let mut style = ruled_columns(3);
        style.layout.width = Length::Points(width);
        style
    };
    apply(&mut page, &[patch(ids[1], fields::WIDTH, style_at(240.0))], "");
    let narrow = rules_of(&page, ids[1]);
    assert_ne!(narrow, PROBED_RULES);
    let first_era = page.engine.era();
    for round in 0..200 {
        let (width, rules) = if round % 2 == 0 { (300.0, PROBED_RULES.to_vec()) } else { (240.0, narrow.clone()) };
        apply(&mut page, &[patch(ids[1], fields::WIDTH, style_at(width))], "");
        assert_eq!(rules_of(&page, ids[1]), rules, "round {round}");
        let mut far = flow_block(20.0, false);
        far.layout.position = crate::flex::Position::Relative;
        far.layout.inset.left = Length::Points(2e9);
        let revision = page.document_revision();
        let other = if round % 2 == 0 { 240.0 } else { 300.0 };
        let refused = page.apply_batch_text(
            revision,
            &[patch(ids[1], fields::WIDTH, style_at(other)), patch(ids[2], fields::POSITION | fields::INSET, far)],
            "",
            Some(&mut Host),
        );
        assert!(refused.is_err());
        assert_eq!(rules_of(&page, ids[1]), rules, "round {round}, refused");
    }
    assert!(page.engine.era() > first_era);
}

/// The pre-audit of the nested spanners, S1: a spanner's width is in its block's layout, which the layout cache keeps by
/// its key; the width spanners take (`span_width`) is in that key. A container of columns 92 wide (`column-width: 92px`,
/// 12 apart) 300 wide, then 404 (four columns, still 92 wide): a spanner in a block across it, 300 then 404 wide; the
/// block's `overflow` made `hidden` (no spanner through it), then `visible` again: 92, then 404.
#[test]
fn a_spanner_s_width_follows_its_container_through_the_layout_cache() {
    use crate::flex::Multicol;
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let container_at = |width: f64| {
        let mut container = static_block(width, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(12.0);
        container.multicol = Some(Multicol { width: 92.0, ..Multicol::default() });
        container
    };
    let (mut page, _) = document();
    let operations = [
        insert(None, root),
        insert(Some(0), container_at(300.0)),
        insert(Some(1), column_block(None)),
        insert(Some(2), flow_block(20.0, false)),
        insert(Some(2), flow_block(30.0, true)),
        insert(Some(2), flow_block(20.0, false)),
    ];
    let ids = apply(&mut page, &operations, "");
    assert_eq!(rects_of(&page, &ids)[4].2, 300.0);
    apply(&mut page, &[patch(ids[1], fields::WIDTH, container_at(404.0))], "");
    assert_eq!(rects_of(&page, &ids)[4].2, 404.0, "widened");
    let mut hidden = column_block(None);
    hidden.layout.overflow = Overflow::Hidden;
    apply(&mut page, &[patch(ids[2], fields::OVERFLOW, hidden)], "");
    assert_eq!(rects_of(&page, &ids)[4].2, 92.0, "hidden");
    apply(&mut page, &[patch(ids[2], fields::OVERFLOW, column_block(None))], "");
    assert_eq!(rects_of(&page, &ids)[4].2, 404.0, "visible again");
}

/// The pre-audit of the nested spanners, S2: a box keeps a run of fragments for each row of columns it is in, at most
/// `MAX_FRAGMENT_RUNS` (64); one in more rows is drawn over the union of its fragments. 20 nested blocks with a
/// background, the deepest holding 300 spanners between empty blocks 20 high, in three columns (301 rows each block is
/// in): no run kept for them (one for each small block, cut across the columns), each filled once, over its box; with
/// 3 spanners, each block's four runs kept and its fragments filled one by one.
#[test]
fn a_box_in_many_rows_keeps_few_runs_of_fragments() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    // 63 and 64 spanners: 64 rows, the most kept, and 65 (the cap itself, in two nested blocks: within the pass's budget).
    for (spanners, depths) in [(300usize, 20usize), (3, 20), (63, 2), (64, 2)] {
        let (mut page, _) = document();
        let mut operations = vec![insert(None, root), insert(Some(0), columns_of_count(3))];
        let mut parent = 1;
        for _ in 0..depths {
            let mut block = column_block(None);
            block.rgba = 0xcccc_ccff;
            operations.push(insert(Some(parent), block));
            parent = operations.len() - 1;
        }
        for _ in 0..spanners {
            operations.push(insert(Some(parent), flow_block(20.0, false)));
            operations.push(insert(Some(parent), flow_block(30.0, true)));
        }
        operations.push(insert(Some(parent), flow_block(20.0, false)));
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        let runs = page.engine.fragment_run_count();
        for depth in 0..depths {
            let fills = fills_of_node(&page, ids[2 + depth]);
            if spanners >= 64 {
                assert_eq!(fills, [rects[2 + depth]], "depth {depth}");
            } else {
                assert!(fills.len() > 4, "depth {depth}: {fills:?}");
            }
        }
        // A run for each small block, cut across the columns; the nested blocks' none past 64 rows, one a row else.
        let nested = if spanners >= 64 { 0 } else { depths * (spanners + 1) };
        assert_eq!(runs, spanners + 1 + nested);
    }
}

/// The short check of the nested spanners, R2: the runs of fragments kept for the painter are bounded for the whole
/// document, not for each box only. Eight chains of 20 nested blocks with a background in two columns, the deepest of
/// each holding 63 spanners between 64 blocks (every block of a chain in 64 rows, just under a box's cap: 10 880 runs
/// a pass): a pass keeps at most its budget (four a node and 256), the boxes past it drawn over their union; and 40
/// changes of a height later, the era holds at most three passes' worth (it ends past two: 64 runs a box and a pass,
/// five passes an era and the committed era's copy kept 30 KB a node).
#[test]
fn the_runs_of_fragments_of_a_document_are_bounded() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root), insert(Some(0), columns_of_count(2))];
    let mut firsts = Vec::new();
    for _ in 0..8 {
        let mut parent = 1;
        for _ in 0..20 {
            let mut block = column_block(None);
            block.rgba = 0xcccc_ccff;
            operations.push(insert(Some(parent), block));
            parent = operations.len() - 1;
        }
        for _ in 0..63 {
            operations.push(insert(Some(parent), flow_block(20.0, false)));
            operations.push(insert(Some(parent), flow_block(30.0, true)));
        }
        firsts.push(operations.len());
        operations.push(insert(Some(parent), flow_block(20.0, false)));
    }
    let ids = apply(&mut page, &operations, "");
    let budget = crate::flex::pass::multicol::run_budget(page.slots.len());
    assert!(budget < 10_880, "the shape is past a pass's budget: {budget}");
    let kept = page.engine.fragment_run_count();
    assert!(kept > budget / 2 && kept <= budget, "{kept} runs in the first pass, a budget of {budget}");
    // Still painted: every block of the chains filled, by its fragments or over its box.
    // (A chain is 20 blocks, 126 children and a last one: the last chain starts at 2 + 7 * 147.)
    assert!(!fills_of_node(&page, ids[2]).is_empty() && !fills_of_node(&page, ids[2 + 7 * 147 + 19]).is_empty());
    let mut most = kept;
    for round in 0..40 {
        let taller = flow_block(20.0 + f64::from(round % 3), false);
        apply(&mut page, &[patch(ids[firsts[round as usize % 8]], fields::HEIGHT, taller)], "");
        most = most.max(page.engine.fragment_run_count());
        assert!(page.engine.fragment_run_count() <= 3 * budget, "round {round}: {} runs", page.engine.fragment_run_count());
    }
    assert!(most > budget, "the era held more than a pass: {most}");
}

/// The short check of the nested spanners, R1: the width spanners take is in a block's layout key also when it is 0
/// (its presence had the bit of a flag). A container 0 wide of two columns holding a block with a spanner 30 high
/// (margins of 10) and a block 20 high: with the columns the block is 70 high at 0 (the spanner's margins inside
/// it), without them 60 high at 10 (they collapse through it); the columns removed, then given again, the block is as
/// in a document made so.
#[test]
fn a_spanner_width_of_zero_is_in_the_layout_key() {
    let build = |columns: bool| {
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let (mut page, _) = document();
        let mut container = columns_of_count(2);
        container.layout.width = Length::Points(0.0);
        let plain = Style { multicol: None, ..container };
        let operations = vec![
            insert(None, root),
            insert(Some(0), if columns { container } else { plain }),
            insert(Some(1), column_block(None)),
            insert(Some(2), flow_block(30.0, true)),
            insert(Some(2), flow_block(20.0, false)),
        ];
        let ids = apply(&mut page, &operations, "");
        (page, ids, container, plain)
    };
    let fresh = |columns: bool| {
        let (page, ids, ..) = build(columns);
        rects_of(&page, &ids)[2]
    };
    assert_ne!(fresh(true), fresh(false));
    let (mut page, ids, container, plain) = build(true);
    for (round, columns) in [false, true, false, true].into_iter().enumerate() {
        let style = if columns { container } else { plain };
        apply(&mut page, &[Mutation::Patch {
            target: NodeRef::Existing(ids[1]),
            fields: StylePatch { fields: 0, semantics: 0, extras: crate::retained::extras::MULTICOL, style },
        }], "");
        assert_eq!(rects_of(&page, &ids)[2], fresh(columns), "round {round}, columns {columns}");
    }
}

/// The short check of the nested spanners, R3: a spanner takes the columns' width through the blocks the columns may
/// split, not through an inline-block, an inline box nor another spanner: in three columns 92 wide of a container 300 wide,
/// a spanner in a block in an inline-block is as wide as that block (92), and one in a spanner with a padding of 5 as
/// that spanner's content box (290); through plain blocks it is 300 wide.
#[test]
fn spanners_do_not_span_out_of_an_inline_block_or_a_spanner() {
    for (case, width) in [("blocks", 300.0), ("inline-block", 92.0), ("inline box", 92.0), ("spanner", 290.0)] {
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let (mut page, _) = document();
        let mut middle = column_block(None);
        match case {
            "inline-block" => {
                middle.layout.display = Display::FlowRoot;
                middle.layout.inline = true;
                middle.layout.width = Length::Percent(100.0);
            }
            // An inline box holding blocks (the check's probe).
            "inline box" => middle.layout.inline = true,
            "spanner" => {
                middle = flow_block(0.0, true);
                middle.layout.height = Length::Auto;
                middle.layout.padding = padding(Length::Points(5.0));
            }
            _ => {}
        }
        let operations = vec![
            insert(None, root),
            insert(Some(0), columns_of_count(3)),
            insert(Some(1), column_block(None)),
            insert(Some(2), middle),
            insert(Some(3), column_block(None)),
            insert(Some(4), flow_block(30.0, true)),
        ];
        let ids = apply(&mut page, &operations, "");
        assert_eq!(rects_of(&page, &ids)[5].2, width, "{case}");
    }
}

/// The verification after 2f9d32d, P1: batches refused after their layout ended eras, many in a row, leave the
/// committed rows drawn (`CommittedEra`; kept for the era before only, they were lost from the second: rules across
/// the spanner). The probed rows, then 40 refused batches of 2 000 blocks each (their pools end eras), each followed by
/// a paint: the committed rules every time; then a committed change, its own rules.
#[test]
fn committed_rows_outlast_refused_eras() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let (mut page, _) = document();
    let mut operations = vec![insert(None, root), insert(Some(0), ruled_columns(3))];
    operations.extend(probed_rows(1));
    let ids = apply(&mut page, &operations, "");
    assert_eq!(rules_of(&page, ids[1]), PROBED_RULES);
    let era = page.engine.era();
    for round in 0..40 {
        let mut refused: Vec<Mutation> = (0..2_000)
            .map(|_| Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: flow_block(1.0, false) })
            .collect();
        let mut far = flow_block(20.0, false);
        far.layout.position = crate::flex::Position::Relative;
        far.layout.inset.left = Length::Points(2e9);
        refused.push(Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: far });
        let revision = page.document_revision();
        assert!(page.apply_batch_text(revision, &refused, "", Some(&mut Host)).is_err(), "round {round}");
        assert_eq!(rules_of(&page, ids[1]), PROBED_RULES, "round {round}");
    }
    assert!(page.engine.era() > era + 1, "eras ended: {}", page.engine.era() - era);
    let mut wider = ruled_columns(3);
    wider.layout.width = Length::Points(240.0);
    apply(&mut page, &[patch(ids[1], fields::WIDTH, wider)], "");
    let rules: Vec<_> = rules_of(&page, ids[1]).iter().map(|rule| (rule.1, rule.3)).collect();
    assert_eq!(rules.len(), 4);
    assert_ne!(rules_of(&page, ids[1]), PROBED_RULES);
}

/// The short check of bdba7fc (its surviving mutants E3, E5, E7 and E9): a commit that lays nothing out (a colour, an
/// empty batch) leaves the committed era as it is, though refused batches ended eras before it; the tables kept for
/// the committed era are then still its own, the rooms of lines beside floats among them. Columns with the probed
/// rows, and a paragraph of four words beside a float 60 wide and 50 high (its first three lines at 60, the fourth at
/// 0): rounds of refused batches that end eras, a colour committed, an empty batch committed, refused batches again,
/// and a paint each time: the rules and the lines as at first.
#[test]
fn a_commit_without_layout_keeps_the_committed_era_s_tables() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let (mut page, font) = document();
    let mut text = String::new();
    let mut operations = vec![insert(None, root), insert(Some(0), ruled_columns(3))];
    operations.extend(probed_rows(1));
    let (mut block, leaf) = column_paragraph(font, &mut text, 4);
    block.layout.width = Length::Points(200.0);
    let paragraph = operations.len();
    operations.push(insert(Some(0), block));
    let mut float = sized(60.0, 50.0);
    float.layout.display = Display::Block;
    float.layout.float = crate::flex::Float::Left;
    operations.push(insert(Some(paragraph), float));
    operations.push(insert(Some(paragraph), leaf));
    let ids = apply(&mut page, &operations, &text);
    let leaf = ids[paragraph + 2];
    let lines = drawn_lines(&page, leaf);
    assert_eq!(lines.iter().map(|line| line.0).collect::<Vec<_>>(), [60.0, 60.0, 60.0, 0.0], "{lines:?}");
    assert_eq!(rules_of(&page, ids[1]), PROBED_RULES);
    let first_era = page.engine.era();
    let refuse = |page: &mut UiDocument, label: &str| {
        let mut refused: Vec<Mutation> = (0..2_000)
            .map(|_| Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: flow_block(1.0, false) })
            .collect();
        let mut far = flow_block(20.0, false);
        far.layout.position = crate::flex::Position::Relative;
        far.layout.inset.left = Length::Points(2e9);
        refused.push(Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: far });
        let revision = page.document_revision();
        assert!(page.apply_batch_text(revision, &refused, "", Some(&mut Host)).is_err(), "{label}");
    };
    let check = |page: &UiDocument, label: &str| {
        assert_eq!(rules_of(page, ids[1]), PROBED_RULES, "{label}");
        assert_eq!(drawn_lines(page, leaf), lines, "{label}");
    };
    for round in 0..8u32 {
        for _ in 0..3 {
            refuse(&mut page, "refused");
        }
        check(&page, &format!("round {round}, after refused batches"));
        // Committed without a layout: a colour, then nothing at all.
        let mut tinted = root;
        tinted.rgba = 0x1000_00ff + round;
        apply(&mut page, &[patch(ids[0], fields::RGBA, tinted)], "");
        check(&page, &format!("round {round}, a colour committed"));
        apply(&mut page, &[], "");
        check(&page, &format!("round {round}, an empty batch committed"));
        for _ in 0..3 {
            refuse(&mut page, "refused again");
        }
        check(&page, &format!("round {round}, after more refused batches"));
    }
    // Eras ended on the way, some before a commit without layout and some after.
    assert!(page.engine.era() >= first_era + 4, "{} eras", page.engine.era() - first_era);
}

/// The verification after 2f9d32d, P2: a failed pass drops the entries of rows it left open, which would else stay in
/// the middle of the ordered list. Containers S and T with spanners; a batch refused at `DepthLimit` in S (an absolute
/// chain too deep) after S's rows were noted; then a batch that lays T out again: T's rows are found, its rules cut at
/// its spanner, and S's committed ones too.
#[test]
fn rows_left_open_by_a_failed_pass_are_dropped() {
    // Deep trees: on a stack of the size the depth limit is held to, 1 MiB in release (the hosts' bound) and
    // 4 MiB in debug, whose frames went past a test thread's 2 MiB on main 3fdc464.
    let size = if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 };
    let worker = std::thread::Builder::new().stack_size(size).spawn(deep_rows_left_open_by_a_failed_pass_are_dropped).unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

fn deep_rows_left_open_by_a_failed_pass_are_dropped() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let (mut page, _) = document();
    let mut outer = ruled_columns(3);
    outer.layout.position = crate::flex::Position::Relative;
    let mut operations = vec![insert(None, root), insert(Some(0), outer)];
    operations.extend(probed_rows(1));
    let other = operations.len();
    operations.push(insert(Some(0), ruled_columns(3)));
    operations.extend(probed_rows(other));
    // Enough boxes besides, in a block of their own (laid out once), that the failed batch's records end no era
    // (which would empty the list anyway).
    let filler = operations.len();
    let mut wrapper = static_block(0.0, 0.0);
    (wrapper.layout.width, wrapper.layout.height) = (Length::Auto, Length::Auto);
    operations.push(insert(Some(0), wrapper));
    for _ in 0..3_000 {
        operations.push(insert(Some(filler), flow_block(1.0, false)));
    }
    let ids = apply(&mut page, &operations, "");
    assert_eq!(rules_of(&page, ids[1]), PROBED_RULES);
    let (s, t) = (ids[1], ids[other]);
    let mut deep = vec![Mutation::Insert {
        parent: Some(NodeRef::Existing(s)),
        before: None,
        style: {
            let mut first = sized(10.0, 10.0);
            first.layout.position = crate::flex::Position::Absolute;
            first
        },
    }];
    for level in 0..200 {
        deep.push(insert(Some(level), sized(10.0, 10.0)));
    }
    // Rounds of a failed batch, which leaves no entry open, then T laid out again (an era may end in between, which
    // empties the list of rows anyway: the entries are checked right after the failure).
    for round in 0..20 {
        let revision = page.document_revision();
        let refused = page.apply_batch_text(revision, &deep, "", Some(&mut Host));
        assert_eq!(refused.err(), Some(RetainedError::DepthLimit), "round {round}");
        assert_eq!(page.engine.open_row_entries(), 0, "round {round}");
        let mut wider = ruled_columns(3);
        wider.layout.width = Length::Points(if round % 2 == 0 { 240.0 } else { 300.0 });
        apply(&mut page, &[patch(t, fields::WIDTH, wider)], "");
        let rows: Vec<_> = rules_of(&page, t).iter().map(|rule| (rule.1, rule.3)).collect();
        assert_eq!(rows.len(), 4, "round {round}: {rows:?}");
        assert!(rows[0].1 < rows[2].0, "round {round}: T's rules cut at its spanner: {rows:?}");
        assert_eq!(rules_of(&page, s), PROBED_RULES, "round {round}");
    }
}

/// The verification of e7b8b37, R1: content past the core's coordinates in one column but not in its columns is laid
/// out, as before Z0's guard (it searched no column for such content, and refused the batch). Two bordered blocks 6e8
/// px high in two columns, three of 4e8 in three, 9 000 of 2e5 in 65 535, two of 5.1e8 in two, an empty block 1.5e9 high
/// in two (cut: 7.5e8 a column) and one 1e10 high in 65 535: each laid out, its columns within the coordinates.
#[test]
fn content_past_the_coordinates_in_one_column_is_shared_out() {
    use crate::flex::Multicol;
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    for (count, children, height, bordered) in [
        (2u32, 2usize, 6e8, true),
        (3, 3, 4e8, true),
        (Multicol::MAX_COUNT, 9_000, 2e5, true),
        (2, 2, 5.1e8, true),
        (2, 1, 1.5e9, false),
        (Multicol::MAX_COUNT, 1, 1e10, false),
    ] {
        let (mut document, _) = document();
        let mut container = static_block(300.0, 0.0);
        container.layout.height = Length::Auto;
        container.layout.column_gap = Length::Points(0.0);
        container.multicol = Some(Multicol { count, ..Multicol::default() });
        let mut operations = vec![insert(None, root), insert(Some(0), container)];
        for _ in 0..children {
            let mut block = static_block(0.0, height);
            block.layout.width = Length::Auto;
            if bordered {
                (block.layout.border, block.border_rgba) = (edges(1.0), INK);
            }
            operations.push(insert(Some(1), block));
        }
        let label = format!("{children} of {height} in {count}");
        let revision = document.document_revision();
        let result = document.apply_batch_text(revision, &operations, "", Some(&mut Host));
        let ids: Vec<NodeId> = result.unwrap_or_else(|error| panic!("{label}: {error:?}")).inserted_ids.into_iter().flatten().collect();
        let rects = rects_of(&document, &ids);
        assert!(rects[1].3 <= crate::layout::MAX_COORDINATE, "{label}: {}", rects[1].3);
        let expected = height * children as f64 / f64::from(count.min(children as u32).max(1));
        if !bordered {
            assert!((rects[1].3 - height / f64::from(count)).abs() < 1.0, "{label}: {}", rects[1].3);
        } else {
            // Since multicol 2c (core-fragments) a decorated block is sliced between columns as Edge does, so fewer blocks
            // than columns share their height out: at least the whole content over the columns, never a block's whole.
            let shared = height * children as f64 / f64::from(count.max(1));
            assert!(rects[1].3 >= shared - 1.0 && rects[1].3 < expected + 64.0, "{label}: {}", rects[1].3);
        }
    }
}

/// The verification of e7b8b37, R2: a table's sums of 64ths saturate instead of overflowing (a panic in a debug build).
/// A table 1e300 wide, and one 1e18 wide, of three cells 2e17 wide; one 1e300 high of two rows 2e17 high; one 5e17 wide
/// of four cells of three inline-blocks 1e17 wide: each laid out with finite boxes or refused with `GeometryLimit`.
#[test]
fn a_table_s_sums_of_64ths_saturate() {
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let cell = |width: f64, height: f64| {
        let mut cell = sized(width, height);
        cell.layout.display = Display::TableCell;
        cell
    };
    let row = |height: f64| {
        let mut row = sized(0.0, height);
        (row.layout.display, row.layout.width) = (Display::TableRow, Length::Auto);
        if height == 0.0 {
            row.layout.height = Length::Auto;
        }
        row
    };
    for case in ["1e300 wide", "1e18 wide", "1e300 high", "inline-blocks"] {
        let (mut document, _) = document();
        let mut table = static_block(0.0, 0.0);
        table.layout.display = Display::Table;
        (table.layout.width, table.layout.height) = (Length::Auto, Length::Auto);
        let mut operations = vec![insert(None, root)];
        match case {
            "1e300 wide" | "1e18 wide" => {
                table.layout.width = Length::Points(if case == "1e300 wide" { 1e300 } else { 1e18 });
                operations.push(insert(Some(0), table));
                operations.push(insert(Some(1), row(0.0)));
                for _ in 0..3 {
                    operations.push(insert(Some(2), cell(2e17, 10.0)));
                }
            }
            "1e300 high" => {
                table.layout.height = Length::Points(1e300);
                operations.push(insert(Some(0), table));
                for _ in 0..2 {
                    let at = operations.len();
                    operations.push(insert(Some(1), row(2e17)));
                    operations.push(insert(Some(at), cell(10.0, 10.0)));
                }
            }
            _ => {
                table.layout.width = Length::Points(5e17);
                operations.push(insert(Some(0), table));
                operations.push(insert(Some(1), row(0.0)));
                for _ in 0..4 {
                    let at = operations.len();
                    let mut auto = cell(0.0, 10.0);
                    auto.layout.width = Length::Auto;
                    operations.push(insert(Some(2), auto));
                    for _ in 0..3 {
                        let mut inline_block = sized(1e17, 10.0);
                        (inline_block.layout.display, inline_block.layout.inline) = (Display::FlowRoot, true);
                        operations.push(insert(Some(at), inline_block));
                    }
                }
            }
        }
        let started = std::time::Instant::now();
        let revision = document.document_revision();
        let result = document.apply_batch_text(revision, &operations, "", Some(&mut Host));
        assert!(started.elapsed().as_secs() < 5, "{case}: {:?}", started.elapsed());
        match result {
            Ok(result) => {
                let ids: Vec<NodeId> = result.inserted_ids.into_iter().flatten().collect();
                let rects = rects_of(&document, &ids);
                assert!(rects.iter().all(|r| [r.0, r.1, r.2, r.3].iter().all(|value| value.is_finite())), "{case}");
            }
            Err(error) => assert_eq!(error, RetainedError::GeometryLimit, "{case}"),
        }
    }
}

/// The audit of scroll-geometry, H1: reading a box's used margins and padding counted the siblings before it, the
/// siblings squared for a read of each (40 000 siblings 7.2 s a pass). A box keeps its record's index from its
/// placement: 2 000 siblings with a left margin of 1 to 50 % of their 400 px container, three of them in a
/// `display: contents` wrapper, read in a scattered order, have each its own used margin (4 px a percent) and no
/// sibling is counted; nor after a block is inserted before them all, one is removed from their middle and their
/// container is made 200 wide (2 px a percent).
#[test]
fn a_box_s_used_edges_are_read_without_counting_its_siblings() {
    const COUNT: usize = 2_000;
    let (mut document, _) = document();
    let mut root = static_block(400.0, 0.0);
    root.layout.height = Length::Auto;
    let child = |percent: usize| {
        let mut style = static_block(100.0, 1.0);
        style.layout.margin.left = Length::Percent(percent as f64);
        style
    };
    let mut operations = vec![insert(None, root)];
    // (operation, percent) of each box read below.
    let mut read = Vec::new();
    for index in 0..COUNT {
        let percent = index % 50 + 1;
        if index == 700 {
            // A wrapper without a box: its children take records of the container.
            let mut wrapper = Style::default();
            wrapper.layout.display = Display::Contents;
            let at = operations.len();
            operations.push(insert(Some(0), wrapper));
            for inner in 0..3 {
                read.push((operations.len(), inner + 7));
                operations.push(insert(Some(at), child(inner + 7)));
            }
        }
        read.push((operations.len(), percent));
        operations.push(insert(Some(0), child(percent)));
    }
    let ids = apply(&mut document, &operations, "");
    let check = |document: &UiDocument, a_percent: f64, skipped: Option<NodeId>, label: &str| {
        UiDocument::siblings_counted();
        for step in 0..read.len() {
            // Scattered: 7 919 is prime to the count.
            let (operation, percent) = read[step * 7_919 % read.len()];
            if Some(ids[operation]) == skipped {
                continue;
            }
            let boxes = document.node_boxes(ids[operation]).unwrap();
            assert_eq!(boxes.margin.left, percent as f64 * a_percent, "{label}: box {operation}");
        }
        assert_eq!(UiDocument::siblings_counted(), 0, "{label}");
    };
    check(&document, 4.0, None, "as laid out");
    // A block of no height inserted first: every box stays where it was, one record further.
    let mut empty = child(3);
    empty.layout.height = Length::Points(0.0);
    apply(
        &mut document,
        &[Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: Some(NodeRef::Existing(ids[1])), style: empty }],
        "",
    );
    check(&document, 4.0, None, "an empty block inserted first");
    let removed = ids[read[1_000].0];
    apply(&mut document, &[Mutation::RemoveSubtree { target: NodeRef::Existing(removed) }], "");
    check(&document, 4.0, Some(removed), "one removed");
    let mut narrow = static_block(200.0, 0.0);
    narrow.layout.height = Length::Auto;
    apply(&mut document, &[patch(ids[0], fields::WIDTH, narrow)], "");
    check(&document, 2.0, Some(removed), "the container narrowed");
}

/// The command budget counts a command for each byte of text: one leaf of 6 000 words, a word a line, draws 6 000
/// `Text` commands for two nodes, within its budget (two nodes alone would allow 4 160).
#[test]
fn a_long_text_leaf_is_within_the_command_budget() {
    let (mut document, font) = document();
    let mut text = String::new();
    let root = sized(200.0, 100.0);
    // 20 wide: a word is 16, so each is a line.
    let words = "ab ".repeat(6_000);
    let leaf = text_leaf(sized(20.0, 50.0), font, &mut text, &words);
    apply(&mut document, &[insert(None, root), insert(Some(0), leaf)], &text);
    assert_eq!(
        document.command_budget(),
        crate::retained::CommandBudget { others: 2 * 32 + 4096, text: words.len() + 1 }
    );
    let mut list = DisplayList::default();
    let counts = document.paint(&mut list);
    let lines = list.commands.iter().filter(|command| matches!(command, PaintCommand::Text { .. })).count();
    assert!(!counts.over_budget && lines == 6_000, "{counts:?}, {lines} lines");
    assert!(counts.commands > 2 * 32 + 4096);
}

/// Baseline sharing groups in a grid (CSS Box Alignment 3 §9.3, as Chromium's `GridItemData` and
/// `GetTrackBaseline`): a `last baseline` item is in the group at its last row's end. In rows `50px 50px`, a 20 high
/// item spanning both and a 30 high one in the second with a bottom margin of 5 share that row's last baseline, 5
/// above its end: the first at 75, the second at 65 (grouped by its first row, the first stood alone at 80).
#[test]
fn last_baseline_grid_items_share_their_last_row_s_baseline() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let grid = grid_container(
        &mut text,
        100.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "50px 50px"), (grid_part::TEMPLATE_ROWS, "50px 50px")],
    );
    let line = |number: i32| GridLine::Line { number, named: false };
    let mut spanning = grid_item(20.0, (line(1), GridLine::Auto), (line(1), line(3)));
    spanning.layout.align_self = Align::LastBaseline;
    let mut second = grid_item(30.0, (line(2), GridLine::Auto), (line(2), GridLine::Auto));
    second.layout.align_self = Align::LastBaseline;
    second.layout.margin.bottom = Length::Points(5.0);
    let ids = apply(
        &mut document,
        &[insert(None, grid), insert(Some(0), spanning), insert(Some(0), second)],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].1, rects[2].1), (75.0, 65.0));
}

/// An item whose baseline is synthesized and whose height is a percentage of an intrinsic row depends on the row
/// its baseline would size: it takes no part in baseline alignment and goes to its group's edge (CSS Grid 2 §10.6;
/// Chromium's `GridItemData::SetAlignmentFallback`). Beside a 20 high item with a top margin of 10 in an `auto`
/// row, an item `height: 50%` stays at the row's start, 15 high in the 30 high row.
#[test]
fn a_grid_item_sized_by_its_intrinsic_row_shares_no_baseline() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        100.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "50px 50px")],
    );
    grid.layout.align_items = Align::Baseline;
    let auto = (GridLine::Auto, GridLine::Auto);
    let mut fixed = grid_item(20.0, auto, auto);
    fixed.layout.margin.top = Length::Points(10.0);
    let mut percent = grid_item(0.0, auto, auto);
    percent.layout.height = Length::Percent(50.0);
    let ids = apply(
        &mut document,
        &[insert(None, grid), insert(Some(0), fixed), insert(Some(0), percent)],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].1, rects[1].3), (10.0, 20.0));
    assert_eq!((rects[2].1, rects[2].3), (0.0, 15.0));
}

/// `justify-items: baseline` in a right-to-left grid (Chromium's `DetermineBaselineWritingMode` and
/// `DetermineBaselineGroup`): a box parallel to its grid has its baseline synthesized in `vertical-rl`, at its left
/// edge, measured from its right margin edge, and the group is at the column's start, on the right. In a 100 wide
/// column at the right of a 200 wide grid, a 20 wide item with a right margin of 3 and a 30 wide one share their
/// left edges 30 from the column's start: both at 170.
#[test]
fn baseline_justified_items_of_a_right_to_left_grid_share_their_left_edges() {
    use crate::flex::{Direction, GridLine, Justify, JustifyAlign};
    use crate::retained::grid_part;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        200.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "100px")],
    );
    grid.layout.text_direction = Direction::Rtl;
    grid.layout.justify_content = flex::JustifyContent::FlexStart;
    grid.layout.justify_items = JustifyAlign {
        value: Justify::Baseline,
        safe: false,
    };
    let auto = (GridLine::Auto, GridLine::Auto);
    let mut narrow = grid_item(10.0, auto, auto);
    narrow.layout.width = Length::Points(20.0);
    narrow.layout.margin.right = Length::Points(3.0);
    let mut wide = grid_item(10.0, auto, auto);
    wide.layout.width = Length::Points(30.0);
    let ids = apply(
        &mut document,
        &[insert(None, grid), insert(Some(0), narrow), insert(Some(0), wide)],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].0, rects[2].0), (170.0, 170.0));
}

/// An absolute child of a right-to-left grid whose containing block is outside it (CSS Grid 1 §9.2; Chromium
/// `PlaceOutOfFlowItems`: the static position is in the grid's direction; Edge 158, WPT css-grid
/// `abspos/grid-abspos-staticpos-justify-self-rtl-003` and `absolute-positioning-grid-container-parent-001`): a 20
/// wide box at its static position is at the right of the static, 200 wide grid's content box (5 of border and 10 of
/// padding each side: 165) with `justify-self: start`, at its left with `end` (15), `last baseline` falling back to
/// the end; with `left: 7` it is 7 from its containing block's left edge.
#[test]
fn absolute_children_of_a_right_to_left_grid_start_at_its_right() {
    use crate::flex::{Direction, GridLine, Justify, JustifyAlign, Position};
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(&mut text, 200.0, (0.0, 0.0), &[]);
    grid.layout.text_direction = Direction::Rtl;
    grid.layout.position = Position::Static;
    grid.layout.border = edges(5.0);
    grid.layout.padding = padding(Length::Points(10.0));
    let auto = (GridLine::Auto, GridLine::Auto);
    let absolute = |justify: Justify, left: Option<f64>| {
        let mut style = grid_item(10.0, auto, auto);
        style.layout.position = Position::Absolute;
        style.layout.width = Length::Points(20.0);
        style.layout.justify_self = JustifyAlign {
            value: justify,
            safe: false,
        };
        if let Some(left) = left {
            style.layout.inset.left = Length::Points(left);
        }
        style
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, sized(400.0, 100.0)),
            insert(Some(0), grid),
            insert(Some(1), absolute(Justify::Start, None)),
            insert(Some(1), absolute(Justify::End, None)),
            insert(Some(1), absolute(Justify::LastBaseline, None)),
            insert(Some(1), absolute(Justify::Start, Some(7.0))),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(
        (rects[2].0, rects[3].0, rects[4].0, rects[5].0),
        (165.0, 15.0, 15.0, 7.0)
    );
}

/// An empty cell of `tables`' `row` with `width`, `min-width` and a column span (0 is 1).
/// `border-spacing` is logical: its first value in the table's inline axis, its second in its block axis (Chromium 152,
/// probed with `getBoundingClientRect`, two rows of two cells 20 wide and 10 high, `border-spacing: 10px 0`): a
/// `vertical-lr` table is 40 by 50, its cells 10 apart from top to bottom and its rows touching; a horizontal one 70
/// by 20, its cells 10 apart from left to right (WPT css-writing-modes `border-spacing-vlr-003`, `-vrl-002`).
#[test]
fn border_spacing_follows_the_tables_writing_mode() {
    use crate::flex::{Position, WritingMode};
    for (mode, expected) in [
        (WritingMode::VerticalLr, [(0.0, 0.0, 40.0, 50.0), (0.0, 10.0, 20.0, 10.0), (0.0, 30.0, 20.0, 10.0), (20.0, 10.0, 20.0, 10.0)]),
        (WritingMode::HorizontalTb, [(0.0, 0.0, 70.0, 20.0), (10.0, 0.0, 20.0, 10.0), (40.0, 0.0, 20.0, 10.0), (10.0, 10.0, 20.0, 10.0)]),
    ] {
        // (Inherited: every part of the table has it.)
        let part = |display: Display| {
            let mut style = Style::default();
            (style.layout.display, style.layout.position, style.layout.writing_mode) = (display, Position::Static, mode);
            style
        };
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut table = part(Display::Table);
        (table.layout.table.spacing_x, table.layout.table.spacing_y) = (10.0, 0.0);
        let mut cell = sized(20.0, 10.0);
        (cell.layout.display, cell.layout.position, cell.layout.box_sizing) = (Display::TableCell, Position::Static, BoxSizing::ContentBox);
        cell.layout.writing_mode = mode;
        let (mut page, _) = document();
        let operations = vec![
            insert(None, root),
            insert(Some(0), table),
            insert(Some(1), part(Display::TableRow)),
            insert(Some(2), cell),
            insert(Some(2), cell),
            insert(Some(1), part(Display::TableRow)),
            insert(Some(5), cell),
            insert(Some(5), cell),
        ];
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        assert_eq!([rects[1], rects[3], rects[4], rects[6]], expected, "{mode:?}");
    }
}

/// A cell in the other writing mode is as wide as its block size, laid out in its inline size (Chromium 152, probed
/// with `getBoundingClientRect`): a `vertical-lr` cell 100 high around blocks 30 and 60 wide is 90 wide, the cell
/// beside it at 90 (WPT css-writing-modes `line-box-direction-vlr-016`, `block-flow-direction-vlr-018`).
#[test]
fn an_orthogonal_cell_is_as_wide_as_its_block_size() {
    use crate::flex::{Position, WritingMode};
    let part = |display: Display, size: Option<(f64, f64)>| {
        let mut style = Style::default();
        if let Some((width, height)) = size {
            style = sized(width, height);
        }
        (style.layout.display, style.layout.position, style.layout.box_sizing) = (display, Position::Static, BoxSizing::ContentBox);
        style
    };
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut cell = part(Display::TableCell, None);
    (cell.layout.writing_mode, cell.layout.height) = (WritingMode::VerticalLr, Length::Points(100.0));
    let block = |width: f64| {
        let mut block = part(Display::Block, Some((width, 0.0)));
        (block.layout.height, block.layout.writing_mode) = (Length::Auto, WritingMode::VerticalLr);
        block
    };
    let (mut page, _) = document();
    let operations = vec![
        insert(None, root),
        insert(Some(0), part(Display::Table, None)),
        insert(Some(1), part(Display::TableRow, None)),
        insert(Some(2), cell),
        insert(Some(3), block(30.0)),
        insert(Some(3), block(60.0)),
        insert(Some(2), part(Display::TableCell, Some((20.0, 20.0)))),
    ];
    let ids = apply(&mut page, &operations, "");
    assert_eq!(
        rects_of(&page, &ids)[1..],
        [(0.0, 0.0, 110.0, 100.0), (0.0, 0.0, 110.0, 100.0), (0.0, 0.0, 90.0, 100.0), (0.0, 0.0, 30.0, 100.0), (30.0, 0.0, 60.0, 100.0), (90.0, 0.0, 20.0, 100.0)]
    );
}

/// What a table gives the baseline of the inline-level box around it (Chromium 152, probed with `getBoundingClientRect`:
/// a box 150 by 200 holding a table of one empty cell 50 by 50, then an empty inline-block 20 by 20 on the same line,
/// whose bottom is on the baseline). An inline-block's block flow takes none from a table at any depth: the empty box at
/// 180, on the inline-block's bottom edge (WPT css-position `position-relative-table-tbody-left`); the box before the
/// table gives it then: a box 30 high holding an inline-block 10 high puts it 10 down. An inline flex or grid container
/// stretching the table takes none from it either; aligned to the start it takes the table's, 50 down (the empty box at
/// 30); and an inline table on an inline-block's line gives the line its own.
#[test]
fn an_inline_blocks_block_flow_takes_no_baseline_from_a_table() {
    use crate::flex::{Align, Position};
    let boxed = |display: Display, inline: bool, size: Option<(f64, f64)>| {
        let mut style = size.map_or_else(Style::default, |(width, height)| sized(width, height));
        if size.is_none() {
            (style.layout.width, style.layout.height) = (Length::Auto, Length::Auto);
        }
        (style.layout.display, style.layout.inline, style.layout.position) = (display, inline, Position::Static);
        style.layout.box_sizing = BoxSizing::ContentBox;
        style
    };
    // Where the box holding the table and the empty box are from the top of their line's container.
    let lay_out = |holder: Style, wrapped: Option<Style>, before: bool, table_inline: bool| {
        let (mut page, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut operations = vec![insert(None, root), insert(Some(0), boxed(Display::Block, false, None)), insert(Some(1), holder)];
        let mut parent = 2;
        if let Some(wrapped) = wrapped {
            operations.push(insert(Some(2), wrapped));
            parent = operations.len() - 1;
        }
        if before {
            operations.push(insert(Some(parent), boxed(Display::Block, false, Some((150.0, 30.0)))));
            let line = operations.len() - 1;
            operations.push(insert(Some(line), boxed(Display::FlowRoot, true, Some((5.0, 10.0)))));
        }
        operations.push(insert(Some(parent), boxed(Display::Table, table_inline, None)));
        let table = operations.len() - 1;
        operations.push(insert(Some(table), boxed(Display::TableRow, false, None)));
        operations.push(insert(Some(table + 1), boxed(Display::TableCell, false, Some((50.0, 50.0)))));
        operations.push(insert(Some(1), boxed(Display::FlowRoot, true, Some((20.0, 20.0)))));
        let ids = apply(&mut page, &operations, "");
        let rects = rects_of(&page, &ids);
        (rects[2].1 - rects[1].1, rects[ids.len() - 1].1 - rects[1].1)
    };
    let inline_block = boxed(Display::FlowRoot, true, Some((150.0, 200.0)));
    let block = Some(boxed(Display::Block, false, None));
    assert_eq!(lay_out(inline_block, block, false, false), (0.0, 180.0), "in a block");
    assert_eq!(lay_out(inline_block, None, false, false), (0.0, 180.0), "a child");
    assert_eq!(lay_out(inline_block, block, true, false), (10.0, 0.0), "after a line");
    assert_eq!(lay_out(inline_block, None, false, true), (0.0, 30.0), "an inline table");
    for display in [Display::Flex, Display::Grid] {
        let mut container = boxed(display, true, Some((150.0, 200.0)));
        container.layout.align_items = Align::Normal;
        assert_eq!(lay_out(container, None, false, false), (0.0, 180.0), "{display:?} stretching");
        container.layout.align_items = Align::FlexStart;
        assert_eq!(lay_out(container, None, false, false), (0.0, 30.0), "{display:?} at the start");
    }
}

fn sized_cell(tables: &mut Tables, row: usize, width: Length, min_width: Length, columns: u32) -> usize {
    let mut cell = Style::default();
    cell.layout.display = Display::TableCell;
    cell.layout.table.column_span = columns;
    (cell.layout.width, cell.layout.min_width) = (width, min_width);
    tables.add(row, cell)
}

/// wpt-tableaux, widths (Blink's `CreateCellInlineConstraint`, `DistributeColspanCellToColumnsAuto` and
/// `DistributeInlineSizeToComputedInlineSizeAuto`; Edge 158, probed): a cell's width is no minimum (a 50 px table of
/// a cell `width: 100px` around 16 px is 50 wide, two such cells in 150 px are 75 each); a spanning cell's minimum is
/// dealt over its columns as a table's width is (over a 30 px column, one around 16 px and one of 20%, 300 px make
/// them 30, 210 and 60); an automatic table's percentages are at most 100% together (30%, 40% and 50% in 400 px beside
/// 10 px: 117, 156, 117); percentage columns alone share what is left by their percentages (10% at least 200 px and
/// 30% in 400 px: 220 and 180).
#[test]
fn columns_share_widths_as_blink_deals_them() {
    let (_, font) = document();
    let px = Length::Points;
    let widths = |tables: &Tables, cells: &[usize]| {
        let (document, ids) = table_rects(tables);
        cells.iter().map(|&cell| rect_in(&document, &ids, cell).2).collect::<Vec<f64>>()
    };
    let table_of = |width: Option<f64>, container: f64| {
        let mut tables = Tables::new(font, container);
        let table = tables.table(0, 0.0);
        if let (Some(width), Mutation::Insert { style, .. }) = (width, &mut tables.operations[table]) {
            style.layout.width = px(width);
        }
        let row = tables.part(table, Display::TableRow);
        (tables, table, row)
    };
    // A width is no minimum.
    let (mut tables, table, row) = table_of(Some(50.0), 400.0);
    let cell = tables.cell(row, "ab", 0, 0);
    if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
        style.layout.width = px(100.0);
    }
    assert_eq!(widths(&tables, &[table, cell]), [50.0, 50.0]);
    let (mut tables, table, row) = table_of(None, 150.0);
    let cells = [tables.cell(row, "ab", 0, 0), tables.cell(row, "cd", 0, 0)];
    for &cell in &cells {
        if let Mutation::Insert { style, .. } = &mut tables.operations[cell] {
            style.layout.width = px(100.0);
        }
    }
    assert_eq!(widths(&tables, &[table, cells[0], cells[1]]), [150.0, 75.0, 75.0]);
    // A spanning cell over a fixed, an auto and a percentage column.
    let (mut tables, table, row) = table_of(None, 900.0);
    let fixed = sized_cell(&mut tables, row, px(30.0), Length::Auto, 0);
    let auto = tables.cell(row, "ab", 0, 0);
    let percent = sized_cell(&mut tables, row, Length::Percent(20.0), Length::Auto, 0);
    let second = tables.part(table, Display::TableRow);
    let wide = sized_cell(&mut tables, second, Length::Auto, px(300.0), 3);
    assert_eq!(widths(&tables, &[table, fixed, auto, percent, wide]), [300.0, 30.0, 210.0, 60.0, 300.0]);
    // Two fixed columns under an automatic spanning cell grow by its minimum, in proportion to their widths.
    let (mut tables, table, row) = table_of(None, 900.0);
    let cells = [
        sized_cell(&mut tables, row, px(30.0), Length::Auto, 0),
        sized_cell(&mut tables, row, px(60.0), Length::Auto, 0),
    ];
    let second = tables.part(table, Display::TableRow);
    sized_cell(&mut tables, second, Length::Auto, px(300.0), 2);
    assert_eq!(widths(&tables, &[table, cells[0], cells[1]]), [300.0, 100.0, 200.0]);
    // A spanning cell's percentage goes to its columns without one; its maximum does not widen fixed columns.
    let (mut tables, table, row) = table_of(None, 900.0);
    let cells = [
        sized_cell(&mut tables, row, Length::Auto, px(30.0), 0),
        sized_cell(&mut tables, row, Length::Auto, px(60.0), 0),
        sized_cell(&mut tables, row, Length::Auto, px(10.0), 0),
    ];
    let second = tables.part(table, Display::TableRow);
    sized_cell(&mut tables, second, Length::Percent(50.0), px(30.0), 2);
    assert_eq!(widths(&tables, &[table, cells[0], cells[1], cells[2]]), [180.0, 30.0, 60.0, 90.0]);
    // Percentages are at most 100% together.
    let (mut tables, _, row) = table_of(Some(400.0), 900.0);
    let cells = [
        sized_cell(&mut tables, row, Length::Percent(30.0), Length::Auto, 0),
        sized_cell(&mut tables, row, Length::Percent(40.0), Length::Auto, 0),
        sized_cell(&mut tables, row, Length::Percent(50.0), Length::Auto, 0),
        sized_cell(&mut tables, row, Length::Auto, px(10.0), 0),
    ];
    assert_eq!(widths(&tables, &cells), [117.0, 156.0, 117.0, 10.0]);
    // Percentage columns alone: what is left by their percentages.
    let (mut tables, _, row) = table_of(Some(400.0), 900.0);
    let cells = [
        sized_cell(&mut tables, row, Length::Percent(10.0), px(200.0), 0),
        sized_cell(&mut tables, row, Length::Percent(30.0), Length::Auto, 0),
    ];
    assert_eq!(widths(&tables, &cells), [220.0, 180.0]);
}

/// wpt-tableaux, widths (Blink's `is_mergeable`, `ComputeUndistributableTableSpace`, `ComputeLocationsFromColumns`;
/// Edge 158, probed): a column that only spanning cells cross is 0 wide and takes no spacing: with a spacing of 10, a
/// cell of 100 px across three columns over a cell in the first makes a table 120 wide and that cell 100 wide; a cell
/// in the third column too leaves the second column open between two spacings (40, 0 and 40 wide). `border-spacing`
/// is whole pixels (Blink keeps a `short`; WPT CSS2 `border-spacing-036`: `1cm` is 37 px).
#[test]
fn mergeable_columns_take_no_room_and_spacing_is_whole_pixels() {
    let (_, font) = document();
    let px = Length::Points;
    let mut tables = Tables::new(font, 900.0);
    let table = tables.table(0, 10.0);
    let first = tables.part(table, Display::TableRow);
    let wide = sized_cell(&mut tables, first, Length::Auto, px(100.0), 3);
    let second = tables.part(table, Display::TableRow);
    let one = tables.cell(second, "a", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!((at(table).0, at(table).2), (0.0, 120.0));
    assert_eq!((at(wide).0, at(wide).2), (10.0, 100.0));
    assert_eq!((at(one).0, at(one).2), (10.0, 100.0));

    let mut tables = Tables::new(font, 900.0);
    let table = tables.table(0, 10.0);
    let first = tables.part(table, Display::TableRow);
    sized_cell(&mut tables, first, Length::Auto, px(100.0), 3);
    let second = tables.part(table, Display::TableRow);
    let left = sized_cell(&mut tables, second, Length::Auto, px(10.0), 0);
    let middle = sized_cell(&mut tables, second, Length::Auto, Length::Auto, 0);
    let right = sized_cell(&mut tables, second, Length::Auto, px(10.0), 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(table).2, 120.0);
    assert_eq!((at(left).0, at(left).2), (10.0, 40.0));
    assert_eq!((at(middle).0, at(middle).2), (60.0, 0.0));
    assert_eq!((at(right).0, at(right).2), (70.0, 40.0));

    let mut tables = Tables::new(font, 900.0);
    let table = tables.table(0, 37.795);
    let row = tables.part(table, Display::TableRow);
    let cells = [tables.cell(row, "ab", 0, 0), tables.cell(row, "cd", 0, 0)];
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!((at(table).2, at(table).3), (3.0 * 37.0 + 32.0, 2.0 * 37.0 + 18.0));
    assert_eq!((at(cells[0]).0, at(cells[0]).1, at(cells[1]).0), (37.0, 37.0, 37.0 + 16.0 + 37.0));
}

/// wpt-tableaux, widths (Blink's `ColumnConstraintsBuilder::VisitCol`; WPT CSS2 `fixed-table-layout-013`, `-015`): a
/// column group's width is its columns' in an automatic table only; in a fixed one a column without a width shares
/// what is left (two columns of a 200 px table are 100 each under a 50 px group).
#[test]
fn a_fixed_table_s_columns_do_not_take_their_group_s_width() {
    let (_, font) = document();
    for (fixed, widths) in [(true, [100.0, 100.0]), (false, [50.0, 150.0])] {
        let mut tables = Tables::new(font, 900.0);
        let table = tables.table(0, 0.0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.table.fixed = fixed;
            style.layout.width = Length::Points(200.0);
        }
        let group = tables.part(table, Display::TableColumnGroup);
        if let Mutation::Insert { style, .. } = &mut tables.operations[group] {
            style.layout.width = Length::Points(50.0);
        }
        tables.part(group, Display::TableColumn);
        let other = tables.part(table, Display::TableColumnGroup);
        tables.part(other, Display::TableColumn);
        let row = tables.part(table, Display::TableRow);
        let cells = [tables.cell(row, "a", 0, 0), tables.cell(row, "b", 0, 0)];
        let (document, ids) = table_rects(&tables);
        let at = |index| rect_in(&document, &ids, index);
        assert_eq!([at(cells[0]).2, at(cells[1]).2], widths, "fixed {fixed}");
    }
}

/// wpt-tableaux, widths (Blink's `ComputeMinAndMaxContentContributionInternal`: "Tables can't shrink below their
/// min-intrinsic size"; WPT css-tables `table-intrinsic-size-001`, `-002`,
/// `table-min-max-width-intrinsic-contribution`): a table's width or maximum width under its columns' minimums does
/// not bring its contribution to its container under them.
#[test]
fn a_table_contributes_at_least_its_columns_minimums() {
    let (_, font) = document();
    for (width, max_width) in [(Length::Points(30.0), Length::Auto), (Length::Auto, Length::Points(30.0))] {
        let mut tables = Tables::new(font, 900.0);
        let outer = tables.part(0, Display::Block);
        if let Mutation::Insert { style, .. } = &mut tables.operations[outer] {
            style.layout.width = Length::MinContent;
        }
        let table = tables.table(outer, 0.0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            (style.layout.width, style.layout.max_width) = (width, max_width);
        }
        let row = tables.part(table, Display::TableRow);
        sized_cell(&mut tables, row, Length::Auto, Length::Points(60.0), 0);
        let (document, ids) = table_rects(&tables);
        let at = |index| rect_in(&document, &ids, index);
        assert_eq!((at(outer).2, at(table).2), (60.0, 60.0), "{width:?} {max_width:?}");
    }
}

/// wpt-tableaux, widths (Blink's `ComputeInsetModifiedContainingBlock`: "Tables should not be larger than the
/// container"; WPT css-tables `absolute-tables-008.tentative`, `-011.tentative`): an absolute table's room is never
/// more than its containing block is wide: with `left: -100px` in a 100 wide block, a text of max-content 136 wraps in
/// a table 100 wide; with `right: -100px` the table ends 100 past the block.
#[test]
fn an_absolute_table_s_room_is_at_most_its_containing_block() {
    use crate::flex::Position;
    let (_, font) = document();
    for (left, right, x) in [(Length::Points(-100.0), Length::Auto, -100.0), (Length::Auto, Length::Points(-100.0), 100.0)] {
        let mut tables = Tables::new(font, 900.0);
        let cb = tables.part(0, Display::Block);
        if let Mutation::Insert { style, .. } = &mut tables.operations[cb] {
            style.layout.position = Position::Relative;
            style.layout.width = Length::Points(100.0);
            style.layout.height = Length::Points(100.0);
        }
        let table = tables.table(cb, 0.0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.position = Position::Absolute;
            (style.layout.inset.left, style.layout.inset.right) = (left, right);
        }
        let row = tables.part(table, Display::TableRow);
        tables.cell(row, "x x x x x x x x x", 0, 0);
        let (document, ids) = table_rects(&tables);
        let at = |index| rect_in(&document, &ids, index);
        assert_eq!((at(table).0 - at(cb).0, at(table).2), (x, 100.0), "{left:?} {right:?}");
    }
}

/// wpt-tableaux, widths (WPT css-tables `tentative/td-box-sizing-002`; Blink sizes a collapsing table with its
/// collapsed border): a collapsing table's `content-box` width and height come with half its border and no padding:
/// `width: 100px; height: 100px`, borders of 20 and 40 px and a padding of 10 px make it 130 by 130; a `border-box`
/// one stays 100 by 100.
#[test]
fn a_collapsing_table_s_content_box_sizes_count_its_collapsed_border() {
    let (_, font) = document();
    for (sizing, side) in [(BoxSizing::ContentBox, 130.0), (BoxSizing::BorderBox, 100.0)] {
        let mut tables = Tables::new(font, 900.0);
        let table = tables.table(0, 0.0);
        if let Mutation::Insert { style, .. } = &mut tables.operations[table] {
            style.layout.table.collapse = true;
            style.layout.box_sizing = sizing;
            style.layout.border = Edges { left: 20.0, top: 20.0, right: 40.0, bottom: 40.0 };
            style.layout.padding = crate::flex::EdgeLengths::all(Length::Points(10.0));
            (style.layout.width, style.layout.height) = (Length::Points(100.0), Length::Points(100.0));
        }
        let row = tables.part(table, Display::TableRow);
        sized_cell(&mut tables, row, Length::Auto, Length::Auto, 0);
        let (document, ids) = table_rects(&tables);
        let at = |index| rect_in(&document, &ids, index);
        assert_eq!((at(table).2, at(table).3), (side, side), "{sizing:?}");
    }
}

/// wpt-tableaux, widths (WPT CSS2 `separated-border-model-006`; Blink gives a column past the table's no geometry):
/// a column group whose columns are all past an automatic table's cells is empty at the table's corner, its columns
/// with it, not at the first column's.
#[test]
fn a_column_group_past_the_cells_is_at_the_table_s_corner() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 900.0);
    let block = tables.part(0, Display::Block);
    let table = tables.table(block, 25.0);
    let first = tables.part(table, Display::TableColumnGroup);
    tables.part(first, Display::TableColumn);
    tables.part(first, Display::TableColumn);
    let second = tables.part(table, Display::TableColumnGroup);
    let dropped = [tables.part(second, Display::TableColumn), tables.part(second, Display::TableColumn)];
    let row = tables.part(table, Display::TableRow);
    tables.cell(row, "a", 0, 0);
    tables.cell(row, "b", 0, 0);
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!(at(first), (25.0, 25.0, 8.0 + 25.0 + 8.0, 18.0));
    for part in [second, dropped[0], dropped[1]] {
        assert_eq!(at(part), (0.0, 0.0, 0.0, 0.0));
    }
}

/// A content keyword width that a ratio answers from a definite height reads the used height, within its minimum and
/// maximum, and is no less than the automatic minimum (Edge 158, WPT css-sizing `aspect-ratio/block-aspect-ratio-032`:
/// `aspect-ratio: 4/1; width: min-content; height: 300px; max-height: 25px` is 100 wide, as is `height: 10px;
/// min-height: 25px`; `aspect-ratio/intrinsic-size-010`: `height: 25px; width: min-content; aspect-ratio: 1/1` around
/// a 100 wide child is 100 wide, 25 alone).
#[test]
fn a_keyword_width_through_a_ratio_reads_the_used_height_and_keeps_the_automatic_minimum() {
    for (ratio, height, min_height, max_height, child, expected) in [
        (4.0, 300.0, Length::Auto, Length::Points(25.0), false, 100.0),
        (4.0, 10.0, Length::Points(25.0), Length::Auto, false, 100.0),
        (1.0, 25.0, Length::Auto, Length::Auto, true, 100.0),
        (1.0, 25.0, Length::Auto, Length::Auto, false, 25.0),
    ] {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut boxed = static_block(0.0, height);
        boxed.layout.width = Length::MinContent;
        boxed.layout.aspect_ratio = Some(ratio);
        boxed.layout.min_height = min_height;
        boxed.layout.max_height = max_height;
        let mut operations = vec![insert(None, root), insert(Some(0), boxed)];
        if child {
            operations.push(insert(Some(1), static_block(100.0, 10.0)));
        }
        let ids = apply(&mut document, &operations, "");
        assert_eq!(rects_of(&document, &ids)[1].2, expected, "{ratio} {height} {min_height:?} {max_height:?} {child}");
    }
}

/// A keyword maximum width of a box with a ratio and no definite height holds the minimum height the ratio transfers
/// (Edge 158, WPT css-sizing `aspect-ratio/intrinsic-contribution-transferred-min-width-001`: a float around
/// `aspect-ratio: 1; min-height: 200px; max-width: max-content` with 50 of content is 200 wide, the box 200 x 200).
#[test]
fn a_keyword_maximum_width_holds_the_minimum_a_ratio_transfers() {
    use crate::flex::Float;
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut float = static_block(0.0, 0.0);
    float.layout.width = Length::Auto;
    float.layout.height = Length::Auto;
    float.layout.float = Float::Left;
    let mut boxed = static_block(0.0, 0.0);
    boxed.layout.width = Length::Auto;
    boxed.layout.height = Length::Auto;
    boxed.layout.aspect_ratio = Some(1.0);
    boxed.layout.min_height = Length::Points(200.0);
    boxed.layout.max_width = Length::MaxContent;
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), float), insert(Some(1), boxed), insert(Some(2), static_block(50.0, 10.0))],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].2, rects[2].2, rects[2].3), (200.0, 200.0, 200.0));
}

/// A replaced box's `min-height` or `max-height` content keyword is the height it has without its block lengths, and
/// bounds its height before the ratio makes a width of it (Edge 158, WPT css-sizing
/// `aspect-ratio/replaced-element-047.tentative`: a canvas with `aspect-ratio: 1; width: max-content; height: 0;
/// min-height: max-content` is as wide and high as its natural width; `keyword-sizes-on-replaced-element`: `height:
/// 500px; max-height: fit-content` too; `keyword-sizes-for-intrinsic-contributions-002`: and so it contributes). The
/// host's canvas is 15 x 13.
#[test]
fn a_replaced_box_s_keyword_height_limits_bound_the_height_its_ratio_reads() {
    use crate::flex::Float;
    for (width, height, min_height, max_height) in [
        (Length::MaxContent, 0.0, Length::MaxContent, Length::Auto),
        (Length::MaxContent, 500.0, Length::Auto, Length::MaxContent),
        (Length::Auto, 500.0, Length::Auto, Length::FitContent),
    ] {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut float = static_block(0.0, 0.0);
        float.layout.width = Length::Auto;
        float.layout.height = Length::Auto;
        float.layout.float = Float::Left;
        let mut canvas = static_block(0.0, height);
        canvas.content = Some(7);
        canvas.layout.replaced = true;
        canvas.layout.width = width;
        canvas.layout.aspect_ratio = Some(1.0);
        canvas.layout.min_height = min_height;
        canvas.layout.max_height = max_height;
        let ids = apply(&mut document, &[insert(None, root), insert(Some(0), float), insert(Some(1), canvas)], "");
        let rects = rects_of(&document, &ids);
        assert_eq!(
            (rects[1].2, rects[2].2, rects[2].3),
            (15.0, 15.0, 15.0),
            "{width:?} {height} {min_height:?} {max_height:?}"
        );
    }
    // In a row, the item's automatic minimum reads that height too (`keyword-sizes-for-intrinsic-contributions-002`:
    // `height: 100px; max-height: max-content` in a flex row).
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut row = sized(200.0, 0.0);
    row.layout.position = crate::flex::Position::Static;
    row.layout.height = Length::Auto;
    let mut canvas = static_block(0.0, 500.0);
    canvas.content = Some(7);
    canvas.layout.replaced = true;
    canvas.layout.width = Length::MaxContent;
    canvas.layout.aspect_ratio = Some(1.0);
    canvas.layout.max_height = Length::MaxContent;
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), row), insert(Some(1), canvas)], "");
    let rect = rects_of(&document, &ids)[2];
    assert_eq!((rect.2, rect.3), (15.0, 15.0));
}

/// `min-width: fit-content` without a room is min-content in a min-content contribution (Edge 158, WPT css-sizing
/// `keyword-sizes-for-intrinsic-contributions`: a float in a block of no width, around `width: 0; min-width:
/// fit-content`, is as wide as its content's widest piece, not its one line): two inline-blocks of 30 make it 30.
#[test]
fn a_fit_content_minimum_is_min_content_in_a_min_content_contribution() {
    use crate::flex::Float;
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut narrow = static_block(0.0, 0.0);
    narrow.layout.height = Length::Auto;
    let mut float = static_block(0.0, 0.0);
    float.layout.width = Length::Auto;
    float.layout.height = Length::Auto;
    float.layout.float = Float::Left;
    let mut boxed = static_block(0.0, 0.0);
    boxed.layout.height = Length::Auto;
    boxed.layout.min_width = Length::FitContent;
    let piece = || {
        let mut piece = sized(30.0, 10.0);
        (piece.layout.display, piece.layout.inline) = (Display::FlowRoot, true);
        piece
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), narrow),
            insert(Some(1), float),
            insert(Some(2), boxed),
            insert(Some(3), piece()),
            insert(Some(3), piece()),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[2].2, rects[3].2), (30.0, 30.0));
}

/// A replaced box with a percentage width contributes its keyword minimum width as if its content were nothing to a
/// min-content size (Edge 158, WPT css-sizing `replaced-percent-min-width-max-content`: a canvas with `width: 50%;
/// height: 100px; min-width: max-content` leaves its `width: min-content` block 0 wide, and is itself 100 wide).
#[test]
fn a_compressible_replaced_box_s_keyword_minimum_contributes_nothing() {
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut narrow = static_block(0.0, 100.0);
    narrow.layout.width = Length::MinContent;
    let mut canvas = static_block(0.0, 100.0);
    canvas.content = Some(7);
    canvas.layout.replaced = true;
    canvas.layout.width = Length::Percent(50.0);
    canvas.layout.min_width = Length::MaxContent;
    canvas.layout.aspect_ratio = Some(1.0);
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), narrow), insert(Some(1), canvas)], "");
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1].2, rects[2].2), (0.0, 100.0));
}

/// A wrapping row's max-content width is never below its widest item's min-content contribution (Edge 158, WPT
/// css-flexbox `intrinsic-size/row-wrap-002.tentative`: items of `width: 100px` and `width: 0; margin-left: -10px`
/// make a `width: max-content` row 100 wide, not 90).
#[test]
fn a_wrapping_row_s_max_content_width_holds_its_widest_item() {
    use crate::flex::FlexWrap;
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut row = sized(0.0, 100.0);
    row.layout.position = crate::flex::Position::Static;
    row.layout.width = Length::MaxContent;
    row.layout.wrap = FlexWrap::Wrap;
    let mut pulled = sized(0.0, 100.0);
    pulled.layout.margin.left = Length::Points(-10.0);
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), row), insert(Some(1), sized(100.0, 100.0)), insert(Some(1), pulled)],
        "",
    );
    assert_eq!(rects_of(&document, &ids)[1].2, 100.0);
}

/// A line's max-content width is never below its min-content one (Edge 158, WPT css-sizing
/// `min-content-le-max-content.tentative`: a 100 wide inline-block followed by one with `margin-right: -50px` makes a
/// `width: max-content` block 100 wide, not 50).
#[test]
fn a_line_s_max_content_width_is_at_least_its_min_content_width() {
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut boxed = static_block(0.0, 0.0);
    boxed.layout.width = Length::MaxContent;
    boxed.layout.height = Length::Auto;
    let piece = |width: f64, margin: f64| {
        let mut piece = sized(width, 50.0);
        (piece.layout.display, piece.layout.inline) = (Display::FlowRoot, true);
        piece.layout.margin.right = Length::Points(margin);
        piece
    };
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), boxed), insert(Some(1), piece(100.0, 0.0)), insert(Some(1), piece(0.0, -50.0))],
        "",
    );
    assert_eq!(rects_of(&document, &ids)[1].2, 100.0);
}

/// A size-contained flex row that its content sizes is as wide as its `contain-intrinsic-size`, not as its items
/// (Edge 158, WPT css-sizing `contain-intrinsic-size/contain-intrinsic-size-015`: an inline-flex box with `contain:
/// size; contain-intrinsic-size: 111px 222px` around a word is 111 x 222 inside its border).
#[test]
fn a_size_contained_flex_row_is_as_wide_as_its_contained_size() {
    use crate::flex::{Float, contain};
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut row = sized(0.0, 0.0);
    row.layout.position = crate::flex::Position::Static;
    row.layout.width = Length::Auto;
    row.layout.height = Length::Auto;
    row.layout.float = Float::Left;
    row.layout.contain = contain::SIZE;
    row.layout.contain_intrinsic_width = Length::Points(111.0);
    row.layout.contain_intrinsic_height = Length::Points(222.0);
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), row), insert(Some(1), sized(30.0, 10.0))], "");
    let rect = rects_of(&document, &ids)[1];
    assert_eq!((rect.2, rect.3), (111.0, 222.0));
}

/// A flex item's `min-width: fit-content` in a row of a definite width is its content's width within the room the row
/// leaves it (Edge 158, WPT css-sizing `keyword-sizes-on-flex-item-001`: `width: 0; min-width: fit-content` with 10
/// of margins in a 100 wide row is 90 wide, between its min-content 50 and its max-content 150).
#[test]
fn a_flex_item_fit_content_minimum_fits_the_row() {
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut row = sized(100.0, 50.0);
    row.layout.position = crate::flex::Position::Static;
    let mut item = static_block(0.0, 10.0);
    item.layout.min_width = Length::FitContent;
    item.layout.margin.left = Length::Points(5.0);
    item.layout.margin.right = Length::Points(5.0);
    let piece = || {
        let mut piece = sized(50.0, 10.0);
        (piece.layout.display, piece.layout.inline) = (Display::FlowRoot, true);
        piece
    };
    let mut operations = vec![insert(None, root), insert(Some(0), row), insert(Some(1), item)];
    operations.extend((0..3).map(|_| insert(Some(2), piece())));
    let ids = apply(&mut document, &operations, "");
    assert_eq!(rects_of(&document, &ids)[2].2, 90.0);
}

/// A box with a content keyword width has its content's block size measured at that width, not at its container's
/// (Edge 158, WPT css-sizing `keyword-sizes-on-flex-item-002`: in a 100 wide column, an item with `width:
/// max-content` around two words 150 wide in all is one line high; its automatic minimum height was two lines).
#[test]
fn a_keyword_width_is_the_width_a_block_size_is_measured_at() {
    use crate::flex::FlexDirection;
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut column = sized(100.0, 100.0);
    column.layout.position = crate::flex::Position::Static;
    column.layout.direction = FlexDirection::Column;
    let mut item = static_block(0.0, 0.0);
    item.layout.width = Length::MaxContent;
    item.layout.height = Length::Auto;
    let piece = || {
        let mut piece = sized(50.0, 10.0);
        (piece.layout.display, piece.layout.inline) = (Display::FlowRoot, true);
        piece
    };
    let mut operations = vec![insert(None, root), insert(Some(0), column), insert(Some(1), item)];
    operations.extend((0..3).map(|_| insert(Some(2), piece())));
    let ids = apply(&mut document, &operations, "");
    let rect = rects_of(&document, &ids)[2];
    assert_eq!((rect.2, rect.3), (150.0, 10.0));
}

/// Vertical lines as Edge 158 lays them out (CSS Writing Modes 3 §4.2, §4.3; Chromium's
/// `ComputedStyle::GetFontBaseline`, `LogicalBoxFragment::BaselineMetrics`, `IsFlippedLinesWritingMode`): in
/// `vertical-rl` and `vertical-lr` the baseline is central (a 50 px box and 16 px text make a line of 50, not of 54
/// with the text's descent under the box), and the line-over side is the right in both (`top` goes right, `bottom`
/// left, a positive length raises to the right). `sideways-rl` keeps the alphabetic baseline.
#[test]
fn vertical_lines_align_about_the_central_baseline() {
    use crate::flex::{VerticalAlign, WritingMode};
    use crate::retained::Strut;
    let lay_out = |mode: WritingMode| -> Vec<(f64, f64, f64, f64)> {
        let (mut document, font) = document();
        let mut text = String::new();
        let within = |mut style: Style| {
            style.layout.writing_mode = mode;
            style
        };
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut block = within(sized(0.0, 200.0));
        block.layout.display = Display::Block;
        block.layout.width = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        // Inline-blocks: an empty `display: inline` box takes no width or height (CSS 2.1 §10.2, §10.5).
        let atomic = |width: f64, height: f64| {
            let mut style = within(inline_level(sized(width, height)));
            style.layout.display = Display::FlowRoot;
            style
        };
        let aligned = |align: VerticalAlign| {
            let mut style = atomic(20.0, 10.0);
            style.layout.vertical_align = align;
            style
        };
        let ids = apply(
            &mut document,
            &[
                insert(None, root),
                insert(Some(0), block),
                insert(Some(1), atomic(50.0, 40.0)),
                insert(Some(1), aligned(VerticalAlign::Top)),
                insert(Some(1), aligned(VerticalAlign::Bottom)),
                insert(Some(1), aligned(VerticalAlign::Length(5.0))),
                insert(
                    Some(1),
                    within(inline_level(text_leaf(Style::default(), font, &mut text, "ab"))),
                ),
            ],
            &text,
        );
        rects_of(&document, &ids)[1..].to_vec()
    };
    let expected = vec![
        (0.0, 0.0, 50.0, 200.0),
        (0.0, 0.0, 50.0, 40.0),
        (30.0, 40.0, 20.0, 10.0),
        (0.0, 50.0, 20.0, 10.0),
        (20.0, 60.0, 20.0, 10.0),
        (17.0, 70.0, 16.0, 16.0),
    ];
    assert_eq!(lay_out(WritingMode::VerticalRl), expected);
    assert_eq!(lay_out(WritingMode::VerticalLr), expected);
    // Alphabetic: the box on the baseline, the strut's descent (5) under it, on the left.
    let sideways = lay_out(WritingMode::SidewaysRl);
    assert_eq!(sideways[0], (0.0, 0.0, 55.0, 200.0));
    assert_eq!(sideways[1], (5.0, 0.0, 50.0, 40.0));
}

/// An inline-level absolute box after the last content of its lines has its static position where that content ends,
/// on its line, not at the start of a line after it (Chromium `inline_layout_algorithm.cc`, `PlaceOutOfFlowObjects`;
/// Edge 158, WPT css-writing-modes `abs-pos-non-replaced-vlr-003`, `-vrl-002`): "abcd ef" then the box, in a block
/// 60 wide and 40 high. Horizontally one line, the box after its 52; vertically two lines of 18, the box after "ef"
/// (16) on the second.
#[test]
fn an_inline_level_absolute_box_after_the_last_content_stays_on_its_line() {
    use crate::flex::{Direction, WritingMode};
    use crate::retained::Strut;
    let lay_out = |mode: WritingMode, rtl: bool| {
        let (mut document, font) = document();
        let mut text = String::new();
        let flow = |mut style: Style| {
            style.layout.writing_mode = mode;
            if rtl {
                style.layout.text_direction = Direction::Rtl;
            }
            style
        };
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut cb = sized(60.0, 40.0);
        cb.layout.display = Display::Block;
        cb.layout.position = Position::Relative;
        cb.strut = Some(Strut { font, style: SET });
        let mut span = Style::default();
        span.layout.display = Display::FlowRoot;
        span.layout.inline = true;
        span.layout.position = Position::Absolute;
        span.layout.inset = EdgeLengths::AUTO;
        span.strut = Some(Strut { font, style: SET });
        let operations = [
            insert(None, root),
            insert(Some(0), flow(cb)),
            insert(Some(1), flow(inline_level(text_leaf(Style::default(), font, &mut text, "abcd ef")))),
            insert(Some(1), flow(span)),
            insert(Some(3), flow(inline_level(text_leaf(Style::default(), font, &mut text, "x")))),
        ];
        let ids = apply(&mut document, &operations, &text);
        let rect = rects_of(&document, &ids)[3];
        [rect.0, rect.1, rect.2, rect.3]
    };
    assert_eq!(lay_out(WritingMode::HorizontalTb, false), [52.0, 0.0, 8.0, 18.0]);
    assert_eq!(lay_out(WritingMode::VerticalLr, false), [18.0, 16.0, 18.0, 8.0]);
    assert_eq!(lay_out(WritingMode::VerticalRl, false), [24.0, 16.0, 18.0, 8.0]);
    // Right to left, lines start at the right (vertically, at the bottom) and the box's own start edge, its right
    // (bottom) one, is where the content before it ends (CSS 2.1 §10.3.7: `right` is set to the static position;
    // Edge 158, WPT css-writing-modes `abs-pos-non-replaced-vlr-009`, `-011`): the line of 52 ends 8 from the left;
    // "ef" ends 24 from the top.
    assert_eq!(lay_out(WritingMode::HorizontalTb, true), [0.0, 0.0, 8.0, 18.0]);
    assert_eq!(lay_out(WritingMode::VerticalLr, true), [18.0, 16.0, 18.0, 8.0]);
    assert_eq!(lay_out(WritingMode::VerticalRl, true), [24.0, 16.0, 18.0, 8.0]);
}

/// An absolute box below a static box whose direction or writing mode is not its containing block's is placed by
/// that containing block's physical edges, and its static position is its parent's (CSS Writing Modes 3 §7.1;
/// Chromium `out_of_flow_layout_part.cc`; Edge 158, WPT css-writing-modes `dynamic-offset-rtl-001`: `left: 0` under
/// a right-to-left `html` is at the left; `orthogonal-static-position-margin`: 20 of right margin from the right
/// edge of a right-to-left or vertical-rl parent).
#[test]
fn an_absolute_box_below_a_box_of_another_frame_keeps_its_containing_block_s_edges() {
    use crate::flex::{Direction, WritingMode};
    let block = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = Display::Block;
        style.layout.box_sizing = BoxSizing::ContentBox;
        style.layout.position = Position::Static;
        style
    };
    let rtl = |mut style: Style| {
        style.layout.text_direction = Direction::Rtl;
        style
    };
    let vertical = |mut style: Style| {
        style.layout.writing_mode = WritingMode::VerticalRl;
        style
    };
    let absolute = |mut style: Style, inset: EdgeLengths| {
        style.layout.position = Position::Absolute;
        style.layout.inset = inset;
        style
    };
    let lay_out = |nodes: &[(usize, Style)]| -> Vec<[f64; 4]> {
        let (mut document, _) = document();
        let mut operations = vec![insert(None, block(1000.0, 600.0))];
        for &(parent, style) in nodes {
            operations.push(insert(Some(parent), style));
        }
        let ids = apply(&mut document, &operations, "");
        rects_of(&document, &ids)[1..]
            .iter()
            .map(|rect| [rect.0, rect.1, rect.2, rect.3])
            .collect()
    };
    let points = Length::Points;
    // Insets: a right-to-left block 300 wide, a right-to-left block 100 wide in it with
    // 10 of right padding, and in that one a box 10 from the root's left, one 5 from its right, and one without
    // insets, at the inner block's content box's right.
    let mut inner = rtl(block(100.0, 50.0));
    inner.layout.padding.right = points(10.0);
    inner.layout.margin.top = points(30.0);
    let left = EdgeLengths { left: points(10.0), top: points(5.0), ..EdgeLengths::AUTO };
    let right = EdgeLengths { right: points(5.0), bottom: points(0.0), ..EdgeLengths::AUTO };
    assert_eq!(
        lay_out(&[
            (0, rtl(block(300.0, 200.0))),
            (1, inner),
            (2, absolute(rtl(block(20.0, 10.0)), left)),
            (2, absolute(rtl(block(20.0, 10.0)), right)),
            (2, absolute(rtl(block(20.0, 10.0)), EdgeLengths::AUTO)),
        ])[2..],
        [[10.0, 5.0, 20.0, 10.0], [975.0, 590.0, 20.0, 10.0], [270.0, 30.0, 20.0, 10.0]]
    );
    // Static positions: a relative block 400 wide holds a block 200 wide, right to left or vertical-rl, whose
    // absolute child has 20 of right margin: 20 from the block's right edge.
    let mut cb = block(400.0, 100.0);
    cb.layout.position = Position::Relative;
    let mut child = absolute(vertical(block(50.0, 50.0)), EdgeLengths::AUTO);
    child.layout.margin.right = points(20.0);
    for parent in [rtl(block(200.0, 100.0)), vertical(block(200.0, 100.0))] {
        assert_eq!(lay_out(&[(0, cb), (1, parent), (2, child)])[2], [130.0, 0.0, 50.0, 50.0]);
    }
}

/// Right to left, an inline-level absolute box alone on an empty line has its end at the place the alignment gives a line of
/// no width beside the floats (Chromium 152, WPT css-position
/// `static-position/inline-level-absolute-in-block-level-context-008` to `-010`): in a block 100 wide, beside a float
/// 50 wide at the left, a box 50 wide is at 25 centered and at 0 aligned left; beside one at the right, at 0.
#[test]
fn an_inline_level_absolute_box_on_an_empty_right_to_left_line_ends_where_the_alignment_says() {
    use crate::flex::{Direction, Float};
    use crate::retained::Strut;
    use crate::text::TextAlign;
    let lay_out = |align: TextAlign, side: Float| {
        let (mut document, font) = document();
        let mut text = String::new();
        let rtl = |mut style: Style| {
            style.layout.text_direction = Direction::Rtl;
            style.layout.position = Position::Static;
            style
        };
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut cb = rtl(sized(100.0, 100.0));
        cb.layout.display = Display::Block;
        cb.layout.position = Position::Relative;
        cb.strut = Some(Strut { font, style: TextStyle { align, ..SET } });
        let mut float = rtl(sized(50.0, 50.0));
        float.layout.display = Display::Block;
        float.layout.float = side;
        let mut absolute = rtl(sized(50.0, 50.0));
        absolute.layout.display = Display::FlowRoot;
        absolute.layout.inline = true;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inset = EdgeLengths::AUTO;
        let operations = [
            insert(None, root),
            insert(Some(0), cb),
            insert(Some(1), float),
            insert(Some(1), rtl(inline_level(text_leaf(Style::default(), font, &mut text, " ")))),
            insert(Some(1), absolute),
        ];
        let ids = apply(&mut document, &operations, &text);
        let rect = rects_of(&document, &ids)[4];
        [rect.0, rect.1]
    };
    assert_eq!(lay_out(TextAlign::Center, Float::Left), [25.0, 0.0]);
    // `text-align: left` is the end there, `right` the start.
    assert_eq!(lay_out(TextAlign::End, Float::Left), [0.0, 0.0]);
    assert_eq!(lay_out(TextAlign::Start, Float::Right), [0.0, 0.0]);
}

/// The audit of the command budget, finding 1: text that draws nothing (a megabyte under `display: none`) buys no
/// clips, fills or borders. 100 nested clipping boxes over 4 000 boxes, every other one fixed and all of different
/// z-indices, ask for 400 000 commands: refused with the text as without it.
#[test]
fn hidden_text_buys_no_commands_of_other_kinds() {
    // Deep trees: on a stack of the size the depth limit is held to, 1 MiB in release (the hosts' bound) and
    // 4 MiB in debug, whose frames went past a test thread's 2 MiB on main 3fdc464.
    let size = if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 };
    let worker = std::thread::Builder::new().stack_size(size).spawn(deep_hidden_text_buys_no_commands_of_other_kinds).unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

fn deep_hidden_text_buys_no_commands_of_other_kinds() {
    use crate::flex::Position;
    for hidden_text in [false, true] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(400.0, 400.0);
        root.layout.display = Display::Block;
        let mut operations = vec![insert(None, root)];
        if hidden_text {
            let mut hidden = text_leaf(sized(10.0, 10.0), font, &mut text, &"ab ".repeat(350_000));
            hidden.layout.display = Display::None;
            operations.push(insert(Some(0), hidden));
        }
        let first_wrapper = operations.len();
        for depth in 0..100 {
            let mut wrapper = sized(300.0, 300.0);
            wrapper.layout.display = Display::Block;
            wrapper.layout.overflow = Overflow::Hidden;
            let parent = if depth == 0 { 0 } else { first_wrapper + depth - 1 };
            operations.push(insert(Some(parent), wrapper));
        }
        for index in 0..4_000 {
            let mut boxed = sized(10.0, 10.0);
            boxed.rgba = 0x1000_00ff;
            boxed.layout.position = if index % 2 == 1 { Position::Fixed } else { Position::Relative };
            boxed.z_index = Some(index + 1);
            operations.push(insert(Some(first_wrapper + 99), boxed));
        }
        apply(&mut document, &operations, &text);
        let budget = document.command_budget();
        // The bytes and a line for the leaf.
        assert_eq!(budget.text, if hidden_text { 1_050_001 } else { 0 });
        let counts = document.paint(&mut DisplayList::default());
        assert!(counts.over_budget, "hidden text: {hidden_text}, {counts:?}, {budget:?}");
        assert_eq!(counts.commands, budget.others + 1);
        // The walk stopped there: it went to every context before (the audit, finding 3), each one under the 100
        // wrappers it is entered through (`layers_of`'s visits).
        let visits = LAYER_VISITS.with(|visits| visits.get());
        assert!(visits < 4_000 * 101 / 2, "{visits} visits: the walk went on past the budget");
    }
}

/// An empty leaf draws its one line within the budget: a page whose only text was an empty textarea had a text budget
/// of 0 bytes, its line was past it, and the whole list was refused (FrogLight: "reading the display list: status 6",
/// the page never drawn).
#[test]
fn an_empty_text_leaf_alone_is_within_the_command_budget() {
    let (mut document, font) = document();
    let mut text = String::new();
    let root = sized(200.0, 100.0);
    let leaf = text_leaf(sized(100.0, 50.0), font, &mut text, "");
    apply(&mut document, &[insert(None, root), insert(Some(0), leaf)], &text);
    assert_eq!(document.command_budget().text, 1);
    let mut list = DisplayList::default();
    let counts = document.paint(&mut list);
    assert!(!counts.over_budget, "{counts:?}: {:?}", list.commands);
}

/// The audit of the command budget, finding 2: a removed leaf's text leaves the budget with it.
#[test]
fn a_removed_text_leaf_leaves_the_command_budget() {
    let (mut document, font) = document();
    let mut text = String::new();
    let root = sized(200.0, 100.0);
    let leaf = text_leaf(sized(20.0, 50.0), font, &mut text, &"ab ".repeat(1_000));
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), leaf)], &text);
    assert_eq!(document.command_budget().text, 3_001);
    apply(&mut document, &[Mutation::RemoveSubtree { target: NodeRef::Existing(ids[1]) }], "");
    assert_eq!(document.command_budget(), crate::retained::CommandBudget { others: 32 + 4096, text: 0 });
}

/// The audit of the command budget, mutant X3: once the list is past its budget, a glyph reaches no sink, whatever
/// called for it.
#[test]
fn glyphs_past_the_budget_reach_no_sink() {
    let mut list = DisplayList::default();
    let mut out = Counting {
        sink: &mut list,
        counts: PaintCounts::default(),
        clips: 0,
        shift: Map::IDENTITY,
        budget: crate::retained::CommandBudget { others: 1, text: 0 },
        texts: 0,
        rules: 0,
        fragments: 0,
        tape: None,
    };
    let glyph = PaintGlyph { character: 'a', x: 0.0, upright: false };
    out.glyph(glyph);
    let fill = |rgba: u32| PaintCommand::PopClip { node: NodeId { epoch: 1, slot: rgba, generation: 1 } };
    out.clips = 2;
    out.command(fill(1));
    out.glyph(glyph);
    out.command(fill(2));
    out.glyph(glyph);
    assert!(out.counts.over_budget);
    assert_eq!((out.counts.commands, out.counts.glyphs), (2, 3));
    assert_eq!((list.commands.len(), list.glyphs.len()), (1, 2));
}

/// Overflow by axis (`overflow-x` beside another `overflow-y`, lot 48).
mod overflow_axes;

/// Absolute boxes out of the clips and scrolls of the boxes that do not contain them.
mod absolute_clips;

/// A band of the page painted: what cannot show in it, or in the clips it is in, left out.
mod bands;

/// Text in a vertical writing mode.
mod vertical_text;

/// A column flex item in a perpendicular writing mode: its main size is its inline size, its base size and its
/// content-based minimum its own intrinsic inline sizes, a percentage inline size inside it unresolved where the
/// container's height is indefinite, not the fallback room an orthogonal box is laid out in (Chromium 158,
/// `flex_layout_algorithm.cc` `ConstructAndAppendFlexItems`; Edge 158, WPT css-flexbox
/// `flex-minimum-height-flex-items-025`, `percentage-heights-003`).
#[test]
fn a_perpendicular_column_item_takes_its_own_intrinsic_inline_size() {
    use crate::flex::WritingMode;
    let vertical = |mut style: Style| {
        style.layout.writing_mode = WritingMode::VerticalRl;
        style
    };
    let column = |width: Option<f64>| {
        let mut style = block_of(width, None);
        style.layout.display = Display::Flex;
        style.layout.direction = FlexDirection::Column;
        style.layout.align_items = Align::Stretch;
        style
    };
    let mut full = block_of(None, None);
    full.layout.height = Length::Percent(100.0);
    let full = vertical(full);
    // `flex-basis: 100px; height: 200px` around `height: 100%`: the item's height does not raise its minimum.
    let mut item = vertical(block_of(Some(100.0), Some(200.0)));
    item.layout.basis = Length::Points(100.0);
    let rects = lay_out(&[(None, column(Some(100.0))), (Some(0), item), (Some(1), full)]);
    assert_eq!(rects[1][3], 100.0, "the item flexed to its basis: {rects:?}");
    assert_eq!(rects[2][3], 100.0, "{rects:?}");
    // An indefinite column at least 100 high: the item's base size is its content's (none), then it grows to 100.
    let mut container = column(None);
    container.layout.min_height = Length::Percent(100.0);
    let mut item = vertical(block_of(None, None));
    item.layout.grow = 1.0;
    let rects = lay_out(&[
        (None, block_of(None, Some(100.0))),
        (Some(0), container),
        (Some(1), item),
        (Some(2), full),
    ]);
    assert_eq!(rects[1][3], 100.0, "not the initial containing block's 600: {rects:?}");
    assert_eq!(rects[2][3], 100.0, "{rects:?}");
}

/// A line that does not fit beside a float goes below it only in a container that wraps its lines (Chromium 158
/// `inline/inline_layout_algorithm.cc`, `InlineLayoutAlgorithm::Layout`: `Node().Style().ShouldWrapLine()`). Edge
/// 158, WPT css-overflow `text-overflow-006`: in a `white-space: pre` block 100 wide, 80 of text beside a 40 wide
/// right float stays on the float's line, and the block is one line high; a block that wraps puts it below.
#[test]
fn a_line_stays_beside_a_float_in_a_container_that_does_not_wrap() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    use crate::text::WhiteSpace;
    let lay_out = |white_space: WhiteSpace| {
        let (mut document, font) = document();
        let mut text = String::new();
        let set = TextStyle { white_space, ..SET };
        let mut block = sized(100.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.position = Position::Static;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: set });
        let mut float = sized(40.0, 18.0);
        float.layout.display = Display::Block;
        float.layout.float = Float::Right;
        let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, "abcdefghij"));
        if let Some(leaf) = leaf.text.as_mut() {
            leaf.style = set;
        }
        let ids = apply(
            &mut document,
            &[insert(None, block), insert(Some(0), float), insert(Some(0), leaf)],
            &text,
        );
        let rects = rects_of(&document, &ids);
        // The block's height and the text's top (its 16 px content area, 1 below its 18 px line's top).
        (rects[0].3, rects[2].1)
    };
    assert_eq!(lay_out(WhiteSpace::Pre), (18.0, 1.0));
    assert_eq!(lay_out(WhiteSpace::Normal), (36.0, 19.0));
}

/// The lines of the inline-box tests below: a 300 wide static block with the test font (lines of 18, letters 8 wide,
/// a space 4), "ab", a break, "cd " and a span that holds "ef", a break, "gh", `absolute` and " ij". Returns the
/// absolute box's rectangle; `relative_span` says which of the block and the span is positioned.
fn absolute_in_a_span(relative_span: bool, absolute: Style) -> (f64, f64, f64, f64) {
    use crate::flex::Position;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.layout.margin.left = Length::Points(50.0);
    block.layout.position = if relative_span { Position::Static } else { Position::Relative };
    block.strut = Some(Strut { font, style: SET });
    let mut span = inline_level(Style::default());
    span.layout.display = Display::Block;
    span.layout.position = if relative_span { Position::Relative } else { Position::Static };
    span.strut = Some(Strut { font, style: SET });
    let leaf = |text: &mut String, string: &str| {
        let mut leaf = inline_level(text_leaf(Style::default(), font, text, string));
        leaf.layout.display = Display::Block;
        leaf
    };
    let line_break = || {
        let mut line_break = inline_level(Style::default());
        line_break.layout.display = Display::Block;
        line_break.strut = Some(Strut { font, style: SET });
        line_break.line_break = true;
        line_break
    };
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), block),
            insert(Some(1), leaf(&mut text, "ab")),
            insert(Some(1), line_break()),
            insert(Some(1), leaf(&mut text, "cd ")),
            insert(Some(1), span),
            insert(Some(5), leaf(&mut text, "ef")),
            insert(Some(5), line_break()),
            insert(Some(5), leaf(&mut text, "gh")),
            insert(Some(5), absolute),
            insert(Some(5), leaf(&mut text, " ij")),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (50.0, 0.0, 300.0, 54.0), "three lines");
    rects[9]
}

/// An absolute box inside an inline box is laid out in its containing block with its insets, not left at its static
/// position (Edge 158, WPT css-overflow `line-clamp/line-clamp-with-abspos-015`, `-016`, `-024`). A positioned inline
/// box is that containing block (CSS 2.1 §10.1; Chromium 158 `out_of_flow_layout_part.cc`,
/// `OutOfFlowLayoutPart::AddInlineContainingBlockInfo`): from its first fragment's start (20 into the second line,
/// whose content area is from 19) to its last fragment's end (36 into the third line, down to 53). Else an ancestor
/// is: the relative block, its corner at 50, 0.
#[test]
fn an_absolute_box_in_an_inline_box_is_laid_out_in_its_containing_block() {
    use crate::flex::Position;
    let absolute = |inline: bool, insets: [Length; 4]| {
        let mut absolute = sized(10.0, 10.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inline = inline;
        let [left, top, right, bottom] = insets;
        absolute.layout.inset = EdgeLengths { left, top, right, bottom };
        absolute
    };
    let (auto, at) = (Length::Auto, Length::Points);
    for inline in [false, true] {
        // The relative span's box: from (50 + 20, 19) to (50 + 36, 53).
        let rect = absolute_in_a_span(true, absolute(inline, [at(3.0), at(5.0), auto, auto]));
        assert_eq!(rect, (73.0, 24.0, 10.0, 10.0), "inline: {inline}");
        let rect = absolute_in_a_span(true, absolute(inline, [auto, auto, at(0.0), at(1.0)]));
        assert_eq!(rect, (76.0, 42.0, 10.0, 10.0), "inline: {inline}");
        // The relative block's.
        let rect = absolute_in_a_span(false, absolute(inline, [at(3.0), at(5.0), auto, auto]));
        assert_eq!(rect, (53.0, 5.0, 10.0, 10.0), "inline: {inline}");
        let rect = absolute_in_a_span(false, absolute(inline, [auto, auto, at(0.0), at(1.0)]));
        assert_eq!(rect, (340.0, 43.0, 10.0, 10.0), "inline: {inline}");
    }
    // Without insets, its static position either way: after "gh" and the space of " ij" on the third line when it is
    // inline-level (as an absolute box after a text's end), below that line at the block's start when it is
    // block-level.
    for relative_span in [false, true] {
        let rect = absolute_in_a_span(relative_span, absolute(true, [auto; 4]));
        assert_eq!(rect, (70.0, 36.0, 10.0, 10.0), "relative span: {relative_span}");
        let rect = absolute_in_a_span(relative_span, absolute(false, [auto; 4]));
        assert_eq!(rect, (50.0, 54.0, 10.0, 10.0), "relative span: {relative_span}");
    }
}

/// A positioned inline box that is on no line (alone in its block, empty: the run has no line box, css-inline-3
/// "invisible line boxes") gives no box to an absolute box in it: that one stays at its static position whatever its
/// insets, the block's corner here (Edge 158, WPT css-position `nested-inline-abspos-child`: `top: 0; left: 0` in an
/// empty relative span nested in empty spans, at the block's place; css-inline `empty-span-scroll`), not at the
/// initial containing block's. An empty box on a line with text has a fragment there, and is a containing block.
#[test]
fn an_absolute_box_in_an_empty_positioned_inline_box_stays_at_its_static_position() {
    use crate::flex::Position;
    use crate::retained::Strut;
    for with_text in [false, true] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut block = sized(300.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.height = Length::Auto;
        block.layout.margin.left = Length::Points(50.0);
        block.strut = Some(Strut { font, style: SET });
        let mut first = inline_level(text_leaf(Style::default(), font, &mut text, "ab"));
        first.layout.display = Display::Block;
        let mut span = inline_level(Style::default());
        span.layout.display = Display::Block;
        span.layout.position = Position::Relative;
        span.strut = Some(Strut { font, style: SET });
        let mut absolute = sized(10.0, 10.0);
        absolute.layout.display = Display::Block;
        absolute.layout.position = Position::Absolute;
        absolute.layout.inset = EdgeLengths {
            left: Length::Points(0.0),
            top: Length::Points(0.0),
            right: Length::Auto,
            bottom: Length::Auto,
        };
        let mut mutations = vec![insert(None, root), insert(Some(0), block)];
        if with_text {
            mutations.push(insert(Some(1), first));
        }
        mutations.push(insert(Some(1), span));
        mutations.push(insert(Some(mutations.len() - 1), absolute));
        let ids = apply(&mut document, &mutations, &text);
        let rects = rects_of(&document, &ids);
        let (absolute, span) = (rects[rects.len() - 1], rects[rects.len() - 2]);
        if with_text {
            // At the span's fragment after "ab", its corner.
            assert_eq!((absolute.0, absolute.1), (span.0, span.1));
            assert!(absolute.0 > 50.0);
        } else {
            assert_eq!((absolute.0, absolute.1), (50.0, rects[1].1));
        }
    }
}

/// A float after a text that ends with a newline its `white-space` keeps is on the next line, as after a `<br>`
/// (Chromium 158 `inline/line_breaker.cc`, `LineBreaker::HandleForcedLineBreak`: the line is done at the break;
/// Edge 158, WPT css-overflow `line-clamp/line-clamp-with-floats-003`, `line-clamp-with-abspos-025`): after "ab\n" it
/// is at 18 and "cd" goes beside it; after "ab" with collapsing white space, at the first line's top. A float too
/// wide for the block is there too, the next line below it when the lines wrap (`line-clamp-auto-015`, pre-wrap:
/// not below where it sent that line).
#[test]
fn a_float_after_a_kept_newline_is_on_the_next_line() {
    use crate::flex::{Float, Position};
    use crate::retained::Strut;
    use crate::text::WhiteSpace;
    for (white_space, width, top, height) in [
        (WhiteSpace::Pre, 10.0, 18.0, 36.0),
        (WhiteSpace::PreWrap, 10.0, 18.0, 36.0),
        (WhiteSpace::Normal, 10.0, 0.0, 18.0),
        (WhiteSpace::PreWrap, 400.0, 18.0, 46.0),
        // Lines that do not wrap stay beside it, overflowing (`InlineLayoutAlgorithm::Layout`).
        (WhiteSpace::Pre, 400.0, 18.0, 36.0),
    ] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut block = sized(300.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut first = inline_level(text_leaf(Style::default(), font, &mut text, "ab\n"));
        first.text.as_mut().unwrap().style.white_space = white_space;
        let mut float = sized(width, 10.0);
        float.layout.display = Display::Block;
        float.layout.position = Position::Static;
        float.layout.float = Float::Left;
        let after = inline_level(text_leaf(Style::default(), font, &mut text, "cd"));
        let ids = apply(
            &mut document,
            &[insert(None, block), insert(Some(0), first), insert(Some(0), float), insert(Some(0), after)],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[2].0, rects[2].1), (0.0, top), "{white_space:?} {width}");
        assert_eq!(rects[0].3, height, "{white_space:?} {width}");
    }
}

/// What comes after a run's last forced break and makes no line (end edges, an empty inline box, collapsed white
/// space) is on no line box, as Chromium's line breaker makes none there (`inline/line_breaker.cc`,
/// `LineBreaker::BreakLine`; css-inline-3 "invisible line boxes"). Edge 158 then reports
/// - an inline box that opened on an earlier line down to the last line it has text on, though its end edge is on
///   none (WPT css-overflow `line-clamp/line-clamp-with-abspos-017`: `Line 3 <span>hidden<br>fdg<br> </span>` is two
///   lines tall): here it opens on the first line and has "gh" on the third, the box from 1 to 53;
/// - an empty inline box there at the run's bottom, not at its top (WPT css-overflow `line-clamp/line-clamp-037`:
///   `Line 5 <br><span></span>` at 160 under five lines of 32): here at 54.
#[test]
fn inline_boxes_after_the_last_break_of_a_run() {
    use crate::flex::Position;
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let span = || {
        let mut span = inline_level(Style::default());
        span.layout.display = Display::Block;
        span.layout.position = Position::Static;
        span.strut = Some(Strut { font, style: SET });
        span
    };
    let line_break = || {
        let mut line_break = span();
        line_break.line_break = true;
        line_break
    };
    let mut leaf = |string: &str| inline_level(text_leaf(Style::default(), font, &mut text, string));
    let operations = [
        insert(None, block),
        insert(Some(0), leaf("ab ")),
        // 2: opens on the first line, holds "cd" and "gh" on the next two, closes after the last break.
        insert(Some(0), span()),
        insert(Some(2), leaf("ef")),
        insert(Some(2), line_break()),
        insert(Some(2), leaf("cd")),
        insert(Some(2), line_break()),
        insert(Some(2), leaf("gh")),
        insert(Some(2), line_break()),
        insert(Some(2), leaf(" ")),
        // 10: empty, after the last break.
        insert(Some(0), span()),
        insert(Some(0), leaf(" ")),
    ];
    let ids = apply(&mut document, &operations, &text);
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[0], (0.0, 0.0, 300.0, 54.0), "three lines");
    assert_eq!(rects[2], (0.0, 1.0, 36.0, 52.0), "from the first line to the third");
    assert_eq!(rects[10], (0.0, 54.0, 0.0, 0.0), "below the last line");
}

/// A line holding nothing but an atomic inline still holds its container's strut (CSS 2.1 §10.8: the strut is on every
/// line box; Edge 158, WPT css-writing-modes `range-input-appearance-native-horizontal`: a range input, its baseline
/// on its border box's bottom, ends its line the strut's descent below that, not at its margin box). A box 16 high
/// with margins of 2 above and below: its baseline 18 down the line (its margin and border box), the strut's 13 down
/// in its 18; the line ends 5 below the baseline, 23 high, whatever the edge the box synthesizes its baseline from.
#[test]
fn a_line_with_only_an_atomic_inline_holds_its_strut() {
    use crate::flex::{BaselineEdge, InlineBaseline};
    use crate::retained::Strut;
    for (edge, line) in [(BaselineEdge::Border, 23.0), (BaselineEdge::Margin, 20.0 + 5.0 - 0.0)] {
        let (mut document, font) = document();
        let mut block = sized(300.0, 0.0);
        block.layout.display = Display::Block;
        block.layout.height = Length::Auto;
        block.strut = Some(Strut { font, style: SET });
        let mut boxed = sized(100.0, 16.0);
        boxed.layout.display = Display::FlowRoot;
        boxed.layout.inline = true;
        boxed.layout.margin = EdgeLengths {
            top: Length::Points(2.0),
            bottom: Length::Points(2.0),
            ..padding(Length::Points(0.0))
        };
        boxed.layout.inline_baseline = InlineBaseline { ignores_overflow: true, edge };
        // Its own font, as a form control has (the page's range input: 13.33 px): no line, so no baseline of its own.
        boxed.strut = Some(Strut { font, style: SET });
        let ids = apply(&mut document, &[insert(None, block), insert(Some(0), boxed)], "");
        let rects = document.snapshot().rects.to_vec();
        let rect_of = |id| {
            let rect = rects.iter().find(|rect| rect.id == id).unwrap();
            (rect.x, rect.y, rect.width, rect.height)
        };
        assert_eq!(rect_of(ids[1]).1, 2.0, "{edge:?}");
        assert_eq!(rect_of(ids[0]).3, line, "{edge:?}: the line's height");
    }
}

/// As above, for a container whose lines are a run between blocks (its runs are kept by the same identity): after an
/// empty decorated block, only the container finds its columns' frame and runs, and its lines are drawn in its columns.
/// Kills the entry made only for a container of lines alone (this session's mutants, 26/11).
#[test]
fn a_container_of_runs_after_an_empty_block_keeps_its_own_identity() {
    use crate::flex::Multicol;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut empty = static_block(0.0, 10.0);
    empty.layout.width = Length::Auto;
    empty.rgba = 0x00ff_00ff;
    let (block, leaf) = column_paragraph(font, &mut text, 6);
    let mut after = static_block(0.0, 20.0);
    after.layout.width = Length::Auto;
    let mut container = static_block(300.0, 0.0);
    container.layout.height = Length::Auto;
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    container.strut = block.strut;
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), empty), insert(Some(0), container), insert(Some(2), leaf), insert(Some(2), after)],
        &text,
    );
    let fills: Vec<(f64, f64, f64, f64)> = document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Fill { node, rect, .. } if node == ids[1] => Some((rect.x, rect.y, rect.width, rect.height)),
            _ => None,
        })
        .collect();
    assert_eq!(fills, [(0.0, 0.0, 1000.0, 10.0)]);
    let columns: Vec<f64> = drawn_lines(&document, ids[3]).iter().map(|line| line.0).collect();
    assert_eq!(columns, [0.0, 0.0, 0.0, 104.0, 104.0, 104.0]);
    let identities: Vec<_> =
        document.slots.iter().filter_map(|slot| slot.node.and_then(|node| node.layout)).collect();
    let framed = identities.iter().filter(|id| document.engine.column_lines(id.era, id.children).is_some()).count();
    let with_runs = identities.iter().filter(|id| document.engine.column_runs(id.era, id.children).is_some()).count();
    assert_eq!((framed, with_runs), (1, 1));
}


/// The audit of main (26/11, fa7cdb1's W1 to W3): `move_run_boxes` walks the columns of a box on several of them
/// within a budget (twice the columns and the children); past it, the columns between a box's first and last are taken
/// whole, each to the tallest column's end. Two spans over the columns of a container 115 high with `column-fill:
/// auto` (five lines of 20 a column): the first on columns 0 to 7, the second on 7 to 15, whose last line is followed
/// by a line 90 high, the tallest column. Walked, each span's union is exact: its columns' own lines, the middle ones
/// 100 high. With a budget of 9 (a test's, as real boxes rarely pass theirs), the first (8 columns) is walked, the
/// second (9) is past it, its union down to the tallest column's end, 10 lower. Kills the budget ignored or never spent
/// (the second exact) and the fallback always taken (the first 10 taller, or both with the box's own budget).
#[test]
fn a_box_over_many_columns_is_walked_within_its_budget() {
    use crate::flex::pass::multicol::RUN_BOX_WALK_BUDGET;
    use crate::flex::{Multicol, multicol_flags};
    let layout = || {
        lines_container(
            |container| {
                container.layout.height = Length::Points(115.0);
                container.multicol =
                    Some(Multicol { count: 3, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
            },
            |font, text| {
                let (first, first_leaf) = column_span(font, text, 36, 0.0);
                let (second, second_leaf) = column_span(font, text, 40, 0.0);
                let (_, mut tall) = column_paragraph(font, text, 1);
                if let Some(tall_text) = tall.text.as_mut() {
                    tall_text.style.line_height = crate::text::LineHeight::Length(90.0);
                }
                vec![(None, first), (Some(0), first_leaf), (None, second), (Some(2), second_leaf), (None, tall)]
            },
        )
    };
    for budget in [None, Some(9)] {
        RUN_BOX_WALK_BUDGET.set(budget);
        let (document, ids) = layout();
        RUN_BOX_WALK_BUDGET.set(None);
        let first: Vec<f64> = drawn_lines(&document, ids[3]).iter().map(|line| line.0).collect();
        let second: Vec<f64> = drawn_lines(&document, ids[5]).iter().map(|line| line.0).collect();
        let tall = drawn_lines(&document, ids[6]);
        assert_eq!((first.len(), second.len()), (36, 40), "budget {budget:?}");
        assert_eq!((first[0], first[35], second[0], second[39]), (0.0, 728.0, 728.0, 1560.0), "budget {budget:?}");
        assert_eq!(tall.len(), 1);
        assert_eq!(tall[0].0, 1560.0, "the tall line after the second span, in its last column");
        let rects = rects_of(&document, &ids);
        let (first, second) = (rects[2], rects[4]);
        assert_eq!((first.0, second.0), (0.0, 728.0), "budget {budget:?}: {rects:?}");
        assert_eq!(first.0 + first.2, second.0 + second.2 - 832.0, "budget {budget:?}: {rects:?}");
        assert_eq!(first.1, second.1, "budget {budget:?}: {rects:?}");
        assert!(first.3 > 90.0 && first.3 <= 100.0, "walked: the middle columns' own lines: {rects:?}");
        let past = if budget.is_some() { 10.0 } else { 0.0 };
        assert_eq!(second.3, first.3 + past, "budget {budget:?}: {rects:?}");
    }
}

/// A percentage height in a cell resolves against the cell's height only when the cell has a height of its own;
/// in a cell of automatic height it is `auto` (Chromium 158 `ComputeCellBlockSize`; Edge 158, WPT CSS2 `blocks-025`:
/// a `height: 20%` block under an 80 high one in such a cell is 0 high).
#[test]
fn a_percentage_height_in_a_cell_of_automatic_height_is_auto() {
    let (_, font) = document();
    let mut tables = Tables::new(font, 400.0);
    let mut percent = Style::default();
    percent.layout.display = Display::Block;
    percent.layout.width = Length::Points(20.0);
    percent.layout.height = Length::Percent(20.0);
    let mut fixed = percent;
    fixed.layout.height = Length::Points(80.0);
    let mut cells = [0usize; 2];
    let mut blocks = [0usize; 2];
    for (index, height) in [Length::Auto, Length::Points(100.0)].into_iter().enumerate() {
        let table = tables.table(0, 0.0);
        let row = tables.part(table, Display::TableRow);
        let mut cell = Style::default();
        cell.layout.display = Display::TableCell;
        cell.layout.height = height;
        cells[index] = tables.add(row, cell);
        tables.add(cells[index], fixed);
        blocks[index] = tables.add(cells[index], percent);
    }
    let (document, ids) = table_rects(&tables);
    let at = |index| rect_in(&document, &ids, index);
    assert_eq!((at(cells[0]).3, at(blocks[0]).3), (80.0, 0.0));
    assert_eq!((at(cells[1]).3, at(blocks[1]).3), (100.0, 20.0));
}

/// A cell's `width` is its max-content width, not a floor: a table without room narrows its cells towards their
/// content's min-content width (Chromium 158 `CreateCellInlineConstraint`; Edge 158, WPT CSS2 `margin-collapse-154`).
/// Two `width: 80px` cells holding "ab" in 100: 50 each; with room, 80 each.
#[test]
fn a_cell_s_width_is_not_its_minimum() {
    let (_, font) = document();
    for (room, expected) in [(100.0, 50.0), (400.0, 80.0)] {
        let mut tables = Tables::new(font, room);
        let table = tables.table(0, 0.0);
        let row = tables.part(table, Display::TableRow);
        let mut cells = [0usize; 2];
        for cell in &mut cells {
            *cell = tables.cell(row, "ab", 0, 0);
            tables.operations[*cell] = {
                let mut style = Style::default();
                style.layout.display = Display::TableCell;
                style.layout.width = Length::Points(80.0);
                insert(Some(row), style)
            };
        }
        let (document, ids) = table_rects(&tables);
        let at = |index| rect_in(&document, &ids, index);
        assert_eq!(at(table).2, 2.0 * expected);
        assert_eq!((at(cells[0]).2, at(cells[1]).2), (expected, expected));
    }
}

/// The painter keeps each block's inline runs (`CachedRuns`) and gives them again while nothing in the block changed:
/// a second paint is the first one, a run's new colour or a block moved by its neighbour is painted as it is now.
#[test]
fn cached_runs_paint_what_the_block_holds_now() {
    use crate::retained::Strut;
    let (mut document, font) = document();
    let mut text = String::new();
    let inline = |style: Style| {
        let mut style = style;
        style.layout.display = Display::Block;
        style.layout.inline = true;
        style.layout.shrink = 1.0;
        style
    };
    let mut root = sized(300.0, 0.0);
    root.layout.display = Display::Block;
    root.layout.height = Length::Auto;
    let mut above = sized(300.0, 10.0);
    above.layout.display = Display::Block;
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let first = inline(text_leaf(Style::default(), font, &mut text, "ab cd"));
    let second = inline(text_leaf(Style::default(), font, &mut text, " ef"));
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), above), insert(Some(0), block), insert(Some(2), first), insert(Some(2), second)],
        &text,
    );
    let texts = |list: &DisplayList| -> Vec<(NodeId, PaintRect, u32, u32)> {
        list.commands
            .iter()
            .filter_map(|command| match *command {
                PaintCommand::Text { node, line, rgba, first_glyph, .. } => Some((node, line, rgba, first_glyph)),
                _ => None,
            })
            .collect()
    };
    let once = document.display_list();
    assert!(!document.run_cache.borrow().is_empty(), "the block's runs are kept");
    let twice = document.display_list();
    assert_eq!(once.commands, twice.commands);
    assert_eq!(once.glyphs, twice.glyphs);
    // A run's colour: painted with it.
    let mut red = Style::default();
    red.text_rgba = 0xff00_00ff;
    apply(&mut document, &[patch(ids[4], fields::TEXT_RGBA, red)], "");
    let recoloured = document.display_list();
    assert_eq!(texts(&recoloured).iter().map(|t| t.2).collect::<Vec<_>>(), [INK, 0xff00_00ff]);
    // The block above grows: the runs move down with their block.
    let mut taller = Style::default();
    taller.layout.height = Length::Points(25.0);
    apply(&mut document, &[patch(ids[1], fields::HEIGHT, taller)], "");
    let moved = document.display_list();
    let (before, after) = (texts(&recoloured), texts(&moved));
    assert_eq!(after.len(), before.len());
    for (b, a) in before.iter().zip(&after) {
        assert_eq!(a.1.y, b.1.y + 15.0);
        assert_eq!(a.3, b.3, "glyphs counted alike");
    }
    assert_eq!(moved.glyphs, recoloured.glyphs);
}


#[test]
fn new_font_sizes_and_row_edits_keep_unrelated_runs() {
    let (mut doc, face) = document();
    let mut text = String::new();
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    let first = inline_level(text_leaf(Style::default(), face, &mut text, "abc"));
    let second = inline_level(text_leaf(Style::default(), face, &mut text, "def"));
    let ids = apply(
        &mut doc,
        &[insert(None, block), insert(Some(0), block), insert(Some(1), first),
          insert(Some(0), block), insert(Some(3), second)],
        &text,
    );
    let before = doc.display_list();
    let valid = |d: &UiDocument, index: usize| {
        d.run_cache.borrow().get(&ids[index].slot()).is_some_and(|runs| runs.valid)
    };
    assert!(valid(&doc, 1) && valid(&doc, 3));
    let other = doc.add_font(font()).unwrap();
    doc.replace_font(other, font()).unwrap();
    assert!(valid(&doc, 1) && valid(&doc, 3));
    apply(&mut doc, &[Mutation::RemoveSubtree { target: NodeRef::Existing(ids[4]) }], "");
    assert!(valid(&doc, 1) && !valid(&doc, 3));
    let shorter = doc.display_list();
    assert!(shorter.glyphs.len() < before.glyphs.len());
    let mut replacement = inline_level(text_leaf(Style::default(), other, &mut text, "xyz"));
    replacement.text.as_mut().unwrap().style.font_size = 24.0;
    let added = apply(&mut doc, &[Mutation::Insert {
        parent: Some(NodeRef::Existing(ids[3])),
        before: None,
        style: replacement,
    }], &text);
    assert_eq!(ids[4].slot(), added[0].slot());
    assert!(valid(&doc, 1) && !valid(&doc, 3));
    let incremental = doc.display_list();
    doc.run_cache.get_mut().clear();
    let fresh = doc.display_list();
    assert_eq!(incremental.commands, fresh.commands);
    assert_eq!(incremental.glyphs, fresh.glyphs);
}

#[test]
fn a_leaf_of_white_space_alone_at_a_line_s_start_has_its_run() {
    // A code line's indent in a span of its own (`white-space: pre`, Tadpole's underlined code lines): a run of its own
    // covers it, so the host draws its decorations under it as Edge does.
    use crate::retained::Strut;
    use crate::text::WhiteSpace;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut block = sized(300.0, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    let mut indent = inline_level(text_leaf(Style::default(), font, &mut text, "    "));
    indent.text.as_mut().unwrap().style.white_space = WhiteSpace::Pre;
    let mut word = inline_level(text_leaf(Style::default(), font, &mut text, "ab"));
    word.text.as_mut().unwrap().style.white_space = WhiteSpace::Pre;
    let ids = apply(&mut document, &[insert(None, block), insert(Some(0), indent), insert(Some(0), word)], &text);
    let list = document.display_list();
    let lines: Vec<(NodeId, f64, f64)> = list
        .commands
        .iter()
        .filter_map(|command| match *command {
            PaintCommand::Text { node, line, .. } => Some((node, line.x, line.width)),
            _ => None,
        })
        .collect();
    // A space is 4 wide, a letter 8.
    assert_eq!(lines, [(ids[1], 0.0, 16.0), (ids[2], 16.0, 16.0)]);
}

/// A paint window (`UiDocument::set_paint_window`): the rows of a long column painted are those in the band; a row
/// whose child reaches into it is painted though its own box is out; so is a positioned box in it, not one out of it;
/// no window paints them all.
#[test]
fn a_paint_window_paints_the_rows_in_its_band() {
    let mut document = UiDocument::new().unwrap();
    let fixed_static = |mut style: Style| {
        style.layout.position = crate::flex::Position::Static;
        style
    };
    let mut page = fixed_static(sized(100.0, 2000.0));
    page.layout.direction = FlexDirection::Column;
    let mut operations = vec![insert(None, page)];
    for _ in 0..100 {
        let mut row = fixed_static(sized(100.0, 20.0));
        row.rgba = 0xff00_00ff;
        operations.push(insert(Some(0), row));
    }
    // Row 2 (40 to 60) holds a box pushed down to 500 to 520 (a negative margin would do the same upwards).
    let mut far = fixed_static(sized(10.0, 20.0));
    far.layout.margin = EdgeLengths { top: Length::Points(460.0), ..EdgeLengths::ZERO };
    far.rgba = 0x00ff_00ff;
    operations.push(insert(Some(3), far));
    // A positioned box at the end of the column, and one in row 25, painted with the positioned boxes.
    let mut positioned = sized(10.0, 10.0);
    positioned.layout.position = crate::flex::Position::Relative;
    positioned.rgba = 0x0000_ffff;
    operations.push(insert(Some(0), positioned));
    operations.push(insert(Some(26), positioned));
    let ids = apply(&mut document, &operations, "");
    let fills = |document: &UiDocument| -> Vec<NodeId> {
        document
            .display_list()
            .commands
            .iter()
            .filter_map(|c| match c {
                PaintCommand::Fill { node, .. } => Some(*node),
                _ => None,
            })
            .collect()
    };
    let all = fills(&document);
    assert_eq!(all.len(), 103);
    document.set_paint_window(Some((490.0, 530.0)));
    let band = fills(&document);
    // Rows 24 to 26 (480 to 540), row 2 for its far child, the far child, the positioned box in row 25.
    assert_eq!(band, vec![ids[3], ids[101], ids[25], ids[26], ids[27], ids[103]]);
    document.set_paint_window(None);
    assert_eq!(fills(&document), all);
}

/// What a fixed or a sticky box holds is painted whatever the paint window: the host keeps it on the screen, where the
/// page's own rows are not (YouTube's cookies dialog and its bar lost what they held once the page was scrolled).
#[test]
fn a_paint_window_leaves_what_a_fixed_or_sticky_box_holds() {
    use crate::flex::Position;
    let mut document = UiDocument::new().unwrap();
    let placed = |position: Position, width: f64, height: f64, rgba: u32| {
        let mut style: Style = sized(width, height);
        style.layout.position = position;
        style.layout.direction = FlexDirection::Column;
        style.rgba = rgba;
        style
    };
    let mut operations = vec![insert(None, placed(Position::Static, 100.0, 2000.0, 0))];
    operations.push(insert(Some(0), placed(Position::Static, 100.0, 20.0, 0xff00_00ff))); // 1: a row of the page's top
    for position in [Position::Fixed, Position::Sticky, Position::Relative] {
        let at = operations.len();
        operations.push(insert(Some(0), placed(position, 80.0, 60.0, 0x0000_ffff)));
        operations.push(insert(Some(at), placed(Position::Static, 40.0, 30.0, 0x00ff_00ff)));
        operations.push(insert(Some(at + 1), placed(Position::Static, 20.0, 10.0, 0xffff_00ff)));
    }
    let ids = apply(&mut document, &operations, "");
    document.set_paint_window(Some((1500.0, 1900.0)));
    let mut painted: Vec<NodeId> = document
        .display_list()
        .commands
        .iter()
        .filter_map(|c| if let PaintCommand::Fill { node, .. } = c { Some(*node) } else { None })
        .collect();
    painted.sort_by_key(|id| ids.iter().position(|i| i == id));
    // (Neither the relative box nor what it holds, scrolled away with the page.)
    assert_eq!(painted, ids[2..8]);
}

/// A multicolumn flex item in a column, as in the HTML/CSS gallery. Its four
/// forced lines balance into two 48 px columns, including for a zero basis.
#[test]
fn column_flex_minimum_uses_the_balanced_lines() {
    use crate::flex::{JustifyContent, Multicol, multicol_flags};
    use crate::retained::Strut;
    for (width, basis, flags, height) in [
        (Length::Percent(100.0), Length::Auto, 0, 48.0),
        (Length::Auto, Length::Auto, 0, 48.0),
        (Length::Points(342.0), Length::ZERO, 0, 48.0),
        (Length::Percent(100.0), Length::Auto, multicol_flags::FILL_AUTO, 96.0),
    ] {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut column = sized(342.0, 104.0);
        column.layout.direction = FlexDirection::Column;
        column.layout.justify_content = JustifyContent::Center;
        column.layout.align_items = if width == Length::Auto { Align::Stretch } else { Align::FlexStart };
        let mut item = static_block(342.0, 0.0);
        item.layout.width = width;
        item.layout.height = Length::Auto;
        item.layout.min_height = Length::Auto;
        item.layout.basis = basis;
        item.layout.shrink = 1.0;
        item.layout.column_gap = Length::Points(16.0);
        item.multicol = Some(Multicol { count: 2, flags, ..Multicol::default() });
        let style = TextStyle { line_height: crate::text::LineHeight::Number(1.5), ..SET };
        item.strut = Some(Strut { font, style });
        let mut ops = vec![insert(None, column), insert(Some(0), item)];
        for label in ["West", "North", "South", "East"] {
            if ops.len() > 2 {
                let mut br = inline_level(Style::default());
                br.line_break = true;
                ops.push(insert(Some(1), br));
            }
            let mut word = inline_level(text_leaf(Style::default(), font, &mut text, label));
            word.text.as_mut().unwrap().style = style;
            ops.push(insert(Some(1), word));
        }
        let ids = apply(&mut document, &ops, &text);
        let rects = rects_of(&document, &ids);
        let top = (104.0 - height) / 2.0;
        assert_eq!(rects[1], (0.0, top, 342.0, height), "{width:?}, {basis:?}, {flags}");
        let first = drawn_lines(&document, ids[2])[0];
        let third = drawn_lines(&document, ids[6])[0];
        assert_eq!(first, (0.0, top));
        assert_eq!(third, if flags == 0 { (179.0, top) } else { (0.0, top + 48.0) });
    }
}

/// A 100 px block split into two columns needs 50 px plus the vertical padding.
/// A 40 px container tests shrinkage, a 140 px one tests growth up to a keyword maximum.
#[test]
fn column_flex_minimum_respects_padding_and_height_limits() {
    use crate::flex::{JustifyContent, Multicol};
    for (room, minimum, maximum, height) in [
        (40.0, Length::Auto, Length::Auto, 56.0),
        (40.0, Length::MinContent, Length::Auto, 56.0),
        (40.0, Length::MaxContent, Length::Auto, 56.0),
        (40.0, Length::FitContent, Length::Auto, 56.0),
        (40.0, Length::Auto, Length::Points(42.0), 42.0),
        (40.0, Length::ZERO, Length::Auto, 40.0),
        (140.0, Length::Auto, Length::MinContent, 56.0),
        (140.0, Length::Auto, Length::MaxContent, 56.0),
        (140.0, Length::Auto, Length::FitContent, 56.0),
    ] {
        let (mut document, _) = document();
        let mut column = sized(342.0, room);
        column.layout.direction = FlexDirection::Column;
        column.layout.justify_content = JustifyContent::Center;
        column.layout.align_items = Align::Stretch;
        let mut item = static_block(0.0, 0.0);
        item.layout.width = Length::Auto;
        item.layout.height = Length::Auto;
        item.layout.min_height = minimum;
        item.layout.max_height = maximum;
        item.layout.grow = 1.0;
        item.layout.shrink = 1.0;
        item.layout.padding.top = Length::Points(3.0);
        item.layout.padding.bottom = Length::Points(3.0);
        item.multicol = Some(Multicol { count: 2, ..Multicol::default() });
        let mut child = static_block(0.0, 100.0);
        child.layout.width = Length::Auto;
        let ops = [insert(None, column), insert(Some(0), item), insert(Some(1), child)];
        let ids = apply(&mut document, &ops, "");
        let rects = rects_of(&document, &ids);
        let top = (room - height) / 2.0;
        assert_eq!(rects[1], (0.0, top, 342.0, height), "{minimum:?}, {maximum:?}");
    }
}

/// A column's automatic minimum uses the stretched grid width for automatic track counts.
/// Four cards in 430 px share a row. At 210 px the same repeat wraps onto two rows.
#[test]
fn stretched_column_grid_counts_auto_tracks_at_its_layout_width() {
    use crate::flex::{FlexDirection, GridLine};
    use crate::retained::grid_part;
    for (width, height) in [(430.0, 60.0), (210.0, 130.0)] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut column = sized(width, 0.0);
        column.layout.direction = FlexDirection::Column;
        column.layout.align_items = Align::Stretch;
        column.layout.height = Length::Auto;
        let mut grid = grid_container(
            &mut text,
            width,
            (10.0, 10.0),
            &[(grid_part::TEMPLATE_COLUMNS, "repeat(auto-fit, minmax(100px, 1fr))")],
        );
        grid.layout.width = Length::Auto;
        grid.layout.min_height = Length::Auto;
        grid.layout.align_self = Align::Auto;
        let lines = (GridLine::Auto, GridLine::Auto);
        let mut ops = vec![insert(None, column), insert(Some(0), grid)];
        for _ in 0..4 {
            ops.push(insert(Some(1), grid_item(60.0, lines, lines)));
        }
        let ids = apply(&mut document, &ops, &text);
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1].3, height);
        assert_eq!(rects[5].1 + rects[5].3, height);
    }
}

/// `min()`, `max()` and `clamp()` of a percentage and lengths (document ABI 51) are resolved at layout, against what
/// the percentage is of, and followed when that changes: `width: min(100% - 32px, 600px)`, `margin-left:
/// max((100% - 600px) / 2, 16px)` and `padding-top: clamp(10px, 5%, 40px)` in a containing block of three widths.
#[test]
fn bounded_lengths_follow_their_containing_block() {
    use crate::flex::Bound;
    let bounded = |bound, px, percent, limit, nonnegative| Length::Bounded { bound, px, percent, limit, nonnegative };
    // (the containing block's width, the box's left, width and height)
    for (room, left, width, height) in
        [(1000.0, 200.0, 600.0, 90.0), (500.0, 16.0, 468.0, 75.0), (100.0, 16.0, 68.0, 60.0)]
    {
        let (mut document, _) = document();
        let mut root = sized(room, 600.0);
        root.layout.display = Display::Block;
        let mut child = static_block(0.0, 50.0);
        child.layout.width = bounded(Bound::Min, -32.0, 100.0, 600.0, true);
        child.layout.margin.left = bounded(Bound::Max, -300.0, 50.0, 16.0, false);
        child.layout.padding.top = bounded(Bound::Clamp, 10.0, 5.0, 40.0, true);
        child.layout.box_sizing = crate::flex::BoxSizing::ContentBox;
        let ids = apply(&mut document, &[insert(None, root), insert(Some(0), child)], "");
        assert_eq!(rects_of(&document, &ids)[1], (left, 0.0, width, height), "in {room}");
    }
}

/// Without a size to resolve against, a bounded length does as a percentage: as a height it is `auto`, as a padding its
/// percentage is of nothing (`max(5%, 20px)` is 20, `min(5%, 20px)` 0), as a column's width it is `auto`.
#[test]
fn bounded_lengths_of_an_indefinite_size() {
    use crate::flex::Bound;
    let bounded = |bound, percent, limit| Length::Bounded { bound, px: 0.0, percent, limit, nonnegative: true };
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut auto = static_block(0.0, 0.0);
    auto.layout.width = Length::Auto;
    auto.layout.height = Length::Auto;
    let mut child = static_block(100.0, 0.0);
    child.layout.height = bounded(Bound::Min, 100.0, 300.0);
    let mut inside = static_block(20.0, 40.0);
    inside.layout.width = Length::Points(20.0);
    let mut shrunk = static_block(0.0, 0.0);
    shrunk.layout.width = Length::MinContent;
    shrunk.layout.height = Length::Auto;
    let mut padded = static_block(50.0, 10.0);
    padded.layout.padding.left = bounded(Bound::Max, 5.0, 20.0);
    padded.layout.padding.right = bounded(Bound::Min, 5.0, 20.0);
    padded.layout.box_sizing = crate::flex::BoxSizing::ContentBox;
    let ids = apply(
        &mut document,
        &[
            insert(None, root),
            insert(Some(0), auto),
            insert(Some(1), child),
            insert(Some(2), inside),
            insert(Some(0), shrunk),
            insert(Some(4), padded),
        ],
        "",
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[2].3, 40.0, "the height of its content");
    // The width is the content's (50) and the paddings of nothing (20 and 0); then they are of that width: 20 and 3.5.
    assert_eq!((rects[4].2, rects[5].2), (70.0, 73.5));
}

/// `repeat(auto-fit, minmax(min(100%, 250px), 1fr))`, the usual responsive grid, and tracks of `calc()`: as many
/// columns as fit, one no wider than the grid under 250 (Edge 158 gives these widths).
#[test]
fn grid_tracks_take_math_functions() {
    use crate::flex::GridLine;
    use crate::retained::grid_part;
    let lines = (GridLine::Auto, GridLine::Auto);
    // (the columns, the grid's width, its first items' left and width)
    for (columns, width, items) in [
        ("repeat(auto-fit, minmax(min(100% + 0px, 250px), 1fr))", 800.0, [(0.0, 260.0), (270.0, 260.0), (540.0, 260.0)]),
        ("repeat(auto-fit, minmax(min(100% + 0px, 250px), 1fr))", 600.0, [(0.0, 295.0), (305.0, 295.0), (0.0, 295.0)]),
        ("repeat(auto-fit, minmax(min(100% + 0px, 250px), 1fr))", 200.0, [(0.0, 200.0), (0.0, 200.0), (0.0, 200.0)]),
        ("calc(50% + -20px) 1fr clamp(30px, 10%, 50px)", 400.0, [(0.0, 180.0), (190.0, 160.0), (360.0, 40.0)]),
        ("max(10% + 0px, 80px) fit-content(min(50% + 0px, 60px)) 1fr", 400.0, [(0.0, 80.0), (90.0, 0.0), (100.0, 300.0)]),
    ] {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut root = sized(width, 600.0);
        root.layout.display = Display::Block;
        let mut grid = grid_container(&mut text, width, (10.0, 10.0), &[(grid_part::TEMPLATE_COLUMNS, columns)]);
        grid.layout.width = Length::Auto;
        grid.layout.height = Length::Auto;
        let mut ops = vec![insert(None, root), insert(Some(0), grid)];
        for _ in 0..3 {
            ops.push(insert(Some(1), grid_item(60.0, lines, lines)));
        }
        let ids = apply(&mut document, &ops, &text);
        let rects = rects_of(&document, &ids);
        let found: Vec<_> = rects[2..5].iter().map(|rect| (rect.0, rect.2)).collect();
        assert_eq!(found, items, "{columns} in {width}");
    }
}
