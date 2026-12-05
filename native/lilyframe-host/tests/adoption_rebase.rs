//! A page compiled again (its window resized across a breakpoint, a change that cannot be compiled in place) and then
//! changed in place by its scripts before it drew a frame: what it still has to carry on from the page it replaced
//! (`View::adopt`, `View::adopted`) follows its nodes to their new places (`View::rebase`). Needs Windows' fonts.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json;
use lilyframe_host::view::ViewOptions;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
#[path = "support/mutation_world.rs"]
mod mutation_world;
use mutation_world::{FakeWorld, js_id};

fn draw(view: &mut lilyframe_host::view::View) -> Vec<lilyframe_host::draw::Item> {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    list.items.clone()
}

/// A list of sixty items with a transition, a box after it.
fn page() -> String {
    let items: String = (0..60).map(|i| format!("<li id=i{i} class=row>item {i} <b>bold</b></li>")).collect();
    format!(
        "<!doctype html><html><head><style>body {{ font: 16px Arial; margin: 8px }} .row {{ color: #222; transition: color 1s }} \
         .row:hover {{ color: red }} #after {{ background: #eee; transition: background-color 1s }}</style></head><body>\n\
         <ul id=u>{items}</ul><p id=after>after</p>\n<script></script>\n</body></html>"
    )
}

/// The page compiled again, then most of its list taken out by its scripts in the same turn, before a frame: the next
/// frame carries on from the page it replaced on the nodes that are left, in their new places. Before, what was kept
/// by the first compilation's places was read past the end of the page's nodes (a panic: VsCompiled closed when an
/// extension's page opened), or on other nodes than its own.
#[test]
fn a_page_compiled_again_then_changed_in_place_before_its_frame_carries_on_on_its_nodes() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-adoption-rebase-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page()).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions::default();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(options.clone())).unwrap();
    draw(&mut opened.view);
    let dom = opened.dom.take().unwrap();
    let tree = json::parse(&dom.document).unwrap();
    let u = js_id(&tree, "u");
    // The scripts' turn after the page is compiled again: fifty-five of the sixty items taken out, one changed.
    let removed: Vec<String> = (5..60).map(|i| format!(r#"{{"o":"remove","p":{u},"i":{}}}"#, js_id(&tree, &format!("i{i}")))).collect();
    let batch = format!(r#"[{},{{"o":"attr","i":{},"n":"class","v":"row changed"}}]"#, removed.join(","), js_id(&tree, "i2"));
    let mut world = FakeWorld { batches: Vec::new() };
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    draw(&mut opened.view);
    let before = opened.view.page.nodes.len();
    assert_eq!((scripts.compiles, scripts.structures_in_place), (0, 0));
    // (As a window resized across a breakpoint asks: the page compiled again at the frame's turn, then its scripts run
    // and take most of the list out.)
    world.batches = vec![batch];
    opened.view.recompile_wanted = true;
    scripts.frame(&mut world, &mut opened.view);
    assert_eq!(scripts.compiles, 1, "the page compiled again");
    assert_eq!(scripts.structures_in_place, 1, "then changed in place");
    let after = opened.view.page.nodes.len();
    assert!(after + 100 < before, "the page lost most of its nodes: {before} -> {after}");
    // The frame that carries on (it read past the page's nodes), and the ones after it.
    let shown = draw(&mut opened.view);
    draw(&mut opened.view);
    // As the same page compiled again shows it.
    let bundle = scripts.live.as_mut().unwrap().compile().unwrap();
    let mut fresh = lilyframe_host::open_bundle(bundle, Some(options)).unwrap();
    assert_eq!(opened.view.page.nodes.len(), fresh.view.page.nodes.len());
    assert_eq!(shown, draw(&mut fresh.view), "drawn as the page compiled again draws it");
    std::fs::remove_dir_all(&dir).ok();
}
