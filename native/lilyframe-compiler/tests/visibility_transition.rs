//! `visibility` in transitions as Chromium runs it (Blink's CSSVisibilityInterpolationType): between visible and not,
//! every point strictly inside the interval is visible. A menu hidden by a state with `transition: opacity .2s,
//! visibility .2s` stays visible (its items too) while it fades, and is hidden at the end; one shown by a state is
//! visible from the transition's first moment. The compiler, which folds visibility into the colours it compiles, holds
//! what is drawn on a live page while the host runs the transition, and gives it back when the host says so.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::{NodeId, COLLAPSE, HIDDEN, VISIBLE};
use lilyframe_compiler::record::{prop, record};
use std::collections::HashMap;

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() })
}

fn named(p: &CompiledPage, name: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

/// The alpha of a node's background.
fn alpha(p: &CompiledPage, n: NodeId) -> u32 {
    p.tree[n].style.rgba & 0xFF
}

const MENU: &str = ".wrap { width: 200px; height: 200px }
    .menu { width: 100px; height: 50px; background: #2563eb; visibility: hidden; opacity: 0; transition: opacity 1s, visibility 1s }
    .wrap:hover .menu { visibility: visible; opacity: 1 }
    .wrap:active .menu { width: 120px }
    #item { background: #f59e0b }";
const BODY: &str = "<div id=wrap class=wrap><div id=menu class=menu>Menu<p id=item>Item</p></div></div>";

#[test]
fn a_state_hiding_a_box_keeps_it_visible_while_its_visibility_transitions() {
    let mut p = page(MENU, BODY);
    p.set_holds_visibility(true);
    let (wrap, menu, item) = (named(&p, "wrap"), named(&p, "menu"), named(&p, "item"));
    assert_eq!(p.tree[menu].visibility, [HIDDEN, HIDDEN]);
    assert_eq!(alpha(&p, menu), 0);
    // Shown by the hover: hidden at the transition's start (what was drawn, held), visible as it computes.
    p.apply_states(Some(wrap), None, None, false);
    assert_eq!(p.tree[menu].visibility, [HIDDEN, VISIBLE]);
    assert_eq!(alpha(&p, menu), 0);
    // The host gives it back at the transition's first moment: drawn visible, its item too.
    let (_, patched) = p.animate_visibility(menu, None, false);
    assert!(patched.contains(&menu) && patched.contains(&item));
    assert_eq!(p.tree[menu].visibility, [VISIBLE, VISIBLE]);
    assert_eq!((alpha(&p, menu), alpha(&p, item)), (0xFF, 0xFF));
    // Its own text too: its leaf records the visibility it is drawn with, with its colour.
    let leaf = p.tree[menu].children.iter().copied().find(|&c| p.tree[c].text.as_deref() == Some("Menu")).expect("its text");
    assert_eq!(p.tree[leaf].visibility, [VISIBLE, VISIBLE]);
    assert_eq!(p.tree[leaf].text_style.rgba & 0xFF, 0xFF);
    // Hidden by the pointer leaving: still drawn visible, its item too (it inherits what is drawn), while it fades.
    p.apply_states(None, None, None, false);
    assert_eq!(p.tree[menu].visibility, [VISIBLE, HIDDEN]);
    assert_eq!(p.tree[item].visibility, [VISIBLE, VISIBLE]);
    assert_eq!((alpha(&p, menu), alpha(&p, item)), (0xFF, 0xFF));
    assert!(!p.tree[menu].no_pointer);
    // The record says so (an older reader skips it).
    let index: HashMap<NodeId, i32> = p.tree.descendants_and_self(p.root.unwrap()).into_iter().enumerate().map(|(i, n)| (n, i as i32)).collect();
    let bytes = record(&p.tree, menu, &index);
    let (mut at, mut found) = (2usize, None);
    for _ in 0..u16::from_le_bytes([bytes[0], bytes[1]]) {
        let tag = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let len = u32::from_le_bytes(bytes[at + 2..at + 6].try_into().unwrap()) as usize;
        if tag == prop::VISIBILITY {
            found = Some(bytes[at + 6..at + 6 + len].to_vec());
        }
        at += 6 + len;
    }
    assert_eq!(found, Some(vec![VISIBLE, HIDDEN]));
    // A change that leaves it computing hidden keeps it held (the transition runs on).
    p.apply_states(None, Some(wrap), None, false);
    assert_eq!(p.tree[menu].style.width.value, 120.0);
    assert_eq!(p.tree[menu].visibility, [VISIBLE, HIDDEN]);
    p.apply_states(None, None, None, false);
    assert_eq!(p.tree[menu].visibility, [VISIBLE, HIDDEN]);
    // The transition's end: hidden, its item too.
    p.animate_visibility(menu, None, false);
    assert_eq!(p.tree[menu].visibility, [HIDDEN, HIDDEN]);
    assert_eq!(p.tree[item].visibility, [HIDDEN, HIDDEN]);
    assert_eq!((alpha(&p, menu), alpha(&p, item)), (0, 0));
    assert_eq!(p.tree[leaf].visibility, [HIDDEN, HIDDEN]);
    assert!(p.tree[menu].no_pointer);
}

#[test]
fn a_hidden_box_shown_again_while_held_is_drawn_as_it_computes() {
    let mut p = page(MENU, BODY);
    p.set_holds_visibility(true);
    let (wrap, menu) = (named(&p, "wrap"), named(&p, "menu"));
    p.apply_states(Some(wrap), None, None, false);
    p.animate_visibility(menu, None, false);
    p.apply_states(None, None, None, false);
    assert_eq!(p.tree[menu].visibility, [VISIBLE, HIDDEN]);
    // Hovered again before its end: it computes what is drawn, nothing held.
    p.apply_states(Some(wrap), None, None, false);
    assert_eq!(p.tree[menu].visibility, [VISIBLE, VISIBLE]);
}

#[test]
fn what_runs_no_visibility_transition_changes_it_at_once() {
    // Not named by the transitions (opacity alone): hidden at once, as Chromium hides it.
    let css = MENU.replace("transition: opacity 1s, visibility 1s", "transition: opacity 1s");
    let mut p = page(&css, BODY);
    p.set_holds_visibility(true);
    let (wrap, menu) = (named(&p, "wrap"), named(&p, "menu"));
    p.apply_states(Some(wrap), None, None, false);
    assert_eq!(p.tree[menu].visibility, [VISIBLE, VISIBLE]);
    p.apply_states(None, None, None, false);
    assert_eq!(p.tree[menu].visibility, [HIDDEN, HIDDEN]);
    // A page whose states are compiled in no time (a bundle's): nothing held.
    let mut p = page(MENU, BODY);
    let (wrap, menu) = (named(&p, "wrap"), named(&p, "menu"));
    p.apply_states(Some(wrap), None, None, false);
    assert_eq!(p.tree[menu].visibility, [VISIBLE, VISIBLE]);
    p.apply_states(None, None, None, false);
    assert_eq!(p.tree[menu].visibility, [HIDDEN, HIDDEN]);
    // hidden to collapse: Blink merges no such pair, the value changes at once.
    let css = ".wrap { width: 200px } .menu { visibility: hidden; transition: visibility 1s } .wrap:hover .menu { visibility: collapse }";
    let mut p = page(css, BODY);
    p.set_holds_visibility(true);
    let (wrap, menu) = (named(&p, "wrap"), named(&p, "menu"));
    p.apply_states(Some(wrap), None, None, false);
    assert_eq!(p.tree[menu].visibility, [COLLAPSE, COLLAPSE]);
}

#[test]
fn a_visibility_of_no_duration_after_a_delay_transitions() {
    // `transition: opacity .3s, visibility 0s .3s`: the menu stays shown while it fades.
    let css = MENU.replace("transition: opacity 1s, visibility 1s", "transition: opacity .3s, visibility 0s .3s");
    let mut p = page(&css, BODY);
    p.set_holds_visibility(true);
    let (wrap, menu) = (named(&p, "wrap"), named(&p, "menu"));
    p.apply_states(Some(wrap), None, None, false);
    p.animate_visibility(menu, None, false);
    p.apply_states(None, None, None, false);
    assert_eq!(p.tree[menu].visibility, [VISIBLE, HIDDEN]);
    let specs = p.tree[menu].motion.as_ref().and_then(|m| m.transitions.clone()).expect("its transitions");
    let visibility = specs.iter().find(|s| s.property == "visibility").expect("visibility's");
    assert_eq!((visibility.duration, visibility.delay), (0.0, 300.0));
}

#[test]
fn a_hidden_box_draws_no_shadow() {
    let css = "#h, #s { width: 50px; height: 50px; box-shadow: 0 4px 10px rgba(0, 0, 0, .5) } #h { visibility: hidden }";
    let p = page(css, "<div id=h></div><div id=s></div>");
    assert!(p.tree[named(&p, "h")].shadows.is_none());
    assert!(p.tree[named(&p, "s")].shadows.is_some());
}
