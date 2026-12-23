//! `flow-start` and `flow-end`, the newer names of `flex-start` and `flex-end` (CSS Box Alignment 3 §4.2; Edge 159, WPT
//! css-flexbox `alignment/flow-start-flow-end-*`): each alignment property takes them, and reads one as the other.
use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::ui::UiStyle;

fn style(declarations: &str) -> UiStyle {
    let html = format!(
        "<!DOCTYPE html><html><head><style>#box {{ display: flex; flex-wrap: wrap; {declarations} }}</style></head><body><div id=box><i>a</i></div></body></html>"
    );
    let p = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    *p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("box")).unwrap().style
}

#[test]
fn flow_start_and_flow_end_are_flex_start_and_flex_end() {
    let alignments = |s: &UiStyle| format!("{:?}", (&s.justify_content, &s.align_content, &s.align_items, &s.align_self, &s.justify_items, &s.justify_self));
    for property in ["justify-content", "align-content", "align-items", "align-self", "justify-items", "justify-self", "place-content", "place-items", "place-self"] {
        for overflow in ["", "safe "] {
            for side in ["start", "end"] {
                let flow = style(&format!("{property}: {overflow}flow-{side}"));
                let flex = style(&format!("{property}: {overflow}flex-{side}"));
                assert_eq!(alignments(&flow), alignments(&flex), "{property}: {overflow}flow-{side}");
            }
        }
        assert_ne!(alignments(&style(&format!("{property}: flow-end"))), alignments(&style("")), "{property}: flow-end is dropped");
    }
}
