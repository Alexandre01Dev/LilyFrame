//! An element's own transform or opacity changed by a script, given to its node without it being built again
//! (`compiler/light.rs`): what the page is then is what the same DOM compiled from nothing is, whatever the change; and
//! which changes are made so.

use lilyframe_compiler::compiler::{compile_dom, CompiledPage, DomChanges};
use lilyframe_compiler::html;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options, records};

const CSS: &str = "<style>
p:hover { color: red }
.eased { transition: transform 1s }
.turning { animation: turn 2s infinite }
@keyframes turn { to { transform: rotate(1turn) } }
.zoomed { zoom: 2 }
.deep { transform-style: preserve-3d; perspective: 300px }
.card { backface-visibility: hidden }
.content { transform-box: content-box; padding: 10px 30px }
.origin { transform-origin: 10px 90% }
.faint { filter: opacity(.5) }
.grid { display: grid }
</style>";

fn page_of(head: &str, body: &str) -> CompiledPage {
    compile_dom(html::parse_with(&format!("<!doctype html><html><head>{CSS}{head}</head><body>{body}</body></html>"), false, true), options())
}

/// The style of the element `name` changed: whether it was made without building it again. Compared with the same DOM
/// compiled from nothing.
fn restyled(page: &mut CompiledPage, name: &str, style: &str) -> bool {
    let e = id(&page.dom, name);
    let mut changes = DomChanges::default();
    changes.note_previous(e, "style", page.dom[e].attr("style"));
    page.dom[e].set_attr("style", style.to_string());
    changes.attributes.insert(e);
    let r = page.restructure(&changes).unwrap_or_else(|why| panic!("not in place ({why}): {style}"));
    assert_as_compiled(page, style);
    r.count == 0 && r.patched.len() == 1
}

fn assert_as_compiled(page: &CompiledPage, what: &str) {
    let (here, fresh) = (records(page), records(&compile_dom(page.dom.clone(), options())));
    assert_eq!(here.len(), fresh.len(), "as many nodes: {what}");
    for (i, (a, b)) in here.iter().zip(&fresh).enumerate() {
        assert!(a == b, "node {i} differs: {what}");
    }
}

/// (The body, the style before, the style after, whether it is made without building.)
fn check(head: &str, attributes: &str, before: &str, after: &str, light: bool) {
    let mut page = page_of(head, &format!("<div class=grid><b>a</b><p id=x {attributes} style=\"{before}\">text <i>in it</i></p></div>"));
    assert_eq!(restyled(&mut page, "x", after), light, "{attributes}: {before} -> {after}");
}

#[test]
fn a_transform_or_an_opacity_that_moves_is_given_to_the_node() {
    for (before, after) in [
        ("transform: translateY(3px)", "transform: translateY(4.5px)"),
        ("transform: rotate(10deg) translateX(2px) scaleY(1.2)", "transform: rotate(12.5deg) translateX(-2px) scaleY(0.8)"),
        ("transform: translate(-50%, 10px)", "transform: translate(-25%, 12px)"),
        ("transform: translate3d(1px, 2px, 0) scale(.5)", "transform: translate3d(3px, 4px, 0) scale(.6)"),
        ("transform: translateX(1px)", "transform: matrix(1, .2, 0, 1, 5, 6)"),
        ("transform: scale(2)", "transform: translateX(0px)"),
        // (In depth: cards that turn, windows that float.)
        ("transform: rotateY(10deg)", "transform: rotateY(20deg)"),
        ("transform: scale(2)", "transform: rotateX(20deg)"),
        ("transform: perspective(900px) rotate3d(1, 1, 0, 30deg)", "transform: perspective(900px) rotate3d(1, 1, 0, 45deg) translateZ(20px)"),
        ("transform: rotateX(20deg)", "transform: rotateX(0deg)"),
        ("transform: matrix3d(1,0,0,0, 0,1,0,0, 0,0,1,-.001, 5,6,7,1)", "transform: matrix3d(.9,0,.1,0, 0,1,0,0, -.1,0,.9,-.001, 8,9,-7,1)"),
        ("opacity: 0.5", "opacity: .25"),
        ("opacity: 0.5", "opacity: 0"),
        ("opacity: 50%", "opacity: 0.75"),
        ("color: blue; transform: scale(2); opacity: .5; width: 30px", "color: blue; transform: scale(3); opacity: .6; width: 30px"),
    ] {
        check("", "", before, after, true);
    }
    check("", "class=origin", "transform: rotate(3deg)", "transform: rotate(4deg)", true);
    check("", "class=content", "transform: rotate(3deg)", "transform: rotate(4deg)", true);
    // (One that holds others in depth, that sees them from near, or whose back is not drawn: its style says so, still.)
    check("", "class=deep", "transform: rotateY(10deg)", "transform: rotateY(100deg)", true);
    check("", "class=card", "transform: rotateY(10deg)", "transform: rotateY(100deg)", true);
    check("", "class=card", "transform: translateX(3px); opacity: .5", "transform: translateX(4px); opacity: .6", true);
}

#[test]
fn a_change_that_may_be_more_is_built_again() {
    for (before, after) in [
        // (A stacking context, a containing block, a layer made or taken out.)
        ("transform: none", "transform: scale(2)"),
        ("transform: scale(2)", "transform: none"),
        ("opacity: 1", "opacity: .5"),
        ("opacity: .5", "opacity: 1"),
        // (Read with the element's font, a variable, or not at all.)
        ("transform: translateX(1px)", "transform: translateX(1em)"),
        ("--a: 3px; transform: translateX(1px)", "--a: 3px; transform: translateX(var(--a))"),
        ("transform: scale(2)", "transform: scale(oops)"),
        ("opacity: .5", "opacity: inherit"),
        // (Another property, another order, said twice, important.)
        ("transform: scale(2); width: 30px", "transform: scale(3); width: 40px"),
        ("transform: scale(2)", "transform: scale(3); width: 40px"),
        ("transform: scale(2); transform: scale(3)", "transform: scale(4); transform: scale(3)"),
        ("transform: scale(2) !important", "transform: scale(3) !important"),
        ("translate: 3px", "translate: 4px"),
        // (A transition or an animation that comes with the change: it starts from the value before.)
        ("transform: scale(2)", "transition: transform 1s; transform: scale(3)"),
        ("transition: none; transform: scale(2)", "transition: transform 1s; transform: scale(3)"),
        ("transition: transform 1s; transform: scale(2)", "transition: none; transform: scale(3)"),
        ("animation: none; opacity: .5", "animation: turn 1s; opacity: .6"),
    ] {
        check("", "", before, after, false);
    }
    for attributes in ["class=eased", "class=turning", "class=faint"] {
        check("", attributes, "transform: scale(2); opacity: .5", "transform: scale(3); opacity: .6", false);
    }
    // (Lengths in the element's zoom, or shares of another box.)
    check("", "class=zoomed", "transform: translateX(2px)", "transform: translateX(3px)", false);
    check("", "class=content", "transform: translateX(20%)", "transform: translateX(30%)", false);
    check("", "class=content", "transform: scale(2)", "transform: translateX(30%)", false);
    // (A rule above the element's own style, or that looks at it.)
    check("<style>#x { transform: scale(2) !important }</style>", "", "transform: scale(2)", "transform: scale(3)", false);
    check("<style>[style*='3'] { color: green }</style>", "", "transform: scale(2)", "transform: scale(3)", false);
    check("<style>div:has([style*='3']) { color: green }</style>", "", "transform: scale(2)", "transform: scale(3)", false);
    check("<style>@scope ([style*='3']) { i { color: green } }</style>", "", "transform: scale(2)", "transform: scale(3)", false);
}

/// Changes one after the other, of several elements at once and with others that build what is around them again.
#[test]
fn a_page_moved_frame_after_frame_stays_what_it_would_be_compiled_so() {
    let mut page = page_of(
        "",
        "<div id=a style='opacity: .5'><p id=b style='transform: scale(2)'>one <i id=c style='display: inline-block; transform: rotate(5deg)'>two</i></p></div>
         <ul id=d class=deep><li id=e style='transform: translateX(5px); opacity: .9'>three</li><li id=f>four</li></ul>",
    );
    let mut seed = 5_u32;
    let mut next = |most: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 9) % most
    };
    let mut made = 0;
    for turn in 0..150 {
        let mut changes = DomChanges::default();
        for name in ["a", "b", "c", "e", "f"] {
            if next(3) == 0 {
                continue;
            }
            let e = id(&page.dom, name);
            let transform = match next(9) {
                0 => "none".to_string(),
                1 => format!("translate({}%, 1em)", next(50)),
                2 => format!("rotateY({}deg)", next(90)),
                _ => format!("translateX({}px) rotate({}deg)", next(90), next(360)),
            };
            let display = if name == "c" { "display: inline-block; " } else { "" };
            let opacity = f64::from(next(11)) / 10.0;
            changes.note_previous(e, "style", page.dom[e].attr("style"));
            page.dom[e].set_attr("style", format!("{display}transform: {transform}; opacity: {opacity}"));
            changes.attributes.insert(e);
        }
        if next(6) == 0 {
            let e = id(&page.dom, "a");
            changes.note_previous(e, "class", page.dom[e].attr("class"));
            page.dom[e].set_attr("class", if turn % 2 == 0 { "origin" } else { "content" }.to_string());
            changes.attributes.insert(e);
        }
        if changes.attributes.is_empty() {
            continue;
        }
        let r = page.restructure(&changes).expect("in place");
        made += usize::from(r.count == 0);
        assert_as_compiled(&page, &format!("turn {turn}"));
    }
    assert!(made > 5, "some made without building: {made}");
}

/// The page's own background, a gradient a script moves, taken by the canvas: its images changed in place, for the body's
/// and for the html element's.
#[test]
fn a_gradient_of_the_page_moves_in_place() {
    for (selector, name) in [("body", "body"), ("html", "html")] {
        let style = |at: u32| format!("--at: {at}%; background-image: linear-gradient(red var(--at), blue)");
        let text = format!("<!doctype html><html id=html><head>{CSS}<style>{selector} {{ background-color: #123 }}</style></head><body id=body><p>x</p></body></html>");
        let mut page = compile_dom(html::parse_with(&text, false, true), options());
        for at in [10, 20, 35] {
            let e = id(&page.dom, name);
            let mut changes = DomChanges::default();
            changes.note_previous(e, "style", page.dom[e].attr("style"));
            page.dom[e].set_attr("style", style(at));
            changes.attributes.insert(e);
            match page.restructure(&changes) {
                Ok(_) => assert_as_compiled(&page, &format!("{selector} at {at}%")),
                // (The first image a page takes is the whole page's.)
                Err(_) if at == 10 => page = compile_dom(page.dom.clone(), options()),
                Err(why) => panic!("{selector} at {at}%: {why}"),
            }
        }
    }
}

/// `options`, of a site whose pictures are 100 by 50 (`a…`), 80 by 50 (`b…`), vectors of a ratio alone (`v…`), or not there.
fn with_pictures() -> lilyframe_compiler::compiler::CompileOptions {
    let size = |source: &str| match source.as_bytes().first() {
        Some(b'a') => Some((100.0, 50.0)),
        Some(b'b') => Some((80.0, 50.0)),
        Some(b'v') => Some((300.0, 150.0)),
        _ => None,
    };
    lilyframe_compiler::compiler::CompileOptions {
        resolve_image: Some(std::rc::Rc::new(move |source: &str| size(source).map(|_| format!("/site/{source}")))),
        image_size: Some(std::rc::Rc::new(size)),
        ..options()
    }
}

/// An img given another `src` (and another style with it, when there is one): whether it was made without building it again.
fn shows(head: &str, body: &str, source: &str, style: Option<&str>) -> bool {
    let html = format!("<!doctype html><html><head>{CSS}{head}</head><body><p>before {body} after</p></body></html>");
    let mut page = compile_dom(html::parse_with(&html, false, true), with_pictures());
    let e = id(&page.dom, "x");
    let mut changes = DomChanges::default();
    for (name, value) in [("src", Some(source)), ("style", style)] {
        let Some(value) = value else { continue };
        changes.note_previous(e, name, page.dom[e].attr(name));
        page.dom[e].set_attr(name, value.to_string());
    }
    changes.attributes.insert(e);
    let r = page.restructure(&changes).unwrap_or_else(|why| panic!("not in place ({why}): {body} -> {source}"));
    let (here, fresh) = (records(&page), records(&compile_dom(page.dom.clone(), with_pictures())));
    assert!(here == fresh, "as compiled so: {body} -> {source}");
    r.count == 0 && r.patched.len() == 1 && r.light.len() == 1
}

#[test]
fn a_picture_of_the_same_size_is_given_to_the_node() {
    for body in [
        "<img id=x src=a1.jpg>",
        "<img id=x src=' a1.jpg ' alt='a slide' width=40 class=origin>",
        "<img id=x src=a1.jpg style='width: 30px; object-fit: cover; object-view-box: inset(10%)'>",
        "<img id=x src=a1.jpg decoding=async style='position: absolute; opacity: .5'>",
    ] {
        assert!(shows("", body, "a2.jpg", None), "{body}");
    }
    // (With where it is put: a slideshow that slides, a sprite that walks.)
    assert!(shows("", "<img id=x src=a1.jpg style='transform: scale(2); opacity: .5'>", "a2.jpg", Some("transform: scale(3); opacity: .6")));
    // (Said again with what it is: its picture came.)
    assert!(shows("", "<img id=x src=a1.jpg>", "a1.jpg", None));
}

#[test]
fn a_picture_that_may_change_more_than_itself_is_built_again() {
    for (body, source) in [
        // (Of another size, none, or one that was none.)
        ("<img id=x src=a1.jpg>", "b1.jpg"),
        ("<img id=x src=a1.jpg alt=missing>", "gone.jpg"),
        ("<img id=x src=a1.jpg alt=missing>", ""),
        ("<img id=x src=gone.jpg alt=missing>", "a1.jpg"),
        // (One of several, or asked for its own way.)
        ("<img id=x src=a1.jpg srcset='a3.jpg 2x'>", "a2.jpg"),
        ("<picture><source srcset=a3.jpg media='(min-width: 1px)'><img id=x src=a1.jpg></picture>", "a2.jpg"),
        ("<img id=x src=a1.jpg crossorigin>", "a2.jpg"),
        ("<img id=x src=a1.jpg loading=lazy>", "a2.jpg"),
        // (Its content is another picture's.)
        ("<img id=x src=a1.jpg style='content: url(a3.jpg)'>", "a2.jpg"),
        ("<img id=x src=a1.jpg style='image-orientation: none'>", "a2.jpg"),
    ] {
        assert!(!shows("", body, source, None), "{body} -> {source}");
    }
    // (A rule that looks at its address; a style that changes more.)
    assert!(!shows("<style>[src*='2'] { border: 3px solid red }</style>", "<img id=x src=a1.jpg>", "a2.jpg", None));
    assert!(!shows("", "<img id=x src=a1.jpg style='width: 30px'>", "a2.jpg", Some("width: 40px")));
}

#[test]
fn a_slideshow_stays_what_it_would_be_compiled_so() {
    let html = format!("<!doctype html><html><head>{CSS}</head><body><div class=grid><img id=x src=a0.jpg><img id=y src=a0.jpg style='opacity: .1'></div></body></html>");
    let mut page = compile_dom(html::parse_with(&html, false, true), with_pictures());
    for n in 1..40 {
        let mut changes = DomChanges::default();
        // (One in seven is of another size: built, and the next given again from it.)
        for (name, source) in [("x", format!("{}{n}.jpg", if n % 7 == 0 { 'b' } else { 'a' })), ("y", format!("a{}.jpg", n / 3))] {
            let e = id(&page.dom, name);
            changes.note_previous(e, "src", page.dom[e].attr("src"));
            page.dom[e].set_attr("src", source);
            changes.attributes.insert(e);
        }
        page.restructure(&changes).unwrap_or_else(|why| panic!("not in place ({why}) at {n}"));
        assert!(records(&page) == records(&compile_dom(page.dom.clone(), with_pictures())), "as compiled so, at {n}");
    }
}
