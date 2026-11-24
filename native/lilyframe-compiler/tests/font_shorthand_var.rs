//! The font shorthand with a var(): split once its values are known, in its place in the cascade (CSS Variables 1 §3).
//! The C# host's FontShorthandVarTests (b09b54a9).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::TextStyle;

fn text<'a>(page: &'a CompiledPage, id: &str) -> &'a TextStyle {
    let at = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    &page.tree.nodes.iter().find(|n| n.parent == Some(at) && n.text.is_some()).expect("its text").text_style
}

#[test]
fn a_font_shorthand_with_a_variable_sets_its_longhands_and_a_later_longhand_still_wins() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>\
         :root { --body: italic 700 20px/30px Georgia, serif; --size: 18px; }\
         #whole { font: var(--body); }\
         #mixed { font: 400 var(--size)/1.5 Arial; }\
         #later { font: var(--body); font-size: 10px; }\
         #missing { font-size: 33px; font: var(--nothing); }\
         </style></head><body>\
         <p id=\"whole\">A</p><p id=\"mixed\">B</p><p id=\"later\">C</p><p id=\"missing\">D</p>\
         </body></html>",
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    );
    assert!(page.elements.iter().all(|e| !e.unsupported.iter().any(|r| r.contains("var("))));
    let whole = text(&page, "whole");
    assert_eq!(whole.font_size, 20.0);
    assert!((whole.line_height * whole.font_size - 30.0).abs() < 1e-3, "{}", whole.line_height * whole.font_size);
    assert_eq!(text(&page, "mixed").font_size, 18.0);
    assert_eq!(text(&page, "later").font_size, 10.0);
    // Invalid at computed-value time: unset (inherited: the parent's 16px), the earlier 33px gone.
    assert_eq!(text(&page, "missing").font_size, 16.0);
}
