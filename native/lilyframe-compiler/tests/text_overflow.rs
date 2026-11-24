//! text-overflow: ellipsis (the C# host's TextOverflowTests, 6453d461): a block container that clips its overflow
//! ellipsizes its lines; not inherited, not on an inline box, nor where the overflow is visible.
use lilyframe_compiler::compiler::{CompileOptions, compile};

#[test]
fn an_ellipsis_needs_a_block_that_clips_and_is_not_inherited() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>\
         .t { width: 100px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }\
         .v { width: 100px; white-space: nowrap; text-overflow: ellipsis; }\
         .c { overflow: hidden; text-overflow: clip; }\
         </style></head><body>\
         <div class=\"t\" id=\"t\"><span id=\"inner\">a long line of text</span><p id=\"child\">child</p></div>\
         <div class=\"v\" id=\"v\">visible overflow</div>\
         <div class=\"c\" id=\"c\">clip</div>\
         <span class=\"t\" id=\"inline\">an inline box</span>\
         </body></html>",
        CompileOptions { best_effort: true, viewport_width: 800.0, viewport_height: 600.0, ..CompileOptions::default() },
    );
    let ellipsis = |id: &str| page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}")).text_overflow;
    assert!(ellipsis("t"));
    assert!(!ellipsis("inner"));
    assert!(!ellipsis("child"));
    assert!(!ellipsis("v"));
    assert!(!ellipsis("c"));
    assert!(!ellipsis("inline"));
    assert!(!page.elements.iter().any(|e| e.unsupported.iter().any(|r| r.starts_with("text-overflow"))));
}
