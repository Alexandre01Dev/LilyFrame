//! A view transition of a page, led as its scripts' side leads it (`Scripts::view_transition`): what the frames draw.

use crate::draw::{DrawList, ItemKind, Rect};
use crate::record::Record;
use crate::test_host::FakeHost;
use crate::view::{View, ViewOptions};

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
