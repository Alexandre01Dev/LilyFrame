//! The html element of a quirks-mode document and its body fill the viewport (Quirks Mode §3.5 and §3.6, Chromium's
//! `LayoutBox::StretchesToViewport`): `UiMarginTrim::Fills` on them, which the core reads, with an auto height, in the
//! flow, block-level and horizontal; never in standards mode.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::ui::{UiMarginTrim, UiTextFlags};

fn page(html: &str) -> CompiledPage {
    compile(html, CompileOptions { best_effort: true, viewport_width: 1000.0, viewport_height: 700.0, ..CompileOptions::default() })
}

/// Whether the html element, the body and the element `#d` fill.
fn fills(page: &CompiledPage) -> (bool, bool, bool) {
    let of = |tag: &str| {
        page.elements.iter().find(|e| e.tag == tag).is_some_and(|e| page.tree[e.node].style.margin_trim.has(UiMarginTrim::Fills))
    };
    let d = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("d")).is_some_and(|n| n.style.margin_trim.has(UiMarginTrim::Fills));
    (of("html"), of("body"), d)
}

/// Whether the boxes `#d`, `#s` and `#l` give their lines nothing without a text of their own, and `#d` lets percentage
/// heights through.
fn old(page: &CompiledPage) -> ([bool; 3], bool) {
    let style = |name: &str| &page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(name)).expect(name).style;
    (["d", "s", "l"].map(|name| style(name).text_flags.0 & UiTextFlags::Hollow.0 != 0), style("d").margin_trim.has(UiMarginTrim::Passes))
}

#[test]
fn lines_and_percentage_heights_of_old_pages() {
    let body = "<html><body><div id=d><span id=s>x</span></div><ul><li id=l>x</li></ul></body></html>";
    let doctype = |public: &str, system: &str| format!("<!DOCTYPE html PUBLIC \"{public}\"{system}>{body}");
    let system = " \"http://www.w3.org/TR/html4/loose.dtd\"";
    // Quirks mode; limited quirks (Chromium 152: an image alone on its line); neither.
    assert_eq!(old(&page(body)), ([true, true, false], true));
    assert_eq!(old(&page(&doctype("-//W3C//DTD HTML 4.01 Transitional//EN", ""))), ([true, true, false], true));
    for public in ["-//W3C//DTD HTML 4.01 Transitional//EN", "-//W3C//DTD HTML 4.01 Frameset//EN", "-//W3C//DTD XHTML 1.0 Transitional//EN"] {
        assert_eq!(old(&page(&doctype(public, system))), ([true, true, false], false), "{public}");
    }
    assert_eq!(old(&page(&doctype("-//W3C//DTD HTML 4.01//EN", system))), ([false; 3], false));
    assert_eq!(old(&page(&format!("<!DOCTYPE html>{body}"))), ([false; 3], false));
    // Percentage heights go up through no absolute box, no flex container and no box with a height.
    for style in ["position: absolute", "display: flex", "height: 10px", "height: min-content"] {
        assert_eq!(old(&page(&body.replace("id=d", &format!("id=d style='{style}'")))), ([true, true, false], false), "{style}");
    }
}

#[test]
fn a_quirks_mode_html_element_and_body_fill_the_viewport() {
    let body = |style: &str| format!("<html><head><style>{style}</style></head><body><div id=d>x</div></body></html>");
    assert_eq!(fills(&page(&body(""))), (true, true, false));
    // A doctype that keeps quirks mode, and one that does not.
    assert_eq!(fills(&page(&format!("<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 3.2 Final//EN\">{}", body("")))), (true, true, false));
    assert_eq!(fills(&page(&format!("<!DOCTYPE html>{}", body("")))), (false, false, false));
    // A height of its own, a float, an absolute position, an inline body or a vertical one: not the body.
    for style in [
        "body { height: 50% }",
        "body { height: 300px }",
        "body { float: left }",
        "body { position: absolute }",
        "body { position: fixed }",
        "body { display: inline }",
        "body { writing-mode: vertical-rl }",
    ] {
        assert_eq!(fills(&page(&body(style))), (true, false, false), "{style}");
    }
    // Its own margins and a flex body still fill; an html element with a height does not, its body does.
    assert_eq!(fills(&page(&body("body { margin: 20px; display: flex }"))), (true, true, false));
    assert_eq!(fills(&page(&body("html { height: 100% }"))), (false, true, false));
}

/// The style and the text style of the box `#name`'s first text.
fn text_of(page: &CompiledPage, name: &str) -> (f64, u32) {
    let tree = &page.tree;
    let named = tree.descendants_and_self(page.root.unwrap()).into_iter().find(|&n| tree[n].name.as_deref() == Some(name)).expect(name);
    let text = tree.descendants_and_self(named).into_iter().find(|&n| tree[n].text.is_some()).expect("a text");
    (tree[text].text_style.font_size, tree[text].text_style.rgba)
}

#[test]
fn an_old_page_s_tables_take_their_letters_from_the_body_alone() {
    let html = |doctype: &str| {
        format!(
            "{doctype}<style>body {{ color: green }} @media (min-width: 1100px) {{ body {{ color: blue }} }} div {{ color: red; font-size: 30px }}</style>\
             <body><div id=d>x<table><tr><td id=t>x</td></tr></table></div></body>"
        )
    };
    let wide = |html: &str, width: f64| compile(html, CompileOptions { viewport_width: width, viewport_height: 700.0, states: true, best_effort: true, ..CompileOptions::default() });
    let (old, new) = (html(""), html("<!DOCTYPE html>"));
    let color = |page: &CompiledPage, name: &str| text_of(page, name).1;
    let page = wide(&old, 1000.0);
    assert_eq!((text_of(&page, "d").0, text_of(&page, "t").0), (30.0, 16.0));
    assert_ne!(color(&page, "t"), color(&page, "d"));
    let standard = wide(&new, 1000.0);
    assert_eq!(text_of(&standard, "t"), text_of(&standard, "d"));
    // The body's colour changes: the tables' follows, whatever is between.
    let blue = wide(&old, 1200.0);
    assert_ne!(color(&blue, "t"), color(&page, "t"));
    for restructures in [false, true] {
        let mut resized = wide(&old, 1000.0);
        resized.set_restructures(restructures);
        resized.resize(1200.0, 700.0);
        assert_eq!(color(&resized, "t"), color(&blue, "t"), "restructures: {restructures}");
    }
}

#[test]
fn an_old_page_may_leave_out_units_and_hashes() {
    use lilyframe_compiler::ui::UiLength;
    let html = |doctype: &str| {
        format!(
            "{doctype}<style>div {{ width: 50px; width: 100; margin: 1 2; background-color: ff0000 }}</style>\
             <body><div id=a>x</div><form id=f>x</form><table><tr><td id=c style='height: 40'>x</td></tr></table>\
             <p id=p style='height: 7'>x</p></body>"
        )
    };
    let style = |page: &CompiledPage, name: &str| page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(name)).expect(name).style.clone();
    let (old, new) = (page(&html("")), page(&html("<!DOCTYPE html>")));
    let (a, b) = (style(&old, "a"), style(&new, "a"));
    assert_eq!((a.width, a.margin.left, a.rgba != 0), (UiLength::Points(100.0), UiLength::Points(2.0), true));
    assert_eq!((b.width, b.margin.left, b.rgba != 0), (UiLength::Points(50.0), UiLength::Points(0.0), false));
    assert_eq!((style(&old, "p").height, style(&new, "p").height), (UiLength::Points(7.0), UiLength::Auto));
    assert_eq!((style(&old, "f").margin.bottom, style(&new, "f").margin.bottom), (UiLength::Points(16.0), UiLength::Points(0.0)));
    assert!(style(&old, "c").margin_trim.has(UiMarginTrim::WholeHeight));
}
