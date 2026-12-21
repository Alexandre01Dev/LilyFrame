//! A page on a screen of another density than 1 (`device::set_pixel_ratio`): its `resolution` queries, its images'
//! srcsets and its `image-set()`s, and all of them again when the window goes to another screen. (One test: the
//! device is the process's.)

use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile_dom};
use lilyframe_compiler::{device, html};
use std::rc::Rc;

const PAGE: &str = r#"<!doctype html><style>
    p { width: 10px }
    @media (min-resolution: 2dppx) { #a { width: 20px } }
    @media (-webkit-min-device-pixel-ratio: 1.5) { #b { width: 30px } }
    @media (resolution >= 192dpi) { #c { width: 40px } }
    @media (max-resolution: 1.5x) { #d { width: 50px } }
    #e { width: 60px; height: 20px; background-image: image-set("one.png" 1x, url(two.png) 2x, "three.png" 3x) }
    #f { width: 60px; height: 20px; background: -webkit-image-set(url('two.jxl') type("image/jxl") 2x, url("one.png") 1x) no-repeat red }
    </style><p id=a>a<p id=b>b<p id=c>c<p id=d>d<p id=e>e<p id=f>f
    <img id=g src="one.png" srcset="two.png 2x, three.png 3x"><img id=h src="one.png" srcset="one.png 400w, two.png 800w" sizes="400px">"#;

fn page() -> CompiledPage {
    let options = CompileOptions {
        viewport_width: 800.0,
        viewport_height: 600.0,
        states: true,
        keep_compilation: true,
        best_effort: true,
        resolve_image: Some(Rc::new(|url: &str| Some(url.to_string()))),
        image_size: Some(Rc::new(|url: &str| match url {
            "one.png" => Some((400.0, 100.0)),
            "two.png" => Some((800.0, 200.0)),
            "three.png" => Some((1200.0, 300.0)),
            _ => None,
        })),
        ..Default::default()
    };
    compile_dom(html::parse(PAGE, false), options)
}

/// Each element's width, then its picture's address and size.
fn shown(page: &CompiledPage) -> String {
    let node = |id: &str| page.tree.nodes.iter().rev().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("#{id}"));
    let widths: Vec<String> = ["a", "b", "c", "d"].iter().map(|id| format!("{}", node(id).style.width.value)).collect();
    let pictures: Vec<String> = ["e", "f", "g", "h"]
        .iter()
        .map(|id| node(id).background.as_ref().or(node(id).image.as_ref()).map_or("none".into(), |i| format!("{} {}", i.address, i.size)))
        .collect();
    format!("{} | {}", widths.join(" "), pictures.join(" | "))
}

#[test]
fn a_page_is_styled_for_its_screens_density() {
    let one = "10 10 10 50 | one.png auto | one.png auto | one.png 100% 100% | one.png 100% 100%";
    let two = "20 30 40 10 | two.png 400px 100px | one.png auto | two.png 100% 100% | two.png 100% 100%";
    assert_eq!(shown(&page()), one);
    device::set_pixel_ratio(2.0);
    let mut p = page();
    assert_eq!(shown(&p), two);
    assert_eq!(p.pixel_ratio_asked(), Some(2.0));
    // The window goes to another screen, and comes back.
    assert!(p.set_pixel_ratio(1.0).0 > 0);
    assert_eq!(shown(&p), one);
    assert!(p.set_pixel_ratio(2.0).0 > 0);
    assert_eq!(shown(&p), two);
    assert_eq!(p.set_pixel_ratio(2.0).0, 0);
    // A framebuffer over a rounded size, and what is no scale.
    device::set_pixel_ratio(2.0008);
    assert_eq!(device::get().pixel_ratio, 2.0);
    device::set_pixel_ratio(f64::NAN);
    device::set_pixel_ratio(0.0);
    assert_eq!(device::get().pixel_ratio, 2.0);
}
