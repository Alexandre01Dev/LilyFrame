//! An inline svg's picture: its markup as an SVG image, with what the page's CSS gives it resolved. The C# host's
//! InlineSvgTests (0e5a24f9), the compiler's cases.
use lilyframe_compiler::compiler::{compile, CompileOptions};

/// `Uri.UnescapeDataString`: %XX sequences as UTF-8 bytes.
fn unescape(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn markup(html: &str) -> String {
    let page = compile(html, CompileOptions { best_effort: true, ..CompileOptions::default() });
    let svg = page.tree.nodes.iter().find(|n| n.tag.as_deref() == Some("svg")).expect("the svg");
    let address = svg.image.as_ref().or(svg.background.as_ref()).expect("its picture").address.clone();
    let markup = address.strip_prefix("data:image/svg+xml,").expect("an SVG data address");
    unescape(markup)
}

#[test]
fn a_custom_property_in_a_presentation_attribute_takes_its_value() {
    // Bootstrap's carousel: <rect fill="var(--bs-secondary-color)">, its theme colour with its alpha.
    let markup = markup(
        "<!DOCTYPE html><html><head><style>:root { --shade: rgba(222, 226, 230, 0.75); }</style></head>\
         <body><svg width=\"40\" height=\"20\"><rect width=\"100%\" height=\"100%\" fill=\"var(--shade)\"/></svg></body></html>",
    );
    assert!(!markup.contains("var("), "{markup}");
    assert!(markup.contains("rgba(222, 226, 230, 0.75)"), "{markup}");
}

#[test]
fn a_stroke_width_the_page_computes_reaches_the_svg_as_a_length() {
    // Tadpole's wires zoomed out: `min(calc(1.5px * var(--inv, 1)), 8px)`, which the SVG engine does not read (it drew
    // them a pixel wide, faint).
    let markup = markup(
        "<!DOCTYPE html><html><head><style>.g path { stroke-width: min(calc(1.5px * var(--inv, 1)), 8px) }</style></head>\
         <body><div class=\"g\" style=\"--inv: 4\"><svg width=\"40\" height=\"20\"><path d=\"M0,10 L40,10\" stroke=\"red\"/></svg></div></body></html>",
    );
    assert!(markup.contains("stroke-width:6px"), "{markup}");
}

#[test]
fn an_svg_whose_overflow_the_page_makes_visible_says_so_on_its_root() {
    // Tadpole's graph: its wires in an svg of 1×1 px, `overflow: visible`, drawn past its box (svg.css hides it otherwise).
    let page = |css: &str| {
        markup(&format!(
            "<!DOCTYPE html><html><head><style>{css}</style></head>\
             <body><svg class=\"w\"><path d=\"M10,10 L250,90\" stroke=\"red\"/></svg></body></html>"
        ))
    };
    let root = |m: &str| m[..m.find('>').unwrap()].to_string();
    assert!(root(&page(".w { width: 1px; height: 1px; overflow: visible }")).contains("overflow=\"visible\""));
    assert!(root(&page(".w { overflow-x: auto }")).contains("overflow=\"visible\""));
    assert!(!root(&page(".w { width: 1px; height: 1px }")).contains("overflow"));
    assert!(!root(&page(".w { overflow: visible } svg.w { overflow: hidden }")).contains("overflow"));
}

#[test]
fn an_svg_holding_text_takes_the_pages_font() {
    // The C# host's InlineSvgTests.AnSvgHoldingTextTakesThePagesFont.
    let text = markup(
        "<!DOCTYPE html><html><head><style>body { font: italic bold 14px Arial, sans-serif }</style></head>\
         <body><svg width=\"40\" height=\"20\"><text x=\"0\" y=\"15\">Hi</text></svg></body></html>",
    );
    assert!(text.contains("font-size:14px"), "{text}");
    assert!(text.contains("font-family:arial, sans-serif"), "{text}");
    assert!(text.contains("font-weight:700;font-style:italic"), "{text}");
    // Without text, the root is as before.
    let plain = markup("<!DOCTYPE html><html><body><svg width=\"20\" height=\"20\"><rect width=\"20\" height=\"20\"/></svg></body></html>");
    assert!(!plain.contains("font-"), "{plain}");
}

#[test]
fn the_pages_rules_on_the_svgs_elements_go_into_their_style() {
    // The C# host's InlineSvgTests.ThePagesRulesOnTheSvgsElementsGoIntoTheirStyle.
    let markup = markup(
        "<!DOCTYPE html><html><head><style>.c .start { stop-color: #2937f0; } .line { stroke: currentColor; stroke-width: 2px } body { color: #102030 }</style></head>\
         <body><svg class=\"c\" width=\"20\" height=\"20\"><linearGradient id=\"g\"><stop class=\"start\" offset=\"0\"/></linearGradient>\
         <path class=\"line\" style=\"opacity:.5\" d=\"M0 0h20\"/><rect width=\"5\" height=\"5\" style=\"fill:red\"/></svg></body></html>",
    );
    assert!(markup.contains("<stop class=\"start\" offset=\"0\" style=\"stop-color:#2937f0\">"), "{markup}");
    assert!(markup.contains("style=\"stroke:#102030;stroke-width:2px;opacity:.5\""), "{markup}");
    assert!(markup.contains("<rect width=\"5\" height=\"5\" style=\"fill:red\">"), "{markup}");
}

#[test]
fn the_svgs_css_fill_takes_custom_properties_and_current_colour() {
    let markup = markup(
        "<!DOCTYPE html><html><head><style>:root { --ink: #123456; } svg { fill: var(--ink); color: #abcdef; }</style></head>\
         <body><svg width=\"20\" height=\"20\"><path d=\"M0 0h20v20z\" stroke=\"currentColor\"/></svg></body></html>",
    );
    assert!(markup.replace(' ', "").contains("fill:#123456"), "{markup}");
    assert!(markup.contains("stroke=\"#abcdef\""), "{markup}");
}

#[test]
fn the_pages_rules_on_the_svg_itself_go_into_its_style() {
    // Tadpole's icons: an svg its class draws (`fill: none; stroke: currentColor`), the path inside carrying neither.
    // The page's stroke on the svg is what coloured the path; without it the icon drew nothing at all (its fill none,
    // its path no stroke), and a window full of them showed an empty toolbar.
    let markup = markup(
        "<!DOCTYPE html><html><head><style>.icon { fill: none; stroke: #e9efe7; stroke-width: 1.5px }</style></head>         <body><svg class=\"icon\" viewBox=\"0 0 16 16\"><path d=\"M2 4h12\"/></svg></body></html>",
    );
    let root = markup.split('>').next().unwrap_or("");
    assert!(root.contains("stroke:#e9efe7"), "{markup}");
    assert!(root.contains("stroke-width:1.5px"), "{markup}");
    assert!(root.contains("fill:none"), "{markup}");
}

#[test]
fn a_mask_or_a_fill_of_another_svg_comes_with_the_svg_that_uses_it() {
    // Discord's avatars: their status dot masked by a mask of a hidden svg elsewhere in the page (drawn as a square
    // without it), and a gradient by url() in a style.
    let markup = markup(
        "<!DOCTYPE html><html><body><svg width=\"92\" height=\"80\" viewBox=\"0 0 92 80\">\
         <rect width=\"16\" height=\"16\" x=\"60\" y=\"60\" fill=\"#23a55a\" mask=\"url(#svg-mask-status-online)\"/>\
         <rect width=\"8\" height=\"8\" style=\"fill: url('#shade')\"/></svg>\
         <svg viewBox=\"0 0 1 1\" style=\"position: absolute; width: 1px; height: 1px\">\
         <mask id=\"svg-mask-status-online\" maskContentUnits=\"objectBoundingBox\" viewBox=\"0 0 1 1\"><circle fill=\"white\" cx=\"0.5\" cy=\"0.5\" r=\"0.5\"/></mask>\
         <linearGradient id=\"shade\"><stop offset=\"0\" stop-color=\"red\"/></linearGradient></svg></body></html>",
    );
    assert!(markup.contains("<defs><mask id=\"svg-mask-status-online\""), "{markup}");
    assert!(markup.contains("<circle"), "{markup}");
    assert!(markup.contains("id=\"shade\""), "{markup}");
}

#[test]
fn a_foreign_object_holding_a_picture_alone_is_an_image_of_it() {
    // Discord's avatar: an img in a div in a foreignObject, masked, its object-fit cover; other HTML is still left out.
    let options = CompileOptions { best_effort: true, resolve_image: Some(std::rc::Rc::new(|src: &str| Some(format!("site/{src}")))), ..CompileOptions::default() };
    let page = compile(
        "<!DOCTYPE html><html><head><style>.avatar { object-fit: cover }</style></head><body><svg width=\"92\" height=\"80\" viewBox=\"0 0 92 80\">\
         <foreignObject x=\"0\" y=\"0\" width=\"80\" height=\"80\" mask=\"url(#m)\"><div><img class=\"avatar\" src=\"a.png\"></div></foreignObject>\
         <foreignObject width=\"10\" height=\"10\"><p>text</p></foreignObject>\
         <mask id=\"m\"><circle fill=\"white\" cx=\"40\" cy=\"40\" r=\"40\"/></mask></svg></body></html>",
        options,
    );
    let svg = page.tree.nodes.iter().find(|n| n.tag.as_deref() == Some("svg")).expect("the svg");
    let address = svg.image.as_ref().or(svg.background.as_ref()).expect("its picture").address.clone();
    let markup = unescape(address.strip_prefix("data:image/svg+xml,").unwrap());
    assert!(markup.contains("<image href=\"site/a.png\" preserveAspectRatio=\"xMidYMid slice\""), "{markup}");
    assert!(markup.contains("mask=\"url(#m)\""), "{markup}");
    assert!(!markup.contains("text"), "{markup}");
}
