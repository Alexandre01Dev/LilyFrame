//! A batch of a script's changes after which the page is what it was (a node replaced by one that is the same) costs
//! nothing: the page is not compiled again for it, and its new nodes are the page's.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json;
use lilyframe_host::view::ViewOptions;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
#[path = "support/mutation_world.rs"]
mod mutation_world;
use mutation_world::{FakeWorld, js_id};

const PAGE: &str = "<!doctype html><html><head><style>.x { height: 40px } p { height: 20px }</style></head><body>
<div id=d><p id=a>alpha</p><p id=b>beta</p></div><script></script></body></html>";

fn draw(view: &mut lilyframe_host::view::View) {
    view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap_or_else(|e| panic!("a frame: {e:?}"));
}

#[test]
fn a_batch_that_leaves_the_page_as_it_was_does_not_compile_it_again() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-no-effect-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let options = ViewOptions::default();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(options.clone())).unwrap();
    draw(&mut opened.view);
    let dom = opened.dom.take().unwrap();
    let tree = json::parse(&dom.document).unwrap();
    let (d, a, b) = (js_id(&tree, "d"), js_id(&tree, "a"), js_id(&tree, "b"));
    let same = r#"{"i":9001,"t":"p","a":{"id":"a"},"c":[{"i":9002,"x":"alpha"}]}"#;
    let batches = [
        // #a replaced by one that is the same: the page's #a from now on.
        format!(r#"[{{"o":"insert","p":{d},"b":{b},"n":{same}}},{{"o":"remove","p":{d},"i":{a}}}]"#),
        // (The new node's id is the page's element's.)
        r#"[{"o":"attr","i":9001,"n":"class","v":"x"}]"#.to_string(),
        format!(r#"[{{"o":"remove","p":{d},"i":9001}}]"#),
    ];
    let mut world = FakeWorld { batches: vec!["[]".into()] };
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let mut seen = vec![];
    for batch in batches {
        world.batches = vec!["[]".into(), batch];
        scripts.frame(&mut world, &mut opened.view);
        seen.push((scripts.structures_in_place, scripts.batches_without_effect));
        draw(&mut opened.view);
    }
    assert_eq!(seen, [(0, 1), (1, 1), (2, 1)]);
    assert_eq!((scripts.compiles, scripts.structures_compiled), (0, 0), "the page never compiled again");
    let bundle = scripts.live.as_mut().unwrap().compile().unwrap();
    let fresh = lilyframe_host::open_bundle(bundle, Some(options)).unwrap();
    assert!(opened.view.page.nodes == fresh.view.page.nodes, "the page is what its DOM compiled again gives");
    std::fs::remove_dir_all(&dir).ok();
}
