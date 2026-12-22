//! A style sheet a page's scripts make and then write (VS Code's theme: a `<style>` of CSS variables, written for the
//! system's scheme first, then again for the saved theme): what it says now is what the page is styled with. And the
//! canvas such a sheet, or a class, gives the body: recoloured in place, never compiled again.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
#[path = "support/mutation_world.rs"]
#[allow(dead_code)]
mod mutation_world;
use mutation_world::js_id;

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

const SHELL: &str = r##"<!doctype html><html><head id=hd>
<style>body { margin: 0; font: 16px Arial } a:hover { color: red } .dark { background: #1e1e1e }</style>
</head><body id=b><div class="tab">tab</div></body></html>"##;

/// The canvas's colour drawn: that of the first box over the whole window (the viewport's node, painted a pixel past
/// the window's edges).
fn canvas_colour(list: &DrawList) -> Option<u32> {
    let r = list.items.first()?.rect;
    (r.x <= 0.0 && r.y <= 0.0 && r.x + r.w >= 800.0 && r.y + r.h >= 600.0).then(|| list.items[0].rgba)
}

/// VS Code's shell colours: a `<style>` its start makes to give the body a background, written again, then taken out once
/// the workbench shows; then a class giving the body one. The canvas is recoloured in place each time (the viewport's
/// node, place 0), the page never compiled again, and drawn as the same DOM compiled again.
#[test]
fn the_bodys_background_a_script_gives_and_takes_back_recolours_the_canvas_in_place() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-script-canvas-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), SHELL).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default())).unwrap();
    let dom = opened.dom.take().expect("the page's DOM for its scripts");
    let tree = lilyframe_host::json::parse(&dom.document).unwrap();
    let (head, body) = (js_id(&tree, "hd"), js_id(&tree, "b"));
    let live = opened.live.take();
    let view = &mut opened.view;
    assert_eq!(canvas_colour(&draw(view)), Some(0xFFFF_FFFF), "the window's white before any script");
    let mut world = RecordsWorld::default();
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, view, &dom, &[], (800.0, 600.0), live);
    let steps = [
        (format!(r##"[{{"o":"insert","p":{head},"n":{{"i":9001,"t":"style","a":{{"class":"initialShellColors"}},"r":"body {{ background-color: #1f1f1f }}"}}}}]"##), 0x1F1F_1FFF),
        (r##"[{"o":"raw","i":9001,"x":"body { background-color: #f3f3f3 }"}]"##.to_string(), 0xF3F3_F3FF),
        (format!(r##"[{{"o":"remove","p":{head},"i":9001}}]"##), 0xFFFF_FFFF),
        (format!(r##"[{{"o":"attr","i":{body},"n":"class","v":"dark"}}]"##), 0x1E1E_1EFF),
    ];
    for (records, rgba) in steps {
        world.records = Some(records.clone());
        scripts.frame(&mut world, view);
        let shown = draw(view);
        assert_eq!((scripts.compiles, view.page.nodes[0].style.rgba(), canvas_colour(&shown)), (0, rgba, Some(rgba)), "{records}");
        let bundle = scripts.live.as_mut().unwrap().compile().unwrap();
        let mut fresh = lilyframe_host::open_bundle(bundle, Some(ViewOptions::default())).unwrap();
        assert!(view.page.nodes == fresh.view.page.nodes, "the nodes as the page compiled again: {records}");
        assert_eq!(shown.items, draw(&mut fresh.view).items, "drawn as the page compiled again: {records}");
    }
    std::fs::remove_dir_all(&dir).ok();
}
