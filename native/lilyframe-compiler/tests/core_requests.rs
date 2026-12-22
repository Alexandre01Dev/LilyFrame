//! What the core session asked of the host (the C# host's 529e75d5): line heights given as lengths sent as lengths, border
//! widths snapped as Edge snaps them, inline absolute boxes sent as inline-blocks, left and right resolved against the
//! direction.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiDisplay, UiEdges, UiJustify, UiJustifyContent, UiLineHeightUnit};

fn page(css: &str, body: &str) -> CompiledPage {
    compile(
        &format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>"),
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    )
}

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn leaf<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
    page.tree[n].children.iter().map(|&c| &page.tree[c]).find(|c| c.text.is_some()).unwrap()
}

#[test]
fn line_heights_borders_inline_absolutes_and_physical_justify() {
    let p = page(
        "#px { line-height: 21px } #num { line-height: 1.5 } #normal { line-height: normal }\
         #thin { border: 0.5px solid } #mid { border: 2.7px solid } #none { border: 0 solid }\
         #abs { position: absolute } #absblock { position: absolute; display: inline-block } #absflex { position: absolute; display: inline-flex }\
         .row { display: flex } #rl { justify-content: left } #rr { justify-content: right } #lr { justify-content: left }\
         #vert { justify-content: right; writing-mode: vertical-rl }\
         .grid { display: grid } #gi { justify-items: left } #gs { justify-self: safe right }",
        "<p id=px>a</p><p id=num>b</p><p id=normal>c</p>\
         <div id=thin></div><div id=mid></div><div id=none></div>\
         <span id=abs>x</span><span id=absblock>y</span><span id=absflex>z</span>\
         <div dir=rtl><div class=row id=rl></div><div class=row id=rr></div><div class=row id=vert></div>\
         <div class=grid id=gi><div id=gs></div></div></div><div class=row id=lr></div>",
    );
    // A length goes as a length, on the box and on its text; a number as a number.
    assert_eq!(node(&p, "px").style.line_height_unit, UiLineHeightUnit::Length);
    assert_eq!(leaf(&p, "px").style.line_height_unit, UiLineHeightUnit::Length);
    assert_eq!(node(&p, "num").style.line_height_unit, UiLineHeightUnit::Number);
    assert_eq!(node(&p, "normal").style.line_height_unit, UiLineHeightUnit::Normal);
    // Over 0 and under 1 px is 1, more is floored.
    assert_eq!(node(&p, "thin").style.border, UiEdges::new(1.0, 1.0, 1.0, 1.0));
    assert_eq!(node(&p, "mid").style.border, UiEdges::new(2.0, 2.0, 2.0, 2.0));
    assert_eq!(node(&p, "none").style.border, UiEdges::new(0.0, 0.0, 0.0, 0.0));
    // An absolute box that was inline or inline-block goes as inline-block; others are blockified.
    assert_eq!(node(&p, "abs").style.display, UiDisplay::InlineBlock);
    assert_eq!(node(&p, "absblock").style.display, UiDisplay::InlineBlock);
    assert_eq!(node(&p, "absflex").style.display, UiDisplay::Flex);
    // In a right-to-left row, left is the end and right the start; in a vertical one right is the start.
    assert_eq!(node(&p, "rl").style.justify_content, UiJustifyContent::FlexEnd);
    assert_eq!(node(&p, "rr").style.justify_content, UiJustifyContent::FlexStart);
    assert_eq!(node(&p, "vert").style.justify_content, UiJustifyContent::FlexStart);
    assert_eq!(node(&p, "lr").style.justify_content, UiJustifyContent::FlexStart);
    // A grid's justify-items left in rtl is the end; justify-self right against its rtl parent the start, safe kept.
    assert_eq!(node(&p, "gi").style.justify_items, UiJustify::End);
    assert_eq!(node(&p, "gs").style.justify_self, UiJustify(UiJustify::Start.0 | UiJustify::Safe.0));
}

/// justify-content's left and right on a flex container's main axis: line-left and line-right on a row's, the inline
/// axis, in a vertical writing mode too, whatever the direction; physical on a column's where it is horizontal, a vertical writing mode's block
/// axis (left is the end in vertical-rl, the start in vertical-lr), else the start (Chromium 152, WPT css-flexbox
/// `flex-abspos-staticpos-justify-content-vertWM-001`: right in a vertical-rl row is at the bottom; `-002`: left in a
/// vertical-rl column is at the left).
#[test]
fn left_and_right_on_a_vertical_main_axis() {
    let p = page(
        ".f { display: flex } .rl { writing-mode: vertical-rl } .lr { writing-mode: vertical-lr } .c { flex-direction: column }\
         .cr { flex-direction: column-reverse } .l { justify-content: left } .r { justify-content: right }",
        "<div class='f rl l' id=rowl></div><div class='f rl r' id=rowr></div>\
         <div class='f rl c l' id=coll></div><div class='f rl c r' id=colr></div>\
         <div class='f lr c l' id=lrl></div><div class='f lr c r' id=lrr></div>\
         <div class='f c r' id=hr></div><div class='f rl cr l' id=revl></div>\
         <div dir=rtl><div class='f rl l' id=rtll></div><div class='f rl r' id=rtlr></div><div class='f l' id=hrtll></div>\
         <div class='f rl c l' id=rtlcl></div></div>",
    );
    let justify = |id: &str| node(&p, id).style.justify_content;
    assert_eq!((justify("rowl"), justify("rowr")), (UiJustifyContent::FlexStart, UiJustifyContent::FlexEnd));
    assert_eq!((justify("coll"), justify("colr")), (UiJustifyContent::FlexEnd, UiJustifyContent::FlexStart));
    assert_eq!((justify("lrl"), justify("lrr")), (UiJustifyContent::FlexStart, UiJustifyContent::FlexEnd));
    assert_eq!(justify("hr"), UiJustifyContent::FlexStart);
    assert_eq!(justify("revl"), UiJustifyContent::FlexStart);
    // Line-left and line-right stay where they are when the direction turns, the start moving: in a right-to-left row,
    // vertical or not, left is the end; a column's physical left too.
    assert_eq!((justify("rtll"), justify("rtlr")), (UiJustifyContent::FlexEnd, UiJustifyContent::FlexStart));
    assert_eq!(justify("hrtll"), UiJustifyContent::FlexEnd);
    assert_eq!(justify("rtlcl"), UiJustifyContent::FlexEnd);
}
