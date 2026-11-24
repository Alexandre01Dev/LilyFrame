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
    assert_eq!(address(&page, "w").as_deref(), Some("C:/site/a.png"));
    assert_eq!(address(&page, "plain").as_deref(), Some("C:/site/d.png"));
    assert_eq!(address(&page, "data").as_deref(), Some("C:/site/data:image/png;base64,AAA,BBB"));
    assert_eq!(address(&page, "blank").as_deref(), Some("C:/site/e.png"));
    // An AVIF file passed over; the next source's 1x candidate.
    assert_eq!(address(&page, "chosen").as_deref(), Some("C:/site/h.png"));
    // Only the sources before the img count.
    assert_eq!(address(&page, "first").as_deref(), Some("C:/site/j.png"));
}
