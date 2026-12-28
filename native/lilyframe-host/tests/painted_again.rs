//! The pictures of a page drawn again as they were (`view_painted`): each frame's list is the one a host that never says
//! a picture stays gets, whatever moved, scrolled or changed between two frames; and what does not change is not looked
//! up again.

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};
use lilyframe_host::{Pointer, PointerKind};

struct Pictures {
    images: ImageStore,
    /// Whether it says which pictures stay (the engine's host does).
    tells: bool,
    uploads: u32,
    asked: usize,
    keys: Vec<String>,
}

impl Textures for Pictures {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        self.uploads += 1;
        self.uploads
    }
}

impl Host for Pictures {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
    }
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        self.asked += 1;
        self.keys.push(key.to_owned());
        let uploads = &mut self.uploads;
        self.images.image(key, rounded, shown, &mut |_, _, _, _| {
            *uploads += 1;
            *uploads
        })
    }
    fn round_clips(&self) -> bool {
        true
    }
    fn image_stays(&self) -> Option<u64> {
        self.images.stays().filter(|_| self.tells)
    }
    fn image_again(&mut self, texture: u32, stays: u64) -> bool {
        self.images.again(texture, stays)
    }
    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }
    fn image_size_in(&self, address: &str, width: f32, height: f32) -> Option<(f32, f32)> {
        self.images.size_in(address, width, height)
    }
    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }
    fn svg_overflow(&self, address: &str, width: f32, height: f32) -> Option<[f64; 4]> {
        self.images.svg_overflow(address, width, height)
    }
    fn svg_motion_time(&mut self, time: f64) {
        self.images.set_motion_time(time);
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

const PAGE: &str = r##"<!doctype html><html><head><style>
body { margin: 0; background: linear-gradient(#fff, #eef) } .row { display: flex; gap: 7px; padding: 5px 3.5px }
.row:hover { padding-left: 11px } .row:hover .icon { color: #c00 }
.tile { width: 90px; height: 33px; background: linear-gradient(90deg, #123, #456), #789; border-radius: 6px }
.dots { width: 60px; height: 30px; background: url("dot.svg") 3px 4px / 10px 10px }
.half { width: 45.5px; height: 20.5px; background: url("dot.svg") center / contain no-repeat, radial-gradient(#fff, #000); padding: 2.5px; border: 1px solid }
.big { transform: scale(1.5); transform-origin: 0 0 } .turned { transform: rotate(9deg) }
.box { height: 120px; overflow: auto } .moving circle { animation: grow 1s infinite } @keyframes grow { to { r: 9px } }
.mask { width: 20px; height: 20px; background: #090; -webkit-mask: url("dot.svg") center / contain no-repeat }
.masks { width: 30px; height: 20.5px; padding: 3px; background: #909; mask: linear-gradient(90deg, #0000, #000) content-box intersect, url("dot.svg") 1px 0 / 7px 7px }
.row:hover .masks { mask-size: 60% 100%, 9px 9px }
img { border-radius: 5px }
</style></head><body>ROWS<div class=box>ROWS</div>ROWS</body></html>"##;

const ROW: &str = r##"<div class=row>
<svg class=icon width=16 height=16 viewBox="0 0 16 16"><path fill="currentColor" d="M1 1h14v9H1z"/></svg>
<svg class="icon big" width=12.5 height=12.5 viewBox="0 0 16 16"><circle cx=8 cy=8 r=7 fill="currentColor"/></svg>
<svg class=turned width=20 height=20 viewBox="0 0 16 16"><path fill="#00f" d="M1 1h14v9H1z"/></svg>
<svg class=over width=9 height=9 style="overflow: visible"><circle cx=8 cy=8 r=12 fill="#0a0"/></svg>
MOVING<img src=dot.svg width=24 height=24><img src=dot.svg width=30 height=20 style="object-fit: cover">
<img class=turned src=dot.svg width=30 height=20 style="object-fit: cover"><div class="tile turned"></div><div class=tile></div><div class=dots></div><div class=half></div><div class=mask></div><div class="mask turned"></div><div class=masks></div></div>"##;

fn opened(name: &str, tells: bool, moving: bool) -> (std::path::PathBuf, View, Pictures) {
    let row = ROW.replace("MOVING", if moving { "<svg class=moving width=20 height=20><circle cx=10 cy=10 r=3 /></svg>" } else { "" });
    opened_page(name, tells, &PAGE.replace("ROWS", &row.repeat(9)))
}

fn opened_page(name: &str, tells: bool, page: &str) -> (std::path::PathBuf, View, Pictures) {
    let base = std::env::temp_dir().join(format!("lilyframe-painted-{name}-{tells}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    // (As the system names it: without the `\\?\` Windows puts before.)
    let base = std::path::PathBuf::from(base.canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\"));
    std::fs::write(base.join("dot.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><circle cx="5" cy="5" r="4" fill="#f80"/></svg>"##).unwrap();
    std::fs::write(base.join("index.html"), page).unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let mut images = ImageStore::new(opened.images);
    images.set_site(opened.site.clone());
    images.set_root(Some(&base.to_string_lossy()));
    let mut view = opened.view;
    view.motion_virtual_clock = true;
    (base, view, Pictures { images, tells, uploads: 0, asked: 0, keys: Vec::new() })
}

fn drawn(view: &mut View, host: &mut Pictures, scale: f32) -> String {
    let mut list = DrawList::new();
    host.images.begin_frame();
    view.frame(host, &mut list, Rect::new(3.0, 5.0, 800.0, 600.0), scale).expect("a frame");
    // (The bars fade by the clock: the pictures alone.)
    // (To a thousandth of a pixel: what a sum of floats loses.)
    let place = |r: &Rect| format!("{:.3} {:.3} {:.3} {:.3}", r.x + 0.0, r.y + 0.0, r.w, r.h).replace("-0.000", "0.000");
    let pictures: Vec<String> = list
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Image)
        .map(|i| format!("{} {:x} at {} of {} clip {} matrix {}", i.texture, i.rgba, place(&i.rect), place(&i.uv), i.clip, i.matrix))
        .collect();
    let clips: Vec<String> = list.clips.iter().map(place).collect();
    format!("{}\n{}\n{:?}", pictures.join("\n"), clips.join("\n"), list.matrices)
}

/// The first line two lists differ at.
fn difference(a: &str, b: &str) -> String {
    a.lines().zip(b.lines()).enumerate().find(|(_, (x, y))| x != y).map_or_else(|| "their lengths".into(), |(i, (x, y))| {
        format!("line {i}: {x} / {y}")
    })
}

#[test]
fn a_page_drawn_again_is_drawn_the_same() {
    for (scale, moving) in [(1.0, false), (2.0, true), (1.5, false)] {
        let (base, mut kept, mut host) = opened(&format!("same-{scale}"), true, moving);
        let (other, mut anew, mut plain) = opened(&format!("same-{scale}"), false, moving);
        let at = |kind, x, y, notches| Pointer { kind, x, y, button: 0, notches, shift: false };
        // (The page's scroll set, not wheeled: that one runs on the clock.)
        enum Step {
            Rest,
            Pointer(Pointer),
            Scroll(f32),
        }
        let mut steps = vec![Step::Rest, Step::Rest, Step::Rest];
        // The box in the page scrolled under the pointer, then the page, by whole pixels and by parts of one.
        steps.extend((0..5).map(|i| Step::Pointer(at(PointerKind::Scroll, 60.0, 440.0, if i == 3 { 0.4 } else { -0.37 }))));
        for i in 0..40u8 {
            let y = 8.0 + f32::from(i) * 13.0;
            steps.push(Step::Pointer(at(PointerKind::Move, 40.0 + f32::from(i), y, 0.0)));
            steps.push(Step::Rest);
            steps.push(Step::Scroll(if i % 3 == 0 { y - 8.0 } else { y * 0.77 }));
        }
        for (i, step) in steps.into_iter().enumerate() {
            match step {
                Step::Rest => {}
                Step::Pointer(p) => {
                    kept.pointer(&mut host, p);
                    anew.pointer(&mut plain, p);
                }
                Step::Scroll(y) => {
                    kept.set_scroll_y(y);
                    anew.set_scroll_y(y);
                }
            }
            let (a, b) = (drawn(&mut kept, &mut host, scale), drawn(&mut anew, &mut plain, scale));
            assert!(a == b, "scale {scale}, step {i}: {}", difference(&a, &b));
        }
        assert!(host.asked * 3 < plain.asked, "scale {scale}: {} pictures asked for, {} without", host.asked, plain.asked);
        let _ = (std::fs::remove_dir_all(base), std::fs::remove_dir_all(other));
    }
}

#[test]
fn a_page_at_rest_asks_for_none_of_its_boxes_pictures() {
    let (base, mut view, mut host) = opened("rest", true, false);
    for _ in 0..3 {
        drawn(&mut view, &mut host, 2.0);
    }
    assert!(host.keys.iter().any(|k| k.contains("dot.svg") || k.contains("%23f80")), "the site's own svg is drawn: {:#?}", host.keys);
    let asked = host.asked;
    host.keys.clear();
    drawn(&mut view, &mut host, 2.0);
    // (The canvas's background, the window's, is drawn anew.)
    assert!(host.asked - asked <= 1, "asked for by a frame where nothing changed: {:#?}", host.keys);
    // A texture let go is made again.
    let gone = host.images.take_textures();
    assert!(!gone.is_empty());
    let uploads = host.uploads;
    let first = drawn(&mut view, &mut host, 2.0);
    assert!(host.uploads > uploads, "its pictures uploaded again");
    assert_eq!(first, drawn(&mut view, &mut host, 2.0));
    let _ = std::fs::remove_dir_all(base);
}

/// A box is cut where it is drawn, by all of its shape: one a transform moved or scaled was cut where its layout put it (it
/// showed in part, or not at all), and what overflows it in a shape that goes past it was left out (Edge 159; the windows
/// of LilyFrame's own site).
#[test]
fn a_clip_is_where_its_box_is_drawn_and_as_large_as_its_shape() {
    let page = r#"<!doctype html><style>body { margin: 0 } div { position: absolute; left: 0; top: 0; width: 100px; height: 90px; background: #e33; transform-origin: 0 0 }</style>
        <div style="transform: translate(200px, 20px) scale(.5); clip-path: inset(-60px -40px 10px round 8px)"></div>
        <div style="transform: translate(300px, 100px); clip-path: circle(80px at 50px 40px)"></div>
        <div style="left: 10px; clip-path: polygon(-20px 0, 130px 0, 50px 200px)"></div>"#;
    let (base, mut view, mut host) = opened_page("clips", true, page);
    let mut list = DrawList::new();
    host.images.begin_frame();
    view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    // (What begins each mask layer: its shape, white.)
    let shapes: Vec<[f32; 4]> = (1..list.items.len())
        .filter(|&i| list.items[i - 1].kind == ItemKind::LayerBegin && list.items[i].rgba == 0xFFFF_FFFF)
        .map(|i| list.items[i].rect)
        .map(|r| [r.x, r.y, r.w, r.h])
        .collect();
    assert_eq!(shapes, [[180.0, -10.0, 90.0, 70.0], [270.0, 60.0, 160.0, 160.0], [-10.0, 0.0, 150.0, 200.0]]);
    let _ = std::fs::remove_dir_all(base);
}

/// What few nodes have is kept apart from the node (`Rare`), in a box made at the first write: a frame writes nothing to the
/// nodes that have none of it. (Clearing a flag on all of them made each one's, on every page.)
#[test]
fn a_frame_gives_a_plain_node_no_box_of_rare_members() {
    let (base, mut view, mut host) = opened_page("plain", true, "<!doctype html><body><div><p>a</p><p>b</p></div><p>c</p></body>");
    let apart = |view: &View| view.page.nodes.iter().filter(|n| n.rare.is_apart()).count();
    let before = apart(&view);
    for _ in 0..3 {
        drawn(&mut view, &mut host, 1.0);
    }
    assert_eq!(apart(&view), before, "of {} nodes", view.page.nodes.len());
    let _ = std::fs::remove_dir_all(base);
}

/// `background-clip: text` on a picture, which has no text: nothing of its background is seen, and it is drawn whole, not
/// through the mask its text would be (Chromium 152; the icons of dreamnetwork.cloud, an svg's with a gradient behind it).
#[test]
fn a_background_cut_to_text_leaves_a_picture_whole() {
    let picture = r##"width=40 height=40 viewBox="0 0 16 16"><path fill="#00f" d="M1 1h14v9H1z"/></svg>"##;
    let page = |look: &str| format!("<!doctype html><style>body {{ margin: 0 }} svg {{ display: block; {look} }}</style><body><svg {picture}</body>");
    let clipped = "background: linear-gradient(red, #00f) #0f0; -webkit-background-clip: text; background-clip: text; border-radius: 4px";
    let mut seen = Vec::new();
    for (name, look) in [("bare", "border-radius: 4px"), ("clipped", clipped)] {
        let (base, mut view, mut host) = opened_page(name, true, &page(look));
        let mut list = DrawList::new();
        view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
        // (Its colour and gradient would be one more of each.)
        let of = |kind| list.items.iter().filter(|i| i.kind == kind).map(|i| (i.rect.x, i.rect.y, i.rect.w, i.rect.h)).collect::<Vec<_>>();
        seen.push((of(ItemKind::Image), of(ItemKind::Rect), of(ItemKind::LayerMask).len()));
        let _ = std::fs::remove_dir_all(base);
    }
    assert_eq!(seen[0].0.len(), 1, "{seen:?}");
    assert_eq!(seen[1], seen[0]);
}

/// A picture that is not its box (`object-fit`) is cut by the box's round corners, not by corners of its own, and turned it
/// shows nothing past its box (react.dev's photographs were square). A gradient turned is one picture, as is a background
/// of many tiles: the page showed between its parts (Edge 159, 2026-12-23).
#[test]
fn a_picture_that_is_not_its_box_is_cut_as_the_box() {
    let page = r##"<!doctype html><style>body { margin: 0 } div, img { display: block; width: 90px; height: 60px; border-radius: 12px }
.turned { transform: rotate(9deg) }</style><body><img src=dot.svg><img src=dot.svg style="object-fit: cover"><img class=turned src=dot.svg style="object-fit: cover">
<div class=turned style="background: linear-gradient(90deg, #123, #456)"></div>
<div class=turned style="background: url(dot.svg) 0 0 / 30px 30px"></div></body>"##;
    let (base, mut view, mut host) = opened_page("cut", true, page);
    let mut list = DrawList::new();
    host.images.begin_frame();
    view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    let pictures: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::Image).collect();
    assert_eq!(pictures.len(), 5, "one each");
    let round = |i: usize| list.clip_rounds[pictures[i].clip as usize];
    assert!(!round(0).is_round(), "a picture that is its box has its own corners");
    // Covered: a square of 90 px in a box of 90 by 60, which cuts it.
    assert_eq!(pictures[1].rect, Rect::new(0.0, 45.0, 90.0, 90.0));
    assert_eq!((round(1).rect, round(1).radii), (Rect::new(0.0, 60.0, 90.0, 60.0), [12.0; 4]));
    // Turned: what is in the box alone, the middle of its texture.
    assert_eq!(pictures[2].rect, Rect::new(0.0, 120.0, 90.0, 60.0));
    let uv = pictures[2].uv;
    assert!((uv.y - 1.0 / 6.0).abs() < 1e-4 && (uv.h - 2.0 / 3.0).abs() < 1e-4 && (uv.x, uv.w) == (0.0, 1.0), "{uv:?}");
    assert_eq!(pictures[3].rect, Rect::new(0.0, 180.0, 90.0, 60.0));
    assert_eq!(pictures[4].rect, Rect::new(0.0, 240.0, 90.0, 60.0));
    let _ = std::fs::remove_dir_all(base);
}
