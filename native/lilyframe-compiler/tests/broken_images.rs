//! An image with no file Edge shows (no src, an empty one, one this host does not reach) as Blink renders a broken image
//! (core/html/html_image_fallback_helper.cc, Edge 158 measured): with a width and a height (or a ratio and one of them)
//! and no alt, a replaced box of that size; otherwise an inline box, empty when it represents nothing, else the broken
//! image icon and its alt. A lazy one stays a waiting image. The C# host's BrokenImageTests.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::{UiDisplay, UiLength, UiLengthUnit, UiVerticalAlign};
use std::rc::Rc;

fn page(body: &str, doctype: bool) -> CompiledPage {
    let html = format!("{}<html><head><style>body {{ font: 16px Arial }}</style></head><body>{body}</body></html>", if doctype { "<!DOCTYPE html>" } else { "" });
    compile(
        &html,
        CompileOptions {
            viewport_width: 1000.0,
            viewport_height: 800.0,
            best_effort: true,
            // A site's files: anything but the network.
            resolve_image: Some(Rc::new(|src: &str| (!src.starts_with("http")).then(|| format!("C:/site/{src}")))),
            ..CompileOptions::default()
        },
    )
}

fn named(p: &CompiledPage, id: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// An image as compiled: its display, whether it is a replaced box (its natural size), its width and height, its children
/// (texts in quotes, else names).
fn image(p: &CompiledPage, id: &str) -> (UiDisplay, Option<(f64, f64)>, UiLength, UiLength, String) {
    let n = &p.tree[named(p, id)];
    let kids = n
        .children
        .iter()
        .map(|&c| p.tree[c].text.as_ref().map(|t| format!("{t:?}")).unwrap_or_else(|| p.tree[c].name.as_deref().unwrap_or_default().to_string()))
        .collect::<Vec<_>>()
        .join(" ");
    (n.style.display, n.natural.as_deref().copied(), n.style.width, n.style.height, kids)
}

#[test]
fn a_broken_image_with_both_sizes_and_no_alt_is_a_replaced_box_of_that_size() {
    for body in [r#"<img id="i" src="" width="250" height="115">"#, r#"<img id="i" width="250" height="115">"#, r#"<img id="i" src="" alt="" width="250" height="115">"#]
    {
        let p = page(body, true);
        let (display, natural, width, height, kids) = image(&p, "i");
        assert_eq!((display, natural, kids.as_str()), (UiDisplay::InlineBlock, Some((250.0, 115.0)), ""), "{body}");
        assert_eq!((width, height), (UiLength::Points(250.0), UiLength::Points(115.0)));
    }
    // height: auto and both attributes: their ratio and the width (Edge 250 by 115).
    let p = page(r#"<img id="i" src="" width="250" height="115" style="height: auto">"#, true);
    assert_eq!(image(&p, "i").1, Some((250.0, 115.0)));
}

/// An img without an address nor a text shows no picture and nothing generated; a broken one does (Chromium 152).
#[test]
fn an_img_nothing_was_asked_for_has_no_generated_text() {
    for (img, kids) in [("", ""), ("alt=''", ""), ("width=40 height=20", ""), ("width=40 height=20 src=''", "::before")] {
        let p = page(&format!("<style>img::before {{ content: 'x' }}</style><img id=i {img}>"), true);
        assert_eq!(image(&p, "i").4, kids, "{img}");
    }
}

/// On a line it stands on the bottom of its content box (Chromium 152, WPT css-inline `alignment-baseline-horizontal-003`),
/// where a picture that loads stands on that of its margin box; but not without an address, with an auto height, nor off the
/// baseline.
#[test]
fn a_broken_image_of_both_sizes_stands_on_its_content_box() {
    let stands = |css: &str| {
        let p = page(&format!(r#"<img id="i" src="" style="{css}">"#), true);
        let s = &p.tree[named(&p, "i")].style;
        (s.vertical_align, s.vertical_align_value)
    };
    let sized = "width: 50px; height: 50px; margin-bottom: 30px";
    assert_eq!(stands("width: 50px; height: 50px"), (UiVerticalAlign::Baseline, 0.0));
    assert_eq!(stands(sized), (UiVerticalAlign::Length, -30.0));
    assert_eq!(stands("width: 50px; height: 50px; margin-bottom: -30px"), (UiVerticalAlign::Length, 30.0));
    assert_eq!(stands(&format!("{sized}; padding: 3px; border: 5px solid")), (UiVerticalAlign::Length, -38.0));
    assert_eq!(stands(&format!("{sized}; vertical-align: top")), (UiVerticalAlign::Top, 0.0));
    assert_eq!(stands(&format!("{sized}; height: auto")).0, UiVerticalAlign::Baseline);
    assert_eq!(stands(&format!("{sized}; display: block")).0, UiVerticalAlign::Baseline);
    let p = page(&format!(r#"<img id="i" style="{sized}">"#), true);
    assert_eq!(p.tree[named(&p, "i")].style.vertical_align, UiVerticalAlign::Baseline);
}

#[test]
fn a_broken_image_with_one_size_represents_nothing_and_loses_it() {
    // Edge: 0 by 0, on a line of its own height (an empty atomic box).
    for body in [r#"<img id="i" src="" width="250">"#, r#"<img id="i" src="" height="115">"#, r#"<img id="i" src="">"#] {
        let p = page(body, true);
        let (display, natural, width, height, kids) = image(&p, "i");
        assert_eq!((display, natural, kids.as_str()), (UiDisplay::InlineBlock, None, ""), "{body}");
        assert_eq!((width.unit, height.unit), (UiLengthUnit::Auto, UiLengthUnit::Auto), "{body}");
    }
    // In quirks mode one size stands for both: a replaced box.
    let p = page(r#"<img id="i" src="" width="250">"#, false);
    assert!(image(&p, "i").4.is_empty());
    assert_eq!(image(&p, "i").1, None);
    assert_eq!(image(&p, "i").2, UiLength::Points(250.0));
}

#[test]
fn a_broken_image_with_an_alt_is_a_box_of_the_icon_and_the_text() {
    // Edge: 79.1 by 18, the icon's 16 px and "Some alt", whatever its width and height.
    for body in [
        r#"<img id="i" src="" alt="Some alt" width="250" height="115">"#,
        r#"<img id="i" src="" alt="Some alt">"#,
        r#"<img id="i" src="https://example.com/x.png" alt="Some   alt">"#,
        r#"<img id="i" title="Some alt">"#,
    ] {
        let p = page(body, true);
        let (display, natural, width, height, kids) = image(&p, "i");
        assert_eq!((display, natural, kids.as_str()), (UiDisplay::InlineBlock, None, r##"#broken-image-icon "Some alt""##), "{body}");
        assert_eq!((width.unit, height.unit), (UiLengthUnit::Auto, UiLengthUnit::Auto), "{body}");
    }
    // A src and no alt: the icon alone.
    let p = page(r#"<img id="i" src="https://example.com/x.png">"#, true);
    assert_eq!(image(&p, "i").4, "#broken-image-icon");
    // Not inline: its own size kept (Wikipedia's wordmark, display: block, 120 by 20 in Edge).
    let p = page(r#"<img id="i" src="" alt="Wikipedia" style="display: block; width: 7.5em; height: 1.25em">"#, true);
    let (display, natural, width, height, kids) = image(&p, "i");
    assert_eq!((display, natural, kids.as_str()), (UiDisplay::FlowRoot, None, r##"#broken-image-icon "Wikipedia""##));
    assert_eq!((width, height), (UiLength::Points(120.0), UiLength::Points(20.0)));
}

#[test]
fn a_missing_image_requests_an_icon_only_when_it_represents_content() {
    let p = page(
        r#"<img id="empty" alt=""><img id="hidden" style="display:none" alt="Hidden">
           <img id="icon" alt="Unavailable"><img id="decorative" src="https://example.com/a.png" alt="">"#,
        true,
    );
    for id in ["empty", "hidden", "decorative"] {
        assert!(p.tree[named(&p, id)].children.is_empty());
    }
    let icon = &p.tree[p.tree[named(&p, "icon")].children[0]];
    assert_eq!(icon.name.as_deref(), Some("#broken-image-icon"));
    assert_eq!((icon.style.width, icon.style.height), (UiLength::Points(16.0), UiLength::Points(16.0)));
    assert_ne!(icon.style.rgba & 0xff, 0, "the native renderer needs a paint command");
    // Hidden alternatives keep their line geometry, without painting or taking clicks.
    let p = page(r#"<img id="image" alt="Unavailable" style="visibility:hidden">"#, true);
    let icon = &p.tree[p.tree[named(&p, "image")].children[0]];
    assert_eq!(icon.style.width, UiLength::Points(16.0));
    assert_eq!(icon.style.rgba, 0);
    assert!(icon.no_pointer);
}

#[test]
fn only_a_broken_image_has_generated_content() {
    let css = "<style>body { counter-reset: n } img::before, canvas::before { content: 'x'; display: block; counter-increment: n } p::before { content: counter(n) }</style>";
    let body = r#"<img id="shown" src="x.png"><canvas id="canvas"></canvas><img id="late" src="" loading="lazy" width="9" height="9">
        <img id="sized" src="" width="20" height="10"><img id="broken" src="" alt="Text"><p id="count"></p>"#;
    let p = page(&format!("{css}{body}"), true);
    let kids = |id: &str| p.tree[named(&p, id)].children.len();
    assert_eq!(["shown", "canvas", "late", "sized", "broken"].map(kids), [0, 0, 0, 1, 3]);
    // The boxes that are not there count nothing.
    let count = p.tree.descendants_and_self(named(&p, "count")).into_iter().find_map(|n| p.tree[n].text.clone());
    assert_eq!(count.as_deref(), Some("2"));
}

#[test]
fn an_image_with_a_file_or_a_lazy_one_stays_an_image() {
    let p = page(r#"<img id="i" src="x.png" alt="Some alt" width="250" height="115">"#, true);
    assert_eq!(image(&p, "i").1, Some((250.0, 115.0)));
    assert!(image(&p, "i").4.is_empty());
    // A lazy one below the first screen is never broken in Edge: its attributes' size (big-wikipedia-ja-earth).
    let p = page(r#"<img id="i" src="" loading="lazy" alt="海" width="120" height="80">"#, true);
    assert_eq!(image(&p, "i").1, Some((120.0, 80.0)));
    assert!(image(&p, "i").4.is_empty());
}

#[test]
fn an_image_with_no_src_and_no_text_stays_a_replaced_box() {
    // Edge 159: nothing was asked for, so nothing failed; its sizes count, 0 for the one it has not.
    for body in [r#"<img id="i" style="height: 200px">"#, r#"<img id="i" alt="" style="height: 200px">"#] {
        let p = page(body, true);
        let (display, natural, _, height, kids) = image(&p, "i");
        assert_eq!((display, kids.as_str()), (UiDisplay::InlineBlock, ""), "{body}");
        assert_eq!((natural, height), (Some((0.0, 0.0)), UiLength::Points(200.0)), "{body}");
    }
}
