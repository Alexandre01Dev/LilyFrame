//! An `image` in an inline svg: its picture's address is the page's own images' (its href, or its xlink:href, is relative
//! to the page, which the SVG engine does not know), and nothing is named for one the page does not reach. None was drawn.

use lilyframe_compiler::compiler::{compile, CompileOptions};

#[test]
fn an_svgs_images_name_the_pages_own_addresses() {
    let options = CompileOptions {
        best_effort: true,
        viewport_width: 400.0,
        viewport_height: 300.0,
        resolve_image: Some(std::rc::Rc::new(|url: &str| (!url.contains("missing")).then(|| if url.starts_with("data:") { url.to_string() } else { format!("/site/{url}") }))),
        ..CompileOptions::default()
    };
    let page = compile(
        "<!doctype html><svg width=40 height=40><image href='a&amp;b.png' width=10 height=10 opacity=.5 /><image xlink:href=' c.svg ' x=10 width=10 height=10></image><g><image href='data:image/png;base64,QUJD' y=10 width=10 height=10 /></g><image href=missing.png width=5 height=5 /></svg>",
        options,
    );
    let address = page.tree.nodes.iter().find_map(|n| n.image.as_deref().filter(|i| i.address.starts_with("data:image/svg+xml,"))).expect("the svg").address.clone();
    let bytes = lilyframe_compiler::site::read_image(&address).unwrap();
    let markup = String::from_utf8(bytes).unwrap();
    let images: Vec<&str> = markup.split("<image").skip(1).map(|m| &m[..m.find('>').unwrap()]).collect();
    assert_eq!(
        images,
        [
            " href=\"/site/a&amp;b.png\" width=\"10\" height=\"10\" opacity=\".5\"",
            " href=\"/site/c.svg\" x=\"10\" width=\"10\" height=\"10\"",
            " href=\"data:image/png;base64,QUJD\" y=\"10\" width=\"10\" height=\"10\"",
            " width=\"5\" height=\"5\"",
        ]
    );
}
