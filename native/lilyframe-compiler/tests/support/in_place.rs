//! What the tests of pages restyled and restructured in place share: the options FrogLight compiles with, every node's
//! record in tree order (to compare a page changed in place with the same DOM compiled again), and the DOM's elements
//! found and made. Included by `#[path]`.
#![allow(dead_code)]

use lilyframe_compiler::compiler::{CompileOptions, CompiledPage};
use lilyframe_compiler::html::{Dom, Element, ElementId, DOCUMENT};
use lilyframe_compiler::record::record;
use std::collections::HashMap;

/// As FrogLight compiles a page (best effort: what the compiler cannot do yet is approximated, the page still shown).
pub fn options() -> CompileOptions {
    CompileOptions { color_scheme_dark: Some(false), ..lilyframe_compiler::site::desktop_options(800.0, 600.0) }
}

/// Every node's record, the page's tree in order.
pub fn records(page: &CompiledPage) -> Vec<Vec<u8>> {
    let root = page.root.expect("compiled");
    let order = page.tree.descendants_and_self(root);
    let index: HashMap<_, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    order.iter().map(|&n| record(&page.tree, n, &index)).collect()
}

/// The element with this id attribute.
pub fn id(dom: &Dom, name: &str) -> ElementId {
    dom.find_by_id(DOCUMENT, name).unwrap_or_else(|| panic!("#{name}"))
}

/// A new element (with a text in it, when given) in the DOM, not yet in the tree.
pub fn element(dom: &mut Dom, tag: &str, attrs: &[(&str, &str)], text: Option<&str>) -> ElementId {
    let mut e = Element::new(tag);
    for (k, v) in attrs {
        e.set_attr(k, v.to_string());
    }
    let e = dom.create(e);
    if let Some(t) = text {
        let t = dom.create(Element { tag: "#text".into(), text: Some(t.into()), ..Default::default() });
        dom.add(e, t);
    }
    e
}
