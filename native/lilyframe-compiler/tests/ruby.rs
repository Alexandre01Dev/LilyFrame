//! Ruby (CSS Ruby 1): its annotations over their bases, one box of the line a column.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, DomChanges, compile, compile_dom};
use lilyframe_compiler::html::{self, Dom, ElementId};
use lilyframe_compiler::node::{Node, NodeId};
use lilyframe_compiler::ui::{UiContain, UiDisplay, UiLength};
use std::rc::Rc;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{element, id, records};

fn options() -> CompileOptions {
    let text_width = Some(Rc::new(|_: &str, size: f64, text: &str| Some(text.chars().filter(|&c| c != '\u{200b}').count() as f64 * size / 2.0)) as Rc<dyn Fn(&str, f64, &str) -> Option<f64>>);
    let font_faces = Some(["times new roman".to_string()].into());
    CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, text_width, font_faces, ..CompileOptions::default() }
}

fn page(css: &str, body: &str) -> CompiledPage {
    compile(&format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>"), options())
}

fn named(page: &CompiledPage, name: &str) -> Vec<NodeId> {
    let nodes = page.tree.nodes.iter().enumerate();
    nodes.filter(|(_, n)| n.name.as_deref() == Some(name)).map(|(at, _)| at as NodeId).collect()
}

fn at(page: &CompiledPage, id: NodeId) -> &Node {
    &page.tree[id]
}

/// All the text shown in a box.
fn text(page: &CompiledPage, id: NodeId) -> String {
    let n = at(page, id);
    if n.style.display == UiDisplay::None {
        return String::new();
    }
    let own = n.text.as_deref().unwrap_or("").to_string();
    n.children.iter().fold(own, |all, &child| all + &text(page, child))
}

#[test]
fn each_annotation_makes_a_column_with_what_comes_before_it() {
    let p = page("", "<p><ruby id=\"r\">ab<rp>(</rp><rt>1</rt><rp>)</rp>cd<rt>2</rt>ef</ruby></p>");
    let ruby = at(&p, named(&p, "r")[0]);
    assert_eq!(ruby.style.display, UiDisplay::Inline);
    let columns = named(&p, "#ruby-column");
    assert_eq!(columns.len(), 2);
    let shown: Vec<_> = columns.iter().map(|&c| at(&p, c).children.iter().map(|&n| text(&p, n)).collect::<Vec<_>>()).collect();
    assert_eq!(shown, [["1", "ab"], ["2", "cd"]]);
    assert_eq!(ruby.children.last().map(|&n| text(&p, n)).as_deref(), Some("ef"));
    let column = at(&p, columns[0]);
    assert_eq!(column.style.display, UiDisplay::InlineBlock);
    assert!(column.style.contain.has(UiContain::RubyColumn));
    // The annotation is out of the line's height, and the line told where it goes: how much of it is under its baseline and
    // over it, and from there to its box's edge.
    assert!(column.style.margin.top.value < 0.0, "{:?}", column.style.margin.top);
    let inset = column.style.inset;
    assert!(inset.right.value > 0.0 && inset.top.value > inset.right.value && inset.bottom.value >= inset.right.value, "{inset:?}");
}

#[test]
fn an_annotation_under_its_base_comes_after_it_and_gives_no_baseline() {
    let p = page("ruby { ruby-position: under }", "<ruby>ab<rt>1</rt></ruby>");
    let column = at(&p, named(&p, "#ruby-column")[0]);
    let shown: Vec<_> = column.children.iter().map(|&n| text(&p, n)).collect();
    assert_eq!(shown, ["ab", "1"]);
    assert!(at(&p, column.children[1]).style.contain.has(UiContain::NoBaseline));
    assert!(column.style.margin.bottom.value < 0.0 && column.style.margin.top == UiLength::Zero);
}

#[test]
fn an_annotation_outside_a_ruby_is_an_inline_box() {
    let p = page("", "<p>a<rt id=\"t\">b</rt>c</p><ruby>a<span><rt id=\"u\">b</rt></span></ruby>");
    assert!(named(&p, "#ruby-column").is_empty());
    for id in ["t", "u"] {
        assert_eq!(at(&p, named(&p, id)[0]).style.display, UiDisplay::Inline);
    }
}

#[test]
fn a_ruby_of_another_display_has_no_columns() {
    let p = page("ruby { display: inline } #b { display: ruby } #c { display: ruby-text }", "<ruby>ab<rt>1</rt></ruby>");
    assert!(named(&p, "#ruby-column").is_empty());
    let p = page("#b { display: ruby } #c { display: ruby-text }", "<div id=\"b\">ab<div id=\"c\">1</div></div>");
    assert_eq!(named(&p, "#ruby-column").len(), 1);
    let p = page("#b { display: block ruby }", "<div id=\"b\">ab<rt>1</rt></div>");
    assert_eq!(at(&p, named(&p, "b")[0]).style.display, UiDisplay::Block);
    assert_eq!(named(&p, "#ruby-column").len(), 1);
}

#[test]
fn a_wide_annotation_goes_over_the_text_beside() {
    let margins = |css: &str, body: &str| {
        let p = page(&format!("ruby, p {{ font-size: 16px }} {css}"), body);
        let margin = at(&p, named(&p, "#ruby-column")[0]).style.margin;
        [margin.left.value as f64, margin.right.value as f64]
    };
    // A base 8 wide under an annotation of 32 (8 characters of 8 px), 12 of room at each side: at most 4 are taken.
    let ruby = "<ruby>a<rt>12345678</rt></ruby>";
    assert_eq!(margins("", &format!("<p>before{ruby}after</p>")), [-4.0, -4.0]);
    assert_eq!(margins("", &format!("<p>{ruby}after</p>")), [0.0, -4.0]);
    assert_eq!(margins("ruby { ruby-overhang: none }", &format!("<p>before{ruby}after</p>")), [0.0, 0.0]);
    // Over a text in an inline box; not over a larger text, nor over a box.
    assert_eq!(margins("", &format!("<p><b>before</b>{ruby}<img></p>")), [-4.0, 0.0]);
    assert_eq!(margins("p { font-size: 20px }", &format!("<p>before{ruby}after</p>")), [0.0, 0.0]);
    // Over the ideographic spaces only.
    assert_eq!(margins("ruby { ruby-overhang: spaces }", &format!("<p>before{ruby}\u{3000}after</p>")), [0.0, -8.0]);
    // No more than half the text beside (all of its item, not its last letter), through the inline boxes on the way.
    let large = |body: &str| margins("rt { font-size: 16px }", body);
    assert_eq!(large(&format!("<p>b{ruby}after</p>")), [-4.0, -8.0]);
    assert_eq!(large(&format!("<p>b<i style=\"padding: 3px\">{ruby}</i><b></b><u>af</u></p>")), [-4.0, -8.0]);
    // Nothing over what is no text, past what is out of the flow, nor over a base without text or `space-between`.
    assert_eq!(large(&format!("<p>before<wbr>{ruby}<br>after</p>")), [0.0, 0.0]);
    assert_eq!(large(&format!("<p>before<i style=\"position: absolute\">x</i>{ruby}{ruby}</p>")), [0.0, 0.0]);
    assert_eq!(large("<p>before<ruby><rt>12345678</rt></ruby>after</p>"), [0.0, 0.0]);
    assert_eq!(margins("ruby { ruby-align: space-between }", &format!("<p>before{ruby}after</p>")), [0.0, 0.0]);
}

/// The white space of a line goes through its rubies, a base first, then its annotation, then what follows.
#[test]
fn white_space_collapses_through_the_columns_of_a_line() {
    let shown = |body: &str| {
        let p = page("", &format!("<p id=\"p\">{body}</p>"));
        text(&p, named(&p, "p")[0]).replace('\u{a0}', "_").replace('\u{2060}', "")
    };
    // (A kept space at an edge of a base is a no-break one, `_`; an annotation comes before its base in the tree, its own spaces there
    // until its line is laid out.)
    assert_eq!(shown("a<ruby> b <rt> 1 </rt></ruby> c"), "a 1 _b_c");
    assert_eq!(shown("a <ruby> b<rt>1</rt></ruby> c"), "a 1b c");
    assert_eq!(shown("a<ruby>b <rt>1</rt></ruby>"), "a1b");
    assert_eq!(shown("a<ruby>b <rt>1</rt></ruby><br>c"), "a1bc");
    assert_eq!(shown("a<ruby>b <rt>1</rt></ruby>c"), "a1b_c");
    assert_eq!(shown("<span style=\"white-space: pre\">a <ruby> b <rt>1</rt></ruby></span>").chars().filter(|c| !c.is_alphanumeric()).count(), 3);
}

/// Compiled in place after a change to its DOM, a ruby and what is beside it are as the changed page compiled whole.
#[test]
fn a_ruby_follows_the_changes_in_it_and_beside_it() {
    fn attributes(dom: &mut Dom, name: &str, value: &str) -> DomChanges {
        let e = id(dom, name);
        dom[e].set_attr("class", value.to_string());
        DomChanges { attributes: [e].into(), ..Default::default() }
    }
    fn parents(list: &[ElementId]) -> DomChanges {
        DomChanges { parents: list.iter().copied().collect(), ..Default::default() }
    }
    let css = "p:hover { color: red } .big { font-size: 30px } .off { display: none } .out { position: absolute } .pre { white-space: pre }";
    let body = "<p id=p>before<b id=b> x</b><ruby id=r><i id=i>a </i><rt id=t>12345678 </rt></ruby> after<u id=u>z</u></p>";
    let changes: [(&str, &dyn Fn(&mut Dom) -> DomChanges); 11] = [
        ("the annotation is larger", &|dom| attributes(dom, "t", "big")),
        ("the annotation goes", &|dom| attributes(dom, "t", "off")),
        ("the base is larger", &|dom| attributes(dom, "i", "big")),
        ("the ruby is larger", &|dom| attributes(dom, "r", "big")),
        ("the text beside goes", &|dom| attributes(dom, "b", "off")),
        ("the text beside leaves the flow", &|dom| attributes(dom, "b", "out")),
        ("the ruby keeps its spaces", &|dom| attributes(dom, "r", "pre")),
        ("the block keeps its spaces", &|dom| attributes(dom, "p", "pre")),
        ("a text is added in the base", &|dom| {
            let (i, more) = (id(dom, "i"), element(dom, "s", &[], Some(" more ")));
            dom.add(i, more);
            parents(&[i])
        }),
        ("a text is added in the annotation", &|dom| {
            let (t, more) = (id(dom, "t"), element(dom, "s", &[], Some(" more ")));
            dom.add(t, more);
            parents(&[t])
        }),
        ("a text is added after", &|dom| {
            let (p, more) = (id(dom, "p"), element(dom, "s", &[], Some(" more ")));
            dom.add(p, more);
            parents(&[p])
        }),
    ];
    for (what, change) in changes {
        let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>");
        let mut page = compile_dom(html::parse_with(&html, false, true), options());
        let changes = change(&mut page.dom);
        if let Err(why) = page.restructure(&changes) {
            panic!("{what}: not compiled in place ({why})");
        }
        let whole = compile_dom(page.dom.clone(), options());
        assert!(records(&page) == records(&whole), "{what}");
    }
}

#[test]
fn ruby_s_values_are_read_back_and_inherited() {
    for (value, valid) in [("under", true), ("over", true), ("below", false)] {
        assert_eq!(!page(&format!("@supports (ruby-position: {value}) {{ #a::before {{ content: 'x' }} }}"), "<p id=\"a\">a</p>").tree.nodes.iter().all(|n| n.name.as_deref() != Some("::before")), valid, "{value}");
    }
    let p = page("p { ruby-position: under }", "<p><ruby>ab<rt>1</rt></ruby></p>");
    assert!(at(&p, named(&p, "#ruby-column")[0]).style.margin.bottom.value < 0.0);
}
