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
fn the_svgs_css_fill_takes_custom_properties_and_current_colour() {
    let markup = markup(
        "<!DOCTYPE html><html><head><style>:root { --ink: #123456; } svg { fill: var(--ink); color: #abcdef; }</style></head>\
         <body><svg width=\"20\" height=\"20\"><path d=\"M0 0h20v20z\" stroke=\"currentColor\"/></svg></body></html>",
    );
    assert!(markup.replace(' ', "").contains("fill:#123456"), "{markup}");
    assert!(markup.contains("stroke=\"#abcdef\""), "{markup}");
}
