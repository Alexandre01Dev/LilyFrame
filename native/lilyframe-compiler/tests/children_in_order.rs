//! An element's children moved, replaced, added and taken out together: those that stay in their order keep their nodes, and
//! the page compiled in place (`CompiledPage::restructure`) is the same DOM compiled again.

use lilyframe_compiler::compiler::{compile_dom, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, Dom, ElementId};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{element, id, options, records};

fn page_of(css: &str, body: &str) -> CompiledPage {
    // (A state's rule: the page keeps its compilation.)
    let text = format!("<!doctype html><html><head><style>i:hover {{ color: red }} {css}</style></head><body>{body}</body></html>");
    compile_dom(html::parse_with(&text, false, true), options())
}

fn parents(of: &[ElementId]) -> DomChanges {
    DomChanges { parents: of.iter().copied().collect(), ..Default::default() }
}

/// How many elements were built again for `changes`, the page the same as compiled again.
#[track_caller]
fn restyled(page: &mut CompiledPage, changes: &DomChanges, what: &str) -> usize {
    let r = page.restructure(changes).unwrap_or_else(|why| panic!("{what}: not in place ({why})"));
    let again = compile_dom(page.dom.clone(), options());
    if records(page) != records(&again) {
        let section = |page: &CompiledPage| lilyframe_compiler::record::node_section(&page.tree, page.root.unwrap());
        for line in lilyframe_compiler::record::describe_differences(&section(page), &section(&again), 12) {
            eprintln!("differs: {line}");
        }
        panic!("{what}: another page than compiled again");
    }
    r.restyled
}

fn rows(from: usize, count: usize) -> String {
    (from..from + count).map(|i| format!("<tr><td>{i}<td>row {i}<td><b>{}</b></tr>", i * 7)).collect()
}

/// The first rows of a table put at its end, the last ones at its start, one from its middle: the others are not built again.
#[test]
fn children_moved_leave_the_others_as_they_are() {
    let mut page = page_of("", &format!("<table><tbody id=t>{}</tbody></table>", rows(0, 300)));
    let t = id(&page.dom, "t");
    // (The body, and each row moved with its five elements.)
    let built = |moved: usize| 1 + 5 * moved;
    for _ in 0..20 {
        let first = page.dom[t].children[0];
        page.dom.insert_before(t, first, None);
    }
    assert_eq!(restyled(&mut page, &parents(&[t]), "to the end"), built(20));
    for _ in 0..20 {
        let (first, last) = (page.dom[t].children[0], *page.dom[t].children.last().unwrap());
        page.dom.insert_before(t, last, Some(first));
    }
    assert_eq!(restyled(&mut page, &parents(&[t]), "to the start"), built(20));
    let (one, other) = (page.dom[t].children[150], page.dom[t].children[10]);
    page.dom.insert_before(t, one, Some(other));
    assert_eq!(restyled(&mut page, &parents(&[t]), "from the middle"), built(1));
    let (one, next, other) = (page.dom[t].children[7], page.dom[t].children[8], page.dom[t].children[250]);
    page.dom.insert_before(t, one, Some(other));
    page.dom.insert_before(t, other, Some(next));
    assert_eq!(restyled(&mut page, &parents(&[t]), "two of them"), built(2));
    // Turned round: one of them stays.
    let mut turned = page.dom[t].children.clone();
    turned.reverse();
    page.dom[t].children = turned;
    assert_eq!(restyled(&mut page, &parents(&[t]), "turned round"), built(299));
}

/// Rows taken out at the start and as many new ones put at the end in their places of the DOM, as a script's own do.
#[test]
fn new_children_in_the_places_of_those_taken_out_leave_the_others_as_they_are() {
    let mut page = page_of("", &format!("<table><tbody id=t>{}</tbody></table>", rows(0, 300)));
    let t = id(&page.dom, "t");
    for turn in 0..5 {
        let mut changed = vec![t];
        for k in 0..20 {
            let row = page.dom[t].children[0];
            page.dom.insert_before(t, row, None);
            for cell in page.dom[row].children.clone() {
                let first = page.dom[cell].children[0];
                let holder = if page.dom[first].is_text() { cell } else { first };
                let text = page.dom[holder].children[0];
                page.dom[text].text = Some(format!("new {turn}.{k}"));
                changed.push(holder);
            }
        }
        assert_eq!(restyled(&mut page, &parents(&changed), &format!("turn {turn}")), 1 + 5 * 20);
    }
}

/// Rows added, taken out, moved and replaced at random, several at a time, where a rule, a number, a border or another row's
/// cell depends on where they are.
#[test]
fn whatever_depends_on_a_child_s_place_follows_it() {
    const CSS: [&str; 7] = [
        "",
        "tr:nth-child(2n) { background: #eee } tr:first-child { color: green } tr:last-child td { padding: 3px } tr:nth-last-child(3) { color: navy }",
        "tr + tr > td { border-top: 1px solid } .x ~ tr b { color: olive } tr:has(+ .x) { color: teal } tbody:has(> .x:nth-child(3)) { background: pink }",
        "#t { counter-reset: n } tr { counter-increment: n } td:first-child::before { content: counter(n) '. ' } .x { counter-increment: n 5 }",
        "table { border-collapse: collapse } td { border: 1px solid } .x td { border: 4px double red }",
        ".x { display: none } .y { display: contents }",
        "tbody { display: flex; flex-wrap: wrap } tr:only-child { color: red } .y { position: absolute } .x { float: left }",
    ];
    let mut seed = 0x2545_f491_u32;
    let mut pick = |count: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % count
    };
    for (of, css) in CSS.iter().enumerate() {
        let before = "<caption>of rows</caption><colgroup><col><col></colgroup><thead><tr><th>a<th>b</thead>";
        let mut page = page_of(css, &format!("<table>{before}<tbody id=t>{}</tbody><tfoot><tr><td>end</tfoot></table><p>after</p>", rows(0, 12)));
        let t = id(&page.dom, "t");
        let mut made = 0;
        for step in 0..60 {
            for _ in 0..1 + pick(4) {
                let children = page.dom[t].children.clone();
                let place = |at: usize| children.get(at).copied();
                let at = [0, children.len() / 2, children.len(), pick(children.len() + 1)][pick(4)];
                match pick(4) {
                    0 | 1 if children.len() < 20 => {
                        let row = row(&mut page.dom, made, pick(6));
                        made += 1;
                        page.dom.insert_before(t, row, place(at));
                    }
                    2 if children.len() > 4 => page.dom.detach(place(at).unwrap_or(children[0])),
                    _ if !children.is_empty() => {
                        let moved = children[pick(children.len())];
                        page.dom.insert_before(t, moved, place(at).filter(|&next| next != moved));
                    }
                    _ => {}
                }
            }
            restyled(&mut page, &parents(&[t]), &format!("rules {of}, step {step}"));
        }
    }
}

/// A new row: plain, of a class, or with a cell over three rows.
fn row(dom: &mut Dom, number: usize, kind: usize) -> ElementId {
    let class: &[(&str, &str)] = match kind {
        0 => &[("class", "x")],
        1 => &[("class", "y")],
        _ => &[],
    };
    let row = element(dom, "tr", class, None);
    for cell in 0..2 {
        let span: &[(&str, &str)] = if kind == 2 && cell == 0 { &[("rowspan", "3")] } else { &[] };
        let cell = element(dom, "td", span, Some(&format!("new {number}.{cell}")));
        let bold = element(dom, "b", &[], Some("b"));
        dom.add(cell, bold);
        dom.add(row, cell);
    }
    row
}
