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
    // text: drawn (the view's mask layer, 3fd9d1de), not reported.
    assert_eq!(clip(&page, "text"), lilyframe_compiler::node::BACKGROUND_CLIP_TEXT);
    // An invalid value is dropped: the earlier one stands.
    assert_eq!(clip(&page, "bad"), BACKGROUND_CLIP_PADDING_BOX);
    assert!(!page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "background-clip")));
}

/// Transparent text over a background clipped to it keeps its glyphs for the mask (an alpha of 1), and
/// -webkit-text-fill-color fills the glyphs over the colour (the C# host's 3fd9d1de).
#[test]
fn text_over_a_background_clipped_to_it_keeps_its_glyphs_for_the_mask() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>\
         #grad { background: linear-gradient(90deg, red, blue); background-clip: text; color: transparent; }\
         #fill { color: #123456; background: green; -webkit-text-fill-color: transparent; -webkit-background-clip: text; }\
         #span { color: #222; }\
         #span b { background: red; background-clip: text; -webkit-text-fill-color: #ff000080; }\
         #plain { color: transparent; }\
         </style></head><body>\
         <div id=\"grad\">Gradient</div><div id=\"fill\">Fill</div><div id=\"span\">A <b id=\"inner\">bold</b> word</div>\
         <div id=\"plain\">Hidden</div>\
         </body></html>",
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    );
    let text_rgba = |id: &str| {
        let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let leaf = page.tree.descendants_and_self(n).into_iter().find(|&c| page.tree[c].text.is_some()).unwrap();
        page.tree[leaf].text_style.rgba
    };
    assert_eq!(text_rgba("grad"), 0x00000001);
    assert_eq!(text_rgba("fill"), 0x00000001);
    assert_eq!(text_rgba("inner"), 0xFF000080);
    assert_eq!(clip(&page, "inner"), lilyframe_compiler::node::BACKGROUND_CLIP_TEXT);
    assert_eq!(text_rgba("plain"), 0x00000000);
}
