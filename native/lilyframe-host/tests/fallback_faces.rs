//! A fallback face first needed by a script's text compiled in place, in an element of a line height of its own
//! (Document::rebase). Its own test binary: it installs the engine's font fallback function as a fake (the first install
//! counts). Needs Windows' fonts.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json::{self, Json};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};

#[derive(Default)]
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

/// A world that answers as the JS bridge would: its mutation records are the ones given, one batch per call.
struct FakeWorld {
    batches: Vec<String>,
}

impl lilyframe_host::scripts::JsWorld for FakeWorld {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        Ok(if name == "__lily_mutations" { self.batches.pop().unwrap_or_else(|| "[]".into()) } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

/// The JS id of the element with this id attribute in the DOM the scripts were given.
fn js_id(tree: &Json, id: &str) -> i32 {
    fn walk(n: &Json, id: &str) -> Option<i32> {
        if n.get("a").and_then(|a| a.get("id")).and_then(Json::str) == Some(id) {
            return n.get("i").and_then(Json::int).map(|v| v as i32);
        }
        n.get("c").map(Json::array).unwrap_or(&[]).iter().find_map(|c| walk(c, id))
    }
    walk(tree, id).unwrap_or_else(|| panic!("#{id}"))
}

fn draw(view: &mut lilyframe_host::view::View) -> Vec<lilyframe_host::draw::Item> {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    list.items.clone()
}


/// The engine's `font_fallback_runs` as this test has it (a test loads no engine): every character from U+3000 on in
/// MS Gothic, the rest in the text's own face. Installed before anything asks for it (this file is its own test binary).
unsafe extern "C" fn fake_runs(
    text: *const u16,
    length: i32,
    _primary_file: *const std::ffi::c_char,
    _families: *const std::ffi::c_char,
    _first_family: *const std::ffi::c_char,
    _weight: i32,
    _italic: i32,
    _monospace: i32,
    _locale: *const std::ffi::c_char,
    run_lengths: *mut i32,
    run_families: *mut u8,
    capacity: i32,
    max_runs: i32,
) -> i32 {
    // SAFETY: the compiler gives `length` units and buffers of `max_runs` lengths and `capacity` bytes.
    let units = unsafe { std::slice::from_raw_parts(text, length.max(0) as usize) };
    let mut runs: Vec<(i32, &str)> = Vec::new();
    for &u in units {
        let family = if u >= 0x3000 { "ms gothic" } else { "" };
        match runs.last_mut() {
            Some(r) if r.1 == family => r.0 += 1,
            _ => runs.push((1, family)),
        }
    }
    let names = runs.iter().map(|r| r.1).collect::<Vec<_>>().join("\n");
    if runs.len() > max_runs as usize || names.len() + 1 > capacity as usize {
        return 0;
    }
    for (i, r) in runs.iter().enumerate() {
        unsafe { *run_lengths.add(i) = r.0 };
    }
    unsafe {
        std::ptr::copy_nonoverlapping(names.as_ptr(), run_families, names.len());
        *run_families.add(names.len()) = 0;
    }
    runs.len() as i32
}

const PAGE: &str = "<!doctype html><html><head><style>body { font: 16px Arial; margin: 8px }</style></head><body>
<ul id=u><li id=a>alpha</li></ul>
<script></script>
</body></html>";

/// A face the page compiled with none of its texts in, first needed by a script's text compiled in place, in an element
/// of a line height of its own: a fallback face (VS Code measures U+FF4D in its editor's font at 19 px, which takes it
/// from a CJK face). The run's leaf is keyed "face\u{1}element face"; `Document::rebase` gives the view its glyph face's
/// file before the core measures it: laid out and drawn as the page compiled again lays it out and draws it. Before, the
/// key was looked up whole and found no file: the text was measured in the page's font, where the character has no
/// glyph, 0 px wide, and VS Code took its font reading for a failed one and made it again and again (300 to 400 ms each,
/// after every menu step).
#[test]
fn a_fallback_face_first_needed_by_a_scripts_text_is_laid_out_as_when_compiled() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() || !std::path::Path::new("C:/Windows/Fonts/msgothic.ttc").exists() {
        return;
    }
    lilyframe_host::font_fallback::install(Some(fake_runs));
    let dir = std::env::temp_dir().join(format!("lilyframe-host-fallback-faces-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions::default();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(options.clone())).unwrap();
    draw(&mut opened.view);
    let dom = opened.dom.take().unwrap();
    let tree = json::parse(&dom.document).unwrap();
    let u = js_id(&tree, "u");
    // (A line height of its own, as VS Code's font reading has: the fallback run's leaf is then keyed with its element's
    // face too.)
    let batch = format!(r#"[{{"o":"insert","p":{u},"b":null,"n":{{"i":9101,"t":"li","a":{{"style":"line-height: 19px"}},"c":[{{"i":9102,"x":"ｍｍｍｍ"}}]}}}}]"#);
    let mut world = FakeWorld { batches: vec![batch, "[]".into()] };
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    draw(&mut opened.view);
    scripts.frame(&mut world, &mut opened.view);
    assert_eq!(scripts.compiles, 0, "compiled in place");
    let shown = draw(&mut opened.view);
    // The fallback run's leaf: its face, and its box as laid out.
    let leaf = |view: &mut lilyframe_host::view::View| {
        let n = view.page.nodes.iter().position(|n| n.text.as_deref() == Some("ｍｍｍｍ")).expect("the new text");
        (view.page.nodes[n].text_style.face.clone(), view.doc.read_box(n).map(|b| b.0.width))
    };
    let in_place = leaf(&mut opened.view);
    assert_eq!(in_place.0, "ms gothic", "the text set in its fallback face");
    assert!(in_place.1.is_some_and(|w| w > 40.0), "the text measured in its fallback face: {in_place:?}");
    let bundle = scripts.live.as_mut().unwrap().compile().unwrap();
    let mut fresh = lilyframe_host::open_bundle(bundle, Some(options)).unwrap();
    let fresh_shown = draw(&mut fresh.view);
    assert_eq!(in_place, leaf(&mut fresh.view), "laid out as the page compiled again lays it out");
    assert_eq!(shown, fresh_shown, "drawn as the page compiled again draws it");
    std::fs::remove_dir_all(&dir).ok();
}
