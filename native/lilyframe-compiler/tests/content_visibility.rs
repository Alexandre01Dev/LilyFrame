//! `content-visibility: hidden` (CSS Containment 2 §4): a box whose contents are skipped is sized as if it had none, and
//! nothing it holds is painted or reached, whatever its own `visibility`.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::node::{HIDDEN, Node, VISIBLE};
use lilyframe_compiler::ui::{UiContain, UiDisplay};

fn page(html: &str, width: f64) -> CompiledPage {
    compile(html, CompileOptions { viewport_width: width, viewport_height: 800.0, states: true, best_effort: true, ..CompileOptions::default() })
}

fn nodes(p: &CompiledPage) -> Vec<&Node> {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().map(|n| &p.tree[n]).collect()
}

fn named<'a>(p: &'a CompiledPage, id: &str) -> &'a Node {
    nodes(p).into_iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn text<'a>(p: &'a CompiledPage, text: &str) -> &'a Node {
    nodes(p).into_iter().find(|n| n.text.as_deref().is_some_and(|t| t.trim() == text)).unwrap_or_else(|| panic!("no {text}"))
}

/// Whether a text is drawn, and reached by the pointer and the selection.
fn shown(p: &CompiledPage, of: &str) -> bool {
    let n = text(p, of);
    let drawn = n.text_style.rgba & 0xFF != 0;
    assert_eq!((drawn, drawn), (n.visibility[0] == VISIBLE, !n.no_pointer), "{of}");
    assert!(drawn || !n.selectable, "{of}");
    drawn
}

const PAGE: &str = "<!DOCTYPE html><html><head><style>#v { visibility: visible } #b { content-visibility: hidden }
    @media (min-width: 900px) { #b { content-visibility: visible } }</style></head><body>
    <div id=b style='border: 1px solid'>own<p id=v>under</p><i>line</i></div><p>beside</p></body></html>";

#[test]
fn what_a_skipped_box_holds_is_not_shown_and_does_not_size_it() {
    let p = page(PAGE, 800.0);
    assert!(named(&p, "b").style.contain.has(UiContain::Size) && named(&p, "b").visibility[0] == VISIBLE);
    assert_eq!(["own", "under", "line", "beside"].map(|t| shown(&p, t)), [false, false, false, true]);
    assert_eq!(named(&p, "v").visibility[0], HIDDEN);
}

#[test]
fn it_is_shown_again_when_it_is_visible() {
    let mut p = page(PAGE, 800.0);
    p.set_restructures(true);
    for (width, seen) in [(1000.0, true), (800.0, false), (1000.0, true)] {
        p.resize(width, 800.0);
        assert_eq!(["own", "under", "line"].map(|t| shown(&p, t)), [seen; 3], "{width}");
        assert_eq!(named(&p, "b").style.contain.has(UiContain::Size), !seen, "{width}");
    }
}

#[test]
fn a_box_containment_does_not_apply_to_skips_nothing() {
    let p = page("<!DOCTYPE html><body><span id=a style='content-visibility: hidden'>one</span><div style='content-visibility: auto'>two</div>", 800.0);
    assert!(!named(&p, "a").style.contain.has(UiContain::Size));
    assert_eq!(["one", "two"].map(|t| shown(&p, t)), [true, true]);
}

/// A panel closed until it is found keeps its box and skips what it holds, `hidden` is still no box (HTML §15.3.1; DuckDuckGo's
/// nine closed panels were shown open, 2,616 px of them; Chromium 152: 0 high, 6 with a padding of 3).
#[test]
fn what_is_hidden_until_found_skips_its_contents() {
    let p = page(
        "<!DOCTYPE html><body><div id=a hidden=until-found style='padding: 3px'>one</div><div id=b hidden=UNTIL-FOUND>two</div>
         <div id=c hidden>three</div><div id=d hidden=''>four</div><div id=e hidden=until-found style='content-visibility: visible'>five</div>",
        800.0,
    );
    assert!(["a", "b"].iter().all(|id| named(&p, id).style.contain.has(UiContain::Size) && named(&p, id).visibility[0] == VISIBLE));
    assert_eq!(["one", "two", "five"].map(|t| shown(&p, t)), [false, false, true]);
    assert!(["c", "d"].iter().all(|id| named(&p, id).style.display == UiDisplay::None));
}
