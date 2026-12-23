//! The flexible boxes of 2009 (`display: -webkit-box` and its `-webkit-box-*`), which Chromium lays out as a flex
//! container of one line, and `-webkit-line-clamp`, which makes one a block.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiAlign, UiDisplay, UiFlexDirection, UiFlexWrap, UiJustifyContent, UiStyle};

fn page(style: &str) -> CompiledPage {
    compile(
        &format!("<!DOCTYPE html><html><head><style>{style}</style></head><body><div id=b><p id=c>aa</p></div></body></html>"),
        CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, ..CompileOptions::default() },
    )
}

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// The styles of `#b` and of its child under a sheet.
fn styles(style: &str) -> (UiStyle, UiStyle) {
    let p = page(style);
    (*node(&p, "b").style, *node(&p, "c").style)
}

#[test]
fn a_legacy_box_is_a_flex_container_of_one_line() {
    let (b, _) = styles("#b { display: -webkit-box; flex-wrap: wrap; flex-direction: column; align-items: center; justify-content: center }");
    assert_eq!((b.display, b.direction, b.wrap), (UiDisplay::Flex, UiFlexDirection::Row, UiFlexWrap::NoWrap));
    assert_eq!((b.align_items, b.justify_content), (UiAlign::Stretch, UiJustifyContent::FlexStart));
    for (orient, reverse, direction) in [
        ("horizontal", "normal", UiFlexDirection::Row),
        ("inline-axis", "reverse", UiFlexDirection::RowReverse),
        ("vertical", "normal", UiFlexDirection::Column),
        ("block-axis", "reverse", UiFlexDirection::ColumnReverse),
    ] {
        let sheet = format!("#b {{ display: -webkit-inline-box; -webkit-box-orient: {orient}; -webkit-box-direction: {reverse} }}");
        let (b, _) = styles(&sheet);
        assert_eq!((b.display, b.direction), (UiDisplay::InlineFlex, direction), "{sheet}");
    }
    for (pack, align, justify, items) in [
        ("start", "start", UiJustifyContent::FlexStart, UiAlign::FlexStart),
        ("center", "center", UiJustifyContent::Center, UiAlign::Center),
        ("end", "end", UiJustifyContent::FlexEnd, UiAlign::FlexEnd),
        ("justify", "baseline", UiJustifyContent::SpaceBetween, UiAlign::Baseline),
        // (Values of the flex properties are none of theirs.)
        ("flex-end", "flex-end", UiJustifyContent::FlexStart, UiAlign::Stretch),
    ] {
        let sheet = format!("#b {{ display: -webkit-box; -webkit-box-pack: {pack}; -webkit-box-align: {align} }}");
        let (b, _) = styles(&sheet);
        assert_eq!((b.justify_content, b.align_items), (justify, items), "{sheet}");
    }
}

#[test]
fn its_children_flex_by_their_own_property() {
    let (_, c) = styles("#b { display: -webkit-box } #c { flex: 3 1 0; -webkit-box-flex: 2; -webkit-box-ordinal-group: 4 }");
    assert_eq!((c.grow, c.shrink, c.order), (2.0, 2.0, 4));
    let (_, c) = styles("#b { display: -webkit-box } #c { flex-grow: 3 }");
    assert_eq!((c.grow, c.shrink), (0.0, 0.0));
    // (Nor does align-self place them: Chromium 152, WPT css-flexbox `flexbox-safe-overflow-position-006`.)
    let (_, c) = styles("#b { display: -webkit-box; -webkit-box-align: end } #c { align-self: safe center }");
    assert_eq!(c.align_self, UiAlign::Auto);
    // In a flex container, those of flex; the sheets of today write both.
    let (b, c) = styles(
        "#b { display: -webkit-box; display: flex; -webkit-box-pack: center; -webkit-box-orient: vertical } #c { -webkit-box-flex: 2; flex-grow: 3 }",
    );
    assert_eq!((b.display, b.direction, b.justify_content), (UiDisplay::Flex, UiFlexDirection::Row, UiStyle::initial().justify_content));
    assert_eq!((c.grow, c.shrink), (3.0, 1.0));
}

#[test]
fn a_vertical_box_with_a_line_clamp_is_a_block() {
    let clamped = "display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2";
    let (b, c) = styles(&format!("#b {{ {clamped} }} #c {{ flex-grow: 3 }}"));
    assert_eq!((b.display, b.line_clamp, c.grow), (UiDisplay::FlowRoot, 2, 3.0));
    let (b, _) = styles(&format!("#b {{ {clamped}; -webkit-box-orient: horizontal }}"));
    assert_eq!((b.display, b.line_clamp), (UiDisplay::Flex, 0));
    // Hidden, or made a flex container after it, it is no longer a box of 2009.
    for (after, display) in [("none", UiDisplay::None), ("flex", UiDisplay::Flex), ("block", UiDisplay::Block)] {
        let (b, _) = styles(&format!("#b {{ {clamped} }} div {{ display: {after} !important }}"));
        assert_eq!((b.display, b.line_clamp), (display, 0), "{after}");
    }
}

#[test]
fn a_word_break_breaks_a_line_that_does_not_wrap() {
    let p = compile(
        "<!DOCTYPE html><body><nobr id=a>aaa<wbr>bbb</nobr>",
        CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, ..CompileOptions::default() },
    );
    let texts: Vec<_> = p.tree.nodes.iter().filter_map(|n| n.text.as_deref().map(|t| (t.to_string(), n.style.white_space))).collect();
    let of = |text: &str| texts.iter().find(|(t, _)| t == text).unwrap().1;
    assert_ne!(of("\u{200B}"), of("aaa"));
    assert_eq!(of("aaa"), of("bbb"));
}

#[test]
fn its_children_are_aligned_by_the_box_alone() {
    // Edge 159: `align-self` does nothing in one, safe or not; it does in a flex container.
    for value in ["center", "safe center", "end", "self-end"] {
        let (_, c) = styles(&format!("#b {{ display: -webkit-box; -webkit-box-align: end }} #c {{ align-self: {value} }}"));
        assert_eq!(c.align_self, UiAlign::Auto, "{value}");
        for kept in ["#b { display: flex }", "#b { display: -webkit-box } #c { position: absolute; inset: 0 }"] {
            let (_, c) = styles(&format!("{kept} #c {{ align-self: {value} }}"));
            assert_ne!(c.align_self, UiAlign::Auto, "{kept} {value}");
        }
        let (_, c) = styles(&format!("#b {{ display: -webkit-box }} #c {{ position: absolute; align-self: {value} }}"));
        assert_eq!(c.align_self, UiAlign::Auto, "absolute {value}");
    }
}
