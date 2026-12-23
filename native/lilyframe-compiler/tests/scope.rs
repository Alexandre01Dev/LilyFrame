//! @scope (CSS Cascade 6 §2.5): the elements a scope has, its limits, what `:scope` and `&` are in it, which of two scoped
//! rules wins, the root of a scope that names none, and the page changed in place after.
use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, Dom};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options, records};

fn compiled(dom: Dom) -> CompiledPage {
    compile_dom(dom, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() })
}

fn page(css: &str, body: &str) -> CompiledPage {
    let p = compiled(html::parse(&format!("<!doctype html><style>div, i, b {{ display: block }} {css}</style><body>{body}"), false));
    assert!(p.unsupported.is_empty(), "{:?}", p.unsupported);
    p
}

/// The width of the element of this id, in pixels; None when no rule gave it one.
fn width(p: &CompiledPage, id: &str) -> Option<f64> {
    let style = &p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no {id}")).style;
    (style.width.unit == lilyframe_compiler::ui::UiLengthUnit::Points).then_some(style.width.value)
}

fn widths<const N: usize>(p: &CompiledPage, ids: [&str; N]) -> [Option<f64>; N] {
    ids.map(|id| width(p, id))
}

#[test]
fn a_scope_has_its_root_and_what_is_under_it_down_to_its_limits() {
    let body = "<div id=out></div><div id=root class=card><div id=in></div><div id=limit class=slot><div id=under></div>
                <div id=again class=card><div id=deep></div></div></div></div>";
    let p = page("@scope (.card) to (.slot) { div { width: 10px } }", body);
    assert_eq!(widths(&p, ["out", "root", "in", "limit", "under", "again", "deep"]), [None, Some(10.0), Some(10.0), None, None, Some(10.0), Some(10.0)]);
    // A limit relative to the root, and one that is the root: nothing is in the scope.
    let p = page("@scope (#root) to (> .slot) { div { width: 10px } } @scope (#root) to (:scope) { div { width: 20px } }", body);
    assert_eq!(widths(&p, ["root", "in", "limit", "under"]), [Some(10.0), Some(10.0), None, None]);
    // What a selector names besides its subject may be above the root; what follows :scope is under it.
    let p = page("@scope (.slot) { body div { width: 10px } :scope > div { width: 20px } > .card { width: 30px } }", body);
    assert_eq!(widths(&p, ["root", "limit", "under", "again", "deep"]), [None, Some(10.0), Some(20.0), Some(30.0), Some(10.0)]);
    // An invalid prelude drops the rule, not those after it.
    let p = page("@scope (..) { div { width: 10px } } @scope .card { div { width: 10px } } #in { width: 5px }", body);
    assert_eq!(widths(&p, ["root", "in"]), [None, Some(5.0)]);
}

#[test]
fn the_nearest_root_wins_after_the_specificity() {
    let body = "<div class=light><i id=a></i><div class=dark><i id=b></i><div class=light><i id=c></i></div></div></div>";
    let css = "@scope (.light) { i { width: 1px } } @scope (.dark) { i { width: 2px } } i { width: 3px }";
    // (Of rules of the same specificity: scoped before not, the nearest first, the order last.)
    assert_eq!(widths(&page(css, body), ["a", "b", "c"]), [Some(1.0), Some(2.0), Some(1.0)]);
    // With a style attribute, the rules stay in the same order.
    let styled = body.replace("<i ", "<i style='height: 4px' ");
    assert_eq!(widths(&page(css, &styled), ["a", "b", "c"]), [Some(1.0), Some(2.0), Some(1.0)]);
    let p = page("@scope (.dark) { i { width: 2px } } body i { width: 3px }", body);
    assert_eq!(width(&p, "b"), Some(3.0));
    // :scope counts as a pseudo-class does, & as nothing.
    let p = page("@scope (.dark) { :scope { width: 1px } & { width: 2px } } .dark { width: 3px }", "<div id=d class=dark></div>");
    assert_eq!(width(&p, "d"), Some(1.0));
    let p = page("@scope (.dark) { & { width: 2px } } div { width: 3px }", "<div id=d class=dark></div>");
    assert_eq!(width(&p, "d"), Some(3.0));
    let p = page("@scope (.dark) { width: 2px; height: 1px }", "<div id=d class=dark><div id=e></div></div>");
    assert_eq!(widths(&p, ["d", "e"]), [Some(2.0), None]);
}

#[test]
fn a_scope_in_another_or_in_a_style_rule() {
    let body = "<div id=a class=a><div id=b class=b><i id=x></i></div></div><div id=c class=b><i id=y></i></div>";
    let p = page("@scope (.a) { @scope (:scope > .b) { i { width: 1px } } }", body);
    assert_eq!(widths(&p, ["x", "y"]), [Some(1.0), None]);
    let p = page(".a { @scope (& > .b) { i { width: 1px } @media (min-width: 1px) { :scope { width: 2px } } } }", body);
    assert_eq!(widths(&p, ["x", "y", "b", "c"]), [Some(1.0), None, Some(2.0), None]);
}

/// The root of a scope that names none is the element its `<style>` is in.
#[test]
fn a_scope_that_names_no_root_has_the_element_of_its_sheet() {
    let p = page("", "<div id=a><style>@scope { i { width: 1px } :scope { width: 2px } }</style><i id=x></i></div><i id=y></i>");
    assert_eq!(widths(&p, ["a", "x", "y"]), [Some(2.0), Some(1.0), None]);
    // In a shadow tree: at its top, its host.
    let shadow = |css: &str| {
        compiled(html::parse(
            &format!("<!doctype html><style>div, i {{ display: block }}</style><div id=h><template shadowrootmode=open><style>{css}</style><i id=x></i>
                      <div id=in><style>@scope {{ i {{ width: 7px }} }}</style><i id=z></i></div></template></div><i id=y></i>"),
            false,
        ))
    };
    let p = shadow("i, div { display: block } @scope { i { width: 1px } :scope { width: 2px } }");
    assert_eq!(widths(&p, ["h", "x", "y", "z"]), [Some(2.0), Some(1.0), None, Some(7.0)]);
    let p = shadow("i, div { display: block } @scope (:host) { i { width: 1px } :scope > i { width: 3px } }");
    assert_eq!(widths(&p, ["h", "x", "y", "z"]), [None, Some(3.0), None, Some(7.0)]);
}

/// The page compiled, changed and compiled in place, against the same compiled again.
fn same(css: &str, body: &str, change: impl FnOnce(&mut Dom) -> DomChanges) {
    let text = format!("<!doctype html><html><head><style>p:hover {{ color: red }} {css}</style></head><body>{body}</body></html>");
    let mut page = compile_dom(html::parse_with(&text, false, true), options());
    let before = records(&page);
    let changes = change(&mut page.dom);
    page.restructure(&changes).unwrap_or_else(|why| panic!("not compiled in place ({why}): {body}"));
    let fresh = records(&compile_dom(page.dom.clone(), options()));
    assert!(records(&page) == fresh, "differs once compiled in place: {css} {body}");
    assert!(before != fresh, "the change shows: {css} {body}");
}

#[test]
fn a_change_of_what_a_scope_names_restyles_what_is_in_it() {
    let class = |name: &'static str, value: &'static str| {
        move |dom: &mut Dom| {
            let e = id(dom, name);
            dom[e].set_attr("class", value.to_string());
            DomChanges { attributes: [e].into(), ..DomChanges::default() }
        }
    };
    let body = "<div id=a><div id=b><i id=x>x</i></div></div><div id=c><i>y</i></div>";
    same("@scope (.on) { i { width: 1px } }", body, class("a", "on"));
    same("@scope (.on) { .outside, i { color: red } }", body, class("a", "on"));
    same("@scope (#a) to (.end) { i { color: red } }", body, class("b", "end"));
    same("@scope (.on + div) { i { color: red } }", body, class("a", "on"));
    same("@scope (#a) { @scope (.on) { i { color: red } } }", body, class("b", "on"));
    same("@scope (.one) { i { color: red } } @scope (.two) { i { color: blue } }", &body.replace("id=a", "id=a class=one"), class("b", "two"));
    // The element itself its root, or a limit.
    same("@scope (.on) { :scope { color: red } }", body, class("a", "on"));
    same("@scope (.on) { div { color: red } }", body, class("b", "on"));
    same("@scope (.on) to (.none) { & { color: red } }", body, class("x", "on"));
    same("@scope (#a) to (.end) { i { color: red } }", body, class("x", "end"));
    same("@scope (.card.on) { :scope, i { color: red } }", &body.replace("id=a", "id=a class=card"), class("a", "card on"));
    same("@scope ([class~=on]) { div { color: red } }", body, class("b", "on"));
}

/// A root by its place, or by what it holds.
#[test]
fn a_change_around_a_scope_s_root_restyles_it_and_what_is_in_it() {
    let class = |name: &'static str, value: &'static str| {
        move |dom: &mut Dom| {
            let e = id(dom, name);
            dom[e].set_attr("class", value.to_string());
            DomChanges { attributes: [e].into(), ..DomChanges::default() }
        }
    };
    let without_first = |dom: &mut Dom| {
        let (list, first) = (id(dom, "list"), id(dom, "first"));
        dom[list].children.retain(|&c| c != first);
        dom[first].parent = None;
        DomChanges { parents: [list].into(), ..DomChanges::default() }
    };
    let list = "<div id=list><div id=first>1</div><div id=second><i>2</i></div><div id=third>3</div></div>";
    same("@scope (div:first-child) { :scope { color: red } }", list, without_first);
    same("@scope (#list > :first-child) { i { color: red } }", list, without_first);
    let holds = "<div id=a><b id=b>b</b><i id=x>x</i></div><div id=c><i>y</i></div>";
    same("@scope (div:has(.on)) { i { color: red } }", holds, class("b", "on"));
    same("@scope (div:has(> .on)) { :scope { color: red } }", holds, class("b", "on"));
}

/// Many rules in a scope of many names: the names are held once, and what they cost is paid from the sheet's budget; many
/// rules of one element, each with its root, are sorted in time.
#[test]
fn scopes_of_many_names_and_rules_are_bounded() {
    let started = std::time::Instant::now();
    let names: Vec<String> = (0..2500).map(|i| format!(".a{i}")).collect();
    let css = format!("@scope ({}) {{ {} {{ top: 0 }} }} #in {{ width: 5px }}", names.join(","), vec!["a"; 5000].join(","));
    let p = page(&css, "<div class=a1><div id=in>x</div></div>");
    assert_eq!(width(&p, "in"), Some(5.0));
    let rules: String = (0..20_000).map(|i| format!("i{{width:{}px}}", i % 9 + 1)).collect();
    let p = page(&format!("@scope (.a) {{ {rules} }}"), "<div class=a><i id=in>x</i></div>");
    assert_eq!(width(&p, "in"), Some(f64::from(19_999 % 9 + 1)));
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}
