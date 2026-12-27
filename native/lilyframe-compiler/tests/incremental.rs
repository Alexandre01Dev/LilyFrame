//! A page's DOM changed by its scripts, compiled into its tree in place (`CompiledPage::restructure`, and
//! `restyle_attributes` for attributes alone: what FrogLight does with the JS bridge's changes), against the same DOM
//! compiled again: every node's record must be the same. Attributes, displays and positions; nodes inserted, removed
//! and moved; texts; style sheets added, changed and removed.

use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, Dom, Element, ElementId, DOCUMENT};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{element, id, options, records};

const CSS: &str = "<style>
p:hover { color: red }
.x { color: blue }
.wide { width: 300px }
.big { font-size: 30px }
.open .child { background: yellow; padding: 3px }
.a + .b { margin-left: 10px }
.a ~ .c { border: 2px solid green }
.hide { display: none }
.line { display: inline-block }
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
.hbox:has(.flag) { background: pink }
.hbox:has(> .direct) > .t { color: teal }
.sec:has(~ .flag) { display: none }
.sec2:has(~ div .flag) { color: red }
.h:has(+ .on) ~ .tail { color: navy }
.hlist:has(> li:nth-child(3)) { background: #def }
.hbox:has(> .slot:empty) { outline: 1px solid red }
.hlist > li:has(+ li.big) { color: crimson }
.n:not(:has(.flag)) { color: green }
.card:has(.flag) .leaf2::after { content: '*' }
</style>";

fn page_of(body: &str) -> CompiledPage {
    let text = format!("<!doctype html><html><head>{CSS}<meta id=m name=x content=y></head><body>{body}</body></html>");
    let page = compile_dom(html::parse_with(&text, false, true), options());
    assert!(page.has_states(), "the page keeps its compilation (a :hover rule)");
    page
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

#[test]
fn fieldset_promotes_and_restores_its_legend_on_hover() {
    let mut page = page_of(
        "<style>fieldset:hover > #title { display:none }</style>
         <fieldset id=group><legend id=title>Access</legend><input id=a><legend id=notes>Notes</legend></fieldset>",
    );
    page.set_restructures(true);
    let group = id(&page.dom, "group");
    let before = records(&page);
    let node = page.element_nodes().unwrap().of(group);
    page.apply_states(Some(node), None, None, false);
    let group_node = page.element_nodes().unwrap().of(group);
    let row = page.tree[group_node].children[0];
    let legend = page.tree[row].children[0];
    assert_eq!(page.tree[legend].name.as_deref(), Some("notes"));
    page.apply_states(None, None, None, false);
    assert_eq!(records(&page), before);
}

#[test]
fn fieldset_keeps_the_rendered_legend_when_its_content_or_style_changes() {
    let markup = "<fieldset id=group><legend id=title>Access</legend><input id=a><legend>Notes</legend></fieldset>";
    for (element, class) in [("group", "wide"), ("group", "row"), ("title", "hide"), ("title", "big")] {
        same(markup, |dom| attributes(&[set(dom, element, "class", Some(class))]));
    }
    same(markup, |dom| {
        let group = id(dom, "group");
        let field = element(dom, "input", &[], None);
        dom.add(group, field);
        parents(&[group])
    });
}

#[test]
fn what_a_details_holds_stays_under_its_summary() {
    for summary in ["", "<summary id=s>Title</summary>", "text<p>before</p><summary id=s>Title</summary>"] {
        for (class, open) in [("", ""), ("", " open"), ("row", ""), ("row", " open"), ("pre", " open")] {
            let markup = format!("<details id=d class='{class}'{open}>{summary}<p id=p class=x>one</p> two <i>three</i></details><p>after</p>");
            same(&markup, |dom| attributes(&[set(dom, "d", "open", if open.is_empty() { Some("") } else { None })]));
            same(&markup, |dom| attributes(&[set(dom, "d", "class", Some(if class == "row" { "x" } else { "row" }))]));
            same(&markup, |dom| attributes(&[set(dom, "p", "class", Some("hide"))]));
            same(&markup, |dom| {
                let d = id(dom, "d");
                let added = element(dom, "summary", &[("id", "t")], Some("Added"));
                dom.add(d, added);
                parents(&[d])
            });
            if !summary.is_empty() {
                same(&markup, |dom| attributes(&[set(dom, "s", "class", Some("hide"))]));
                same(&markup, |dom| attributes(&[set(dom, "s", "class", Some("line"))]));
                same(&markup, |dom| {
                    let (d, s) = (id(dom, "d"), id(dom, "s"));
                    dom.detach(s);
                    parents(&[d])
                });
            }
        }
    }
}

#[test]
fn a_flex_details_holds_no_items_but_its_summary() {
    // (The same declarations under parents of the same values: an item there, not here.)
    let item = |held: &str| format!("<{held} class=row style='unicode-bidi:isolate' open><summary>s</summary><i>a</i></{}>", held.split(' ').next().unwrap());
    let page = page_of(&format!("{}{}{}", item("div id=a"), item("details id=b"), item("div id=c")));
    let display = |name: &str| {
        let holder = &page.dom[id(&page.dom, name)];
        let held = *holder.children.last().unwrap();
        page.tree[page.element_nodes().unwrap().of(held)].style.display
    };
    use lilyframe_compiler::ui::UiDisplay;
    assert_eq!([display("a"), display("b"), display("c")], [UiDisplay::Block, UiDisplay::Inline, UiDisplay::Block]);
}

#[test]
fn an_input_button_has_its_line_height_while_the_page_draws_it() {
    let markup = "<style>input { line-height: 40px } .own { background: red } .edge { border: 1px solid }</style><p><input id=a type=submit value=ab> <input id=b class=own type=button value=ab></p>";
    for (id, class) in [("a", "own"), ("a", "edge"), ("b", ""), ("b", "edge")] {
        same(markup, |dom| attributes(&[set(dom, id, "class", Some(class))]));
    }
}

#[test]
fn a_reverted_attribute_comes_back_with_its_class() {
    let markup = "<style>.r { width: revert }</style><table id=a width=90><td>a</table><table id=b width=90 class=r><td>a</table>";
    same(markup, |dom| attributes(&[set(dom, "a", "class", Some("r")), set(dom, "b", "class", None)]));
}

#[test]
fn a_marker_counts_what_comes_before_its_item_only() {
    let markup = "<style>li::marker { content: counters(list-item, '.') ' ' counter(n) } i { counter-increment: n }</style><ol id=o><li>x <i id=i>a</i><ol id=n><li id=l>x</li></ol></li><li>y</li></ol>";
    same(markup, |dom| attributes(&[set(dom, "i", "class", Some("hide"))]));
    for list in ["o", "n"] {
        same(markup, |dom| {
            let list = id(dom, list);
            let added = element(dom, "li", &[], Some("z"));
            dom.add(list, added);
            parents(&[list])
        });
    }
    same(markup, |dom| attributes(&[set(dom, "l", "class", Some("line"))]));
}

#[test]
fn an_editing_host_keeps_a_line_only_while_it_is_empty() {
    // The first letter typed, then the last one taken out.
    same("<div id=e contenteditable></div><p>after</p>", |dom| {
        let e = id(dom, "e");
        let letter = dom.create(Element { tag: "#text".into(), text: Some("a".into()), ..Default::default() });
        dom.add(e, letter);
        parents(&[e])
    });
    same("<div id=e contenteditable>a</div><p>after</p>", |dom| {
        let e = id(dom, "e");
        let letter = dom[e].children[0];
        dom.detach(letter);
        parents(&[e])
    });
    same("<div id=e contenteditable></div>", |dom| attributes(&[set(dom, "e", "contenteditable", Some("false"))]));
    same("<div id=e contenteditable></div>", |dom| attributes(&[set(dom, "e", "class", Some("wide"))]));
}

#[test]
fn a_line_break_takes_its_parents_line() {
    let sheet = "<style>br { line-height: 3 } .tall { line-height: 40px } .gone br { display: none }</style>";
    for class in ["tall", "gone"] {
        same(&format!("{sheet}<div id=e>a<br>b</div>"), |dom| attributes(&[set(dom, "e", "class", Some(class))]));
        same(&format!("{sheet}<div id=e class={class}>a<br>b</div>"), |dom| attributes(&[set(dom, "e", "class", None)]));
    }
}

/// An empty button that is on no line has no baseline of its own (Edge 159, probed on 225 cases): it is a plain block
/// until it is given a text, whose block centres it.
#[test]
fn a_button_on_no_line_is_centred_once_it_has_a_text() {
    let content = |body: &str| {
        let page = page_of(body);
        let node = page.element_nodes().unwrap().of(id(&page.dom, "e"));
        page.tree[node].children.iter().any(|&n| page.tree[n].name.as_deref() == Some("#button-content"))
    };
    for around in ["display: flex", "display: inline-grid"] {
        let empty = format!("<div style='{around}'><button id=e> </button></div>");
        let full = format!("<div style='{around}'><button id=e>a</button></div>");
        assert_eq!((content(&empty), content(&full)), (false, true), "{around}");
        same(&empty, |dom| {
            let e = id(dom, "e");
            let letter = dom.create(Element { tag: "#text".into(), text: Some("a".into()), ..Default::default() });
            dom.add(e, letter);
            parents(&[e])
        });
        same(&full, |dom| {
            let e = id(dom, "e");
            let letter = dom[e].children[0];
            dom.detach(letter);
            parents(&[e])
        });
    }
    // On a line it keeps its content box's bottom as its baseline.
    assert!(content("<div>a<button id=e></button></div>"));
}

#[test]
fn a_lone_text_of_a_flex_container_follows_its_indent() {
    let sheet = "<style>.in { text-indent: 10px } .t { display: flex } #h:hover { text-indent: 10px }</style>";
    for body in ["<div id=e><div class=t>a<i>b</i></div></div>", "<div id=e class=t>a<i>b</i></div>"] {
        same(&format!("{sheet}{body}"), |dom| attributes(&[set(dom, "e", "style", Some("text-indent: 10px"))]));
        let set_already = body.replace("id=e", "id=e style='text-indent: 10px'");
        same(&format!("{sheet}{set_already}"), |dom| attributes(&[set(dom, "e", "style", None)]));
    }
    let mut page = page_of(&format!("{sheet}<div id=h class=t>a<i>b</i></div>"));
    page.set_restructures(true);
    let host = id(&page.dom, "h");
    let before = records(&page);
    let node = page.element_nodes().unwrap().of(host);
    page.apply_states(Some(node), None, None, false);
    let hovered = &page.tree[page.element_nodes().unwrap().of(host)];
    assert_eq!(page.tree[hovered.children[0]].name.as_deref(), Some("#text-item"));
    page.apply_states(None, None, None, false);
    assert_eq!(records(&page), before);
}

/// The text of a flex or a grid box is in a block of its lines while its first line is indented, by its own value or by
/// the one it inherits.
#[test]
fn a_text_that_is_an_item_has_its_lines_block_while_it_is_indented() {
    let sheet = "<style>.in { text-indent: 20px } .no { text-indent: 0 } .none { display: none }</style>";
    for display in ["flex", "inline-grid"] {
        for held in ["abc", "abc<i id=i>x</i>def", "<s style='display: contents'>abc</s>", "abc<br>def"] {
            let markup = |out: &str, own: &str| format!("{sheet}<div id=out class='{out}'><div id=e class='{own}' style='display: {display}'>{held}</div></div>");
            for (out, own) in [("", ""), ("in", ""), ("", "in"), ("in", "no")] {
                for (name, class) in [("out", "in"), ("out", "no"), ("e", "in"), ("e", "no"), ("e", "none")] {
                    same(&markup(out, own), |dom| attributes(&[set(dom, name, "class", Some(class))]));
                }
                same(&markup(out, own), |dom| {
                    let e = id(dom, "e");
                    let added = element(dom, "b", &[], Some("y"));
                    dom.add(e, added);
                    parents(&[e])
                });
            }
        }
    }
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

/// What an element takes of its parent by name, of a property that is not inherited, follows the parent's: under a change
/// of a class, of the hover, of a place among siblings; through an element that takes it too, from a generated box, from
/// the fallback of a `var()`, a table's own rules.
#[test]
fn what_is_taken_by_name_follows_the_parent() {
    let css = "<style>.one { padding-left: 2px; background: red; border: 1px solid; vertical-align: top; width: 9px }
        .two { padding-left: 3px; background: linear-gradient(red, blue); border: 2px dashed blue; vertical-align: bottom; width: 8px }";
    for rule in [
        "i { padding-left: inherit }",
        "i { padding: inherit }",
        "i { background: inherit }",
        "i { background-image: INHERIT }",
        "i { border: inherit }",
        "i { width: inherit }",
        "i { padding-left: var(--none, inherit) }",
        "i { all: inherit }",
        "i, u { padding-left: inherit }",
        "i::before { content: 'a'; padding-left: inherit }",
        "* { box-sizing: inherit; width: inherit }",
        "td { vertical-align: inherit }",
    ] {
        let body = format!("{css} {rule}</style><p id=p><b id=b class=one><i>c<u>d</u></i>e</b></p><table><tr id=r class=one><td>f</table>");
        for e in ["b", "r"] {
            let patched = same(&body, |dom| noted(dom, e, "class", Some("two")));
            assert!(patched > 0, "{rule}");
        }
    }
    // Hovered, and a sibling before it.
    let body = "<style>b:hover { padding-left: 5px } b { margin-left: calc(sibling-index() * 1px) } i { padding-left: inherit; margin-left: inherit }</style><p id=p><u>a</u><b id=b><i>c</i></b></p>";
    let mut page = page_of(body);
    let of = |page: &CompiledPage, name: &str| page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap();
    let padding = |page: &CompiledPage| page.tree.nodes[of(page, "i")].style.padding.left.value;
    let b = of(&page, "b");
    assert_eq!(padding(&page), 0.0);
    page.apply_states(Some(b), None, None, false);
    assert_eq!(padding(&page), 5.0);
    page.apply_states(None, None, None, false);
    assert_eq!(padding(&page), 0.0);
    same(body, |dom| {
        let (p, first) = (id(dom, "p"), dom[id(dom, "p")].children[0]);
        let new = element(dom, "em", &[], Some("n"));
        dom.insert_before(p, new, Some(first));
        parents(&[p])
    });
}

/// A change is seen by the :has() above it or before it (the audit of 2026-11-25, N-5: a change built again what is
/// under it and after it only, and an element whose :has() looked at it kept its style: `.sec:has(~ .flag) { display:
/// none }` stayed shown when a script added `.flag`). Each change compiled in place gives the page compiled again.
#[test]
fn a_has_above_or_before_a_change_is_asked_again() {
    let text = |dom: &mut Dom, t: &str| dom.create(Element { tag: "#text".into(), text: Some(t.into()), ..Default::default() });
    // Under it: a class set, noted or not, and taken away; an element inserted, and removed.
    assert!(same("<div class=hbox><p><span id=s>x</span></p></div>", |dom| attributes(&[set(dom, "s", "class", Some("flag"))])) > 0);
    assert!(same("<div class=hbox><p><span id=s>x</span></p></div>", |dom| noted(dom, "s", "class", Some("flag"))) > 0);
    assert!(same("<div class=hbox><p><span id=s class=flag>x</span></p></div>", |dom| noted(dom, "s", "class", None)) > 0);
    same("<div class=hbox><p id=p>x</p></div>", |dom| {
        let p = id(dom, "p");
        let e = element(dom, "b", &[("class", "flag")], Some("new"));
        dom.add(p, e);
        parents(&[p])
    });
    same("<div class=hbox><p id=p>x<b id=f class=flag>y</b></p></div>", |dom| {
        let (p, f) = (id(dom, "p"), id(dom, "f"));
        dom.detach(f);
        parents(&[p])
    });
    // Asked from another compound than its rule's subject: what the rule reaches from it.
    assert!(same("<div class=hbox><i id=i>i</i><b class=t>t</b></div>", |dom| noted(dom, "i", "class", Some("direct"))) > 0);
    assert!(same("<div class=card><p><span id=s>x</span></p><u class=leaf2>leaf</u></div>", |dom| noted(dom, "s", "class", Some("flag"))) > 0);
    // After it: a later sibling, what is under one; the element taken out of the page by it, and put back.
    same("<p class=sec>secret</p><p>a</p><p id=f>b</p>", |dom| noted(dom, "f", "class", Some("flag")));
    same("<p class=sec>secret</p><p>a</p><p id=f class=flag>b</p>", |dom| noted(dom, "f", "class", None));
    assert!(same("<p class=sec2>s</p><div><span id=f>x</span></div>", |dom| noted(dom, "f", "class", Some("flag"))) > 0);
    assert!(same("<i class=h>h</i><i id=n>n</i><i class=tail>tail</i>", |dom| noted(dom, "n", "class", Some("on"))) > 0);
    // Its children changed: a place among them, :empty, a child's later sibling.
    same("<ul class=hlist id=u><li>a</li><li>b</li></ul>", |dom| {
        let u = id(dom, "u");
        let li = element(dom, "li", &[], Some("c"));
        dom.add(u, li);
        parents(&[u])
    });
    same("<div class=hbox>box<span class=slot id=slot></span></div>", |dom| {
        let slot = id(dom, "slot");
        let t = text(dom, "x");
        dom.add(slot, t);
        parents(&[slot])
    });
    same("<ul class=hlist id=u><li>a</li></ul>", |dom| {
        let u = id(dom, "u");
        let li = element(dom, "li", &[("class", "big")], Some("b"));
        dom.add(u, li);
        parents(&[u])
    });
    // :not(:has()).
    assert!(same("<div class=n>n<span id=s>x</span></div>", |dom| noted(dom, "s", "class", Some("flag"))) > 0);
    // A class :has() alone names: the element it is set on and the one whose :has() looks at it, not what is around
    // them (the eight elements after and under it).
    let around = "<div class=hbox><p><span id=s>x</span><b>y<i>z</i></b><u>u</u></p><em>after</em><em>more <i>deep</i></em></div><p>p <i>q</i></p>";
    let restyled = same_restyled(around, |dom| noted(dom, "s", "class", Some("flag")));
    assert!(restyled <= 3, "{restyled} elements restyled for a class only :has() names");
    // Several changes one after another on one page: each asks again what the one before answered.
    let mut page = page_of("<div class=hbox id=b><p id=p>x</p></div><p class=sec>secret</p><p id=q>q</p>");
    for step in 0..6 {
        let (p, q) = (id(&page.dom, "p"), id(&page.dom, "q"));
        let mut changes = DomChanges::default();
        for (e, class) in [(p, "flag"), (q, "flag")] {
            changes.note_previous(e, "class", page.dom[e].attr("class"));
            if step % 2 == 0 {
                page.dom[e].set_attr("class", class.to_string());
            } else {
                page.dom[e].remove_attr("class");
            }
            changes.attributes.insert(e);
        }
        page.restructure(&changes).unwrap_or_else(|why| panic!("step {step}: {why}"));
        assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())), "step {step}");
    }
}

/// A `:has()` asked from another compound than its rule's subject builds nothing again while its answer is what it was:
/// animejs.com's `body:has(#docs-nav) #docs-versions` built its 1,300 elements again at each one its scripts put in the
/// page, 208 times as it started (10 s).
#[test]
fn a_has_with_the_same_answer_builds_nothing_again() {
    let many = "<section><b class=leaf2>leaf</b><i>i</i></section>".repeat(20);
    let page = |inside: &str| format!("<div class=card><p id=p>x{inside}</p>{many}</div>");
    let added = |class: Option<&'static str>| {
        move |dom: &mut Dom| {
            let p = id(dom, "p");
            let attrs: Vec<(&str, &str)> = class.map(|c| ("class", c)).into_iter().collect();
            let e = element(dom, "b", &attrs, Some("new"));
            dom.add(p, e);
            parents(&[p])
        }
    };
    // No flag before nor after; one already there.
    for (inside, class) in [("", None), ("", Some("other")), ("<u class=flag>f</u>", None), ("<u class=flag>f</u>", Some("flag"))] {
        let restyled = same_restyled(&page(inside), added(class));
        assert!(restyled <= 3, "{inside:?} {class:?}: {restyled} restyled");
    }
    // The first flag, and the last one gone: what the rule reaches.
    assert!(same_restyled(&page(""), added(Some("flag"))) > 20);
    let gone = same_restyled(&page("<u class=flag id=f>f</u>"), |dom| {
        let (p, f) = (id(dom, "p"), id(dom, "f"));
        dom.detach(f);
        parents(&[p])
    });
    assert!(gone > 20, "{gone}");
}

/// An attribute no `:has()` names asks none of them again (each picture a Wikipedia article's script gave its address
/// built the 590 elements before it again, those of a `:has(+ …)`); one that a `:has()` names does, an image's too.
#[test]
fn a_has_is_asked_again_only_for_what_it_names() {
    let css = "<style>p:has(+ .big) { color: red } figure:has(img[alt=x]) { background: pink } div:has(+ figure img[src='b.png']) { margin: 3px }
        section:has(:checked) { padding: 2px } .w:not(:has(img[WIDTH])) { border: 1px solid red } img[src] ~ i { color: teal }</style>";
    let page = |image: &str| {
        let before = "<p>a</p><p>b</p><div>c</div>".repeat(10);
        format!("{css}<section class=w>{before}<figure id=f>{image}<i>after</i></figure><p>z</p><input type=checkbox id=c></section>")
    };
    let image = page("<img id=i class=m data-n=1 alt=t width=20 height=20>");
    for (name, value) in [("srcset", Some("a.png 2x")), ("loading", Some("lazy")), ("data-n", Some("2")), ("height", Some("30")), ("class", Some("n"))] {
        let restyled = same_restyled(&image, |dom| noted(dom, "i", name, value));
        assert_eq!(restyled, 1, "{name}: the image alone");
    }
    // Named in a `:has()`, or before a combinator: what they reach.
    for (name, value) in [("alt", Some("x")), ("src", Some("b.png")), ("width", None), ("width", Some("40"))] {
        let restyled = same_restyled(&image, |dom| noted(dom, "i", name, value));
        assert!(restyled > 1, "{name}={value:?}: {restyled} restyled");
    }
    same(&page("<img id=i src=a.png alt=x>"), |dom| noted(dom, "i", "src", None));
    same(&page("<img id=i src=a.png>"), |dom| noted(dom, "i", "alt", Some("")));
    // A pseudo-class a field's attribute may turn.
    assert!(same(&page(""), |dom| noted(dom, "c", "checked", Some(""))) > 0);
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
fn repeated_font_changes_keep_inherited_and_fixed_metrics_distinct() {
    let mut page = page_of(
        "<style>section { font-size:14px; line-height:21px } .box { width:3em; height:2lh }</style>
         <section id=zoom><div class=box><span>inherited</span></div>
         <div style='font-size:12px'><div class=box>inherits line height</div></div>
         <div style='font-size:12px;line-height:18px'><div class=box>fixed</div></div></section>",
    );
    let before = records(&page);
    for style in ["font-size:22px", "font-size:22px;line-height:33px", "line-height:33px", "font-size:10px;line-height:1.5", ""] {
        let changes = noted(&mut page.dom, "zoom", "style", (!style.is_empty()).then_some(style));
        page.restructure(&changes).expect("font change in place");
        same_records(&page, &compile_dom(page.dom.clone(), options()), style);
    }
    assert!(records(&page) == before);
}

#[test]
fn font_changes_by_class_refresh_relative_units_through_custom_properties() {
    let mut page = page_of(
        "<style>section { --size:14px; --step:1.5; --gap:1em }
         .large { --size:24px; --step:32px; --gap:1lh }
         .text { font-size:var(--size); line-height:var(--step) }
         .line { padding-left:var(--gap); height:2lh }</style>
         <section id=zoom><div class=text><div class=line><span>one</span></div>
         <div style='font-size:0.75em'><div class=line>two</div></div></div></section>",
    );
    let before = records(&page);
    for class in [Some("large"), None, Some("large"), None] {
        let changes = noted(&mut page.dom, "zoom", "class", class);
        page.restructure(&changes).expect("class change in place");
        same_records(&page, &compile_dom(page.dom.clone(), options()), class.unwrap_or("initial class"));
        assert_eq!(records(&page) != before, class.is_some());
    }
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

/// The parts of a table in a `display: contents` box are its parent's: a change under it, of it or beside it builds that
/// parent again, or the page where a cell that stays goes into another anonymous row.
#[test]
fn table_parts_in_boxes_that_are_not_there_follow_the_changes() {
    const TABLE: &str = "<style>.t { display: table } .n { display: contents } .r { display: table-row } .c { display: table-cell }</style>
        <div id=t class=t><div id=u class=n><span id=a class=c>a</span></div><div id=v class=n><span id=b class=c>b</span></div></div>";
    // Whether the change was compiled in place; the page is then the one compiled again.
    let in_place = |body: &str, change: &dyn Fn(&mut Dom) -> DomChanges| {
        let mut page = page_of(body);
        let changes = change(&mut page.dom);
        let done = page.restructure(&changes).is_ok();
        if done {
            assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())), "{body}");
        }
        done
    };
    let cell = |dom: &mut Dom| element(dom, "span", &[("class", "c")], Some("new"));
    let mut done = Vec::new();
    done.push(in_place(TABLE, &|dom| {
        let (u, new) = (id(dom, "u"), cell(dom));
        dom.add(u, new);
        parents(&[u])
    }));
    done.push(in_place(TABLE, &|dom| {
        let (t, new) = (id(dom, "t"), cell(dom));
        dom.add(t, new);
        parents(&[t])
    }));
    done.push(in_place(TABLE, &|dom| {
        let (u, a) = (id(dom, "u"), id(dom, "a"));
        dom.detach(a);
        parents(&[u])
    }));
    for (what, class) in [("u", "r"), ("u", ""), ("u", "c"), ("a", "r"), ("a", ""), ("a", "n"), ("t", "n"), ("t", "")] {
        done.push(in_place(TABLE, &|dom| attributes(&[set(dom, what, "class", Some(class))])));
    }
    for (what, class) in [("u", "n"), ("a", "c")] {
        done.push(in_place(&TABLE.replace(&format!("id={what} class={class}"), &format!("id={what}")), &|dom| attributes(&[set(dom, what, "class", Some(class))])));
    }
    // Its text or its look alone.
    done.push(in_place(TABLE, &|dom| attributes(&[set(dom, "a", "style", Some("color: red"))])));
    done.push(in_place(TABLE, &|dom| attributes(&[set(dom, "u", "style", Some("font-size: 30px"))])));
    // (Whole: the table that goes into the body's flow, the parts that come where there was none.)
    let whole: Vec<usize> = (0..done.len()).filter(|&i| !done[i]).collect();
    assert_eq!(whole, [9, 11, 12]);
}

/// As `same`, returning how many drawn elements the change restyled.
fn same_restyled(body: &str, change: impl FnOnce(&mut Dom) -> DomChanges) -> usize {
    let mut page = page_of(body);
    let changes = change(&mut page.dom);
    let r = page.restructure(&changes).unwrap_or_else(|why| panic!("not compiled in place ({why}): {body}"));
    let in_place = records(&page);
    let fresh = records(&compile_dom(page.dom.clone(), options()));
    assert_eq!(in_place.len(), fresh.len(), "as many nodes: {body}");
    for (i, (a, b)) in in_place.iter().zip(&fresh).enumerate() {
        assert!(a == b, "node {i} differs once compiled in place: {body}");
    }
    r.restyled
}

#[test]
fn a_child_inserted_restyles_its_parent_and_what_is_new_not_the_children_that_stay() {
    // A menu put in a workbench (VS Code): the workbench, not its parts and all that is under them.
    let parts = "<section id=w><article class=part><p>one</p><p>two</p></article><article class=part><h2>three</h2><p>four</p></article></section><footer>after</footer>";
    let restyled = same_restyled(parts, |dom| {
        let w = id(dom, "w");
        let menu = element(dom, "nav", &[("class", "menu")], None);
        let item = element(dom, "span", &[("class", "x")], Some("item"));
        dom.add(menu, item);
        dom.add(w, menu);
        parents(&[w])
    });
    assert_eq!(restyled, 1, "the workbench alone (the menu is new, built anyway)");
    // A text that changes: the element whose text it is, not its other children.
    let restyled = same_restyled("<h1 id=t>title <em>sub</em> <b>bold</b></h1>", |dom| {
        let t = id(dom, "t");
        let text = dom[t].children[0];
        dom[text].text = Some("another title ".into());
        parents(&[t])
    });
    assert_eq!(restyled, 1);
    // A child taken out: the parent.
    let restyled = same_restyled(parts, |dom| {
        let w = id(dom, "w");
        let first = dom[w].children[0];
        dom.detach(first);
        parents(&[w])
    });
    assert_eq!(restyled, 1);
    // A selector list with a combinator but no place in it (VS Code's `:is(.action-widget .monaco-list …) .title`)
    // matches by ancestors only: still the parent alone.
    let listed = format!("<style>:is(.q .r) .t {{ color: red }}</style>{parts}");
    let restyled = same_restyled(&listed, |dom| {
        let w = id(dom, "w");
        let menu = element(dom, "nav", &[("class", "menu")], Some("menu"));
        dom.add(w, menu);
        parents(&[w])
    });
    assert_eq!(restyled, 1);
}

#[test]
fn a_child_inserted_restyles_the_children_and_siblings_a_positional_rule_or_a_sibling_combinator_reaches() {
    // A sibling combinator inside a selector list (`:is(.q + .r) .u`): what is under the children, restyled.
    same("<style>:is(.q + .r) .u { color: red }</style><div id=d><p class=r><span class=u>u</span></p></div>", |dom| {
        let d = id(dom, "d");
        let first = dom[d].children[0];
        let q = element(dom, "p", &[("class", "q")], Some("q"));
        dom.insert_before(d, q, Some(first));
        parents(&[d])
    });
    // li:first-child, li:last-child, li:nth-child(2n), .list > li + li: the items that stay move or get a neighbour.
    same("<ul id=u class=list><li>a</li><li>b</li><li>c</li></ul>", |dom| {
        let u = id(dom, "u");
        let first = dom[u].children[0];
        let li = element(dom, "li", &[], Some("new first"));
        dom.insert_before(u, li, Some(first));
        parents(&[u])
    });
    same("<ul id=u class=list><li>a</li><li>b</li><li>c</li></ul>", |dom| {
        let u = id(dom, "u");
        let li = element(dom, "li", &[], Some("new last"));
        dom.add(u, li);
        parents(&[u])
    });
    same("<ul id=u class=list><li>a</li><li id=b>b</li><li>c</li><li>d</li></ul>", |dom| {
        let (u, b) = (id(dom, "u"), id(dom, "b"));
        dom.detach(b);
        parents(&[u])
    });
    // .a + .b, .a ~ .c: an .a put before them.
    same("<div id=d><span class=b>b</span><span class=c>c</span></div>", |dom| {
        let d = id(dom, "d");
        let first = dom[d].children[0];
        let a = element(dom, "span", &[("class", "a")], Some("a"));
        dom.insert_before(d, a, Some(first));
        parents(&[d])
    });
    // .sib ~ div .leaf: a positional compound before a descendant combinator, what is under the div restyled.
    same("<section id=s><div><i class=leaf>leaf</i></div></section>", |dom| {
        let s = id(dom, "s");
        let first = dom[s].children[0];
        let sib = element(dom, "p", &[("class", "sib")], Some("sib"));
        dom.insert_before(s, sib, Some(first));
        parents(&[s])
    });
    // div:empty, an element whose children changed: its next siblings are reached through it only by a rule that
    // names them after a sibling combinator.
    same("<div id=e></div><span class=b>after</span>", |dom| {
        let e = id(dom, "e");
        let t = dom.create(Element { tag: "#text".into(), text: Some("not empty".into()), ..Default::default() });
        dom.add(e, t);
        parents(&[e])
    });
}

#[test]
fn a_child_moved_in_or_wrapped_or_reordered_is_restyled_where_it_goes() {
    // Moved into another parent: its subtree restyled under its new ancestors (.open .child).
    same("<div id=from><span id=c class=child>moved</span></div><div id=to class=open><b>here</b></div>", |dom| {
        let (from, to, c) = (id(dom, "from"), id(dom, "to"), id(dom, "c"));
        dom.insert_before(to, c, None);
        parents(&[from, to])
    });
    // Wrapped in a new element (the wrapper new, the element in it drawn elsewhere before).
    same("<div id=d class=open><span id=c class=child>wrapped</span><p>stays</p></div>", |dom| {
        let (d, c) = (id(dom, "d"), id(dom, "c"));
        let wrap = element(dom, "section", &[("class", "deep")], None);
        dom.insert_before(d, wrap, Some(c));
        dom.add(wrap, c);
        parents(&[d, wrap])
    });
    // Moved up from deeper under the same parent (its node under the parent's already, not as its child): .wrap > *.
    same("<div id=d class=wrap><section id=s><p id=c>deep</p></section></div>", |dom| {
        let (d, s, c) = (id(dom, "d"), id(dom, "s"), id(dom, "c"));
        dom.insert_before(d, c, None);
        parents(&[d, s])
    });
    // Reordered within its parent: everything under the parent, as before.
    same("<section id=s><article id=one class=x>one</article><article id=two>two</article></section>", |dom| {
        let (s, one) = (id(dom, "s"), id(dom, "one"));
        dom.insert_before(s, one, None);
        parents(&[s])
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

/// The classes the canvas's tests give the html element and the body: two colours, a dark colour scheme, a colour with
/// an image, an overflow.
const CANVAS_CSS: &str = "<style>.dark { background: #1e1e1e } .light { background: #fafafa } .night { color-scheme: dark } .pic { background: #123 linear-gradient(#f00, #00f) } .scroll { overflow: scroll }</style>";

/// A page whose html element (`#h`) and body (`#b`) have these classes, in a window as a host shows it.
fn canvas_page(html_class: &str, body_class: &str) -> CompiledPage {
    let text = format!("<!doctype html><html id=h class='{html_class}'><head>{CSS}{CANVAS_CSS}</head><body id=b class='{body_class}'><p>x</p></body></html>");
    windowed(html::parse_with(&text, false, true))
}

/// A DOM compiled, its root put in a window's viewport (`site::viewport_root_in`: white under a page that paints no
/// canvas).
fn windowed(dom: Dom) -> CompiledPage {
    let mut page = compile_dom(dom, options());
    lilyframe_compiler::site::viewport_root_in(&mut page, 0xFFFF_FFFF, false).expect("compiled");
    page
}

/// The canvas a page took (`CompiledViewport::canvas_rgba`), and the colour its viewport's node paints.
fn canvas_of(page: &CompiledPage) -> (u32, u32) {
    let top = page.tree[page.root.unwrap()].parent.expect("the viewport's node");
    (page.viewport.as_ref().unwrap().canvas_rgba, page.tree[top].style.rgba)
}

/// A script changing the html element's or the body's background colour (VS Code's `initialShellColors`: a `<style>`
/// giving the body one, made at its start and taken out once the workbench shows): the canvas taken again in place
/// (which element paints it, its colour, the viewport's node), as the same DOM compiled again takes it. What it cannot
/// take so compiles the page again: an image on either, another body.
#[test]
fn a_colour_of_the_html_element_or_the_body_recolours_the_canvas_in_place() {
    let cases = [
        // The body's: none to a colour, another, none again.
        ("", "", "b", Some("dark")),
        ("", "dark", "b", Some("light")),
        ("", "dark", "b", None),
        // The root's.
        ("", "", "h", Some("dark")),
        ("dark", "", "h", Some("light")),
        ("dark", "", "h", None),
        // The root taking the canvas from the body, which paints its own box again (not built again), and giving it back.
        ("", "light", "h", Some("dark")),
        ("dark", "light", "h", None),
        // The body's own box while the root paints the canvas.
        ("dark", "", "b", Some("light")),
        ("dark", "light", "b", None),
        // The canvas left to the host under a dark scheme: Canvas's dark colour.
        ("night", "dark", "b", None),
    ];
    for (html_class, body_class, element, class) in cases {
        let what = format!("html {html_class:?}, body {body_class:?}: #{element} {class:?}");
        let mut page = canvas_page(html_class, body_class);
        let before = canvas_of(&page);
        let changes = noted(&mut page.dom, element, "class", class);
        let r = page.restructure(&changes).unwrap_or_else(|why| panic!("compiled again ({why}): {what}"));
        let fresh = windowed(page.dom.clone());
        let top = page.tree[page.root.unwrap()].parent.unwrap();
        assert_eq!(
            (records(&page), canvas_of(&page), r.patched.contains(&top)),
            (records(&fresh), canvas_of(&fresh), before.1 != canvas_of(&fresh).1),
            "{what}"
        );
    }
    // VS Code's own: the sheet added, then taken out.
    let mut page = canvas_page("", "");
    let head = page.dom.find(DOCUMENT, "head").unwrap();
    let style = element(&mut page.dom, "style", &[("class", "initialShellColors")], None);
    page.dom[style].text = Some("body { background-color: #1f1f1f; color: #ccc; margin: 0 }".into());
    for (step, canvas) in [("added", (0x1F1F_1FFF, 0x1F1F_1FFF)), ("taken out", (0, 0xFFFF_FFFF))] {
        if step == "added" {
            page.dom.add(head, style);
        } else {
            page.dom.detach(style);
        }
        page.restructure(&DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() })
            .unwrap_or_else(|why| panic!("{step}: compiled again ({why})"));
        let fresh = windowed(page.dom.clone());
        assert_eq!((records(&page), canvas_of(&page), canvas_of(&page)), (records(&fresh), canvas_of(&fresh), canvas), "{step}");
    }
    // An image on either, before or after.
    for (body_class, element, class) in [("dark", "b", "pic"), ("dark", "h", "pic"), ("pic", "b", "dark")] {
        let mut page = canvas_page("", body_class);
        let changes = noted(&mut page.dom, element, "class", Some(class));
        assert!(page.restructure(&changes).is_err(), "body {body_class:?}: #{element} .{class}");
    }
    // Another body: the one the viewport was made from replaced, and one put before it.
    for before in [false, true] {
        let mut page = canvas_page("", "dark");
        let (html, body) = (id(&page.dom, "h"), id(&page.dom, "b"));
        let other = element(&mut page.dom, "body", &[("class", "light")], Some("y"));
        if before {
            page.dom.insert_before(html, other, Some(body));
        } else {
            page.dom.detach(body);
            page.dom.add(html, other);
        }
        assert!(page.restructure(&parents(&[html])).is_err(), "another body (before the first: {before})");
    }
}

/// The body or the html element kept from scrolling and let scroll again, as a site does under a menu or a dialog: the
/// viewport's overflow taken again in place (which of the two it is of, the other's box with its own), as the same DOM
/// compiled again takes it; an iframe that never scrolls never does.
#[test]
fn an_overflow_of_the_html_element_or_the_body_reaches_the_viewport_in_place() {
    use lilyframe_compiler::ui::UiOverflow;
    let seen = |page: &CompiledPage| {
        let top = page.tree[page.root.unwrap()].parent.unwrap();
        (page.viewport.as_ref().unwrap().overflow, page.tree[top].style.overflow, records(page), canvas_of(page))
    };
    let steps = [
        ("b", Some("overflow: hidden")),
        ("b", Some("overflow: hidden; background: teal")),
        // The html element's takes the place of the body's, whose box then clips on its own.
        ("h", Some("overflow-y: scroll")),
        ("b", Some("overflow: clip")),
        ("h", None),
        ("b", None),
        ("h", Some("overflow: hidden; background: #123")),
        ("h", Some("background: #123")),
        ("b", Some("overflow: hidden scroll")),
        // The html element's gutter, never the body's.
        ("h", Some("scrollbar-gutter: stable")),
        ("b", Some("overflow: hidden; scrollbar-gutter: stable both-edges")),
        ("h", Some("scrollbar-gutter: stable both-edges; overflow: auto")),
        ("b", None),
        ("h", None),
    ];
    let mut page = canvas_page("", "dark");
    let start = seen(&page);
    for (element, style) in steps {
        let changes = noted(&mut page.dom, element, "style", style);
        let before = seen(&page).1;
        let r = page.restructure(&changes).unwrap_or_else(|why| panic!("#{element} {style:?}: compiled again ({why})"));
        let top = page.tree[page.root.unwrap()].parent.unwrap();
        let now = seen(&page);
        assert_eq!(now, seen(&windowed(page.dom.clone())), "#{element} {style:?}");
        assert!(now.1 == before || r.patched.contains(&top), "#{element} {style:?}: the viewport's node is sent again");
    }
    assert_eq!(seen(&page), start);
    // An image on the body stays where it is.
    let mut page = canvas_page("", "pic");
    let changes = noted(&mut page.dom, "b", "style", Some("overflow: hidden"));
    page.restructure(&changes).expect("in place");
    assert_eq!(seen(&page), seen(&windowed(page.dom.clone())));
    // `scrolling=no`.
    let mut page = compile_dom(canvas_page("", "dark").dom, options());
    let top = lilyframe_compiler::site::viewport_root_in(&mut page, 0, true).unwrap();
    for style in [Some("overflow: scroll"), None] {
        let changes = noted(&mut page.dom, "b", "style", style);
        page.restructure(&changes).expect("in place");
        assert_eq!(page.tree[top].style.overflow, UiOverflow::Hidden, "{style:?}");
    }
}

#[test]
fn keyframes_added_alone_restyle_the_elements_animated_with_them() {
    // @keyframes alone in a new sheet (VS Code's menus add theirs so): the elements whose animation names them, through
    // a rule of another sheet or their style attribute, restyled, not the page; through var() too (the rule's subjects:
    // its var() may name them, on its own elements only).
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
    let restyled = same_restyled(&through_var, add("@keyframes turn { from { opacity: 0 } }"));
    assert!(restyled <= 2, "{restyled} elements restyled for @keyframes a rule may name through var()");
    // VS Code's: the name as it is, the duration through var().
    let vs_code = format!("<style>.menu > .scroll {{ animation: fade var(--duration) ease-out }}</style><div class=menu><div class=scroll>m</div></div>{many}");
    let restyled = same_restyled(&vs_code, add("@keyframes fade { from { opacity: 0 } }"));
    assert!(restyled <= 2, "{restyled} elements restyled for VS Code's menu @keyframes");
    // A theme's :root rule: the root element, and what inherits its custom properties as they change.
    let themed = format!("<style>p {{ color: var(--fg, black) }}</style>{many}");
    same(&themed, add(":root { --fg: red }"));
    let restyled = same_restyled(&many, add(":root { margin-top: 1px }"));
    assert!(restyled <= 2, "{restyled} elements restyled for a :root rule that sets nothing inherited");
    // A rule whose subject names nothing, under a compound that does (VS Code's menu sheet has
    // `.context-view.monaco-menu-container .monaco-action-bar.vertical :focus`): what is under that compound's elements,
    // not the page; after a sibling combinator, the page as before.
    let bar = format!("<div class=bar><span>a</span><b>b</b></div>{many}");
    let restyled = same(&bar, add(".bar > * { padding: 2px } .menu .bar :focus { color: red }"));
    assert!(restyled < 12, "{restyled} nodes restyled for rules under .bar");
    same(&bar, add(".bar + * { margin: 3px }"));
}

/// A sheet whose rules name an attribute alone (a banner's, `[class*=banner]`), whose fonts are its own (a consent
/// box's), or a shadow tree's whose keyframes its host is animated with: what they are about restyled, not the page.
#[test]
fn a_sheet_added_restyles_what_its_attributes_and_its_fonts_name() {
    let add = |css: &'static str| {
        move |dom: &mut Dom| {
            let head = dom.find(DOCUMENT, "head").unwrap();
            let style = element(dom, "style", &[], None);
            dom[style].text = Some(css.into());
            dom.add(head, style);
            DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }
        }
    };
    let many = "<p class=plain>p</p>".repeat(30);
    let body = format!("<div class='my-banner big'>b</div><div data-Kind=shop><i>s</i></div><input disabled>{many}");
    for (css, most) in [
        ("[class*=banner] { padding: 3px } [class^=other] { color: red }", 1),
        ("[data-kind] { margin: 2px } [DATA-KIND=shop] > :first-child { color: teal } [data-none] { color: red }", 2),
        (".gone [data-kind], [data-kind=none] *, [title] { color: red }", 0),
        (":not([data-kind], .plain)[class] { color: green }", 31),
        (":host { color: red } :host(.my-banner) > p { color: red }", 0),
    ] {
        let restyled = same_restyled(&body, add(css));
        assert!(restyled <= most + 1, "{restyled} elements restyled for {css} (the head, whose child is new, among them)");
    }
    // An attribute taken away in the same batch as the rule naming it.
    same(&body, |dom| {
        let e = dom.find(DOCUMENT, "input").unwrap();
        let mut changes = DomChanges::default();
        changes.attributes.insert(e);
        changes.note_previous(e, "disabled", Some(""));
        dom[e].attributes.retain(|(n, _)| n != "disabled");
        let mut added = add("[disabled] { width: 40px }")(dom);
        (added.attributes, added.previous) = (changes.attributes, changes.previous);
        added
    });
    // Fonts: a family some name, one a generated box has, one named through var(), one no one does.
    let fonts = format!(
        "<style>.a {{ font-family: 'Shop Sans', serif }} .b::before {{ content: 'x'; font: 12px \"Shop Icons\" }} .c {{ --f: Shop Sans; font-family: var(--f) }}
         .d::after {{ content: 'y'; font-family: var(--g) }}</style>
         <div class=a>a <em>b</em></div><div class=b>b</div><div class=c>c</div><div class=d>d</div>
         <svg id=s width=60 height=20><text y=12 font-family='Shop Sans'>t</text></svg>{many}"
    );
    // (The head, the svg with a text and the element whose generated box may name any family, whatever the font.)
    for (family, most) in [("Shop Sans", 6), ("shop icons", 4), ("Other", 3)] {
        let css = format!("@font-face {{ font-family: '{family}'; src: url(shop.woff2) }}");
        let css: &'static str = Box::leak(css.into_boxed_str());
        let restyled = same_restyled(&fonts, add(css));
        assert!(restyled <= most, "{restyled} elements restyled for the fonts of {family}");
    }
    let all = "<style>body { font-family: Shop Sans } p { font-family: serif }</style><div>a</div><p>b</p>";
    same(all, add("@font-face { font-family: Shop Sans; src: url(shop.woff2) }"));
}

#[test]
fn hovers_after_a_style_sheet_changed_match_the_state_rules_kept_and_those_added() {
    // A page hovered (its elements' state rules found), then a sheet put before its others (the state index renumbered)
    // with hover rules of its own: the next hovers restyle as the same page compiled with that sheet does.
    let body = "<p id=p class=x>hover me</p><div id=d class=k>under <em>em</em></div><ul class=list><li id=li>a</li></ul>";
    let mut page = page_of(body);
    let hover = |page: &mut CompiledPage, name: Option<&str>| {
        let n = name.map(|name| {
            let e = id(&page.dom, name);
            page.element_nodes().expect("a page kept for its states").of(e)
        });
        page.apply_states(n, None, None, false);
    };
    for name in ["p", "d", "li"] {
        hover(&mut page, Some(name));
    }
    hover(&mut page, None);
    let head = page.dom.find(DOCUMENT, "head").unwrap();
    let style = element(&mut page.dom, "style", &[], None);
    page.dom[style].text = Some(".x:hover { letter-spacing: 3px } .k:hover em { color: teal } li:hover { padding: 2px }".into());
    let first = page.dom[head].children[0];
    page.dom.insert_before(head, style, Some(first));
    page.restructure(&DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }).unwrap();
    let mut fresh = compile_dom(page.dom.clone(), options());
    for name in [Some("p"), Some("d"), Some("li"), None, Some("p")] {
        hover(&mut page, name);
        hover(&mut fresh, name);
        assert!(records(&page) == records(&fresh), "hovering {name:?} after the sheet");
    }
    // And the sheet taken out again: the hover rules it had go with it.
    page.dom.detach(style);
    page.restructure(&DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }).unwrap();
    let mut fresh = compile_dom(page.dom.clone(), options());
    for name in [Some("p"), Some("d"), None] {
        hover(&mut page, name);
        hover(&mut fresh, name);
        assert!(records(&page) == records(&fresh), "hovering {name:?} once the sheet is gone");
    }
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
fn compacting_reordered_rows_keeps_their_children_and_text() {
    let rows = (0..160).map(|i| format!("<div id=r{i}><b id=b{i}>line {i}</b></div>")).collect::<String>();
    let mut page = page_of(&format!("<div id=list>{rows}</div><p>after</p>"));
    let list = id(&page.dom, "list");
    let children = page.dom[list].children.clone();
    for (i, &row) in children.iter().enumerate() {
        if i % 3 == 1 {
            page.dom.detach(row);
        }
    }
    page.dom.insert_before(list, children[159], Some(children[0]));
    let change = page.restructure(&parents(&[list])).expect("remove and reorder");
    assert!(change.remap.is_some());
    assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())));
    let changes = noted(&mut page.dom, "b159", "class", Some("big"));
    page.restructure(&changes).expect("change a moved row");
    assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())));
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

/// A style sheet added, taken out and added again, as VS Code does with each submenu's: the page takes again the cascade
/// it had for the same sheets (its rule indexes and invalidation sets with it: `Compilation::reload_sheets`), and is at
/// each step the same DOM compiled again, hovered or not. A linked sheet's file is read once.
#[test]
fn a_style_sheet_added_taken_out_and_added_again_takes_its_cascade_again() {
    let seed = std::rc::Rc::new(std::cell::RefCell::new(Default::default()));
    let reads = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = reads.clone();
    let seeded = CompileOptions {
        cascade_seed: Some(seed.clone()),
        keep_compilation: true,
        load_stylesheet: Some(std::rc::Rc::new(move |href: &str| {
            counted.set(counted.get() + 1);
            (href == "linked.css").then(|| ".linked { margin-left: 7px }".to_string())
        })),
        ..options()
    };
    let unseeded = || CompileOptions { load_stylesheet: Some(std::rc::Rc::new(|href: &str| (href == "linked.css").then(|| ".linked { margin-left: 7px }".to_string()))), ..options() };
    let body = "<p id=p class='x linked'>hover me</p><div id=d class=k>under <em>em</em></div><ul class=list><li id=li class=item>a</li><li class=item>b</li></ul>";
    let text = format!("<!doctype html><html><head>{CSS}<link rel=stylesheet href=linked.css></head><body>{body}</body></html>");
    let mut page = compile_dom(html::parse_with(&text, false, true), seeded);
    let hover = |page: &mut CompiledPage, name: Option<&str>| {
        let n = name.map(|name| {
            let e = id(&page.dom, name);
            page.element_nodes().expect("a page kept for its states").of(e)
        });
        page.apply_states(n, None, None, false);
    };
    let head = page.dom.find(DOCUMENT, "head").unwrap();
    let sheet = |dom: &mut Dom, css: &str| {
        let style = element(dom, "style", &[], None);
        dom[style].text = Some(css.into());
        style
    };
    let menu = sheet(&mut page.dom, ".item { padding: 4px } .item:hover { color: teal } .k em { font-weight: bold } @keyframes fade { from { opacity: 0 } }");
    let other = sheet(&mut page.dom, ".x { letter-spacing: 2px } .k:hover em { color: olive }");
    let changed = || DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() };
    // (in the document?, the sheet, how many cascades taken again by then)
    let steps = [(true, menu, 0), (false, menu, 1), (true, menu, 2), (true, other, 2), (false, other, 3), (false, menu, 4), (true, other, 4), (true, menu, 4)];
    for (i, &(put, style, again)) in steps.iter().enumerate() {
        if put {
            page.dom.add(head, style);
        } else {
            page.dom.detach(style);
        }
        page.restructure(&changed()).unwrap_or_else(|why| panic!("step {i} not compiled in place: {why}"));
        assert_eq!(page.cascades_taken_again(), again, "step {i}");
        let mut fresh = compile_dom(page.dom.clone(), unseeded());
        assert!(records(&page) == records(&fresh), "step {i}: as the same DOM compiled again");
        for name in [Some("li"), Some("d"), Some("p"), None] {
            hover(&mut page, name);
            hover(&mut fresh, name);
            assert!(records(&page) == records(&fresh), "step {i}: hovering {name:?}");
        }
    }
    // The linked sheet: read by the first compilation, and never again by the eight changes.
    assert_eq!(reads.get(), 1, "the linked sheet read once");
}

/// A positional rule under a compound that names its ancestor (VS Code's `.monaco-hover.history-item-hover
/// .history-item-hover-container div:nth-of-type(3):nth-last-of-type(2) > p`) reaches the elements with such an ancestor
/// only: a child added elsewhere restyles none of its siblings' subtrees (every such element's, before: the whole workbench at
/// each tooltip), and one added under that ancestor still restyles what the rule is about.
#[test]
fn a_positional_rule_under_a_named_ancestor_reaches_only_what_is_under_it() {
    // (Description lists: the page's own rules, above, reach every div after a `.sib` and the list items by their place.)
    let rule = "<style>.history .list dd:nth-of-type(3):nth-last-of-type(2) > p { color: purple } .scoped section:last-child { margin: 3px }</style>";
    let deep = "<dd><p>a <b>b</b></p><p>c</p><em>d</em></dd>".repeat(3);
    let body = format!("{rule}<dl id=elsewhere>{deep}</dl><section class=history><dl id=list class=list>{deep}</dl></section><article class=scoped><nav id=in><section>s</section></nav></article>");
    // Elsewhere: the new child and its parent, not the three divs that stay with all that is under them.
    let restyled = same_restyled(&body, |dom| {
        let parent = id(dom, "elsewhere");
        let new = element(dom, "dd", &[], Some("new"));
        dom.add(parent, new);
        parents(&[parent])
    });
    assert!(restyled <= 3, "{restyled} elements restyled for a child added away from the rule's ancestor");
    // Under the ancestor: the divs the rule may now match otherwise, with their paragraphs.
    for n in 0..3 {
        same(&body, |dom| {
            let parent = id(dom, "list");
            for _ in 0..=n {
                let new = element(dom, "dd", &[], None);
                let p = element(dom, "p", &[], Some("in a new item"));
                dom.add(new, p);
                dom.add(parent, new);
            }
            parents(&[parent])
        });
        same(&body, |dom| {
            let parent = id(dom, "list");
            for _ in 0..=n {
                let last = *dom[parent].children.last().unwrap();
                dom.detach(last);
            }
            parents(&[parent])
        });
    }
    // The subject itself positional, under a named ancestor.
    same(&body, |dom| {
        let parent = id(dom, "in");
        let new = element(dom, "section", &[], Some("last now"));
        dom.add(parent, new);
        parents(&[parent])
    });
}

/// An element a script made with what is in it and put in the page in one batch (a hover, a menu: its own children
/// changed too, and it is not drawn yet) is built with its parent's new children: nothing else of the page is restyled.
#[test]
fn an_element_made_and_put_in_the_page_in_one_batch_restyles_no_more_than_its_parents_new_child() {
    // (No div: the page's own rules, above, reach every div after a `.sib`.)
    let deep = "<section><article><p>a</p><p>b</p></article><span>c</span></section>".repeat(4);
    let body = format!("<main id=root>{deep}<nav id=host><p>stays</p></nav></main>");
    // (Put under the element that holds everything, as VS Code appends its hovers to its workbench: from its nearest
    // drawn ancestor down, the whole page was built again.)
    let restyled = same_restyled(&body, |dom| {
        let host = id(dom, "root");
        let hover = element(dom, "aside", &[("class", "x")], None);
        let inner = element(dom, "nav", &[], None);
        let text = element(dom, "span", &[], Some("tooltip"));
        dom.add(inner, text);
        dom.add(hover, inner);
        dom.add(host, hover);
        // (As the bridge's records say it: the new elements' children changed too.)
        parents(&[host, hover, inner])
    });
    assert!(restyled <= 2, "{restyled} elements restyled for a subtree put in the page");
    // The same, the new subtree's root given a class in the batch too.
    same(&body, |dom| {
        let host = id(dom, "host");
        let hover = element(dom, "aside", &[], None);
        let inner = element(dom, "p", &[], Some("tooltip"));
        dom.add(hover, inner);
        dom.add(host, hover);
        dom[hover].set_attr("class", "wide".into());
        DomChanges { parents: [host, hover].into_iter().collect(), attributes: [hover].into_iter().collect(), ..Default::default() }
    });
}

/// An element not drawn until now, shown (VS Code's context view, a child of its workbench kept hidden between two
/// menus): built as its parent's child, with the children after it a sibling combinator reaches, not with all that is
/// drawn beside it.
#[test]
fn an_element_not_drawn_until_now_is_built_without_what_is_drawn_beside_it() {
    // (No div: the page's own rules, above, reach every div after a `.sib`.)
    let deep = "<section><article><p>a</p><p>b</p></article><span>c</span></section>".repeat(4);
    let rule = "<style>.view { display: none } .view.shown { display: block } .view.shown + nav > p { color: purple } .view.shown ~ footer em { font-style: normal }</style>";
    let body = format!("{rule}<main id=root>{deep}<aside id=view class=view><p id=inner>kept</p></aside><nav><p>after</p></nav><footer><em>e</em></footer></main>");
    // Shown, and given children in the same batch: its parent, the nav and the footer after it with what is in them.
    let restyled = same_restyled(&body, |dom| {
        let view = set(dom, "view", "class", Some("view shown"));
        let inner = element(dom, "nav", &[], None);
        let text = element(dom, "span", &[], Some("menu"));
        dom.add(inner, text);
        dom.add(view, inner);
        DomChanges { parents: [view, inner].into_iter().collect(), attributes: [view].into_iter().collect(), ..Default::default() }
    });
    assert!(restyled <= 6, "{restyled} elements restyled for a hidden element shown");
    // Shown, nothing else.
    let restyled = same_restyled(&body, |dom| attributes(&[set(dom, "view", "class", Some("view shown"))]));
    assert!(restyled <= 6, "{restyled} elements restyled for a hidden element shown as it is");
    // Something changed under it while it stays hidden: nothing of the page's sections.
    let restyled = same_restyled(&body, |dom| attributes(&[set(dom, "inner", "class", Some("x"))]));
    assert!(restyled <= 6, "{restyled} elements restyled for a change in what is not drawn");
    let restyled = same_restyled(&body, |dom| {
        let inner = id(dom, "inner");
        let more = element(dom, "em", &[], Some("more"));
        dom.add(inner, more);
        parents(&[inner])
    });
    assert!(restyled <= 6, "{restyled} elements restyled for a child added in what is not drawn");
    // Hidden again.
    let shown = body.replace("class=view>", "class='view shown'>");
    same(&shown, |dom| attributes(&[set(dom, "view", "class", Some("view"))]));
    // The first of its parent's children, and the last; under an element drawn by nothing either.
    for at in ["<main id=root><aside id=view class=view>v</aside><nav><p>after</p></nav><footer><em>e</em></footer></main>", "<main id=root><nav><p>before</p></nav><aside id=view class=view>v</aside></main>", "<main id=root><p>p</p><section class=view><aside id=view>v</aside></section><nav><p>after</p></nav></main>"] {
        let body = format!("{rule}{at}");
        same(&body, |dom| attributes(&[set(dom, "view", "class", Some("view shown"))]));
        same(&body, |dom| {
            let view = set(dom, "view", "class", Some("view shown"));
            dom[view].set_attr("style", "color: teal".into());
            let new = element(dom, "p", &[], Some("new"));
            dom.add(view, new);
            DomChanges { parents: [view].into_iter().collect(), attributes: [view].into_iter().collect(), ..Default::default() }
        });
    }
}

/// An element with no node of its own that its ancestor's node draws (a shape of an inline SVG, an option of a list
/// box): a change of it, or of a rule about it, builds that ancestor again.
#[test]
fn an_element_drawn_by_its_ancestors_node_builds_that_one_again_when_it_changes() {
    let add = |css: &'static str| {
        move |dom: &mut Dom| {
            let head = dom.find(DOCUMENT, "head").unwrap();
            let style = element(dom, "style", &[], None);
            dom[style].text = Some(css.into());
            dom.add(head, style);
            DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }
        }
    };
    let body = "<p>before</p><svg width=40 height=20 viewBox='0 0 40 20'><g id=g><rect id=r class=shape x=2 y=2 width=10 height=10 fill=red /></g></svg>\
        <select size=3><option id=o>one</option><option>two</option></select><p>after</p>";
    same(body, |dom| attributes(&[set(dom, "r", "fill", Some("blue"))]));
    same(body, |dom| attributes(&[set(dom, "r", "width", Some("30"))]));
    same(body, |dom| attributes(&[set(dom, "g", "transform", Some("translate(5 0)"))]));
    same(body, |dom| {
        let g = id(dom, "g");
        let more = element(dom, "circle", &[("cx", "30"), ("cy", "10"), ("r", "6"), ("fill", "green")], None);
        dom.add(g, more);
        parents(&[g])
    });
    same(body, |dom| attributes(&[set(dom, "o", "selected", Some(""))]));
    same(body, |dom| {
        let o = id(dom, "o");
        let text = dom[o].children[0];
        dom[text].text = Some("another".into());
        parents(&[o])
    });
    same(body, add("rect { fill: teal }"));
    same(body, add(".shape { fill: teal; stroke: black }"));
    same(body, add("svg g rect { fill: teal }"));
    same(body, add("option { color: maroon; font-style: italic }"));
}

/// What an inline svg holds, changed by a script at each frame (a gauge, an animated icon): the picture made again as
/// the page compiled again makes it, whatever rules reach the elements in it, and once more after each change.
#[test]
fn a_shape_of_an_inline_svg_changed_gives_the_picture_the_page_compiled_again_gives() {
    let css = "<style>
        .on path { stroke: red }
        .on ~ circle { fill: lime }
        circle[r='9'] { stroke-width: 3 }
        g[transform] > rect { fill: gold }
        svg[data-big] .dot { fill: navy }
        .dot { fill: gray }
        .spin { animation: spin 1s infinite }
        @keyframes spin { to { opacity: 0 } }
        </style>";
    let body = format!(
        "{css}<p>before</p><svg id=s width=40 height=20 viewBox='0 0 40 20'><defs><clipPath id=c><path id=cp d='M0 0H9V9Z'/></clipPath></defs>\
         <g id=g><path id=p d='M0 0L9 9'/><rect id=r width=10 height=10 clip-path='url(#c)' /></g><circle id=k class=dot cx=3 cy=3 r=3 />\
         <svg id=in x=1 y=1 width=5 height=5><path id=q d='M1 1H4'/></svg></svg><p>after</p>"
    );
    for (name, attr, value) in [
        ("p", "d", Some("M1 1L8 8")),
        ("cp", "d", Some("M0 0H5V5Z")),
        ("q", "d", Some("M1 1V4")),
        ("q", "stroke-dashoffset", Some("12")),
        ("g", "class", Some("on")),
        ("g", "transform", Some("rotate(4)")),
        ("k", "r", Some("9")),
        ("k", "class", Some("spin")),
        ("k", "style", Some("fill: teal; opacity: .5")),
        ("k", "style", Some("animation: spin 2s")),
        ("r", "clip-path", None),
        ("r", "id", Some("other")),
        ("c", "id", Some("d")),
        ("s", "viewBox", Some("0 0 20 10")),
        ("s", "data-big", Some("")),
        ("s", "width", Some("80")),
        ("s", "class", Some("on")),
        ("in", "width", Some("9")),
        ("in", "lang", Some("fr")),
    ] {
        same(&body, |dom| noted(dom, name, attr, value));
    }
    // One change after the other in the same page, some together.
    let mut page = page_of(&body);
    for step in 0..12 {
        let mut changes = noted(&mut page.dom, "p", "d", Some(&format!("M{step} 0L9 9")));
        for (name, attr, value) in [
            ("g", "class", (step % 3 == 0).then_some("on")),
            ("g", "transform", (step % 4 == 1).then_some("scale(2)")),
            ("k", "r", Some(if step % 2 == 0 { "9" } else { "3" })),
        ] {
            let e = id(&page.dom, name);
            changes.note_previous(e, attr, page.dom[e].attr(attr));
            changes.attributes.insert(set(&mut page.dom, name, attr, value));
        }
        page.restructure(&changes).unwrap_or_else(|why| panic!("step {step} not compiled in place: {why}"));
        let fresh = compile_dom(page.dom.clone(), options());
        for (a, b) in records(&page).iter().zip(&records(&fresh)) {
            assert!(a == b, "step {step}: {}\n{}", String::from_utf8_lossy(a), String::from_utf8_lossy(b));
        }
    }
}

/// A style sheet added whose rules name a type under a named ancestor (the sheet VS Code's terminal adds:
/// `.xterm-rows span`): the elements of that type under such an ancestor, not every one of the page.
#[test]
fn a_rule_added_naming_a_type_under_a_named_ancestor_restyles_only_what_is_under_that_one() {
    let add = |css: &'static str| {
        move |dom: &mut Dom| {
            let head = dom.find(DOCUMENT, "head").unwrap();
            let style = element(dom, "style", &[], None);
            dom[style].text = Some(css.into());
            dom.add(head, style);
            DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }
        }
    };
    let spans = "<p><span>s</span> <em>e</em></p>".repeat(20);
    // (Spans before the ancestor and after it.)
    let body = format!("<section>{spans}</section><article class=term><p><span class=b>in</span> <em>e</em></p><nav id=rows><span>too</span><em>last</em></nav></article><section>{spans}</section>");
    let restyled = same_restyled(&body, add(".term span { color: orange } .term > nav span:not(.x) { font-weight: bold }"));
    assert!(restyled <= 5, "{restyled} elements restyled for a rule about the spans under one element");
    // A subject named by its type and a class: the elements of that class, not all of that type.
    let restyled = same_restyled(&body, add("span.b { color: orange }"));
    assert!(restyled <= 3, "{restyled} elements restyled for a rule about the spans of a class");
    // By an id, after a sibling of the ancestor's child, a child of the ancestor itself, the root.
    for css in [
        "#rows span { color: orange }",
        ".term p ~ nav em { color: orange }",
        ".term > p { margin-left: 3px }",
        ":root em { letter-spacing: 1px }",
        "article.term span.b { color: orange } nav#rows > em { color: teal }",
        "section span { color: orange }",
    ] {
        same(&body, add(css));
    }
    // A sheet of such rules taken out.
    let with = format!("<style id=extra>.term span {{ color: orange }} #rows em {{ color: teal }}</style>{body}");
    let restyled = same_restyled(&with, |dom| {
        let style = id(dom, "extra");
        let parent = dom[style].parent.unwrap();
        dom.detach(style);
        DomChanges { sheets: true, parents: [parent].into_iter().collect(), ..Default::default() }
    });
    assert!(restyled <= 6, "{restyled} elements restyled for such a sheet taken out");
}

/// A style sheet added with the new elements its rules are about, in one batch (each menu of VS Code): those are built
/// as their parent's new children, not the whole of what their nearest drawn ancestor holds.
#[test]
fn a_rule_added_with_the_new_elements_it_is_about_builds_no_more_than_those() {
    let deep = "<section><article><p>a</p><p>b</p></article><span>c</span></section>".repeat(4);
    let body = format!("<main id=root>{deep}</main>");
    let restyled = same_restyled(&body, |dom| {
        let head = dom.find(DOCUMENT, "head").unwrap();
        let style = element(dom, "style", &[], None);
        dom[style].text = Some(".menu-view { color: teal } .menu-view > .scroll { padding: 2px } .menu-view :focus { outline: 0 }".into());
        dom.add(head, style);
        let root = id(dom, "root");
        let view = element(dom, "aside", &[("class", "menu-view")], None);
        let scroll = element(dom, "nav", &[("class", "scroll")], Some("item"));
        dom.add(view, scroll);
        dom.add(root, view);
        DomChanges { sheets: true, parents: [head, root, view].into_iter().collect(), ..Default::default() }
    });
    assert!(restyled <= 3, "{restyled} elements restyled for a menu and its sheet put in the page");
}

/// The seed shared with another compilation (a page compiled beside this one, FrogLight's start-up snapshot): what
/// it says by then is not what it said of this page's cascade. A cascade set aside with the other page's rules was
/// taken again with them: styles of the other page, then an index past the rules' end (the audit of 2026-11-25, S1).
#[test]
fn a_cascade_set_aside_is_kept_with_what_the_seed_said_of_it_when_it_was_made() {
    let seed = std::rc::Rc::new(std::cell::RefCell::new(Default::default()));
    let seeded = || CompileOptions { cascade_seed: Some(seed.clone()), keep_compilation: true, ..options() };
    let rules: String = (0..400).map(|i| format!(".r{i} {{ margin-left: {i}px }} ")).collect();
    let body = "<p id=p class='x r3'>hover me</p><div id=d class='k r7'>under <em class=r9>em</em></div>";
    let text = format!("<!doctype html><html><head>{CSS}<style>{rules}</style></head><body>{body}</body></html>");
    let mut page = compile_dom(html::parse_with(&text, false, true), seeded());
    // The other page, its sheets others, compiled from the same seed between this one's changes.
    let beside = |n: usize| {
        let other = format!("<!doctype html><html><head><style>.q{n} {{ color: red }} p:hover {{ color: blue }}</style></head><body><p class=q{n}>q</p></body></html>");
        compile_dom(html::parse_with(&other, false, true), seeded());
    };
    let head = page.dom.find(DOCUMENT, "head").unwrap();
    let style = element(&mut page.dom, "style", &[], None);
    page.dom[style].text = Some(".x { letter-spacing: 2px } .r3 { color: teal } .k:hover em { color: olive }".into());
    let changed = || DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() };
    for step in 0..8 {
        beside(step);
        match step % 4 {
            0 | 2 => page.dom.add(head, style),
            1 => page.dom.detach(style),
            _ => {
                page.dom.detach(style);
                page.dom[style].text = Some(format!(".x {{ letter-spacing: {step}px }} .r7 {{ color: maroon }}"));
            }
        }
        page.restructure(&changed()).unwrap_or_else(|why| panic!("step {step} not compiled in place: {why}"));
        let mut fresh = compile_dom(page.dom.clone(), CompileOptions { keep_compilation: true, ..options() });
        assert!(records(&page) == records(&fresh), "step {step}: as the same DOM compiled again");
        for name in [Some("d"), Some("p"), None] {
            let hover = |page: &mut CompiledPage| {
                let n = name.map(|name| page.element_nodes().expect("a page kept for its states").of(id(&page.dom, name)));
                page.apply_states(n, None, None, false);
            };
            hover(&mut page);
            hover(&mut fresh);
            assert!(records(&page) == records(&fresh), "step {step}: hovering {name:?}");
        }
    }
    assert!(page.cascades_taken_again() >= 2, "cascades taken again: {}", page.cascades_taken_again());
}

/// What a cascade set aside is taken again for: the same sheets with the same media attributes, at the same
/// viewport; its elements' reach in states found again (the elements may be others by then); no more than a few kept;
/// a linked sheet whose link left the document forgotten (the audit of 2026-11-25: its surviving mutants, S2, S3).
#[test]
fn a_cascade_is_taken_again_only_for_the_same_sheets_media_and_viewport() {
    let seed = std::rc::Rc::new(std::cell::RefCell::new(Default::default()));
    let reads = std::rc::Rc::new(std::cell::Cell::new(0));
    let counted = reads.clone();
    let seeded = CompileOptions {
        cascade_seed: Some(seed.clone()),
        keep_compilation: true,
        load_stylesheet: Some(std::rc::Rc::new(move |href: &str| {
            counted.set(counted.get() + 1);
            href.starts_with("linked.css").then(|| ".linked { margin-left: 7px }".to_string())
        })),
        ..options()
    };
    let unseeded = |width: f64| CompileOptions {
        keep_compilation: true,
        viewport_width: width,
        load_stylesheet: Some(std::rc::Rc::new(|href: &str| href.starts_with("linked.css").then(|| ".linked { margin-left: 7px }".to_string()))),
        ..options()
    };
    // (The section: no rule of the sheet is about it, so nothing but a hover asks what its state reaches.)
    let body = "<p id=p class='x linked'>hover me</p><div id=d class=k>under <em>em</em></div><section id=s>in <em>em</em></section>";
    let text = format!("<!doctype html><html><head>{CSS}<link id=link rel=stylesheet href=linked.css></head><body>{body}</body></html>");
    let mut page = compile_dom(html::parse_with(&text, false, true), seeded);
    let head = page.dom.find(DOCUMENT, "head").unwrap();
    let changed = || DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() };
    let hover = |page: &mut CompiledPage, name: Option<&str>| {
        let n = name.map(|name| page.element_nodes().expect("a page kept for its states").of(id(&page.dom, name)));
        page.apply_states(n, None, None, false);
    };
    let check = |page: &mut CompiledPage, width: f64, what: &str| {
        let mut fresh = compile_dom(page.dom.clone(), unseeded(width));
        assert!(records(page) == records(&fresh), "{what}: as the same DOM compiled again");
        for name in [Some("s"), Some("d"), Some("p"), None] {
            hover(page, name);
            hover(&mut fresh, name);
            assert!(records(page) == records(&fresh), "{what}: hovering {name:?}");
        }
    };
    let style = element(&mut page.dom, "style", &[], None);
    page.dom[style].text = Some(".x { letter-spacing: 2px } .m:hover em { color: olive } @media (max-width: 500px) { .k { padding-left: 9px } }".into());
    // Its media attribute: the sheet added, taken out, added again for wider windows only.
    page.dom.add(head, style);
    page.restructure(&changed()).unwrap();
    check(&mut page, 800.0, "added");
    page.dom.detach(style);
    page.restructure(&changed()).unwrap();
    check(&mut page, 800.0, "taken out");
    page.dom[style].set_attr("media", "(min-width: 5000px)".into());
    page.dom.add(head, style);
    page.restructure(&changed()).unwrap();
    check(&mut page, 800.0, "added for wider windows only");
    page.dom.detach(style);
    page.dom[style].remove_attr("media");
    page.restructure(&changed()).unwrap();
    // The elements' reach in states: the section hovered with the sheet (reaching nothing), the sheet taken out, the
    // section given the class the sheet's hover rule names, the sheet added again.
    page.dom.add(head, style);
    page.restructure(&changed()).unwrap();
    check(&mut page, 800.0, "added again");
    page.dom.detach(style);
    page.restructure(&changed()).unwrap();
    let s = set(&mut page.dom, "s", "class", Some("m"));
    page.restructure(&attributes(&[s])).unwrap();
    page.dom.add(head, style);
    page.restructure(&changed()).unwrap();
    check(&mut page, 800.0, "added again, the section of the class its hover rule names");
    // The viewport: the sheet taken out, the window narrowed, the sheet added again.
    page.dom.detach(style);
    page.restructure(&changed()).unwrap();
    page.resize(400.0, 600.0);
    page.dom.add(head, style);
    page.restructure(&changed()).unwrap();
    check(&mut page, 400.0, "added again in a narrower window");
    page.resize(800.0, 600.0);
    check(&mut page, 800.0, "the window wide again");
    // No more than a few cascades kept.
    for n in 0..9 {
        page.dom.detach(style);
        page.dom[style].text = Some(format!(".x {{ letter-spacing: {n}px }}"));
        page.restructure(&changed()).unwrap();
        page.dom.add(head, style);
        page.restructure(&changed()).unwrap();
    }
    check(&mut page, 800.0, "after nine other sheets");
    assert!(page.cascades_set_aside() <= 4, "{} cascades kept", page.cascades_set_aside());
    // The linked sheet under other addresses in turn, then the first again: read each time its link names it anew.
    let before = reads.get();
    for href in ["linked.css?1", "linked.css?2", "linked.css?1"] {
        set(&mut page.dom, "link", "href", Some(href));
        page.restructure(&DomChanges { sheets: true, ..Default::default() }).unwrap();
        check(&mut page, 800.0, href);
    }
    assert_eq!(reads.get() - before, 3, "a linked sheet no longer linked is forgotten");
}

#[test]
fn a_list_whose_numbers_nothing_shows_leaves_a_change_of_children_what_it_reaches() {
    // VS Code's workbench: its action bars are lists (a list-item counter each) whose items show no number. Once the
    // page had been compiled whole with them, each tooltip and each menu put in the workbench built all of it again.
    let parts = "<section id=w><ul class=bar><li>a</li><li>b</li></ul><article class=part><p>one</p><p>two</p></article></section><footer>after</footer>";
    let restyled = same_restyled(parts, |dom| {
        let w = id(dom, "w");
        let menu = element(dom, "nav", &[("class", "menu")], None);
        let item = element(dom, "span", &[("class", "x")], Some("item"));
        dom.add(menu, item);
        dom.add(w, menu);
        parents(&[w])
    });
    assert_eq!(restyled, 1, "the workbench alone, with a list in it");
    // The batch saying of the menu and of its item that they changed too (made, filled and given their attributes in
    // the same batch: not drawn yet, built as children of the workbench).
    let restyled = same_restyled(parts, |dom| {
        let w = id(dom, "w");
        let menu = element(dom, "nav", &[("class", "menu")], None);
        let item = element(dom, "span", &[("class", "x")], Some("item"));
        dom.add(menu, item);
        dom.add(w, menu);
        DomChanges { parents: [w, menu].into_iter().collect(), attributes: [menu, item].into_iter().collect(), ..Default::default() }
    });
    assert_eq!(restyled, 1, "the workbench alone, the new elements said changed");
    // A counter that is stepped and never written: the same.
    let stepped = format!("<style>.part {{ counter-increment: parts }}</style>{parts}");
    let restyled = same_restyled(&stepped, |dom| {
        let w = id(dom, "w");
        let menu = element(dom, "nav", &[("class", "menu")], Some("menu"));
        dom.add(w, menu);
        parents(&[w])
    });
    assert_eq!(restyled, 1, "the workbench alone, with a counter nothing writes");
}

#[test]
fn a_number_that_is_shown_is_counted_after_the_children_that_stay() {
    // A marker's number: an item put after the others is numbered after them, which stay as they are (the list and its
    // new item alone are restyled: it goes on from the counters noted at the end of the item before it).
    const ITEM: &str = "display: list-item; list-style-type: decimal; margin-left: 40px";
    let numbered = format!("<section id=l><p style='{ITEM}'>one</p><p style='{ITEM}'>two</p></section><footer>after</footer>");
    let list_only = same_restyled(&numbered, |dom| {
        let l = id(dom, "l");
        let new = element(dom, "p", &[("style", ITEM)], Some("three"));
        dom.add(l, new);
        parents(&[l])
    });
    assert_eq!(list_only, 1, "the list, its items kept");
    // The last item taken out.
    same(&numbered, |dom| {
        let l = id(dom, "l");
        let last = *dom[l].children.last().unwrap();
        dom.detach(last);
        parents(&[l])
    });
    // A counter() in a content: the same.
    let counted = "<style>.num { counter-increment: n } .num::before { content: counter(n) '. ' }</style><section id=l><p class=num>one</p><p class=num>two</p></section><footer>after</footer>";
    let restyled = same_restyled(counted, |dom| {
        let l = id(dom, "l");
        let new = element(dom, "p", &[("class", "num")], Some("three"));
        dom.add(l, new);
        parents(&[l])
    });
    assert_eq!(restyled, 1, "the section, its lines kept");
    // An ordered list of the page's own, its new item made and said changed in the same batch.
    same("<ol id=o><li>one</li><li>two</li></ol><p>after</p>", |dom| {
        let o = id(dom, "o");
        let new = element(dom, "li", &[("class", "x")], Some("three"));
        dom.add(o, new);
        DomChanges { parents: [o, new].into_iter().collect(), attributes: [new].into_iter().collect(), ..Default::default() }
    });
}

#[test]
fn the_first_number_shown_by_a_change_has_the_page_compiled_again() {
    // The changes before it restyled what they reached without the numbers after them (nothing showed any): the page
    // is compiled again once, and from then on a change of children is restyled from its top.
    const WHY: &str = "a counter's value shown for the first time";
    let parts = "<style>.num { counter-increment: n } .num::before { content: counter(n) '. ' }</style><section id=w><ul class=bar><li>a</li></ul><p>text</p></section>";
    // An ordered list put in the page.
    let mut page = page_of(parts);
    let w = id(&page.dom, "w");
    let list = element(&mut page.dom, "ol", &[], None);
    let item = element(&mut page.dom, "li", &[], Some("first"));
    page.dom.add(list, item);
    page.dom.add(w, list);
    assert_eq!(page.restructure(&parents(&[w])).err(), Some(WHY));
    // A counter() in a content.
    let mut page = page_of(parts);
    let w = id(&page.dom, "w");
    let counted = element(&mut page.dom, "p", &[("class", "num")], Some("counted"));
    page.dom.add(w, counted);
    assert_eq!(page.restructure(&parents(&[w])).err(), Some(WHY));
    // A marker that becomes a number by a class (an attribute alone).
    let mut page = page_of("<style>.n > li { list-style-type: upper-roman }</style><ul id=u><li>a</li><li>b</li></ul>");
    let u = set(&mut page.dom, "u", "class", Some("n"));
    assert_eq!(page.restructure(&attributes(&[u])).err(), Some(WHY));
    // A list without a number put in the page: in place.
    same(parts, |dom| {
        let w = id(dom, "w");
        let list = element(dom, "ul", &[], None);
        let item = element(dom, "li", &[], Some("first"));
        dom.add(list, item);
        dom.add(w, list);
        parents(&[w])
    });
}

/// A page of its own style sheet (the shared CSS's rules left out: none uses counters) and a :hover rule, so that it
/// keeps its compilation.
fn counted_page(css: &str, body: &str) -> CompiledPage {
    let text = format!("<!doctype html><html><head><style>p:hover {{ color: red }} {css}</style></head><body>{body}</body></html>");
    compile_dom(html::parse_with(&text, false, true), options())
}

/// A change compiled in place, or the page compiled again whole when it cannot be (as the host does); then the page
/// against the same DOM compiled whole, node for node. Returns why it was compiled whole, if it was.
#[track_caller]
fn counted_step(page: &mut CompiledPage, changes: &DomChanges, what: &str) -> Option<&'static str> {
    let why = match page.restructure(changes) {
        Ok(_) => None,
        Err(why) => {
            *page = compile_dom(page.dom.clone(), options());
            Some(why)
        }
    };
    let fresh = records(&compile_dom(page.dom.clone(), options()));
    let here = records(page);
    if here != fresh {
        let a = lilyframe_compiler::record::node_section(&page.tree, page.root.unwrap());
        let b = lilyframe_compiler::record::node_section(&compile_dom(page.dom.clone(), options()).tree, page.root.unwrap());
        for line in lilyframe_compiler::record::describe_differences(&a, &b, 12) {
            eprintln!("differs ({what}): {line}");
        }
    }
    assert!(here == fresh, "{what}: in place ({why:?}) differs from compiled whole");
    why
}

#[test]
fn where_numbers_are_shown_a_change_counts_from_its_top_and_goes_on_as_long_as_a_number_after_it_moves() {
    // An item put first in a numbered list: the others numbered again, in place (the counter is shown nowhere after).
    let mut page = counted_page("", "<ol id=o><li>a</li><li>b</li></ol><p>after</p>");
    let o = id(&page.dom, "o");
    let first = page.dom[o].children[0];
    let z = element(&mut page.dom, "li", &[], Some("z"));
    page.dom.insert_before(o, z, Some(first));
    assert_eq!(counted_step(&mut page, &parents(&[o]), "an item put first"), None);
    // The same, the new item said changed too (not drawn yet: the list built from its top, not from its children).
    let mut page = counted_page("", "<ol id=o><li>a</li><li>b</li></ol><p>after</p>");
    let o = id(&page.dom, "o");
    let first = page.dom[o].children[0];
    let z = element(&mut page.dom, "li", &[("class", "x")], Some("z"));
    page.dom.insert_before(o, z, Some(first));
    let changes = DomChanges { parents: [o, z].into_iter().collect(), attributes: [z].into_iter().collect(), ..Default::default() };
    assert_eq!(counted_step(&mut page, &changes, "an item put first, said changed"), None);
    // A hidden item shown (the audit's S10): the items after it numbered again with it, in place.
    let mut page = counted_page(".h { display: none }", "<ol id=o><li>a</li><li class=h id=h>b</li><li>c</li></ol><p>after</p>");
    let h = set(&mut page.dom, "h", "class", None);
    assert_eq!(counted_step(&mut page, &attributes(&[h]), "a hidden item shown"), None);
    // The list's counter shown after it: an item added moves that number, in place.
    let mut page = counted_page("#t::before { content: counter(list-item) '. ' }", "<ol id=o><li>a</li><li>b</li></ol><p id=t>t</p>");
    let o = id(&page.dom, "o");
    let c = element(&mut page.dom, "li", &[], Some("c"));
    page.dom.add(o, c);
    assert_eq!(counted_step(&mut page, &parents(&[o]), "a number after the list"), None);
}

#[test]
fn where_numbers_are_shown_an_element_kept_as_it_is_is_counted_as_noted() {
    // A counter set by a class on the section the items are in (nothing they inherit changed): their numbers move, and
    // they are built again for them, in place.
    const ITEM: &str = "p { display: list-item; list-style-type: decimal; margin-left: 40px } .r { counter-reset: list-item 4 }";
    let mut page = counted_page(ITEM, "<section id=o><p>a</p><p>b</p></section><footer>after</footer>");
    let changes = noted(&mut page.dom, "o", "class", Some("r"));
    assert_eq!(counted_step(&mut page, &changes, "the list's counter reset by a class"), None);
    // The list's outline changed and its second item's class: the first kept, the second built again, counted from
    // where the first leaves it (as noted), not from the list's start.
    let mut page = counted_page("", "<ol id=o><li>a</li><li id=b>b</li></ol><p>after</p>");
    let mut changes = noted(&mut page.dom, "o", "style", Some("outline: 1px solid red"));
    let more = noted(&mut page.dom, "b", "class", Some("z"));
    changes.attributes.extend(more.attributes);
    changes.previous.extend(more.previous);
    assert_eq!(counted_step(&mut page, &changes, "an item built again after one kept"), None);
}

#[test]
fn a_counter_left_stale_where_nothing_showed_it_fails_the_change_that_shows_it() {
    const UNKNOWN: &str = "a counter's value a change would show is not known";
    let css = ".show::before { content: counter(list-item) '. ' }";
    let body = "<ol id=o><li>a</li><li>b</li></ol><p id=t>t</p><p id=u>u</p>";
    // An item added: the list's counter moves after the list, where nothing shows it: in place.
    let mut page = counted_page(css, body);
    let o = id(&page.dom, "o");
    let c = element(&mut page.dom, "li", &[], Some("c"));
    page.dom.add(o, c);
    assert_eq!(counted_step(&mut page, &parents(&[o]), "an item added"), None);
    // Then a class shows it after the list: compiled whole (the number noted there is the old one).
    let mut page2 = page;
    let changes = noted(&mut page2.dom, "t", "class", Some("show"));
    assert_eq!(counted_step(&mut page2, &changes, "the stale counter shown by a class"), Some(UNKNOWN));
    // Or by a new element put there.
    let mut page = counted_page(css, body);
    let o = id(&page.dom, "o");
    let c = element(&mut page.dom, "li", &[], Some("c"));
    page.dom.add(o, c);
    assert_eq!(counted_step(&mut page, &parents(&[o]), "an item added"), None);
    let t = id(&page.dom, "t");
    let span = element(&mut page.dom, "span", &[("class", "show")], Some("s"));
    page.dom.add(t, span);
    assert_eq!(counted_step(&mut page, &parents(&[t]), "the stale counter shown by a new element"), Some(UNKNOWN));
    // Or by an element's ::after (made after the elements in it), a counter left stale inside it.
    let css = "body { counter-reset: s t } .s { counter-increment: s } .off { counter-increment: none } .t1::after { content: counter(t) } .t2::after { content: counter(s) }";
    let mut page = counted_page(css, "<div id=e class=t1><p class=s id=p1>1</p><p class=s id=p2>2</p></div><p id=after>after</p>");
    let changes = noted(&mut page.dom, "p1", "class", Some("s off"));
    assert_eq!(counted_step(&mut page, &changes, "a counted element no longer counted"), None);
    let changes = noted(&mut page.dom, "e", "class", Some("t2"));
    assert_eq!(counted_step(&mut page, &changes, "the stale counter shown by an ::after"), Some(UNKNOWN));
}

#[test]
fn reordering_list_rows_keeps_parent_computed_values_for_subsequent_child_updates() {
    let mut page = page_of(
        "<div id=list>\
            <div id=r1 class=row><div class=indent><span id=s1>one</span></div></div>\
            <div id=r2 class=row><div class=indent><span id=s2>two</span></div></div>\
            <div id=r3 class=row><div class=indent><span id=s3>three</span></div></div>\
         </div>",
    );
    // Reorder `r3` before `r1` (as Monaco's virtualized list/tree recycles and reorders row nodes on scroll).
    let (list, r1, r3) = (id(&page.dom, "list"), id(&page.dom, "r1"), id(&page.dom, "r3"));
    page.dom.insert_before(list, r3, Some(r1));
    page.restructure(&parents(&[list])).expect("row reorder compiled in place");
    assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())), "after row reorder");

    // Mutate a nested child inside the moved row `r3`: its parent `.indent` and `r3` must still have their computed
    // values kept so `restructure` updates in place instead of failing with `an element whose parent's values are not kept`.
    let changes = noted(&mut page.dom, "s3", "class", Some("x"));
    page.restructure(&changes).expect("child update inside reordered row compiled in place");
    assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())), "after nested child update");
}

/// A new element in a place freed (`CompiledPage::forget_elements`) when there is one, as FrogLight's DOM makes it.
fn element_in(dom: &mut Dom, free: &mut Vec<ElementId>, element: Element) -> ElementId {
    match free.pop() {
        Some(place) => {
            dom.nodes[place] = element;
            place
        }
        None => dom.create(element),
    }
}

#[test]
fn elements_taken_out_are_forgotten_and_their_places_given_to_new_ones() {
    // A list a script writes again and again (innerHTML): the rows taken out, no longer drawn once compiled in place,
    // are forgotten and their places given to the next rows, as FrogLight frees them. Right at each step (nothing of a
    // row forgotten clings to the one in its place), and the DOM no larger than two lists of rows.
    let mut page = page_of("<ul id=u class=list><li class=big>0</li><li>1</li></ul><p id=p class=pre>p</p>");
    let u = id(&page.dom, "u");
    let mut free = Vec::new();
    let mut size = 0;
    for step in 1..=40 {
        let old: Vec<ElementId> = page.dom[u].children.clone();
        for &e in &old {
            page.dom.detach(e);
        }
        for k in 0..4 {
            let mut li = Element::new("li");
            li.set_attr("class", if (step + k) % 3 == 0 { "big".into() } else { "x".into() });
            let li = element_in(&mut page.dom, &mut free, li);
            let text = Element { tag: "#text".into(), text: Some(format!("row {step}.{k}")), ..Default::default() };
            let text = element_in(&mut page.dom, &mut free, text);
            page.dom.add(li, text);
            page.dom.add(u, li);
        }
        page.restructure(&parents(&[u])).unwrap_or_else(|why| panic!("step {step}: {why}"));
        assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())), "step {step}");
        let gone: Vec<ElementId> = old.iter().flat_map(|&e| std::iter::once(e).chain(page.dom[e].children.clone())).collect();
        assert!(!page.draws_any(&gone), "step {step}: a row taken out still drawn");
        page.forget_elements(&gone);
        for &e in &gone {
            page.dom.nodes[e] = Element::default();
            free.push(e);
        }
        if step == 3 {
            size = page.dom.nodes.len();
        }
    }
    assert_eq!(page.dom.nodes.len(), size, "the DOM grew");
    // States after: a row hovered in a place reused is restyled as itself.
    let row = page.dom[u].children[1];
    let node = page.element_nodes().and_then(|m| m.get(&row)).expect("drawn");
    page.apply_states(Some(node), None, None, false);
    page.apply_states(None, None, None, false);
    assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())));
}

#[test]
fn elements_taken_out_for_good_leave_nothing_of_them_in_the_page_once_forgotten() {
    // Rows of every kind (with a generated box, hidden, styled by their siblings, under a :has rule, hovered) taken out
    // and not replaced: what `restructure` keeps of them (their state rules, their place in the order, what their
    // selectors asked…) goes once they are forgotten, and the page is still the page compiled again.
    let rows: String = (0..30).map(|i| format!("<p class='{}'>row {i}</p>", ["pre", "hide", "big a", "b", "c flag"][i % 5])).collect();
    let mut page = page_of(&format!("<div id=d class='wrap hbox'>{rows}</div><ul class=hlist><li>keep</li></ul>"));
    let d = id(&page.dom, "d");
    let old = page.dom[d].children.clone();
    let hovered = page.element_nodes().and_then(|m| m.get(&old[0])).expect("drawn");
    page.apply_states(Some(hovered), None, None, false);
    page.apply_states(None, None, None, false);
    let before = page.remembered_elements();
    for &e in &old {
        page.dom.detach(e);
    }
    page.restructure(&parents(&[d])).unwrap();
    let kept = page.remembered_elements();
    let gone: Vec<ElementId> = old.iter().flat_map(|&e| std::iter::once(e).chain(page.dom[e].children.clone())).collect();
    assert!(!page.draws_any(&gone));
    page.forget_elements(&gone);
    let after = page.remembered_elements();
    eprintln!("elements remembered: {before} drawn, {kept} once taken out, {after} once forgotten");
    assert!(after < kept, "nothing forgotten ({kept} then {after})");
    assert!(after + old.len() <= before, "{before} then {after}, {} rows taken out", old.len());
    page.forget_elements(&gone);
    assert_eq!(page.remembered_elements(), after, "forgotten twice");
    assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())));
}

/// A textarea's value set by a script, as FrogLight's live DOM applies it (its text replaced, the change noted as the
/// textarea's value: `DomChanges::note_textarea_value`).
fn textarea_value(dom: &mut Dom, name: &str, value: &str) -> DomChanges {
    let t = id(dom, name);
    for c in std::mem::take(&mut dom[t].children) {
        dom[c].parent = None;
    }
    let text = dom.create(Element { tag: "#text".into(), text: Some(value.into()), ..Default::default() });
    dom.add(t, text);
    let mut changes = DomChanges::default();
    changes.note_textarea_value(t);
    changes
}

/// A field's value or checkedness set by a script, noted as FrogLight's live DOM notes it (the attribute the compiler
/// reads it from, with its value before; a textarea's as its text): the same records as the page compiled again, with
/// the rules that name `[value]`, `:checked` and `:empty` before a combinator, and in `:has()`.
#[test]
fn a_fields_value_or_checkedness_compiles_as_the_page_compiled_again() {
    let css = "<style>
        input:checked + label { color: green }
        .box :checked ~ b { text-decoration: underline }
        input[value=on] ~ .v { font-weight: bold }
        textarea:empty ~ .e { color: gray }
        .card:has(input:checked) { background: pink }
        .tbox:has(textarea:empty) .e2 { padding: 2px }
        </style>";
    let page = |body: &str| format!("{css}{body}");
    // Checked and no longer: the label after it, the b after it in a .box, the .card above it.
    same(&page("<div class=card><input type=checkbox id=c><label>l</label></div>"), |dom| noted(dom, "c", "checked", Some("")));
    same(&page("<div class=card><input type=checkbox id=c checked><label>l</label></div>"), |dom| noted(dom, "c", "checked", None));
    same(&page("<div class=box><input type=radio id=c><i>i</i><b>b</b></div>"), |dom| noted(dom, "c", "checked", Some("")));
    // An input's value: `[value=on] ~ .v`.
    same(&page("<div><input id=v value=off><span class=v>v</span></div>"), |dom| noted(dom, "v", "value", Some("on")));
    same(&page("<div><input id=v value=on><span class=v>v</span></div>"), |dom| noted(dom, "v", "value", Some("off")));
    // A textarea's value: empty no longer, empty again (`textarea:empty ~ .e`, `:has(textarea:empty)`).
    same(&page("<div class=tbox><textarea id=t></textarea><span class=e>e</span><p><b class=e2>e2</b></p></div>"), |dom| {
        textarea_value(dom, "t", "typed")
    });
    same(&page("<div class=tbox><textarea id=t>typed</textarea><span class=e>e</span><p><b class=e2>e2</b></p></div>"), |dom| {
        textarea_value(dom, "t", "")
    });
    // An option selected: the select that shows it.
    same(&page("<select id=s><option id=o1>one</option><option id=o2>two</option></select><p>p</p>"), |dom| {
        let mut changes = noted(dom, "o1", "selected", None);
        let more = noted(dom, "o2", "selected", Some(""));
        changes.attributes.extend(more.attributes);
        changes.previous.extend(more.previous);
        changes
    });
}

/// Monaco sets its textarea's value at each key: the textarea alone is restyled, not what comes after it (the whole
/// editor, 691 elements, was built again at each key). Likewise an input's value and a checkbox's checkedness that no
/// rule after them names.
#[test]
fn a_fields_value_restyles_the_field_not_what_comes_after_it() {
    let after = "<div class=lines><p>one <b>two</b></p><p>three</p></div>".repeat(20);
    let restyled = same_restyled(&format!("<section><textarea id=t>a</textarea>{after}</section>"), |dom| textarea_value(dom, "t", "ab"));
    assert_eq!(restyled, 1, "the textarea alone");
    let restyled = same_restyled(&format!("<section><input id=i value=a>{after}</section>"), |dom| noted(dom, "i", "value", Some("ab")));
    assert_eq!(restyled, 1, "the input alone");
    let restyled =
        same_restyled(&format!("<section><input type=checkbox id=i>{after}</section>"), |dom| noted(dom, "i", "checked", Some("")));
    assert_eq!(restyled, 1, "the checkbox alone");
    // A list item's value numbers the items after it: not the item alone (here the change is refused in place, the
    // page compiled again, as a counter shown after it moves).
    let mut page = page_of("<ol><li id=l>a</li><li>b</li><li>c</li></ol>");
    let changes = noted(&mut page.dom, "l", "value", Some("7"));
    match page.restructure(&changes) {
        Ok(r) => {
            assert!(r.restyled >= 3, "{}: the item and those after it", r.restyled);
            assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())));
        }
        Err(why) => assert!(why.contains("counter"), "{why}"),
    }
}

/// An element built again keeps the rules it matched when what changed cannot change them (`Cascade::changes_own_rules`):
/// the same records as the page compiled again, whether a rule names what changed in its subject (the rules matched
/// again) or not (kept); with an attribute in the subject's compound, in `:not()`, in a selector list with a
/// combinator or a sibling count, `:empty` and a text, a class or an id on an element of another type than the subject's.
#[test]
fn an_element_built_again_matches_its_rules_again_only_when_what_changed_may_change_them() {
    let css = "<style>
        div[aria-y] { color: red }
        .r:not([data-k]) { font-weight: bold }
        :is([data-q] .z) { color: blue }
        p:nth-child(1 of [data-n]) { color: green }
        .lab:empty { padding: 4px }
        span.sx { color: teal }
        span#ix { color: navy }
        b[title] { color: purple }
        </style>";
    let page = |body: &str| format!("{css}{body}");
    // In the subject: matched again.
    same(&page("<div id=d>d</div>"), |dom| noted(dom, "d", "aria-y", Some("1")));
    same(&page("<div id=d aria-y=1>d</div>"), |dom| noted(dom, "d", "aria-y", None));
    same(&page("<p id=d class=r>r</p>"), |dom| noted(dom, "d", "data-k", Some("")));
    same(&page("<p id=d class=r data-k>r</p>"), |dom| noted(dom, "d", "data-k", None));
    same(&page("<section id=d><i class=z>z</i></section>"), |dom| noted(dom, "d", "data-q", Some("")));
    same(&page("<div><p id=d>one</p><p>two</p></div>"), |dom| noted(dom, "d", "data-n", Some("")));
    same(&page("<b id=d>b</b>"), |dom| noted(dom, "d", "title", Some("t")));
    // A class or an id of the subject's type: matched again; of another type: kept, as it matches the same.
    same(&page("<span id=d>s</span>"), |dom| noted(dom, "d", "class", Some("sx")));
    same(&page("<span id=d class=sx>s</span>"), |dom| noted(dom, "d", "class", None));
    same(&page("<div id=d>s</div>"), |dom| noted(dom, "d", "class", Some("sx")));
    same(&page("<span><span id=d>s</span></span>"), |dom| noted(dom, "d", "id", Some("ix")));
    // A text: `:empty` no longer, empty again; a text where no `:empty` rule may match.
    let text = |dom: &mut Dom, name: &str, value: &str| {
        let e = id(dom, name);
        for c in std::mem::take(&mut dom[e].children) {
            dom[c].parent = None;
        }
        if !value.is_empty() {
            let t = dom.create(Element { tag: "#text".into(), text: Some(value.into()), ..Default::default() });
            dom.add(e, t);
        }
        parents(&[e])
    };
    same(&page("<span id=l class=lab></span><b>after</b>"), |dom| text(dom, "l", "label"));
    same(&page("<span id=l class=lab>label</span><b>after</b>"), |dom| text(dom, "l", ""));
    same(&page("<span id=l class=other>one</span>"), |dom| text(dom, "l", "two"));
    // An attribute and a text no rule's subject names: the element built again, its rules not matched again (a step a
    // rule tried; the cascade kept is one step).
    let rows: String = (0..30).map(|i| format!("<div class=row id=r{i} data-index={i}><span class=label>row {i}</span></div>")).collect();
    let steps = |change: &dyn Fn(&mut Dom) -> DomChanges| {
        let mut page = page_of(&page(&rows));
        let changes = change(&mut page.dom);
        let before = page.match_steps_this_minute();
        page.restructure(&changes).expect("compiled in place");
        assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())));
        page.match_steps_this_minute() - before
    };
    let kept = steps(&|dom| {
        let mut changes = DomChanges::default();
        for i in 0..30 {
            let more = noted(dom, &format!("r{i}"), "data-index", Some(&format!("{}", 29 - i)));
            changes.attributes.extend(more.attributes);
            changes.previous.extend(more.previous);
        }
        changes
    });
    let matched = steps(&|dom| {
        let mut changes = DomChanges::default();
        for i in 0..30 {
            let more = noted(dom, &format!("r{i}"), "class", Some("row x"));
            changes.attributes.extend(more.attributes);
            changes.previous.extend(more.previous);
        }
        changes
    });
    assert!(kept * 4 < matched, "{kept} steps with the rules kept, {matched} matched again");
    let texts = steps(&|dom| {
        let row = id(dom, "r3");
        let label = dom[row].children[0];
        let t = dom[label].children[0];
        dom[t].text = Some("renamed".into());
        parents(&[label])
    });
    assert!(texts <= 3, "{texts} steps for a text changed");
}

/// An element whose children changed, noted with whether it was empty before (as FrogLight's live DOM notes it): one
/// empty as before keeps the rules it matched even when an `:empty` rule's subject names nothing (`:empty`, `* > :empty`:
/// VS Code has such rules, and its suggestion labels' texts change at each key); one that is empty no longer, or now,
/// matches its rules again. The same records as the page compiled again either way.
#[test]
fn an_element_empty_as_before_keeps_its_rules_whatever_empty_rule_there_is() {
    let css = "<style>:empty { outline: 1px solid red } .lab { color: teal }</style>";
    let rows: String = (0..30).map(|i| format!("<div class=row><span class=lab id=l{i}>label {i}</span></div>")).collect();
    let body = format!("{css}<span id=e class=lab></span>{rows}");
    // Its text, as the live DOM applies a `text` record: its children replaced, noted with whether it was empty.
    let text = |dom: &mut Dom, name: &str, value: &str, changes: &mut DomChanges| {
        let e = id(dom, name);
        changes.note_children(e, Some(lilyframe_compiler::selector::is_empty(dom, e)));
        for c in std::mem::take(&mut dom[e].children) {
            dom[c].parent = None;
        }
        if !value.is_empty() {
            let t = dom.create(Element { tag: "#text".into(), text: Some(value.into()), ..Default::default() });
            dom.add(e, t);
        }
    };
    let steps = |change: &dyn Fn(&mut Dom) -> DomChanges| {
        let mut page = page_of(&body);
        let changes = change(&mut page.dom);
        let before = page.match_steps_this_minute();
        page.restructure(&changes).expect("compiled in place");
        let after = page.match_steps_this_minute();
        assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())));
        after - before
    };
    // Empty no longer, empty now: matched again (the outline comes and goes).
    steps(&|dom| {
        let mut changes = DomChanges::default();
        text(dom, "e", "now a label", &mut changes);
        changes
    });
    steps(&|dom| {
        let mut changes = DomChanges::default();
        text(dom, "l3", "", &mut changes);
        changes
    });
    // Thirty labels' texts, empty as before: kept; without the note, each matched again.
    let kept = steps(&|dom| {
        let mut changes = DomChanges::default();
        for i in 0..30 {
            text(dom, &format!("l{i}"), &format!("renamed {i}"), &mut changes);
        }
        changes
    });
    let matched = steps(&|dom| {
        let mut changes = DomChanges::default();
        for i in 0..30 {
            text(dom, &format!("l{i}"), &format!("renamed {i}"), &mut changes);
        }
        changes.empty_before.clear();
        changes
    });
    assert!(kept * 4 < matched, "{kept} steps with the rules kept, {matched} matched again");
}

/// The page's states in it: the pointer on `hover`, a press on `active`, the focus on `focus` (from the keyboard).
fn put_states(page: &mut CompiledPage, hover: Option<&str>, active: Option<&str>, focus: Option<&str>) {
    let node = |page: &CompiledPage, name: Option<&str>| name.map(|name| page.element_nodes().expect("a page kept for its states").of(id(&page.dom, name)));
    let (h, a, f) = (node(page, hover), node(page, active), node(page, focus));
    page.apply_states(h, a, f, f.is_some());
}

/// Two pages' records node for node, what differs said before the assertion fails.
#[track_caller]
fn same_records(page: &CompiledPage, fresh: &CompiledPage, what: &str) {
    let (here, there) = (records(page), records(fresh));
    if here != there {
        let a = lilyframe_compiler::record::node_section(&page.tree, page.root.unwrap());
        let b = lilyframe_compiler::record::node_section(&fresh.tree, fresh.root.unwrap());
        for line in lilyframe_compiler::record::describe_differences(&a, &b, 12) {
            eprintln!("differs ({what}): {line}");
        }
    }
    assert!(here == there, "{what}: in place differs from the page compiled again");
}

/// A page with states the tests below move: an editor whose lines' container is selectable while hovered (Monaco's
/// `.monaco-editor.no-user-select .lines-content` and `.mac .lines-content:hover`), what that hover and a press
/// restyle under it, and a field whose container shows the focus in it.
fn editor_with_states() -> String {
    let css = "<style>
        .ed.nus .lc { user-select: none }
        .ed .lc:hover { user-select: text }
        .lc:hover .ov { color: teal }
        .vl > div:hover { background: #eee }
        .lc:active { padding-left: 2px }
        .fw:focus-within { outline: 2px solid red }
        input:focus { color: green }
        </style>";
    format!(
        "{css}<div class='ed nus' id=ed><div class=lc id=lc><div class=ov id=ov><div>overlay</div></div>\
         <div class=vl id=vl><div id=l1><span id=s1>line one</span></div><div id=l2><span id=s2>line two</span></div></div>\
         <div class=cur>cursor</div></div></div><div id=other>other</div><div class=fw id=fw>field <input id=in></div><p id=out>out</p>"
    )
}

/// The pointer's and the press's element taken out of the document by a change: their states go to the nearest
/// element above it still in the document, as Blink's (`Document::HoveredElementDetached`), which restyles nothing
/// more. Monaco replaces the line under the pointer at each key: its `.lines-content:hover { user-select: text }` was
/// left on the lines' container, a page compiled again said `none` (LF_VERIFY_RESTYLE: `selectable`), and stayed once
/// the pointer left. The same records as the page compiled again in that state, then as the states move on.
#[test]
fn the_line_under_the_pointer_replaced_leaves_its_hover_and_press_to_what_was_above_it() {
    let body = editor_with_states();
    // Monaco's key: the line under the pointer replaced by a new one.
    let replace_line = |page: &mut CompiledPage| {
        let dom = &mut page.dom;
        let (vl, l1) = (id(dom, "vl"), id(dom, "l1"));
        let line = element(dom, "div", &[("id", "l1b")], None);
        let span = element(dom, "span", &[("id", "s1b")], Some("line one!"));
        dom.add(line, span);
        dom.insert_before(vl, line, Some(l1));
        dom.detach(l1);
        page.restructure(&parents(&[vl])).expect("compiled in place")
    };
    let unhovered = replace_line(&mut page_of(&body)).restyled;
    let mut page = page_of(&body);
    put_states(&mut page, Some("s1"), Some("s1"), None);
    let r = replace_line(&mut page);
    assert_eq!(r.restyled, unhovered, "the pointer's and the press's states gone up restyle nothing more");
    let mut fresh = compile_dom(page.dom.clone(), options());
    put_states(&mut fresh, Some("vl"), Some("vl"), None);
    same_records(&page, &fresh, "the line under the pointer replaced");
    for (hover, active) in [(None, None), (Some("s1b"), None), (Some("out"), Some("out")), (Some("s2"), None)] {
        put_states(&mut page, hover, active, None);
        put_states(&mut fresh, hover, active, None);
        same_records(&page, &fresh, &format!("then the pointer on {hover:?}, the press on {active:?}"));
    }
}

/// The element under the pointer moved elsewhere by a change: what was above it and no longer is matches `:hover` no
/// more, what is above it now does (the editor's elements, which the change did not touch, hovered no more).
#[test]
fn the_line_under_the_pointer_moved_takes_its_hover_where_it_goes() {
    let mut page = page_of(&editor_with_states());
    put_states(&mut page, Some("s2"), None, None);
    let (vl, other, l2) = (id(&page.dom, "vl"), id(&page.dom, "other"), id(&page.dom, "l2"));
    page.dom.insert_before(other, l2, None);
    page.restructure(&parents(&[vl, other])).expect("compiled in place");
    let mut fresh = compile_dom(page.dom.clone(), options());
    put_states(&mut fresh, Some("s2"), None, None);
    same_records(&page, &fresh, "the line under the pointer moved out of the editor");
    for hover in [None, Some("s1")] {
        put_states(&mut page, hover, None, None);
        put_states(&mut fresh, hover, None, None);
        same_records(&page, &fresh, &format!("then the pointer on {hover:?}"));
    }
}

/// The focused element taken out of the document by a change: the focus goes, its container's `:focus-within` with
/// it; put back, the element is focused again only when the focus comes to it.
#[test]
fn the_focused_field_taken_out_takes_the_focus_with_it() {
    let mut page = page_of(&editor_with_states());
    put_states(&mut page, None, None, Some("in"));
    let (fw, input) = (id(&page.dom, "fw"), id(&page.dom, "in"));
    page.dom.detach(input);
    page.restructure(&parents(&[fw])).expect("compiled in place");
    let mut fresh = compile_dom(page.dom.clone(), options());
    same_records(&page, &fresh, "the focused field taken out");
    page.dom.add(fw, input);
    page.restructure(&parents(&[fw])).expect("compiled in place");
    fresh = compile_dom(page.dom.clone(), options());
    same_records(&page, &fresh, "the field put back");
    put_states(&mut page, None, None, Some("in"));
    put_states(&mut fresh, None, None, Some("in"));
    same_records(&page, &fresh, "the field focused again");
}

/// The user's preference changed: what follows it by its color-scheme alone (its text, links, system colours,
/// light-dark(), its controls) is as in the page compiled with that preference; the rest is not touched.
#[test]
fn another_preferred_colour_scheme_restyles_what_offers_both() {
    let body = "<style>.both { color-scheme: light dark } .both i { background: Canvas } .both b { color: light-dark(#123, #abc) }
            .both u::before { content: 'x'; color: LinkText } p { color: Canvas }</style>
        <p id=p>light alone</p><div class=both>text <a href=x>link</a><i>i</i><b>b</b><u>u</u><button>b</button><input value=v>
        <textarea>t</textarea><select><option>o</select><input type=date><input type=checkbox checked><hr></div>";
    let schemed = |dark: bool| {
        let text = format!("<!doctype html><html><head>{CSS}</head><body>{body}</body></html>");
        compile_dom(html::parse_with(&text, false, true), CompileOptions { color_scheme_dark: Some(dark), ..options() })
    };
    let mut page = schemed(false);
    for dark in [true, false, true] {
        let (count, patched) = page.set_dark(dark);
        assert!(count > 0);
        assert!(!patched.iter().any(|&n| page.tree[n].name.as_deref() == Some("p")));
        same_records(&page, &schemed(dark), &format!("dark: {dark}"));
    }
}

#[test]
fn a_pictures_sources_changed_choose_its_image_again() {
    // (The two pages show the same image either way when nothing is rebuilt: the image shown is asked too.)
    let shown = |page: &CompiledPage| page.tree.nodes.iter().find_map(|n| n.image.as_ref().map(|i| i.address.clone()));
    let resolving = || CompileOptions { resolve_image: Some(std::rc::Rc::new(|url: &str| Some(url.to_string()))), ..options() };
    let markup = |inner: &str| format!("<!doctype html><html><head>{CSS}</head><body><picture id=p>{inner}</picture></body></html>");
    let cases: [(&str, fn(&mut Dom) -> DomChanges, Option<&str>); 4] = [
        ("<img src=a.png>", |dom| {
            let (p, source) = (id(dom, "p"), element(dom, "source", &[("srcset", "b.png")], None));
            let image = dom[p].children.first().copied();
            dom.insert_before(p, source, image);
            parents(&[p])
        }, Some("b.png")),
        ("<source id=s srcset=b.png><img src=a.png>", |dom| {
            let (p, s) = (id(dom, "p"), id(dom, "s"));
            dom.detach(s);
            parents(&[p])
        }, Some("a.png")),
        ("<source id=s srcset=b.png><img src=a.png>", |dom| attributes(&[set(dom, "s", "srcset", Some("c.png"))]), Some("c.png")),
        ("<source id=s srcset=b.png><img src=a.png>", |dom| attributes(&[set(dom, "s", "media", Some("(max-width: 1px)"))]), Some("a.png")),
    ];
    for (inner, change, want) in cases {
        let mut page = compile_dom(html::parse_with(&markup(inner), false, true), resolving());
        let changes = change(&mut page.dom);
        page.restructure(&changes).unwrap_or_else(|why| panic!("not compiled in place ({why}): {inner}"));
        assert_eq!(shown(&page).as_deref(), want, "{inner}");
    }
}

/// A side taken by a name of the text's direction is the one it is for the element that takes it, in a writing mode or a
/// direction of its own.
#[test]
fn a_logical_side_taken_by_name_follows_the_parent() {
    for (changed, rule) in [
        ("padding-right", "direction: rtl; padding-inline-start: inherit"),
        ("padding-left", "direction: rtl; padding-inline-end: inherit"),
        ("padding-top", "writing-mode: vertical-rl; padding-inline-start: inherit"),
        ("padding-right", "writing-mode: vertical-rl; padding-block-start: inherit"),
        ("padding-bottom", "writing-mode: sideways-lr; padding-inline-start: inherit"),
        ("height", "writing-mode: vertical-lr; inline-size: inherit"),
        ("border-top-right-radius", "direction: rtl; border-start-start-radius: inherit"),
    ] {
        let body = format!(
            "<style>b, i {{ display: block }} .one {{ {changed}: 2px }} .two {{ {changed}: 5px }} i {{ {rule} }}</style><p id=p><b id=b class=one><i>c</i></b></p>"
        );
        assert!(same(&body, |dom| noted(dom, "b", "class", Some("two"))) > 0, "{changed}, {rule}");
    }
}

/// `:defined` (Selectors 4 §5.1): a custom element is once its page's scripts say so (`Element::defined`), any other is at
/// once; the change restyles what a rule asks of it, and nothing where none does.
#[test]
fn a_custom_element_is_defined_when_its_scripts_say_so() {
    let page = |css: &str| {
        let html = format!("<!doctype html><style>p:hover {{ color: red }} {css}</style><body><x-a id=a>a</x-a><i id=b>b</i><b id=c is=x-b>c</b>");
        compile_dom(html::parse_with(&html, false, true), options())
    };
    let colour = |p: &mut CompiledPage, id: &str| {
        let element = p.dom.find_by_id(html::DOCUMENT, id).expect("there");
        (element, p.resolved_style(element, None, None, Some("color")).and_then(|mut all| all.pop()).map_or(String::new(), |(_, value)| value))
    };
    let mut p = page(":not(:defined) { color: rgb(1, 2, 3) }");
    let undefined = "rgb(1, 2, 3)";
    let (a, said) = colour(&mut p, "a");
    assert_eq!([said, colour(&mut p, "b").1, colour(&mut p, "c").1], [undefined, "rgb(0, 0, 0)", undefined]);
    let define = |p: &mut CompiledPage| {
        p.dom[a].defined = true;
        let mut changes = DomChanges::default();
        changes.attributes.insert(a);
        changes.note_previous(a, lilyframe_compiler::compiler::DEFINED, None);
        p.restructure(&changes).expect("in place").restyled
    };
    assert!(define(&mut p) > 0);
    assert_eq!(colour(&mut p, "a").1, "rgb(0, 0, 0)");
    // No rule asks: nothing to restyle.
    assert_eq!(define(&mut page("x-a { color: red }")), 0);
}
