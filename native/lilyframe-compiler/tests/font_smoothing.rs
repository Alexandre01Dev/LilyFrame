//! `-webkit-font-smoothing`: whether macOS's font smoothing makes a text's strokes heavier, as Chromium has it (inherited;
//! `auto` and `subpixel-antialiased` leave it on), carried to the host by the text's style.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};

fn unsmoothed(page: &CompiledPage, id: &str) -> bool {
    let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    page.tree[n].children.iter().map(|&c| &page.tree[c]).find(|c| c.text.is_some()).expect("a text leaf").text_style.unsmoothed
}

#[test]
fn antialiased_text_is_told_to_the_host_and_inherited() {
    let p = compile(
        "<!DOCTYPE html><html><head><style>\
         #light { -webkit-font-smoothing: antialiased; -moz-osx-font-smoothing: grayscale }\
         #back { -webkit-font-smoothing: auto } #sub { -webkit-font-smoothing: subpixel-antialiased }\
         #first { -webkit-font-smoothing: initial } #same { -webkit-font-smoothing: unset }\
         #bad { -webkit-font-smoothing: grayscale }\
         </style></head><body><p id=\"plain\">a</p>\
         <div id=\"light\">b<p id=\"inside\">c</p><p id=\"back\">d</p><p id=\"sub\">e</p><p id=\"first\">f</p><p id=\"same\">g</p>\
         <p id=\"bad\">h</p></div></body></html>",
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    );
    for (id, expected) in [
        ("plain", false), ("light", true), ("inside", true), ("back", false), ("sub", false), ("first", false), ("same", true),
        ("bad", true),
    ] {
        assert_eq!(unsmoothed(&p, id), expected, "#{id}");
    }
    assert!(!p.elements.iter().any(|e| e.not_drawn.iter().any(|r| r.contains("font-smoothing"))), "nothing reported as not drawn");
}
