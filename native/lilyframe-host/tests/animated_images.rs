//! Animated GIFs and WebPs play as Chromium plays them: every frame decoded and composed (decode.rs), the store's
//! texture of an image replaced when its frame changes (images.rs), and the view drawn again when the next frame is due,
//! not at every frame between nor once the image rests. Needs Windows' codecs and fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

/// An 8 by 8 animated WebP (make-animated-webp.py): a red 2 px square at (0,0), (2,2), (4,4) for 50, 5 (Blink's 100)
/// and 120 ms, then all blue at half alpha for 70 ms; played three times.
const WEBP: &[u8] = include_bytes!("images/animated-lossless.webp");

fn windows() -> bool {
    cfg!(windows) && std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists()
}

fn folder(name: &str, files: &[(&str, &[u8])]) -> std::path::PathBuf {
    let base = std::env::temp_dir().join(format!("lilyframe-animated-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    for (file, bytes) in files {
        std::fs::write(base.join(file), bytes).unwrap();
    }
    base
}

/// Which frame of `WEBP` a picture is: where its red square is (0, 1, 2), 3 for the blue one.
fn which(rgba: &[u8]) -> usize {
    let red = |x: usize, y: usize| rgba[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4] == [255, 0, 0, 255];
    if rgba[2] == 255 && rgba[3] == 128 {
        3
    } else {
        (0..3).find(|&i| red(2 * i, 2 * i)).expect("one of the frames")
    }
}

#[test]
fn the_stores_texture_follows_the_frames_and_rests_after_the_last_play() {
    if !windows() {
        return;
    }
    let base = folder("store", &[("a.webp", WEBP)]);
    let address = base.join("a.webp").to_string_lossy().into_owned();
    let mut store = ImageStore::new(Default::default());
    store.set_site(Some(base.to_string_lossy().into_owned()));
    let uploads: std::cell::RefCell<Vec<usize>> = Default::default();
    let draw = |store: &mut ImageStore, at: f64| {
        store.begin_frame();
        store.set_motion_time(at);
        store.image(&address, None, (8.0, 8.0), &mut |_, w, h, rgba| {
            assert_eq!((w, h), (8, 8));
            uploads.borrow_mut().push(which(rgba));
            uploads.borrow().len() as u32
        })
    };
    // Decoded by a worker, then shown from its first frame (its animation starts when it is first shown: at 0).
    let started = std::time::Instant::now();
    let first = loop {
        if let Some(t) = draw(&mut store, 0.0) {
            break t;
        }
        assert!(started.elapsed().as_secs() < 30, "decoded");
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    assert_eq!(store.next_change(), Some(50.0), "the first frame shows 50 ms");
    assert_eq!(store.animation_pixels, 4 * 64, "its four frames kept");
    // The same moment: the same texture, nothing uploaded.
    assert_eq!(draw(&mut store, 20.0), Some(first));
    // The second frame (5 ms in the file, 100 as Blink keeps it): a new texture, the first given back.
    let second = draw(&mut store, 60.0).unwrap();
    assert_ne!(second.texture, first.texture);
    assert_eq!(store.take_dropped(), [first.texture]);
    assert_eq!(store.next_change(), Some(150.0));
    assert_eq!(draw(&mut store, 151.0).map(|t| t.texture), Some(3));
    assert_eq!(draw(&mut store, 300.0).map(|t| t.texture), Some(4));
    // The second play (each 340 ms).
    assert_eq!(draw(&mut store, 345.0).map(|t| t.texture), Some(5));
    assert_eq!(*uploads.borrow(), [0, 1, 2, 3, 0]);
    // After three plays: the last frame kept, no next frame (the window rests).
    draw(&mut store, 5000.0).unwrap();
    assert_eq!(uploads.borrow().last(), Some(&3));
    assert_eq!(store.next_change(), None);
    let count = uploads.borrow().len();
    draw(&mut store, 6000.0).unwrap();
    assert_eq!(uploads.borrow().len(), count, "nothing uploaded once it rests");
    // A frame that draws no animated image asks for no next frame.
    store.begin_frame();
    assert_eq!(store.next_change(), None);
    let _ = std::fs::remove_dir_all(&base);
}

/// A host whose images come from a store: each upload's frame of `WEBP` kept (a still image's as usize::MAX).
struct Frames {
    images: ImageStore,
    uploads: Vec<usize>,
}

impl Textures for Frames {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        900_000
    }
}

impl Host for Frames {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 100_000, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let uploads = &mut self.uploads;
        self.images.image(key, rounded, shown, &mut |_, w, _, rgba| {
            uploads.push(if w == 8 { which(rgba) } else { usize::MAX });
            uploads.len() as u32
        })
    }
    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }
    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }
    fn has_image(&self, key: &str) -> bool {
        self.images.has(key)
    }
    fn is_svg(&self, address: &str) -> bool {
        self.images.is_svg(address)
    }
    fn svg_motion_time(&mut self, time: f64) {
        self.images.set_motion_time(time);
    }
    fn images_next_change(&self) -> Option<f64> {
        self.images.next_change()
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

fn page(name: &str, file: &str, bytes: &[u8]) -> (std::path::PathBuf, View, Frames) {
    let body = format!("<img src='{file}' width='8' height='8'>");
    let base = folder(name, &[(file, bytes)]);
    std::fs::write(base.join("index.html"), format!("<!doctype html><html><body style='margin:0'>{body}</body></html>")).unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 200.0, 100.0, None).unwrap();
    let mut images = ImageStore::new(opened.images);
    images.set_site(opened.site.clone());
    (base, opened.view, Frames { images, uploads: Vec::new() })
}

/// A frame of the host's (as FrogLight makes one).
fn frame(view: &mut View, host: &mut Frames) {
    let mut list = DrawList::new();
    host.images.begin_frame();
    view.frame(host, &mut list, Rect::new(0.0, 0.0, 200.0, 100.0), 1.0).expect("a frame");
}

#[test]
fn an_animated_img_wakes_the_view_when_its_next_frame_is_due_and_a_still_one_does_not() {
    if !windows() {
        return;
    }
    let (base, mut view, mut host) = page("view", "a.webp", WEBP);
    let started = std::time::Instant::now();
    while host.uploads.is_empty() {
        frame(&mut view, &mut host);
        assert!(started.elapsed().as_secs() < 30, "decoded");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(host.uploads, [0]);
    // Woken for its next frame, no later than its first frame's 50 ms.
    let wake = view.wake_at().expect("a wake for the next frame");
    assert!(wake <= std::time::Instant::now() + std::time::Duration::from_millis(60), "{:?}", wake.saturating_duration_since(std::time::Instant::now()));
    // Frames as the host makes them when woken: each frame of the image shown in turn.
    let started = std::time::Instant::now();
    while host.uploads.len() < 4 && started.elapsed().as_secs() < 10 {
        let wake = view.wake_at().expect("still animating");
        std::thread::sleep(wake.saturating_duration_since(std::time::Instant::now()));
        frame(&mut view, &mut host);
    }
    assert_eq!(&host.uploads[..4], [0, 1, 2, 3], "every frame shown once, in order");
    let _ = std::fs::remove_dir_all(&base);

    // A still image: no wake once it is drawn.
    let png = {
        let gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\xff\xff\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b";
        gif.to_vec()
    };
    let (base, mut view, mut host) = page("still", "s.gif", &png);
    let started = std::time::Instant::now();
    while host.uploads.is_empty() {
        frame(&mut view, &mut host);
        assert!(started.elapsed().as_secs() < 30, "decoded");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    for _ in 0..3 {
        frame(&mut view, &mut host);
    }
    assert_eq!(host.images.next_change(), None);
    assert!(view.wake_at().is_none_or(|w| w > std::time::Instant::now() + std::time::Duration::from_millis(200)), "a still image asks for no frame");
    assert_eq!(host.uploads.len(), 1);
    let _ = std::fs::remove_dir_all(&base);
}
