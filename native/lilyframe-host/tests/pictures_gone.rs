//! A page that goes on changing what it shows holds what it shows, and little more: the rasters of the elements that went, and the
//! gradients asked of a worker and asked for no more, are given back. In an application, whose page has no memory budget above it, one
//! of 1200 by 720 whose gradient changed at each frame held a gigabyte; elements made again at each frame, 900 MB in FrogLight.

use std::time::Duration;

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::record::{Node, NodeKind, Record};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};

/// A host whose pictures come from a store: what it was given, less what it was told to forget.
struct Store {
    images: ImageStore,
    made: u32,
    alive: std::collections::BTreeMap<u32, usize>,
    /// What each was made of.
    names: std::collections::BTreeMap<u32, String>,
    /// The large gradients that move are made at once, as FrogLight has them.
    at_once: bool,
}

impl Store {
    fn bytes(&self) -> usize {
        self.alive.values().sum()
    }
    fn gone(&mut self, textures: Vec<u32>) {
        for t in textures {
            assert!(self.alive.remove(&t).is_some(), "texture {t} given back twice");
        }
    }
}

impl Textures for Store {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        900_000
    }
}

impl Host for Store {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
    }
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let (made, alive, names) = (&mut self.made, &mut self.alive, &mut self.names);
        let image = self.images.image(key, rounded, shown, &mut |name, _, _, rgba| {
            *made += 1;
            names.insert(*made, name.to_owned());
            alive.insert(*made, rgba.len());
            *made
        });
        let dropped = self.images.take_dropped();
        self.gone(dropped);
        image
    }
    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }
    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }
    fn gradients_at_once(&mut self, on: bool) -> Option<u64> {
        self.at_once.then(|| self.images.gradients_at_once(on)).flatten()
    }
    fn forget_image(&mut self, key: &str) {
        let gone = self.images.forget(key);
        self.gone(gone);
    }
    fn raster_unwanted(&mut self, key: &str) {
        self.images.unwanted(key);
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

struct Page {
    opened: lilyframe_host::Opened,
    host: Store,
    list: DrawList,
    /// The elements `cards` put in `#all`, by their ids, and the last id given.
    cards: Vec<i32>,
    last: i32,
}

impl Page {
    fn new(tag: &str, html: &str) -> Page {
        let dir = std::env::temp_dir().join(format!("lf-gone-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), html).unwrap();
        let opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1200.0, 720.0, Some(ViewOptions::default())).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let host = Store { images: ImageStore::new(Default::default()), made: 0, alive: Default::default(), names: Default::default(), at_once: false };
        let mut page = Page { opened, host, list: DrawList::new(), cards: Vec::new(), last: 1_000_000 };
        page.frame();
        page
    }

    fn frame(&mut self) {
        self.host.images.begin_frame();
        self.list = DrawList::new();
        self.opened.view.frame(&mut self.host, &mut self.list, Rect::new(0.0, 0.0, 1200.0, 720.0), 1.0).expect("a frame");
        for item in self.list.items.iter().filter(|i| i.kind == ItemKind::Image && i.texture != 900_000) {
            assert!(self.host.alive.contains_key(&item.texture), "texture {} is drawn, and was given back", item.texture);
        }
    }

    /// What the pictures drawn in the last frame are of.
    fn drawn(&self) -> Vec<(&str, usize)> {
        let pictures = self.list.items.iter().filter(|i| i.kind == ItemKind::Image && i.texture != 900_000);
        pictures.map(|i| (self.host.names[&i.texture].as_str(), self.host.alive[&i.texture] / 4)).collect()
    }

    /// What a script did, brought into the page.
    fn apply(&mut self, records: Vec<Record>) {
        let live = self.opened.live.as_mut().unwrap();
        for record in &records {
            assert!(live.apply(record), "{record:?}");
        }
        let (touched, changes) = (live.take_touched(), live.take_changes());
        let change = self.opened.view.page.live_mut().unwrap().restructure(live.dom(), &touched, &changes).unwrap();
        self.opened.view.rebase(&change).unwrap();
    }

    fn id(&self, name: &str) -> i32 {
        let live = self.opened.live.as_ref().unwrap();
        live.js_id(live.dom().find_by_id(lilyframe_compiler::html::DOCUMENT, name).unwrap()).unwrap()
    }

    /// The elements in `#all` go, and one of each of these styles takes their place.
    fn cards(&mut self, styles: Vec<String>) {
        let p = self.id("all");
        let mut records: Vec<Record> = std::mem::take(&mut self.cards).into_iter().map(|i| Record::Remove { p, i }).collect();
        for style in styles {
            self.last += 1;
            self.cards.push(self.last);
            let attrs = vec![("class".to_owned(), "b".to_owned()), ("style".to_owned(), style)];
            let kind = NodeKind::Element { tag: "div".into(), attrs, raw: None, children: Vec::new(), tree: 0, shadow: None };
            records.push(Record::Insert { p, b: None, n: Node { id: self.last, kind } });
        }
        self.apply(records);
    }
}

/// A gradient over the whole page, another at each frame: the workers' results nobody waits for are not kept.
#[test]
fn a_large_gradient_changed_at_each_frame_keeps_none_of_those_before() {
    let mut page = Page::new("gradient", "<!doctype html><style>body{margin:0}#a{width:1200px;height:720px}</style><div id=a></div>");
    let a = page.id("a");
    let (mut most, mut waiting) = (0, 0);
    for n in 0..240 {
        let style = format!("background:linear-gradient({}deg,rgb({n},80,90),teal)", 1.0 + f64::from(n) / 3.0);
        page.apply(vec![Record::Attr { i: a, n: "style".into(), v: Some(style) }]);
        page.frame();
        (most, waiting) = (most.max(page.host.bytes()), waiting.max(page.host.images.pending_count()));
        if n % 8 == 0 {
            std::thread::sleep(Duration::from_millis(60));
        }
    }
    println!("{waiting} gradients held or being made at most, {} MB of pictures", most >> 20);
    assert!(waiting < 60, "{waiting} gradients made or being made, of 240");
    assert!(most < 64 << 20, "{} MB of pictures", most >> 20);
    // The page stops changing: its last one is made, and no worker is left.
    for _ in 0..400 {
        page.frame();
        if page.host.images.pending_count() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(page.host.images.pending_count(), 0);
}

/// The colour `rgb(n,9,9)` in a picture's name.
fn red(n: u32) -> String {
    format!("#{n:02x}0909")
}

/// A light a script moves, and a mask it opens, with a soft edge and a hard one, in a box and as large as the page: each frame draws its
/// own, none an empty place, and what goes by is not kept. Each stays when the page stops, until it is as fine as it is.
#[test]
fn a_large_gradient_that_moves_is_drawn_at_each_frame() {
    for (what, size, hard) in [("background", "400px", false), ("background", "400px", true), ("background", "100%", true), ("mask-image", "400px", true), ("mask-image", "100%", false)] {
        let case = format!("{what} {size} {hard}");
        let style = format!("<!doctype html><style>body{{margin:0;height:720px}}#a{{width:{size};height:{size}}}</style><div id=a></div>");
        let mut page = Page::new("moves", &style);
        page.host.at_once = true;
        let a = page.id("a");
        let text = |n: u32| format!("radial-gradient(circle at 50% 50%,rgb({n},9,9) 0px,rgb({n},9,9) {n}px,transparent {}px)", if hard { n + 2 } else { n + 300 });
        let back = if what == "background" { "" } else { "background:red;" };
        let (mut most, mut pixels) = (0, 0);
        for n in 1..120 {
            page.apply(vec![Record::Attr { i: a, n: "style".into(), v: Some(format!("{back}{what}:{}", text(n))) }]);
            page.frame();
            most = most.max(page.host.bytes());
            let drawn = page.drawn();
            // (The very first is a worker's.)
            assert!(n == 1 || drawn.iter().any(|(name, _)| name.contains(&red(n))), "{case}, frame {n}: {drawn:?}");
            pixels = drawn.iter().map(|d| d.1).max().unwrap_or(0);
        }
        println!("{case}: {} pictures made, the last of {pixels} pixels, {} MB at most", page.host.made, most >> 20);
        assert!(pixels >= 15_000, "{case}: {pixels} pixels");
        assert!(most <= 24 << 20, "{case}: {} MB", most >> 20);
        // It stands still: what was drawn stays until the fine one is there, which takes its place.
        let whole = if size == "100%" { 1200 * 720 } else { 400 * 400 };
        let mut last = 0;
        for _ in 0..300 {
            page.frame();
            let drawn = page.drawn();
            assert!(drawn.iter().any(|(name, _)| name.contains(&red(119))), "{case}: {drawn:?}");
            last = drawn.iter().map(|d| d.1).max().unwrap_or(0);
            if last == whole {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(last, whole, "{case}");
    }
}

/// A light that only goes from one place to another is made once, not at each pixel it goes; at rest it is dithered for its place.
#[test]
fn a_large_gradient_that_goes_elsewhere_is_not_made_again() {
    for waited_for in [false, true] {
        let style = "<!doctype html><style>body{margin:0;height:720px}#a{width:400px;height:400px;background:radial-gradient(closest-side,rgb(7,9,9),teal)}</style><div id=a></div>";
        let mut page = Page::new("elsewhere", style);
        page.host.images.waited_for = waited_for;
        let a = page.id("a");
        for _ in 0..200 {
            page.frame();
            if page.drawn().iter().any(|(name, pixels)| name.contains("gradient") && *pixels == 400 * 400) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let before = page.host.made;
        for n in 1..60 {
            page.apply(vec![Record::Attr { i: a, n: "style".into(), v: Some(format!("transform:translate({n}px,{}px)", 2 * n)) }]);
            page.frame();
            assert!(page.drawn().iter().any(|(name, pixels)| name.contains("gradient") && *pixels == 400 * 400), "{waited_for}, frame {n}: {:?}", page.drawn());
        }
        println!("waited for {waited_for}: {} pictures made in 59 frames; {:?}", page.host.made - before, page.drawn());
        assert!(page.host.made - before <= 1, "waited for {waited_for}: {} pictures made", page.host.made - before);
        for _ in 0..40 {
            page.frame();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(page.host.made - before <= 2, "waited for {waited_for}, at rest: {} pictures made", page.host.made - before);
    }
}

/// A picture taken, or a film drawn picture by picture: each has its gradients whole, the first as the others, and none is waited for.
#[test]
fn a_picture_that_is_waited_for_has_its_gradients_whole() {
    for (what, size, pixels) in [("background", "400px", 400 * 400), ("background", "100%", 1200 * 720), ("mask-image", "400px", 400 * 400)] {
        let style = format!("<!doctype html><style>body{{margin:0;height:720px}}#a{{width:{size};height:{size}}}</style><div id=a></div>");
        let mut page = Page::new("waited", &style);
        (page.host.at_once, page.host.images.waited_for) = (true, true);
        let a = page.id("a");
        for n in 1..20 {
            let back = if what == "background" { "" } else { "background:red;" };
            let text = format!("{back}{what}:radial-gradient(300px 170px at 50% 50%,rgb({n},9,9) 0%,rgb({n},9,9) {n}%,transparent 100%)");
            page.apply(vec![Record::Attr { i: a, n: "style".into(), v: Some(text) }]);
            page.frame();
            let drawn: usize = page.drawn().iter().filter(|(name, _)| name.contains(&red(n))).map(|d| d.1).sum();
            assert_eq!(drawn, pixels, "{what} {size}, frame {n}: {:?}", page.drawn());
            assert_eq!(page.host.images.pending_count(), 0);
        }
    }
}

/// Twelve cards made again at each frame, each with a gradient of its own: those that went leave little. Made again the same, they
/// take the pictures they had.
#[test]
fn elements_made_again_leave_few_pictures_behind() {
    let mut page = Page::new("cards", "<!doctype html><style>.b{display:inline-block;width:180px;height:120px}</style><div id=all></div>");
    let cards = |n: u32| (0..12).map(|i| format!("background:linear-gradient({}deg,rgb({},{},90),#fff)", 10 + i * 9, n % 256, i * 20)).collect::<Vec<_>>();
    let each = 180 * 120 * 4 * 12;
    let mut most = 0;
    for n in 0..240 {
        page.cards(cards(n));
        page.frame();
        most = most.max(page.host.bytes());
    }
    println!("{} pictures made, {} MB at most", page.host.made, most >> 20);
    assert!(page.host.made >= 200 * 12, "each card is drawn with its own: {}", page.host.made);
    assert!(most <= (16 << 20) + 3 * each, "{} MB of pictures", most >> 20);
    let made = page.host.made;
    for _ in 0..50 {
        page.cards(cards(239));
        page.frame();
    }
    assert_eq!(page.host.made, made, "the same again: none made");
    page.cards(Vec::new());
    (0..400).for_each(|_| page.frame());
    assert_eq!(page.host.bytes(), 0, "no element, no picture");
}
