//! A view transition of a page, led as its scripts' side leads it (`Scripts::view_transition`): what the frames draw.

use crate::draw::{DrawList, ItemKind, Rect};
use crate::record::Record;
use crate::test_host::FakeHost;
use crate::images::{ImageStore, SvgParts};
use crate::scrollbar::Textures;
use crate::view::{Glyph, Host, ImageTexture, View, ViewOptions};

struct Shown {
    opened: crate::Opened,
    list: DrawList,
    /// The motions' clock, in milliseconds.
    now: f64,
}

/// A 400 by 300 window: #a is shown apart, and #b in it by a name of its own once it has the class.
const PAGE: &str = "<!doctype html><style>body{margin:0;background:#101010} \
    #a{position:absolute;left:20px;top:20px;width:100px;height:50px;background:#010203;view-transition-name:hero;view-transition-class:one} \
    #a.n{left:120px;top:80px;width:200px;height:100px;background:#040506} #b{width:10px;height:10px;background:#070809} #b.n{view-transition-name:hero} \
    ::view-transition-group(.one){z-index:3} ::view-transition-old(hero){opacity:.99}</style><body><div id=a><div id=b></div></div></body>";

impl Shown {
    fn new(tag: &str, page: &str) -> Shown {
        let dir = std::env::temp_dir().join(format!("lf-transition-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let mut shown = Shown { opened, list: DrawList::new(), now: 0.0 };
        shown.frame(0.0);
        shown
    }

    fn frame(&mut self, after: f64) {
        self.now += after;
        self.list = DrawList::new();
        self.opened.view.motion_clock = Some(self.now);
        self.opened.view.frame(&mut FakeHost, &mut self.list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    }

    fn view(&mut self) -> &mut View {
        &mut self.opened.view
    }

    /// What was changed in the page's DOM, brought into the page.
    fn restructure(&mut self) {
        let live = self.opened.live.as_mut().unwrap();
        let (touched, changes) = (live.take_touched(), live.take_changes());
        let change = self.opened.view.page.live_mut().unwrap().restructure(live.dom(), &touched, &changes).unwrap();
        self.opened.view.rebase(&change).unwrap();
    }

    fn class(&mut self, name: &str, class: &str) {
        let live = self.opened.live.as_mut().unwrap();
        let id = live.js_id(live.dom().find_by_id(lilyframe_compiler::html::DOCUMENT, name).unwrap()).unwrap();
        live.apply(&Record::Attr { i: id, n: "class".into(), v: Some(class.into()) });
        self.restructure();
    }

    /// The transition up to its boxes: what `change` does of the page in it.
    fn transit(&mut self, change: impl FnOnce(&mut Shown)) {
        self.view().ask_view_transition();
        assert_eq!(self.view().view_transition_state(), "wait");
        self.frame(16.0);
        assert_eq!(self.view().view_transition_state(), "ready");
        change(self);
        self.view().view_transition_changed();
        assert_eq!(self.view().view_transition_state(), "wait");
        self.frame(16.0);
    }

    fn show(&mut self) {
        let boxes = self.view().show_view_transition().expect("its boxes");
        self.opened.live.as_mut().unwrap().show_view_transition(Some(&boxes));
        self.restructure();
        self.frame(0.0);
    }

    fn end(&mut self) {
        self.view().end_view_transition();
        self.opened.live.as_mut().unwrap().show_view_transition(None);
        self.restructure();
        self.frame(16.0);
    }

    /// Where rectangles of this colour are drawn, each with what the layers around it leave of it.
    fn drawn(&self, rgb: u32) -> Vec<([i32; 4], f32)> {
        let mut alphas = vec![1.0f32];
        let mut found = Vec::new();
        for item in &self.list.items {
            match item.kind {
                ItemKind::LayerBegin => alphas.push(alphas.last().unwrap() * item.thickness),
                ItemKind::LayerEnd => drop(alphas.pop()),
                ItemKind::Rect | ItemKind::Shape if item.rgba >> 8 == rgb => {
                    let r = self.list.drawn_bounds(item.matrix, item.rect);
                    found.push(([r.x, r.y, r.w, r.h].map(|v| v.round() as i32), *alphas.last().unwrap()));
                }
                _ => {}
            }
        }
        found
    }
}

/// What the page showed fades out as what it shows now fades in, both in a box that goes from the place of one to the
/// other's; then the page alone.
#[test]
fn an_element_goes_from_where_it_was_to_where_it_is() {
    let mut s = Shown::new("goes", PAGE);
    assert_eq!(s.drawn(0x010203), [([20, 20, 100, 50], 1.0)]);
    s.transit(|s| {
        s.class("a", "n");
        s.frame(16.0);
        // (The page as it was, while its scripts change it.)
        assert_eq!((s.drawn(0x010203), s.drawn(0x040506)), (vec![([20, 20, 100, 50], 1.0)], vec![]));
    });
    assert_eq!((s.drawn(0x010203), s.drawn(0x040506)), (vec![([20, 20, 100, 50], 1.0)], vec![]));
    s.show();
    // (As its box starts, the old one whole but for what the page's own rule takes; the new one as wide as the box.)
    let (old, new) = (s.drawn(0x010203), s.drawn(0x040506));
    assert_eq!(old.iter().map(|o| o.0).collect::<Vec<_>>(), [[20, 20, 100, 50]]);
    assert!(new.iter().all(|n| n.0 == [20, 20, 100, 50] && n.1 < 0.01), "{new:?}");
    assert!(s.view().view_transition_runs());
    // Half way: between the two places, each of the two half there.
    s.frame(125.0);
    let (old, new) = (s.drawn(0x010203), s.drawn(0x040506));
    let ([x, y, w, h], out) = old[0];
    assert!(x > 60 && x < 119 && y > 40 && y < 79 && w > 140 && w < 199 && h == (w as f32 / 2.0).round() as i32, "{old:?}");
    assert_eq!(new[0].0, [x, y, w, h]);
    // (The two added to one another, in a layer of their own: each blend is in an isolated one.)
    let blends: Vec<usize> = s.list.items.iter().enumerate().filter(|(_, i)| DrawList::blend_of(i) == 16).map(|(at, _)| at).collect();
    assert_eq!(blends.len(), 4, "the page's two, and the element's");
    for at in blends {
        let mut depth = 0;
        let around = s.list.items[..at].iter().rev().find(|i| {
            depth += match i.kind {
                ItemKind::LayerEnd => 1,
                ItemKind::LayerBegin => -1,
                _ => 0,
            };
            depth < 0
        });
        assert!(around.is_some_and(|i| DrawList::is_isolated(i) && DrawList::blend_of(i) == 0));
    }
    assert!((out + new[0].1 - 1.0).abs() < 0.02, "{old:?} {new:?}");
    assert!(s.view().view_transition_runs());
    s.frame(200.0);
    s.frame(16.0);
    assert!(!s.view().view_transition_runs());
    s.end();
    assert_eq!((s.drawn(0x010203), s.drawn(0x040506)), (vec![], vec![([120, 80, 200, 100], 1.0)]));
    assert_eq!(s.view().view_transition_state(), "none");
    assert!(s.view().transition.is_none(), "its pictures are let go");
}

/// The page's own rules reach the boxes as pseudo-elements of the root element, and no other rule does.
#[test]
fn the_pages_rules_style_the_boxes() {
    let page = PAGE.replace("</style>", "* { outline: 3px solid #0a0b0c } div { background: #0d0e0f }</style>");
    let mut s = Shown::new("rules", &page);
    s.transit(|s| s.class("a", "n"));
    s.show();
    let node = |s: &mut Shown, name: &str| {
        let n = s.view().transition_box(name).unwrap_or_else(|| panic!("{name}"));
        s.view().page.nodes[n].clone()
    };
    let group = node(&mut s, "view-transition-group(hero)");
    assert_eq!(group.z_index, Some(3));
    assert!(group.outline.is_none(), "`*` is none of them");
    assert_eq!(group.style.rgba() & 0xFF, 0, "nor `div`");
    assert!(node(&mut s, "view-transition-old(hero)").group_opacity.is_some());
    assert!(node(&mut s, "view-transition-group(root)").z_index.is_none());
}

/// Two elements of one name: no transition, and the page is drawn as ever once it is over.
#[test]
fn a_name_given_twice_has_no_transition() {
    let mut s = Shown::new("twice", PAGE);
    s.transit(|s| s.class("b", "n"));
    assert_eq!(s.view().view_transition_state(), "named twice");
    assert!(s.view().show_view_transition().is_none());
    s.end();
    assert_eq!(s.drawn(0x070809), [([20, 20, 10, 10], 1.0)]);
}

/// A background of `background-clip: border-area` is drawn through a mask of its border, whatever its border's colour.
#[test]
fn a_background_is_drawn_under_the_border_alone() {
    let page = "<!doctype html><style>body{margin:0} div{position:absolute;width:100px;height:60px;box-sizing:border-box;border:10px solid transparent} \
        #a{background:#010203 border-area} #b{top:100px;background:#040506}</style><body><div id=a></div><div id=b></div>";
    let s = Shown::new("area", page);
    let kinds: Vec<ItemKind> = s.list.items.iter().map(|i| i.kind).collect();
    let fill = s.list.items.iter().position(|i| i.rgba >> 8 == 0x010203).expect("its background");
    let mask = kinds[..fill].iter().rposition(|k| *k == ItemKind::LayerMask).expect("a mask before it");
    let whites = s.list.items[..mask].iter().filter(|i| i.rgba == 0xFFFF_FFFF).count();
    assert!(whites >= 1, "the border in it: {kinds:?}");
    let other = s.list.items.iter().position(|i| i.rgba >> 8 == 0x040506).expect("the other's");
    assert!(!kinds[fill..other].contains(&ItemKind::LayerMask), "none for the other");
}

/// A picture of other proportions than its box is fitted as a replaced element's: `object-fit: cover`, about its middle.
#[test]
fn a_picture_is_fitted_in_its_box() {
    let css = "::view-transition-group(hero) { animation: none } ::view-transition-old(hero), ::view-transition-new(hero) { height: 100%; object-fit: cover } \
        ::view-transition-old(hero) { overflow: clip } </style>";
    let mut s = Shown::new("fitted", &PAGE.replace("height:100px;background:#040506", "height:200px;background:#040506").replace("</style>", css));
    s.transit(|s| s.class("a", "n"));
    s.show();
    // (The box is the new one's, 200 by 200 at 120, 80: the old one, 100 by 50, is four times as large, cut at its sides.)
    let old = s.list.items.iter().find(|i| i.rgba >> 8 == 0x010203).expect("the old one");
    assert_eq!([old.rect.x, old.rect.y, old.rect.w, old.rect.h].map(|v| v.round()), [20.0, 80.0, 400.0, 200.0]);
    let clip = s.list.clips[usize::try_from(old.clip).expect("cut")];
    assert_eq!([clip.x, clip.y, clip.w, clip.h].map(|v| v.round()), [120.0, 80.0, 200.0, 200.0]);
    // (Cut by its `overflow` alone.)
    let new = s.list.items.iter().find(|i| i.rgba >> 8 == 0x040506).expect("the new one");
    assert!(usize::try_from(new.clip).is_err() || s.list.clips[new.clip as usize].w > 200.0);
}

/// What blends in a stacking context blends with what is in it alone; in none, with the page.
#[test]
fn a_blend_stops_at_its_stacking_context() {
    let page = "<!doctype html><style>div { position: absolute; width: 50px; height: 50px } i { position: absolute; width: 60px; height: 20px; background: #010203; mix-blend-mode: multiply } \
        #b { isolation: isolate; left: 100px } #c { z-index: 1; left: 200px }</style><body><div id=a><i></i></div><div id=b><i></i></div><div id=c><i></i></div>";
    let s = Shown::new("blends", page);
    let layers: Vec<(bool, u8)> =
        s.list.items.iter().filter(|i| i.kind == ItemKind::LayerBegin).map(|i| (DrawList::is_isolated(i), DrawList::blend_of(i))).collect();
    assert_eq!(layers, [(true, 1), (true, 0), (true, 1), (true, 0), (true, 1)]);
}

/// `view-transition-group: contain` and `nearest` (CSS View Transitions 2 §4): a group in the box of the groups of another, where
/// it is in that one, and as wide as the element's padding box.
#[test]
fn a_group_goes_in_the_group_that_contains_it() {
    let nested = "#a { box-sizing: border-box; border: 5px solid; view-transition-group: contain } #b, #b.n { view-transition-name: inner } </style>";
    let mut s = Shown::new("nested", &PAGE.replace("</style>", nested));
    s.transit(|s| s.class("a", "n"));
    s.show();
    let (children, inner) = {
        let view = s.view();
        let find = |view: &View, name: &str| view.transition_box(name).unwrap_or_else(|| panic!("{name}"));
        (find(view, "view-transition-group-children(hero)"), find(view, "view-transition-group(inner)"))
    };
    let view = s.view();
    assert_eq!(view.page.nodes[inner].parent, Some(children));
    assert_eq!(view.page.nodes[children].style.border()[0], 5.0);
    assert!(view.transition_box("view-transition-group-children(inner)").is_none(), "none holds a group");
    // (It stays at the corner of the padding box of the one that moves.)
    s.frame(125.0);
    let (outer, inner) = (s.drawn(0x010203)[0].0, s.drawn(0x070809)[0].0);
    assert!(outer[0] > 30, "{outer:?}");
    assert!((inner[0] - outer[0] - 5).abs() <= 1 && (inner[1] - outer[1] - 5).abs() <= 1, "{inner:?} in {outer:?}");
}

/// An element shown apart in another that is turned is turned with it, in a group of its own as in the other's: its picture is
/// drawn in the other's list, which does not say so.
#[test]
fn a_box_in_a_turned_one_shown_apart_is_turned_with_it() {
    for contained in ["", "#a { view-transition-group: contain }"] {
        let css = format!("#a.n {{ transform: rotate(90deg) }} #b, #b.n {{ view-transition-name: inner }} ::view-transition-group(*) {{ animation-timing-function: linear }} {contained}</style>");
        let mut s = Shown::new("turned", &PAGE.replace("</style>", &css));
        s.transit(|s| s.class("a", "n"));
        s.show();
        s.frame(125.0);
        let view = s.view();
        let turn = |name: &str| view.page.nodes[view.transition_box(name).unwrap()].style.transform();
        let ([a, b, ..], [c, d, ..]) = (turn("view-transition-group(hero)"), turn("view-transition-group(inner)"));
        assert!((a - 0.5f64.sqrt()).abs() < 0.02 && (b - 0.5f64.sqrt()).abs() < 0.02, "halfway: {a} {b}");
        // (In the other's group, what turns is this one alone.)
        let own = if contained.is_empty() { (a, b) } else { (1.0, 0.0) };
        assert!((c - own.0).abs() < 0.02 && (d - own.1).abs() < 0.02, "{contained}: {c} {d}");
    }
}

/// A page scrolled sideways, then magnified: its elements go from where they show to where they do.
#[test]
fn a_page_moved_aside_has_its_transitions() {
    let page = PAGE.replace("</style>", "body { width: 1200px } #f { position: fixed; left: 300px; top: 5px; width: 20px; height: 20px; background: #0a0a0b; view-transition-name: fixed } </style>").replace("</body>", "<div id=f></div></body>");
    let mut s = Shown::new("aside", &page);
    s.view().set_scroll_x(15.0);
    s.frame(16.0);
    assert_eq!((s.drawn(0x010203)[0].0, s.drawn(0x0a0a0b)[0].0), ([5, 20, 100, 50], [300, 5, 20, 20]));
    s.transit(|s| s.class("a", "n"));
    assert_eq!(s.view().view_transition_state(), "ready");
    s.show();
    assert_eq!((s.drawn(0x010203)[0].0, s.drawn(0x0a0a0b)[0].0), ([5, 20, 100, 50], [300, 5, 20, 20]));
    s.frame(249.0);
    let new = s.drawn(0x040506)[0].0;
    assert!((new[0] - 105).abs() <= 1 && (new[1] - 80).abs() <= 1, "{new:?}");
    s.end();
    assert_eq!(s.drawn(0x040506)[0].0, [105, 80, 200, 100]);
}

/// From a page to the one that takes its place (`@view-transition { navigation: auto }` in both): what the first showed shows until
/// the second's boxes do, and goes to where its element of that name is there.
#[test]
fn a_page_goes_to_the_next_through_a_view_transition() {
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    let auto = |page: &str| page.replace("<style>", "<style>@view-transition { navigation: auto; types: next }");
    let mut first = Shown::new("first", &auto(PAGE));
    assert!(first.view().leave_with_pictures(&mut FakeHost, bounds, 1.0).is_none(), "of no origin");
    first.view().origin = "https://a.test".into();
    let left = first.view().leave_with_pictures(&mut FakeHost, bounds, 1.0).expect("its pictures");
    let mut second = Shown::new("second", &auto(PAGE).replace("left:20px;top:20px;width:100px;height:50px;background:#010203", "left:120px;top:80px;width:200px;height:100px;background:#040506"));
    second.view().origin = "https://a.test".into();
    assert!(second.view().arrive(left));
    second.frame(16.0);
    assert_eq!((second.drawn(0x010203), second.drawn(0x040506)), (vec![([20, 20, 100, 50], 1.0)], vec![]));
    assert_eq!((second.view().view_transition_arrived().as_deref(), second.view().view_transition_arrived()), (Some("next"), None));
    second.view().view_transition_changed();
    second.frame(16.0);
    second.show();
    second.frame(125.0);
    let (old, new) = (second.drawn(0x010203)[0].0, second.drawn(0x040506)[0].0);
    assert!(old == new && old[0] > 60 && old[0] < 119, "{old:?} {new:?}");
    assert!(second.view().shows_left());
    second.end();
    assert!(!second.view().shows_left());
    // Neither to a page of another origin, nor to one that has none.
    for (origin, page) in [("https://b.test", auto(PAGE)), ("https://a.test", PAGE.to_string())] {
        let left = first.view().leave_with_pictures(&mut FakeHost, bounds, 1.0).expect("its pictures");
        let mut other = Shown::new("other", &page);
        other.view().origin = origin.into();
        assert!(!other.view().arrive(left));
    }
}

/// The rules in the gaps of a grid and of a flex box, from the tracks the core tells once it is asked: over the background, from
/// the next frame on.
#[test]
fn the_gaps_of_a_grid_and_of_a_flex_box_have_their_rules() {
    let page = "<!doctype html><style>body { margin: 0 } #g { display: grid; grid-template-columns: 40px 40px; gap: 10px; column-rule: 2px solid #010203; row-rule: 4px solid #040506 } \
        i { height: 20px } #f { position: absolute; top: 100px; left: 10px; display: flex; gap: 6px; column-rule: 2px solid #070809 } #f i { width: 30px }</style>\
        <body><div id=g><i></i><i></i><i></i></div><div id=f><i></i><i></i></div></body>";
    let mut s = Shown::new("gaps", page);
    s.frame(16.0);
    assert_eq!(s.drawn(0x010203), [([44, 0, 2, 50], 1.0)]);
    assert_eq!(s.drawn(0x040506), [([0, 23, 90, 4], 1.0)]);
    assert_eq!(s.drawn(0x070809), [([42, 100, 2, 20], 1.0)]);
}

/// The same from right to left, of a flex box of rows, then of columns: each rule in the gap where it shows (Edge 159). And the
/// colors a `repeat()` holds.
#[test]
fn the_rules_of_a_flex_box_from_right_to_left_are_in_its_gaps() {
    let page = "<!doctype html><style>body { margin: 0 } .f { position: absolute; left: 0; top: 0; display: flex; flex-wrap: wrap; width: 140px; height: 100px; gap: 12px; align-content: flex-start; direction: rtl } i { width: 36px; height: 22px } \
        #r { column-rule: 4px solid #010203, 2px solid #040506 } #c { top: 200px; flex-direction: column; column-rule: 4px solid #070809; row-rule: 4px solid #0a0b0c } \
        #g { position: absolute; left: 200px; top: 0; display: grid; grid-template-columns: repeat(3, 20px); gap: 10px; column-rule-style: solid; column-rule-width: 2px; column-rule-color: repeat(2, #0d0e0f, #101112) }</style>\
        <body><div class=f id=r><i></i><i style='width: 60px'></i><i style='width: 70px; height: 30px'></i><i></i></div>\
        <div class=f id=c><i></i><i></i><i></i><i></i></div><div id=g><i></i><i></i><i></i></div></body>";
    let mut s = Shown::new("gaps-rtl", page);
    s.frame(16.0);
    assert_eq!(s.drawn(0x010203), [([96, 0, 4, 22], 1.0)]);
    assert_eq!(s.drawn(0x040506), [([63, 34, 2, 30], 1.0)]);
    assert_eq!(s.drawn(0x070809), [([96, 200, 4, 100], 1.0)]);
    assert_eq!(s.drawn(0x0a0b0c), [([104, 226, 36, 4], 1.0), ([104, 260, 36, 4], 1.0)]);
    assert_eq!(s.drawn(0x0d0e0f), [([224, 0, 2, 22], 1.0)]);
    assert_eq!(s.drawn(0x101112), [([254, 0, 2, 22], 1.0)]);
}

/// A host with a store of its own, which says what it made and what it let go of.
struct Stored {
    images: ImageStore,
    made: u32,
    gone: Vec<u32>,
}

impl Textures for Stored {
    fn texture(&mut self, _: &str, _: u32, _: u32, _: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        0
    }
}

impl Host for Stored {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
        None
    }
    fn svg_parts(&mut self, node: usize, key: &str) -> Option<std::rc::Rc<SvgParts>> {
        let made = &mut self.made;
        let parts = self.images.svg_parts(node, key, &mut |_, _, _| {
            *made += 1;
            *made
        });
        self.gone.extend(self.images.take_dropped());
        parts
    }
    fn image_made(&self, texture: u32) -> Option<u64> {
        self.images.made_at(texture)
    }
    fn image_again(&mut self, texture: u32, stays: u64) -> bool {
        self.images.again(texture, stays)
    }
    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }
    fn has_image(&self, key: &str) -> bool {
        self.images.has(key)
    }
    fn is_svg(&self, address: &str) -> bool {
        self.images.is_svg(address)
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

/// A large drawing in parts is asked for anew at each frame, and the texture it had is let go of: not while a transition shows the page as it
/// was, and then it is.
#[test]
fn a_transition_keeps_the_large_drawing_it_shows_as_it_was() {
    let page = "<!doctype html><style>body{margin:0} svg{display:block;width:640px;height:512px}</style>\
        <body><svg viewBox='0 0 640 512'><path id=p fill='teal' d='M0 0H640V100L0 140Z'/></svg></body>";
    let mut shown = Shown::new("parts", page);
    let mut host = Stored { images: ImageStore::new(Default::default()), made: 0, gone: Vec::new() };
    let frame = |shown: &mut Shown, host: &mut Stored| {
        host.images.begin_frame();
        host.gone.extend(host.images.take_dropped());
        shown.now += 16.0;
        shown.list = DrawList::new();
        shown.opened.view.motion_clock = Some(shown.now);
        shown.opened.view.frame(host, &mut shown.list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
        let drawn: Vec<u32> = shown.list.items.iter().filter(|i| i.kind == ItemKind::Image).map(|i| i.texture).collect();
        assert!(!drawn.is_empty() && drawn.iter().all(|t| !host.gone.contains(t)), "drawn: {drawn:?}, gone: {:?}", host.gone);
        drawn
    };
    let change = |shown: &mut Shown, y: u32| {
        let live = shown.opened.live.as_mut().unwrap();
        let id = live.js_id(live.dom().find_by_id(lilyframe_compiler::html::DOCUMENT, "p").unwrap()).unwrap();
        live.apply(&Record::Attr { i: id, n: "d".into(), v: Some(format!("M0 0H640V{y}L0 {}Z", y + 40)) });
        shown.restructure();
    };
    let old = frame(&mut shown, &mut host)[0];
    shown.view().ask_view_transition();
    assert!(frame(&mut shown, &mut host).contains(&old));
    change(&mut shown, 200);
    shown.view().view_transition_changed();
    frame(&mut shown, &mut host);
    let boxes = shown.view().show_view_transition().expect("its boxes");
    shown.opened.live.as_mut().unwrap().show_view_transition(Some(&boxes));
    shown.restructure();
    for y in 0..10 {
        // (The page goes on drawing under it.)
        change(&mut shown, 210 + y);
        assert!(frame(&mut shown, &mut host).contains(&old), "the page as it was, in the boxes");
    }
    shown.view().end_view_transition();
    shown.opened.live.as_mut().unwrap().show_view_transition(None);
    shown.restructure();
    (0..5).for_each(|_| drop(frame(&mut shown, &mut host)));
    assert!(host.gone.contains(&old), "nothing shows it any more");
    assert!(host.made as usize <= host.gone.len() + 2, "{} made, {} gone", host.made, host.gone.len());
}
