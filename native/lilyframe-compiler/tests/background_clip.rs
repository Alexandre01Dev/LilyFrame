//! background-clip (CSS Backgrounds 3 §3.7): how far an element's background reaches, its bottom layer's value. The C#
//! host's BackgroundClipTests (89a4d633).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::{BACKGROUND_CLIP_BORDER_BOX, BACKGROUND_CLIP_CONTENT_BOX, BACKGROUND_CLIP_PADDING_BOX};

fn clip(page: &CompiledPage, id: &str) -> u8 {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}")).background_clip
}

#[test]
fn the_clip_is_the_bottom_layers_and_the_shorthand_sets_it() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>\
         div { border: 10px solid transparent; padding: 4px; }\
         #indicator { background-color: #fff; background-clip: padding-box; }\
         #content { background: red content-box; }\
         #two { background: red border-box padding-box; }\
         #layers { background-clip: content-box, padding-box; }\
         #reset { background-clip: padding-box; background: blue; }\
         #prefixed { -webkit-background-clip: padding-box; }\
         #text { background-clip: text; }\
         #bad { background-clip: padding-box; background-clip: sideways; }\
         </style></head><body>\
         <div id=\"indicator\"></div><div id=\"content\"></div><div id=\"two\"></div><div id=\"layers\"></div>\
         <div id=\"reset\"></div><div id=\"prefixed\"></div><div id=\"text\"></div><div id=\"bad\"></div>\
         </body></html>",
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    );
    assert_eq!(clip(&page, "indicator"), BACKGROUND_CLIP_PADDING_BOX);
    assert_eq!(clip(&page, "content"), BACKGROUND_CLIP_CONTENT_BOX);
    // Two boxes: the origin, then the clip.
    assert_eq!(clip(&page, "two"), BACKGROUND_CLIP_PADDING_BOX);
    assert_eq!(clip(&page, "layers"), BACKGROUND_CLIP_PADDING_BOX);
    // The shorthand resets it.
    assert_eq!(clip(&page, "reset"), BACKGROUND_CLIP_BORDER_BOX);
    assert_eq!(clip(&page, "prefixed"), BACKGROUND_CLIP_PADDING_BOX);
    // text is not drawn: its background as a border box's, reported.
    assert_eq!(clip(&page, "text"), BACKGROUND_CLIP_BORDER_BOX);
    assert!(page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "background-clip: text")));
    // An invalid value is dropped: the earlier one stands.
    assert_eq!(clip(&page, "bad"), BACKGROUND_CLIP_PADDING_BOX);
    assert!(!page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "background-clip")));
}
