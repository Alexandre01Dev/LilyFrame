//! A title that ellipsizes (`overflow: hidden; text-overflow: ellipsis`) in a box an ancestor scales and moves (Tadpole's
//! zoomed graph: `translate(40px, 40px) scale(0.85)`) is drawn whole when it fits. The host compared its runs, where the
//! core paints them (the transform baked in), with its box where it is laid out (without it): a title far enough from the
//! graph's corner was found past its edge and gave way, glyphs and all, to an ellipsis it had no room for. Needs Windows'
//! fonts (skipped elsewhere).

use std::collections::BTreeSet;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

/// A host that notes every character a glyph is asked for.
#[derive(Default)]
struct CharsHost {
    asked: BTreeSet<u32>,
}

impl Textures for CharsHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for CharsHost {
    fn glyph(&mut self, _: &str, size: f32, codepoint: u32) -> Option<Glyph> {
        self.asked.insert(codepoint);
        (codepoint != ' ' as u32).then_some(Glyph {
            texture: 7,
            width: size * 0.5,
            height: size * 0.7,
            bearing_x: 0.0,
            bearing_y: size * 0.7,
            uv: Rect::new(0.0, 0.0, 1.0, 1.0),
        })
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
    let dir = std::env::temp_dir().join(format!("lilyframe-host-scaled-ellipsis-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
    let _ = std::fs::remove_dir_all(&dir);
    Some(view)
}

/// The characters drawn of a title of `text`, `width` wide (its own width when None), in a node 200 px from the graph's
/// corner, the graph moved and scaled down.
fn drawn(name: &str, text: &str, width: Option<f32>) -> Option<BTreeSet<u32>> {
    let width = width.map_or(String::new(), |w| format!("width: {w}px;"));
    let page = format!(
        "<!doctype html><html><head><style>
        body {{ margin: 0; font: 12.5px Arial }}
        .graph {{ position: relative; transform: translate(40px, 40px) scale(0.85); transform-origin: 0 0 }}
        .node {{ position: absolute; left: 200px; top: 100px; width: 150px }}
        .head {{ display: flex; align-items: center; gap: 7px; padding: 6px 10px }}
        .title {{ display: block; flex: 0 0 auto; max-width: 240px; overflow: hidden; white-space: nowrap;
                  text-overflow: ellipsis; {width} }}
        </style></head><body><div class=graph><div class=node><div class=head><span class=title>{text}</span>
        </div></div></div></body></html>"
    );
    let Some(mut view) = open(&page, name) else {
        eprintln!("no Windows fonts: skipped");
        return None;
    };
    let mut host = CharsHost::default();
    let mut list = DrawList::new();
    view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    Some(host.asked)
}

const DOTS: u32 = '\u{2026}' as u32;

#[test]
fn a_title_that_fits_under_a_scale_is_drawn_whole() {
    let Some(asked) = drawn("fits", "check", None) else { return };
    assert!("check".chars().all(|c| asked.contains(&(c as u32))), "the title's glyphs: {asked:?}");
    assert!(!asked.contains(&DOTS), "no ellipsis for a title that fits: {asked:?}");
}

#[test]
fn a_title_that_overflows_under_a_scale_still_ellipsizes() {
    let Some(asked) = drawn("overflows", "conditional", Some(40.0)) else { return };
    assert!(asked.contains(&DOTS), "an ellipsis where the title does not fit: {asked:?}");
    assert!(asked.contains(&('c' as u32)), "its start drawn before it: {asked:?}");
    assert!(!asked.contains(&('l' as u32)), "its end hidden: {asked:?}");
}
