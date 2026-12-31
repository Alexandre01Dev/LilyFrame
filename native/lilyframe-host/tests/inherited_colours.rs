//! A colour on its way from one to another, for the elements that inherit it: a text, a border or a background in the text's
//! colour are their parent's at each moment, and the scripts are told of the parent's alone (Chromium 152, 31 December 2026).
#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::View;
use lilyframe_host::{Pointer, PointerKind};

const BOUNDS: Rect = Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 };
const RED: u32 = 0xC800_00FF;
const BLUE: u32 = 0x0000_C8FF;

struct Shown {
    view: View,
    host: FakeHost,
    list: DrawList,
}

impl Shown {
    /// The page at its first frame, a frame each sixtieth of a second from there.
    fn open(name: &str, content: &str) -> Shown {
        let dir = std::env::temp_dir().join(format!("lf-inherited-colours-{name}-{}", std::process::id()));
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

    fn frames(&mut self, count: usize) {
        (0..count).for_each(|_| self.frame());
    }

    fn over(&mut self, on: bool) {
        let y = if on { 5.0 } else { 290.0 };
        self.view.pointer(&mut self.host, Pointer { kind: PointerKind::Move, x: 5.0, y, button: 0, notches: 0.0, shift: false });
    }

    fn node(&self, id: &str) -> usize {
        self.view.page.nodes.iter().position(|node| node.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("#{id}"))
    }

    /// The colour of an element's own text.
    fn text(&self, id: &str) -> u32 {
        let element = self.node(id);
        self.view.page.nodes.iter().find(|n| n.parent == Some(element) && n.text.is_some()).unwrap_or_else(|| panic!("the text of #{id}")).text_style.rgba
    }

    fn border(&self, id: &str) -> u32 {
        self.view.page.nodes[self.node(id)].style.border_rgba()
    }

    fn fill(&self, id: &str) -> u32 {
        self.view.page.nodes[self.node(id)].style.rgba()
    }

    /// The picture an svg draws, as its node has it.
    fn picture(&self, id: &str) -> String {
        format!("{:?}", self.view.page.nodes[self.node(id)].image)
    }

    fn events(&mut self) -> Vec<(usize, String)> {
        self.view.take_css_events().into_iter().map(|e| (e.target, format!("{} {}", e.kind, e.name))).collect()
    }
}

const PAGE: &str = "<style>
#p { color: rgb(200, 0, 0); transition: color .2s linear; height: 200px }
#p:hover { color: rgb(0, 0, 200) }
#line { border: 2px solid }
#fill { background: currentcolor; height: 9px }
#before::before { content: 'x' }
#same { color: inherit } #word { color: currentcolor }
#own { color: rgb(0, 160, 0) }
#other { color: rgb(1, 1, 1) } #p:hover #other { color: rgb(2, 2, 2) }
#slow { transition: background-color 9s }
</style><div id=p>parent <span id=c>child <i id=g>grandchild</i></span> <b id=line>line</b><div id=fill></div><p id=before>before</p>
<span id=same>same</span> <span id=word>word</span> <span id=own>own</span> <span id=other>other</span> <span id=slow>slow</span></div>";

#[test]
fn what_inherits_a_colour_in_transition_has_that_of_its_parent_at_each_moment() {
    let mut page = Shown::open("transition", PAGE);
    let texts = ["c", "g", "line", "before", "same", "word", "slow"];
    let parent = page.node("p");
    for (on, end) in [(true, BLUE), (false, RED)] {
        page.over(on);
        let mut seen = Vec::new();
        for frame in 0..15 {
            page.frame();
            let now = page.text("p");
            seen.push(now);
            let others: Vec<(&str, u32)> = texts.iter().map(|id| (*id, page.text(id))).chain([("its border", page.border("line")), ("its fill", page.fill("fill"))]).collect();
            for (id, colour) in others {
                assert_eq!(colour, now, "{id}, frame {frame} of {seen:08X?}");
            }
            assert_eq!(page.text("own"), 0x00A0_00FF, "a colour of its own stays");
            assert_eq!(page.text("other"), if on { 0x0202_02FF } else { 0x0101_01FF }, "and changes at once");
        }
        let between = seen.iter().filter(|c| ![RED, BLUE].contains(c)).count();
        assert!(between >= 9, "the whole way: {seen:08X?}");
        assert_eq!(seen[14], end, "{seen:08X?}");
        let events = page.events();
        assert!(events.iter().all(|e| e.0 == parent), "of the parent alone: {events:?}");
        assert_eq!(events.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(), ["transitionrun color", "transitionstart color", "transitionend color"]);
        assert!(!page.view.animating(), "{}", page.view.animating_why());
    }
}

#[test]
fn a_change_on_the_way_turns_them_all_back() {
    let mut page = Shown::open("back", PAGE);
    page.over(true);
    page.frames(6);
    page.over(false);
    let mut last = 0;
    for frame in 0..15 {
        page.frame();
        last = page.text("p");
        assert_eq!([page.text("c"), page.text("g"), page.border("line"), page.fill("fill")], [last; 4], "frame {frame}");
    }
    assert_eq!(last, RED);
}

/// On a page with colours of no old notation, a transition goes by the declarations of each moment: what is in the element is
/// computed again with it, and has no transition besides.
#[test]
fn a_wide_colour_in_transition_is_inherited_too() {
    let wide = PAGE.replace("color: rgb(200, 0, 0)", "color: oklch(0.4 0.1 20)").replace("color: rgb(0, 0, 200)", "color: oklch(0.7 0.2 140)");
    let mut page = Shown::open("wide", &wide);
    let from = page.text("p");
    page.over(true);
    let mut seen = Vec::new();
    for frame in 0..15 {
        page.frame();
        seen.push(page.text("p"));
        assert_eq!([page.text("c"), page.text("g"), page.border("line"), page.fill("fill")], [seen[frame]; 4], "frame {frame}: {seen:08X?}");
    }
    let end = seen[14];
    assert!(end != from && seen.iter().filter(|c| ![from, end].contains(c)).count() >= 9, "{seen:08X?}");
}

/// The value a script reads, and what else moves the same texts: an opacity of its own, at its own pace.
#[test]
fn a_script_reads_the_moment_and_an_opacity_is_the_elements_own() {
    let mut page = Shown::open("read", PAGE);
    page.over(true);
    page.frames(6);
    let (parent, child) = (page.node("p"), page.node("c"));
    let read = page.view.value_in_motion(parent, "color", None);
    assert!(read.as_deref().is_some_and(|c| c.starts_with("rgb(") && c != "rgb(0, 0, 200)"), "{read:?}");
    assert_eq!(page.view.value_in_motion(child, "color", None), read);

    let faded = "<style>#p { color: red; transition: color 9s } #c { opacity: 1 } #p:hover #c { opacity: .5 }</style><div id=p>parent <span id=c>child</span></div>";
    let mut page = Shown::open("opacity", faded);
    page.over(true);
    page.frames(2);
    let shown = (page.text("c") & 0xFF) as f64 / 255.0 * page.view.page.nodes[page.node("c")].group_opacity.unwrap_or(1.0);
    assert!((shown - 0.5).abs() < 0.01, "at once, not in the nine seconds of the parent's colour: {shown}");
}

const MOVED: &str = "<style>
@keyframes k { from { color: rgb(200, 0, 0) } to { color: rgb(0, 0, 200) } }
#p { height: 200px }
#line { border: 2px solid }
#fill { background: currentcolor; height: 9px }
#before::before { content: 'x' }
#own { color: rgb(0, 160, 0) }
</style>";
const INSIDE: &str = "parent <span id=c>child <i id=g>grandchild</i></span> <b id=line>line</b><div id=fill></div><p id=before>before</p> <span id=own>own</span>";

fn all_as_the_parent(page: &Shown, when: &str) -> u32 {
    let now = page.text("p");
    for (id, colour) in [("c", page.text("c")), ("g", page.text("g")), ("line", page.text("line")), ("before", page.text("before")), ("its border", page.border("line")), ("its fill", page.fill("fill"))] {
        assert_eq!(colour, now, "{id}, {when}: {now:08X}");
    }
    assert_eq!(page.text("own"), 0x00A0_00FF, "a colour of its own stays, {when}");
    now
}

#[test]
fn what_inherits_an_animated_colour_has_it_at_each_moment_at_its_end_and_no_more_once_it_stops() {
    let css = "#p { animation: k .2s linear forwards } #p:hover { animation: none; color: rgb(9, 9, 9) }";
    let mut page = Shown::open("keyframes", &format!("{MOVED}<style>{css}</style><div id=p>{INSIDE}</div>"));
    let mut seen = vec![all_as_the_parent(&page, "first")];
    for frame in 0..15 {
        page.frame();
        seen.push(all_as_the_parent(&page, &format!("frame {frame}")));
    }
    let between = seen.iter().filter(|c| ![RED, BLUE].contains(c)).count();
    assert!(between >= 9, "the whole way: {seen:08X?}");
    assert_eq!(seen[15], BLUE, "it keeps its end: {seen:08X?}");
    page.over(true);
    page.frames(2);
    assert_eq!(all_as_the_parent(&page, "stopped"), 0x0909_09FF);
}

/// Out of sight, it is not computed again at each frame; near the window, it is right in the first picture, its animation still
/// running or over.
#[test]
fn an_animated_colour_waits_out_of_sight() {
    for (name, timing) in [("runs", "k 2s linear infinite alternate"), ("ends", "k .1s linear forwards")] {
        let mut page = Shown::open(name, &format!("{MOVED}<style>#p {{ animation: {timing} }} #far {{ height: 4000px }}</style><div id=far></div><div id=p>{INSIDE}</div>"));
        let first = page.text("c");
        page.frames(20);
        assert_eq!(page.text("c"), first, "{name}: held");
        page.view.set_scroll_y(4000.0);
        page.frame();
        let now = all_as_the_parent(&page, &format!("{name}, in sight"));
        assert_ne!(now, first, "{name}");
        if name == "ends" {
            assert_eq!(now, BLUE);
        }
    }
}

const DRAWING: &str = "width=9 height=9><rect width=9 height=9 fill=currentcolor /></svg>";

/// What its host moves by no transition, an svg's picture in the text's colour, is drawn again at each moment: with the parent's
/// colour, with the svg's own, and with an animated one.
#[test]
fn an_svg_in_the_texts_colour_follows_it() {
    let hover = "#p { height: 200px } #p:hover { --on: 1 }";
    let cases = [
        ("parent", format!("{hover} #p {{ color: rgb(200, 0, 0); transition: color .2s linear }} #p:hover {{ color: rgb(0, 0, 200) }}")),
        ("own", format!("{hover} #s {{ color: rgb(200, 0, 0); transition: color .2s linear }} #p:hover #s {{ color: rgb(0, 0, 200) }}")),
        ("keyframes", format!("{hover} @keyframes k {{ from {{ color: rgb(200, 0, 0) }} to {{ color: rgb(0, 0, 200) }} }} #p:hover {{ animation: k .2s linear both }}")),
    ];
    let still = |colour: &str| Shown::open("still", &format!("<style>#p {{ color: {colour} }}</style><div id=p><svg id=s {DRAWING}</div>")).picture("s");
    let (blue, red) = (still("rgb(0, 0, 200)"), still("rgb(200, 0, 0)"));
    assert_ne!(blue, red);
    for (name, css) in cases {
        let mut page = Shown::open(name, &format!("<style>{css}</style><div id=p>words <svg id=s {DRAWING}</div>"));
        page.events();
        page.over(true);
        let mut seen: Vec<String> = Vec::new();
        for _ in 0..16 {
            page.frame();
            seen.push(page.picture("s"));
        }
        assert_eq!(seen[15], blue, "{name}: its end");
        let mut between = seen.clone();
        between.retain(|p| *p != blue && *p != red);
        between.dedup();
        assert!(between.len() >= 9, "{name}: {} pictures on the way", between.len());
        let drawing = page.node("s");
        let told = page.events().iter().filter(|e| e.0 == drawing).count();
        assert_eq!(told, if name == "own" { 3 } else { 0 }, "{name}: a transition of its own is told, its parent's is the parent's");
    }
}

/// An outline and a shadow in the text's colour, on an element that holds no other: with it too.
#[test]
fn an_outline_and_a_shadow_in_the_texts_colour_follow_it() {
    let css = "#p { color: rgb(200, 0, 0); transition: color .2s linear; height: 200px } #p:hover { color: rgb(0, 0, 200) } #o { outline: 2px solid } #b { box-shadow: 0 0 0 3px }";
    let mut page = Shown::open("outline", &format!("<style>{css}</style><div id=p>words <span id=o>outline</span> <span id=b>shadow</span></div>"));
    page.over(true);
    let mut seen = Vec::new();
    for frame in 0..15 {
        page.frame();
        let now = page.text("p");
        assert_eq!([page.text("o"), page.text("b")], [now; 2], "their texts, frame {frame}");
        let shadow = page.view.page.nodes[page.node("b")].shadows.as_ref().and_then(|all| all[0].rgba);
        assert_eq!(shadow, Some(now), "the shadow, frame {frame}");
        seen.push(now);
    }
    assert!(seen.iter().filter(|c| ![RED, BLUE].contains(c)).count() >= 9, "{seen:08X?}");
}
