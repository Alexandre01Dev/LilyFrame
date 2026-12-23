//! `flex-wrap` and `flex-flow` of several words (CSS Flexbox 2: `nowrap | [wrap | wrap-reverse] || balance`), taken and
//! refused as Edge 159 does.
use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::ui::{UiAlign, UiFlexDirection, UiFlexWrap, UiStyle};

fn style(css: &str, id: &str) -> UiStyle {
    let html = format!("<!DOCTYPE html><style>#box {{ display: flex; {css} }}</style><div id=box><i id=item style='align-self: start'>a</i></div>");
    let p = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    *p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap().style
}

#[test]
fn flex_wrap_takes_balance_beside_a_wrap() {
    for (value, expected) in [
        ("balance", UiFlexWrap::Balance),
        ("wrap balance", UiFlexWrap::Balance),
        ("balance wrap", UiFlexWrap::Balance),
        ("wrap-reverse balance", UiFlexWrap::BalanceReverse),
        ("balance  wrap-reverse", UiFlexWrap::BalanceReverse),
        ("nowrap balance", UiFlexWrap::NoWrap),
        ("balance nowrap", UiFlexWrap::NoWrap),
        ("balance balance", UiFlexWrap::NoWrap),
        ("wrap wrap-reverse balance", UiFlexWrap::NoWrap),
    ] {
        assert_eq!(style(&format!("flex-wrap: {value}"), "box").wrap, expected, "{value}");
    }
    // An item's start is the other side of lines that stack in reverse.
    assert_eq!(style("flex-wrap: wrap-reverse balance", "item").align_self, UiAlign::FlexEnd);
    assert_eq!(style("flex-wrap: balance", "item").align_self, UiAlign::FlexStart);
}

#[test]
fn flex_flow_keeps_the_words_of_its_wrap_together() {
    let (row, column) = (UiFlexDirection::Row, UiFlexDirection::Column);
    for (value, expected) in [
        ("column", (column, UiFlexWrap::NoWrap)),
        ("wrap", (row, UiFlexWrap::Wrap)),
        ("wrap column", (column, UiFlexWrap::Wrap)),
        ("column wrap-reverse balance", (column, UiFlexWrap::BalanceReverse)),
        ("balance wrap-reverse column", (column, UiFlexWrap::BalanceReverse)),
        ("balance column wrap-reverse", (row, UiFlexWrap::NoWrap)),
        ("wrap column balance", (row, UiFlexWrap::NoWrap)),
        ("row row balance", (row, UiFlexWrap::NoWrap)),
    ] {
        let laid = style(&format!("flex-flow: {value}"), "box");
        assert_eq!((laid.direction, laid.wrap), expected, "{value}");
    }
}
