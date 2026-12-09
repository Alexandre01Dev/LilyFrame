//! The core's command budget seen from the host (the audit of lily/core-command-budget, findings 3 and 4): a page whose
//! display list the core refuses gives an error, keeps nothing of the refused list in the host's buffers, and is not
//! walked in the core again at every frame while the document does not change.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::View;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

fn open(page: &str, name: &str) -> Option<View> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-paint-budget-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    Some(lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).unwrap().view)
}

/// 100 nested clipping blocks over 4 000 boxes of as many z-indices, every other one fixed: each fixed box closes and
/// opens the 100 clips around itself, past the core's budget (32 commands a node).
fn hostile_page() -> String {
    let mut page = String::from("<!DOCTYPE html><html><body style=\"margin:0\">");
    for _ in 0..100 {
        page.push_str("<div style=\"overflow:hidden;width:300px;height:300px\">");
    }
    for index in 0..4_000 {
        let position = if index % 2 == 1 { "fixed" } else { "relative" };
        page.push_str(&format!(
            "<div style=\"position:{position};z-index:{};width:10px;height:10px;background:#00f\"></div>",
            index + 1
        ));
    }
    for _ in 0..100 {
        page.push_str("</div>");
    }
    page.push_str("</body></html>");
    page
}

fn on_own_stack(test: fn()) {
    let stack = if cfg!(debug_assertions) { 8 << 20 } else { 2 << 20 };
    std::thread::Builder::new().stack_size(stack).spawn(test).expect("a test thread").join().expect("the test passed");
}

#[test]
fn a_refused_display_list_is_kept_nowhere_and_not_read_again_at_its_revision() {
    // The hostile page's hundred nested boxes go deeper than a debug build's 2 MiB test thread.
    on_own_stack(a_refused_display_list_is_kept_nowhere_and_not_read_again_at_its_revision_body);
}

fn a_refused_display_list_is_kept_nowhere_and_not_read_again_at_its_revision_body() {
    let Some(mut view) = open(&hostile_page(), "hostile") else {
        return;
    };
    let mut list = DrawList::new();
    let bounds = Rect::new(0.0, 0.0, 800.0, 600.0);
    let first = view.frame(&mut FakeHost, &mut list, bounds, 1.0).expect_err("a refused list");
    assert!(first.to_string().contains("reading the display list"), "{first}");
    assert!(view.doc.paint.is_empty() && view.doc.glyphs.is_empty(), "the refused list's commands are kept");
    // The same revision: refused at once, without walking the document in the core again.
    let second = view.frame(&mut FakeHost, &mut list, bounds, 1.0).expect_err("still refused");
    assert!(second.to_string().contains("refused by the core at this revision"), "{second}");
    assert!(view.doc.paint.is_empty());
}

#[test]
fn a_page_within_the_budget_paints() {
    // The hostile page's hundred nested boxes go deeper than a debug build's 2 MiB test thread.
    on_own_stack(a_page_within_the_budget_paints_body);
}

fn a_page_within_the_budget_paints_body() {
    let page = hostile_page().replace("position:fixed", "position:relative");
    let Some(mut view) = open(&page, "within") else {
        return;
    };
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    assert!(!view.doc.paint.is_empty());
}
