//! A canvas's texture is its own. A page and its iframes' pages are drawn by views of their own through one host (the
//! window's FrogLight), whose textures go by key, and each document numbers its elements from its own start: a page's
//! canvas and its frame's often have the same element id. Before, a canvas's texture was keyed by that id alone
//! (`canvas:{id}`): the view that drew last took the key, and the other view's canvas showed its pixels until it drew
//! again. Claude's sign-in challenge (canvases in frames) showed its pictures, then lost them as soon as the window was
//! touched. A canvas let go (its view gone: a frame navigated or removed) gives its texture back at the next frame.

use std::collections::HashMap;
use std::path::PathBuf;

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, SharedTexture, View, ViewOptions};

/// A host as FrogLight's: textures kept by key, made again by `replace_texture`, given back by `forget_texture`; each
/// texture's pixels kept.
#[derive(Default)]
struct KeyedHost {
    by_key: HashMap<String, u32>,
    pixels: HashMap<u32, Vec<u8>>,
    next: u32,
    /// What `shared_texture` was asked: the handle, what to wait for, and whether it was drawn into since.
    shared: Vec<(u64, (u64, u64), bool)>,
}

impl KeyedHost {
    fn upload(&mut self, key: &str, rgba: Vec<u8>) -> u32 {
        self.next += 1;
        self.pixels.insert(self.next, rgba);
        self.by_key.insert(key.to_owned(), self.next);
        self.next
    }
    fn canvas_textures(&self) -> usize {
        self.by_key.keys().filter(|k| k.starts_with("canvas:")).count()
    }
}

impl Textures for KeyedHost {
    fn texture(&mut self, key: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&t) = self.by_key.get(key) {
            return t;
        }
        let rgba = make();
        self.upload(key, rgba)
    }
    fn replace_texture(&mut self, key: &str, _: u32, _: u32, rgba: &[u8]) -> u32 {
        self.forget_texture(key);
        self.upload(key, rgba.to_vec())
    }
    fn forget_texture(&mut self, key: &str) {
        if let Some(old) = self.by_key.remove(key) {
            self.pixels.remove(&old);
        }
    }
}

impl Host for KeyedHost {
    fn shared_texture(&mut self, _: &str, _: u32, _: u32, texture: &SharedTexture, changed: bool) -> u32 {
        self.shared.push((texture.handle, texture.ready, changed));
        1000 + texture.handle as u32
    }
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
        None
    }
    fn image_size(&self, _: &str) -> Option<(u32, u32)> {
        None
    }
    fn has_image(&self, _: &str) -> bool {
        false
    }
    fn is_svg(&self, _: &str) -> bool {
        false
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

struct Site(PathBuf);

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The pixels of the canvas a frame of `view` drew (its one image), as the host has them.
fn canvas_drawn(view: &mut View, host: &mut KeyedHost) -> Vec<u8> {
    let mut list = DrawList::new();
    view.frame(host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    let images: Vec<u32> = list.items.iter().filter(|i| i.kind == ItemKind::Image).map(|i| i.texture).collect();
    assert_eq!(images.len(), 1, "one canvas drawn");
    host.pixels.get(&images[0]).cloned().expect("a texture the host has")
}

/// Two documents (a page and its frame's page), each with a canvas of element id 20, drawn through one host: each shows
/// its own pixels whichever drew last, drawn into again too; a view let go gives its canvas's texture back.
#[test]
fn a_canvas_shows_its_own_pixels_beside_another_documents_canvas_of_the_same_id() {
    let base = std::env::temp_dir().join(format!("lilyframe-host-canvas-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let _site = Site(base.clone());
    std::fs::write(
        base.join("index.html"),
        r#"<!doctype html><html><body style="margin:0"><canvas id="c" width="2" height="1" style="display:block;width:40px;height:20px"></canvas></body></html>"#,
    )
    .unwrap();
    let open = || lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let node = |v: &View| v.page.nodes.iter().position(|n| n.name.as_deref() == Some("c")).expect("the canvas's node");
    let (mut page, mut frame) = (open(), open());
    let (red, blue, green) = ([255u8, 0, 0, 255].repeat(2), [0u8, 0, 255, 255].repeat(2), [0u8, 255, 0, 255].repeat(2));
    let (in_page, in_frame) = (node(&page.view), node(&frame.view));
    page.view.set_canvas(20, Some(in_page), 2, 1, red.clone());
    frame.view.set_canvas(20, Some(in_frame), 2, 1, blue.clone());

    let mut host = KeyedHost::default();
    assert_eq!(canvas_drawn(&mut page.view, &mut host), red);
    assert_eq!(canvas_drawn(&mut frame.view, &mut host), blue);
    assert_eq!(canvas_drawn(&mut page.view, &mut host), red, "the page's canvas, after the frame's drew: its own pixels");
    frame.view.set_canvas(20, Some(in_frame), 2, 1, green.clone());
    assert_eq!(canvas_drawn(&mut frame.view, &mut host), green);
    assert_eq!(canvas_drawn(&mut page.view, &mut host), red, "the page's canvas, after the frame's was drawn into again");
    assert_eq!(host.canvas_textures(), 2);

    drop(frame);
    assert_eq!(canvas_drawn(&mut page.view, &mut host), red);
    assert_eq!(host.canvas_textures(), 1, "the frame's canvas texture given back once its view went");

    // A page that draws on a new canvas each time and takes the last one out: one texture, not one for each.
    for id in 30..60 {
        page.view.forget_canvas(if id == 30 { 20 } else { id - 1 });
        page.view.set_canvas(id, Some(in_page), 2, 1, green.clone());
        assert_eq!(canvas_drawn(&mut page.view, &mut host), green);
    }
    page.view.forget_canvas(7);
    assert_eq!((host.canvas_textures(), page.view.canvases.len()), (1, 1), "the canvases taken out kept nothing");
}

/// A canvas whose picture is on the graphics card: the host is asked for its texture at each frame, told once of each
/// picture drawn in it, and what keeps it alive goes with the picture; pixels take its place, and it theirs.
#[test]
fn a_canvas_shows_the_texture_it_was_given() {
    let base = std::env::temp_dir().join(format!("lilyframe-host-canvas-shared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let _site = Site(base.clone());
    std::fs::write(
        base.join("index.html"),
        r#"<!doctype html><html><body style="margin:0"><canvas id="c" width="2" height="1" style="display:block;width:40px;height:20px"></canvas></body></html>"#,
    )
    .unwrap();
    let mut page = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let node = page.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("c")).expect("the canvas's node");
    let memory = std::sync::Arc::new(());
    let given = |handle: u64, value: u64| SharedTexture { handle, name: handle, ready: (9, value), kept: Some(memory.clone()) };
    let mut host = KeyedHost::default();
    let drawn = |view: &mut View, host: &mut KeyedHost| {
        let mut list = DrawList::new();
        view.frame(host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
        list.items.iter().filter(|i| i.kind == ItemKind::Image).map(|i| i.texture).collect::<Vec<u32>>()
    };
    page.view.set_canvas_texture(20, Some(node), 2, 1, given(5, 1));
    assert_eq!(drawn(&mut page.view, &mut host), [1005]);
    page.view.set_canvas_texture(20, Some(node), 2, 1, given(6, 2));
    assert_eq!(drawn(&mut page.view, &mut host), [1006]);
    page.view.set_canvas_texture(20, Some(node), 2, 1, given(6, 3));
    assert_eq!(drawn(&mut page.view, &mut host), [1006]);
    assert_eq!(host.shared.iter().filter(|s| s.2).collect::<Vec<_>>(), [&(5, (9, 1), true), &(6, (9, 2), true), &(6, (9, 3), true)]);
    assert_eq!(std::sync::Arc::strong_count(&memory), 2, "the last picture alone is kept");
    let green = [0u8, 255, 0, 255].repeat(2);
    page.view.set_canvas(20, Some(node), 2, 1, green.clone());
    assert_eq!(canvas_drawn(&mut page.view, &mut host), green);
    assert_eq!(std::sync::Arc::strong_count(&memory), 1);
}
