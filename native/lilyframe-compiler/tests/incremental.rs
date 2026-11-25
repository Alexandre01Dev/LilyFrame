//! A page's DOM changed by its scripts, compiled into its tree in place (`CompiledPage::restructure`, and
//! `restyle_attributes` for attributes alone: what FrogLight does with the JS bridge's changes), against the same DOM
//! compiled again: every node's record must be the same. Attributes, displays and positions; nodes inserted, removed
//! and moved; texts; style sheets added, changed and removed.

use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, Dom, Element, ElementId, DOCUMENT};
use lilyframe_compiler::record::record;
use std::collections::HashMap;

const CSS: &str = "<style>
p:hover { color: red }
.x { color: blue }
.wide { width: 300px }
.big { font-size: 30px }
.open .child { background: yellow; padding: 3px }
.a + .b { margin-left: 10px }
.a ~ .c { border: 2px solid green }
.hide { display: none }
[data-on] > i { font-weight: bold }
.pre::before { content: '> ' }
li:first-child { color: green }
li:last-child { color: purple }
li:nth-child(2n) { background: #eee }
.list > li + li { border-top: 1px solid #ccc }
div:empty { height: 7px; background: navy }
.row { display: flex; gap: 4px }
.deep .leaf { color: maroon }
.k :not(.z) > em { text-decoration: underline }
.wrap > * { margin-top: 1px }
[aria-x='1'] .leaf { padding: 1px }
#named .leaf { letter-spacing: 1px }
.sib ~ div .leaf { color: olive }
.outer.on > .mid .leaf::after { content: '!' }
</style>";

/// As FrogLight compiles a page (best effort: what the compiler cannot do yet is approximated, the page still shown).
fn options() -> CompileOptions {
    CompileOptions { color_scheme_dark: Some(false), ..lilyframe_compiler::site::desktop_options(800.0, 600.0) }
}

fn records(page: &CompiledPage) -> Vec<Vec<u8>> {
    let root = page.root.expect("compiled");
    let order = page.tree.descendants_and_self(root);
    let index: HashMap<_, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    order.iter().map(|&n| record(&page.tree, n, &index)).collect()
}

fn page_of(body: &str) -> CompiledPage {
    let text = format!("<!doctype html><html><head>{CSS}<meta id=m name=x content=y></head><body>{body}</body></html>");
    let page = compile_dom(html::parse_with(&text, false, true), options());
    assert!(page.has_states(), "the page keeps its compilation (a :hover rule)");
    page
}

fn id(dom: &Dom, name: &str) -> ElementId {
    dom.find_by_id(DOCUMENT, name).unwrap_or_else(|| panic!("#{name}"))
}

/// A new element (with a text in it, when given) in the DOM, not yet in the tree.
fn element(dom: &mut Dom, tag: &str, attrs: &[(&str, &str)], text: Option<&str>) -> ElementId {
    let mut e = Element::new(tag);
    for (k, v) in attrs {
        e.set_attr(k, v.to_string());
    }
    let e = dom.create(e);
    if let Some(t) = text {
        let t = dom.create(Element { tag: "#text".into(), text: Some(t.into()), ..Default::default() });
        dom.add(e, t);
    }
    e
}

/// The page compiled, `change` made to its DOM (it says what changed), compiled in place; the same DOM compiled
/// again; their records compared node for node. Returns how many nodes the change patched or added.
fn same(body: &str, change: impl FnOnce(&mut Dom) -> DomChanges) -> usize {
    let mut page = page_of(body);
    let changes = change(&mut page.dom);
    let r = page.restructure(&changes).unwrap_or_else(|why| panic!("not compiled in place ({why}): {body}"));
    let in_place = records(&page);
    let fresh_page = compile_dom(page.dom.clone(), options());
    let fresh = records(&fresh_page);
    // (What differs, said before the assertions fail: "here" the page compiled in place, "in C#" the fresh one.)
    if in_place != fresh {
        let a = lilyframe_compiler::record::node_section(&page.tree, page.root.unwrap());
        let b = lilyframe_compiler::record::node_section(&fresh_page.tree, fresh_page.root.unwrap());
        for line in lilyframe_compiler::record::describe_differences(&a, &b, 12) {
            eprintln!("differs: {line}");
        }
    }
    assert_eq!(in_place.len(), fresh.len(), "as many nodes: {body}");
    for (i, (a, b)) in in_place.iter().zip(&fresh).enumerate() {
        assert!(a == b, "node {i} differs once compiled in place: {body}");
    }
    r.count
}

fn parents(list: &[ElementId]) -> DomChanges {
    DomChanges { parents: list.iter().copied().collect(), ..Default::default() }
}

fn attributes(list: &[ElementId]) -> DomChanges {
    DomChanges { attributes: list.iter().copied().collect(), ..Default::default() }
}

fn set(dom: &mut Dom, name: &str, attr: &str, value: Option<&str>) -> ElementId {
    let e = id(dom, name);
    match value {
        Some(v) => dom[e].set_attr(attr, v.to_string()),
        None => {
            dom[e].remove_attr(attr);
        }
    }
    e
}

#[test]
fn attributes_restyle_what_is_under_them_and_their_next_siblings() {
    same("<div id=d><span class=child>one</span><p>two</p></div>", |dom| attributes(&[set(dom, "d", "class", Some("open"))]));
    same("<div id=a>a</div><div class=b>b</div><div class=c>c</div>", |dom| attributes(&[set(dom, "a", "class", Some("a"))]));
    same("<div id=d class=wide><b>w</b></div>", |dom| attributes(&[set(dom, "d", "class", None)]));
    same("<div id=d>x<i>y</i></div>", |dom| attributes(&[set(dom, "d", "data-on", Some(""))]));
    same("<div id=d style='width:100px'>x</div>", |dom| attributes(&[set(dom, "d", "style", Some("width:200px; color: green; margin: 4px"))]));
    same("<section id=s><p>inherits <b>the size</b></p></section>", |dom| attributes(&[set(dom, "s", "class", Some("big x"))]));
    // What a node carries besides its style: a link's address, its name (its id), a checkbox's checkedness.
    same("<a id=l href='/one'>link</a>", |dom| attributes(&[set(dom, "l", "href", Some("/two"))]));
    same("<p id=p>p</p><p>q</p>", |dom| attributes(&[set(dom, "p", "id", Some("renamed"))]));
    same("<input id=c type=checkbox>", |dom| attributes(&[set(dom, "c", "checked", Some(""))]));
    // What is not drawn changes nothing.
    same("<p>p</p>", |dom| attributes(&[set(dom, "m", "content", Some("z"))]));
}

/// An attribute changed with its value before noted (as FrogLight's live DOM notes it): only what a rule can reach
/// from what changed is restyled (`Cascade::invalidation`).
fn noted(dom: &mut Dom, name: &str, attr: &str, value: Option<&str>) -> DomChanges {
    let e = id(dom, name);
    let mut changes = DomChanges::default();
    changes.note_previous(e, attr, dom[e].attr(attr));
    set(dom, name, attr, value);
    changes.attributes.insert(e);
    changes
}

#[test]
fn attributes_restyle_what_their_rules_reach() {
    let cases: &[(&str, &str, Option<&str>)] = &[
        // A class named before a descendant combinator: the elements under it its rules' subjects may be.
        ("<div id=d><section><p><span class=leaf>x</span></p></section><span>other</span></div>", "class", Some("deep")),
        ("<div id=d class=deep><section><p><span class=leaf>x</span></p></section></div>", "class", None),
        ("<div id=d class='a deep'><b class=leaf>x</b></div>", "class", Some("deep a")),
        ("<div id=d><span class=child>one</span><p>two</p></div>", "class", Some("open")),
        // Inside :not(), with a child combinator after it; a universal subject (every child).
        ("<div id=d><p><em>e</em></p><em>f</em></div>", "class", Some("k")),
        ("<div id=d><p>a</p><span>b <i>c</i></span></div>", "class", Some("wrap")),
        // An attribute's name, an id, a sibling combinator, a generated box on what it reaches.
        ("<div id=d><b class=leaf>l</b></div>", "aria-x", Some("1")),
        ("<div id=d><b class=leaf>l</b></div>", "id", Some("named")),
        ("<p id=d>p</p><div><b class=leaf>l</b></div><div>no</div>", "class", Some("sib")),
        ("<div id=d class=outer><div class=mid><p><b class=leaf>l</b></p></div></div>", "class", Some("outer on")),
        ("<div id=d>a</div><div class=b>b</div><div class=c>c</div>", "class", Some("a")),
        ("<div id=d>x<i>y</i></div>", "data-on", Some("")),
        // What is inherited (the size), what the element alone shows (an inline style, a display).
        ("<section id=d><p>inherits <b>the size</b></p></section>", "class", Some("big x")),
        ("<div id=d style='width:100px'><p>x</p></div>", "style", Some("width:200px; color: green")),
        ("<div id=d><b>y</b></div><p>p</p>", "class", Some("hide")),
        // Shown again: what is under it, built hidden, built shown (deep down, whatever its own values).
        ("<div id=d class=hide><section><p>deep <b>down</b></p><div><span>more</span></div></section></div><p>p</p>", "class", None),
        ("<div id=d style='display: none'><section><p>deep <b>down</b></p></section></div>", "style", Some("color: red")),
        ("<p id=d>text</p>", "class", Some("pre")),
        // A change no rule names: the element alone.
        ("<div id=d><p>x</p></div>", "class", Some("nothing-names-this")),
    ];
    for (body, attr, value) in cases {
        same(body, |dom| noted(dom, "d", attr, *value));
    }
    // A class whose rules reach a deep subject leaves the rest of the subtree: fewer nodes than the subtree's.
    let many = format!("<div id=d><b class=leaf>l</b>{}</div>", "<p>p</p>".repeat(40));
    let restyled = same(&many, |dom| noted(dom, "d", "class", Some("deep")));
    assert!(restyled < 10, "{restyled} nodes restyled");
}

#[test]
fn a_display_a_position_or_a_generated_box_that_changes() {
    let cases: &[(&str, Option<&str>)] = &[
        ("<div id=d>x</div><p>p</p>", Some("display: none")),
        ("<div id=d class=hide>x<b>y</b></div><p>p</p>", None),
        ("<span id=d>x</span> y", Some("display: block")),
        ("<p>a <span id=d>b <i>c</i></span> d</p>", Some("display: block")),
        ("<div><div id=d>a</div><div>b</div></div>", Some("display: inline")),
        ("<div id=d><i>a</i> b<p>c</p></div>", Some("display: flex")),
        ("<div id=d><i>a</i> b<p>c</p></div>", Some("display: grid; grid-template-columns: 1fr 1fr")),
        ("<div id=d><div>x</div><div>y</div></div>", Some("display: table")),
        ("<ul><li id=d>x</li><li>y</li></ul>", Some("display: block")),
        ("<div><p id=d>x<b>y</b></p></div>", Some("display: contents")),
        ("<div>a<span id=d>x<b>y</b></span>b</div>", Some("position: absolute; top: 5px")),
        ("<div>a<span id=d>x<b>y</b></span>b</div>", Some("float: left; width: 40px")),
        ("<div id=d><p>x</p></div>", Some("display: inline-block; width: 50px")),
        ("<div id=d><p>x</p><p>y</p></div>", Some("columns: 2")),
    ];
    for (body, style) in cases {
        same(body, |dom| attributes(&[set(dom, "d", "style", *style)]));
    }
    // A class that brings a ::before: a generated box more, adopted; and taken out again.
    same("<p id=d>text</p>", |dom| attributes(&[set(dom, "d", "class", Some("pre"))]));
    same("<p id=d class=pre>text</p>", |dom| attributes(&[set(dom, "d", "class", None)]));
}

#[test]
fn nodes_inserted() {
    // At the end, at the start, between, a subtree, in a flex row, in an empty div (:empty no longer).
    same("<div id=d><p>one</p></div>", |dom| {
        let d = id(dom, "d");
        let p = element(dom, "p", &[("class", "x")], Some("two"));
        dom.add(d, p);
        parents(&[d])
    });
    same("<ul id=u class=list><li>a</li><li>b</li></ul>", |dom| {
        let u = id(dom, "u");
        let first = dom[u].children[0];
        let li = element(dom, "li", &[], Some("new first"));
        dom.insert_before(u, li, Some(first));
        parents(&[u])
    });
    same("<ul id=u class=list><li>a</li><li id=b>b</li><li>c</li></ul>", |dom| {
        let u = id(dom, "u");
        let b = id(dom, "b");
        let li = element(dom, "li", &[("class", "big")], Some("between"));
        dom.insert_before(u, li, Some(b));
        parents(&[u])
    });
    same("<div id=d class=open>x</div>", |dom| {
        let d = id(dom, "d");
        let section = element(dom, "section", &[], None);
        let child = element(dom, "span", &[("class", "child")], Some("deep"));
        let em = element(dom, "em", &[], Some("er"));
        dom.add(child, em);
        dom.add(section, child);
        dom.add(d, section);
        parents(&[d])
    });
    same("<div id=r class=row><span>a</span></div>", |dom| {
        let r = id(dom, "r");
        let s = element(dom, "span", &[], Some("b"));
        dom.add(r, s);
        parents(&[r])
    });
    same("<div id=e></div><p>after</p>", |dom| {
        let e = id(dom, "e");
        let t = dom.create(Element { tag: "#text".into(), text: Some("not empty".into()), ..Default::default() });
        dom.add(e, t);
        parents(&[e])
    });
    // Text and inline elements mixed (runs, white space between).
    same("<p id=p>one <b>two</b> three</p>", |dom| {
        let p = id(dom, "p");
        let i = element(dom, "i", &[], Some("four"));
        dom.add(p, i);
        let t = dom.create(Element { tag: "#text".into(), text: Some(" five".into()), ..Default::default() });
        dom.add(p, t);
        parents(&[p])
    });
    // A block among inline content.
    same("<div id=d>text <span>inline</span> more</div>", |dom| {
        let d = id(dom, "d");
        let span = dom[d].children[1];
        let p = element(dom, "p", &[], Some("a block"));
        dom.insert_before(d, p, Some(span));
        parents(&[d])
    });
}

#[test]
fn nodes_removed_and_moved() {
    same("<ul id=u class=list><li>a</li><li id=b>b</li><li>c</li></ul>", |dom| {
        let u = id(dom, "u");
        let b = id(dom, "b");
        dom.detach(b);
        parents(&[u])
    });
    same("<div id=d><p id=p>only</p></div><p>after</p>", |dom| {
        let d = id(dom, "d");
        let p = id(dom, "p");
        dom.detach(p);
        parents(&[d])
    });
    // Moved within its parent, and to another parent.
    same("<ul id=u class=list><li>a</li><li>b</li><li id=c>c</li></ul>", |dom| {
        let u = id(dom, "u");
        let c = id(dom, "c");
        let first = dom[u].children[0];
        dom.insert_before(u, c, Some(first));
        parents(&[u])
    });
    same("<div id=from><p id=p class=x>moved</p><p>stays</p></div><div id=to class=open><span>here</span></div>", |dom| {
        let (from, to, p) = (id(dom, "from"), id(dom, "to"), id(dom, "p"));
        dom.insert_before(to, p, None);
        parents(&[from, to])
    });
}

#[test]
fn texts_and_style_sheets() {
    same("<p id=p>before</p>", |dom| {
        let p = id(dom, "p");
        let t = dom[p].children[0];
        dom[t].text = Some("after, longer".into());
        parents(&[p])
    });
    // A style sheet added, changed, and removed.
    same("<p class=y>y</p><div class=y>z</div>", |dom| {
        let head = dom.find(DOCUMENT, "head").unwrap();
        let style = element(dom, "style", &[], None);
        dom[style].text = Some(".y { color: orange; padding: 2px } div.y { width: 50px }".into());
        dom.add(head, style);
        DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }
    });
    same("<p class=x>x</p>", |dom| {
        let style = dom.find(DOCUMENT, "style").unwrap();
        let old = dom[style].text.clone().unwrap();
        dom[style].text = Some(old.replace(".x { color: blue }", ".x { color: teal; margin: 9px }"));
        DomChanges { sheets: true, ..Default::default() }
    });
    // (Taken out of its head: the head's children changed, as a host says it.)
    same("<p class=x>x</p><li>li</li>", |dom| {
        let style = dom.find(DOCUMENT, "style").unwrap();
        let head = dom[style].parent.unwrap();
        dom.detach(style);
        DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }
    });
}

#[test]
fn a_style_sheet_restyles_what_its_rules_are_about() {
    // A <style> added after the page's (as VS Code adds them): its rules' subjects restyled, what inherits from them,
    // and nothing else; one whose rule names no type, id or class: the page.
    let add = |css: &'static str| {
        move |dom: &mut Dom| {
            let head = dom.find(DOCUMENT, "head").unwrap();
            let style = element(dom, "style", &[], None);
            dom[style].text = Some(css.into());
            dom.add(head, style);
            DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }
        }
    };
    let body = format!("<section class=y><p>inherits <b>this</b></p></section><div class=z>z</div>{}", "<p>p</p>".repeat(30));
    let restyled = same(&body, add(".y { color: orange; font-size: 20px } .open .z { width: 50px }"));
    assert!(restyled < 12, "{restyled} nodes restyled");
    same(&body, add("* { letter-spacing: 1px }"));
    same(&body, add("@media (min-width: 100px) { section p { padding: 3px } }"));
    same(&body, add(".y::after { content: '!' } .z:hover { color: red }"));
    same(&body, add("@keyframes k { from { opacity: 0 } } .z { animation: k 1s }"));
    // The page's sheet changed in place, one rule of it: the others parsed again alike restyle nothing.
    same("<p class=x>x</p><div class=wide>w</div>", |dom| {
        let style = dom.find(DOCUMENT, "style").unwrap();
        let old = dom[style].text.clone().unwrap();
        dom[style].text = Some(old.replace(".wide { width: 300px }", ".wide { width: 310px }"));
        DomChanges { sheets: true, ..Default::default() }
    });
    // A sheet moved after another (its rules the same, their precedence not).
    same("<p class=y>y</p><div class=z>z</div>", |dom| {
        let head = dom.find(DOCUMENT, "head").unwrap();
        let first = element(dom, "style", &[], None);
        dom[first].text = Some(".y { color: orange } .z { width: 40px }".into());
        dom.add(head, first);
        let second = element(dom, "style", &[], None);
        dom[second].text = Some(".y { color: teal } .z { width: 60px }".into());
        dom.add(head, second);
        DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }
    });
    let mut page = page_of("<p class=y>y</p><div class=z>z</div>");
    let head = page.dom.find(DOCUMENT, "head").unwrap();
    for css in [".y { color: orange } .z { width: 40px }", ".y { color: teal } .z { width: 60px }"] {
        let style = element(&mut page.dom, "style", &[], None);
        page.dom[style].text = Some(css.into());
        page.dom.add(head, style);
    }
    page.restructure(&DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }).unwrap();
    let first_added = page.dom[head].children.iter().copied().filter(|&c| page.dom[c].tag == "style").nth(1).unwrap();
    page.dom.insert_before(head, first_added, None);
    page.restructure(&DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }).unwrap();
    assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())), "a sheet moved after another");
    // A sheet taken out, in the same batch as an attribute changed.
    same("<p id=d class=x>x</p><li>li</li>", |dom| {
        let style = dom.find(DOCUMENT, "style").unwrap();
        let head = dom[style].parent.unwrap();
        dom.detach(style);
        let mut changes = noted(dom, "d", "class", Some("big"));
        changes.sheets = true;
        changes.parents.insert(head);
        changes
    });
}

#[test]
fn keyframes_added_alone_restyle_the_elements_animated_with_them() {
    // @keyframes alone in a new sheet (VS Code's menus add theirs so): the elements whose animation names them, through
    // a rule of another sheet or their style attribute, restyled, not the page; through var(), the page.
    let add = |css: &'static str| {
        move |dom: &mut Dom| {
            let head = dom.find(DOCUMENT, "head").unwrap();
            let style = element(dom, "style", &[], None);
            dom[style].text = Some(css.into());
            dom.add(head, style);
            DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }
        }
    };
    let many = "<p>p</p>".repeat(30);
    let body = format!("<style>.spin {{ animation: turn 1s }}</style><div class=spin>s</div><i style='animation: turn 2s'>i</i>{many}");
    let restyled = same(&body, add("@keyframes turn { from { opacity: 0 } to { opacity: 1 } }"));
    assert!(restyled < 12, "{restyled} nodes restyled for @keyframes two elements name");
    same(&body, add("@keyframes other { from { opacity: 0 } }"));
    let through_var = format!("<style>.v {{ --a: turn; animation: var(--a) 2s }}</style><div class=v>v</div>{many}");
    same(&through_var, add("@keyframes turn { from { opacity: 0 } }"));
    // A rule whose subject names nothing, under a compound that does (VS Code's menu sheet has
    // `.context-view.monaco-menu-container .monaco-action-bar.vertical :focus`): what is under that compound's elements,
    // not the page; after a sibling combinator, the page as before.
    let bar = format!("<div class=bar><span>a</span><b>b</b></div>{many}");
    let restyled = same(&bar, add(".bar > * { padding: 2px } .menu .bar :focus { color: red }"));
    assert!(restyled < 12, "{restyled} nodes restyled for rules under .bar");
    same(&bar, add(".bar + * { margin: 3px }"));
}

#[test]
fn several_changes_in_one_batch() {
    same("<ul id=u class=list><li>a</li><li id=b>b</li></ul><div id=d>d</div><p id=p>p</p>", |dom| {
        let (u, b, d, p) = (id(dom, "u"), id(dom, "b"), id(dom, "d"), id(dom, "p"));
        let li = element(dom, "li", &[], Some("c"));
        dom.add(u, li);
        dom[b].set_attr("class", "big".into());
        dom.detach(p);
        dom[d].set_attr("style", "display: flex".into());
        let body = dom.find(DOCUMENT, "body").unwrap();
        let mut c = parents(&[u, body]);
        c.attributes.extend([b, d]);
        c
    });
}

#[test]
fn many_changes_keep_the_tree_compact() {
    // A list a script rewrites again and again (as an editor its lines): right at each step, its tree no larger than
    // its nodes and a little room (compacted once it carries too many it no longer uses).
    let mut page = page_of("<ul id=u class=list><li>0</li></ul><p id=p>p</p>");
    let u = id(&page.dom, "u");
    for step in 1..=60 {
        let li = element(&mut page.dom, "li", &[("class", if step % 3 == 0 { "big" } else { "x" })], Some(&format!("item {step}")));
        page.dom.add(u, li);
        if step % 2 == 0 {
            let first = page.dom[u].children[0];
            page.dom.detach(first);
        }
        let p = id(&page.dom, "p");
        page.dom[p].set_attr("class", if step % 2 == 0 { "pre".into() } else { "x".into() });
        let mut changes = parents(&[u]);
        changes.attributes.insert(p);
        page.restructure(&changes).unwrap_or_else(|why| panic!("step {step}: {why}"));
        let fresh = compile_dom(page.dom.clone(), options());
        assert_eq!(records(&page), records(&fresh), "step {step}");
        let live = page.tree.descendants_and_self(page.root.unwrap()).len();
        assert!(page.tree.nodes.len() <= live + live / 4 + 64 + 40, "step {step}: {} nodes for {live}", page.tree.nodes.len());
    }
}

#[test]
fn a_page_without_states_kept_for_its_scripts() {
    let text = "<!doctype html><html><body><div id=d><p>one</p></div></body></html>";
    let mut page = compile_dom(html::parse_with(text, false, true), CompileOptions { keep_compilation: true, ..options() });
    assert!(page.has_states(), "kept although the page has no state");
    let d = id(&page.dom, "d");
    let p = element(&mut page.dom, "p", &[], Some("two"));
    page.dom.add(d, p);
    page.restructure(&parents(&[d])).expect("compiled in place");
    assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())));
}
