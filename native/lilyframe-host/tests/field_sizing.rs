//! `field-sizing: content` (CSS UI 4): a control as large as what it shows, whatever is typed in it.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::View;
use lilyframe_host::{Pointer, PointerKind};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

struct Typed {
    view: View,
    dir: std::path::PathBuf,
}

impl Drop for Typed {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Typed {
    fn open(name: &str, body: &str) -> Typed {
        let dir = std::env::temp_dir().join(format!("lf-field-sizing-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let css = "body { margin: 0 } input, textarea { display: block; padding: 0; border: 0; font: 20px/24px Arial }";
        std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{css}</style>{body}")).unwrap();
        let opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        let mut it = Typed { view: opened.view, dir };
        it.frame();
        it
    }

    fn frame(&mut self) {
        self.view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    }

    fn node(&self, id: &str) -> usize {
        self.view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("#{id}"))
    }

    /// Its width and height.
    fn size(&self, id: &str) -> (f64, f64) {
        let b = self.view.doc.box_of(self.node(id)).unwrap();
        (b.width, b.height)
    }

    fn press(&mut self, id: &str) {
        let b = self.view.doc.box_of(self.node(id)).unwrap();
        for kind in [PointerKind::Down, PointerKind::Up] {
            let at = Pointer { kind, x: b.x as f32 + 1.0, y: b.y as f32 + 1.0, button: 0, notches: 0.0, shift: false };
            self.view.pointer(&mut FakeHost, at);
        }
    }

    fn write(&mut self, text: &str) {
        self.view.type_text(text);
        self.frame();
    }
}

#[test]
fn a_text_area_grows_with_the_lines_typed_in_it() {
    let mut page = Typed::open(
        "area",
        "<textarea id=a style='field-sizing: content; width: 200px; max-height: 96px' rows=7></textarea><textarea id=b style='width: 200px'></textarea>",
    );
    assert_eq!((page.size("a"), page.size("b")), ((200.0, 24.0), (200.0, 48.0)));
    page.press("a");
    page.write("one");
    assert_eq!(page.size("a"), (200.0, 24.0));
    // The line after a newline is there before anything is written in it, and the caret is on it.
    page.write("\n");
    assert_eq!(page.size("a"), (200.0, 48.0));
    let leaf = page.view.page.nodes[page.node("a")].field.as_ref().unwrap().leaf.unwrap();
    let lines = page.view.selection.lines_of(leaf);
    assert_eq!((lines.len(), lines.last().unwrap().start), (2, 4));
    page.write("two\nthree\nfour\nfive");
    assert_eq!((page.size("a"), page.size("b")), ((200.0, 96.0), (200.0, 48.0)));
}

#[test]
fn a_field_is_as_wide_as_what_it_shows() {
    let mut page = Typed::open("line", "<input id=a style='field-sizing: content' value=ab size=40><input id=b value=ab>");
    let (width, height) = page.size("a");
    assert!(width > 15.0 && width < 30.0 && height == 24.0, "{width} by {height}");
    let fixed = page.size("b");
    page.press("a");
    page.write("abab");
    assert!((page.size("a").0 - 3.0 * width).abs() < 0.1, "{}", page.size("a").0);
    assert_eq!(page.size("b"), fixed);
}
