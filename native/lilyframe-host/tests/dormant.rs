//! Offscreen dormancy (`LiveStates::sleep`, `LiveStates::wake`): an element put to sleep is built again as an empty box
//! as tall as it was, what was under it out of the page's tree; woken, the tree is the one it was.

use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_host::live::LiveStates;

fn list(rows: usize) -> (LiveStates, Vec<String>) {
    let mut html = String::from("<!DOCTYPE html><style>.row { padding: 3px; border: 1px solid; margin: 4px }</style><body><div id=list>");
    for k in 0..rows {
        html.push_str(&format!("<div class=row id=r{k}><span>row {k}</span> <b>bold</b></div>"));
    }
    html.push_str("</div>");
    let page = compile(&html, CompileOptions { viewport_width: 400.0, viewport_height: 300.0, best_effort: true, states: true, keep_compilation: true, ..Default::default() });
    let root = page.root.unwrap();
    let order = page.tree.descendants_and_self(root);
    let names = order.iter().map(|&n| page.tree[n].name.as_deref().unwrap_or_default().to_string()).collect();
    (LiveStates::new(page, order, 0), names)
}

#[test]
fn a_row_put_to_sleep_loses_what_is_under_it_and_wakes_as_it_was() {
    let (mut live, names) = list(40);
    let before = names.len();
    let place = |name: &str| names.iter().position(|n| n == name).unwrap();
    let plan: Vec<_> = ["r20", "r21", "r30"].iter().map(|n| live.sleeper_at(place(n)).map(|e| (e, 31.0, 380.0)).unwrap()).collect();
    let change = live.sleep(&plan).unwrap().expect("three rows asleep");
    assert_eq!(change.old_count, before);
    assert!(change.count < before, "what was under them taken out: {} of {before}", change.count);
    assert_eq!(live.asleep_count(), 3);
    let asleep = live.asleep_places();
    assert!(asleep.iter().all(|&(place, _, width, height)| place.is_some() && width == 380.0 && height == 31.0));
    // Asleep: not put to sleep again.
    let again: Vec<_> = asleep.iter().filter_map(|&(p, _, _, _)| live.sleeper_at(p.unwrap())).collect();
    assert!(again.is_empty());
    let woken = live.wake(None).unwrap().expect("woken");
    assert_eq!(woken.count, before, "the tree as it was");
    assert_eq!(live.asleep_count(), 0);
    assert!(live.wake(None).unwrap().is_none(), "none asleep");
}

#[test]
fn an_element_asleep_is_not_put_to_sleep_again() {
    let (mut live, names) = list(4);
    let row = live.sleeper_at(names.iter().position(|n| n == "r2").unwrap()).unwrap();
    assert!(live.sleep(&[(row, 20.0, 380.0)]).unwrap().is_some());
    assert!(live.sleep(&[(row, 20.0, 380.0)]).unwrap().is_none(), "asleep already");
    assert_eq!(live.asleep_count(), 1);
}

