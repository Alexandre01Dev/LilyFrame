//! A rule that takes an element's animation of `transform` away and gives it another `rotate` and `translate` at once: the
//! element goes where the rule puts it, over its transition when it has one (CSS Transitions 1 §3: what no longer runs drives
//! nothing).
#[path = "support/fake_host.rs"]
mod fake_host;
#[path = "support/mutation_world.rs"]
mod mutation_world;
use fake_host::FakeHost;
use mutation_world::{FakeWorld, js_id};
use lilyframe_host::draw::{DrawList, Rect};

use lilyframe_host::scripts::Scripts;
use lilyframe_host::view::View;
use lilyframe_host::{Pointer, PointerKind};

const BOUNDS: Rect = Rect { x: 0.0, y: 0.0, w: 600.0, h: 300.0 };

/// A label over its box to tick, and three squares, turned and lowered: with a transition alone, with an animation too, with an
/// animation alone (by their classes, which the rule that puts them straight, on one line, outranks). `when` is that rule's.
fn page(when: &str) -> String {
    format!(
        "<!doctype html><style>
        body {{ margin: 0 }}
        label {{ position: absolute; left: 20px; top: 20px; width: 80px; height: 30px }}
        input {{ position: absolute; opacity: 0 }}
        i {{ position: absolute; top: 90px; width: 60px; height: 60px; background: #E5352B; rotate: 30deg; translate: 0 40px; transition: rotate .3s linear, translate .3s linear }}
        .a {{ left: 120px }}
        .b {{ left: 260px; animation: swing .5s infinite alternate }}
        .c {{ left: 400px; animation: swing .5s infinite alternate; transition: none }}
        @keyframes swing {{ from {{ transform: rotate(-6deg) }} to {{ transform: rotate(6deg) }} }}
        {when} i {{ rotate: 0deg; translate: 0 0; animation: none }}
        </style><body id=body><label id=l><input type=checkbox></label><i id=a class=a></i><i id=b class=b></i><i id=c class=c></i>"
    )
}

struct Shown {
    view: View,
    list: DrawList,
}

impl Shown {
    fn open(name: &str, when: &str) -> Shown {
        let dir = std::env::temp_dir().join(format!("lf-ended-animations-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page(when)).unwrap();
        let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 600.0, 300.0, None).unwrap().view;
        std::fs::remove_dir_all(&dir).ok();
        view.motion_virtual_clock = true;
        let mut shown = Shown { view, list: DrawList::new() };
        shown.frames(20);
        shown
    }

    /// So many frames, a sixtieth of a second each.
    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.list.clear();
            self.view.frame(&mut FakeHost::default(), &mut self.list, BOUNDS, 1.0).unwrap();
        }
    }

    fn pointer(&mut self, kind: PointerKind) {
        self.view.pointer(&mut FakeHost::default(), Pointer { kind, x: 40.0, y: 30.0, button: 0, notches: 0.0, shift: false });
    }

    /// Where a square is drawn: its left, its top and its width, to a tenth.
    fn at(&mut self, id: &str) -> [f64; 3] {
        let node = self.view.page.nodes.iter().position(|node| node.name.as_deref() == Some(id)).unwrap();
        let [x, y, w, _] = self.view.box_shown(node).unwrap();
        [x, y, w].map(|v| (v * 10.0).round() / 10.0)
    }
}

const STRAIGHT: [(&str, [f64; 3]); 3] = [("a", [120.0, 90.0, 60.0]), ("b", [260.0, 90.0, 60.0]), ("c", [400.0, 90.0, 60.0])];

/// The page once a pointer on the label puts them straight.
fn pointed(name: &str) -> Shown {
    let mut page = Shown::open(name, "label:hover ~");
    assert!(page.at("a")[1] > 115.0, "turned and lowered: {:?}", page.at("a"));
    page.pointer(PointerKind::Move);
    page
}

#[test]
fn a_box_goes_where_the_rule_that_ends_its_animation_puts_it() {
    let mut page = pointed("there");
    page.frames(40);
    let places = STRAIGHT.map(|(id, _)| (id, page.at(id)));
    assert_eq!(places, STRAIGHT);
}

#[test]
fn it_goes_there_over_its_transition() {
    // (Half of its .3 s: the one that had an animation is as low as the one that had none; the one without a transition is
    // there already.)
    let mut page = pointed("way");
    page.frames(9);
    let [a, b, c] = ["a", "b", "c"].map(|id| page.at(id));
    assert!(a[1] > 95.0 && a[1] < 112.0, "{a:?} on the way");
    assert_eq!([b[1], b[2]], [a[1], a[2]], "as one without an animation");
    assert_eq!(c, STRAIGHT[2].1, "at once");
}

/// The same by a script, which also puts a box before them: the nodes have other numbers from then on.
#[test]
fn so_it_does_when_a_script_changes_the_page() {
    let dir = std::env::temp_dir().join(format!("lf-ended-animations-script-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page(".on").replace("<!doctype html>", "<!doctype html><html id=root><script>1</script>")).unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 600.0, 300.0, None).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    opened.view.motion_virtual_clock = true;
    let dom = opened.dom.take().unwrap();
    let tree = lilyframe_host::json::parse(&dom.document).unwrap();
    let (root, body, label) = (js_id(&tree, "root"), js_id(&tree, "body"), js_id(&tree, "l"));
    let mut world = FakeWorld { batches: Vec::new() };
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (600.0, 300.0), opened.live.take());
    let mut page = Shown { view: opened.view, list: DrawList::new() };
    let mut frames = |world: &mut FakeWorld, page: &mut Shown, count: usize| {
        for _ in 0..count {
            scripts.frame(world, &mut page.view);
            page.frames(1);
        }
    };
    frames(&mut world, &mut page, 20);
    assert!(page.at("a")[1] > 115.0 && page.at("b")[1] > 115.0, "turned and lowered");
    // (Two boxes put before the label: every node after them has another number.)
    let put = |i: i32| format!(r#"{{"o":"insert","p":{body},"b":{label},"n":{{"i":{i},"t":"u","a":{{}},"c":[]}}}}"#);
    world.batches = vec![format!(r#"[{},{},{{"o":"attr","i":{root},"n":"class","v":"on"}}]"#, put(9001), put(9002))];
    frames(&mut world, &mut page, 9);
    let [a, b, c] = ["a", "b", "c"].map(|id| page.at(id));
    assert!(a[1] > 95.0 && a[1] < 112.0, "{a:?} on the way");
    assert_eq!([b[1], b[2]], [a[1], a[2]], "as one without an animation");
    assert_eq!(c, STRAIGHT[2].1, "at once");
    frames(&mut world, &mut page, 30);
    assert_eq!(STRAIGHT.map(|(id, _)| (id, page.at(id))), STRAIGHT);
}
