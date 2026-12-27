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
fn an_svg_shrinks_in_a_row_unless_its_overflow_is_visible() {
    // svg.css hides its overflow, whose automatic minimum is then 0 (Chromium 152); the picture is cut without the core.
    use lilyframe_compiler::ui::{UiLength, UiOverflow};
    let seen = |css: &str| {
        let page = compile(&format!("<!DOCTYPE html><html><head><style>{css}</style></head><body><p style='display:flex'><svg width=24 height=24></svg></p></body></html>"), CompileOptions::default());
        let node = page.tree.nodes.iter().find(|n| n.tag.as_deref() == Some("svg")).unwrap();
        (node.style.min_width, node.style.min_height, node.style.overflow)
    };
    assert_eq!(seen(""), (UiLength::Zero, UiLength::Zero, UiOverflow::Visible));
    assert_eq!(seen("svg { min-width: 24px }"), (UiLength::Points(24.0), UiLength::Zero, UiOverflow::Visible));
    assert_eq!(seen("svg { overflow: visible }"), (UiLength::Auto, UiLength::Auto, UiOverflow::Visible));
    assert_eq!(seen("svg { border-radius: 50% }"), (UiLength::Zero, UiLength::Zero, UiOverflow::Hidden));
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
fn current_colour_keeps_its_transparency_in_an_svg() {
    // apple.com's menu: its words are svgs filled with the links' colour.
    let markup = markup(
        "<!DOCTYPE html><html><head><style>a { color: rgba(0, 0, 0, 0.8) } svg { fill: currentColor }</style></head>\
         <body><a><svg width=\"20\" height=\"20\"><path d=\"M0 0h20v20z\"/></svg></a></body></html>",
    );
    assert!(markup.replace(' ', "").contains("fill:#000000cc"), "{markup}");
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

/// A lottie animation's svg holds every layer of its film, those of other moments `display: none`: they are left out of
/// its picture, unless something may show them.
#[test]
fn hidden_layers_are_left_out() {
    let markup = |css: &str, layer: &str| {
        markup(&format!(
            "<!DOCTYPE html><style>{css}</style><svg width=\"34\" height=\"34\"><g style=\"display: block;\"><path d=\"M0 0h9v9z\"/></g>{layer}</svg>"
        ))
    };
    let hidden = "<g class=\"later\" style=\"display: none;\"><g><path d=\"M1 2h3v4z\"/></g></g>";
    let without = markup("", hidden);
    assert!(without.contains("M0 0h9v9z") && !without.contains("M1 2h3v4z"), "{without}");
    // The same page compiled again, its rules known: the same.
    assert_eq!(without, markup("", hidden));
    for (css, layer) in [
        (".later { display: block !important }", hidden),
        ("", "<g style=\"display: none;\"><path id=\"later\" d=\"M1 2h3v4z\"/></g><use href=\"#later\"/>"),
        ("", "<g style=\"display: none;\"><set attributeName=\"display\" to=\"block\"/><path d=\"M1 2h3v4z\"/></g>"),
        ("", "<g style=\"display: none; display: block\"><path d=\"M1 2h3v4z\"/></g>"),
    ] {
        let kept = markup(css, layer);
        assert!(kept.contains("M1 2h3v4z"), "{css} {layer}: {kept}");
    }
}

/// Attributes and text encoded: the marks of markup, U+00A0 to U+00FF and past U+FFFF as entities.
#[test]
fn markup_is_encoded_by_runs() {
    let markup = markup("<!DOCTYPE html><svg><text data-a=\"a&lt;b&gt;&quot;c' & é\u{a0}€中\u{1F438}z\">é€&amp;\u{1F438}!</text></svg>");
    assert!(markup.contains("data-a=\"a&lt;b&gt;&quot;c&#39; &amp; &#233;&#160;€中&#128056;z\""), "{markup}");
    assert!(markup.contains(">&#233;€&amp;&#128056;!<"), "{markup}");
}

#[test]
fn an_svg_inherits_the_fill_and_stroke_of_the_boxes_around_it() {
    // GitLab's icons: `span:not([fill=none]) { fill: currentColor }` around an svg that says no colour of its own.
    let icon = |around: &str, on: &str| {
        markup(&format!(
            "<!DOCTYPE html><html><head><style>.icon {{ {around} }} svg {{ {on} }}</style></head><body style='color: #102030'><span class=icon><b>\
             <svg width=20 height=20 stroke-width=3><path d='M0 0h20v20z'/></svg></b></span></body></html>"
        ))
        .replace(' ', "")
    };
    assert!(icon("fill: currentColor; color: #abcdef; stroke: red", "").contains("fill:#abcdef;stroke:red"));
    // Its own colour is the one its `currentColor` says; its own rule and its own attribute win.
    assert!(icon("fill: currentColor", "color: #112233").contains("fill:#112233"));
    let own = icon("fill: red; stroke-width: 9", "fill: teal");
    assert!(own.contains("fill:teal") && !own.contains("fill:red") && !own.contains("stroke-width:9"), "{own}");
    // Taken back between the two.
    assert!(!icon("fill: red", "").is_empty() && !icon("fill: initial", "").contains("fill:"));
}

#[test]
fn a_gradient_names_its_template_in_another_svg_of_the_page() {
    let markup = markup(
        "<!DOCTYPE html><html><body><svg width=\"20\" height=\"20\"><defs>\
         <linearGradient id=\"b\" href=\"#a\" x2=\"0\"/></defs><rect width=\"20\" height=\"20\" fill=\"url(#b)\"/></svg>\
         <svg width=\"0\" height=\"0\"><defs><linearGradient id=\"a\"><stop stop-color=\"#ff0000\"/><stop offset=\"1\" stop-color=\"#0000ff\"/></linearGradient></defs></svg>\
         </body></html>",
    );
    assert!(markup.contains("id=\"a\""), "{markup}");
    assert!(markup.contains("#0000ff"), "{markup}");
}

#[test]
fn a_foreign_object_holding_an_empty_box_is_its_background() {
    // An angular gradient as Figma exports it, and Google's G draws its ring with: a conic-gradient in a box, clipped.
    let markup = markup(
        "<!DOCTYPE html><html><body><svg width=\"24\" height=\"24\" viewBox=\"0 0 24 24\"><defs><clipPath id=\"c\"><circle cx=\"12\" cy=\"12\" r=\"9\"/></clipPath></defs>\
         <g clip-path=\"url(#c)\"><foreignObject x=\"2\" y=\"4\" width=\"20\" height=\"10\" transform=\"rotate(5)\">\
         <div xmlns=\"http://www.w3.org/1999/xhtml\" style=\"background:conic-gradient(from 90deg, #ff0000 -12deg, #00ff00 120deg, #0000ff 372deg);height:100%;width:100%;opacity:.5\"></div>\
         </foreignObject></g></svg></body></html>",
    );
    assert!(!markup.contains("foreignObject"), "{markup}");
    assert!(markup.contains("<g transform=\"rotate(5)\"><g opacity=\"0.5\"><linearGradient data-lily-conic=\"90\" x1=\"12\" y1=\"9\""), "{markup}");
    assert!(markup.contains("<rect x=\"2\" y=\"4\" width=\"20\" height=\"10\" fill=\"url(#lily-held-"), "{markup}");
    assert!(markup.contains("offset=\"-0.0333"), "its first stop is before its start: {markup}");
}

#[test]
fn a_foreign_object_holding_words_is_still_left_out() {
    let markup = markup(
        "<!DOCTYPE html><html><body><svg width=\"24\" height=\"24\"><foreignObject width=\"24\" height=\"24\">\
         <div style=\"background:red;height:100%\">words</div></foreignObject></svg></body></html>",
    );
    assert!(!markup.contains("words") && !markup.contains("lily-held") && !markup.contains("<rect"), "{markup}");
}

/// An svg's own opacity fades its box as a whole: its picture does not fade it again (example.com's icon, at .55, was
/// drawn at .30). Its `opacity` attribute alone stays the picture's, and a rule of the page's wins over it.
#[test]
fn an_svg_s_own_opacity_is_not_written_in_its_picture() {
    let shape = "<path d=\"M0 0h20\" style=\"opacity:.7\"/>";
    for (css, attribute, inside) in [
        ("svg { opacity: .55 }", "", None),
        ("", "style=\"opacity:.55\"", None),
        ("", "opacity=\".25\"", Some(" opacity=\".25\"")),
        ("svg { opacity: .55 }", "opacity=\".25\"", Some("opacity:1\"")),
    ] {
        let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body><svg {attribute} width=\"40\" height=\"20\">{shape}</svg></body></html>");
        let markup = markup(&html);
        let root = markup.split_once('>').expect("its root").0;
        match inside {
            Some(text) => assert!(root.contains(text), "{markup}"),
            None => assert!(!root.contains("opacity"), "{markup}"),
        }
        assert!(markup.contains("opacity:.7"), "{markup}");
        let page = compile(&html, CompileOptions { best_effort: true, ..CompileOptions::default() });
        let svg = page.tree.nodes.iter().find(|n| n.tag.as_deref() == Some("svg")).expect("the svg");
        let faded = css.contains("opacity") || attribute.starts_with("style");
        assert_eq!(svg.group_opacity, faded.then_some(0.55), "{html}");
    }
}

/// The paints of a page that has both colour schemes: `light-dark()` in a rule and in an attribute (MDN's logo), and a
/// custom property that is not there, which leaves the paint as if it were not written.
#[test]
fn a_light_dark_paint_and_a_missing_custom_property() {
    let page = |scheme: &str| {
        markup(&format!(
            "<!DOCTYPE html><html><head><style>:root {{ color-scheme: {scheme}; --b: light-dark(#112233, #445566) }} .l {{ fill: light-dark(#0a0b0c, var(--b)) }}</style></head>\
             <body><svg width=\"40\" height=\"20\"><path class=\"l\" d=\"M0 0\"/><path fill=\"light-dark(#010203, #040506)\" stroke=\"var(--none)\" d=\"M1 1\"/></svg></body></html>"
        ))
    };
    let light = page("light");
    assert!(light.contains("fill:#0a0b0c") && light.contains("fill=\"#010203\""), "{light}");
    let dark = page("dark");
    assert!(dark.contains("fill:#445566") && dark.contains("fill=\"#040506\""), "{dark}");
    assert!(!dark.contains("light-dark") && !dark.contains("var(") && !dark.contains("stroke"), "{dark}");
}

/// animejs.com's dials: each circle says its own pitch, which the page's rule reads. It stayed unread in the markup, so the
/// dashes were dropped and a whole ring drawn.
#[test]
fn an_element_of_the_svg_has_its_own_custom_properties() {
    let rule = "circle { stroke-dasharray: calc(1.5px / var(--scale, 2)) calc(var(--pitch) - 1.5px / var(--scale, 2)) }";
    // In its style; the others keep the svg's.
    let m = markup(&format!("<!DOCTYPE html><style>svg {{ --pitch: 9.75px }} {rule}</style><svg width=9 height=9><circle style=\"--pitch:19.635px\"/><circle/></svg>"));
    assert!(m.contains("stroke-dasharray:0.75px 18.885px") && m.contains("stroke-dasharray:0.75px 9px"), "{m}");
    // From a rule, and inherited through a group; what reads it is in an attribute, a style, or of the element's own geometry.
    let m = markup("<!DOCTYPE html><style>.g { --w: 3px; --c: rgb(1, 2, 3) } rect { x: var(--w) }</style><svg width=9 height=9 style='--w: 1px'><g class=g><g><path stroke-width='var(--w)' style='fill: var(--c); stroke-dashoffset: calc(var(--w) * 2)'/><rect/></g></g><path stroke-width='var(--w)'/></svg>");
    assert!(m.contains("stroke-width=\"3px\"") && m.contains("stroke-width=\"1px\""), "{m}");
    assert!(m.contains("fill: rgb(1, 2, 3)") && m.contains("stroke-dashoffset: 6px") && m.contains("x:3px"), "{m}");
    // One of its own over its parent's, and taken away again.
    let m = markup("<!DOCTYPE html><svg width=9 height=9><g style='--w: 3px'><path style='--w: initial' stroke-width='var(--w, 7px)'/><path style='--w: inherit' stroke-width='var(--w, 7px)'/></g></svg>");
    assert!(m.contains("stroke-width=\"7px\"") && m.contains("stroke-width=\"3px\""), "{m}");
    // A registered one that does not inherit is its initial value again below.
    let m = markup("<!DOCTYPE html><style>@property --w { syntax: '<length>'; inherits: false; initial-value: 2px }</style><svg width=9 height=9><g style='--w: 5px' stroke-width='var(--w)'><path stroke-width='var(--w)'/></g></svg>");
    assert!(m.contains("stroke-width=\"5px\"") && m.contains("stroke-width=\"2px\""), "{m}");
}

/// Its keyframes and what they go back to read them too.
#[test]
fn an_animation_in_the_svg_reads_its_elements_custom_properties() {
    let m = markup("<!DOCTYPE html><style>@keyframes d { to { stroke-dashoffset: var(--to) } } path { animation: d 1s }</style><svg width=9 height=9><g style='--from: 4px' stroke-dashoffset='var(--from)'><path style='--to: 8px'/></g></svg>");
    let m = m.replace("&quot;", "\"");
    assert!(m.contains("[[\"stroke-dashoffset\",\"8px\"]]") && m.contains("\"b\":[[\"stroke-dashoffset\",\"4px\"]]"), "{m}");
}
