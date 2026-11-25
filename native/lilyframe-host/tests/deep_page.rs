//! A page deeper than the core takes (`LF_UI_MAX_DEPTH`, 128 levels), opened from its folder as FrogLight's `--site`
//! opens it: no panic, whether the core refuses it or (lily/depth-bounds) the compiler flattens it to the core's depth;
//! one within the limit opens and draws. A box the core refuses (3e9 px wide: its GeometryLimit) is an error, no panic. On a stack as large as FrogLight's
//! main thread has (64 MB, froglight's build.rs): the compiler on main still recurses a frame or more an element (it
//! overflows 1 MB from some 80 levels; lily/depth-bounds bounds it).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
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

fn nested(levels: usize) -> String {
    format!("<!doctype html><html><body>{}deep{}</body></html>", "<div>".repeat(levels), "</div>".repeat(levels))
}

#[test]
fn a_page_deeper_than_the_core_takes_or_a_box_it_refuses_panics_nothing() {
    std::thread::Builder::new().stack_size(64 << 20).spawn(deep_page).unwrap().join().unwrap();
}

fn deep_page() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-depth-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("deep.html"), nested(200)).unwrap();
    std::fs::write(dir.join("shallow.html"), nested(100)).unwrap();
    std::fs::write(dir.join("wide.html"), "<!doctype html><html><body><div style='width: 3000000000px'>wide</div></body></html>").unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let draw = |page: &str| -> Result<(), String> {
        let mut opened = lilyframe_host::open_site(&folder, page, 400.0, 300.0, None)?;
        for _ in 0..2 {
            let mut list = DrawList::new();
            opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).map_err(|e| e.0)?;
        }
        Ok(())
    };
    assert_eq!(draw("shallow.html"), Ok(()), "within the core's depth: it opens and draws");
    // Past the core's depth: refused (main) or flattened and drawn (lily/depth-bounds): either way, nothing panics.
    let deep = std::panic::catch_unwind(|| draw("deep.html"));
    assert!(deep.is_ok(), "past the core's depth: a panic");
    // A box the core refuses: an error, no panic.
    let wide = std::panic::catch_unwind(|| draw("wide.html"));
    assert!(matches!(wide, Ok(Err(_))), "a box past the core's geometry: an error, no panic ({wide:?})");
    let _ = std::fs::remove_dir_all(&dir);
}
