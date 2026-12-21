//! border-image on the node and in its bundle record (BORDER_IMAGE, 65), and the gradient syntaxes Chromium still reads
//! beside the standard one: npm's bar was drawn in its border's black, vuejs.org's gradient title in grey.

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::BorderImageLength::{Auto, Number, Percent, Px};
use lilyframe_compiler::node::{BorderImage, Node, BORDER_IMAGE_REPEAT, BORDER_IMAGE_ROUND, BORDER_IMAGE_STRETCH};
use lilyframe_compiler::record::{prop, record};
use std::collections::HashMap;

fn page(style: &str, body: &str) -> CompiledPage {
    let options = CompileOptions {
        best_effort: true,
        viewport_width: 400.0,
        viewport_height: 300.0,
        resolve_image: Some(std::rc::Rc::new(|url: &str| (!url.contains("missing")).then(|| url.to_string()))),
        ..CompileOptions::default()
    };
    compile(&format!("<!doctype html><style>{style}</style>{body}"), options)
}

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap()
}

fn border(style: &str) -> Option<BorderImage> {
    let page = page(&format!("#a {{ {style} }}"), "<div id=a>x</div>");
    node(&page, "a").border_image.as_deref().cloned()
}

fn background(value: &str) -> Option<String> {
    let page = page(&format!("#a {{ {value} }}"), "<div id=a>x</div>");
    node(&page, "a").background.as_deref().map(|b| b.address.strip_prefix("lily-gradient:").unwrap_or(&b.address).to_string())
}

#[test]
fn a_borders_picture_is_on_its_node_and_in_its_record() {
    // npm's bar.
    let html = page(
        "#a { border-width: 10px 0 0; border-top-style: solid; border-image: linear-gradient(139deg, #fb8817, #ff4b01, #c12127, #e02aff) 3; }",
        "<div id=a>x</div>",
    );
    let bar = node(&html, "a");
    let image = bar.border_image.as_deref().expect("a border-image");
    assert_eq!(image.image.address, "lily-gradient:linear-gradient(139deg, #fb8817ff, #ff4b01ff, #c12127ff, #e02affff)");
    assert_eq!((image.slice, image.fill, image.width, image.outset), ([Number(3.0); 4], false, [Number(1.0); 4], [Number(0.0); 4]));
    assert_eq!(image.repeat, [BORDER_IMAGE_STRETCH; 2]);

    let index: HashMap<usize, i32> = (0..html.tree.nodes.len()).map(|i| (i, i as i32)).collect();
    let bytes = record(&html.tree, html.tree.nodes.iter().position(|n| std::ptr::eq(n, bar)).unwrap(), &index);
    let mut at = 2;
    let mut found = None;
    while at < bytes.len() {
        let tag = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let len = u32::from_le_bytes(bytes[at + 2..at + 6].try_into().unwrap()) as usize;
        if tag == prop::BORDER_IMAGE {
            found = Some(&bytes[at + 6..at + 6 + len]);
        }
        at += 6 + len;
    }
    let body = found.expect("BORDER_IMAGE written");
    // Twelve lengths of five bytes, then fill and the two repeats; the first length a number, 3.
    let tail = &body[body.len() - 63..];
    assert_eq!((tail[0], &tail[1..5]), (1, &3f32.to_le_bytes()[..]));
    assert_eq!(tail[60..], [0, 0, 0]);
}

#[test]
fn a_transparent_border_shows_its_picture_and_a_missing_picture_its_border() {
    // A border the core paints, all but transparent.
    let transparent = page("#a { border: 6px solid transparent; border-image: linear-gradient(red, blue) 1; }", "<div id=a>x</div>");
    assert_eq!(node(&transparent, "a").style.border_rgba, 1);
    // Its own colours are still there, for a picture that does not load.
    let own = page("#a { border: 6px dashed #0a0; border-image: url(a.png) 10; }", "<div id=a>x</div>");
    assert!(node(&own, "a").border_image.is_some() && node(&own, "a").border_sides.is_some());
    assert_eq!(node(&own, "a").style.border_rgba, 0x00AA_00FF);
    let missing = page("#a { border: 6px solid #0a0; border-image: url(missing.png) 10; }", "<div id=a>x</div>");
    assert!(node(&missing, "a").border_image.is_none());
    assert_eq!(node(&missing, "a").style.border_rgba, 0x00AA_00FF);
    // The border shorthand resets it.
    assert_eq!(border("border-image: linear-gradient(red, blue) 1; border: 6px solid #0a0"), None);
}

#[test]
fn its_shorthand_and_its_longhands() {
    let image = border("border: 9px solid; border-image: url(A.png) 10 20% fill / auto 2em 3 / 4px round repeat; font-size: 10px").unwrap();
    assert_eq!(image.image.address, "A.png");
    assert_eq!(image.slice, [Number(10.0), Percent(20.0), Number(10.0), Percent(20.0)]);
    assert!(image.fill);
    assert_eq!(image.width, [Auto, Px(20.0), Number(3.0), Px(20.0)]);
    assert_eq!(image.outset, [Px(4.0); 4]);
    assert_eq!(image.repeat, [BORDER_IMAGE_ROUND, BORDER_IMAGE_REPEAT]);

    let image = border("border-bottom: 4px solid; border-image-slice: 1; border-image-source: linear-gradient(to right, red, blue)").unwrap();
    assert_eq!((image.slice, image.width), ([Number(1.0); 4], [Number(1.0); 4]));
    // Dropped: a slice in pixels, a width below zero, five values.
    for bad in ["border-image-slice: 3px", "border-image-width: -1", "border-image-outset: 10%", "border-image-slice: 1 2 3 4 5"] {
        let image = border(&format!("border: 4px solid; border-image: url(a.png) 7 / 2; {bad}")).unwrap();
        assert_eq!((image.slice, image.width, image.outset), ([Number(7.0); 4], [Number(2.0); 4], [Number(0.0); 4]), "{bad}");
    }
}

#[test]
fn prefixed_gradients_start_from_their_side_and_turn_the_other_way() {
    // vuejs.org's title.
    assert_eq!(
        background("background: -webkit-linear-gradient(315deg,#42d392 25%,#647eff)").as_deref(),
        Some("linear-gradient(135deg, #42d392ff 25%, #647effff)")
    );
    assert_eq!(background("background: -webkit-linear-gradient(left, red, blue)").as_deref(), Some("linear-gradient(to right, #ff0000ff, #0000ffff)"));
    assert_eq!(background("background: -webkit-linear-gradient(red, blue)").as_deref(), Some("linear-gradient(#ff0000ff, #0000ffff)"));
    assert_eq!(
        background("background: -webkit-radial-gradient(20% 30%, circle cover, red, blue)").as_deref(),
        Some("radial-gradient(circle farthest-corner at 20% 30%, #ff0000ff, #0000ffff)")
    );
    assert_eq!(
        background("background: -webkit-gradient(linear, left top, left bottom, from(red), color-stop(25%, lime), to(blue))").as_deref(),
        Some("linear-gradient(to bottom, #ff0000ff 0%, #00ff00ff 25%, #0000ffff 100%)")
    );
}

#[test]
fn another_browsers_gradient_leaves_the_declaration_before_it() {
    for bad in ["-moz-linear-gradient(top, red, blue)", "-o-linear-gradient(red, blue)", "-ms-radial-gradient(red, blue)"] {
        for property in ["background", "background-image"] {
            let kept = background(&format!("background: linear-gradient(lime, green); {property}: {bad}"));
            assert_eq!(kept.as_deref(), Some("linear-gradient(#00ff00ff, #008000ff)"), "{property}: {bad}");
        }
    }
}

#[test]
fn a_stop_may_write_its_position_first() {
    assert_eq!(background("background-image: linear-gradient(10% red, blue)").as_deref(), Some("linear-gradient(#ff0000ff 10%, #0000ffff)"));
}

#[test]
fn a_pseudo_elements_borders_keep_their_colours_and_its_picture() {
    let html = page(
        "#a::after { content: ''; border: 8px solid transparent; border-top-color: #c00 }
         #b::before { content: ''; display: block; border: 4px solid; border-image: linear-gradient(red, blue) 1 }",
        "<div id=a>x</div><div id=b>y</div>",
    );
    let sides = node(&html, "::after").border_sides.as_deref().expect("one colour a side");
    assert_eq!((sides.top.rgba, sides.right.rgba), (0xCC00_00FF, 0));
    assert!(node(&html, "::before").border_image.is_some());
    assert!(node(&html, "::before").border_sides.is_none());
}
