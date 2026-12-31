//! `::first-line` (CSS Pseudo-Elements 4 §2.1): what may be on a block's first line is compiled as it is there too, in
//! nodes of no box beside its own; which block has the line, what inherits from its style, and the page changed in place.
use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html;
use lilyframe_compiler::node::{Node, NodeId};
use lilyframe_compiler::ui::{UiContain, UiDisplay};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options, records};

fn page(css: &str, body: &str) -> CompiledPage {
    let dom = html::parse(&format!("<!doctype html><style>{css}</style><body>{body}"), false);
    let p = compile_dom(dom, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() });
    assert!(p.unsupported.is_empty(), "{:?}", p.unsupported);
    p
}

fn there(n: &Node) -> bool {
    n.style.display == UiDisplay::None && n.style.contain.has(UiContain::FirstLine)
}

/// What is under a node, as `name(...)` for a box, `"text"` for a text, those for the first line after a `*`, with their
/// font size.
fn shown(p: &CompiledPage, n: NodeId) -> String {
    let node = &p.tree.nodes[n];
    let mark = if there(node) { "*" } else { "" };
    if let Some(text) = &node.text {
        return format!("{mark}\"{text}\"{}", if there(node) { node.text_style.font_size.to_string() } else { String::new() });
    }
    let children: Vec<String> = node.children.iter().map(|&c| shown(p, c)).collect();
    let size = if there(node) { node.strut.as_ref().map_or(String::new(), |s| s.font_size.to_string()) } else { String::new() };
    let name = if there(node) { if node.line_break { "br" } else { "" } } else { node.name.as_deref().unwrap_or("") };
    format!("{mark}{name}{size}{}", if children.is_empty() { String::new() } else { format!("({})", children.join(" ")) })
}

fn named(p: &CompiledPage, name: &str) -> String {
    shown(p, p.tree.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}")))
}

const BASE: &str = "body { font: 10px/1 Arial } p { margin: 0 }";

#[test]
fn what_may_be_on_the_first_line_is_there_twice() {
    let css = format!("{BASE} #p::first-line {{ font-size: 20px }}");
    // Without a rule, nothing is.
    assert_eq!(named(&page(BASE, "<p id=p>one <b id=b>two</b></p>"), "p"), "p(\"one \" b(\"two\"))");
    assert_eq!(named(&page(&css, "<p id=p>one <b id=b>two</b></p>"), "p"), "p(*20 \"one \" *\"one \"20 b(*20 \"two\" *\"two\"20))");
    // Up to a break, or a block; not in what is laid out by itself.
    let body = "<p id=p><i id=i style='display: inline-block'>in</i>a<br id=br>b</p>";
    assert_eq!(named(&page(&css, body), "p"), "p(*20 i(\"in\") \"a\" *\"a\"20 br *br20 \"b\")");
    assert_eq!(named(&page(&css, "<div id=p>a<div id=d>b</div>c</div>"), "p"), "p(*20 \"a\" *\"a\"20 d(\"b\") \"c\")");
}

#[test]
fn the_line_has_the_style_of_the_nearest_block_it_begins() {
    let css = format!("{BASE} #out::first-line {{ font-size: 2em }} #in {{ font-size: 15px }}");
    // The rules of the block around it, over its own values.
    assert_eq!(named(&page(&css, "<div id=out><p id=in>a</p><p id=next>b</p></div>"), "out"), "out(in(*30 \"a\" *\"a\"30) next(\"b\"))");
    // A block that is not the first in it has them not; nor has a float, nor what a flex container holds.
    assert_eq!(named(&page(&css, "<div id=out><p id=first></p><p id=in>a</p></div>"), "out"), "out(first in(\"a\"))");
    assert_eq!(named(&page(&css, "<div id=out><p id=in style='float: left'>a</p>b</div>"), "in"), "in(\"a\")");
    assert_eq!(named(&page(&css, "<div id=out style='display: flex'><p id=in>a</p></div>"), "out"), "out(in(\"a\"))");
    // Its own rules are the nearest.
    let css = format!("{css} #in::first-line {{ font-size: 40px }}");
    assert_eq!(named(&page(&css, "<div id=out><p id=in>a</p></div>"), "out"), "out(in(*40 \"a\" *\"a\"40))");
}

#[test]
fn inline_boxes_inherit_from_the_line_and_only_some_properties_apply() {
    // Half the size it has there; what the page gives it is of its own.
    let css = format!("{BASE} #p::first-line {{ font-size: 40px; padding: 5px; display: block }} #b {{ font-size: 0.5em; padding-left: 1em }}");
    let p = page(&css, "<p id=p><b id=b>a</b></p>");
    assert_eq!(named(&p, "p"), "p(*40 b(*20 \"a\" *\"a\"20))");
    let boxes: Vec<f64> = p.tree.nodes.iter().filter(|n| there(n) && n.text.is_none()).map(|n| n.style.padding.left.value).collect();
    assert_eq!(boxes, [0.0, 20.0], "none of the line's, the box's in its size there");
    // What is generated is on it too, and an element without a box has what it holds there.
    let css = format!("{BASE} #p::first-line {{ font-size: 20px }} #p::before {{ content: 'x'; font-size: 2em }} #c {{ display: contents }}");
    let p = page(&css, "<p id=p><span id=c>a</span></p>");
    assert_eq!(named(&p, "p"), "p(*20 ::before(*40 \"x\" *\"x\"40) c(\"a\" *\"a\"20))");
    // A text transformed there is of the words as they were written.
    let css = format!("{BASE} #p {{ text-transform: uppercase }} #p::first-line {{ text-transform: none }}");
    assert_eq!(named(&page(&css, "<p id=p>one Two</p>"), "p"), "p(*10 \"ONE TWO\" *\"one Two\"10)");
}

#[test]
fn a_first_letter_is_on_the_line() {
    let css = format!("{BASE} #p::first-line {{ font-size: 20px }} #p::first-letter {{ font-size: 2em }}");
    let p = page(&css, "<p id=p>one two</p>");
    assert_eq!(named(&p, "p"), "p(*20 ::first-letter(\"o\") \"ne two\" *\"ne two\"20)");
    let letter = p.tree.nodes.iter().rev().find(|n| n.text.as_deref() == Some("o")).unwrap();
    assert_eq!(letter.text_style.font_size, 40.0);
    // A marker's: the spaces after it are off both.
    let css = format!("{BASE} li::first-line {{ font-size: 20px }} li {{ list-style: inside square }}");
    let p = page(&css, "<ul><li id=li> one</ul>");
    assert!(named(&p, "li").ends_with("\"one\" *\"one\"20)"), "{}", named(&p, "li"));
}

/// Pages changed in place are as compiled afresh: a word in the first line, an element that comes in it or goes, one whose
/// class changes it or the block above it, one before it.
#[test]
fn the_page_changed_in_place() {
    let css = "body { font: 10px/1 Arial } .big::first-line { font-size: 20px } .red { color: red } .none { display: none } .block { display: block }";
    let source = format!(
        "<!doctype html><style>{css}</style><body><div id=a class=big><p id=p>one <b id=b>two <i id=i>three</i></b> <u id=u class=none>four</u></p><p id=q>five</p></div>"
    );
    let options = || CompileOptions { keep_compilation: true, ..options() };
    let change = |element: &str, class: &str| {
        let dom = html::parse(&source, false);
        let mut page = compile_dom(dom.clone(), options());
        let e = id(&dom, element);
        let was = page.dom[e].attr("class").map(str::to_string);
        page.dom.nodes[e].set_attr("class", class.into());
        let mut changes = DomChanges::default();
        changes.attributes.insert(e);
        changes.note_previous(e, "class", was.as_deref());
        page.restructure(&changes).unwrap_or_else(|why| panic!("{element} {class}: {why}"));
        let mut after = dom.clone();
        after.nodes[e].set_attr("class", class.into());
        let fresh = compile_dom(after, options());
        assert_eq!(shown(&page, page.root.unwrap()), shown(&fresh, fresh.root.unwrap()), "{element} given class {class:?}");
        assert!(records(&page) == records(&fresh), "{element} given class {class:?}");
    };
    for (element, class) in [("a", ""), ("a", "red"), ("p", "red"), ("p", "big"), ("p", "none"), ("b", "red"), ("i", "red"), ("i", "block"), ("b", "none"), ("u", ""), ("q", "red")] {
        change(element, class);
    }
}

/// What is on the first line takes its case and its joined letters from what is beside it there, not from the texts of the
/// other lines.
#[test]
fn the_case_and_the_joined_letters_of_the_line() {
    let css = format!("{BASE} #a::first-line {{ font-size: 20px; text-transform: capitalize }}");
    let body = "<div id=a>on<b id=b>ce more</b> <i id=i style='display: inline-block'>x</i>up</div>";
    let shown = r#"a(*20 "on" *"On"20 b(*20 "ce more" *"ce More"20) " " *" "20 i("x") "up" *"Up"20)"#;
    assert_eq!(named(&page(&css, body), "a"), shown);
    // Two letters that join over the edge of an inline box, in the forms they have in one text.
    let css = format!("{BASE} #a::first-line {{ font-size: 20px }}");
    let letters = |body: &str| -> [String; 2] {
        let p = page(&css, body);
        [false, true].map(|first| p.tree.nodes.iter().filter(|n| there(n) == first).filter_map(|n| n.text.as_deref()).collect())
    };
    let (apart, together) = (letters("<div id=a>\u{0628}<b>\u{062A}</b></div>"), letters("<div id=a>\u{0628}\u{062A}</div>"));
    assert_eq!(apart, together);
    assert_eq!(apart[0], apart[1]);
}

/// `::first-letter`, `::first-line` and `::marker` take a few properties alone (CSS Pseudo-Elements 4 §2.1.1, §2.3.2 and §4.2).
/// Chromium 152, measured: the paragraph "pq rs" and the item of the marker "ab" are 35.58 wide, 10 more with one of the
/// first declarations, as wide with any of the others.
#[test]
fn a_pseudo_element_drops_what_it_does_not_take() {
    let compiled = |pseudo: &str, declaration: &str| {
        let css = format!("{BASE} li {{ list-style: inside 'ab' }} {pseudo} {{ color: red; {declaration} }}");
        page(&css, "<p>pq rs</p><ul><li>pq</li></ul>").tree.nodes
    };
    let taken = [
        ("p::first-letter", ["padding-left: 10px", "margin-inline-start: 10px", "letter-spacing: 10px"]),
        ("p::first-line", ["letter-spacing: 2px", "word-spacing: 10px", "font-size: 13px"]),
        ("li::marker", ["letter-spacing: 5px", "font-size: 20px", "content: 'abc'"]),
    ];
    let dropped = [
        ("p::first-letter", ["padding-inline-start: 10px", "position: absolute", "display: block"]),
        ("p::first-line", ["padding-left: 10px", "text-emphasis: dot", "text-indent: 10px"]),
        ("li::marker", ["padding-left: 10px", "display: none", "vertical-align: 20px"]),
    ];
    for (pseudo, declarations) in taken {
        for declaration in declarations {
            assert!(compiled(pseudo, declaration) != compiled(pseudo, ""), "{pseudo} {declaration}");
        }
    }
    for (pseudo, declarations) in dropped {
        for declaration in declarations {
            assert!(compiled(pseudo, declaration) == compiled(pseudo, ""), "{pseudo} {declaration}");
        }
    }
}

/// A list's item that starts with a break or a picture has no text on its first line to take the spaces of, before which its
/// marker goes: the page did not compile (found by altering style sheets at random).
#[test]
fn an_item_without_a_text_on_its_first_line_takes_its_marker() {
    for body in ["<li id=i><h1><br><svg width=20 height=20></svg></h1>", "<ul><li id=i><p><br><img src=a.png width=9 height=9>text</ul>", "<ul><li id=i><p> <br> x</ul>"] {
        let p = page(&format!("{BASE} ::first-line {{ color: red }}"), body);
        let item = p.tree.nodes.iter().position(|n| n.name.as_deref() == Some("i")).expect("an item");
        assert!(p.tree.descendants_and_self(item).iter().any(|&n| p.tree.nodes[n].name.as_deref() == Some("::marker")), "{body}: {}", shown(&p, item));
    }
}
