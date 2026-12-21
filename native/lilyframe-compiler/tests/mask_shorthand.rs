//! A mask shorthand without a picture, given by another rule (svelte.dev's icons), and a placeholder's own case.

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};

fn page(css: &str, body: &str) -> CompiledPage {
    let options = CompileOptions {
        best_effort: true,
        viewport_width: 400.0,
        viewport_height: 300.0,
        resolve_image: Some(std::rc::Rc::new(|url: &str| Some(url.to_string()))),
        ..CompileOptions::default()
    };
    compile(&format!("<!doctype html><style>{css}</style>{body}"), options)
}

#[test]
fn a_mask_without_a_picture_keeps_its_place_for_the_one_another_rule_gives() {
    for (css, want) in [
        ("#a { mask: none 50%/calc(100% - 10px) no-repeat } #a { mask-image: url(a.svg) }", ("50%", "calc(100% - 10px)", "no-repeat")),
        ("#a { -webkit-mask: none center/20px 30px repeat-x; -webkit-mask-image: url(a.svg) }", ("center", "20px 30px", "repeat-x")),
        ("#a { mask: none; mask-image: url(a.svg) }", ("0% 0%", "auto", "repeat")),
    ] {
        let page = page(css, "<div id=a>x</div>");
        let node = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap();
        let mask = node.mask.as_deref().unwrap_or_else(|| panic!("{css}: no mask"));
        assert_eq!((mask.position.as_str(), mask.size.as_str(), mask.repeat.as_str()), want, "{css}");
    }
    // A background's shorthand the same.
    let shorthand = page("#a { background: none center/calc(100% - 10px) no-repeat; background-image: url(a.png) }", "<div id=a>x</div>");
    let image = shorthand.tree.nodes.iter().find_map(|n| n.image.clone().or_else(|| n.background.clone())).expect("a background");
    assert_eq!((image.position.as_str(), image.size.as_str(), image.repeat.as_str()), ("center", "calc(100% - 10px)", "no-repeat"));
    // No picture at all: no mask.
    let page = page("#a { mask: none center/20px no-repeat }", "<div id=a>x</div>");
    assert!(page.tree.nodes.iter().all(|n| n.mask.is_none()));
}

#[test]
fn a_placeholder_has_its_own_case() {
    let placeholder = |css: &str| {
        let page = page(css, "<input id=a placeholder='Search Here'>");
        page.tree.nodes.iter().find_map(|n| n.field.as_ref().map(|f| f.placeholder.clone())).expect("a field")
    };
    assert_eq!(placeholder("#a::placeholder { text-transform: lowercase }"), "search here");
    assert_eq!(placeholder("#a { text-transform: uppercase }"), "SEARCH HERE");
    assert_eq!(placeholder("#a { text-transform: uppercase } #a::placeholder { text-transform: none }"), "Search Here");
    assert_eq!(placeholder(""), "Search Here");
}
