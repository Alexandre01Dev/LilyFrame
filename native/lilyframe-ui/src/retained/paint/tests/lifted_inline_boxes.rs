//! An inline box that is positioned, or a stacking context, is painted in its turn among the positioned boxes, not with the
//! lines it is on (CSS 2 Appendix E), as Edge 159 paints it: over a positioned box before its block.

use super::*;
use crate::flex::Position;

/// What is painted, in order: `f` and a node's place for its background, `t` for a line of its text.
fn order(document: &UiDocument, ids: &[NodeId]) -> Vec<String> {
    struct Order<'a>(&'a [NodeId], Vec<String>, usize);
    impl PaintSink for Order<'_> {
        fn command(&mut self, command: PaintCommand) {
            let at = |node: NodeId| self.0.iter().position(|id| *id == node).unwrap();
            match command {
                PaintCommand::Fill { node, .. } => self.1.push(format!("f{}", at(node))),
                PaintCommand::Text { node, first_glyph, glyph_count, .. } => {
                    assert_eq!((first_glyph + glyph_count) as usize, self.2, "a text's glyphs are the last ones given");
                    self.1.push(format!("t{}", at(node)));
                }
                _ => {}
            }
        }
        fn glyph(&mut self, _glyph: PaintGlyph) {
            self.2 += 1;
        }
    }
    let mut order = Order(ids, Vec::new(), 0);
    let counts = document.paint(&mut order);
    assert_eq!(counts.glyphs, order.2);
    order.1
}

/// A page: an absolute box, then a block with "aa", an inline box as `dress` makes it around "bb" (and, in it, another as
/// `inner` makes it around "cc"), then "dd". The nodes: 0 the page, 1 the absolute box, 2 the block, 3 "aa", 4 the box,
/// 5 "bb", 6 the inner box, 7 "cc", 8 "dd".
fn page(dress: impl Fn(&mut Style), inner: impl Fn(&mut Style)) -> (UiDocument, Vec<NodeId>) {
    let (mut document, font) = document();
    let mut root = static_block(300.0, 200.0);
    root.layout.position = Position::Relative;
    let mut cover = static_block(300.0, 200.0);
    cover.layout.position = Position::Absolute;
    cover.rgba = 0xFF00_00FF;
    let block = static_block(300.0, 50.0);
    let mut text = String::new();
    let mut word = |words: &str| {
        let mut style = inline_level(text_leaf(Style::default(), font, &mut text, words));
        style.layout.position = Position::Static;
        style
    };
    let words = ["aa", "bb", "cc", "dd"].map(&mut word);
    let boxed = |dress: &dyn Fn(&mut Style)| {
        let mut style = inline_level(Style::default());
        style.layout.position = Position::Static;
        style.strut = Some(crate::retained::Strut { font, style: SET });
        style.rgba = 0x0000_FFFF;
        dress(&mut style);
        style
    };
    let [aa, bb, cc, dd] = words;
    let operations = [
        insert(None, root),
        insert(Some(0), cover),
        insert(Some(0), block),
        insert(Some(2), aa),
        insert(Some(2), boxed(&dress)),
        insert(Some(4), bb),
        insert(Some(4), boxed(&inner)),
        insert(Some(6), cc),
        insert(Some(2), dd),
    ];
    let ids = apply(&mut document, &operations, &text);
    (document, ids)
}

#[test]
fn an_inline_box_out_of_the_flow_is_painted_over_a_positioned_box_before_it() {
    let plain = |_: &mut Style| {};
    let relative = |style: &mut Style| style.layout.position = Position::Relative;
    let context = |style: &mut Style| style.stacking_context = true;
    let raised = |style: &mut Style| (style.layout.position, style.z_index) = (Position::Relative, Some(1));
    let sunk = |style: &mut Style| (style.layout.position, style.z_index) = (Position::Relative, Some(-1));
    let of = |dress: &dyn Fn(&mut Style), inner: &dyn Fn(&mut Style)| {
        let (document, ids) = page(dress, inner);
        let first = order(&document, &ids);
        assert_eq!(order(&document, &ids), first, "the same drawn from what is kept");
        first.join(" ")
    };
    // In the flow, with the lines: under the absolute box.
    assert_eq!(of(&plain, &plain), "f4 f6 t3 t5 t7 t8 f1");
    for lifted in [&relative as &dyn Fn(&mut Style), &context, &raised] {
        assert_eq!(of(lifted, &plain), "t3 t8 f1 f4 f6 t5 t7");
    }
    assert_eq!(of(&sunk, &plain), "f4 f6 t5 t7 t3 t8 f1");
    // One in the other: each in its turn, the inner after the outer or alone.
    assert_eq!(of(&relative, &relative), "t3 t8 f1 f4 t5 f6 t7");
    assert_eq!(of(&plain, &context), "f4 t3 t5 t8 f1 f6 t7");
    // (Under all of the outer's by the letter of Appendix E but its background: its text is painted with its box, as a
    // block's is.)
    assert_eq!(of(&raised, &sunk), "t3 t8 f1 f4 t5 f6 t7");
}

#[test]
fn what_is_kept_of_the_lines_follows_a_change_of_layer() {
    let (mut document, ids) = page(|_| {}, |_| {});
    assert_eq!(order(&document, &ids).join(" "), "f4 f6 t3 t5 t7 t8 f1");
    // (Its marker goes with the background.)
    let lift = |document: &mut UiDocument, stacking_context: bool| {
        let style = Style { rgba: 0x0000_FFFF, stacking_context, ..Style::default() };
        apply(document, &[patch(ids[4], fields::RGBA, style)], "");
    };
    lift(&mut document, true);
    assert_eq!(order(&document, &ids).join(" "), "t3 t8 f1 f4 f6 t5 t7");
    lift(&mut document, false);
    assert_eq!(order(&document, &ids).join(" "), "f4 f6 t3 t5 t7 t8 f1");
}
