//! What is under an element with `display: none` makes no node (`CompileOptions::sparse_hidden`): the page drawn is the
//! one compiled with them, its changes compiled in place give the page compiled again, and the values of what has no
//! node are still answered.

use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, Dom, ElementId};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::UiDisplay;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{element, id, records};

fn options(sparse_hidden: bool) -> CompileOptions {
    CompileOptions { sparse_hidden, keep_compilation: true, ..in_place::options() }
}

const CSS: &str = "<style>
p:hover { color: red }
.off, [hidden] { display: none }
.on .off { display: block }
.off .inner { color: blue; padding: 3px }
.off .inner:first-child { color: green }
.off .inner + .inner { border-top: 1px solid red }
.pick:hover .menu { display: block }
.menu { display: none }
.menu .deep::before { content: '> ' }
.box:has(.flag) { background: pink }
li { counter-increment: n } li::before { content: counter(n) }
@media (max-width: 500px) { .wide { display: none } }
</style>";

fn compiled(body: &str, sparse: bool) -> CompiledPage {
    let text = format!("<!doctype html><html><head>{CSS}</head><body>{body}</body></html>");
    compile_dom(html::parse_with(&text, false, true), options(sparse))
}

/// The nodes that are shown, in order: what is under one that is not left out.
fn shown(page: &CompiledPage) -> Vec<(Option<String>, Option<String>, [u8; 8])> {
    let mut out = Vec::new();
    let mut walk: Vec<NodeId> = vec![page.root.unwrap()];
    while let Some(n) = walk.pop() {
        let node = &page.tree[n];
        let mut style = std::hash::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        node.style.as_bytes().hash(&mut style);
        out.push((node.name.as_ref().map(|s| s.to_string()), node.text.as_ref().map(|s| s.to_string()), style.finish().to_le_bytes()));
        if node.style.display != UiDisplay::None {
            walk.extend(node.children.iter().rev());
        }
    }
    out
}

fn drawn(page: &CompiledPage, name: &str) -> bool {
    page.element_nodes().unwrap().get(&id(&page.dom, name)).is_some()
}

/// `body` compiled, changed, compiled in place, against the same DOM compiled again and against the page with a node for
/// all that is hidden.
fn same(body: &str, changes: &[&dyn Fn(&mut Dom) -> DomChanges]) -> CompiledPage {
    let mut page = compiled(body, true);
    let mut dense = compiled(body, false);
    assert_eq!(shown(&page), shown(&dense), "the page as it is first drawn: {body}");
    for (i, change) in changes.iter().enumerate() {
        let made = change(&mut page.dom);
        page.restructure(&made).unwrap_or_else(|why| panic!("change {i} not compiled in place ({why}): {body}"));
        let made = change(&mut dense.dom);
        dense.restructure(&made).unwrap_or_else(|why| panic!("change {i} not compiled in place, dense ({why}): {body}"));
        let again = compile_dom(page.dom.clone(), options(true));
        assert_eq!(records(&page), records(&again), "change {i}: as compiled again: {body}");
        assert_eq!(shown(&page), shown(&dense), "change {i}: as drawn with a node for each element: {body}");
    }
    page
}

fn class(dom: &mut Dom, name: &str, value: &str) -> DomChanges {
    let e = id(dom, name);
    let mut changes = DomChanges::default();
    changes.note_previous(e, "class", dom[e].attr("class"));
    dom[e].set_attr("class", value.to_string());
    changes.attributes.insert(e);
    changes
}

fn parents(list: &[ElementId]) -> DomChanges {
    DomChanges { parents: list.iter().copied().collect(), ..Default::default() }
}

const HIDDEN: &str = "<div id=around><p id=p>text</p><div id=x class=off><div id=a class=inner>one <b id=b>two</b></div><div id=c class=inner>three</div></div><p id=after>end</p></div>";

#[test]
fn what_is_hidden_makes_no_node() {
    let page = same(HIDDEN, &[]);
    assert!(drawn(&page, "x"), "the element that is display: none has its node");
    for name in ["a", "b", "c"] {
        assert!(!drawn(&page, name), "#{name}");
    }
}

#[test]
fn it_is_built_when_it_is_shown_and_goes_when_it_is_hidden() {
    let page = same(
        HIDDEN,
        &[
            &|d| class(d, "around", "on"),
            &|d| class(d, "a", "inner big"),
            &|d| class(d, "around", ""),
            &|d| class(d, "a", "other"),
            &|d| class(d, "x", ""),
        ],
    );
    assert!(drawn(&page, "a") && drawn(&page, "b"));
}

#[test]
fn a_change_in_what_is_hidden_is_there_once_it_is_shown() {
    same(
        HIDDEN,
        &[
            &|d| {
                let (x, made) = (id(d, "x"), element(d, "div", &[("class", "inner"), ("id", "new")], Some("new")));
                d.add(x, made);
                parents(&[x])
            },
            &|d| {
                let (b, made) = (id(d, "b"), element(d, "i", &[], Some("deep")));
                d.add(b, made);
                parents(&[b])
            },
            &|d| {
                let (c, x) = (id(d, "c"), id(d, "x"));
                d.detach(c);
                parents(&[x])
            },
            &|d| class(d, "around", "on"),
            &|d| class(d, "new", "inner last"),
        ],
    );
}

#[test]
fn a_frame_a_sound_and_a_field_keep_their_nodes() {
    let page = same(
        "<div id=x class=off><div id=way><p id=beside>text</p><iframe id=frame srcdoc='<p>x'></iframe></div><div id=other><b>no</b></div><label for=check>l</label><input id=check type=checkbox><audio id=sound></audio></div>",
        &[
            &|d| {
                let frame = id(d, "frame");
                let way = id(d, "way");
                d.detach(frame);
                parents(&[way])
            },
            &|d| {
                let (other, made) = (id(d, "other"), element(d, "input", &[("id", "late")], None));
                d.add(other, made);
                parents(&[other])
            },
        ],
    );
    assert!(drawn(&page, "check") && drawn(&page, "sound") && drawn(&page, "other") && drawn(&page, "late"));
    assert!(!drawn(&page, "beside"));
}

#[test]
fn a_menu_shown_by_a_hover_and_a_part_shown_by_a_width() {
    let body = "<div class=pick id=pick>pick<div class=menu id=menu><p class=deep id=deep>entry</p></div></div><div class=wide id=wide><p id=in>text</p></div>";
    let mut page = compiled(body, true);
    page.set_restructures(true);
    let at_rest = records(&page);
    let pick = page.element_nodes().unwrap().of(id(&page.dom, "pick"));
    assert!(!drawn(&page, "deep"));
    page.apply_states(Some(pick), None, None, false);
    assert!(drawn(&page, "deep"), "the menu shown under the pointer");
    let pick = page.element_nodes().unwrap().get(&id(&page.dom, "pick"));
    page.apply_states(None, None, None, false);
    assert!(!drawn(&page, "deep") && pick.is_some());
    assert_eq!(records(&page), at_rest, "as before the hover");
    page.resize(400.0, 600.0);
    assert!(!drawn(&page, "in"), "hidden at this width");
    page.resize(800.0, 600.0);
    assert!(drawn(&page, "in"));
    assert_eq!(records(&page), at_rest, "as before the resize");
}

#[test]
fn counters_and_has_with_hidden_parts() {
    same(
        "<div class=box id=box><ol><li id=one>a</li><li id=two class=off>b<ul><li>in</li></ul></li><li id=three>c</li></ol><div id=x class=off><span id=s></span></div></div>",
        &[
            &|d| class(d, "s", "flag"),
            &|d| class(d, "two", ""),
            &|d| class(d, "two", "off"),
            &|d| class(d, "s", ""),
            &|d| {
                let (two, made) = (id(d, "two"), element(d, "p", &[], Some("more")));
                d.add(two, made);
                parents(&[two])
            },
            &|d| class(d, "one", "off"),
        ],
    );
}

#[test]
fn the_values_of_what_has_no_node_are_answered() {
    let mut page = compiled(HIDDEN, true);
    let mut dense = compiled(HIDDEN, false);
    for name in ["a", "b", "c", "x"] {
        for property in ["color", "display", "padding-left", "border-top-width", "font-size"] {
            let ask = |page: &mut CompiledPage| page.resolved_style(id(&page.dom, name), None, None, Some(property));
            assert_eq!(ask(&mut page), ask(&mut dense), "{property} of #{name}");
        }
    }
    let changes = class(&mut page.dom, "a", "plain");
    page.restructure(&changes).unwrap();
    let color = page.resolved_style(id(&page.dom, "a"), None, None, Some("color"));
    assert_eq!(color.unwrap()[0].1, "rgb(0, 0, 0)", "asked again after a change: not the answer of before");
}
