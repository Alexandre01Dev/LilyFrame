//! The shadows' textures between a page and its iframes (shadow-cache-evict's short check, 2026-11-25): E1, a texture
//! shared by name was given back by one view's cache while the other went on drawing it (a use after free: a page
//! drawing 12 items a frame, from frame 606, with a texture its iframe had returned); M2, a view that went left its
//! textures with the host. Through the real compiler, core and view, with a host that keeps its textures by name, never
//! gives an id twice and knows which live. Needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};
use std::collections::HashMap;

#[derive(Default)]
struct Tracking {
    by_name: HashMap<String, u32>,
    made: u32,
    forgotten: Vec<String>,
}

impl Tracking {
    fn shadow(texture: u32) -> bool {
        texture >= 1000
    }
    fn alive(&self, texture: u32) -> bool {
        self.by_name.values().any(|&t| t == texture)
    }
    /// The shadow textures a list draws, and those among them the host no longer has.
    fn drawn(&self, list: &DrawList) -> (Vec<u32>, usize) {
        let mut textures: Vec<u32> = list.items.iter().filter(|i| i.kind == ItemKind::Image && Self::shadow(i.texture)).map(|i| i.texture).collect();
        let dead = textures.iter().filter(|&&t| !self.alive(t)).count();
        textures.sort();
        textures.dedup();
        (textures, dead)
    }
}

impl Textures for Tracking {
    fn texture(&mut self, key: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&t) = self.by_name.get(key) {
            return t;
        }
        make();
        self.made += 1;
        self.by_name.insert(key.to_string(), 1000 + self.made);
        1000 + self.made
    }
    fn forget_texture(&mut self, key: &str) {
        self.by_name.remove(key);
        self.forgotten.push(key.to_string());
    }
}

impl Host for Tracking {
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

fn open(page: &str, name: &str) -> Option<View> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-shadow-cache-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
    // Its frames' pages are found where FrogLight finds them (a srcdoc needs none, but a site).
    let root = dir.to_string_lossy().into_owned();
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: root.clone(), directory: root });
    Some(view)
}

/// E1 as the short check measured it: the page and its iframe draw the same shadow (`0 0 20px`); at frame 6 the window
/// widens and a media query of the iframe changes its shadow. Over 700 frames no item is drawn with a texture the host
/// no longer has; the iframe's first texture is given back once idle, the page's is still there and drawn.
#[test]
fn a_page_never_draws_a_shadow_texture_its_iframe_gave_back() {
    let frame = "<style>div { width: 100px; height: 60px; margin: 40px; box-shadow: 0 0 20px black } @media (min-width: 500px) { div { box-shadow: 0 0 30px black } }</style><div></div>";
    let page = format!(
        r#"<!doctype html><html><body style="margin: 0"><div style="width: 100px; height: 60px; margin: 40px; box-shadow: 0 0 20px black"></div>
<iframe style="display: block; width: 50%; height: 200px; border: 0" srcdoc="{frame}"></iframe></body></html>"#
    );
    let Some(mut view) = open(&page, "shared") else { return };
    let mut host = Tracking::default();
    let mut list = DrawList::new();
    let mut first: Vec<u32> = Vec::new();
    let mut dead_items = 0;
    for n in 0..700 {
        list.clear();
        let width = if n < 6 { 800.0 } else { 1200.0 };
        view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, width, 600.0), 1.0).expect("a frame");
        let (textures, dead) = host.drawn(&list);
        dead_items += dead;
        assert_eq!(dead, 0, "frame {n}: {dead} items drawn with a texture given back ({textures:?})");
        if n == 5 {
            first = textures;
        }
    }
    assert_eq!(dead_items, 0);
    // Each view its own texture of the same shadow: two drawn before the window widened.
    assert_eq!(first.len(), 2, "the page's and the iframe's: {first:?}");
    // The iframe's first shadow given back (idle 600 frames), through the page's frame; the page's still drawn.
    assert_eq!(host.forgotten.len(), 1, "{:?}", host.forgotten);
    let (now, _) = host.drawn(&list);
    assert_eq!(now.len(), 2, "the page's shadow and the iframe's new one: {now:?}");
    assert!(now.iter().any(|t| first.contains(t)), "the page's first texture is still drawn: {first:?} then {now:?}");
    assert_eq!(view.shadow_textures_held().0, 1, "the page's own cache");
}

/// M2: a page whose iframes go (the element removed by the page compiled again without it would need scripts; here
/// the view itself released, as a host does before another page takes its window): every shadow texture the page and
/// its iframes had made is given back, each once, and nothing waits.
#[test]
fn a_view_released_gives_back_its_shadows_and_its_iframes() {
    let frames: String = (0..6)
        .map(|k| {
            format!(
                r#"<iframe style="width: 120px; height: 100px; border: 0" srcdoc="<div style='width: 40px; height: 30px; margin: 30px; box-shadow: 0 0 {}px black, inset 0 0 6px 2px black'></div>"></iframe>"#,
                8 + k
            )
        })
        .collect();
    let page = format!(r#"<!doctype html><html><body style="margin: 0"><div style="width: 100px; height: 60px; margin: 40px; box-shadow: 0 0 20px black"></div>{frames}</body></html>"#);
    let Some(mut view) = open(&page, "released") else { return };
    let mut host = Tracking::default();
    let mut list = DrawList::new();
    for _ in 0..30 {
        list.clear();
        view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    }
    // The page's shadow, and each iframe's outer and inset ones (stand-ins may have been made on the way).
    assert!(host.by_name.len() >= 13, "{} shadow textures with the host", host.by_name.len());
    view.release(&mut host);
    assert!(host.by_name.is_empty(), "left with the host: {:?}", host.by_name.keys().collect::<Vec<_>>());
    assert_eq!(view.shadow_textures_held(), (0, 0, 0));
    let mut names = host.forgotten.clone();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), host.forgotten.len(), "each given back once");
    assert_eq!(host.forgotten.len() as u32, host.made);
}
