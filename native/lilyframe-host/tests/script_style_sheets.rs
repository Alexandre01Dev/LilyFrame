//! A style sheet a page's scripts make and then write (VS Code's theme: a `<style>` of CSS variables, written for the
//! system's scheme first, then again for the saved theme): what it says now is what the page is styled with.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View, ViewOptions};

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

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    list
}

/// A world whose page changes its DOM as a script would: the records the bridge gives after the host's next call.
#[derive(Default)]
struct RecordsWorld {
    records: Option<String>,
}

impl lilyframe_host::scripts::JsWorld for RecordsWorld {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        Ok(if name == "__lily_mutations" { self.records.take().unwrap_or_else(|| "[]".into()) } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

const PAGE: &str = r##"<!doctype html><html><head>
<style>body { margin: 0 } .tab { width: 120px; height: 30px; background-color: var(--tab-active, #808080); }</style>
</head><body><div class="tab">tab</div></body></html>"##;

/// The tab's ground: the colour of a 120 by 30 box drawn at the page's top left.
fn tab_colour(list: &DrawList) -> Option<u32> {
    list.items.iter().find(|i| i.rect.x == 0.0 && i.rect.y == 0.0 && i.rect.w == 120.0 && i.rect.h == 30.0).map(|i| i.rgba)
}

#[test]
fn a_style_sheet_the_scripts_made_and_wrote_again_styles_the_page() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-script-sheets-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default())).unwrap();
    let dom = opened.dom.take().expect("the page's DOM for its scripts");
    let live = opened.live.take();
    let at = dom.document.find(r#""t":"head""#).expect("the head in the document");
    let before = &dom.document[..at];
    let head: i64 = before[before.rfind(r#""i":"#).unwrap() + 4..].trim_end_matches(',').parse().expect("its id");
    let view = &mut opened.view;
    assert_eq!(tab_colour(&draw(view)), Some(0x8080_80FF), "the fallback before any theme");
    let mut world = RecordsWorld::default();
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, view, &dom, &[], (800.0, 600.0), live);
    // The theme's sheet made by a script (createStyleSheet), for a light system: the variables of a light theme.
    world.records = Some(format!(
        r##"[{{"o":"insert","p":{head},"n":{{"i":9001,"t":"style","a":{{"class":"contributedColorTheme"}},"r":"body {{ --tab-active: #ffffff; }}"}}}}]"##
    ));
    scripts.frame(&mut world, view);
    assert_eq!(tab_colour(&draw(view)), Some(0xFFFF_FFFF), "the light theme's tab");
    // The saved theme applied: the same element's text written again (`textContent`, a raw record).
    world.records = Some(r##"[{"o":"raw","i":9001,"x":"body { --tab-active: #121314; }"}]"##.into());
    scripts.frame(&mut world, view);
    assert_eq!(tab_colour(&draw(view)), Some(0x1213_14FF), "the dark theme's tab");
    // And a box the scripts add afterwards is styled by the sheet as it is now, not as it was.
    world.records = Some(r##"[{"o":"raw","i":9001,"x":"body { --tab-active: #336699; }"}]"##.into());
    scripts.frame(&mut world, view);
    assert_eq!(tab_colour(&draw(view)), Some(0x3366_99FF), "written a third time");
    std::fs::remove_dir_all(&dir).ok();
}
