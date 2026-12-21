//! A page shown without its scripts (`set_scripting(false)`, FrogLight's --scripts off): what its noscripts hold is read
//! and shown, their style sheets with the page's, as Chromium shows it with JavaScript off.

use lilyframe_compiler::compiler::{compile, CompiledPage};
use lilyframe_compiler::site::{desktop_options, set_scripting};
use lilyframe_compiler::ui::UiDisplay;

const PAGE: &str = "<!doctype html><html><head>
<style>#box { width: 10px; height: 10px; background: red } @media (scripting: none) { #box { height: 30px } }</style>
<noscript><style>#box { width: 20px } #loading { display: none }</style></noscript></head>
<body><div id=box></div><p id=loading>Loading</p><noscript><p id=off>JavaScript is <b>off</b></p></noscript></body></html>";

/// Whether the element of this id is in the page, and displayed.
fn shown(page: &CompiledPage, id: &str) -> bool {
    page.tree.nodes.iter().any(|n| n.name.as_deref() == Some(id) && n.style.display != UiDisplay::None)
}

fn size(page: &CompiledPage) -> (f64, f64) {
    let node = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("box")).unwrap();
    (node.style.width.value, node.style.height.value)
}

// (One test: the setting is the process's.)
#[test]
fn a_page_without_its_scripts_shows_its_noscripts() {
    let with = compile(PAGE, desktop_options(400.0, 300.0));
    assert_eq!((size(&with), shown(&with, "loading"), shown(&with, "off")), ((10.0, 10.0), true, false));
    set_scripting(false);
    let without = compile(PAGE, desktop_options(400.0, 300.0));
    set_scripting(true);
    assert_eq!((size(&without), shown(&without, "loading"), shown(&without, "off")), ((20.0, 30.0), false, true));
}
