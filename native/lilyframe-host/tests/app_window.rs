//! A site shown as an installed app (`open_app`): its manifest's Window Controls Overlay gives the page the title bar
//! area beside the window's buttons (`env(titlebar-area-*)`), the buttons drawn over the page, and the window's title
//! bar regions (the page's `app-region` boxes, then the buttons) for the engine to hit-test.
use lilyframe_host::app_window::Controls;
use lilyframe_host::draw::{DrawList, Rect};

use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    list
}

const PAGE: &str = r##"<!doctype html><html><head><link rel="manifest" href="app.webmanifest">
<meta name="theme-color" content="#1f1f1f"></head><body style="margin: 0">
<div id="bar" style="position: fixed; top: 0; left: env(titlebar-area-x, 0); width: env(titlebar-area-width, 100%); height: env(titlebar-area-height, 35px); app-region: drag">
<div id="menu" style="width: 100px; height: 20px; app-region: no-drag"></div></div>
</body></html>"##;

/// The buttons the host draws itself, whichever system runs the tests (macOS's are the system's: none drawn).
fn draw_the_buttons(view: &mut View) {
    let controls = Controls { button_width: 46.0, height: 31.0, left: 0.0, right: 138.0, drawn: true };
    view.app_window.as_mut().expect("an app window").controls = Some(controls);
}

/// A folder of its own for each call (the tests run in parallel; the manifest's length alone told two of them apart).
fn site(manifest: &str) -> (std::path::PathBuf, String) {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lilyframe-host-app-window-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    std::fs::write(dir.join("app.webmanifest"), manifest).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    (dir, folder)
}

#[test]
fn an_app_with_a_window_controls_overlay_draws_its_title_bar_beside_the_buttons() {
    let (dir, folder) = site(r##"{"name":"App","display":"standalone","display_override":["window-controls-overlay"],"theme_color":"#ffffff"}"##);
    let mut opened = lilyframe_host::open_app(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default()), true).unwrap();
    let view = &mut opened.view;
    let app = view.app_window.clone().expect("an app window");
    let controls = app.controls.expect("the overlay");
    assert_eq!(app.display_mode(), "window-controls-overlay");
    // The page's theme colour, over the manifest's.
    assert_eq!(app.theme_color, Some(0x1F1F_1FFF));
    let list = draw(view);
    // The bar fills the title bar area: env(titlebar-area-*) answered.
    let regions = view.app_regions();
    assert_eq!(regions.len(), 2, "{regions:?}");
    let (bar, menu) = (regions[0], regions[1]);
    let width = 800.0 - controls.left - controls.right;
    assert_eq!((bar.kind, bar.rect.x, bar.rect.y, bar.rect.w, bar.rect.h), (1, controls.left, 0.0, width, controls.height));
    assert_eq!((menu.kind, menu.rect.w, menu.rect.h), (0, 100.0, 20.0));
    let title = app.title_regions(view);
    let kinds: Vec<u8> = title.iter().map(|r| r.kind).collect();
    if cfg!(target_os = "macos") {
        // The system's own buttons, on the left: the page's regions only, and nothing drawn beside its bar.
        assert_eq!((controls.left, controls.right, controls.drawn), (72.0, 0.0, false));
        assert_eq!(kinds, [1, 0]);
        assert!(!list.items.iter().any(|i| i.rgba == 0x1F1F_1FFF), "an overlay ground");
    } else {
        // The window's title bar: the page's regions, then the three buttons on the right.
        assert_eq!((controls.left, controls.right, controls.drawn), (0.0, 138.0, true));
        assert_eq!(kinds, [1, 0, 2, 3, 4]);
        assert_eq!(title[4].rect.right(), 800.0);
        // The buttons drawn last, over the page: the overlay's ground in the theme colour.
        assert!(list.items.iter().any(|i| i.rgba == 0x1F1F_1FFF && i.rect.x == 800.0 - controls.right && i.rect.w == controls.right), "no overlay ground");
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// The page's `<title>` is the view's document title as soon as the page is opened, before any frame or script: the
/// host titles the window with it as it makes it. A page without one has none (its manifest's name is the window's).
#[test]
fn a_pages_title_is_known_as_the_page_opens() {
    let (dir, folder) = site(r#"{"name":"App","display":"standalone"}"#);
    let opened = lilyframe_host::open_app(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default()), true).unwrap();
    assert_eq!(opened.view.document_title, None, "the page has no <title>");
    assert_eq!(opened.view.app_window.as_ref().and_then(|a| a.manifest.name.as_deref()), Some("App"));
    std::fs::write(dir.join("titled.html"), PAGE.replace("<head>", "<head><title> The  page's\ttitle </title>")).unwrap();
    let app = lilyframe_host::open_app(&folder, "titled.html", 800.0, 600.0, Some(ViewOptions::default()), true).unwrap();
    assert_eq!(app.view.document_title.as_deref(), Some("The page's title"));
    let page = lilyframe_host::open_site(&folder, "titled.html", 800.0, 600.0, Some(ViewOptions::default())).unwrap();
    assert_eq!(page.view.document_title.as_deref(), Some("The page's title"), "a page that is no app too");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_app_without_the_overlay_keeps_its_fallbacks_and_has_no_title_bar_regions() {
    let (dir, folder) = site(r#"{"name":"App","display":"standalone"}"#);
    let mut opened = lilyframe_host::open_app(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default()), true).unwrap();
    let view = &mut opened.view;
    let app = view.app_window.clone().expect("an app window");
    assert_eq!((app.display_mode(), app.controls), ("standalone", None));
    draw(view);
    // env(titlebar-area-height, 35px): the fallback; the regions still there for a host that wants them.
    assert_eq!(view.app_regions()[0].rect.h, 35.0);
    assert!(app.title_regions(view).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_systems_theme_changing_restyles_the_page_for_its_colour_scheme_queries() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-theme-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><html><head><style>#x { height: 10px } @media (prefers-color-scheme: dark) { #x { height: 30px } }</style></head>\
         <body style=\"margin: 0\"><div id=\"x\"></div></body></html>",
    )
    .unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions { states: true, ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(options)).unwrap();
    let view = &mut opened.view;
    draw(view);
    let x = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("x")).unwrap();
    let height = |view: &View| view.doc.box_of(x).unwrap().height;
    let dark = lilyframe_compiler_dark();
    assert_eq!(height(view), if dark { 30.0 } else { 10.0 });
    view.set_color_scheme(!dark);
    draw(view);
    assert_eq!(height(view), if dark { 10.0 } else { 30.0 });
    view.set_color_scheme(dark);
    draw(view);
    assert_eq!(height(view), if dark { 30.0 } else { 10.0 });
    std::fs::remove_dir_all(&dir).ok();
}

/// The scheme the page was compiled for (the machine's).
fn lilyframe_compiler_dark() -> bool {
    lilyframe_host::app_window::ThemeWatch::default().dark()
}

/// A page cannot hide the window's buttons nor take their place: a box drawn above everything (z-index at its highest)
/// over the overlay, marked as a drag or a no-drag region, still has the three buttons drawn after it and hit-tested
/// before it (the engine takes the buttons first, then the resize edges, then the page's regions).
#[test]
fn a_page_cannot_cover_the_windows_buttons() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-cover-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.webmanifest"), r#"{"display_override":["window-controls-overlay"]}"#).unwrap();
    std::fs::write(
        dir.join("index.html"),
        r##"<!doctype html><html><head><link rel="manifest" href="app.webmanifest"></head><body style="margin: 0">
<div id="drag" style="position: fixed; top: 0; right: 0; width: 400px; height: 60px; z-index: 2147483647; background: #ff0000; app-region: drag"></div>
<div id="keep" style="position: fixed; top: 0; right: 0; width: 200px; height: 60px; z-index: 2147483647; background: #00ff00; app-region: no-drag"></div>
</body></html>"##,
    )
    .unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_app(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default()), true).unwrap();
    let view = &mut opened.view;
    draw_the_buttons(view);
    let app = view.app_window.clone().expect("an app window");
    let list = draw(view);
    // Drawn: the overlay's ground after the page's highest boxes.
    let last_page = list.items.iter().rposition(|i| i.rgba == 0x00FF_00FF || i.rgba == 0xFF00_00FF).expect("the page's boxes");
    let ground = list.items.iter().rposition(|i| i.rgba == app.frame_rgba() && i.rect.w == app.controls.unwrap().right).expect("the overlay");
    assert!(ground > last_page, "the overlay drawn at {ground}, the page's box at {last_page}");
    // Hit-tested: the buttons are the last regions, over the page's two.
    let kinds: Vec<u8> = app.title_regions(view).iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [1, 0, 2, 3, 4]);
    std::fs::remove_dir_all(&dir).ok();
}

/// A page with far more app-region boxes than the window takes: the first ones given, the three buttons always there.
#[test]
fn a_page_with_too_many_regions_keeps_the_windows_buttons() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-regions-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.webmanifest"), r#"{"display_override":["window-controls-overlay"]}"#).unwrap();
    let boxes: String = (0..1000).map(|i| format!("<div style=\"position: absolute; left: {}px; top: 0; width: 1px; height: 10px; app-region: {}\"></div>", i % 600, if i % 2 == 0 { "drag" } else { "no-drag" })).collect();
    std::fs::write(dir.join("index.html"), format!("<!doctype html><html><head><link rel=\"manifest\" href=\"app.webmanifest\"></head><body style=\"margin: 0\">{boxes}</body></html>")).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_app(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default()), true).unwrap();
    let view = &mut opened.view;
    draw_the_buttons(view);
    draw(view);
    assert_eq!(view.app_regions().len(), 1000);
    let app = view.app_window.clone().unwrap();
    let regions = app.title_regions(view);
    assert_eq!(regions.len(), lilyframe_host::app_window::MAX_TITLE_REGIONS + 3);
    assert_eq!(regions[regions.len() - 3..].iter().map(|r| r.kind).collect::<Vec<_>>(), [2, 3, 4]);
    std::fs::remove_dir_all(&dir).ok();
}

/// A host that cannot have the system hit-test the page's title bar (no such engine, not on Windows) shows an app asking
/// for the overlay as a standalone one: no title bar area for the page, no buttons drawn, the window keeping its own.
#[test]
fn without_a_hit_tested_title_bar_an_app_is_a_standalone_one() {
    let (dir, folder) = site(r##"{"name":"App","display":"standalone","display_override":["window-controls-overlay"]}"##);
    let mut opened = lilyframe_host::open_app(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default()), false).unwrap();
    let view = &mut opened.view;
    let app = view.app_window.clone().expect("an app window");
    assert_eq!((app.display_mode(), app.controls), ("standalone", None));
    draw(view);
    assert_eq!(view.app_regions()[0].rect.h, 35.0);
    assert!(app.title_regions(view).is_empty() && app.buttons(800.0).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

/// A world that only answers the bridge's calls (no JS): enough for the host's own side of the user's keys.
#[derive(Default)]
struct QuietWorld;

impl lilyframe_host::scripts::JsWorld for QuietWorld {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

/// The paste keys, as the host gives them to the page, let it read the clipboard once: Ctrl+V (Cmd+V on macOS) by its
/// letter or by its place (KeyV: a Cyrillic layout types "м" there), Shift+Insert; another key does not.
#[test]
fn the_paste_keys_let_the_page_read_the_clipboard_once_whatever_the_layout() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-paste-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><html><body><p>x</p></body></html>").unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default())).unwrap();
    let view = &mut opened.view;
    draw(view);
    let dom = lilyframe_host::scripts::Dom {
        href: "file:///index.html".into(),
        document: r##"{"i":0,"t":"#document","a":{},"c":[]}"##.into(),
        map: vec![],
        sources: Default::default(),
    };
    let mut world = QuietWorld;
    let mut scripts = lilyframe_host::scripts::Scripts::start(&mut world, view, &dom, &[], (800.0, 600.0));
    let command = if cfg!(target_os = "macos") { 8 } else { 2 };
    fn key<'a>(key: &'a str, code: &'a str, mods: i32) -> lilyframe_host::scripts::KeyInput<'a> {
        lilyframe_host::scripts::KeyInput { kind: "keydown", key, code, key_code: 86, repeat: false, mods }
    }
    let _ = lilyframe_host::scripts::take_paste_gesture();
    scripts.key_event(&mut world, view, &key("v", "KeyV", command));
    assert!(lilyframe_host::scripts::take_paste_gesture());
    assert!(!lilyframe_host::scripts::take_paste_gesture());
    scripts.key_event(&mut world, view, &key("\u{43C}", "KeyV", command));
    assert!(lilyframe_host::scripts::take_paste_gesture(), "Ctrl+V on a Cyrillic layout");
    scripts.key_event(&mut world, view, &key("Insert", "Insert", 1));
    assert!(lilyframe_host::scripts::take_paste_gesture(), "Shift+Insert");
    scripts.key_event(&mut world, view, &key("v", "KeyV", 0));
    scripts.key_event(&mut world, view, &key("c", "KeyC", command));
    assert!(!lilyframe_host::scripts::take_paste_gesture(), "V alone, Ctrl+C");
    std::fs::remove_dir_all(&dir).ok();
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

/// The ground under the window's buttons follows the theme colour a script sets (VS Code sets it from its theme, and
/// dims it under a modal editor's backdrop): changed, it is the new colour at the next frame; removed, the manifest's.
#[test]
fn the_theme_colour_a_script_changes_is_the_ground_under_the_buttons() {
    let (dir, folder) = site(r##"{"name":"App","display":"standalone","display_override":["window-controls-overlay"],"theme_color":"#ffffff"}"##);
    let mut opened = lilyframe_host::open_app(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default()), true).unwrap();
    let dom = opened.dom.take().expect("the page's DOM for its scripts");
    let live = opened.live.take();
    // The bridge's ids of the page's <head> and <meta name="theme-color">.
    let id_of = |tag: &str| -> i64 {
        let at = dom.document.find(&format!(r#""t":"{tag}""#)).expect("the element in the document");
        let before = &dom.document[..at];
        before[before.rfind(r#""i":"#).unwrap() + 4..].trim_end_matches(',').parse().expect("its id")
    };
    let (head, meta) = (id_of("head"), id_of("meta"));
    let view = &mut opened.view;
    draw_the_buttons(view);
    draw(view);
    let controls = view.app_window.as_ref().and_then(|a| a.controls).expect("the overlay");
    let ground = |list: &DrawList, rgba: u32| list.items.iter().any(|i| i.rgba == rgba && i.rect.x == 800.0 - controls.right && i.rect.w == controls.right);
    let mut world = RecordsWorld::default();
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, view, &dom, &[], (800.0, 600.0), live);
    assert_eq!(view.app_window.as_ref().unwrap().theme_color, Some(0x1F1F_1FFF));
    // A script sets the meta's content (metaElement.content = '#336699').
    world.records = Some(format!(r##"[{{"o":"attr","i":{meta},"n":"content","v":"#336699"}}]"##));
    scripts.frame(&mut world, view);
    assert_eq!(view.app_window.as_ref().unwrap().theme_color, Some(0x3366_99FF));
    assert!(ground(&draw(view), 0x3366_99FF), "the new colour under the buttons");
    // Dimmed by half with black, as VS Code's modal backdrop: rgb() taken too.
    world.records = Some(format!(r##"[{{"o":"attr","i":{meta},"n":"content","v":"rgb(25, 51, 76)"}}]"##));
    scripts.frame(&mut world, view);
    assert!(ground(&draw(view), 0x1933_4CFF), "the dimmed colour under the buttons");
    // A script removes it: the manifest's theme colour.
    world.records = Some(format!(r##"[{{"o":"remove","p":{head},"i":{meta}}}]"##));
    scripts.frame(&mut world, view);
    assert_eq!(view.app_window.as_ref().unwrap().theme_color, None);
    assert!(ground(&draw(view), 0xFFFF_FFFF), "the manifest's colour once the page's is gone");
    std::fs::remove_dir_all(&dir).ok();
}

/// An app whose page and manifest give no theme colour: its frame is the system theme's, and follows the theme as it
/// changes (as Edge's), not a white frame beside a dark page. A theme colour the page gives later is over it.
#[test]
fn an_apps_frame_without_a_theme_colour_follows_the_systems_scheme() {
    use lilyframe_host::app_window::{DARK_FRAME, LIGHT_FRAME};
    let (dir, folder) = site(r#"{"display_override":["window-controls-overlay"]}"#);
    std::fs::write(dir.join("index.html"), PAGE.replace(r##"<meta name="theme-color" content="#1f1f1f">"##, "")).unwrap();
    let mut opened = lilyframe_host::open_app(&folder, "index.html", 800.0, 600.0, Some(ViewOptions::default()), true).unwrap();
    let view = &mut opened.view;
    let dark = lilyframe_compiler_dark();
    let frame = |view: &View| view.app_window.as_ref().expect("an app window").frame_rgba();
    assert_eq!(view.app_window.as_ref().unwrap().theme_color, None);
    assert_eq!(frame(view), if dark { DARK_FRAME } else { LIGHT_FRAME }, "the machine's scheme at first");
    view.set_color_scheme(!dark);
    assert_eq!(frame(view), if dark { LIGHT_FRAME } else { DARK_FRAME });
    // Drawn so where the host draws the buttons (Windows): the overlay's ground in the scheme's frame.
    let list = draw(view);
    let app = view.app_window.clone().unwrap();
    if let Some(c) = app.controls.filter(|c| c.drawn) {
        assert!(list.items.iter().any(|i| i.rgba == app.frame_rgba() && i.rect.x == 800.0 - c.right), "no overlay ground");
    }
    view.set_color_scheme(dark);
    assert_eq!(frame(view), if dark { DARK_FRAME } else { LIGHT_FRAME });
    view.app_window.as_mut().unwrap().theme_color = Some(0x3366_99FF);
    assert_eq!(frame(view), 0x3366_99FF);
    std::fs::remove_dir_all(&dir).ok();
}
