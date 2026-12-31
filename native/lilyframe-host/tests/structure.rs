//! A page compiled in the process (`open_site`) whose scripts insert, remove and restyle nodes: their changes compiled
//! into its tree and shown in place (`LiveStates::restructure`, `View::rebase`: the core's document given removals,
//! insertions and patches), never compiled again; the page then the same, node for node, as the same DOM compiled again,
//! and drawn the same. Needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json::{self, Json};
use lilyframe_host::view::ViewOptions;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
#[path = "support/mutation_world.rs"]
mod mutation_world;
use mutation_world::{FakeWorld, js_id};

const PAGE: &str = "<!doctype html><html><head><style>
body { font: 16px Arial; margin: 8px }
a:hover { color: red }
.x { color: blue }
.big { font-size: 24px; padding: 4px }
li:first-child { color: green }
li + li { border-top: 1px solid #ccc }
.row { display: flex; gap: 6px }
.pre::before { content: '> ' }
</style></head><body>
<ul id=u><li id=a>alpha</li><li id=b>beta</li><li id=c>gamma</li></ul>
<p id=p class=x>paragraph <b>bold</b> text</p>
<div id=r class=row><span>one</span><span>two</span></div>
<script></script>
</body></html>";

fn draw(view: &mut lilyframe_host::view::View) -> Vec<lilyframe_host::draw::Item> {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap_or_else(|e| panic!("a frame: {e:?}"));
    list.items.clone()
}

#[test]
fn scripts_insert_remove_and_restyle_nodes_compiled_in_place() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-structure-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions::default();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(options.clone())).unwrap();
    draw(&mut opened.view);
    let dom = opened.dom.take().unwrap();
    let tree = json::parse(&dom.document).unwrap();
    let (u, a, p, r) = (js_id(&tree, "u"), js_id(&tree, "a"), js_id(&tree, "p"), js_id(&tree, "r"));
    // First batch: an item added at the end, the first one taken out, the paragraph restyled; second: a span moved into
    // the list in a new item, a ::before brought in, and a text replaced.
    let first = format!(
        r#"[{{"o":"insert","p":{u},"b":null,"n":{{"i":9001,"t":"li","a":{{"class":"big"}},"c":[{{"i":9002,"x":"delta"}}]}}}},{{"o":"remove","p":{u},"i":{a}}},{{"o":"attr","i":{p},"n":"class","v":"big"}}]"#
    );
    let second = format!(
        r#"[{{"o":"insert","p":{u},"b":null,"n":{{"i":9003,"t":"li","a":{{}},"c":[{{"i":9004,"t":"em","a":{{}},"c":[{{"i":9005,"x":"epsilon"}}]}}]}}}},{{"o":"attr","i":{r},"n":"class","v":"row pre"}},{{"o":"text","i":{p},"t":9006,"x":"all new text"}}]"#
    );
    let mut world = FakeWorld { batches: vec![second, first, "[]".into()] };
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    assert_eq!(scripts.structures_in_place, 1, "the first batch compiled in place");
    // Drawn between the two batches (the core laid the first one out), then the second with the next frame's timers.
    draw(&mut opened.view);
    scripts.frame(&mut world, &mut opened.view);
    assert_eq!(scripts.structures_in_place, 2, "both batches compiled in place");
    assert_eq!(scripts.compiles, 0, "the page never compiled again");
    let shown = draw(&mut opened.view);
    // The same DOM compiled again: the same nodes, drawn the same.
    let bundle = scripts.live.as_mut().unwrap().compile().unwrap();
    let mut fresh = lilyframe_host::open_bundle(bundle, Some(options)).unwrap();
    assert_eq!(opened.view.page.nodes.len(), fresh.view.page.nodes.len(), "as many nodes");
    for (i, (a, b)) in opened.view.page.nodes.iter().zip(&fresh.view.page.nodes).enumerate() {
        assert!(a == b, "node {i} differs from the page compiled again:\n{a:?}\n{b:?}");
    }
    assert_eq!(shown, draw(&mut fresh.view), "drawn as the page compiled again");
    // Another frame on the page changed in place still lays out (the core took the removals and insertions).
    scripts.frame(&mut world, &mut opened.view);
    draw(&mut opened.view);
    std::fs::remove_dir_all(&dir).ok();
}

/// A list built again as it was (a framework's `replaceChildren` of the same items): the batch matched back to the page's
/// own elements (`LiveSite::reconcile`) changes nothing, so the page is neither compiled again nor restructured, and is
/// drawn as before.
#[test]
fn a_list_built_again_as_it_was_compiles_nothing() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-same-list-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let before = draw(&mut opened.view);
    let dom = opened.dom.take().unwrap();
    let tree = json::parse(&dom.document).unwrap();
    let (u, a, b, c) = (js_id(&tree, "u"), js_id(&tree, "a"), js_id(&tree, "b"), js_id(&tree, "c"));
    let item = |i: i32, id: &str, text: &str| {
        format!(r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{i},"t":"li","a":{{"id":"{id}"}},"c":[{{"i":{},"x":"{text}"}}]}}}}"#, i + 1)
    };
    let batch = format!(
        r#"[{{"o":"remove","p":{u},"i":{a}}},{{"o":"remove","p":{u},"i":{b}}},{{"o":"remove","p":{u},"i":{c}}},{},{},{}]"#,
        item(9101, "a", "alpha"),
        item(9103, "b", "beta"),
        item(9105, "c", "gamma")
    );
    let mut world = FakeWorld { batches: vec!["[]".into(), batch] };
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    assert_eq!((scripts.compiles, scripts.structures_in_place), (0, 0), "nothing compiled");
    assert_eq!(draw(&mut opened.view), before, "drawn as before");
    std::fs::remove_dir_all(&dir).ok();
}

/// A world whose first event's handler takes nodes out of the page (as VS Code removes what it faded out at its
/// transitionend): the events it is given, in order.
struct EventWorld {
    batches: Vec<String>,
    events: Vec<String>,
    on_first_event: Option<String>,
    /// What it answers an event (a bridge that says what the page hears: `heard:` and the kinds' bits).
    says: &'static str,
}

impl lilyframe_host::scripts::JsWorld for EventWorld {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        if name == "__lily_event" {
            self.events.push(arg.to_owned());
            if let Some(batch) = self.on_first_event.take() {
                self.batches.push(batch);
            }
            return Ok(self.says.into());
        }
        Ok(if name == "__lily_mutations" { self.batches.pop().unwrap_or_else(|| "[]".into()) } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

#[test]
fn css_events_of_a_frame_reach_their_elements_when_a_handler_changes_the_page() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-css-events-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    draw(&mut opened.view);
    let dom = opened.dom.take().unwrap();
    let tree = json::parse(&dom.document).unwrap();
    let (u, a, b, c) = (js_id(&tree, "u"), js_id(&tree, "a"), js_id(&tree, "b"), js_id(&tree, "c"));
    let leaf = |view: &lilyframe_host::view::View, text: &str| view.page.nodes.iter().position(|n| n.text.as_deref() == Some(text)).unwrap();
    let (alpha, gamma) = (leaf(&opened.view, "alpha"), leaf(&opened.view, "gamma"));
    let mut world = EventWorld {
        batches: vec!["[]".into()],
        events: Vec::new(),
        on_first_event: Some(format!(r#"[{{"o":"remove","p":{u},"i":{a}}},{{"o":"remove","p":{u},"i":{b}}}]"#)),
        says: "",
    };
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let event = |target: usize| lilyframe_host::motion::CssEvent::of(target, "transitionend", "opacity", 0.2);
    // Two transitions ending in the same frame; the first one's handler takes #a and #b out, which moves gamma's node.
    scripts.css_events(&mut world, &mut opened.view, &[event(alpha), event(gamma)]);
    assert_eq!(scripts.structures_in_place, 1, "the handler's removals compiled in place");
    assert_ne!(leaf(&opened.view, "gamma"), gamma, "gamma's node moved");
    let targets: Vec<i64> =
        world.events.iter().map(|e| json::parse(e).unwrap().get("target").and_then(Json::int).unwrap()).collect();
    assert_eq!(targets, vec![a as i64, c as i64], "each event on the element it was given for");
    std::fs::remove_dir_all(&dir).ok();
}

/// The event of a generated box's animation is its element's, and says which box it is of (CSS Animations 1 §4.1): a page
/// tells the end of its `::after`'s from its own.
#[test]
fn an_event_of_a_generated_box_says_which() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-pseudo-events-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = "<!DOCTYPE html><style>#a::before,#a::after{content:'';display:block;width:9px;height:9px}</style><div id=\"a\"></div>";
    std::fs::write(dir.join("index.html"), page).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let dom = opened.dom.take().unwrap();
    let a = js_id(&json::parse(&dom.document).unwrap(), "a");
    let node = |name: &str| opened.view.page.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"));
    let boxes = [node("::before"), node("::after"), node("::before") - 1];
    let mut world = EventWorld { batches: vec!["[]".into()], events: Vec::new(), on_first_event: None, says: "" };
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let events = boxes.map(|target| lilyframe_host::motion::CssEvent::of(target, "animationend", "spin", 0.2));
    scripts.css_events(&mut world, &mut opened.view, &events);
    let told: Vec<(i64, String)> = world
        .events
        .iter()
        .map(|e| {
            let e = json::parse(e).unwrap();
            let of = e.get("init").and_then(|i| i.get("pseudoElement")).and_then(Json::str).unwrap().to_owned();
            (e.get("target").and_then(Json::int).unwrap(), of)
        })
        .collect();
    let a = a as i64;
    assert_eq!(told, [(a, "::before".to_owned()), (a, "::after".to_owned()), (a, String::new())]);
    std::fs::remove_dir_all(&dir).ok();
}

/// A bridge that says which CSS events its page hears is sent those alone, after the first, which tells it the elements of all;
/// one that says nothing is sent them all.
#[test]
fn a_page_is_sent_the_css_events_it_hears() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-heard-events-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!DOCTYPE html><div id=\"a\">one</div><div id=\"b\">two</div>").unwrap();
    let folder = dir.to_string_lossy().into_owned();
    // (transitionend's bit is 64, transitionrun's 16.)
    for (says, sent) in [("", 6), ("heard:0", 1), ("heard:64", 3), ("heard:80", 4)] {
        let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
        let dom = opened.dom.take().unwrap();
        let tree = json::parse(&dom.document).unwrap();
        let ids = [js_id(&tree, "a"), js_id(&tree, "b")];
        let leaf = |text: &str| opened.view.page.nodes.iter().position(|n| n.text.as_deref() == Some(text)).unwrap();
        let nodes = [leaf("one"), leaf("two")];
        let mut world = EventWorld { batches: vec!["[]".into()], events: Vec::new(), on_first_event: None, says };
        let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
        let events: Vec<_> = ["transitionrun", "transitionstart", "transitionend"]
            .into_iter()
            .flat_map(|kind| nodes.map(|n| lilyframe_host::motion::CssEvent::of(n, kind, "opacity", 0.2)))
            .collect();
        scripts.css_events(&mut world, &mut opened.view, &events);
        assert_eq!(world.events.len(), sent, "{says:?}: {:?}", world.events);
        let others = |event: &str| format!("{:?}", json::parse(event).unwrap().get("others").unwrap());
        let both = format!("{:?}", json::parse(&format!("[{},{}]", ids[0].min(ids[1]), ids[0].max(ids[1]))).unwrap());
        assert_eq!(others(&world.events[0]), both, "told with the first");
        assert!(world.events[1..].iter().all(|e| others(e) != both), "and with no other");
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// A page compiled in the process whose media queries give elements other boxes at another width (a menu shown at
/// 600 px and more, a placeholder taken out): the resize restructures its tree in place (`LiveStates::resize`,
/// `View::rebase`), never compiling it again; the page then the same, node for node, as the page compiled at that width
/// (the C# host's restyle exact).
#[test]
fn a_resize_that_gives_elements_other_boxes_restructures_the_tree_in_place() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    const RESPONSIVE: &str = "<!doctype html><html><head><style>
body { font: 16px Arial; margin: 8px }
.wide { display: none; color: navy }
@media (min-width: 600px) { .wide { display: block } .narrow { display: none } }
</style></head><body>
<p class=narrow>a <b>small</b> window</p>
<nav class=wide><a href=#>one</a> <a href=#>two</a></nav>
<p>always</p>
</body></html>";
    let dir = std::env::temp_dir().join(format!("lilyframe-host-restyle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), RESPONSIVE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions::default();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(options.clone())).unwrap();
    draw(&mut opened.view);
    let narrow = opened.view.page.nodes.len();
    // Wider: the menu's boxes added, the placeholder's taken out.
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 300.0), 1.0).expect("a frame");
    assert!(!opened.view.recompile_wanted, "restructured in place, not compiled again");
    let fresh = lilyframe_host::open_site(&folder, "index.html", 800.0, 300.0, Some(options.clone())).unwrap();
    assert_ne!(opened.view.page.nodes.len(), narrow, "boxes added and taken out");
    assert_eq!(opened.view.page.nodes.len(), fresh.view.page.nodes.len(), "as many nodes as the page compiled at 800");
    for (i, (a, b)) in opened.view.page.nodes.iter().zip(&fresh.view.page.nodes).enumerate() {
        assert!(a == b, "node {i} differs from the page compiled at 800:\n{a:?}\n{b:?}");
    }
    // And back: the page compiled at 400 again.
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    let back = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(options)).unwrap();
    assert_eq!(opened.view.page.nodes.len(), back.view.page.nodes.len());
    for (i, (a, b)) in opened.view.page.nodes.iter().zip(&back.view.page.nodes).enumerate() {
        assert!(a == b, "node {i} differs from the page compiled at 400:\n{a:?}\n{b:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// A text field hidden in a narrow window (`visibility: hidden`, Bootstrap's off-canvas menu) and shown in a wide one:
/// the resize shows it in its new colours, and it shows its placeholder as the page compiled at that width does: when
/// only its styles change (its records patched) and when other boxes come with it (the tree restructured, the field in
/// another place).
#[test]
fn a_field_shown_by_a_resize_shows_its_placeholder() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    for (i, wide_only) in ["", "<p class=wide>menu</p>"].into_iter().enumerate() {
        field_shown_by_a_resize(i, wide_only);
    }
}

fn field_shown_by_a_resize(i: usize, wide_only: &str) {
    let form = format!(
        "<!doctype html><html><head><style>
body {{ font: 16px Arial; margin: 8px }}
@media (max-width: 599px) {{ .menu {{ visibility: hidden }} .wide {{ display: none }} }}
</style></head><body>
<div class=menu>{wide_only}<form><input type=text placeholder=Search> <button>Go</button></form></div>
<p>after</p>
</body></html>"
    );
    let dir = std::env::temp_dir().join(format!("lilyframe-host-field-{}-{i}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), form).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions::default();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(options.clone())).unwrap();
    draw(&mut opened.view);
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 300.0), 1.0).expect("a frame");
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 300.0), 1.0).expect("a frame");
    assert!(!opened.view.recompile_wanted, "restyled in place, not compiled again");
    let fresh = lilyframe_host::open_site(&folder, "index.html", 800.0, 300.0, Some(options)).unwrap();
    assert_eq!(opened.view.page.nodes.len(), fresh.view.page.nodes.len(), "as many nodes as the page compiled at 800");
    for (i, (a, b)) in opened.view.page.nodes.iter().zip(&fresh.view.page.nodes).enumerate() {
        assert!(a == b, "node {i} differs from the page compiled at 800:\n{a:?}\n{b:?}");
    }
    let field = opened.view.fields.values().next().expect("the input's field");
    let leaf = field.spec.leaf.expect("its text leaf");
    assert_eq!(opened.view.page.nodes[leaf].text.as_deref(), Some("Search"), "its placeholder shown");
    std::fs::remove_dir_all(&dir).ok();
}

/// A page compiled in the process whose :hover gives an element other boxes (a drop-down shown under the hovered menu):
/// the hover restructures the tree in place and taking the pointer away gives the page its boxes back, as compiled.
#[test]
fn a_hover_that_gives_elements_other_boxes_restructures_the_tree_in_place() {
    use lilyframe_host::{Pointer, PointerKind};
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    const MENU: &str = "<!doctype html><html><head><style>
body { font: 16px Arial; margin: 0 }
#menu { height: 40px; background: #eee }
.drop { display: none }
#menu:hover .drop { display: block }
</style></head><body>
<div id=menu>Menu<ul class=drop><li>first</li><li>second</li></ul></div>
<p>after</p>
</body></html>";
    let dir = std::env::temp_dir().join(format!("lilyframe-host-hover-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), MENU).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions::default();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(options.clone())).unwrap();
    draw(&mut opened.view);
    let at_rest: Vec<_> = opened.view.page.nodes.clone();
    let mut host = FakeHost;
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 20.0, y: 15.0, button: 0, notches: 0.0, shift: false });
    draw(&mut opened.view);
    assert!(!opened.view.recompile_wanted, "restructured in place, not compiled again");
    assert!(opened.view.page.nodes.len() > at_rest.len(), "the drop-down's boxes added");
    assert!(opened.view.page.nodes.iter().any(|n| n.text.as_deref() == Some("second")), "its items shown");
    // The pointer away: the boxes taken out again, the page as compiled.
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 300.0, y: 250.0, button: 0, notches: 0.0, shift: false });
    draw(&mut opened.view);
    assert_eq!(opened.view.page.nodes.len(), at_rest.len());
    for (i, (a, b)) in opened.view.page.nodes.iter().zip(&at_rest).enumerate() {
        assert!(a == b, "node {i} differs from the page at rest:\n{a:?}\n{b:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_page_written_as_a_bundle_reads_back_and_draws_the_same() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-write-page-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions::default();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(options.clone())).unwrap();
    let shown = draw(&mut opened.view);
    // The page compiled from its DOM, written as FrogLight's start-up snapshot writes it, then read back.
    let bundle = opened.live.as_mut().unwrap().compile().unwrap();
    let bytes = bundle.write_page();
    let read = lilyframe_host::bundle::Bundle::parse(&bytes).unwrap();
    assert_eq!(read.nodes, bundle.nodes, "the same records");
    assert_eq!(read.faces, bundle.faces, "the same faces");
    assert_eq!(read.meta, bundle.meta, "the same meta");
    assert_eq!(bytes, read.write_page(), "written again, the same bytes");
    let mut snapshot = lilyframe_host::open_bundle(read, Some(options)).unwrap();
    assert_eq!(draw(&mut snapshot.view), shown, "drawn as the page");
    std::fs::remove_dir_all(&dir).ok();
}

/// An insert record of `n` divs nested in one another under the element `parent`, their JS ids from `first`, the deepest
/// holding `text`.
/// 200 nested divs, the 150th `#x`, SECRET inside the deepest, with `css`.
fn deep_page(css: &str) -> String {
    let mut html = format!("<!doctype html><html><head><style>body {{ font: 16px Arial }} {css}</style></head><body>");
    for k in 1..=200 {
        html.push_str(if k == 150 { "<div id=x>" } else { "<div>" });
    }
    html.push_str("SECRET");
    html.push_str(&"</div>".repeat(200));
    html.push_str("</body></html>");
    html
}

/// The audit of 2026-11-25, M-1's surviving mutants. X2: a :hover giving display: none to an element 150 deep must send
/// what flattening put beside it hidden too (only #x's record was checked to go). X6: a script giving it a class of
/// opacity: 0 must leave the page shown no more (no test made a script's change refused).
/// The stack of a thread that takes a page as deep as may be: `release` bytes, what it is to fit in (in release on Windows
/// both tests below pass on 1 MiB, measured). A Windows debug build, whose frames are not optimized, took more than 2 MiB
/// and ended the whole test program: 4 MiB there.
fn deep_stack(release: usize) -> usize {
    if cfg!(all(windows, debug_assertions)) { 4 << 20 } else { release }
}

#[test]
fn past_the_cores_depth_a_hidden_element_hides_what_flattening_put_beside_and_a_script_is_refused() {
    let test = std::thread::Builder::new().stack_size(deep_stack(2 << 20)).spawn(past_the_cores_depth).unwrap();
    test.join().unwrap();
}

fn past_the_cores_depth() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    use lilyframe_host::live::{LiveStates, Restyled};
    // X2: SECRET's text, past the core's depth, re-sent with display: none (its record's style starts with it: 2).
    let page = lilyframe_compiler::compiler::compile(
        &deep_page("#x:hover { display: none }"),
        lilyframe_compiler::compiler::CompileOptions { viewport_width: 400.0, viewport_height: 300.0, best_effort: true, states: true, ..Default::default() },
    );
    let root = page.root.unwrap();
    let order = page.tree.descendants_and_self(root);
    let x = order.iter().position(|&n| page.tree[n].name.as_deref() == Some("x")).unwrap();
    let secret = order.iter().position(|&n| page.tree[n].text.as_deref() == Some("SECRET")).unwrap();
    let mut live = LiveStates::new(page, order, 0);
    let display = |record: &[u8]| {
        // The record's first property is its style (tag 1), whose first member is the display.
        assert_eq!(u16::from_le_bytes([record[2], record[3]]), 1);
        u32::from_le_bytes(record[8..12].try_into().unwrap())
    };
    let sent: Option<u32> = match live.apply(Some(x), None, None) {
        Restyled::Records(records) => records.iter().find(|r| r.0 == secret).map(|r| display(&live.record_of(r.1))),
        Restyled::Tree(change) => change.place(secret).and_then(|now| change.recorded(now)).map(|n| display(&live.record_of(n))),
        Restyled::Refused(why) => panic!("refused: {why}"),
    };
    assert_eq!(sent, Some(2), "SECRET not re-sent hidden");
    // X6: a script's class giving #x opacity: 0: the page shown no more.
    let dir = std::env::temp_dir().join(format!("lilyframe-host-deep-refused-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), deep_page(".o { opacity: 0 }")).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    assert!(!draw(&mut opened.view).is_empty());
    let dom = opened.dom.take().unwrap();
    let tree = json::parse(&dom.document).unwrap();
    let x = js_id(&tree, "x");
    let batch = format!(r#"[{{"o":"attr","i":{x},"n":"class","v":"o"}}]"#);
    let mut world = FakeWorld { batches: vec![batch, "[]".into()] };
    let _scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    assert!(opened.view.page.refusal().is_some_and(|why| why.contains("opacity") || why.contains("deeper")), "{:?}", opened.view.page.refusal());
    assert!(draw(&mut opened.view).is_empty(), "drawn after a refusal");
    std::fs::remove_dir_all(&dir).ok();
}

fn nested_insert(parent: i32, n: usize, first: i32, text: &str) -> String {
    let mut s = format!(r#"[{{"o":"insert","p":{parent},"b":null,"n":"#);
    for k in 0..n {
        s.push_str(&format!(r#"{{"i":{},"t":"div","a":{{}},"c":["#, first + k as i32));
    }
    s.push_str(&format!(r#"{{"i":{},"x":"{text}"}}"#, first + n as i32));
    s.push_str(&"]}".repeat(n));
    s.push_str("}]");
    s
}

#[test]
fn a_script_nesting_thousands_deep_is_capped_and_never_overflows() {
    // The audit of 2026-11-25, N4: the DOM's methods are not bounded by the parser's 512, and a subtree a script nested
    // thousands deep reached the host as one record of as many levels of JSON, read in a recursion (6,000 overflowed a
    // thread of 1 MiB). Now: the reader refuses past json::MAX_DEPTH (512 levels: a subtree of some 250 elements), and
    // subtrees inserted one under another are put no deeper than the parser nests, beside the deepest
    // (html::insert_capped), and drawn.
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    assert_eq!(json::MAX_DEPTH, 512);
    std::thread::Builder::new()
        .stack_size(deep_stack(1 << 20))
        .spawn(|| {
            let dir = std::env::temp_dir().join(format!("lilyframe-host-deep-script-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("index.html"), PAGE).unwrap();
            let folder = dir.to_string_lossy().into_owned();
            let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
            draw(&mut opened.view);
            let dom = opened.dom.take().unwrap();
            let p = js_id(&json::parse(&dom.document).unwrap(), "p");
            // Three subtrees of 240 (some 500 levels of JSON each), each under the last one's deepest: 723 deep, capped to 514;
            // 3,000 and 100,000 nested in one record: refused, at once.
            let t = std::time::Instant::now();
            let batches = vec![
                nested_insert(p, 100_000, 300_000, "deep"),
                nested_insert(p, 3_000, 200_000, "deep"),
                nested_insert(100_479, 240, 100_480, "c"),
                nested_insert(100_239, 240, 100_240, "b"),
                nested_insert(p, 240, 100_000, "a"),
                "[]".into(),
            ];
            let mut world = FakeWorld { batches };
            let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
            for _ in 0..4 {
                scripts.frame(&mut world, &mut opened.view);
            }
            assert!(t.elapsed() < std::time::Duration::from_secs(30), "{:?}", t.elapsed());
            let live = scripts.live.as_ref().unwrap().dom();
            let mut deepest = 0;
            let mut texts = 0;
            let mut stack = vec![(lilyframe_compiler::html::DOCUMENT, 0usize)];
            while let Some((e, depth)) = stack.pop() {
                deepest = deepest.max(depth);
                texts += usize::from(matches!(live[e].text.as_deref(), Some("a" | "b" | "c")));
                assert_ne!(live[e].text.as_deref(), Some("deep"), "a record past the reader's depth was applied");
                stack.extend(live[e].children.iter().map(|&c| (c, depth + 1)));
            }
            assert!(world.batches.is_empty(), "every batch was given: {} left", world.batches.len());
            assert_eq!(texts, 3, "the three subtrees of 240 were applied");
            assert!(deepest <= lilyframe_compiler::html::MAX_DEPTH + 2, "{deepest}");
            draw(&mut opened.view);
            std::fs::remove_dir_all(&dir).ok();
        })
        .unwrap()
        .join()
        .unwrap();
}
