//! A child a script moves among its parent's others (a list sorted, a carousel's slide), its page's tree changed in place:
//! the others keep what the user and the page have under way on them (a text typed, the focus, a box scrolled, an
//! animation); the one moved is as one taken out and put in, as in the DOM.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json;
use lilyframe_host::view::{View, ViewOptions};
use lilyframe_host::{Pointer, PointerKind};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
#[path = "support/mutation_world.rs"]
mod mutation_world;
use mutation_world::{FakeWorld, js_id};

const ITEMS: usize = 5;

fn page() -> String {
    let items: String = (0..ITEMS)
        .map(|i| format!("<li id=l{i}><input id=f{i}><div id=s{i} class=s><div id=t{i} class=tall></div></div><b id=a{i} class=a></b></li>"))
        .collect();
    format!(
        "<!doctype html><html><head><style>.s {{ overflow: auto; height: 40px }} .tall {{ height: 200px }} b {{ display: block; height: 5px }}
        @keyframes k {{ to {{ width: 300px }} }} .a {{ width: 10px; animation: k 100s linear; transition: margin-left 100s linear, filter 100s linear }}
        ul:hover .a {{ margin-left: 50px; filter: blur(9px) }}</style></head><body><ul id=u>{items}</ul><script></script></body></html>"
    )
}

fn draw(view: &mut View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
}

fn node(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// What each item has under way, in the list's order: its number, the text typed in its field, whether that has the
/// focus, how far its box is scrolled, which animation its bar runs, and which transitions.
#[allow(clippy::type_complexity)]
fn under_way(view: &View) -> Vec<(usize, Option<String>, bool, f64, Option<String>, Vec<String>)> {
    let mut items: Vec<usize> = (0..ITEMS).collect();
    items.sort_by_key(|i| node(view, &format!("l{i}")));
    let of = |i: usize| {
        let (field, scrolled, bar) = (node(view, &format!("f{i}")), node(view, &format!("s{i}")), node(view, &format!("a{i}")));
        let y = view.doc.scroll_state(scrolled).map_or(0.0, |s| f64::from(s.y as f32));
        let typed = view.page.nodes[field].field.as_ref().and_then(|f| f.leaf).and_then(|leaf| view.page.nodes[leaf].text.clone());
        let (animations, transitions): (Vec<_>, Vec<_>) = view.css_animation_list().into_iter().filter(|a| a.node == bar).partition(|a| a.animation);
        let mut transitions: Vec<String> = transitions.into_iter().map(|t| format!("{} {}", t.name, t.uid)).collect();
        transitions.sort();
        (i, typed, view.doc.focused().0 == Some(field), y, animations.into_iter().next().map(|a| a.uid), transitions)
    };
    items.into_iter().map(of).collect()
}

#[test]
fn a_child_moved_leaves_the_others_what_they_have_under_way() {
    for (moved, before) in [(ITEMS - 1, Some(0)), (0, None), (1, Some(4)), (3, Some(1))] {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-moved-{}-{moved}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page()).unwrap();
        let folder = dir.to_string_lossy().into_owned();
        let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default())).unwrap();
        draw(&mut opened.view);
        let dom = opened.dom.take().unwrap();
        let tree = json::parse(&dom.document).unwrap();
        let of = |id: &str, i: usize| js_id(&tree, &format!("{id}{i}"));
        let tall = |i: usize| format!(r#"{{"i":{},"t":"div","a":{{"id":"t{i}","class":"tall"}},"c":[]}}"#, of("t", i));
        let item = format!(
            r#"{{"i":{},"t":"li","a":{{"id":"l{moved}"}},"c":[{{"i":{},"t":"input","a":{{"id":"f{moved}"}},"c":[]}},{{"i":{},"t":"div","a":{{"id":"s{moved}","class":"s"}},"c":[{}]}},{{"i":{},"t":"b","a":{{"id":"a{moved}","class":"a"}},"c":[]}}]}}"#,
            of("l", moved), of("f", moved), of("s", moved), tall(moved), of("a", moved)
        );
        let u = js_id(&tree, "u");
        let next = before.map_or("null".into(), |b| of("l", b).to_string());
        let batch = format!(r#"[{{"o":"remove","p":{u},"i":{}}},{{"o":"insert","p":{u},"b":{next},"n":{item}}},{{"o":"prop","i":{},"n":"value","v":"typed {moved}"}}]"#, of("l", moved), of("f", moved));
        let mut world = FakeWorld { batches: Vec::new() };
        let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (800.0, 600.0), opened.live.take());
        let view = &mut opened.view;
        for i in 0..ITEMS {
            let (field, scrolled) = (node(view, &format!("f{i}")), node(view, &format!("s{i}")));
            view.script_field(field, Some(&format!("typed {i}")), None);
            view.doc.scroll(scrolled, 0.0, 10.0 * (i + 1) as f64);
        }
        let focused = node(view, "f2");
        view.focus_for_script(focused, false);
        view.pointer(&mut FakeHost, Pointer { kind: PointerKind::Move, x: 100.0, y: 30.0, button: 0, notches: 0.0, shift: false });
        draw(view);
        draw(view);
        let was = under_way(view);
        assert_eq!((was[4].3, was[4].5.len()), (50.0, 2), "{was:?}");
        world.batches.push(batch);
        scripts.frame(&mut world, view);
        draw(view);
        assert_eq!((scripts.compiles, scripts.structures_in_place), (0, 1), "changed in place");
        let mut expected = was.clone();
        let item = expected.remove(moved);
        expected.insert(before.map_or(ITEMS - 1, |b| b - usize::from(b > moved)), item);
        let now = under_way(view);
        assert_eq!(now.iter().map(|i| i.0).collect::<Vec<_>>(), expected.iter().map(|i| i.0).collect::<Vec<_>>());
        for (now, was) in now.iter().zip(&expected).filter(|(now, _)| now.0 != moved) {
            assert_eq!(now, was, "{moved} moved before {before:?}");
        }
        // The one moved: its text (the bridge gives it again), its box at its start, its animation begun again.
        let (item, was) = (now.iter().find(|i| i.0 == moved).unwrap(), &was[moved]);
        assert_eq!((&item.1, item.2, item.3), (&was.1, false, 0.0));
        assert!(item.4.is_some() && item.4 != was.4, "{:?} after {:?}", item.4, was.4);
        // (Put in anew, it starts at its end: nothing to go from.)
        assert_eq!(item.5, [""; 0]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
