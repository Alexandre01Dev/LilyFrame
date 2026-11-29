//! An iframe's page has the address its `src` names, the query and the fragment with the file (`child.html?id=7#top`),
//! as a top page has (`LiveSite::open`): its scripts read them through `location`. The host's frames took the file
//! alone, and `location.search` was '' in every frame; VS Code's extension host iframe reads its id and its parent's
//! origin from its query (webWorkerExtensionHostIframe.html), so VsCompiled ran its extension host without the iframe.
use std::cell::RefCell;
use std::rc::Rc;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scripts::JsWorld;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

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

fn draw(view: &mut View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
}

/// A frame's world that keeps what each page it runs is told as it loads (`__lily_load`: its address first).
#[derive(Clone, Default)]
struct Loads(Rc<RefCell<Vec<String>>>);

impl JsWorld for Loads {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        if name == "__lily_load" {
            self.0.borrow_mut().push(arg.to_string());
        }
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

/// The address in a `__lily_load` message.
fn href(load: &str) -> String {
    let json = lilyframe_host::json::parse(load).expect("a JSON load");
    json.get("href").and_then(|h| h.str()).expect("an href").to_string()
}

#[test]
fn an_iframes_page_keeps_the_query_and_fragment_of_its_src() {
    const PAGE: &str = r#"<!doctype html><html><body style="margin: 0">
<iframe id="query" src="child.html?id=7&amp;parentOrigin=null" style="display: block; width: 200px; height: 100px; border: 0"></iframe>
<iframe id="both" src="child.html?id=8#top" style="display: block; width: 200px; height: 100px; border: 0"></iframe>
<iframe id="fragment" src="child.html#end" style="display: block; width: 200px; height: 100px; border: 0"></iframe>
<iframe id="plain" src="child.html" style="display: block; width: 200px; height: 100px; border: 0"></iframe>
</body></html>"#;
    const CHILD: &str = r#"<!doctype html><html><body><script>var search = location.search;</script></body></html>"#;
    let dir = std::env::temp_dir().join(format!("lilyframe-host-frame-address-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    std::fs::write(dir.join("child.html"), CHILD).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).unwrap();
    let view = &mut opened.view;
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder.clone() });
    let world = Loads::default();
    let loads = world.0.clone();
    view.worlds = Some(Rc::new(move || Some(Box::new(world.clone()) as Box<dyn JsWorld>)));
    draw(view);
    draw(view);
    let mut hrefs: Vec<String> = loads.borrow().iter().map(|l| href(l)).collect();
    std::fs::remove_dir_all(&dir).ok();
    hrefs.sort();
    let child = lilyframe_host::live::file_href(&lilyframe_compiler::site::full_path(&dir.join("child.html").to_string_lossy()));
    assert_eq!(hrefs, [child.clone(), format!("{child}#end"), format!("{child}?id=7&parentOrigin=null"), format!("{child}?id=8#top")]);
}

#[test]
fn an_iframe_that_is_not_displayed_still_loads_its_page() {
    // A browser loads and runs an iframe whatever its display (a hidden frame that only does work: VS Code's extension
    // host's, OAuth's silent refresh): display none, and a frame of no size.
    const PAGE: &str = r#"<!doctype html><html><body style="margin: 0">
<iframe src="child.html?none" style="display: none"></iframe>
<iframe src="child.html?empty" style="width: 0; height: 0; border: 0"></iframe>
<div style="display: none"><iframe src="child.html?inside"></iframe></div>
</body></html>"#;
    const CHILD: &str = r#"<!doctype html><html><body><script>var search = location.search;</script></body></html>"#;
    let dir = std::env::temp_dir().join(format!("lilyframe-host-frame-hidden-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    std::fs::write(dir.join("child.html"), CHILD).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).unwrap();
    let view = &mut opened.view;
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder.clone() });
    let world = Loads::default();
    let loads = world.0.clone();
    view.worlds = Some(Rc::new(move || Some(Box::new(world.clone()) as Box<dyn JsWorld>)));
    draw(view);
    draw(view);
    let mut hrefs: Vec<String> = loads.borrow().iter().map(|l| href(l)).collect();
    std::fs::remove_dir_all(&dir).ok();
    hrefs.sort();
    let child = lilyframe_host::live::file_href(&lilyframe_compiler::site::full_path(&dir.join("child.html").to_string_lossy()));
    assert_eq!(hrefs, [format!("{child}?empty"), format!("{child}?inside"), format!("{child}?none")]);
}
