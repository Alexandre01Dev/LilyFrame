//! `::first-line`: what its line draws is the text itself for the selection, whose characters are counted once.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

struct LetterHost;

impl Textures for LetterHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for LetterHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        Some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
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

/// Two lines, the first twice as large: both are lines of the one text, the second from the character after the first's,
/// and what is copied is the text once.
#[test]
fn the_first_line_s_letters_are_the_text_s_own() {
    let dir = std::env::temp_dir().join(format!("lf-first-line-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><style>body{margin:0;font:16px/20px Arial}p{margin:0}#p::first-line{font-size:32px;line-height:40px}</style>\
         <p id=p>one two<br>three</p><p id=q>four</p>",
    )
    .unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(&mut LetterHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    std::fs::remove_dir_all(&dir).ok();
    opened.view.select_all();
    let view = &opened.view;
    let leaf = |text: &str| {
        view.page.nodes.iter().position(|n| n.text.as_deref() == Some(text) && !n.style.first_line()).unwrap_or_else(|| panic!("no {text}"))
    };
    let p = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("p")).unwrap();
    assert_eq!(view.doc.box_of(p).unwrap().height, 60.0);
    let first = view.selection.lines_of(leaf("one two"));
    assert_eq!(first.len(), 1, "the first line's words, once");
    assert_eq!((first[0].start, first[0].characters.iter().collect::<String>()), (0, "one two".to_string()));
    let second = view.selection.lines_of(leaf("three"));
    assert!(second[0].top >= 40.0, "{}", second[0].top);
    // As wide as letters of 32 px are: twice those of the same word at 16.
    assert!(first[0].end - first[0].starts[0] > 90.0, "{} to {}", first[0].starts[0], first[0].end);
    let copied = view.selection.text(&view.page);
    assert_eq!(copied.matches("one two").count(), 1, "{copied:?}");
    assert!(copied.contains("three") && copied.contains("four"), "{copied:?}");
}
