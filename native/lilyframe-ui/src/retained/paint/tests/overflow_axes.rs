//! `overflow-x` beside another `overflow-y` (document ABI 48's `overflow` word: `flex::Style::overflow` is the x axis,
//! `overflow_y` the other when it differs). The expected boxes follow Chromium 158's rules, read in its sources and
//! named at each test; the WPT pages they stand for are not compiled yet (the compilers refuse the pair), so nothing
//! here was measured against Edge.

use super::*;
use crate::flex::Position;
use crate::retained::{PaintCommand, ScrollState};

/// A block of the given content size (`None`: automatic), inked.
fn block(width: Option<f64>, height: Option<f64>) -> Style {
    let mut style = block_of(width, height);
    style.rgba = INK;
    style
}

/// `style` with `overflow-x: x; overflow-y: y` and Edge's classic scrollbars (15).
fn axes(mut style: Style, x: Overflow, y: Overflow) -> Style {
    style.layout.overflow = x;
    style.layout.overflow_y = (y != x).then_some(y);
    style.layout.scrollbar_width = 15.0;
    style
}

/// The nodes under a 1000 x 600 root (`parent`: an index in `nodes`, `None` for the root): the document and their
/// identifiers.
fn build(nodes: &[(Option<usize>, Style)]) -> (UiDocument, Vec<NodeId>) {
    let (document, _, ids) = build_under(nodes);
    (document, ids)
}

/// [`build`], and the root's identifier.
fn build_under(nodes: &[(Option<usize>, Style)]) -> (UiDocument, NodeId, Vec<NodeId>) {
    let (mut document, _) = document();
    let mut operations = vec![insert(None, block(Some(1000.0), Some(600.0)))];
    for &(parent, style) in nodes {
        operations.push(insert(Some(parent.map_or(0, |parent| parent + 1)), style));
    }
    let ids = apply(&mut document, &operations, "");
    (document, ids[0], ids[1..].to_vec())
}

/// Every clip the display list pushes for `node`, in order.
fn pushes(document: &UiDocument, node: NodeId) -> Vec<(PaintRect, Radii)> {
    document
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match command {
            PaintCommand::PushClip { node: of, rect, radii } if *of == node => Some((*rect, *radii)),
            _ => None,
        })
        .collect()
}

/// How many times the display list fills `node`'s box.
fn fills(document: &UiDocument, node: NodeId) -> usize {
    document
        .display_list()
        .commands
        .iter()
        .filter(|command| matches!(command, PaintCommand::Fill { node: of, .. } if *of == node))
        .count()
}

const FAR: f64 = crate::layout::MAX_COORDINATE;

fn boxes(document: &UiDocument, ids: &[NodeId]) -> Vec<[f64; 4]> {
    rects_of(document, ids)
        .iter()
        .map(|rect| [rect.0, rect.1, rect.2, rect.3])
        .collect()
}

fn room(document: &UiDocument, node: NodeId) -> (f64, f64) {
    let ScrollState { max_x, max_y, .. } = document.scroll(node).unwrap();
    (max_x, max_y)
}

/// Each axis has a scrollbar by its own value (Blink: `PaintLayerScrollableArea::ComputeScrollbarExistence`,
/// core/paint/paint_layer_scrollable_area.cc): `scroll` always, `auto` when that axis overflows, `hidden` never. The
/// vertical bar takes its 15 from the width, the horizontal one from the height. A 200 x 100 scroller and one child;
/// what the child's box and the scroller's scroll range show of the bars. For WPT css-overflow `scrollbar-empty-001`,
/// `overflow-scroll-intrinsic-001`, `scrollable-overflow-with-nested-elements-002` to `-005`, and the scrollers of
/// css-position `sticky/position-sticky-*`.
#[test]
fn overflow_axes_reserve_a_scrollbar_on_each_axis_by_its_own_value() {
    use Overflow::{Auto, Hidden, Scroll};
    type Case = (&'static str, (Overflow, Overflow), (Option<f64>, f64), [f64; 4], (f64, f64));
    let cases: [Case; 10] = [
        // Hidden across has no bar however wide the content: the 90 high child still fits the 100.
        ("hidden, auto, wide", (Hidden, Auto), (Some(300.0), 90.0), [0.0, 0.0, 300.0, 90.0], (100.0, 0.0)),
        // A vertical bar: the child is 185 wide; the scrollport is 100 high.
        ("hidden, scroll", (Hidden, Scroll), (None, 300.0), [0.0, 0.0, 185.0, 300.0], (0.0, 200.0)),
        // A horizontal bar: the child is 200 wide; the scrollport is 85 high.
        ("scroll, hidden", (Scroll, Hidden), (None, 300.0), [0.0, 0.0, 200.0, 300.0], (0.0, 215.0)),
        ("hidden, auto that overflows", (Hidden, Auto), (None, 300.0), [0.0, 0.0, 185.0, 300.0], (0.0, 200.0)),
        ("hidden, auto that fits", (Hidden, Auto), (None, 50.0), [0.0, 0.0, 200.0, 50.0], (0.0, 0.0)),
        // Hidden down: no vertical bar though the content is taller, and nothing overflows across.
        ("auto, hidden, tall", (Auto, Hidden), (None, 300.0), [0.0, 0.0, 200.0, 300.0], (0.0, 200.0)),
        // A horizontal bar for the 300 wide child; its 50 fit the 85 left.
        ("auto, hidden, wide", (Auto, Hidden), (Some(300.0), 50.0), [0.0, 0.0, 300.0, 50.0], (100.0, 0.0)),
        ("scroll, auto that fits 85", (Scroll, Auto), (None, 50.0), [0.0, 0.0, 200.0, 50.0], (0.0, 0.0)),
        // 90 do not fit the 85 the horizontal bar leaves: a vertical bar too.
        ("scroll, auto past 85", (Scroll, Auto), (None, 90.0), [0.0, 0.0, 185.0, 90.0], (0.0, 5.0)),
        // 190 do not fit the 185 the vertical bar leaves: a horizontal bar too, and 50 fit 85.
        ("auto past 185, scroll", (Auto, Scroll), (Some(190.0), 50.0), [0.0, 0.0, 190.0, 50.0], (5.0, 0.0)),
    ];
    let mut failures = Vec::new();
    for (name, (x, y), (width, height), expected, range) in cases {
        let (document, ids) = build(&[
            (None, axes(block(Some(200.0), Some(100.0)), x, y)),
            (Some(0), block(width, Some(height))),
        ]);
        let laid_out = boxes(&document, &ids);
        let found = (laid_out[0], laid_out[1], room(&document, ids[0]));
        let wanted = ([0.0, 0.0, 200.0, 100.0], expected, range);
        if found != wanted {
            failures.push(format!("{name}: {found:?}, expected {wanted:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A patch of the overflow replaces both axes: `hidden` beside `scroll`, patched to `hidden`, loses its vertical bar.
#[test]
fn overflow_axes_are_patched_together() {
    let scroller = axes(block(Some(200.0), Some(100.0)), Overflow::Hidden, Overflow::Scroll);
    let (mut document, ids) = build(&[(None, scroller), (Some(0), block(None, Some(300.0)))]);
    assert_eq!(boxes(&document, &ids)[1], [0.0, 0.0, 185.0, 300.0]);
    let hidden = axes(block(Some(200.0), Some(100.0)), Overflow::Hidden, Overflow::Hidden);
    apply(&mut document, &[patch(ids[0], fields::OVERFLOW, hidden)], "");
    assert_eq!(boxes(&document, &ids)[1], [0.0, 0.0, 200.0, 300.0]);
    let crossed = axes(block(Some(200.0), Some(100.0)), Overflow::Scroll, Overflow::Hidden);
    apply(&mut document, &[patch(ids[0], fields::OVERFLOW, crossed)], "");
    assert_eq!(boxes(&document, &ids)[1], [0.0, 0.0, 200.0, 300.0]);
    assert_eq!(room(&document, ids[0]), (0.0, 215.0));
}

/// The axes are physical: in a vertical writing mode `overflow-x: scroll` still has the horizontal bar, taken from
/// the height, which is the inline size there. A `vertical-rl` 200 x 100 scroller and a 30 wide block in it: 85 high,
/// at the right edge. For WPT css-overflow `scrollbar-gutter-vertical-lr-002` and `-rl-002`.
#[test]
fn overflow_axes_stay_physical_in_a_vertical_writing_mode() {
    use crate::flex::WritingMode;
    let mut scroller = axes(block(Some(200.0), Some(100.0)), Overflow::Scroll, Overflow::Hidden);
    scroller.layout.writing_mode = WritingMode::VerticalRl;
    let mut child = block(Some(30.0), None);
    child.layout.writing_mode = WritingMode::VerticalRl;
    let (document, ids) = build(&[(None, scroller), (Some(0), child)]);
    assert_eq!(
        boxes(&document, &ids),
        [[0.0, 0.0, 200.0, 100.0], [170.0, 0.0, 30.0, 85.0]]
    );
    // And the other way: the vertical bar from the width, the block size there.
    let mut scroller = axes(block(Some(200.0), Some(100.0)), Overflow::Hidden, Overflow::Scroll);
    scroller.layout.writing_mode = WritingMode::VerticalRl;
    let (document, ids) = build(&[(None, scroller), (Some(0), child)]);
    assert_eq!(
        boxes(&document, &ids),
        // (Left of the bar: Edge 159, probed.)
        [[0.0, 0.0, 200.0, 100.0], [155.0, 0.0, 30.0, 100.0]]
    );
}

/// The bars are at the right and at the bottom of a box in every writing mode: its first line, or the start of its
/// lines, on that side is past them; it scrolls right and down to what is there (Edge 159, probed on 480 cases: a 100 x 60 `overflow:
/// scroll` box with 3 of padding and 2 of border; WPT css-writing-modes `scrollbar-vertical-rl`).
#[test]
fn a_vertical_boxs_content_starts_past_its_scrollbars() {
    use crate::flex::{Direction, WritingMode::*};
    for (mode, direction, at, x, y) in [
        (VerticalRl, Direction::Ltr, [-110.0, 5.0], 0.0, 155.0),
        (VerticalRl, Direction::Rtl, [-110.0, -150.0], 0.0, 0.0),
        (VerticalLr, Direction::Ltr, [5.0, 5.0], 115.0, 155.0),
        (VerticalLr, Direction::Rtl, [5.0, -150.0], 115.0, 0.0),
        (SidewaysLr, Direction::Ltr, [5.0, -150.0], 115.0, 0.0),
        (SidewaysLr, Direction::Rtl, [5.0, 5.0], 115.0, 155.0),
    ] {
        let mut scroller = axes(block(Some(100.0), Some(60.0)), Overflow::Scroll, Overflow::Scroll);
        let three = Length::Points(3.0);
        scroller.layout.box_sizing = crate::flex::BoxSizing::ContentBox;
        scroller.layout.padding = EdgeLengths { left: three, top: three, right: three, bottom: three };
        scroller.layout.border = Edges { left: 2.0, top: 2.0, right: 2.0, bottom: 2.0 };
        let mut child = block(Some(200.0), Some(200.0));
        for style in [&mut scroller, &mut child] {
            style.layout.writing_mode = mode;
            style.layout.text_direction = direction;
        }
        let (document, ids) = build(&[(None, scroller), (Some(0), child)]);
        let laid = boxes(&document, &ids);
        assert_eq!([laid[1][0] - laid[0][0], laid[1][1] - laid[0][1]], at, "{mode:?} {direction:?}");
        assert_eq!(room(&document, ids[0]), (x, y), "{mode:?} {direction:?}");
    }
}

/// A scroll container, so a formatting context of its own, as soon as an axis is `hidden`, `scroll` or `auto`;
/// `clip` beside `visible` is neither (Blink: `ComputedStyle::IsScrollContainer`, core/style/computed_style.h; CSS
/// Overflow 3 §3.1). A child's 20 of top margin stays inside the former and collapses through the latter. For WPT
/// css-overflow `clip-002` to `clip-008`.
#[test]
fn overflow_axes_make_a_formatting_context_only_when_one_scrolls() {
    use Overflow::{Auto, Clip, Hidden, Visible};
    let mut child = block(None, Some(30.0));
    child.layout.margin.top = Length::Points(20.0);
    for (x, y, parent, inner) in [
        (Hidden, Auto, [0.0, 5.0, 1000.0, 50.0], [0.0, 25.0, 1000.0, 30.0]),
        (Auto, Hidden, [0.0, 5.0, 1000.0, 50.0], [0.0, 25.0, 1000.0, 30.0]),
        // One axis alone scrolls (Chromium 158 keeps `clip` beside it): a scroll container all the same.
        (Auto, Clip, [0.0, 5.0, 1000.0, 50.0], [0.0, 25.0, 1000.0, 30.0]),
        (Clip, Auto, [0.0, 5.0, 1000.0, 50.0], [0.0, 25.0, 1000.0, 30.0]),
        (Clip, Visible, [0.0, 25.0, 1000.0, 30.0], [0.0, 25.0, 1000.0, 30.0]),
        (Visible, Clip, [0.0, 25.0, 1000.0, 30.0], [0.0, 25.0, 1000.0, 30.0]),
    ] {
        let mut style = axes(block(None, None), x, y);
        style.layout.scrollbar_width = 0.0;
        // A 5 high box above keeps the margin from the root's own top.
        let (document, ids) = build(&[(None, block(None, Some(5.0))), (None, style), (Some(1), child)]);
        assert_eq!(boxes(&document, &ids)[1..], [parent, inner], "{x:?} {y:?}");
        assert_eq!(document.scroll(ids[1]).unwrap().max_y, 0.0);
    }
}

/// `overflow-x: clip` beside `overflow-y: visible` clips across only: what is inside the box counts in an ancestor's
/// scrollable overflow down, not across (Blink: `ScrollableOverflowCalculator::ScrollableOverflowForPropagation`,
/// core/layout/scrollable_overflow_calculator.cc, and `LayoutBox::ComputeOverflowClipAxes`, core/layout/layout_box.cc),
/// and the other way round. A 100 x 100 `overflow: auto` box holding a 50 x 50 box that clips one axis, itself
/// holding a 300 x 300 box, then a block that shows the width the scrollbars left. For WPT css-overflow `clip-002` to
/// `clip-008`, `overflow-clip-content-visual-overflow`, `overflow-clip-x-visible-y-svg`.
#[test]
fn overflow_axes_clip_one_axis_and_let_the_other_reach_the_scroller() {
    use Overflow::{Auto, Clip, Visible};
    let tree = |x: Overflow, y: Overflow| {
        let mut clipper = axes(block(Some(50.0), Some(50.0)), x, y);
        clipper.rgba = 0;
        // Rounded corners: only a clip on both axes follows them.
        clipper.radii = corners(10.0);
        build(&[
            (None, axes(block(Some(100.0), Some(100.0)), Auto, Auto)),
            (Some(0), clipper),
            (Some(1), block(Some(300.0), Some(300.0))),
            (Some(0), block(None, Some(10.0))),
        ])
    };
    let clip_of = |document: &UiDocument, node: NodeId| {
        document.display_list().commands.iter().find_map(|command| match command {
            PaintCommand::PushClip { node: of, rect, radii } if *of == node => Some((*rect, *radii)),
            _ => None,
        })
    };
    let far = crate::layout::MAX_COORDINATE;

    // Across: nothing reaches the scroller past the clipper's 50; down, the 300 do. A vertical bar only.
    let (document, ids) = tree(Clip, Visible);
    assert_eq!(boxes(&document, &ids)[3], [0.0, 50.0, 85.0, 10.0]);
    assert_eq!(room(&document, ids[0]), (0.0, 200.0));
    // Not a scroll container itself.
    assert_eq!(room(&document, ids[1]), (0.0, 0.0));
    // Its clip: its padding box across, everything down, square.
    assert_eq!(
        clip_of(&document, ids[1]),
        Some((rect(0.0, -far, 50.0, 2.0 * far), Radii::default()))
    );
    // Hit where it shows: below the clipper within its 50; not to its right.
    assert_eq!(document.hit_test(20.0, 80.0), Some(ids[2]));
    assert_eq!(document.hit_test(70.0, 20.0), Some(ids[0]));

    // Down: a horizontal bar only (the block after the clipper ends at 60, within the 85 left).
    let (document, ids) = tree(Visible, Clip);
    assert_eq!(boxes(&document, &ids)[3], [0.0, 50.0, 100.0, 10.0]);
    assert_eq!(room(&document, ids[0]), (200.0, 0.0));
    assert_eq!(
        clip_of(&document, ids[1]),
        Some((rect(-far, 0.0, 2.0 * far, 50.0), Radii::default()))
    );
    assert_eq!(document.hit_test(80.0, 20.0), Some(ids[2]));
    assert_eq!(document.hit_test(20.0, 70.0), Some(ids[0]));

    // Both: nothing reaches the scroller, and the clip is the padding box.
    let (document, ids) = tree(Clip, Clip);
    assert_eq!(boxes(&document, &ids)[3], [0.0, 50.0, 100.0, 10.0]);
    assert_eq!(room(&document, ids[0]), (0.0, 0.0));
    let (clip, radii) = clip_of(&document, ids[1]).unwrap();
    assert_eq!(clip, rect(0.0, 0.0, 50.0, 50.0));
    assert!(!radii.is_square(), "{radii:?}");
    assert_eq!(document.hit_test(20.0, 80.0), Some(ids[0]));
    assert_eq!(document.hit_test(70.0, 20.0), Some(ids[0]));
}

/// The band is the clip wherever the display list pushes it again: before a positioned box inside a box it did not
/// paint (the positioned layer), after a fixed box that closed it, and around the box's own outline. A 50 x 50 box
/// that clips one axis, holding a block, a positioned block, a fixed block and another positioned block; then the
/// same box positioned and outlined.
#[test]
fn overflow_axes_push_the_band_every_time_the_clip_is_pushed() {
    use Overflow::{Clip, Visible};
    let positioned = |position: Position| {
        let mut style = block(Some(30.0), Some(10.0));
        style.layout.position = position;
        style
    };
    for (x, y, band) in [
        (Clip, Visible, rect(0.0, -FAR, 50.0, 2.0 * FAR)),
        (Visible, Clip, rect(-FAR, 0.0, 2.0 * FAR, 50.0)),
    ] {
        let clipper = axes(block(Some(50.0), Some(50.0)), x, y);
        let (document, ids) = build(&[
            (None, clipper),
            (Some(0), block(Some(30.0), Some(10.0))),
            (Some(0), positioned(Position::Relative)),
            (Some(0), positioned(Position::Fixed)),
            (Some(0), positioned(Position::Relative)),
        ]);
        // Its own content; the first positioned box; after the fixed box, for the second.
        assert_eq!(pushes(&document, ids[0]), [(band, Radii::default()); 3], "{x:?} {y:?}");
        for node in &ids[1..] {
            assert_eq!(fills(&document, *node), 1);
        }

        let mut outlined = clipper;
        outlined.layout.position = Position::Relative;
        outlined.outline = true;
        let (document, ids) = build(&[(None, outlined), (Some(0), block(Some(30.0), Some(10.0)))]);
        // Its content, then again after its outline, which no clip of its own cuts.
        assert_eq!(pushes(&document, ids[0]), [(band, Radii::default()); 2], "{x:?} {y:?}");
    }
}

/// A box that clips one axis has room inside as long as it has some on that axis: with no height, `overflow-x: clip`
/// still shows what overflows it down (its content, a positioned box and a `z-index` layer inside it, drawn and hit),
/// cut across at its 50. With no width it shows nothing but a fixed box inside it, as a clip on both axes.
#[test]
fn overflow_axes_an_empty_box_clips_everything_only_on_the_axis_it_clips() {
    use Overflow::{Clip, Visible};
    // (overflow-x, overflow-y, turned): `turned` swaps the axes of every size and point below.
    for (x, y, turned) in [(Clip, Visible, false), (Visible, Clip, true)] {
        let size = |across: f64, down: f64| {
            let mut style = if turned { block(Some(down), Some(across)) } else { block(Some(across), Some(down)) };
            style.layout.shrink = 0.0;
            style
        };
        let at = |document: &UiDocument, across: f64, down: f64| {
            if turned { document.hit_test(down, across) } else { document.hit_test(across, down) }
        };
        let children = |clipper: Style| {
            let mut relative = size(30.0, 30.0);
            relative.layout.position = Position::Relative;
            let mut layer = relative;
            layer.z_index = Some(1);
            let mut fixed = size(10.0, 10.0);
            fixed.layout.position = Position::Fixed;
            // A row when turned, so that the children follow each other along the axis that is not clipped.
            let mut clipper = clipper;
            if turned {
                clipper.layout.display = Display::Flex;
                clipper.layout.direction = FlexDirection::Row;
                clipper.layout.align_items = Align::FlexStart;
            }
            build_under(&[
                (None, clipper),
                (Some(0), size(80.0, 30.0)),
                (Some(0), relative),
                (Some(0), layer),
                (Some(0), fixed),
            ])
        };

        // No extent on the axis that is visible: 50 on the clipped one.
        let (document, root, ids) = children(axes(size(50.0, 0.0), x, y));
        for node in &ids[1..] {
            assert_eq!(fills(&document, *node), 1, "{x:?} {y:?}");
        }
        // The first child within the 50, not past them; the positioned box and the layer after it.
        assert_eq!(at(&document, 40.0, 10.0), Some(ids[1]), "{x:?} {y:?}");
        assert_eq!(at(&document, 60.0, 10.0), Some(root), "{x:?} {y:?}");
        assert_eq!(at(&document, 10.0, 40.0), Some(ids[2]), "{x:?} {y:?}");
        assert_eq!(at(&document, 10.0, 70.0), Some(ids[3]), "{x:?} {y:?}");

        // No extent on the clipped axis: nothing inside is drawn or hit but the fixed box, at its static position: after
        // the 90 of the others, or at the start of a flex row.
        let (document, root, ids) = children(axes(size(0.0, 50.0), x, y));
        for node in &ids[1..4] {
            assert_eq!(fills(&document, *node), 0, "{x:?} {y:?}");
        }
        assert_eq!(fills(&document, ids[4]), 1, "{x:?} {y:?}");
        assert_eq!(at(&document, 5.0, if turned { 5.0 } else { 95.0 }), Some(ids[4]), "{x:?} {y:?}");
        assert!(pushes(&document, ids[0]).is_empty(), "{x:?} {y:?}");
        for (across, down) in [(5.0, 15.0), (10.0, 40.0), (10.0, 70.0)] {
            assert_eq!(at(&document, across, down), Some(root), "{x:?} {y:?} {across} {down}");
        }
    }
}

/// The band is the padding box on the clipped axis: the borders are outside it (Blink: `LayoutBox::OverflowClipRect`
/// starts from the padding box). A 50 x 50 content box with 5 of border, holding a 300 x 300 box pulled over its
/// left and top borders: the clip runs from 5 to 55, and the hit test with it.
#[test]
fn overflow_axes_the_band_leaves_the_borders_out() {
    use Overflow::{Clip, Visible};
    let mut bordered = block(Some(50.0), Some(50.0));
    bordered.layout.border = edges(5.0);
    bordered.rgba = 0;
    let mut child = block(Some(300.0), Some(300.0));
    child.layout.margin.left = Length::Points(-5.0);
    child.layout.margin.top = Length::Points(-5.0);
    let tree = |x: Overflow, y: Overflow| build_under(&[(None, axes(bordered, x, y)), (Some(0), child)]);

    let (document, root, ids) = tree(Clip, Visible);
    assert_eq!(boxes(&document, &ids)[1], [0.0, 0.0, 300.0, 300.0]);
    assert_eq!(pushes(&document, ids[0]), [(rect(5.0, -FAR, 50.0, 2.0 * FAR), Radii::default())]);
    for (x, target) in [(2.0, root), (7.0, ids[1]), (53.0, ids[1]), (57.0, root)] {
        assert_eq!(document.hit_test(x, 80.0), Some(target), "{x}");
    }
    let (document, root, ids) = tree(Visible, Clip);
    assert_eq!(pushes(&document, ids[0]), [(rect(-FAR, 5.0, 2.0 * FAR, 50.0), Radii::default())]);
    for (y, target) in [(2.0, root), (7.0, ids[1]), (53.0, ids[1]), (57.0, root)] {
        assert_eq!(document.hit_test(80.0, y), Some(target), "{y}");
    }
}

/// A scroll container clips both axes whatever its pair (Blink: `LayoutBox::ComputeOverflowClipAxes` returns both for
/// one), and scrolls on the axes whose value scrolls (`PaintLayerScrollableArea::ScrollableAxes`): `hidden` beside
/// `auto` on both, `clip` beside `auto` on one. A 100 x 100 `overflow: auto` box holding a 50 x 50 scroller, itself
/// holding a 300 x 300 box: nothing reaches the outer box, and the inner one's range is its own axes'.
#[test]
fn overflow_axes_a_scroller_clips_both_axes_and_scrolls_on_those_that_scroll() {
    use Overflow::{Auto, Clip, Hidden};
    for (x, y, range) in [
        // A vertical bar (15 off the scrollport's width); hidden scrolls across without one.
        (Hidden, Auto, (265.0, 250.0)),
        (Auto, Hidden, (250.0, 265.0)),
        // One axis alone: a horizontal bar, and no range down though the content is 300 high.
        (Auto, Clip, (250.0, 0.0)),
        (Clip, Auto, (0.0, 250.0)),
    ] {
        let mut scroller = axes(block(Some(50.0), Some(50.0)), x, y);
        scroller.rgba = 0;
        let (document, ids) = build(&[
            (None, axes(block(Some(100.0), Some(100.0)), Auto, Auto)),
            (Some(0), scroller),
            (Some(1), block(Some(300.0), Some(300.0))),
            (Some(0), block(None, Some(10.0))),
        ]);
        assert_eq!(boxes(&document, &ids)[3], [0.0, 50.0, 100.0, 10.0], "{x:?} {y:?}");
        assert_eq!(room(&document, ids[0]), (0.0, 0.0), "{x:?} {y:?}");
        assert_eq!(room(&document, ids[1]), range, "{x:?} {y:?}");
        assert_eq!(pushes(&document, ids[1]), [(rect(0.0, 0.0, 50.0, 50.0), Radii::default())], "{x:?} {y:?}");
        assert_eq!(document.hit_test(20.0, 80.0), Some(ids[0]), "{x:?} {y:?}");
        assert_eq!(document.hit_test(70.0, 20.0), Some(ids[0]), "{x:?} {y:?}");
        assert_eq!(document.hit_test(20.0, 20.0), Some(ids[2]), "{x:?} {y:?}");
    }
}

/// The clipped axis is physical in a vertical writing mode too: in `vertical-rl` boxes, `overflow-x: clip` beside
/// `overflow-y: visible` lets its content reach the scroller around it down (the inline axis there), not across. A
/// 100 x 100 `overflow: auto` box, a 50 x 50 clipper and a 300 x 300 box in it: a vertical bar alone, which takes 15
/// from the width at the right, so the clipper is at 35 (Edge 159, probed), and 200 to scroll down, nothing across.
#[test]
fn overflow_axes_clip_the_physical_axis_in_a_vertical_writing_mode() {
    use crate::flex::WritingMode;
    use Overflow::{Auto, Clip, Visible};
    let vertical = |mut style: Style| {
        style.layout.writing_mode = WritingMode::VerticalRl;
        style
    };
    let (document, ids) = build(&[
        (None, vertical(axes(block(Some(100.0), Some(100.0)), Auto, Auto))),
        (Some(0), vertical(axes(block(Some(50.0), Some(50.0)), Clip, Visible))),
        (Some(1), vertical(block(Some(300.0), Some(300.0)))),
    ]);
    assert_eq!(boxes(&document, &ids)[..2], [[0.0, 0.0, 100.0, 100.0], [35.0, 0.0, 50.0, 50.0]]);
    assert_eq!(room(&document, ids[0]), (0.0, 200.0));
    // The other pair: clipped down, what overflows across (to the left) asks for the horizontal bar.
    let (document, ids) = build(&[
        (None, vertical(axes(block(Some(100.0), Some(100.0)), Auto, Auto))),
        (Some(0), vertical(axes(block(Some(50.0), Some(50.0)), Visible, Clip))),
        (Some(1), vertical(block(Some(300.0), Some(300.0)))),
    ]);
    assert_eq!(boxes(&document, &ids)[..2], [[0.0, 0.0, 100.0, 100.0], [50.0, 0.0, 50.0, 50.0]]);
    assert_eq!(room(&document, ids[0]), (0.0, 0.0));
}

/// A box sized by its content counts each bar on its own axis (Blink: the scrollbars of
/// `ComputeScrollbarsForNonAnonymous`, core/layout/length_utils.cc, are part of its intrinsic sizes): the vertical
/// bar of `overflow-y: scroll` adds 15 to its width, the horizontal bar of `overflow-x: scroll` 15 to its height. An
/// absolutely positioned box around a 100 x 40 block, then the same as an item of a flex row and of a flex column.
/// For WPT css-overflow `overflow-scroll-intrinsic-001`.
#[test]
fn overflow_axes_content_sized_boxes_count_each_bar_on_its_axis() {
    use Overflow::{Auto, Hidden, Scroll};
    let content = block(Some(100.0), Some(40.0));
    for (x, y, height, expected) in [
        (Hidden, Scroll, None, (115.0, 40.0)),
        (Scroll, Hidden, None, (100.0, 55.0)),
        // 30 high: the 40 of content overflow down. A vertical bar for `auto` there, none for `hidden`.
        (Hidden, Auto, Some(30.0), (115.0, 30.0)),
        (Auto, Hidden, Some(30.0), (100.0, 30.0)),
    ] {
        let mut absolute = axes(block(None, height), x, y);
        absolute.layout.position = Position::Absolute;
        let (document, ids) = build(&[(None, absolute), (Some(0), content)]);
        let laid_out = boxes(&document, &ids)[0];
        assert_eq!((laid_out[2], laid_out[3]), expected, "absolute {x:?} {y:?}");
    }
    for (direction, x, y, expected) in [
        (FlexDirection::Row, Hidden, Scroll, (115.0, 40.0)),
        (FlexDirection::Row, Scroll, Hidden, (100.0, 55.0)),
        (FlexDirection::Column, Hidden, Scroll, (115.0, 40.0)),
        (FlexDirection::Column, Scroll, Hidden, (100.0, 55.0)),
    ] {
        let mut container = block(Some(400.0), Some(300.0));
        container.layout.display = Display::Flex;
        container.layout.direction = direction;
        container.layout.align_items = Align::FlexStart;
        let mut item = axes(block(None, None), x, y);
        item.layout.shrink = 0.0;
        let (document, ids) = build(&[(None, container), (Some(0), item), (Some(1), content)]);
        let laid_out = boxes(&document, &ids)[1];
        assert_eq!((laid_out[2], laid_out[3]), expected, "{direction:?} {x:?} {y:?}");
    }
}

/// A sticky box in a scroller whose axes differ sticks to it on both: `hidden` scrolls as `auto` does (Blink:
/// `PaintLayerScrollableArea::ScrollableAxes`, core/paint/paint_layer_scrollable_area.cc). The scroller's bars follow
/// each axis: none down for `overflow-y: hidden`. For WPT css-position `sticky/position-sticky-left-002`, `-003`,
/// `-right-002`, `-003`, `position-sticky-table-*`, `position-sticky-nested-*`, `position-sticky-inline`.
#[test]
fn overflow_axes_sticky_boxes_stick_to_a_scroller_whose_axes_differ() {
    use Overflow::{Auto, Hidden, Scroll};
    let sticky = |width: Option<f64>, top: Option<f64>, left: Option<f64>| {
        let mut style = block(width, Some(10.0));
        style.layout.position = Position::Sticky;
        style.layout.inset = EdgeLengths {
            left: length(left),
            top: length(top),
            right: Length::Auto,
            bottom: Length::Auto,
        };
        style
    };
    for (x, y, width) in [(Auto, Hidden, 200.0), (Hidden, Auto, 185.0), (Hidden, Scroll, 185.0), (Scroll, Hidden, 200.0)] {
        let (document, ids) = build(&[
            (None, axes(block(Some(200.0), Some(100.0)), x, y)),
            (Some(0), block(None, Some(300.0))),
            (Some(1), sticky(None, Some(20.0), None)),
        ]);
        assert_eq!(
            boxes(&document, &ids),
            [[0.0, 0.0, 200.0, 100.0], [0.0, 0.0, width, 300.0], [0.0, 20.0, width, 10.0]],
            "{x:?} {y:?}"
        );
    }
}

/// Each axis of a sticky box sticks to the nearest scroll container that scrolls on that axis (Blink:
/// `LayoutObject::ContainingScrollContainerLayer(PhysicalAxis)`, core/layout/layout_object.cc;
/// `FragmentBuilder::PropagateStickyDescendants`, core/layout/fragment_builder.cc: a scroller consumes the axes it
/// scrolls and passes the others up). `overflow-x: auto` beside `overflow-y: clip` (a single-axis scroll container,
/// which Chromium 158 keeps as computed: `StyleAdjuster::AdjustOverflow` with `SingleAxisScrollContainers`) scrolls
/// across only: `left` sticks to it, `top` to the scroller around it. The document ABI refuses that pair today; the
/// style is set here directly. For WPT css-position `sticky/position-sticky-single-axis-dynamic-axis-change-crash`.
#[test]
fn overflow_axes_sticky_boxes_stick_on_each_axis_to_the_scroller_of_that_axis() {
    use Overflow::{Auto, Clip};
    let mut sticky = block(Some(50.0), Some(10.0));
    sticky.layout.position = Position::Sticky;
    sticky.layout.inset = EdgeLengths {
        left: Length::Points(10.0),
        top: Length::Points(20.0),
        right: Length::Auto,
        bottom: Length::Auto,
    };
    let (document, ids) = build(&[
        (None, axes(block(Some(200.0), Some(100.0)), Auto, Auto)),
        (Some(0), block(None, Some(50.0))),
        (Some(0), axes(block(None, None), Auto, Clip)),
        (Some(2), block(None, Some(300.0))),
        (Some(3), sticky),
    ]);
    assert_eq!(
        boxes(&document, &ids),
        [
            // 350 of content: a vertical bar.
            [0.0, 0.0, 200.0, 100.0],
            [0.0, 0.0, 185.0, 50.0],
            [0.0, 50.0, 185.0, 300.0],
            [0.0, 50.0, 185.0, 300.0],
            // Across: 10 inside the inner box. Down: already 20 below the outer scrollport's top (the inner box, which
            // starts at 50, is not its scroller down: it would be at 70).
            [10.0, 50.0, 50.0, 10.0],
        ]
    );
    // The inner box scrolls across only.
    assert_eq!(room(&document, ids[2]), (0.0, 0.0));
    assert_eq!(room(&document, ids[0]), (0.0, 250.0));
}

/// Each axis scrolls to the side its content goes to, and to that one only (Chromium 152, probed: a 100 square scroller
/// holding a box 300 × 200). What is past the other side cannot be scrolled to, and an offset is clamped to that range.
#[test]
fn a_box_scrolls_to_the_side_its_content_goes() {
    use crate::flex::{Direction, Display, FlexDirection, FlexWrap, WritingMode};
    type Layout = crate::flex::Style;
    let range = |change: &dyn Fn(&mut Layout)| {
        let mut scroller = axes(block(Some(100.0), Some(100.0)), Overflow::Hidden, Overflow::Hidden);
        change(&mut scroller.layout);
        let mut inside = block(Some(300.0), Some(200.0));
        inside.layout.shrink = 0.0;
        (inside.layout.writing_mode, inside.layout.text_direction) = (scroller.layout.writing_mode, scroller.layout.text_direction);
        let (mut document, ids) = build(&[(None, scroller), (Some(0), inside)]);
        let ScrollState { min_x, max_x, min_y, max_y, .. } = document.scroll(ids[0]).unwrap();
        assert_eq!(document.node_boxes(ids[0]).unwrap().scroll_size, (300.0, 200.0));
        let least = document.set_scroll(ids[0], -9999.0, -9999.0).unwrap().unwrap();
        assert_eq!((least.x, least.y), (min_x, min_y));
        let most = document.set_scroll(ids[0], 9999.0, 9999.0).unwrap().unwrap();
        assert_eq!((most.x, most.y), (max_x, max_y));
        [min_x, max_x, min_y, max_y]
    };
    let flex = |s: &mut Layout, direction: FlexDirection| (s.display, s.direction) = (Display::Flex, direction);
    assert_eq!(range(&|_| {}), [0.0, 200.0, 0.0, 100.0]);
    assert_eq!(range(&|s| s.text_direction = Direction::Rtl), [-200.0, 0.0, 0.0, 100.0]);
    assert_eq!(range(&|s| s.writing_mode = WritingMode::VerticalRl), [-200.0, 0.0, 0.0, 100.0]);
    assert_eq!(range(&|s| s.writing_mode = WritingMode::VerticalLr), [0.0, 200.0, 0.0, 100.0]);
    let turned = |s: &mut Layout| (s.writing_mode, s.text_direction) = (WritingMode::VerticalRl, Direction::Rtl);
    assert_eq!(range(&turned), [-200.0, 0.0, -100.0, 0.0]);
    assert_eq!(range(&|s| flex(s, FlexDirection::RowReverse)), [-200.0, 0.0, 0.0, 100.0]);
    assert_eq!(range(&|s| flex(s, FlexDirection::ColumnReverse)), [0.0, 200.0, -100.0, 0.0]);
    let both = |s: &mut Layout| {
        flex(s, FlexDirection::RowReverse);
        s.text_direction = Direction::Rtl;
    };
    assert_eq!(range(&both), [0.0, 200.0, 0.0, 100.0]);
    let wrapped = |s: &mut Layout| {
        flex(s, FlexDirection::Row);
        s.wrap = FlexWrap::WrapReverse;
    };
    assert_eq!(range(&wrapped), [0.0, 200.0, -100.0, 0.0]);
}
