//! The natural size of replaced elements (CSS 2 §10.3.2, CSS Images 3 §5.1): an image's, the part of it `object-view-box`
//! shows, an embed's and an object's, a video's before it has one.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiDisplay, UiLength};
use std::rc::Rc;

/// A page of files anywhere but on the network; those named `photo` are images of 200 by 100.
fn page(body: &str) -> CompiledPage {
    compile(
        &format!("<!DOCTYPE html><html><body>{body}</body></html>"),
        CompileOptions {
            viewport_width: 1000.0,
            viewport_height: 800.0,
            best_effort: true,
            resolve_image: Some(Rc::new(|src: &str| (!src.starts_with("http")).then(|| format!("/site/{src}")))),
            image_size: Some(Rc::new(|src: &str| src.starts_with("photo").then_some((200.0, 100.0)))),
            ..CompileOptions::default()
        },
    )
}

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// The natural size of the only box of `body`, and its ratio (below zero: of its content box).
fn natural(body: &str) -> (Option<(f64, f64)>, f64) {
    let p = page(body);
    let n = node(&p, "a");
    (n.natural.as_deref().copied(), n.style.aspect_ratio)
}

/// Whether `@supports` answers yes for an `object-view-box` of this value.
fn supports(view: &str) -> bool {
    let p = page(&format!("<style>@supports (object-view-box: {view}) {{ #a {{ width: 7px }} }}</style><div id=\"a\"></div>"));
    node(&p, "a").style.width == UiLength::Points(7.0)
}

#[test]
fn an_image_is_as_large_as_the_part_of_it_that_is_shown() {
    assert_eq!(natural(r#"<img id="a" src="photo.png">"#), (Some((200.0, 100.0)), -2.0));
    for (view, width, height) in [
        ("inset(0 50% 0 0)", 100.0, 100.0),
        ("inset(10px 20px 30px 40px)", 140.0, 60.0),
        ("xywh(10px 20px 50px 25px)", 50.0, 25.0),
        ("rect(0 80px 40px 0)", 80.0, 40.0),
        // An empty part, or none, is all of it.
        ("inset(50%)", 200.0, 100.0),
        ("none", 200.0, 100.0),
    ] {
        let body = format!(r#"<img id="a" src="photo.png" style="object-view-box: {view}">"#);
        assert_eq!(natural(&body), (Some((width, height)), -(width / height)), "{view}");
        assert!(supports(view), "{view}");
    }
    assert!(!supports("circle(10px)"));
}

#[test]
fn size_containment_leaves_an_image_no_ratio() {
    assert_eq!(natural(r#"<img id="a" src="photo.png" style="contain: size">"#).1, 0.0);
    // The ratio its attributes give it is the style's, not its file's (HTML §15.4.3).
    assert_eq!(natural(r#"<img id="a" src="photo.png" width="60" height="20" style="contain: size">"#).1, -3.0);
    assert_eq!(natural(r#"<canvas id="a" width="20" height="40" style="contain: size"></canvas>"#).1, -0.5);
    assert_eq!(natural(r#"<img id="a" src="photo.png" width="60%" height="20" style="contain: size">"#).1, 0.0);
    assert_eq!(natural(r#"<img id="a" src="photo.png" width="60" height="20" style="contain: size; aspect-ratio: 5">"#).1, 5.0);
    for given in ["auto", "initial"] {
        let body = format!(r#"<canvas id="a" width="20" height="40" style="contain: size; aspect-ratio: {given}"></canvas>"#);
        assert_eq!(natural(&body).1, 0.0, "{given}");
    }
}

#[test]
fn an_image_is_not_turned_by_its_orientation_where_the_page_says_so() {
    // A PNG of an orientation of 6, which `image_size` tells as it shows: 50 by 100.
    let turned = "data:image/png;base64,iVBORw0KGgoAAAAaZVhJZk1NACoAAAAIAAEBEgADAAAAAQAGAAAAAAAAAAAAAA==";
    let of = |style: &str, tag: &str| {
        let p = compile(
            &format!("<!DOCTYPE html><html><body style=\"{style}\">{tag}</body></html>"),
            CompileOptions {
                best_effort: true,
                site: Some(("/site".into(), "/site".into())),
                resolve_image: Some(Rc::new(|src: &str| Some(src.to_string()))),
                image_size: Some(Rc::new(|_: &str| Some((50.0, 100.0)))),
                ..CompileOptions::default()
            },
        );
        let n = node(&p, "a");
        (n.natural.as_deref().copied().unwrap(), n.image.as_deref().unwrap().address.ends_with(lilyframe_compiler::site::AS_IN_FILE))
    };
    let image = format!("<img id=\"a\" src=\"{turned}\">");
    let shown = format!("<div id=\"a\" style=\"content: url({turned})\"></div>");
    for tag in [&image, &shown] {
        assert_eq!(of("", tag), ((50.0, 100.0), false), "{tag}");
        assert_eq!(of("image-orientation: none", tag), ((100.0, 50.0), true), "{tag}: its pixels as in its file too");
        assert_eq!(of("image-orientation: from-image", tag), ((50.0, 100.0), false), "{tag}");
    }
}

#[test]
fn an_svg_document_s_own_ratio_is_before_the_page_s_auto_one() {
    let view = "<svg id=\"a\" viewBox=\"0 0 10 20\" style=\"width: 100px; aspect-ratio: RATIO\"><path d=\"M0 0h1\"/></svg>";
    assert_eq!(natural(&view.replace("RATIO", "auto 5/1")).1, -0.5);
    assert_eq!(natural(&view.replace("RATIO", "5/1")).1, 5.0);
}

/// Its other side is the default object size's, not its ratio's: it has none.
#[test]
fn an_svg_image_may_say_one_side_alone() {
    for (sides, expected, ratio) in [("width='100'", (100.0, 150.0), 0.0), ("height='100'", (300.0, 100.0), 0.0), ("", (300.0, 150.0), 0.0), ("width='100' height='50'", (100.0, 50.0), -2.0), ("width='100' viewBox='0 0 4 1'", (100.0, 25.0), -4.0)] {
        let p = compile(
            &format!("<!DOCTYPE html><html><body><img id=\"a\" src=\"data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' {sides}/>\"></body></html>"),
            CompileOptions {
                best_effort: true,
                site: Some(("/site".into(), "/site".into())),
                resolve_image: Some(Rc::new(|src: &str| Some(src.to_string()))),
                image_size: Some(Rc::new(lilyframe_compiler::site::image_size)),
                ..CompileOptions::default()
            },
        );
        let n = node(&p, "a");
        assert_eq!((n.natural.as_deref().copied(), n.style.aspect_ratio), (Some(expected), ratio), "{sides}");
    }
}

/// The density an `image-set()` gives a picture is that of a file of pixels: an SVG has the size it says (Chromium 152, WPT
/// css-images `image-set-resolution-svg`).
#[test]
fn a_density_makes_no_svg_smaller() {
    let svg = "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'/>";
    for (address, expected) in [(svg, (40.0, 20.0)), ("photo.png", (100.0, 50.0))] {
        let p = compile(
            &format!("<!DOCTYPE html><style>#a {{ content: image-set(url(\"{address}\") 2x) }}</style><div id=\"a\"></div>"),
            CompileOptions {
                best_effort: true,
                site: Some(("/site".into(), "/site".into())),
                resolve_image: Some(Rc::new(|src: &str| Some(src.to_string()))),
                image_size: Some(Rc::new(|src: &str| if src == "photo.png" { Some((200.0, 100.0)) } else { lilyframe_compiler::site::image_size(src) })),
                ..CompileOptions::default()
            },
        );
        assert_eq!(node(&p, "a").natural.as_deref().copied(), Some(expected), "{address}");
    }
}

/// A view box alone gives a ratio and no size: the image is as wide as its container (Chromium 152: 500 by 250 in a
/// block 500 px wide, nothing in a float or an inline block), unless a side is given.
#[test]
fn an_svg_image_of_a_view_box_alone_fills_its_container() {
    for (style, width, natural) in [("", UiLength::Stretch, (0.0, 0.0)), ("height: 100px", UiLength::Auto, (300.0, 150.0)), ("width: 80px", UiLength::Points(80.0), (300.0, 150.0))] {
        let p = compile(
            &format!("<!DOCTYPE html><html><body><img id=\"a\" style=\"{style}\" src=\"data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 200 100'/>\"></body></html>"),
            CompileOptions {
                best_effort: true,
                site: Some(("/site".into(), "/site".into())),
                resolve_image: Some(Rc::new(|src: &str| Some(src.to_string()))),
                image_size: Some(Rc::new(lilyframe_compiler::site::image_size)),
                ..CompileOptions::default()
            },
        );
        let n = node(&p, "a");
        assert_eq!((n.style.width, n.natural.as_deref().copied(), n.style.aspect_ratio), (width, Some(natural), -2.0), "{style}");
    }
}

#[test]
fn an_embed_and_an_object_have_their_file_s_size_or_the_default_one() {
    for (body, expected) in [
        (r#"<embed id="a" src="photo.png">"#, (Some((200.0, 100.0)), -2.0)),
        (r#"<object id="a" data="photo.png"></object>"#, (Some((200.0, 100.0)), -2.0)),
        (r#"<embed id="a" src="page.html" type="text/html">"#, (Some((300.0, 150.0)), 0.0)),
        (r#"<object id="a"></object>"#, (Some((300.0, 150.0)), 0.0)),
    ] {
        assert_eq!(natural(body), expected, "{body}");
    }
    // One that names nothing makes no box; an object without data shows what it holds.
    assert_eq!(node(&page(r#"<embed id="a">"#), "a").style.display, UiDisplay::None);
    let p = page(r#"<object id="a"><b id="b">b</b></object>"#);
    assert_eq!((node(&p, "a").natural.as_deref(), node(&p, "a").children.len()), (None, 1));
}

#[test]
fn a_video_without_a_file_has_the_default_size_or_its_attributes_ratio() {
    assert_eq!(natural(r#"<video id="a"></video>"#), (Some((300.0, 150.0)), 0.0));
    assert_eq!(natural(r#"<video id="a" width="80" height="20"></video>"#).1, -4.0);
    assert_eq!(natural(r#"<video id="a" poster="photo.png"></video>"#), (Some((200.0, 100.0)), -2.0));
}
