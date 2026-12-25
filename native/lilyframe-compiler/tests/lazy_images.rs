//! The lazy images of a page whose host tells which are near the window (`CompileOptions::lazy_images`): nothing is asked
//! for a far one, and once it is near the page is the one it would have been with its picture from the start. What is
//! asked for is what Chromium 152 asked a server for (headless, invented pages of the same images).

use std::cell::RefCell;
use std::rc::Rc;

use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, DOCUMENT};

#[path = "support/in_place.rs"]
#[allow(dead_code)]
mod in_place;
use in_place::{element, id, records};

/// The addresses a page's images were asked for by, each once, in their order.
type Asked = Rc<RefCell<Vec<String>>>;

/// A page that runs its scripts, in a host that tells (`tells`) which images are near or not. A picture is of 40 by 30, and
/// those named "missing" are not there.
fn page(body: &str, tells: bool) -> (CompiledPage, CompileOptions, Asked) {
    let asked = Asked::default();
    let log = asked.clone();
    let options = CompileOptions {
        viewport_width: 1000.0,
        viewport_height: 700.0,
        resolve_image: Some(Rc::new(move |src: &str| {
            if !log.borrow().iter().any(|a| a == src) {
                log.borrow_mut().push(src.to_owned());
            }
            (!src.starts_with("missing")).then(|| format!("/site/{src}"))
        })),
        image_size: Some(Rc::new(|_: &str| Some((40.0, 30.0)))),
        lazy_images: tells.then(Default::default),
        states: true,
        keep_compilation: true,
        ..in_place::options()
    };
    let html = format!("<!doctype html><html><head><style>p:hover {{ color: red }}</style></head><body id=body>{body}</body></html>");
    let page = compile_dom(html::parse_with(&html, false, true), options.clone());
    (page, options, asked)
}

fn asked(log: &Asked) -> Vec<String> {
    let mut all = std::mem::take(&mut *log.borrow_mut());
    all.sort();
    all
}

fn natural(page: &CompiledPage, name: &str) -> Option<(f64, f64)> {
    page.tree[page.element_nodes().unwrap().of(id(&page.dom, name))].natural.as_deref().map(|n| (n.0 as f64, n.1 as f64))
}

fn waiting(page: &CompiledPage) -> Vec<String> {
    let mut names: Vec<String> = page.waiting_images().map(|(w, _)| w.iter().map(|&e| page.dom[e].attr("id").unwrap_or("?").to_owned()).collect()).unwrap_or_default();
    names.sort();
    names
}

/// The images named come near the window; how many are built again at once.
fn near(page: &mut CompiledPage, names: &[&str]) -> usize {
    let ids: Vec<_> = names.iter().map(|n| id(&page.dom, n)).collect();
    let changes = page.images_near(&ids);
    if !changes.attributes.is_empty() {
        page.restructure(&changes).expect("in place");
    }
    changes.attributes.len()
}

/// A script sets an attribute (None: removes it).
fn set(page: &mut CompiledPage, name: &str, attribute: &str, value: Option<&str>) {
    let e = id(&page.dom, name);
    let mut changes = DomChanges::default();
    changes.note_previous(e, attribute, page.dom[e].attr(attribute));
    changes.attributes.insert(e);
    match value {
        Some(v) => page.dom[e].set_attr(attribute, v.into()),
        None => page.dom[e].attributes.retain(|(n, _)| n != attribute),
    }
    page.restructure(&changes).expect("in place");
}

const KINDS: &str = "<img id=eager src=eager.png><img id=lazy loading=lazy src=lazy.png><img id=upper loading=LAZY src=upper.png>
    <img id=spaced loading=' lazy' src=spaced.png><img id=other loading=x src=other.png>
    <img id=set loading=lazy src=set.png srcset='set2.png 1x, set3.png 3x'>
    <picture><source srcset=source.png><img id=picture loading=lazy src=unused.png></picture>
    <p id=back style='background: url(back.png)'>x</p><svg width=10 height=10><image href=inside.png width=10 height=10 /></svg>
    <img id=none loading=lazy><img id=empty loading=lazy src='' alt='some text'>";

#[test]
fn a_lazy_image_is_not_asked_for_before_it_is_near() {
    let (mut page, options, log) = page(KINDS, true);
    assert_eq!(asked(&log), ["back.png", "eager.png", "inside.png", "other.png", "spaced.png"]);
    assert_eq!(waiting(&page), ["lazy", "picture", "set", "upper"]);
    // One after the other: each asks for the picture chosen of its own, and for no other.
    for (name, address) in [("picture", "source.png"), ("lazy", "lazy.png"), ("set", "set2.png"), ("upper", "upper.png")] {
        assert_eq!(natural(&page, name), Some((0.0, 0.0)), "{name} before");
        assert_eq!(near(&mut page, &[name]), 1, "{name}");
        assert_eq!(asked(&log), [address], "{name}");
        assert_eq!(natural(&page, name), Some((40.0, 30.0)), "{name}");
        assert_eq!(near(&mut page, &[name]), 0, "{name}, near again");
        let whole = compile_dom(page.dom.clone(), options.clone());
        assert!(records(&page) == records(&whole), "{name}: in place differs from compiled whole");
        asked(&log);
    }
    assert!(page.waiting_images().is_none());
}

/// A host that does not tell (a page compiled ahead, a page without scripts) has them all, as before.
#[test]
fn a_lazy_image_is_asked_for_at_once_when_the_host_does_not_tell() {
    let (page, _, log) = page(KINDS, false);
    assert!(!page.lazy_images_wait() && page.waiting_images().is_none());
    let all = asked(&log);
    for name in ["eager", "lazy", "upper", "set2", "source"] {
        assert!(all.contains(&format!("{name}.png")), "{name}");
    }
    assert_eq!(natural(&page, "lazy"), Some((40.0, 30.0)));
}

/// It says nothing of being broken before it was asked for; one of an empty address, or of none, does at once.
#[test]
fn a_waiting_image_is_not_a_broken_one() {
    let (mut page, _, log) = page("<img id=far loading=lazy src=missing.png alt='some text'><img id=empty loading=lazy src='' alt='some text'>", true);
    let kids = |page: &CompiledPage, name: &str| page.tree[page.element_nodes().unwrap().of(id(&page.dom, name))].children.len();
    assert!(asked(&log).is_empty());
    assert_eq!(waiting(&page), ["far"]);
    assert_eq!(kids(&page, "far"), 0);
    assert!(kids(&page, "empty") > 0, "its text");
    near(&mut page, &["far"]);
    assert_eq!(asked(&log), ["missing.png"]);
    assert_eq!(kids(&page, "far"), kids(&page, "empty"), "its text, once it is known not to be there");
}

/// The picture of an address the page has asked for is every image's of that address, near or not, at no request.
#[test]
fn a_lazy_image_shows_a_picture_the_page_has() {
    let (mut page, _, log) = page("<img id=here src=same.png><img id=far loading=lazy src=same.png><img id=other loading=lazy src=other.png>", true);
    assert_eq!(waiting(&page), ["other"]);
    assert_eq!(natural(&page, "far"), Some((40.0, 30.0)));
    set(&mut page, "other", "src", Some("same.png"));
    assert!(waiting(&page).is_empty());
    assert_eq!(asked(&log), ["same.png"]);
}

/// While it waits, another address waits too; one that came near, or that is lazy no more, waits no more, whatever its
/// address becomes.
#[test]
fn an_image_that_was_near_waits_no_more() {
    let (mut page, _, log) = page("<img id=a loading=lazy src=a.png><img id=b loading=lazy src=b.png><img id=c loading=lazy src=c.png><img id=d loading=lazy src=d.png>", true);
    set(&mut page, "a", "src", Some("a2.png"));
    set(&mut page, "a", "srcset", Some("a3.png 1x"));
    assert!(asked(&log).is_empty());
    near(&mut page, &["a"]);
    set(&mut page, "a", "src", Some("a4.png"));
    set(&mut page, "a", "srcset", None);
    assert_eq!(asked(&log), ["a3.png", "a4.png"]);
    for (name, value) in [("b", Some("eager")), ("c", None), ("d", Some("x"))] {
        set(&mut page, name, "loading", value);
        assert_eq!(asked(&log), [format!("{name}.png")]);
        assert_eq!(natural(&page, name), Some((40.0, 30.0)));
    }
    assert!(page.waiting_images().is_none());
}

/// A script's images are as the page's own; one taken out is waited for no more, and the next element is another.
#[test]
fn an_image_a_script_puts_in_waits_until_it_is_taken_out() {
    let (mut page, _, log) = page("<p id=p>x</p>", true);
    let body = id(&page.dom, "body");
    let put = |page: &mut CompiledPage, name: &str| {
        let image = element(&mut page.dom, "img", &[("id", name), ("loading", "lazy"), ("src", &format!("{name}.png"))], None);
        page.dom.add(body, image);
        page.restructure(&DomChanges { parents: [body].into_iter().collect(), ..Default::default() }).expect("in place");
        image
    };
    let first = put(&mut page, "first");
    let revision = page.waiting_images().map(|w| w.1);
    let second = put(&mut page, "second");
    assert_eq!(waiting(&page), ["first", "second"]);
    assert_ne!(page.waiting_images().map(|w| w.1), revision, "told by its number");
    page.dom.detach(first);
    page.restructure(&DomChanges { parents: [body].into_iter().collect(), ..Default::default() }).expect("in place");
    page.forget_elements(&[first]);
    assert_eq!(waiting(&page), ["second"]);
    assert!(page.images_near(&[first]).attributes.is_empty());
    assert!(asked(&log).is_empty());
    assert!(!page.images_near(&[second]).attributes.is_empty());
    assert_eq!(asked(&log), ["second.png"]);
    assert!(page.dom.descendants_and_self(DOCUMENT).contains(&second));
}
