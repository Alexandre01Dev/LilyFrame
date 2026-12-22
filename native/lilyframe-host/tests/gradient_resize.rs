//! A window resized live (scalpel v3's, its border dragged: a new size at every frame) and the large gradients of boxes
//! that follow its size. Each size was a raster of the box made by a worker and uploaded: 506 sizes of scalpel's window
//! made 1,534 gradient rasters (1.6 GB uploaded, a core busy throughout, the driver's memory churning), and a frame
//! whose size's raster was not made yet drew the gradient only if it had one a pixel away: the box blinked empty. Now
//! a size is made once it has stood still (`images::SETTLE`), the size drawn last is drawn stretched meanwhile, and the
//! sizes left behind are given back.

use std::time::{Duration, Instant};

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

/// A host whose images come from a store: each upload's key and size kept (texture n is uploads[n - 1]), and the
/// textures given back.
struct Recorder {
    images: ImageStore,
    uploads: Vec<(String, u32, u32)>,
    forgotten: Vec<u32>,
}

impl Textures for Recorder {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        900_000
    }
}

impl Host for Recorder {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 100_000, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let uploads = &mut self.uploads;
        self.images.image(key, rounded, shown, &mut |k, w, h, rgba| {
            assert_eq!(rgba.len(), w as usize * h as usize * 4);
            uploads.push((k.to_owned(), w, h));
            uploads.len() as u32
        })
    }
    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }
    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }
    fn forget_image(&mut self, key: &str) {
        let gone = self.images.forget(key);
        self.forgotten.extend(gone);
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

/// The gradients made at the size they are drawn at (a large one's first frames show it from a small raster, made at once:
/// `...|256x192|560x420`).
fn gradient_uploads(host: &Recorder) -> usize {
    let whole = |key: &str| {
        let mut sizes = key.split('|').skip(1);
        sizes.next().is_some_and(|made| sizes.next() == Some(made))
    };
    host.uploads.iter().filter(|(k, _, _)| k.starts_with("lily-gradient:") && whole(k)).count()
}

/// The gradients' image items in a frame: which (the panel's 135deg one, the bar's 100deg one), their texture, their size.
fn gradients_drawn(host: &Recorder, list: &DrawList) -> Vec<(&'static str, u32, [f32; 2])> {
    let mut drawn: Vec<_> = list
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Image && i.texture >= 1 && (i.texture as usize) <= host.uploads.len())
        .filter_map(|i| {
            let key = &host.uploads[i.texture as usize - 1].0;
            let which = if key.contains("135deg") { "panel" } else if key.contains("100deg") { "bar" } else { return None };
            Some((which, i.texture, [i.rect.w, i.rect.h]))
        })
        .collect();
    drawn.sort_by_key(|d| d.0);
    drawn
}

/// The sizes the bar (60% wide, 73 px) and the panel (70% by 70vh) are drawn at in a window of w by h.
fn boxes(w: f32, h: f32) -> [[f32; 2]; 2] {
    [[0.6 * w, 73.0], [0.7 * w, 0.7 * h]]
}

fn drawn_at(drawn: &[(&'static str, u32, [f32; 2])], w: f32, h: f32) -> bool {
    drawn.len() == 2
        && drawn[0].0 == "bar"
        && drawn[1].0 == "panel"
        && drawn.iter().zip(boxes(w, h)).all(|(d, b)| (d.2[0] - b[0]).abs() <= 1.0 && (d.2[1] - b[1]).abs() <= 1.0)
}

fn frame(view: &mut View, host: &mut Recorder, list: &mut DrawList, w: f32, h: f32) {
    list.clear();
    view.frame(host, list, Rect::new(0.0, 0.0, w, h), 1.0).expect("a frame");
}

/// Frames at one size until no raster is pending.
fn settle(view: &mut View, host: &mut Recorder, list: &mut DrawList, w: f32, h: f32) {
    let started = Instant::now();
    for n in 0.. {
        frame(view, host, list, w, h);
        if n >= 3 && host.images.pending_count() == 0 {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "the gradients are made once the window stands still");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Scalpel's two kinds of gradient boxes: a panel large enough for a worker (560 by 420 at first) and a bar made at once
/// (480 by 73 at first, 660 by 73 at the end: under the worker's 65,536 pixels throughout).
#[test]
fn a_window_resized_live_makes_its_gradients_once_it_stands_still_and_never_draws_them_empty() {
    let base = std::env::temp_dir().join(format!("lilyframe-gradient-resize-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(
        base.join("index.html"),
        "<!doctype html><html><body style='margin:0'>\
         <div style='width:60%;height:73px;background:linear-gradient(100deg, #3d63dd 0%, transparent 62%)'></div>\
         <div style='width:70%;height:70vh;background:linear-gradient(135deg, #1aa7ec, #0fc48a)'></div></body></html>",
    )
    .unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let mut images = ImageStore::new(opened.images);
    images.set_site(opened.site.clone());
    let mut view = opened.view;
    let mut host = Recorder { images, uploads: Vec::new(), forgotten: Vec::new() };
    let mut list = DrawList::new();

    settle(&mut view, &mut host, &mut list, 800.0, 600.0);
    assert_eq!(gradient_uploads(&host), 2, "{:?}", host.uploads);
    let first = gradients_drawn(&host, &list);
    assert!(drawn_at(&first, 800.0, 600.0), "{first:?}");
    let at_first = host.uploads.len();

    // The border dragged: a new size every 50 ms, as scalpel's window took them (a SetWindowPos, its frame drawn in
    // WM_SIZE, and a frame or two after it), each drawn by frames 10 ms apart: long enough for a worker to make it.
    let (mut w, mut h) = (800.0f32, 600.0f32);
    for i in 1..=30 {
        (w, h) = (800.0 + 10.0 * i as f32, 600.0 + 4.0 * i as f32);
        let size = Instant::now();
        while size.elapsed() < Duration::from_millis(50) {
            frame(&mut view, &mut host, &mut list, w, h);
            let drawn = gradients_drawn(&host, &list);
            assert!(drawn_at(&drawn, w, h), "size {i} ({w}x{h}): both drawn at their boxes' sizes, their last sizes stretched: {drawn:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert_eq!(host.uploads.len(), at_first, "no raster made while the size changes: {:?}", &host.uploads[at_first..]);

    // The window stands still: each one's size made, once, and the sizes before given back.
    settle(&mut view, &mut host, &mut list, w, h);
    assert_eq!(gradient_uploads(&host), 4, "{:?}", host.uploads);
    let drawn = gradients_drawn(&host, &list);
    assert!(drawn_at(&drawn, w, h), "{drawn:?}");
    for (d, b) in drawn.iter().zip(boxes(w, h)) {
        let (_, pw, ph) = &host.uploads[d.1 as usize - 1];
        assert!(d.1 as usize > at_first && ((*pw as f32) - b[0]).abs() <= 1.0 && ((*ph as f32) - b[1]).abs() <= 1.0, "{} made at {pw}x{ph} for {b:?}", d.0);
    }
    for t in first.iter().map(|f| f.1) {
        assert!(host.forgotten.contains(&t), "the first sizes given back: {:?} ({first:?})", host.forgotten);
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Two boxes with the same gradient at two sizes, both asked for at each frame: each is made (the wait for a size to
/// stand still is a size's, not the gradient's: one box's size never restarts the other's).
#[test]
fn two_sizes_of_one_gradient_asked_together_are_both_made() {
    let mut store = ImageStore::new(std::collections::HashMap::new());
    let mut made = Vec::new();
    let mut upload = |k: &str, _: u32, _: u32, _: &[u8]| {
        made.push(k.to_owned());
        made.len() as u32
    };
    let gradient = "lily-gradient:linear-gradient(135deg, #1aa7ecff, #0fc48aff)";
    let key = |w: u32, h: u32| format!("{gradient}|{w}x{h}|{w}x{h}");
    let started = Instant::now();
    // One size made first (nothing else of it to draw: made at once).
    while store.image(&key(400, 300), None, (400.0, 300.0), &mut upload).is_none() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2));
    }
    let (a, b) = (key(500, 300), key(300, 500));
    let (mut has_a, mut has_b) = (false, false);
    while !(has_a && has_b) {
        has_a |= store.image(&a, None, (500.0, 300.0), &mut upload).is_some();
        has_b |= store.image(&b, None, (300.0, 500.0), &mut upload).is_some();
        assert!(started.elapsed() < Duration::from_secs(20), "both sizes made (a: {has_a}, b: {has_b})");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(made.len(), 3, "{made:?}");
    assert_eq!(store.pending_count(), 0);
}

/// A conic gradient far taller than the window: made by bands of its rows, those the window shows, each at its place; the
/// bands left far behind given back, all of them kept drawn while the page scrolls.
#[test]
fn a_gradient_taller_than_the_window_is_made_where_it_shows() {
    let base = std::env::temp_dir().join(format!("lilyframe-gradient-bands-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(
        base.join("index.html"),
        "<!doctype html><html><body style='margin:0'><div style='height:300px'></div>\
         <div style='height:5000px;background:conic-gradient(from 90deg at -10% 100%, #2b303b 0deg, #2b303b 90deg, #16181d 1turn)'></div></body></html>",
    )
    .unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let mut images = ImageStore::new(opened.images);
    images.set_site(opened.site.clone());
    let mut view = opened.view;
    let mut host = Recorder { images, uploads: Vec::new(), forgotten: Vec::new() };
    let mut list = DrawList::new();
    // The bands drawn in a frame: the row each starts at and the place it is drawn at.
    let bands = |host: &Recorder, list: &DrawList| -> Vec<(f32, f32, f32)> {
        let images = list.items.iter().filter(|i| i.kind == ItemKind::Image && i.texture >= 1 && (i.texture as usize) <= host.uploads.len());
        images
            .filter_map(|i| {
                let (_, rows) = host.uploads[i.texture as usize - 1].0.rsplit_once("|r")?;
                Some((rows.split_once('+')?.0.parse().ok()?, i.rect.y, i.rect.h))
            })
            .collect()
    };

    settle(&mut view, &mut host, &mut list, 800.0, 600.0);
    // 300 px of it show: two bands of 256 rows.
    assert_eq!(bands(&host, &list), [(0.0, 300.0, 256.0), (256.0, 556.0, 256.0)], "{:?}", host.uploads);
    let made: usize = host.uploads.iter().map(|(_, w, h)| (w * h) as usize).sum();
    assert!(made < 800 * 600, "{made} pixels of 4,000,000: {:?}", host.uploads);

    for top in (0..=3000).step_by(60) {
        view.set_scroll_y(top as f32);
        frame(&mut view, &mut host, &mut list, 800.0, 600.0);
        // Whatever is made, the box is covered from its top edge on screen to the window's end: by bands or by the small one.
        let mut to = (300.0 - top as f32).max(0.0);
        let mut drawn: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::Image && i.rect.w == 800.0).map(|i| (i.rect.y, i.rect.y + i.rect.h)).collect();
        drawn.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (from, until) in drawn {
            assert!(from <= to, "scrolled by {top}: nothing from {to} to {from}");
            to = to.max(until);
        }
        assert!(to >= 600.0, "scrolled by {top}: covered to {to}");
    }
    settle(&mut view, &mut host, &mut list, 800.0, 600.0);
    let now = bands(&host, &list);
    assert!(now.iter().all(|&(row, y, _)| (row + 300.0 - 3000.0 - y).abs() < 0.01), "each at its place: {now:?}");
    assert!(now.len() <= 4 && now[0].0 <= 2700.0, "{now:?}");
    let first = host.uploads.iter().position(|(k, _, _)| k.ends_with("|r0+256")).unwrap() as u32 + 1;
    assert!(host.forgotten.contains(&first), "the first band given back: {:?}", host.forgotten);
    let _ = std::fs::remove_dir_all(&base);
}
