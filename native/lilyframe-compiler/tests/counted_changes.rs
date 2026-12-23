//! Changes of a page whose counters are shown (numbered lists, sections, footnotes), compiled in place: only what they
//! number otherwise is built again, and every number is the one the page compiled whole shows.

use lilyframe_compiler::compiler::{compile_dom, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, ElementId, DOCUMENT};
use std::collections::HashSet;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{element, id, options, records};

const CSS: &str = "
    h2 { counter-increment: section } h2::before { content: counter(section) '. ' }
    body { counter-reset: section note }
    .note { counter-increment: note } .note::after { content: '[' counter(note) ']' }
    .fresh { counter-reset: section 10 }
    .late::after { counter-increment: section; content: 'end ' counter(section) }
    .mark { display: list-item; list-style-type: decimal; margin-left: 40px }
    .gone { display: none }
    .skip { counter-increment: unseen }";

fn page_of(body: &str) -> CompiledPage {
    page_with(CSS, body)
}

fn page_with(css: &str, body: &str) -> CompiledPage {
    let text = format!("<!doctype html><html><head><style>p:hover {{ color: red }} {css}</style></head><body id=body>{body}</body></html>");
    compile_dom(html::parse_with(&text, false, true), options())
}

fn parents(list: &[ElementId]) -> DomChanges {
    DomChanges { parents: list.iter().copied().collect(), ..Default::default() }
}

fn same_as_whole(page: &CompiledPage, what: &str) {
    let fresh = compile_dom(page.dom.clone(), options());
    if records(page) != records(&fresh) {
        let x = lilyframe_compiler::record::node_section(&page.tree, page.root.unwrap());
        let y = lilyframe_compiler::record::node_section(&fresh.tree, fresh.root.unwrap());
        for line in lilyframe_compiler::record::describe_differences(&x, &y, 12) {
            eprintln!("differs ({what}): {line}");
        }
        panic!("{what}: in place differs from compiled whole");
    }
}

#[test]
fn a_script_put_in_the_head_builds_nothing_of_the_body() {
    let items = "<li>one<li>two<li>three";
    let mut page = page_of(&format!("<ol>{items}</ol><h2>A</h2><p>text</p><h2>B</h2>"));
    let head = page.dom.nodes.iter().position(|e| e.tag == "head").unwrap();
    let script = element(&mut page.dom, "script", &[], None);
    page.dom.add(head, script);
    let made = page.restructure(&parents(&[head])).expect("in place");
    assert!(made.restyled <= 3, "{} elements restyled", made.restyled);
    same_as_whole(&page, "a script in the head");
}

#[test]
fn an_item_put_last_after_items_kept_goes_on_from_their_numbers() {
    let mut page = page_of("<ol id=l><li>one<ol><li>in one</li></ol></li><li>two</li></ol><h2>A</h2>");
    let list = id(&page.dom, "l");
    let item = element(&mut page.dom, "li", &[], Some("three"));
    page.dom.add(list, item);
    page.restructure(&parents(&[list])).expect("in place");
    same_as_whole(&page, "an item last");
}

#[test]
fn a_numbered_title_put_in_a_section_numbers_those_of_the_sections_after_it() {
    let mut page = page_of("<div id=a><h2>A</h2></div><div><p>x</p><div><h2>B</h2></div></div><p>y</p><h2>C</h2><div class=fresh><h2>D</h2></div>");
    let a = id(&page.dom, "a");
    let title = element(&mut page.dom, "h2", &[], Some("new"));
    page.dom.add(a, title);
    page.restructure(&parents(&[a])).expect("in place");
    same_as_whole(&page, "a title in a section");
}

/// An element's markup, for a failure's message.
fn markup(page: &CompiledPage, e: ElementId) -> String {
    let element = &page.dom[e];
    if element.is_text() {
        return element.text.clone().unwrap_or_default().to_string();
    }
    let inner: String = element.children.iter().map(|&c| markup(page, c)).collect();
    format!("<{} {}>{inner}</{}>", element.tag, element.attr("class").unwrap_or_default(), element.tag)
}

#[test]
fn changes_drawn_at_random_show_the_numbers_of_the_page_compiled_whole() {
    changes_at_random(CSS, 60);
}

/// Rules matching by places among siblings, inside selector lists too: what a change reaches (`Cascade::positional_reach`).
#[test]
fn changes_drawn_at_random_match_the_rules_by_place_of_the_page_compiled_whole() {
    let one_by_one = [
        ".late > :is(p, h2, ul + h2) { color: green }",
        ":is(ol li:nth-child(2) i, .note + p) { color: green }",
        "li:not(li + li) > i { color: green } p:not(:is(.fresh:first-child p, :only-child)) { margin: 3px }",
        "div:first-child > h2 + p { color: green } :nth-child(2 of .note, li + li) { color: blue }",
        ":is(:is(section > :last-child) b, h2 ~ div) :is(li, p) { color: green }",
        ":where(ol > :nth-last-child(2)) ~ :not(.note ~ *) { color: green }",
    ];
    for css in one_by_one {
        changes_at_random(css, 12);
    }
}

/// Values made of an element's place among its siblings, its own and those its children read in what they inherit.
#[test]
fn changes_drawn_at_random_give_the_places_of_the_page_compiled_whole() {
    let one_by_one = [
        "p, li, .note { margin-left: calc(1px * sibling-index()); width: calc(100px / sibling-count()) }",
        ".late, section { --n: calc(1px * sibling-index()) } .late > *, b { letter-spacing: var(--n) } h2::before { content: 'a'; margin-left: calc(1px * sibling-count()) }",
    ];
    for css in one_by_one {
        changes_at_random(css, 25);
    }
}

/// Rules whose subject names nothing or a type alone, or that go through siblings, followed from what changed to their
/// subjects (`Invalidation::wide`): several changes at once, a class above and one below, told and untold.
#[test]
fn changes_drawn_at_random_follow_the_rules_to_their_subjects() {
    let one_by_one = [
        ".late > :not(.note) { color: green } .fresh :not(p) > * { font-weight: bold }",
        ".mark + * { color: green } .note ~ :not(.mark) { letter-spacing: 1px } .late ~ .fresh > * { color: blue }",
        ".late .fresh > * { color: green } .fresh > .mark > * { color: blue } .late > * > .note ~ * { font-style: italic }",
        ".late > :is(p, h2, .skip li) { color: green } :is(.fresh, .mark) > :is(li, i) { color: blue }",
        ".late li { color: green } .fresh > i { color: blue } .mark li + li > i { font-weight: bold } .note:not(.x) p ~ p { color: red }",
        ".late:not(.fresh) > * { color: green } .fresh :first-child { color: blue } .skip > :only-child { font-style: italic }",
        ".late.fresh > *, .late .late * { color: green } .note + .note + * { color: blue } section.late ~ * i { color: red }",
    ];
    for css in one_by_one {
        for at_once in [1, 3] {
            changes_together(css, 25, at_once);
        }
    }
}

/// Markers and first letters are put in the first line of what is in their element, wherever that line is: a change of
/// one of the boxes around the line, or of what comes before it.
#[test]
fn changes_drawn_at_random_leave_the_markers_and_first_letters_in_their_lines() {
    let one_by_one = [
        ".late, .fresh, section, h2 { display: list-item; margin-left: 30px } h2::marker { color: green } .note { display: block }",
        "div, section, p { display: list-item; list-style-type: decimal } .skip { display: none } .mark { list-style-position: inside }",
        "div::first-letter, li::first-letter, body::first-letter { font-size: 30px } .late { position: absolute } .fresh { float: left }",
        "section, ul { display: list-item; list-style: square } section::first-letter { color: green } .note { display: list-item } .late { display: flex }",
    ];
    for css in one_by_one {
        changes_at_random(css, 12);
    }
}

/// The states' changes, whose boxes are patched otherwise (`states.rs`).
#[test]
fn a_hover_in_a_list_item_leaves_its_marker_in_its_line() {
    let css = "ol { list-style: decimal } .p:hover { color: green } .q:hover { padding: 3px } .r:hover { display: none } li:hover { font-size: 20px }
        div::first-letter { font-size: 40px } .s:hover { font-weight: bold }";
    let body = "<ol><li><p class=p id=p>one</p></li><li><section><p class=q id=q>two</p>x</section></li><li><p class=r id=r>three</p><p>four</p></li>
        <li id=l><ul><li><p>five</p></li></ul></li></ol><div><p class=s id=s>Six</p></div><div><b class=s id=t>Seven</b></div>";
    let mut page = page_with(css, body);
    let mut fresh = page_with(css, body);
    for name in ["p", "q", "r", "l", "s", "t", "p"] {
        for page in [&mut page, &mut fresh] {
            let e = id(&page.dom, name);
            let n = page.element_nodes().unwrap().get(&e);
            page.apply_states(n, None, None, false);
        }
        fresh = compile_dom(page.dom.clone(), options());
        page.apply_states(None, None, None, false);
        same_as_whole(&page, &format!("after hovering {name}"));
    }
}

/// Each inherited property, given by a class on an element whose children stay.
#[test]
fn an_inherited_value_changed_reaches_the_children_kept() {
    let body = "<div id=top><ul><li>one <b>bold</b></li></ul><table><caption>c</caption><tr><td>x</td></tr></table><p>text <span>in</span> a line</p></div>";
    let values = [
        "list-style-position: inside",
        "list-style-type: square",
        "list-style-type: lower-roman",
        "-webkit-text-fill-color: green",
        "border-collapse: collapse",
        "border-spacing: 7px",
        "caption-side: bottom",
        "text-decoration: underline dotted green",
        "text-decoration: underline; color: green",
        "font-size: large",
        "visibility: collapse",
        "orphans: 4; widows: 5",
        "cursor: pointer; user-select: none",
        "word-spacing: 3px; text-indent: 8px; tab-size: 3",
        "background: linear-gradient(red, blue); -webkit-background-clip: text; color: transparent",
    ];
    for value in values {
        let mut page = page_with(&format!(".on {{ {value} }} .on.twice {{ text-decoration-color: blue; list-style-type: circle }}"), body);
        let top = id(&page.dom, "top");
        for class in ["on", "on twice", "", "on"] {
            page.dom[top].set_attr("class", class.into());
            page.restructure(&DomChanges { attributes: [top].into_iter().collect(), ..Default::default() }).expect("in place");
            same_as_whole(&page, &format!("class=\"{class}\" with {value}"));
        }
    }
}

/// The next number of a fixed sequence (xorshift), under `n`.
fn next(seed: &mut u64, n: usize) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % n as u64) as usize
}

/// Elements added, removed and given a class at random, `runs` times twelve: after each, the page against the one
/// compiled whole. At most one change in five may have the page compiled again.
fn changes_at_random(css: &str, runs: u64) {
    changes_together(css, runs, 1);
}

/// `changes_at_random` with `at_once` changes told together; more than one: of classes three times out of four, some
/// without what they were before.
fn changes_together(css: &str, runs: u64, at_once: usize) {
    const BODY: &str = "<ol id=l><li>one</li><li>two<ol><li>in</li></ol></li><li>three</li></ol><div id=a><h2>A</h2><p>t<i class=note>n</i></p></div>
        <section><b class=mark>1</b><b class=mark>2</b></section><ol reversed><li>r</li><li>r</li></ol><div class=late id=b><h2>B</h2><ul><li>dot</li></ul></div><div class=fresh id=c><h2>C</h2><p class=skip>u</p></div><p><i class=note>m</i></p><h2>D</h2>";
    const TAGS: [(&str, &str); 10] =
        [("li", ""), ("h2", ""), ("p", ""), ("i", "note"), ("ol", ""), ("div", "late"), ("div", "fresh"), ("p", "skip"), ("h2", "gone"), ("p", "mark")];
    let (mut in_place, mut whole) = (0, 0);
    for start in 1..=runs {
        let mut seed = start.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut page = page_with(css, BODY);
        let body = id(&page.dom, "body");
        for k in 0..12 {
            let mut changes = DomChanges::default();
            let mut told = String::new();
            for _ in 0..at_once {
                let all: Vec<ElementId> = page.dom.descendants_and_self(body);
                let at = all[next(&mut seed, all.len())];
                let classes = at_once > 1 && next(&mut seed, 4) > 0;
                match if classes { 1 } else { next(&mut seed, 5) } {
                    0 if at != body => {
                        let p = page.dom[at].parent.unwrap();
                        page.dom.detach(at);
                        changes.parents.insert(p);
                        told += " removed";
                    }
                    1 if at != body => {
                        let mut class = TAGS[next(&mut seed, TAGS.len())].1.to_string();
                        if classes && next(&mut seed, 2) == 0 {
                            class = format!("{class} {}", TAGS[next(&mut seed, TAGS.len())].1);
                        }
                        if !classes || next(&mut seed, 4) > 0 {
                            changes.note_previous(at, "class", page.dom[at].attr("class"));
                        }
                        page.dom[at].set_attr("class", class.into());
                        changes.attributes.insert(at);
                        told += " a class set";
                    }
                    _ => {
                        let (tag, class) = TAGS[next(&mut seed, TAGS.len())];
                        let new = element(&mut page.dom, tag, &[("class", class)], Some("new"));
                        let kids: Vec<ElementId> = page.dom[at].children.iter().copied().filter(|&c| !page.dom[c].is_text()).collect();
                        let before = kids.get(next(&mut seed, kids.len() + 1)).copied();
                        match before {
                            Some(b) => page.dom.insert_before(at, new, Some(b)),
                            None => page.dom.add(at, new),
                        }
                        changes.parents.insert(at);
                        told += &format!(" added <{tag} class={class}> in <{} class={:?}> before {:?}", page.dom[at].tag, page.dom[at].attr("class"), before.map(|b| page.dom[b].tag.to_string()));
                    }
                }
            }
            // (An element changed, then taken out of the page: the host tells it no more.)
            let there: HashSet<ElementId> = page.dom.descendants_and_self(DOCUMENT).into_iter().collect();
            changes.parents.retain(|e| there.contains(e));
            changes.attributes.retain(|e| there.contains(e));
            changes.previous.retain(|e, _| there.contains(e));
            told += &markup(&page, body);
            match page.restructure(&changes) {
                Ok(_) => in_place += 1,
                Err(why) => {
                    eprintln!("{start}.{k}{told}: compiled whole ({why})");
                    whole += 1;
                    page = compile_dom(page.dom.clone(), options());
                }
            }
            same_as_whole(&page, &format!("{start}.{k}{told}"));
        }
    }
    eprintln!("{in_place} in place, {whole} whole");
    assert!(whole * 5 < in_place, "{whole} changes of {} compiled whole", in_place + whole);
}

#[test]
fn a_block_put_deep_in_inline_boxes() {
    for list in ["", "<ol><li>x</li></ol>"] {
        let text = format!("<!doctype html><html><head><style>p:hover {{ color: red }}</style></head><body><p>a<i>b<i id=in>c</i></i> d</p>{list}</body></html>");
        let mut page = compile_dom(html::parse_with(&text, false, true), options());
        let inner = id(&page.dom, "in");
        let new = element(&mut page.dom, "h2", &[], Some("new"));
        page.dom.add(inner, new);
        page.restructure(&parents(&[inner])).expect("in place");
        same_as_whole(&page, "a block in an inline box in another");
    }
}

#[test]
fn a_list_item_put_in_another() {
    for style in ["disc", "decimal"] {
        for before in [false, true] {
            let text = format!(
                "<!doctype html><html><head><style>p:hover {{ color: red }} b {{ display: list-item; margin-left: 40px }} b, li {{ list-style-type: {style} }}</style></head><body><b id=in>c</b><b>d</b></body></html>"
            );
            let mut page = compile_dom(html::parse_with(&text, false, true), options());
            let outer = id(&page.dom, "in");
            let new = element(&mut page.dom, "li", &[], Some("new"));
            let first = page.dom[outer].children[0];
            page.dom.insert_before(outer, new, before.then_some(first));
            let _ = page.restructure(&parents(&[outer])).map_err(|why| panic!("compiled whole: {why}"));
            same_as_whole(&page, &format!("an item in an item, {style}, first {before}"));
        }
    }
}
