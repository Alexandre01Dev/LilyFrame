//! Boxes painted from a whole device pixel (`flex::Style::settles`: paint containment, content-visibility,
//! `will-change` naming a transformation). The rows were read in captures of Edge 159 (2026-12-23, its window at scales 1
//! and 2) of a column at a fractional place, once plain and once of each such kind; layout is what it was.

use super::*;
use crate::flex::contain;
use crate::retained::{PaintCommand, Transform, fields};

/// The fractions of a CSS pixel measured: of the box's own place, and of what is above each thing in it.
const PLACES: [(f64, f64); 5] = [(0.84375, 0.5625), (0.3, 0.3), (0.6, 0.6), (0.45, 0.1), (0.2, 0.4)];

fn block(width: Option<f64>, height: Option<f64>) -> Style {
    let mut style = block_of(width, height);
    style.rgba = INK;
    style
}

/// Its margins its own: those of what is in it stay in it.
fn apart(mut style: Style) -> Style {
    style.layout.display = crate::flex::Display::FlowRoot;
    style
}

fn settling(mut style: Style) -> Style {
    style.layout.settles = true;
    style.layout.contain |= contain::HOLDS_ABSOLUTES | contain::HOLDS_FIXED;
    style.stacking_context = true;
    style
}

fn above(mut style: Style, top: f64) -> Style {
    style.layout.margin.top = Length::Points(top);
    style
}

/// A device pixel's row or column, as the host rounds an edge (`draw::snap`).
fn snapped(at: f64, scale: f64) -> i32 {
    (at as f32 * scale as f32 + 0.5).floor() as i32
}

fn filled(document: &UiDocument, node: NodeId) -> PaintRect {
    document
        .display_list()
        .commands
        .iter()
        .find_map(|command| match command {
            PaintCommand::Fill { node: of, rect, .. } if *of == node => Some(*rect),
            _ => None,
        })
        .expect("the box is filled")
}

/// The page measured: a box 3 + (8 + b) + 16 + (4 + b) + 10.3 + (4 + b) + 10 tall at `a`, a red one of 10.3 and a blue one
/// of 10 in it, the blue one an image there. In `outer`, a box around its content, at 3 + b, when there is one.
fn measured((a, b): (f64, f64), scale: f64, style: impl Fn(Style) -> Style, nested: bool) -> (UiDocument, Vec<NodeId>) {
    let (mut document, _) = document();
    let mut own = block(Some(52.0), None);
    own.layout.border.top = 3.0;
    let mut place = above(block(Some(60.0), Some(140.0)), 10.0 + a);
    place.rgba = 0;
    let mut operations = vec![insert(None, apart(block(Some(1000.0), Some(600.0)))), insert(Some(0), apart(place)), insert(Some(1), apart(style(own)))];
    let holder = if nested {
        operations.push(insert(Some(2), apart(style(above(block(None, None), 3.0 + b)))));
        3
    } else {
        2
    };
    for of in [block(None, Some(8.0 + b)), block(None, Some(16.0)), above(block(Some(30.0), Some(10.3)), 4.0 + b), above(block(Some(20.0), Some(10.0)), 4.0 + b)] {
        operations.push(insert(Some(holder), of));
    }
    let ids = apply(&mut document, &operations, "");
    document.set_paint_scale(scale);
    (document, ids)
}

/// The rows from the measure's place (`10`): the red box's first, the blue one's, the box's own top and its last.
fn rows(document: &UiDocument, ids: &[NodeId], scale: f64) -> [i32; 4] {
    let from = (10.0 * scale) as i32;
    let last = ids.len() - 1;
    let own = filled(document, ids[2]);
    [
        snapped(filled(document, ids[last - 1]).y, scale) - from,
        snapped(filled(document, ids[last]).y, scale) - from,
        snapped(own.y, scale) - from,
        snapped(own.y + own.height, scale) - 1 - from,
    ]
}

fn measure(scale: f64, style: impl Fn(Style) -> Style + Copy, nested: bool) -> [Vec<i32>; 4] {
    let mut out: [Vec<i32>; 4] = Default::default();
    for place in PLACES {
        let (document, ids) = measured(place, scale, style, nested);
        for (all, row) in out.iter_mut().zip(rows(&document, &ids, scale)) {
            all.push(row);
        }
    }
    out
}

/// Edge at scale 1: the red box, the blue one, the box's top edge and its last row.
#[test]
fn what_is_in_a_settled_box_is_placed_from_a_whole_pixel() {
    let plain = [vec![33, 32, 33, 32, 32], vec![48, 46, 48, 46, 47], vec![1, 0, 1, 0, 0]];
    let settled = [vec![33, 32, 33, 31, 32], vec![48, 46, 48, 46, 46], vec![1, 0, 1, 0, 0]];
    assert_eq!(measure(1.0, |s| s, false)[..3], plain);
    assert_eq!(measure(1.0, settling, false)[..3], settled);
}

/// Edge at scale 2: in device pixels, not in CSS ones.
#[test]
fn a_box_settles_on_the_pixels_of_the_screen() {
    let plain = [vec![66, 64, 66, 63, 64], vec![96, 93, 95, 92, 93], vec![2, 1, 1, 1, 0]];
    let settled = [vec![66, 64, 65, 63, 64], vec![96, 93, 95, 92, 93], vec![2, 1, 1, 1, 0]];
    assert_eq!(measure(2.0, |s| s, false)[..3], plain);
    assert_eq!(measure(2.0, settling, false)[..3], settled);
}

/// One in another: each is rounded from where the one around it was painted (Edge at scale 1, then 2).
#[test]
fn a_settled_box_in_another_rounds_again() {
    let [red, blue, ..] = measure(1.0, settling, true);
    assert_eq!([red, blue], [vec![37, 35, 37, 34, 35], vec![52, 49, 52, 49, 49]]);
    let [red, blue, ..] = measure(2.0, settling, true);
    assert_eq!([red, blue], [vec![73, 71, 72, 69, 71], vec![103, 100, 102, 98, 100]]);
}

/// Its boxes stay where they are laid out: `getBoundingClientRect` gives the fraction, as in Edge.
#[test]
fn layout_keeps_the_fraction() {
    for nested in [false, true] {
        let (plain, of_plain) = measured(PLACES[4], 1.0, |s| s, nested);
        let (settled, of_settled) = measured(PLACES[4], 1.0, settling, nested);
        for (&a, &b) in of_plain.iter().zip(&of_settled) {
            let (a, b) = (plain.node_boxes(a).unwrap(), settled.node_boxes(b).unwrap());
            assert_eq!((a.border_box, a.drawn_box), (b.border_box, b.drawn_box));
        }
    }
}

/// A point finds the box painted there: just inside and just outside each painted edge, the box moved up or down.
#[test]
fn a_box_is_hit_where_it_is_painted() {
    for nested in [false, true] {
        for place in PLACES {
            for scale in [1.0, 2.0] {
                let (document, ids) = measured(place, scale, settling, nested);
                for &id in &ids[ids.len() - 2..] {
                    let rect = filled(&document, id);
                    let x = rect.x + 5.0;
                    assert_eq!(document.hit_test(x, rect.y + 0.01), Some(id));
                    assert_ne!(document.hit_test(x, rect.y - 0.01), Some(id));
                    assert_eq!(document.hit_test(x, rect.y + rect.height - 0.01), Some(id));
                    assert_ne!(document.hit_test(x, rect.y + rect.height + 0.01), Some(id));
                }
                // The first row of the box itself, painted above where it is laid out when it was rounded up the page.
                let own = filled(&document, ids[2]);
                assert_eq!(document.hit_test(own.x + 5.0, own.y + 0.01), Some(ids[2]));
            }
        }
    }
}

/// Pages made at random: whatever is around and in it (transformations, scrolls, absolute and fixed boxes), a settled box
/// not turned or scaled is painted from a whole device pixel, and what is painted is hit there.
#[test]
fn random_settled_boxes_are_hit_where_they_are_painted() {
    let mut seeded = Seeded(0x5e77_1ed0);
    let mut below = |count: usize| seeded.next(0, count as u64) as usize;
    for round in 0..300 {
        let (mut document, _) = document();
        let mut operations = vec![insert(None, block(Some(1000.0), Some(600.0)))];
        for at in 1..14usize {
            let mut style = above(block(Some(20.0 + below(400) as f64 / 7.0), None), below(90) as f64 / 7.0);
            style.layout.min_height = Length::Points(9.0 + below(100) as f64 / 7.0);
            style.layout.margin.left = Length::Points(below(90) as f64 / 7.0);
            if below(2) == 0 {
                style = settling(style);
            }
            match below(8) {
                0 => {
                    style.layout.position = Position::Absolute;
                    style.layout.inset.top = Length::Points(below(900) as f64 / 7.0);
                }
                1 => {
                    style.layout.position = Position::Fixed;
                    style.layout.inset.left = Length::Points(below(900) as f64 / 7.0);
                }
                2 => {
                    style.transform = Some(Transform { a: 1.5, e: below(90) as f64 / 7.0, f: below(90) as f64 / 7.0, ..Transform::IDENTITY });
                }
                _ => {}
            }
            operations.push(insert(Some(below(at)), style));
        }
        let ids = apply(&mut document, &operations, "");
        let scale = [1.0, 1.25, 2.0][below(3)];
        document.set_paint_scale(scale);
        // The last box filled over a point is the one hit there.
        let fills: Vec<(NodeId, PaintRect)> = document
            .display_list()
            .commands
            .iter()
            .filter_map(|c| if let PaintCommand::Fill { node, rect, .. } = c { Some((*node, *rect)) } else { None })
            .collect();
        assert_eq!(fills.len(), ids.len(), "round {round}");
        for (_, rect) in &fills {
            for (x, y) in [(rect.x + 0.01, rect.y + 0.01), (rect.x - 0.01, rect.y - 0.01), (rect.x + rect.width - 0.01, rect.y + rect.height - 0.01)] {
                let over = fills.iter().rev().find(|(_, r)| x >= r.x && y >= r.y && x < r.x + r.width && y < r.y + r.height);
                assert_eq!(document.hit_test(x, y), over.map(|(node, _)| *node), "round {round}, at {x}, {y}, scale {scale}");
            }
        }
    }
}

/// A change in it has the list the whole page's would be: the box moved by a fraction, one scrolled, the scale changed.
#[test]
fn the_list_after_a_change_is_that_of_a_page_made_so() {
    let build = |place: f64, height: f64| {
        let (mut document, _) = document();
        let mut scroller = settling(block(Some(200.0), Some(50.0)));
        scroller.layout.overflow = Overflow::Scroll;
        let operations = [
            insert(None, block(Some(1000.0), Some(600.0))),
            insert(Some(0), block(None, Some(place))),
            insert(Some(0), scroller),
            insert(Some(2), block(None, Some(height))),
            insert(Some(2), settling(block(None, Some(200.3)))),
            insert(Some(4), block(None, Some(10.3))),
        ];
        let ids = apply(&mut document, &operations, "");
        (document, ids)
    };
    let (mut changed, ids) = build(7.2, 12.4);
    let _ = changed.display_list();
    let height = |id: NodeId, height: f64| patch(id, fields::HEIGHT, block(None, Some(height)));
    apply(&mut changed, &[height(ids[1], 9.6), height(ids[3], 13.3)], "");
    changed.set_paint_scale(1.5);
    changed.set_scroll(ids[2], 0.0, 21.0).unwrap();
    let (mut made, of_made) = build(9.6, 13.3);
    made.set_paint_scale(1.5);
    made.set_scroll(of_made[2], 0.0, 21.0).unwrap();
    let rects = |document: &UiDocument| -> Vec<PaintRect> {
        document
            .display_list()
            .commands
            .iter()
            .filter_map(|c| match c {
                PaintCommand::Fill { rect, .. } | PaintCommand::PushClip { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect()
    };
    assert_eq!(rects(&changed), rects(&made));
    assert_eq!(changed.scroll(ids[2]).unwrap().y, 21.0);
}
