//! An absolute box is out of the clip and of the scroll offset of the boxes between it and its containing block (CSS 2
//! §11.1.1: a clip holds what has the box in its containing block chain): drawn, hit and counted in the scrollable
//! overflow so. The page that showed it: `html, body { overflow: hidden; margin: 0 }` around absolute boxes alone, the
//! body 0 high, drew nothing.

use super::*;
use crate::retained::{PaintCommand, Transform, fields};

/// A static block, inked.
fn block(width: Option<f64>, height: Option<f64>) -> Style {
    let mut style = block_of(width, height);
    style.rgba = INK;
    style
}

fn clipping(mut style: Style) -> Style {
    style.layout.overflow = Overflow::Hidden;
    style
}

fn at(position: Position, left: f64, top: f64, width: f64, height: f64) -> Style {
    let mut style = block(Some(width), Some(height));
    style.layout.position = position;
    style.layout.inset.left = Length::Points(left);
    style.layout.inset.top = Length::Points(top);
    style
}

fn absolute(left: f64, top: f64, width: f64, height: f64) -> Style {
    at(Position::Absolute, left, top, width, height)
}

fn relative(mut style: Style) -> Style {
    style.layout.position = Position::Relative;
    style
}

/// The nodes under a 1000 x 600 root that clips (index 0): the document and the identifiers, the root's first.
fn build(nodes: &[(usize, Style)]) -> (UiDocument, Vec<NodeId>) {
    let (mut document, _) = document();
    let mut operations = vec![insert(None, clipping(block(Some(1000.0), Some(600.0))))];
    operations.extend(nodes.iter().map(|&(parent, style)| insert(Some(parent), style)));
    let ids = apply(&mut document, &operations, "");
    (document, ids)
}

/// Where the display list fills `node`'s box, and the indices in `ids` of the nodes whose clips it is under, the
/// outermost first; None when it does not. Checks that the clips nest.
fn drawn_at(document: &UiDocument, ids: &[NodeId], node: usize) -> Option<((f64, f64), Vec<usize>)> {
    let mut open = Vec::new();
    let mut found = None;
    for command in document.display_list().commands {
        match command {
            PaintCommand::PushClip { node, .. } => open.push(node),
            PaintCommand::PopClip { node } => assert_eq!(open.pop(), Some(node)),
            PaintCommand::Fill { node: of, rect, .. } if of == ids[node] => {
                assert!(found.is_none(), "drawn twice");
                let clips = open.iter().map(|clip| ids.iter().position(|id| id == clip).unwrap()).collect();
                found = Some(((rect.x, rect.y), clips));
            }
            _ => {}
        }
    }
    assert!(open.is_empty());
    found
}

fn hit(document: &UiDocument, ids: &[NodeId], x: f64, y: f64) -> usize {
    ids.iter().position(|&id| Some(id) == document.hit_test(x, y)).unwrap()
}

/// The page above: the body clips and has no height, yet its absolute boxes, one of them in a static block, have the
/// root as their containing block. A relative body is that block: its boxes are clipped away.
#[test]
fn absolute_boxes_are_out_of_a_static_body_with_no_height() {
    let page = |body: Style| {
        build(&[
            (0, clipping(body)),
            (1, absolute(20.0, 20.0, 200.0, 100.0)),
            (1, block(None, None)),
            (3, absolute(20.0, 140.0, 200.0, 100.0)),
            (3, {
                let mut layered = absolute(20.0, 260.0, 200.0, 100.0);
                layered.z_index = Some(2);
                layered
            }),
        ])
    };
    let (document, ids) = page(block(None, None));
    assert_eq!(rects_of(&document, &ids[1..2]), [(0.0, 0.0, 1000.0, 0.0)]);
    for (node, top) in [(2, 20.0), (4, 140.0), (5, 260.0)] {
        assert_eq!(drawn_at(&document, &ids, node), Some(((20.0, top), vec![0])), "node {node}");
        assert_eq!(hit(&document, &ids, 100.0, top + 50.0), node);
    }
    assert_eq!(hit(&document, &ids, 500.0, 50.0), 0);
    let (document, ids) = page(relative(block(None, None)));
    for (node, top) in [(2, 20.0), (4, 140.0), (5, 260.0)] {
        assert_eq!(drawn_at(&document, &ids, node), None, "node {node}");
        assert_eq!(hit(&document, &ids, 100.0, top + 50.0), 0);
    }
}

/// A clip with room: the box is out of the static one's, in the relative one's around it, whether they are painted on
/// the way (a flex item with a `z-index` is a stacking context though static) or not; what is in flow stays clipped.
#[test]
fn an_absolute_box_is_out_of_the_clips_below_its_containing_block_only() {
    for layered in [false, true] {
        let mut outer = relative(clipping(block(Some(400.0), Some(300.0))));
        let mut inner = clipping(block(Some(100.0), Some(50.0)));
        if layered {
            outer.layout.display = Display::Flex;
            inner.z_index = Some(1);
        }
        let (document, ids) = build(&[
            (0, outer),
            (1, inner),
            (2, clipping(block(Some(60.0), Some(40.0)))),
            (3, absolute(200.0, 100.0, 300.0, 50.0)),
            (3, block(Some(500.0), Some(10.0))),
            (3, relative(block(Some(500.0), Some(10.0)))),
        ]);
        assert_eq!(drawn_at(&document, &ids, 4), Some(((200.0, 100.0), vec![0, 1])), "layered {layered}");
        assert_eq!(drawn_at(&document, &ids, 5).unwrap().1, [0, 1, 2, 3], "layered {layered}");
        // The clips closed around the absolute box are open again after it.
        assert_eq!(drawn_at(&document, &ids, 6).unwrap().1, [0, 1, 2, 3], "layered {layered}");
        assert_eq!(hit(&document, &ids, 300.0, 120.0), 4);
        // Past the relative box's clip (400), and past the static ones' for what is in flow.
        assert_eq!(hit(&document, &ids, 450.0, 120.0), 0);
        assert_eq!(hit(&document, &ids, 80.0, 5.0), 2);
    }
}

/// An absolute box in another, each out of its own clips, and a fixed box in it, out of all but the root's: the clips
/// one closed are not closed again by the other, and open again after both.
#[test]
fn absolute_and_fixed_boxes_nest_out_of_their_own_clips() {
    let mut layered = clipping(block(Some(100.0), Some(50.0)));
    layered.z_index = Some(1);
    let mut flex = clipping(block(Some(300.0), Some(200.0)));
    flex.layout.display = Display::Flex;
    let mut flexed = clipping(absolute(150.0, 60.0, 200.0, 100.0));
    flexed.layout.display = Display::Flex;
    let (document, ids) = build(&[
        (0, relative(flex)),                       // 1
        (1, layered),                              // 2, static, a stacking context
        (2, flexed),                               // 3, out of 2
        (3, layered),                              // 4, in 3
        (4, absolute(120.0, 60.0, 50.0, 30.0)),    // 5, out of 4
        (4, at(Position::Fixed, 700.0, 500.0, 50.0, 30.0)), // 6, out of all
        (4, relative(block(Some(20.0), Some(20.0)))),       // 7, in all of its own
        (2, relative(block(Some(20.0), Some(20.0)))),       // 8
    ]);
    let clips = |node: usize| drawn_at(&document, &ids, node).unwrap().1;
    assert_eq!(clips(3), [0, 1]);
    assert_eq!(clips(5), [0, 1, 3]);
    assert_eq!(clips(6), [0]);
    assert_eq!(clips(7), [0, 1, 3, 4]);
    assert_eq!(clips(8), [0, 1, 2]);
    assert_eq!(hit(&document, &ids, 280.0, 130.0), 5);
    assert_eq!(hit(&document, &ids, 710.0, 510.0), 6);
}

/// A static scroller moves what is in flow, not the absolute boxes it does not contain, nor scrolls to them; a relative
/// one does both.
#[test]
fn a_static_scroller_does_not_scroll_the_absolute_boxes_in_it() {
    let page = |scroller: Style| {
        build(&[
            (0, clipping(scroller)),
            (1, block(Some(100.0), Some(500.0))),
            (1, block(None, None)),
            (3, absolute(300.0, 40.0, 50.0, 700.0)),
            (4, absolute(5.0, 6.0, 10.0, 10.0)),
        ])
    };
    let (mut document, ids) = page(block(Some(200.0), Some(100.0)));
    let state = document.set_scroll(ids[1], 0.0, 1000.0).unwrap().unwrap();
    assert_eq!((state.max_x, state.max_y, state.y), (0.0, 400.0, 400.0));
    assert_eq!(drawn_at(&document, &ids, 2), Some(((0.0, -400.0), vec![0, 1])));
    assert_eq!(drawn_at(&document, &ids, 4), Some(((300.0, 40.0), vec![0])));
    assert_eq!(drawn_at(&document, &ids, 5), Some(((305.0, 46.0), vec![0])));
    assert_eq!(hit(&document, &ids, 310.0, 48.0), 5);
    assert_eq!(hit(&document, &ids, 310.0, 500.0), 4);
    let boxes = document.node_boxes(ids[5]).unwrap();
    assert_eq!((boxes.border_box.x, boxes.border_box.y, boxes.drawn_box.y), (305.0, 46.0, 46.0));
    // It reaches 740: the root, whose box it is in, scrolls to it, out of the scroller's clip.
    assert_eq!(document.scroll(ids[0]).unwrap().max_y, 140.0);

    let (mut document, ids) = page(relative(block(Some(200.0), Some(100.0))));
    let state = document.set_scroll(ids[1], 0.0, 1000.0).unwrap().unwrap();
    assert_eq!((state.max_x, state.max_y), (150.0, 640.0));
    assert_eq!(drawn_at(&document, &ids, 4), Some(((300.0, -600.0), vec![0, 1])));
    assert_eq!(document.scroll(ids[0]).unwrap().max_y, 0.0);
}

/// `overflow: auto`: only what the scroller scrolls gives it a scrollbar, and the box out of a clip between them does.
#[test]
fn scrollbars_follow_the_absolute_boxes_a_scroller_contains() {
    let auto = |mut style: Style| {
        style.layout.overflow = Overflow::Auto;
        style.layout.scrollbar_width = 15.0;
        style
    };
    // The width left to a block in the scroller: 185 beside a scrollbar.
    let width = |scroller: Style, clip: Style| {
        let (document, ids) = build(&[(0, auto(scroller)), (1, block(None, Some(10.0))), (1, clip), (3, absolute(0.0, 0.0, 20.0, 400.0))]);
        rects_of(&document, &ids[2..3])[0].2
    };
    let scroller = block(Some(200.0), Some(100.0));
    let clip = clipping(block(Some(50.0), Some(50.0)));
    assert_eq!(width(scroller, block(None, None)), 200.0);
    assert_eq!(width(scroller, clip), 200.0);
    assert_eq!(width(relative(scroller), block(None, None)), 185.0);
    assert_eq!(width(relative(scroller), clip), 185.0);
    assert_eq!(width(relative(scroller), relative(clip)), 200.0);
}

/// A transformation makes a static box the containing block (CSS Transforms 1 §2): it clips the absolute boxes in it.
/// One that comes or goes, a position that changes, and a box moved in follow at the next batch.
#[test]
fn a_change_of_containing_block_changes_what_clips() {
    let clip = clipping(block(Some(100.0), Some(50.0)));
    let (mut document, ids) =
        build(&[(0, block(Some(500.0), Some(40.0))), (0, clip), (2, block(None, None)), (3, absolute(30.0, 20.0, 20.0, 200.0))]);
    let state = |document: &UiDocument| {
        let ((x, y), clips) = drawn_at(document, &ids, 4).unwrap();
        (x, y, clips, hit(document, &ids, x + 5.0, y + 150.0))
    };
    let out = (30.0, 20.0, vec![0], 4);
    let held = (30.0, 60.0, vec![0, 2], 0);
    assert_eq!(state(&document), out);
    let mut moved = clip;
    moved.transform = Some(Transform { e: 0.0, ..Transform::IDENTITY });
    apply(&mut document, &[patch(ids[2], fields::POSITION, moved)], "");
    assert_eq!(state(&document), held, "transformed");
    apply(&mut document, &[patch(ids[2], fields::POSITION, clip)], "");
    assert_eq!(state(&document), out, "no more transformed");
    apply(&mut document, &[patch(ids[2], fields::POSITION, relative(clip))], "");
    assert_eq!(state(&document), held, "relative");
    apply(&mut document, &[patch(ids[2], fields::POSITION, clip)], "");
    assert_eq!(state(&document), out, "static again");
    // In flow, it is clipped; absolute again, it is out.
    let mut flowing = absolute(30.0, 20.0, 20.0, 200.0);
    flowing.layout.position = Position::Static;
    apply(&mut document, &[patch(ids[4], fields::POSITION, flowing)], "");
    assert_eq!(drawn_at(&document, &ids, 4), Some(((0.0, 40.0), vec![0, 2])));
    assert_eq!(hit(&document, &ids, 5.0, 200.0), 0);
    apply(&mut document, &[patch(ids[4], fields::POSITION, absolute(30.0, 20.0, 20.0, 200.0))], "");
    assert_eq!(state(&document), out, "absolute again");
}

/// Painted in a band of the page (`UiDocument::set_paint_window`), a static block out of it is left out, not the
/// absolute box in it that is in the band.
#[test]
fn a_box_out_of_its_clip_is_painted_in_the_window_its_parent_is_out_of() {
    let (document, ids) = build(&[
        (0, block(None, Some(5000.0))),
        (0, clipping(block(Some(100.0), Some(50.0)))),
        (2, absolute(10.0, 10.0, 20.0, 20.0)),
    ]);
    document.set_paint_window(Some((0.0, 600.0)));
    assert_eq!(drawn_at(&document, &ids, 2), None);
    assert_eq!(drawn_at(&document, &ids, 3), Some(((10.0, 10.0), vec![0])));
}

/// Boxes with nothing to be out of are painted by the commands they were: the clip of a box is pushed once around the
/// absolute boxes it contains, and no clip is pushed for a box none of whose content is in it.
#[test]
fn no_clip_is_pushed_for_absolute_boxes_alone() {
    let count = |document: &UiDocument| {
        document.display_list().commands.iter().filter(|command| matches!(command, PaintCommand::PushClip { .. })).count()
    };
    let rows = |row: Style| {
        let mut nodes = Vec::new();
        for _ in 0..20 {
            let index = nodes.len() + 1;
            nodes.push((0, row));
            nodes.push((index, absolute(10.0, 10.0, 20.0, 20.0)));
            nodes.push((index, absolute(40.0, 10.0, 20.0, 20.0)));
        }
        build(&nodes).0
    };
    let mut empty = clipping(block(Some(100.0), Some(20.0)));
    empty.rgba = 0;
    // The root's, and each row's once as it is painted; its absolute boxes, out of it, push nothing.
    assert_eq!(count(&rows(empty)), 21);
    assert_eq!(count(&rows(relative(empty))), 21);
}

/// A fixed box in a transformed one is placed, clipped, scrolled and hit as an absolute box it contains (CSS Transforms
/// 1 §2), out of the clips between them alone: painted as the root's, it closed the clips around the transformed box
/// inside its matrix.
#[test]
fn a_fixed_box_in_a_transformed_one_stays_in_it() {
    // A quarter turn about its corner, moved back into the page.
    let turned = Transform { a: 0.0, b: 1.0, c: -1.0, d: 0.0, e: 200.0, ..Transform::IDENTITY };
    for (transform, corner) in [(Transform { f: 30.0, ..Transform::IDENTITY }, (10.0, 35.0)), (turned, (10.0, 5.0))] {
        let mut holder = clipping(block(Some(200.0), Some(200.0)));
        holder.transform = Some(transform);
        let (document, ids) = build(&[
            (0, clipping(block(Some(400.0), Some(300.0)))),
            (1, holder),
            (2, clipping(block(Some(50.0), Some(8.0)))),
            (3, at(Position::Fixed, 10.0, 5.0, 60.0, 20.0)),
            (4, at(Position::Fixed, 70.0, 80.0, 20.0, 20.0)),
        ]);
        assert_eq!(drawn_at(&document, &ids, 4), Some((corner, vec![0, 1, 2])));
        let inner = drawn_at(&document, &ids, 5).unwrap();
        assert_eq!(inner.1, [0, 1, 2]);
        let drawn = document.node_boxes(ids[4]).unwrap().drawn_box;
        let (x, y) = (drawn.x + drawn.width / 2.0, drawn.y + drawn.height / 2.0);
        if transform.axis_aligned() {
            assert_eq!((drawn.x, drawn.y), corner);
        }
        assert_eq!(hit(&document, &ids, x, y), 4, "{x} {y}");
    }
}
