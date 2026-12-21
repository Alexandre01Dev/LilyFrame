//! <picture>: an inline box around its img, which shows the first source whose media holds and whose type is decoded
//! (the C# host's PictureTests, c3bb5009).
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use std::rc::Rc;

fn node(page: &CompiledPage, id: &str) -> usize {
    page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn page(html: &str) -> CompiledPage {
    compile(
        html,
        CompileOptions {
            best_effort: true,
            viewport_width: 1000.0,
            resolve_image: Some(Rc::new(|src: &str| Some(format!("C:/site/{src}")))),
            ..CompileOptions::default()
        },
    )
}

fn address(page: &CompiledPage, id: &str) -> Option<String> {
    page.tree[node(page, id)].image.as_ref().map(|i| i.address.clone())
}

#[test]
fn the_img_shows_the_first_source_that_holds_and_the_picture_is_not_replaced() {
    let page = page(
        "<!DOCTYPE html><html><body>\n\
         <picture id=\"p1\"><source media=\"(min-width: 800px)\" srcset=\"wide.jpg\"><img id=\"i1\" src=\"narrow.jpg\"></picture>\n\
         <picture id=\"p2\"><source media=\"(min-width: 2000px)\" srcset=\"huge.jpg\"><source type=\"image/webp\" srcset=\"x.webp\"><img id=\"i2\" src=\"x.jpg\"></picture>\n\
         <img id=\"i3\" srcset=\"small.png 1x, big.png 2x\">\n\
         </body></html>",
    );
    assert_eq!(address(&page, "i1").as_deref(), Some("C:/site/wide.jpg"));
    // A media that does not hold and a WebP source passed over: the img's own src.
    assert_eq!(address(&page, "i2").as_deref(), Some("C:/site/x.jpg"));
    assert_eq!(address(&page, "i3").as_deref(), Some("C:/site/small.png"));
    // The picture is an inline box holding its img, not a replaced element of its own.
    let p1 = node(&page, "p1");
    assert!(page.tree[p1].image.is_none());
    assert!(page.tree.descendants_and_self(p1).into_iter().any(|n| page.tree[n].name.as_deref() == Some("i1")));
    assert!(!page.elements.iter().any(|e| e.unsupported.iter().any(|u| u == "<picture>")));
}

#[test]
fn a_srcset_gives_its_1x_candidate_else_its_first() {
    let page = page(
        "<!DOCTYPE html><html><body>\
         <img id=\"w\" srcset=\"a.png 480w, b.png 800w\">\
         <img id=\"plain\" srcset=\"  , c.png 2x, d.png\">\
         <img id=\"data\" srcset=\"data:image/png;base64,AAA,BBB 1x\">\
         <img id=\"blank\" src=\"  \" srcset=\"e.png\">\
         <picture><source srcset=\"f.avif?v=1\"><source srcset=\"g.png 2x, h.png 1x\"><img id=\"chosen\" src=\"i.png\"></picture>\
         <picture><img id=\"first\" src=\"j.png\"><source srcset=\"k.png\"></picture>\
         </body></html>",
    );
    // Width descriptors without sizes: 100vw, densities 0.48 and 0.8, both under 1: the larger (324aa4bc).
    assert_eq!(address(&page, "w").as_deref(), Some("C:/site/b.png"));
    assert_eq!(address(&page, "plain").as_deref(), Some("C:/site/d.png"));
    assert_eq!(address(&page, "data").as_deref(), Some("C:/site/data:image/png;base64,AAA,BBB"));
    assert_eq!(address(&page, "blank").as_deref(), Some("C:/site/e.png"));
    // An AVIF file passed over; the next source's 1x candidate.
    assert_eq!(address(&page, "chosen").as_deref(), Some("C:/site/h.png"));
    // Only the sources before the img count.
    assert_eq!(address(&page, "first").as_deref(), Some("C:/site/j.png"));
}

#[test]
fn width_descriptors_and_sizes_pick_as_chromium_and_scale_the_natural_size() {
    // (viewport, id, file, natural width, natural height): the C# host's PictureTests (324aa4bc).
    let cases: [(f64, &str, &str, f64, f64); 5] = [
        // 100vw at 1000: densities 0.6 and 1.9, Chromium takes the 1900w; its natural size at that density.
        (1000.0, "i1", "b-1900.jpg", 1000.0, 666.6667),
        // 600px below 900: densities 1 and 3.17, the 600w.
        (800.0, "i1", "a-600.jpg", 600.0, 400.0),
        // sizes 620px: 0.97 and 3.06, the 1900w (Chromium goes up when the lower density is under 1).
        (1000.0, "i2", "b-1900.jpg", 620.0, 413.3333),
        // sizes 92px: 2.17 and 6.52, the 200w (the scale is under their geometric mean).
        (1000.0, "i3", "d-200.jpg", 92.0, 61.3333),
        // A src beside an x set without 1x is its 1x candidate.
        (1000.0, "i4", "one.jpg", 600.0, 400.0),
    ];
    for (viewport, id, file, width, height) in cases {
        let page = compile(
            "<!DOCTYPE html><html><body>\n\
             <picture><source srcset=\"a-600.jpg 600w, b-1900.jpg 1900w\" sizes=\"(min-width: 900px) 100vw, 600px\"><img id=\"i1\" src=\"x.jpg\"></picture>\n\
             <img id=\"i2\" src=\"a-600.jpg\" srcset=\"a-600.jpg 600w, b-1900.jpg 1900w\" sizes=\"620px\">\n\
             <img id=\"i3\" srcset=\"d-200.jpg 200w, a-600.jpg 600w\" sizes=\"92px\">\n\
             <img id=\"i4\" src=\"one.jpg\" srcset=\"two.jpg 2x\">\n\
             </body></html>",
            CompileOptions {
                best_effort: true,
                viewport_width: viewport,
                resolve_image: Some(Rc::new(|src: &str| Some(format!("C:/site/{src}")))),
                image_size: Some(Rc::new(|src: &str| {
                    Some(if src.contains("1900") {
                        (1900.0, 1266.6667)
                    } else if src.contains("200") {
                        (200.0, 133.3333)
                    } else {
                        (600.0, 400.0)
                    })
                })),
                ..CompileOptions::default()
            },
        );
        let n = node(&page, id);
        assert_eq!(page.tree[n].image.as_ref().map(|i| i.address.clone()), Some(format!("C:/site/{file}")), "{id} at {viewport}");
        let (w, h) = page.tree[n].natural.as_deref().copied().expect("a natural size");
        assert!((w - width).abs() < 1e-3 && (h - height).abs() < 1e-3, "{id} at {viewport}: {w} x {h}");
    }
}

#[test]
fn a_resize_chooses_again_and_the_natural_size_follows() {
    // Compiled at 1000 (100vw: the 1900w at 1.9), resized under the sizes breakpoint (600px: the 600w), and back (the C#
    // host's 84973f1a).
    let mut page = compile(
        "<!DOCTYPE html><html><body>\n\
         <picture><source srcset=\"a-600.jpg 600w, b-1900.jpg 1900w\" sizes=\"(min-width: 900px) 100vw, 600px\"><img id=\"i1\" src=\"x.jpg\"></picture>\n\
         </body></html>",
        CompileOptions {
            best_effort: true,
            viewport_width: 1000.0,
            viewport_height: 600.0,
            resolve_image: Some(Rc::new(|src: &str| Some(format!("C:/site/{src}")))),
            image_size: Some(Rc::new(|src: &str| Some(if src.contains("1900") { (1900.0, 1266.6667) } else { (600.0, 400.0) }))),
            ..CompileOptions::default()
        },
    );
    let choice = |page: &CompiledPage| {
        let n = node(page, "i1");
        let address = page.tree[n].image.as_ref().map(|i| i.address.clone()).unwrap_or_default();
        let (w, h) = page.tree[n].natural.as_deref().copied().unwrap_or((0.0, 0.0));
        (address, (w * 1000.0).round() / 1000.0, (h * 1000.0).round() / 1000.0)
    };
    assert_eq!(choice(&page), ("C:/site/b-1900.jpg".to_string(), 1000.0, 666.667));
    page.resize(800.0, 600.0);
    assert_eq!(choice(&page), ("C:/site/a-600.jpg".to_string(), 600.0, 400.0));
    page.resize(1000.0, 600.0);
    assert_eq!(choice(&page), ("C:/site/b-1900.jpg".to_string(), 1000.0, 666.667));
}

/// The source a picture takes sizes its img with its width and height attributes (HTML §4.8.4.3.5): what the CSS leaves
/// auto takes their ratio before the file is there, and the img's own are not looked at then; a source with neither
/// leaves the img its own.
#[test]
fn the_chosen_sources_width_and_height_size_the_img() {
    let page = page(
        "<!DOCTYPE html><html><body>\
         <picture><source srcset=\"a.png\" width=\"600\" height=\"150\"><img id=\"both\" src=\"b.png\" width=\"10\" height=\"10\"></picture>\
         <picture><source srcset=\"a.png\" width=\"600\"><img id=\"one\" src=\"b.png\" width=\"10\" height=\"20\"></picture>\
         <picture><source srcset=\"a.png\"><img id=\"own\" src=\"b.png\" width=\"30\" height=\"20\"></picture>\
         <picture><source media=\"(min-width: 2000px)\" srcset=\"a.png\" width=\"600\" height=\"150\"><img id=\"past\" src=\"b.png\" width=\"40\" height=\"20\"></picture>\
         <picture><source srcset=\"a.png\" width=\"600\" height=\"150\"><img id=\"fluid\" src=\"b.png\" style=\"width: 200px; height: auto\"></picture>\
         </body></html>",
    );
    let size = |id: &str| {
        let style = &page.tree[node(&page, id)].style;
        (style.width.resolve(0.0), style.height.resolve(0.0))
    };
    assert_eq!(size("both"), (Some(600.0), Some(150.0)));
    assert_eq!(size("one").0, Some(600.0));
    assert_ne!(size("one").1, Some(20.0));
    assert_eq!(size("own"), (Some(30.0), Some(20.0)));
    assert_eq!(size("past"), (Some(40.0), Some(20.0)));
    let fluid = &page.tree[node(&page, "fluid")];
    assert_eq!((fluid.style.width.resolve(0.0), fluid.style.aspect_ratio), (Some(200.0), -4.0));
}

/// An AVIF's size is read from its boxes, as the other formats' from their headers: the page is laid out with it.
#[test]
fn an_avif_has_its_natural_size() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../lilyframe-host/tests/images/halves.avif");
    assert_eq!(lilyframe_compiler::site::image_size(file), Some((64.0, 32.0)));
}

/// `background-position-x` and `-y` set one axis of each layer, in the order they are declared with the shorthand.
#[test]
fn a_backgrounds_position_is_set_an_axis_at_a_time() {
    let page = page(
        "<!DOCTYPE html><style>div{width:10px;height:10px;background-image:linear-gradient(red,blue)}\
         #y{background-position-x:left;background-position-y:center}\
         #after{background-position:3px 4px;background-position-y:bottom}\
         #before{background-position-x:9px;background-position:1px 2px}\
         #two{background-image:linear-gradient(red,blue),linear-gradient(red,lime);background-position-x:1px,2px}\
         #from{background-position:5px 6px} #in{background-position-x:inherit}</style>\
         <div id=y></div><div id=after></div><div id=before></div><div id=two></div><div id=from><div id=in></div></div>",
    );
    let at = |id: &str| {
        page.tree[node(&page, id)].background.as_deref().map(|i| i.position.clone()).unwrap_or_default()
    };
    assert_eq!(at("y"), "left center");
    assert_eq!(at("after"), "3px bottom");
    assert_eq!(at("before"), "1px 2px");
    assert_eq!(at("in"), "5px 0%");
    let two = page.tree[node(&page, "two")].background.as_deref().unwrap();
    assert_eq!((two.position.as_str(), two.under.as_ref().unwrap().position.as_str()), ("1px 0%", "2px 0%"));
}
