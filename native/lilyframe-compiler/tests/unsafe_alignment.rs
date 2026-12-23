//! CSS `unsafe` before `align-content` (CSS Box Alignment 3 §4.4), sent to the core beside the value (`LF_UI_ALIGN_UNSAFE`),
//! and gone with the value it was written for.
use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::ui::{UiAlign, UiAlignContent};

#[test]
fn an_unsafe_content_alignment_is_said_to_the_core() {
    let (safe, spills) = (UiAlign::Safe.0, UiAlign::Unsafe.0);
    for (css, expected) in [
        ("align-content: center", UiAlignContent::Center.0),
        ("align-content: unsafe center", UiAlignContent::Center.0 | spills),
        ("align-content: safe center", UiAlignContent::Center.0 | safe),
        ("align-content: unsafe end", UiAlignContent::FlexEnd.0 | spills),
        ("align-content: unsafe end; align-content: center", UiAlignContent::Center.0),
        ("align-content: unsafe end; align-content: safe center", UiAlignContent::Center.0 | safe),
        ("place-content: unsafe end center", UiAlignContent::FlexEnd.0 | spills),
        ("align-content: inherit", UiAlignContent::Center.0 | spills),
    ] {
        let html = format!("<!DOCTYPE html><div style=\"align-content: unsafe center\"><p id=a style=\"{css}\">a</p></div>");
        let p = compile(&html, CompileOptions::default());
        let node = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap();
        assert_eq!(node.style.align_content.0, expected, "{css}");
    }
}
