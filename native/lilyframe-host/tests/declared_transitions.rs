//! Transitions of properties the host moves by declarations of the moment (`Transitions::intercept_declared`): the box or
//! the paint of each frame, the events, a change on the way, what an animation gives over one.
#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
use lilyframe_host::draw::{DrawList, Rect};

use lilyframe_host::{Pointer, PointerKind};
use lilyframe_host::view::View;

const BOUNDS: Rect = Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 };

struct Shown {
    view: View,
    host: FakeHost,
    list: DrawList,
}

impl Shown {
    /// The page at its first frame, a frame each sixtieth of a second from there.
    fn open(name: &str, content: &str) -> Shown {
        let dir = std::env::temp_dir().join(format!("lf-declared-transitions-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), format!("<!doctype html><style>body{{margin:0}}</style>{content}")).unwrap();
        let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
        std::fs::remove_dir_all(&dir).ok();
        view.motion_virtual_clock = true;
        let mut shown = Shown { view, host: FakeHost::default(), list: DrawList::new() };
        shown.frame();
        shown
    }

    fn frame(&mut self) {
        self.list.clear();
        self.view.frame(&mut self.host, &mut self.list, BOUNDS, 1.0).unwrap();
    }

    fn point(&mut self, x: f32, y: f32) {
        self.view.pointer(&mut self.host, Pointer { kind: PointerKind::Move, x, y, button: 0, notches: 0.0, shift: false });
    }

    fn node(&self, id: &str) -> usize {
        self.view.page.nodes.iter().position(|node| node.name.as_deref() == Some(id)).unwrap()
    }

    fn width(&mut self, id: &str) -> f64 {
        let node = self.node(id);
        self.view.box_shown(node).unwrap()[2]
    }

    fn events(&mut self) -> Vec<String> {
        self.view.take_css_events().into_iter().map(|e| format!("{} {}", e.kind, e.name)).collect()
    }
}

const ROW: &str = "<style>#r{display:flex;height:50px}#a,#b{flex:1 1 0;min-width:0}#a{transition:flex-grow .2s linear}#r:hover #a{flex-grow:3}</style><div id=r><i id=a></i><i id=b></i></div>";

/// How far the item's growth is, from its width in the row of 400 px.
fn growth(width: f64) -> f64 {
    width / (400.0 - width)
}

#[test]
fn a_layout_property_moves_frame_by_frame() {
    let mut page = Shown::open("row", ROW);
    assert_eq!(page.width("a"), 200.0);
    page.point(10.0, 10.0);
    let mut grown = Vec::new();
    for _ in 0..14 {
        page.frame();
        grown.push(growth(page.width("a")));
    }
    // (Twelve frames of a sixtieth: from 1 to 3, a sixth of it each, then there.)
    let first = grown[0];
    assert!((first - 1.0).abs() < 0.2, "it starts where it was: {grown:?}");
    for (i, pair) in grown.windows(2).enumerate() {
        let step = pair[1] - pair[0];
        let there = (pair[1] - 3.0).abs() < 1e-3;
        assert!(there || (step - 1.0 / 6.0).abs() < 1e-3, "frame {i}: {grown:?}");
    }
    assert!((grown[13] - 3.0).abs() < 1e-3, "{grown:?}");
    assert_eq!(page.events(), ["transitionrun flex-grow", "transitionstart flex-grow", "transitionend flex-grow"]);
    assert!(!page.view.animating(), "{}", page.view.animating_why());
}

#[test]
fn a_change_on_the_way_turns_it_back_from_where_it_is() {
    let mut page = Shown::open("back", ROW);
    page.point(10.0, 10.0);
    for _ in 0..6 {
        page.frame();
    }
    let halfway = growth(page.width("a"));
    page.point(10.0, 200.0);
    let mut back = Vec::new();
    for _ in 0..12 {
        page.frame();
        back.push(growth(page.width("a")));
    }
    assert!((halfway - 1.9).abs() < 0.2, "{halfway}");
    // (The box moves under the pointer: where it is is known once the frame is laid out, and the next turns back.)
    let peak = (0..back.len()).max_by(|&a, &b| back[a].total_cmp(&back[b])).unwrap();
    assert!(peak <= 1 && back[peak] - halfway < 0.34, "{halfway}, then {back:?}");
    assert!(back[peak..].windows(2).all(|pair| pair[1] <= pair[0] + 1e-6), "never forward again: {back:?}");
    // (As long to come back as it took to go, §3.1: not the twelve frames of the whole way.)
    let frames = back.iter().position(|g| (g - 1.0).abs() < 1e-3).expect("back where it was") - peak;
    assert!((frames as f64 - (back[peak] - 1.0) * 6.0).abs() < 0.01, "{back:?}");
    let events = page.events();
    assert_eq!(events.iter().filter(|e| e.starts_with("transitioncancel")).count(), 1, "{events:?}");
}

#[test]
fn paint_moves_and_ends_at_its_value() {
    let mut page = Shown::open(
        "paint",
        "<style>#a{height:50px;background:red;transition:.1s linear;filter:blur(0px);clip-path:inset(0px)}#a:hover{filter:blur(6px);clip-path:inset(12px)}</style><div id=a></div>",
    );
    let node = page.node("a");
    page.point(10.0, 10.0);
    let mut seen = Vec::new();
    for _ in 0..8 {
        page.frame();
        seen.push(page.view.value_in_motion(node, "filter", None));
    }
    let texts: Vec<&str> = seen.iter().flatten().map(String::as_str).collect();
    assert!(texts.len() >= 5 && texts.iter().all(|t| t.starts_with("blur(")), "{seen:?}");
    assert_eq!(seen[7], None, "over");
    assert!(page.view.page.nodes[node].filter.is_some() && page.view.page.nodes[node].clip_path.is_some());
}

/// A radius from pixels to a percentage: its corners by declarations alone, never by the host's pixels too.
#[test]
fn corners_move_from_pixels_to_a_percentage() {
    let mut page = Shown::open(
        "corners",
        "<style>#a{width:200px;height:100px;background:red;border-radius:10px;transition:all .1s linear}#a:hover{border-radius:50%}</style><div id=a></div>",
    );
    page.point(100.0, 50.0);
    page.frame();
    page.frame();
    let events = page.events();
    assert_eq!(events.iter().filter(|e| e.starts_with("transitionrun")).count(), 4, "{events:?}");
    for _ in 0..8 {
        page.frame();
    }
    let events = page.events();
    assert_eq!(events.iter().filter(|e| e.starts_with("transitionend")).count(), 4, "{events:?}");
    assert!(!events.iter().any(|e| e.starts_with("transitioncancel")), "{events:?}");
}

/// What an animation gives no transition starts (CSS Transitions 1 §3), and what a moment of an animation changes is no
/// change of the page: a custom property animated under a width that depends on it starts no transition of it.
#[test]
fn an_animation_s_moments_start_no_transition() {
    let mut page = Shown::open(
        "moments",
        "<style>@property --w{syntax:'<length>';inherits:false;initial-value:0px}@keyframes k{from{--w:100px}to{--w:200px}}#a{height:50px;transition:all 5s linear;animation:k .2s linear both;width:var(--w)}</style><div id=a></div>",
    );
    for _ in 0..14 {
        page.frame();
    }
    assert!((page.width("a") - 200.0).abs() < 0.5, "{}", page.width("a"));
    assert!(page.events().iter().all(|e| !e.starts_with("transition")));
}

/// A border's or a background's colour that is the text's (`currentcolor`) is moved by the text's transition, with no event
/// of its own; one of its own that becomes the text's, or that was, is. The names and which start: Chromium 152's (each a
/// `transition: all` page read with `getAnimations`).
#[test]
fn a_colour_that_is_the_texts_goes_with_it() {
    let each = "border-top-color border-right-color border-bottom-color border-left-color";
    // (What it changes to, its own style, its events, whether the border is on its way.)
    let cases = [
        ("color:red", "transition:all .1s linear", "color".to_string(), false),
        ("color:red;background:blue", "transition:all .1s linear", "background-color color".to_string(), false),
        ("color:red", "transition:all .1s linear;border:2px solid", "color".to_string(), true),
        ("color:red", "transition:color .1s linear;border:2px solid", "color".to_string(), true),
        ("color:red", "transition:border-color .1s linear;border:2px solid", String::new(), false),
        ("color:red", "transition:all .1s linear;border:2px solid;background:currentcolor", "color".to_string(), true),
        ("color:red;border-color:currentcolor", "transition:all .1s linear;border:2px solid green", format!("{each} color"), true),
        ("color:red;border-color:blue", "transition:all .1s linear;border:2px solid", format!("{each} color"), true),
    ];
    let mut wrong = Vec::new();
    for (i, (to, own, names, moving)) in cases.iter().enumerate() {
        let mut page = Shown::open(&format!("texts-{i}"), &format!("<style>#a{{height:50px;color:black;{own}}}#a:hover{{{to}}}</style><p id=a>text</p>"));
        let node = page.node("a");
        // (Twice: one that has just become the text's is the text's from then on.)
        for turn in 0..2 {
            page.point(10.0, 30.0);
            for _ in 0..3 {
                page.frame();
            }
            let border = page.view.page.nodes[node].style.border_rgba();
            let ends = [0x0000_00FF, 0xFF00_00FF, 0x0080_00FF, 0x0000_FFFF];
            for _ in 0..8 {
                page.frame();
            }
            let mut run: Vec<String> = page.events().iter().filter_map(|e| Some(e.strip_prefix("transitionrun ")?.to_string())).collect();
            let mut wanted: Vec<&str> = names.split_whitespace().collect();
            run.sort_unstable();
            wanted.sort_unstable();
            if run != wanted || ends.contains(&border) == *moving {
                wrong.push(format!("{own} -> {to}, turn {turn}: {run:?}, border {border:08X}"));
            }
            page.point(10.0, 250.0);
            for _ in 0..12 {
                page.frame();
            }
            page.events();
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The events of a frame in Chromium 152's order: element by element, an element's by when they began then by name, each
/// `transitionrun` followed by its `transitionstart` (read there from this page).
#[test]
fn events_are_told_element_by_element() {
    let mut page = Shown::open(
        "order",
        "<style>body{height:200px}p{margin:0;height:20px;transition:all .1s linear;color:black}body:hover p{color:red;background:blue;filter:blur(1px)}</style><p id=a>a</p><div><p id=b>b</p></div><p id=c>c</p>",
    );
    page.point(10.0, 100.0);
    for _ in 0..12 {
        page.frame();
    }
    let names: Vec<(usize, String)> = ["a", "b", "c"].iter().map(|id| page.node(id)).flat_map(|n| ["background-color", "color", "filter"].map(|p| (n, p.to_string()))).collect();
    let told: Vec<(usize, String, &str)> = page.view.take_css_events().into_iter().map(|e| (e.target, e.name, e.kind)).collect();
    let begun = names.iter().flat_map(|(n, p)| ["transitionrun", "transitionstart"].map(|kind| (*n, p.clone(), kind)));
    let ended = names.iter().map(|(n, p)| (*n, p.clone(), "transitionend"));
    assert_eq!(told, begun.chain(ended).collect::<Vec<_>>());
}
