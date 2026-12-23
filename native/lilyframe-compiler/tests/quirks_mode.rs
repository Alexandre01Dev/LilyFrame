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
