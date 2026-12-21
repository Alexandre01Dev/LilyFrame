//! clip-path that leaves nothing hides the box (the C# host's ClipPathTests, 9f85adda), and list-style-image as a list
//! item's marker (1cd87641).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::ui::UiLength;
use std::rc::Rc;

fn text_rgba(page: &CompiledPage, id: &str) -> u32 {
    let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    let leaf = page.tree.descendants_and_self(n).into_iter().find(|&c| page.tree[c].text.is_some()).unwrap();
    page.tree[leaf].text_style.rgba
}

#[test]
fn an_inset_of_half_or_more_hides_the_box_and_what_is_in_it() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>\
         #hidden { clip-path: inset(50%); }\
         #across { clip-path: inset(0 60% 0 40%); }\
         #point { clip-path: polygon(0px 0px, 0px 0px, 0px 0px); }\
         #shown { clip-path: inset(10%); }\
         #star { clip-path: polygon(50% 0, 100% 100%, 0 100%); }\
         #url { clip-path: url(#squircle); }\
         </style></head><body>\
         <p id=\"hidden\">Skip to <b id=\"bold\">content</b></p><p id=\"across\">across</p><p id=\"point\">point</p>\
         <p id=\"shown\">shown</p><p id=\"star\">star</p><p id=\"url\">url</p>\
         </body></html>",
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    );
    assert_eq!(text_rgba(&page, "hidden") & 0xFF, 0);
    assert_eq!(text_rgba(&page, "across") & 0xFF, 0);
    assert_eq!(text_rgba(&page, "point") & 0xFF, 0);
    assert_ne!(text_rgba(&page, "shown") & 0xFF, 0);
    // The text inside it hidden too.
    assert_eq!(text_rgba(&page, "bold") & 0xFF, 0);
    // A shape that leaves something: drawn unclipped, reported.
    // A shape that leaves something: a layer through it (the C# host's 9f49e900); url() alone reported.
    let boxed = |id: &str| &page.tree[page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap()];
    assert!(boxed("shown").clip_path.is_some() && boxed("star").clip_path.is_some());
    assert!(boxed("hidden").clip_path.is_none());
    assert_eq!(page.elements.iter().filter(|e| e.not_drawn.iter().any(|n| n == "clip-path")).count(), 1);
}

#[test]
fn a_list_style_image_is_the_marker_at_its_natural_size() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>\
         .pic { list-style-image: url(dot.png); } .in { list-style: inside url('dot.png'); }\
         .none { list-style: none url(dot.png); } .unknown { list-style-image: url(missing.png); }\
         </style></head><body style=\"margin: 0\">\
         <ul><li id=\"pic\" class=\"pic\">a</li><li id=\"in\" class=\"in\">b</li><li id=\"none\" class=\"none\">c</li>\
         <li id=\"unknown\" class=\"unknown\">d</li><li id=\"plain\">e</li></ul>\
         </body></html>",
        CompileOptions {
            best_effort: true,
            resolve_image: Some(Rc::new(|src: &str| (src == "dot.png").then(|| "C:/site/dot.png".to_string()))),
            image_size: Some(Rc::new(|src: &str| (src == "dot.png").then_some((12.0, 10.0)))),
            ..CompileOptions::default()
        },
    );
    let marker = |id: &str| {
        let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let m = page.tree.descendants_and_self(n).into_iter().find(|&c| page.tree[c].name.as_deref() == Some("::marker"));
        m.map(|m| &page.tree[m])
    };
    let pic = marker("pic").expect("a marker");
    assert_eq!((pic.style.width, pic.style.height), (UiLength::Points(12.0), UiLength::Points(10.0)));
    assert_eq!((pic.style.margin.left, pic.style.margin.right), (UiLength::Points(-19.0), UiLength::Points(7.0)));
    let background = pic.background.as_ref().unwrap();
    assert_eq!((background.address.as_str(), background.size.as_str(), background.repeat.as_str()), ("C:/site/dot.png", "100% 100%", "no-repeat"));
    // Inside: 7 px before the text; with type none and an image, the image.
    assert_eq!(marker("in").unwrap().style.margin.left, UiLength::Points(0.0));
    assert!(marker("none").unwrap().background.is_some());
    // A picture whose size is not known: its type's marker (a disc, no picture).
    assert!(marker("unknown").unwrap().background.is_none());
    assert!(marker("plain").unwrap().background.is_none());
    assert!(!page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "list-style-image")));
}

/// mask-image (and -webkit-mask): an element's background shown only through a picture's alpha (the C# host's
/// MaskTests, 188d523e).
#[test]
fn the_masks_first_layer_is_its_picture_sized_placed_and_repeated() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>\
         #icon { background: #36c; mask-image: url(icon.svg); mask-size: contain; mask-repeat: no-repeat; }\
         #fade { background: red; -webkit-mask-image: linear-gradient(to right, black, transparent); }\
         #short { background: green; -webkit-mask: url(dot.svg) center / 2em no-repeat; font-size: 10px; }\
         #none { background: blue; mask: none; }\
         #none::after { content: ''; display: inline-block; width: 12px; height: 12px; background: blue; mask: url(after.svg) no-repeat; }\
         </style></head><body>\
         <span id=\"icon\"></span><div id=\"fade\"></div><div id=\"short\"></div><div id=\"none\"></div>\
         </body></html>",
        CompileOptions { best_effort: true, resolve_image: Some(Rc::new(|src: &str| Some(format!("C:/site/{src}")))), ..CompileOptions::default() },
    );
    let mask = |id: &str| page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap().mask.as_deref().cloned();
    let icon = mask("icon").unwrap();
    assert_eq!(icon.address, "C:/site/icon.svg");
    assert_eq!((icon.size.as_str(), icon.repeat.as_str()), ("contain", "no-repeat"));
    assert!(mask("fade").unwrap().address.contains("gradient("));
    let dot = mask("short").unwrap();
    assert_eq!((dot.address.as_str(), dot.repeat.as_str(), dot.size.as_str()), ("C:/site/dot.svg", "no-repeat", "20px"));
    assert!(mask("none").is_none());
    // A pseudo-element's too (before, it was drawn whole: a square of its colour in place of an icon).
    assert_eq!(mask("::after").unwrap().address, "C:/site/after.svg");
    assert!(!page.elements.iter().any(|e| e.not_drawn.iter().any(|r| r.starts_with("mask") || r.starts_with("-webkit-mask"))));
}

/// A mask whose picture is not there still masks: transparent black, nothing of the element shown (CSS Masking 1 §4.1).
/// (Before, the element was drawn whole: an icon not fetched was a square of its colour.) An svg mask of the document
/// (`url(#id)`) is not read: no mask.
#[test]
fn a_mask_whose_picture_is_missing_hides_its_element() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>\
         #gone { background: #36c; mask-image: url(gone.svg); } #inner { background: #36c; mask-image: url(#shape); }\
         </style></head><body><div id=\"gone\"></div><div id=\"inner\"></div></body></html>",
        CompileOptions { best_effort: true, resolve_image: Some(Rc::new(|_: &str| None)), ..CompileOptions::default() },
    );
    let mask = |id: &str| page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap().mask.as_deref().cloned();
    assert_eq!(mask("gone").unwrap().address, "gone.svg");
    assert!(mask("inner").is_none());
}

/// An img's object-fit and object-position are its picture's size and position in its box (CSS Images 3 §5.5, §5.6),
/// written as a background's: fill stretches it (the initial value), cover and contain keep its proportions, none is its
/// natural size, scale-down the smaller of none and contain. (Before, every img was stretched to its box: Lunar Client's
/// launch banner, `object-fit: cover` in a box wider than its picture, was squashed.)
#[test]
fn an_imgs_object_fit_and_object_position_place_its_picture() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>img { width: 200px; height: 50px; }\
         #cover { object-fit: cover; } #contain { object-fit: contain; object-position: left top; }\
         #none { object-fit: none; object-position: 10px 20%; } #down { object-fit: scale-down; } #bad { object-fit: stretch; }\
         </style></head><body>\
         <img id=\"fill\" src=\"p.png\"><img id=\"cover\" src=\"p.png\"><img id=\"contain\" src=\"p.png\">\
         <img id=\"none\" src=\"p.png\"><img id=\"down\" src=\"p.png\"><img id=\"bad\" src=\"p.png\">\
         </body></html>",
        CompileOptions {
            best_effort: true,
            resolve_image: Some(Rc::new(|src: &str| (src == "p.png").then(|| "C:/site/p.png".to_string()))),
            image_size: Some(Rc::new(|src: &str| (src == "p.png").then_some((100.0, 100.0)))),
            ..CompileOptions::default()
        },
    );
    let placed = |id: &str| {
        let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
        let image = page.tree[n].image.as_ref().unwrap_or_else(|| panic!("#{id} has no picture"));
        (image.size.clone(), image.position.clone())
    };
    let at = |size: &str, position: &str| (size.to_string(), position.to_string());
    assert_eq!(placed("fill"), at("100% 100%", "50% 50%"));
    assert_eq!(placed("cover"), at("cover", "50% 50%"));
    assert_eq!(placed("contain"), at("contain", "left top"));
    assert_eq!(placed("none"), at("auto", "10px 20%"));
    assert_eq!(placed("down"), at("scale-down", "50% 50%"));
    assert_eq!(placed("bad"), at("100% 100%", "50% 50%"));
}
