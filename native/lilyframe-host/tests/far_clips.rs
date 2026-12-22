//! A clip far from the window (a row scrolled away, its rounded picture) costs a frame nothing: neither it nor what it
//! holds is in the list, and what shows is drawn as if all were walked.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

struct Bare;

impl Textures for Bare {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for Bare {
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

const STYLE: &str = "body { margin: 0 } .list { height: 300px; overflow: auto; position: relative }
.row { height: 40px } .face { width: 32px; height: 32px; border-radius: 50%; overflow: hidden }
.face i { display: block; width: 32px; height: 32px; background: rgb(COLOUR) }
.pin { position: absolute; top: 20px; right: 0; width: 20px; height: 20px; overflow: hidden }
.pin b { display: block; width: 90px; height: 90px; background: #0a0 }";

/// A list of `rows` rows, each with a round picture, and a positioned box in it (its clip pushed again around it).
fn page(name: &str, rows: usize) -> (std::path::PathBuf, View) {
    let base = std::env::temp_dir().join(format!("lilyframe-far-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let row = "<div class=row><div class=face><i></i></div></div>".repeat(rows);
    let html = format!(
        "<!doctype html><style>{}</style><div class=list>{row}<div class=pin><b></b></div></div><div class=face><i></i></div>",
        STYLE.replace("COLOUR", "200 10 30")
    );
    std::fs::write(base.join("index.html"), html).unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 500.0, None).unwrap();
    let mut view = opened.view;
    view.motion_virtual_clock = true;
    (base, view)
}

fn drawn(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut Bare, &mut list, Rect::new(0.0, 0.0, 400.0, 500.0), 1.0).expect("a frame");
    list
}

#[test]
fn a_long_list_draws_no_more_than_a_short_one() {
    let (short_at, mut short) = page("short", 20);
    let (long_at, mut long) = page("long", 900);
    for _ in 0..2 {
        drawn(&mut short);
        drawn(&mut long);
    }
    let (few, many) = (drawn(&mut short), drawn(&mut long));
    assert!(many.clips.len() <= few.clips.len() + 1, "{} clips for 900 rows, {} for 20", many.clips.len(), few.clips.len());
    // Every picture that shows is there: 300 px of rows of 40 px, and the one under the list.
    let faces = |list: &DrawList| {
        let shows = |r: &Rect, clip: i32| {
            usize::try_from(clip).ok().and_then(|c| list.clips.get(c)).is_none_or(|c| !r.intersect(c).is_empty())
        };
        list.items.iter().filter(|i| i.rgba == 0xC80A_1EFF && shows(&i.rect, i.clip)).count()
    };
    assert_eq!((faces(&few), faces(&many)), (9, 9));
    let _ = (std::fs::remove_dir_all(short_at), std::fs::remove_dir_all(long_at));
}
