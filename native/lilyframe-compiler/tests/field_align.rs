//! `text-align` in a one-line field (its places beside Chromium's: lilyframe-host's field_align): its text's box is as wide
//! as the field when the text goes elsewhere than to its line's start, less the room Blink keeps for the button of a
//! number or a search field; as wide as its text otherwise, as before; the same whichever way the page came to it.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::ui::{UiLength, UiTextAlign};

fn compiled(html: &str, width: f64) -> CompiledPage {
    compile(html, CompileOptions { viewport_width: width, viewport_height: 800.0, states: true, best_effort: true, ..CompileOptions::default() })
}

/// Each field's text: whether it fills the field, how it is aligned, its margins.
fn texts(p: &CompiledPage) -> Vec<(bool, UiTextAlign, UiLength, UiLength)> {
    let nodes = p.tree.descendants_and_self(p.root.unwrap());
    let leaves = nodes.into_iter().filter_map(|n| p.tree[n].field.as_ref().and_then(|f| f.leaf));
    leaves.map(|l| &p.tree[l].style).map(|s| (s.grow > 0.0, UiTextAlign(s.text_align.0 & 0xff), s.margin.left, s.margin.right)).collect()
}

fn one(attributes: &str, css: &str) -> (bool, UiTextAlign, UiLength, UiLength) {
    let all = texts(&compiled(&format!("<style>input {{ font-size: 16px }} {css}</style><input value=a {attributes}>"), 1000.0));
    assert_eq!(all.len(), 1);
    all[0]
}

const NONE: UiLength = UiLength::Zero;

#[test]
fn a_text_sent_elsewhere_than_its_start_fills_its_field() {
    // (What fills its field is aligned from its left, right to left too: `start` is the left there.)
    let (start, end, center) = (UiTextAlign::Start, UiTextAlign::End, UiTextAlign::Center);
    for (align, ltr, rtl) in [("left", (false, start), (true, start)), ("right", (true, end), (false, start)), ("start", (false, start), (false, start)),
        ("end", (true, end), (true, start)), ("center", (true, center), (true, center))]
    {
        for (direction, wanted) in [("ltr", ltr), ("rtl", rtl)] {
            let got = one(&format!("dir={direction} style='text-align: {align}'"), "");
            assert_eq!(got, (wanted.0, wanted.1, NONE, NONE), "{align}, {direction}");
        }
    }
    // Not inherited (the browser's own rule), and a text area aligns its lines by itself.
    assert!(!texts(&compiled("<div style='text-align: right'><input value=a></div>", 1000.0))[0].0);
    assert!(!texts(&compiled("<textarea style='text-align: right'>a</textarea>", 1000.0))[0].0);
}

#[test]
fn the_room_of_the_button_after_the_text() {
    let room = |attributes: &str, css: &str| {
        let (_, _, left, right) = one(attributes, &format!("input {{ text-align: right }} {css}"));
        (left, right)
    };
    let px = UiLength::Points;
    assert_eq!(room("type=number value=1", ""), (NONE, px(15.0)));
    assert_eq!(room("type=number value=1", "input { appearance: textfield }"), (NONE, px(15.0)));
    assert_eq!(room("type=number value=1", "input::-webkit-inner-spin-button { -webkit-appearance: none; margin: 0 }"), (NONE, NONE));
    assert_eq!(room("type=number value=1", "input::-webkit-inner-spin-button { display: none }"), (NONE, NONE));
    assert_eq!(room("type=number value=1 dir=rtl style='text-align: left'", ""), (px(15.0), NONE));
    assert_eq!(room("type=search", ""), (NONE, px(15.0)));
    assert_eq!(room("type=search style='font-size: 32px'", ""), (NONE, px(25.0)));
    assert_eq!(room("type=search", "input::-webkit-search-cancel-button { -webkit-appearance: none }"), (NONE, px(4.0)));
    assert_eq!(room("type=search", "input::-webkit-search-cancel-button { display: none }"), (NONE, NONE));
}

#[test]
fn an_indent_is_a_margin_at_the_texts_start() {
    let px = UiLength::Points;
    let margins = |attributes: &str| {
        let (fills, _, left, right) = one(attributes, "");
        (fills, left, right)
    };
    assert_eq!(margins("style='text-indent: 20px'"), (false, px(20.0), NONE));
    assert_eq!(margins("style='text-indent: 20px' dir=rtl"), (false, NONE, px(20.0)));
    assert_eq!(margins("style='text-indent: -8px; text-align: center'"), (true, px(-8.0), NONE));
    assert_eq!(margins("style='text-indent: 10%; text-align: right' type=search"), (true, UiLength::Percent(10.0), px(15.0)));
    // Not inherited, as `text-align`; a text area's would be of its first line alone.
    assert_eq!(texts(&compiled("<div style='text-indent: 20px'><input value=a></div>", 1000.0))[0].2, NONE);
    assert_eq!(texts(&compiled("<textarea style='text-indent: 20px'>a</textarea>", 1000.0))[0].2, NONE);
}

#[test]
fn the_same_however_the_page_came_to_it() {
    const PAGE: &str = "<style>input { text-align: right } @media (min-width: 1100px) { input { text-align: center } } @media (min-width: 1300px) { input { text-align: start } }
        .l { text-align: left } @media (min-width: 1100px) { .l { text-align: right } } @media (min-width: 1300px) { .l { text-align: end; text-indent: 8px } }</style>
        <input value=a><input class=l dir=rtl value=c><input type=number value=1><input placeholder=b>";
    for restructures in [false, true] {
        let mut p = compiled(PAGE, 1000.0);
        p.set_restructures(restructures);
        for width in [1200.0, 1000.0, 1400.0, 1200.0, 1400.0, 1000.0] {
            p.resize(width, 800.0);
            assert_eq!(texts(&p), texts(&compiled(PAGE, width)), "at {width}, restructures {restructures}");
        }
    }
}
