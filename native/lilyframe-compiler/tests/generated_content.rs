//! Generated content (CSS Generated Content 3): images, an element's own `content`, `attr()` as a substitution
//! function (CSS Values 5 §7.7), what makes a `content` invalid, and counters in style containment.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, DomChanges, compile, compile_dom};
use lilyframe_compiler::html;
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::{UiDisplay, UiLength};
use std::rc::Rc;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options, records};

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>");
    compile(
        &html,
        CompileOptions {
            best_effort: true,
            viewport_width: 400.0,
            viewport_height: 300.0,
            image_size: Some(Rc::new(|source: &str| source.ends_with("cat.png").then_some((98.0, 99.0)))),
            resolve_image: Some(Rc::new(|source: &str| Some(source.to_string()))),
            ..CompileOptions::default()
        },
    )
}

fn node(page: &CompiledPage, id: &str) -> NodeId {
    page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// The text the page shows, its generated boxes' in it.
fn text(page: &CompiledPage) -> String {
    page.tree.descendants_and_self(page.root.unwrap()).iter().filter_map(|&n| page.tree[n].text.clone()).collect()
}

/// WPT CSS2 `quotes-036`: the core takes no line break with children, and refused the page.
#[test]
fn a_line_break_generates_nothing() {
    let p = page(
        "* { quotes: '<' '>' '(' ')' } br::before, wbr::after, i::before { content: open-quote; counter-increment: n } i::after { content: counter(n) }",
        "<p>a<br id=b>b<wbr>c<i>d</i></p>",
    );
    assert!(p.tree[node(&p, "b")].children.is_empty());
    assert_eq!(text(&p).replace(['\n', '\u{200b}'], ""), "abc<d1");
}

#[test]
fn an_attribute_is_substituted_in_any_property() {
    let of = |css: &str, attributes: &str| {
        let p = page(&format!("#a {{ width: 5px; {css} }}"), &format!("<div id=\"a\" {attributes}></div>"));
        p.tree[node(&p, "a")].style.width
    };
    assert_eq!(of("width: attr(data-w px)", "data-w=\"30\""), UiLength::Points(30.0));
    assert_eq!(of("width: attr(data-w type(<length>))", "data-w=\"2em\""), UiLength::Points(32.0));
    assert_eq!(of("width: attr(data-w type(<length>), 12px)", "data-w=\"red\""), UiLength::Points(12.0));
    assert_eq!(of("width: attr(data-w px, 7px)", ""), UiLength::Points(7.0));
    assert_eq!(of("width: calc(attr(data-w number) * 1px + 1px)", "data-w=\"9\""), UiLength::Points(10.0));
    // Invalid at computed-value time: the width is its initial value.
    assert_eq!(of("width: attr(data-w px)", "data-w=\"wide\""), UiLength::Auto);
    // A string is no length.
    assert_eq!(of("width: attr(data-w)", "data-w=\"30px\""), UiLength::Auto);
}

#[test]
fn an_attribute_changed_changes_what_reads_it() {
    let source = "<!DOCTYPE html><html><head><style>div { width: attr(data-w px); color: red } div::before { content: attr(data-t) } p:hover { color: red }</style></head>\
        <body><div id=\"a\" data-w=\"30\" data-t=\"x\">a</div><div id=\"b\" data-w=\"40\" data-t=\"y\">a</div></body></html>";
    let mut page = compile_dom(html::parse_with(source, false, true), options());
    let (a, b) = (id(&page.dom, "a"), id(&page.dom, "b"));
    let width = |page: &CompiledPage, e| page.tree[page.element_nodes().expect("states").of(e)].style.width;
    assert_eq!((width(&page, a), width(&page, b)), (UiLength::Points(30.0), UiLength::Points(40.0)));
    page.dom[a].set_attr("data-w", "50".into());
    page.dom[a].set_attr("data-t", "z".into());
    if page.restructure(&DomChanges { attributes: [a].into_iter().collect(), ..Default::default() }).is_err() {
        page = compile_dom(page.dom.clone(), options());
    }
    assert_eq!((width(&page, a), width(&page, b)), (UiLength::Points(50.0), UiLength::Points(40.0)));
    assert_eq!(records(&page), records(&compile_dom(page.dom.clone(), options())));
}

#[test]
fn a_generated_box_shows_its_images_among_its_text() {
    let p = page("#a::before { content: 'x' url(cat.png) 'y' / 'a cat' }", "<div id=\"a\"></div>");
    let before = p.tree[node(&p, "a")].children[0];
    let kids = &p.tree[before].children;
    assert_eq!(kids.len(), 3);
    assert_eq!((p.tree[kids[0]].text.as_deref(), p.tree[kids[2]].text.as_deref()), (Some("x"), Some("y")));
    assert_eq!((p.tree[kids[1]].style.width, p.tree[kids[1]].style.height), (UiLength::Points(98.0), UiLength::Points(99.0)));
}

/// `content: url()` on an element makes it a replaced one, what it holds not shown (CSS Content 3 §1.2).
#[test]
fn an_element_is_replaced_by_the_image_of_its_content() {
    let p = page("#a, #b { content: url(cat.png) } #a::before { content: 'x' } #b { width: 49px }", "<div id=\"a\">text</div><div id=\"b\"></div>");
    assert_eq!(text(&p), "");
    let a = &p.tree[node(&p, "a")];
    assert!(a.image.is_some() && a.children.is_empty());
    assert_ne!(a.style.display, UiDisplay::Inline);
}

#[test]
fn an_invalid_content_leaves_the_one_before() {
    for wrong in ["counter()", "counters(a)", "counter(a b)", "'x' 5px", "foo"] {
        assert_eq!(text(&page(&format!("#a::before {{ content: 'k'; content: {wrong} }}"), "<div id=\"a\"></div>")), "k", "{wrong}");
    }
}

/// A counter goes on after the element that made it only where their parent has none of its name (CSS Lists 3 §4.4.1;
/// each as Chromium 152 shows it).
#[test]
fn a_counter_goes_on_where_the_parent_has_none() {
    let css = ".r1 { counter-reset: c 1 } .r4 { counter-reset: c 4 } .r8 { counter-reset: c 8 } .i2 { counter-increment: c 2 } .cs { contain: style }
        .b4::before { counter-reset: c 4; content: '' } .b4i::before { counter-reset: c 4; counter-increment: c 16; content: '' }
        .a4::after { counter-reset: c 4; content: '' } .bi::before { counter-increment: c 4; content: '' } u::before { content: counters(c, '.') ' ' }";
    for (body, shown) in [
        ("<div class=r1><div><b class=r4></b><u></u></div></div>", "1 "),
        ("<div class=r1></div><div><b class=r4></b><u></u></div>", "1 "),
        ("<div class=r1></div><div class=b4><u></u></div>", "1 "),
        ("<div class=r1></div><div><b class=r4><u></u></b></div>", "1.4 "),
        ("<div class=r1></div><div><b class=r4></b><div><u></u></div></div>", "1 "),
        ("<div class=i2></div><div><b class=r4></b><u></u></div>", "2 "),
        ("<div class=b4><u></u></div>", "4 "),
        ("<div class=r1><div class=b4><u></u></div></div>", "1 "),
        ("<div class=r1><div class=b4i><u></u><u></u></div><u></u></div>", "1 1 1 "),
        ("<div class=r1><div class=a4></div><u></u></div>", "1 "),
        ("<div class=r1><div><b class='r4 i2'></b><u></u></div><u></u></div>", "1 1 "),
        ("<div class=r1></div><div><b class=r4></b><b><b class=r8></b><u></u></b><u></u></div><u></u>", "1 1 1 "),
        ("<div class=r1><div class='r4 b4i'><u></u></div></div>", "1.4 "),
        ("<div class=r1><div class=r4><b class=r8></b><u></u></div><u></u></div>", "1.4 1 "),
        ("<div class=r1><div class=r1></div><div class=r4></div><u></u></div>", "1 "),
        ("<div class=r1></div><div class=cs><b class=r4></b><u></u></div><u></u>", "1.4 1 "),
        ("<div class=r1><div class=cs><div class=i2></div><b class=r4></b><u></u></div><u></u></div>", "1.4 1 "),
        ("<div class=bi><u></u></div><u></u>", "4 0 "),
        ("<div class=r1><div class='b4 i2'><u></u></div><u></u></div>", "3 3 "),
        ("<div><b class=r1></b></div><div><b class=r4></b></div><u></u>", "0 "),
        ("<b class=r1></b><b class=r4></b><u></u>", "4 "),
        ("<div class=r1><div class=r4><div class=r8><u></u></div><u></u></div><u></u></div>", "1.4.8 1.4 1 "),
    ] {
        assert_eq!(text(&page(css, &format!("<div>{body}</div>"))), shown, "{body}");
    }
}

/// Counters and quotes changed in an element of style containment are its own (CSS Contain 2 §3.4).
#[test]
fn style_containment_keeps_counters_and_quotes_in() {
    let css = "i { counter-increment: n } i::before { content: counter(n) ' ' } q { quotes: '<' '>' '(' ')' }";
    let shown = |contain: &str| text(&page(css, &format!("<body style=\"counter-reset: n\"><div style=\"contain: {contain}\"><i></i><i></i></div><i></i>")));
    assert_eq!(shown("none"), "1 2 3 ");
    assert_eq!(shown("style"), "1 2 1 ");
    let quotes = |contain: &str| {
        text(&page(&format!("{css} #o::before {{ content: open-quote }}"), &format!("<div style=\"contain: {contain}\"><b id=\"o\"></b></div><q>x</q>")))
    };
    assert_eq!(quotes("none"), "\u{201c}(x)");
    assert_eq!(quotes("style"), "\u{201c}<x>");
}

/// A generated picture that gives no size is as wide as its container lets it, as high as its ratio says, and asks nothing of
/// a container as wide as what it holds: an SVG of a view box alone; a gradient, of no height (Chromium 152, WPT css-content
/// `pseudo-element-replaced-before-after.tentative`).
#[test]
fn a_generated_picture_without_a_size_is_as_wide_as_its_container() {
    let picture = |content: &str| {
        let html = format!("<!DOCTYPE html><style>#a::before {{ content: {content}; width: 50px; height: 30px }}</style><div id=a>x</div>");
        let p = compile(
            &html,
            CompileOptions {
                best_effort: true,
                site: Some(("/site".into(), "/site".into())),
                image_size: Some(Rc::new(|source: &str| Some(if source.ends_with("cat.png") { (98.0, 99.0) } else { (37.5, 150.0) }))),
                resolve_image: Some(Rc::new(|source: &str| Some(source.to_string()))),
                ..CompileOptions::default()
            },
        );
        let before = p.tree[node(&p, "a")].children[0];
        let image = &p.tree[p.tree[before].children[0]];
        (image.style.width, image.style.height, image.style.aspect_ratio, image.natural.as_deref().copied())
    };
    let ratio = |sides: &str| format!("url(\"data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' {sides}/>\")");
    assert_eq!(picture("url(cat.png)"), (UiLength::Points(98.0), UiLength::Points(99.0), 0.0, None));
    assert_eq!(picture(&ratio("viewBox='0 0 10 40'")), (UiLength::Stretch, UiLength::Auto, -0.25, Some((0.0, 0.0))));
    assert_eq!(picture("linear-gradient(red, blue)"), (UiLength::Stretch, UiLength::Points(0.0), 0.0, Some((0.0, 0.0))));
}

/// `quotes: auto` writes the marks of the language around the element (Chromium 152, each read in a font where no two are as
/// wide; WPT css-content `quotes-004` to `-023`).
#[test]
fn a_quotation_has_the_marks_of_its_language() {
    for (languages, marks) in [
        ("en es es-ES es-419 pt pt-BR hy ko zh zh-TW zh-Hans ti bs zz x-nl", "“”‘’"),
        ("fr fr-BE", "«»«»"),
        ("fr-CH am fa fa-AF az-Cyrl", "«»‹›"),
        ("fr-CA", "«»”“"),
        ("nb nn no", "«»‘’"),
        ("ru uk", "«»„“"),
        ("ca el it it-CH es-US pt-PT pt_PT pt-AO", "«»“”"),
        ("nl NL nl_BE ti-ER", "‘’‘’"),
        ("ar ur ar-MA", "”“’‘"),
        ("fi he sv", "””’’"),
        ("cs de de-CH et hr sk sl bs-Cyrl", "„“‚‘"),
        ("bg lt", "„“„“"),
        ("pl ro", "„”«»"),
        ("hu", "„”»«"),
        ("sr sr-Latn", "„”’’"),
        ("ja zh-Hant zh-Hant-HK", "「」『』"),
    ] {
        let marks: Vec<char> = marks.chars().collect();
        let shown = format!("{}{}{}{}", marks[0], marks[2], marks[3], marks[1]);
        for language in languages.split(' ') {
            assert_eq!(text(&page("", &format!("<div lang={language}><q><q></q></q></div>"))), shown, "{language}");
        }
    }
}

#[test]
fn an_escaped_line_break_in_a_string_is_no_text() {
    let p = page("#a::before { content: \"one\\\n   two\\00000a\n   three\" }", "<div id=\"a\"></div>");
    assert_eq!(text(&p), "one two three");
}

#[test]
fn a_string_goes_past_the_white_space_of_an_escape() {
    use lilyframe_compiler::css_parser::string_end;
    // (Where the string closes; at a line feed that no escape takes, it is cut there.)
    for (css, end) in [("'\\a\n b' c", 6), ("'\\00000a\nb'", 10), ("'\\00000ab\n'", 9), ("'\\a\n\nb'", 4), ("'\\\nb'", 4), ("'\\a", 3)] {
        assert_eq!(string_end(css, 0), end, "{css:?}");
    }
}

#[test]
fn an_element_without_a_box_contains_no_counters() {
    let of = |display: &str| {
        let css = format!("#a {{ counter-reset: n 9 }} #b {{ contain: style; display: {display} }} span {{ counter-increment: n 5 }} span::after {{ content: counter(n) }}");
        text(&page(&css, "<div id=\"a\"></div><div id=\"b\"><span></span></div>"))
    };
    assert_eq!(of("contents"), "14");
    assert_eq!(of("block"), "5");
}

#[test]
fn a_first_letter_inherits_from_the_box_its_text_is_in() {
    let p = page("#a::first-letter { color: blue } #b { font-size: 40px }", "<div id=\"a\"><span id=\"b\">C</span></div>");
    let letter = p.tree.nodes.iter().position(|n| n.name.as_deref() == Some("::first-letter")).expect("a letter");
    assert_eq!(p.tree[p.tree[letter].children[0]].text_style.font_size, 40.0);
}
