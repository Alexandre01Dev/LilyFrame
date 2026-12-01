//! A canvas's pixels as the JS bridge gives them (09-host.js): 'canvas.rgba', its element's id, its bitmap's width and
//! height, a line break, then its RGBA bytes as they are (`host_op_bytes`), never read as text; 'canvas', the same in
//! base64, for a bridge whose host does not take them so. Before, every canvas came in base64: for one the size of a
//! sign-in challenge's (1040 x 1140), drawn each frame, the bridge made some 6 MB of base64 text, its text was copied
//! twice and read back, and FrogLight's main thread spent half its time in base64_decode alone.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use lilyframe_host::draw::Rect;
use lilyframe_host::scripts::{JsWorld, Scripts, host_op, host_op_bytes, takes_bytes};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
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

/// A world that gives the host each (op, argument) during the page's first scripts, as the bridge does: an operation
/// that `takes_bytes` with its bytes as they are, the others as text; the answers kept.
#[derive(Clone, Default)]
struct Gives {
    given: Vec<(&'static str, Vec<u8>)>,
    answers: Rc<RefCell<Vec<Option<String>>>>,
}

impl JsWorld for Gives {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if name == "__lily_run" {
            for (op, arg) in &self.given {
                let answer = if takes_bytes(op) { host_op_bytes(op, arg) } else { host_op(op, std::str::from_utf8(arg).unwrap()) };
                self.answers.borrow_mut().push(answer);
            }
        }
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
}

struct Site(PathBuf);

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every byte as it came, those of 128 and more too (read as text, each would have been lost to U+FFFD); not its
/// width by its height: "0", nothing kept; no head line, or a head that is no id and size: no answer. The base64 one
/// still answers the same.
#[test]
fn a_canvas_is_taken_as_its_bytes() {
    let base = std::env::temp_dir().join(format!("lilyframe-host-canvas-bytes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let _site = Site(base.clone());
    std::fs::write(base.join("index.html"), "<!doctype html><html><body><p>p</p><script>1</script></body></html>").unwrap();
    let mut opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut list = lilyframe_host::draw::DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    let dom = opened.dom.take().unwrap();

    let px: Vec<u8> = vec![200, 129, 255, 255, 1, 2, 3, 128];
    let with = |head: &str, bytes: &[u8]| [head.as_bytes(), bytes].concat();
    let given = vec![
        ("canvas.rgba", with("4242 2 1\n", &px)),
        ("canvas.rgba", with("4243 2 1\n", &px[..7])),
        ("canvas.rgba", with("4244 2 1", &px)),
        ("canvas.rgba", with("x 2 1\n", &px)),
        ("canvas", b"4245 2 1 yIH//wECA4A=".to_vec()),
    ];
    let mut world = Gives { given: given.clone(), ..Gives::default() };
    let _scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let answers = world.answers.borrow().clone();
    assert_eq!(answers, [Some("1".into()), Some("0".into()), None, None, Some("1".into())]);

    let kept = &opened.view.canvases;
    assert_eq!((kept[&4242].width, kept[&4242].height, &kept[&4242].rgba), (2, 1, &px));
    assert_eq!(&kept[&4245].rgba, &px, "the base64 one: the same pixels");
    for id in [4243, 4244] {
        assert!(!kept.contains_key(&id), "{id} kept: {:?}", kept.keys());
    }
    assert!(takes_bytes("canvas.rgba") && !takes_bytes("canvas"));
    assert_eq!(host_op_bytes("canvas.rgba", &with("4246 2 1\n", &px)), None, "no view being run: no answer");
}
