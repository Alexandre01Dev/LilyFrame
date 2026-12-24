//! A table's column group as the HTML parser reads it (HTML, tree construction, the "in column group" insertion mode,
//! https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-incolgroup; as Blink:
//! third_party/blink/renderer/core/html/parser/html_tree_builder.cc, kInColumnGroupMode in ProcessStartTag,
//! ProcessEndTag and ProcessCharacterBuffer, @158.0.8127.100): a `<colgroup>`, written or implied around a `<col>`,
//! holds `<col>`s, `<template>`s and white space only. Any other start tag, end tag or text ends it and is then read
//! as in the table, so that a row after a `<col>` gets its implied `<tbody>` beside the group, not a place inside it
//! (WPT css/css-tables: auto-layout-calc-width-001, dynamic-rowspan-change, column-track-merging and a dozen more).
//! The C# host's HtmlColumnGroupTests, case for case.
use lilyframe_compiler::html::{parse, Dom, ElementId, DOCUMENT};

/// A tree written `tag(child child)`, a text node `'text'`.
fn shape(dom: &Dom, e: ElementId) -> String {
    let element = &dom[e];
    if element.is_text() {
        return format!("'{}'", element.text.as_deref().unwrap_or(""));
    }
    let children: Vec<String> = element.held().map(|c| shape(dom, c)).collect();
    if children.is_empty() {
        return element.tag.clone();
    }
    format!("{}({})", element.tag, children.join(" "))
}

/// The page's first table.
fn table(dom: &Dom) -> ElementId {
    dom.find(DOCUMENT, "table").expect("a table")
}

/// A page, and its first table's tree, or its body's: each is Chromium 152.0.7977.30's (DOMParser).
const CASES: &[(&str, &str)] = &[
    // A row or a cell ends the group: the row gets its implied tbody, the cell its implied tbody and tr.
    ("<table><colgroup><col><tr><td>", "table(colgroup(col) tbody(tr(td)))"),
    ("<table><col><tr><td>", "table(colgroup(col) tbody(tr(td)))"),
    ("<table><colgroup><td>", "table(colgroup tbody(tr(td)))"),
    ("<table><colgroup><th>", "table(colgroup tbody(tr(th)))"),
    ("<table><col><td>a<td>b", "table(colgroup(col) tbody(tr(td('a') td('b'))))"),
    ("<table><colgroup><col></colgroup><tr>", "table(colgroup(col) tbody(tr))"),
    ("<table><colgroup span=2></colgroup><tr><td>a</td></tr></table>", "table(colgroup tbody(tr(td('a'))))"),
    // The other parts of a table end it too.
    ("<table><col><tbody>", "table(colgroup(col) tbody)"),
    ("<table><colgroup><tbody><tr><td>", "table(colgroup tbody(tr(td)))"),
    ("<table><col><tfoot><tr><td>f", "table(colgroup(col) tfoot(tr(td('f'))))"),
    ("<table><colgroup><col><thead><tr><th>h<tbody><tr><td>d<tfoot><tr><td>f", "table(colgroup(col) thead(tr(th('h'))) tbody(tr(td('d'))) tfoot(tr(td('f'))))"),
    ("<table><col><caption>c</caption><tr><td>", "table(colgroup(col) caption('c') tbody(tr(td)))"),
    ("<table><caption>c</caption><col span=10><tr><td>", "table(caption('c') colgroup(col) tbody(tr(td)))"),
    // Columns: those that follow one another share the implied group; a new group, or a column after a closed one,
    // starts another.
    ("<table><col><col><tr><td>", "table(colgroup(col col) tbody(tr(td)))"),
    ("<table><colgroup><col><colgroup><col><tr>", "table(colgroup(col) colgroup(col) tbody(tr))"),
    ("<table><colgroup><col></colgroup><col><tr><td>", "table(colgroup(col) colgroup(col) tbody(tr(td)))"),
    // A column after rows ends the row and its group, and gets a group of its own; the next row a new tbody.
    ("<table><tr><td>a<col><tr><td>b", "table(tbody(tr(td('a'))) colgroup(col) tbody(tr(td('b'))))"),
    ("<table><tbody><tr><td>a</td></tr></tbody><col><col><tr><td>b", "table(tbody(tr(td('a'))) colgroup(col col) tbody(tr(td('b'))))"),
    // White space stays in the group; other text ends it, the white space before it staying, and goes before the table
    // (HTML's foster parenting).
    ("<table> <col> <col> <tr> <td>x</td> </tr> </table>", "table(' ' colgroup(col ' ' col ' ') tbody(tr(' ' td('x') ' ') ' '))"),
    ("<table><colgroup> <col> </colgroup> <tr><td>", "table(colgroup(' ' col ' ') ' ' tbody(tr(td)))"),
    ("<table><colgroup> <col> x <tr><td>", "body('x ' table(colgroup(' ' col ' ') tbody(tr(td))))"),
    ("<table><col>x<col>", "body('x' table(colgroup(col) colgroup(col)))"),
    // A comment stays in it (beside the tree), any other element ends it.
    ("<table><colgroup><col><!-- c --><col><tr>", "table(colgroup(col col) tbody(tr))"),
    ("<table><colgroup><col><div>x</div><col>", "body(div('x') table(colgroup(col) colgroup(col)))"),
    ("<table><col><style>td { color: red }</style><col>", "table(colgroup(col) style colgroup(col))"),
    // End tags: its own closes it, </col> is ignored, any other ends it.
    ("<table><colgroup><col></col><col></colgroup><col>", "table(colgroup(col col) colgroup(col))"),
    ("<table><colgroup><col></tr><col>", "table(colgroup(col) colgroup(col))"),
    ("<table><col></table><p>x", "table(colgroup(col))"),
    // A template stays in it, with what it holds.
    ("<table><colgroup><template><tr><td>x</template><col><tr>", "table(colgroup(template(tr(td('x'))) col) tbody(tr))"),
    // A group or a row inside the template does not close it, nor the column group from inside it.
    ("<table><colgroup><template><tbody><tr><td>x</template><col><tr>", "table(colgroup(template(tbody(tr(td('x')))) col) tbody(tr))"),
    // In the nearest table only.
    ("<table><tr><td><table><col><tr><td>i</table><td>o", "table(tbody(tr(td(table(colgroup(col) tbody(tr(td('i'))))) td('o'))))"),
];

#[test]
fn a_column_group_holds_columns_only_and_anything_else_ends_it() {
    for &(html, tree) in CASES {
        let dom = parse(html, false);
        let of = if tree.starts_with("body") { dom.find(DOCUMENT, "body").unwrap() } else { table(&dom) };
        assert_eq!(shape(&dom, of), tree, "{html}");
        // Whatever the page: a column group's elements are columns (or templates), a row is in a row group, a cell in
        // a row.
        let mut stack = vec![DOCUMENT];
        while let Some(e) = stack.pop() {
            stack.extend(dom[e].held());
            let Some(parent) = dom[e].parent else { continue };
            let (tag, inside) = (dom[e].tag.as_str(), dom[parent].tag.as_str());
            if inside == "colgroup" && !dom[e].is_text() {
                assert!(matches!(tag, "col" | "template"), "{html}: <{tag}> in a colgroup");
            }
            if tag == "tr" {
                assert!(matches!(inside, "tbody" | "thead" | "tfoot" | "template"), "{html}: a <tr> in a <{inside}>");
            }
            if matches!(tag, "td" | "th") {
                assert_eq!(inside, "tr", "{html}: a <{tag}> in a <{inside}>");
            }
        }
    }
}

#[test]
fn the_row_after_a_column_is_implied_its_tbody_element_by_element() {
    let dom = parse("<!DOCTYPE html><table id=t><col style=\"width:50px\"><col><tr><td id=a></td><td></td></tr></table>", false);
    let table = table(&dom);
    let parts: Vec<ElementId> = dom.elements(table).collect();
    assert_eq!(parts.len(), 2);
    let (colgroup, tbody) = (parts[0], parts[1]);
    assert_eq!((dom[colgroup].tag.as_str(), dom[tbody].tag.as_str()), ("colgroup", "tbody"));
    // The implied group: no attribute of its own, the two columns and nothing else.
    assert!(dom[colgroup].attributes.is_empty());
    let cols: Vec<ElementId> = dom[colgroup].children.clone();
    assert_eq!(cols.len(), 2);
    assert!(cols.iter().all(|&c| dom[c].tag == "col" && dom[c].children.is_empty() && dom[c].parent == Some(colgroup)));
    assert_eq!(dom[cols[0]].attr("style"), Some("width:50px"));
    // The implied tbody holds the row, the row its two cells.
    assert!(dom[tbody].attributes.is_empty());
    let rows: Vec<ElementId> = dom.elements(tbody).collect();
    assert_eq!(rows.len(), 1);
    assert_eq!((dom[rows[0]].tag.as_str(), dom[rows[0]].parent), ("tr", Some(tbody)));
    let cells: Vec<ElementId> = dom.elements(rows[0]).collect();
    assert_eq!(cells.len(), 2);
    assert!(cells.iter().all(|&c| dom[c].tag == "td" && dom[c].parent == Some(rows[0])));
    assert_eq!(dom[cells[0]].id(), Some("a"));
}

#[test]
fn only_htmls_white_space_stays_in_a_column_group() {
    // Tab, line feed, form feed and space are HTML's white space: they stay (a carriage return is read as a line feed).
    let dom = parse("<table><colgroup>\t\n\u{c}\r <col>", false);
    let colgroup = dom.find(DOCUMENT, "colgroup").unwrap();
    assert_eq!(shape(&dom, table(&dom)), "table(colgroup('\t\n\u{c}\n ' col))");
    assert_eq!(dom[dom[colgroup].children[0]].text.as_deref(), Some("\t\n\u{c}\n "));
    // A no-break space is text like any other, written as a character reference or not: it ends the group.
    for nbsp in ["&nbsp;", "\u{a0}"] {
        let dom = parse(&format!("<table><colgroup> {nbsp}<col>"), false);
        let body = dom.find(DOCUMENT, "body").unwrap();
        assert_eq!(shape(&dom, body), "body('\u{a0}' table(colgroup(' ') colgroup(col)))", "{nbsp}");
    }
}
