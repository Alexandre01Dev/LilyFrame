//! A text in a box whose scale is animated (a pane carried, scaled down, then landing in scalpel's window) is drawn from
//! a few faces, not from one face for each frame. Its drawn size changes at every frame, and frames never fall at the
//! same moments of a move twice: FrogLight made a face for each size (its atlas, its glyph textures) and kept it ten
//! seconds, 1,100 faces and 47,000 glyphs after 30 pane moves, the GPU driver's write-combined memory grown from 23 MB
//! to 217 MB after 200 moves. A scaled box's text is now drawn at its size to the nearest quarter pixel (a turned one
//! rasterized at a whole size), so every move draws from the same faces. Needs Windows' fonts (skipped elsewhere).

use std::collections::BTreeSet;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

/// A host that notes every size a glyph is asked at, and the sizes of the fonts the page says it draws with.
#[derive(Default)]
struct SizesHost {
    asked: BTreeSet<u32>,
    in_use: BTreeSet<u32>,
}

impl Textures for SizesHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for SizesHost {
    fn glyph(&mut self, _: &str, size: f32, codepoint: u32) -> Option<Glyph> {
        self.asked.insert(size.to_bits());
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
    fn fonts_in_use(&mut self, fonts: &[(String, f32)]) {
        self.in_use.extend(fonts.iter().map(|f| f.1.to_bits()));
    }
}

/// The page in a window of 800 by 600, on the view's virtual clock (a 60th of a second a frame).
fn open(page: &str) -> Option<View> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-scaled-text-faces-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
    let _ = std::fs::remove_dir_all(&dir);
    view.motion_virtual_clock = true;
    Some(view)
}

#[test]
fn a_box_whose_scale_is_animated_draws_its_text_from_a_few_faces() {
    // (As a pane lands: from a third smaller and aside to its place, over and over. 370 ms is no whole number of frames:
    // each landing is drawn at other moments of it, as a window's frames are, and so at other sizes.)
    let page = "<!doctype html><html><head><style>
        @keyframes land { from { transform: translate(120px, 40px) scale(0.66) } to { transform: none } }
        body { margin: 0; font: 13px Arial }
        .pane { position: absolute; left: 20px; top: 20px; width: 600px; animation: land 0.37s linear infinite }
        </style></head><body><div class=pane><p>running trees</p><p>electron 1234 unbound, 18.4 MB</p>
        <h2>The last report</h2></div></body></html>";
    let Some(mut view) = open(page) else {
        eprintln!("no Windows fonts: skipped");
        return;
    };
    let mut host = SizesHost::default();
    let mut list = DrawList::new();
    let frames = 300;
    for _ in 0..frames {
        list.clear();
        view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    }
    let sizes: Vec<f32> = host.asked.iter().map(|&b| f32::from_bits(b)).collect();
    assert!(sizes.len() > 1, "the animated text was drawn at more than one size: {sizes:?}");
    assert!(sizes.iter().all(|s| (s * 4.0).fract() == 0.0), "a scaled text is drawn at quarter pixels: {sizes:?}");
    // Two sizes of text (13 px, the h2's 19.5) drawn from 0.66 to 1: 18 and 27 quarter pixels, against a size for
    // nearly every frame of the 300 and each text before (575).
    assert!(sizes.len() <= 50, "{} sizes asked over {frames} frames: {sizes:?}", sizes.len());
    // What the page says it draws with is what it asks: the host keeps those faces and gives back the others.
    assert!(host.asked.is_subset(&host.in_use), "asked {:?}, said in use {:?}", host.asked, host.in_use);
}
