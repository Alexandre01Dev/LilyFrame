//! A text restyled into a face its page did not use when it was compiled: measured and drawn in that face's file, not
//! in the page's font. The bundle lists only the faces the page used then; a restyle that patched a kept text or strut
//! into another face (a class a script took off or put on, compiled in place, `DomRestructured::InPlace`; a state such
//! as the colour scheme) made that face's font from the page's own file, Times New Roman. So `p { font-family:
//! monospace } p.x { font-family: inherit }` with `.x` taken off drew the initial serif (lily-electron's open item 11).
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View, ViewOptions};

/// A host that keeps the fonts the page last said it draws with.
#[derive(Default)]
struct FontsHost {
    fonts: Vec<(String, f32)>,
}

impl Textures for FontsHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FontsHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph {
            texture: 7,
            width: 8.0,
            height: 11.0,
            bearing_x: 0.0,
            bearing_y: 11.0,
            uv: Rect::new(0.0, 0.0, 1.0, 1.0),
        })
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
    fn fonts_in_use(&mut self, fonts: &[(String, f32)]) {
        self.fonts = fonts.to_vec();
        self.fonts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    }
}

type Fonts = Vec<(String, f32)>;

/// The page's fonts once drawn: each font file with the size its glyphs are asked at.
fn fonts(view: &mut View, host: &mut FontsHost) -> Fonts {
    let mut list = DrawList::new();
    view.frame(host, &mut list, Rect::new(0.0, 0.0, 600.0, 200.0), 1.0).expect("a frame");
    host.fonts.clone()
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

/// The reproduction's rules (`froglight-restyle-type-selector-font-repro.html`), then a class and a colour scheme that
/// name faces the page does not use at first.
const CSS: &str = "body { font: 20px -apple-system, system-ui, sans-serif; padding: 20px }
output { display: block; font-family: ui-monospace, Menlo, monospace } output.x { font-family: inherit }
p { font-family: ui-monospace, Menlo, monospace } p.x { font-family: inherit }
.mono { font-family: monospace }
@media (prefers-color-scheme: dark) { .scheme { font-family: monospace } }
@media (prefers-color-scheme: light) { .scheme { font-family: serif } }";

/// The page with this body, opened from a folder of its own (`name`), and the folder.
fn open(name: &str, body: &str) -> (std::path::PathBuf, lilyframe_host::Opened) {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-restyled-faces-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = format!("<!doctype html><html><head><style>{CSS}</style></head><body>{body}</body></html>");
    std::fs::write(dir.join("index.html"), page).unwrap();
    let opened =
        lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 600.0, 200.0, Some(ViewOptions::default())).unwrap();
    (dir, opened)
}

/// The fonts of a page with `reference` for its body, compiled so from the start.
fn compiled(name: &str, reference: &str) -> Fonts {
    let (dir, mut opened) = open(&format!("{name}-compiled"), reference);
    let fonts = fonts(&mut opened.view, &mut FontsHost::default());
    std::fs::remove_dir_all(&dir).ok();
    fonts
}

/// The fonts of `body` before and after its element `#target` has `class` (None: taken off) as a script sets it.
fn before_and_after_class(name: &str, body: &str, class: Option<&str>) -> (Fonts, Fonts) {
    let (dir, mut opened) = open(name, body);
    let dom = opened.dom.take().expect("the page's DOM for its scripts");
    let live = opened.live.take();
    // The target's id for the bridge: the last one given before its `id` attribute.
    let at = dom.document.find(r#""id":"target""#).expect("the target in the document");
    let before = &dom.document[..at];
    let from = before.rfind(r#""i":"#).unwrap() + 4;
    let target: i64 = before[from..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("its id");
    let view = &mut opened.view;
    let mut host = FontsHost::default();
    let first = fonts(view, &mut host);
    let mut world = RecordsWorld::default();
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, view, &dom, &[], (600.0, 200.0), live);
    world.records = Some(match class {
        Some(c) => format!(r#"[{{"o":"attr","i":{target},"n":"class","v":"{c}"}}]"#),
        None => format!(r#"[{{"o":"attr","i":{target},"n":"class"}}]"#),
    });
    scripts.frame(&mut world, view);
    let after = fonts(view, &mut host);
    std::fs::remove_dir_all(&dir).ok();
    (first, after)
}

/// Fails unless `after` is `compiled`; skipped (said so) when the machine draws the faces before and after in one file.
fn check(name: &str, first: &Fonts, after: &Fonts, compiled: &Fonts) {
    if first == compiled {
        eprintln!("skipped ({name}): this machine draws both faces in one file ({first:?})");
        return;
    }
    assert_eq!(after, compiled, "{name}: the fonts once restyled are those of the page compiled so (before: {first:?})");
}

#[test]
fn a_class_taken_off_draws_the_text_in_the_face_its_rule_overrode() {
    // The reproduction's two elements: `.x { font-family: inherit }` over a type selector's family, `.x` taken off.
    for (name, tag) in [("p", "p"), ("output", "output")] {
        let text = format!("{tag} / {tag}.x, .x removed");
        let (first, after) = before_and_after_class(name, &format!("<{tag} id=target class=x>{text}</{tag}>"), None);
        check(name, &first, &after, &compiled(name, &format!("<{tag} id=target>{text}</{tag}>")));
    }
}

#[test]
fn a_class_put_on_draws_the_text_in_the_face_it_names() {
    let (first, after) = before_and_after_class("mono", "<div id=target>monospace once restyled</div>", Some("mono"));
    check("mono", &first, &after, &compiled("mono", "<div id=target class=mono>monospace once restyled</div>"));
}

#[test]
fn a_colour_scheme_draws_the_text_in_the_face_its_media_rule_names() {
    let (dir, mut opened) = open("scheme", "<div class=scheme>serif when light, monospace when dark</div>");
    let dark = opened.live.as_ref().expect("a page compiled in the process").color_scheme_dark();
    let mut host = FontsHost::default();
    let first = fonts(&mut opened.view, &mut host);
    opened.view.set_color_scheme(!dark);
    let after = fonts(&mut opened.view, &mut host);
    std::fs::remove_dir_all(&dir).ok();
    let family = if dark { "serif" } else { "monospace" };
    let reference = format!("<div class=scheme style='font-family: {family}'>serif when light, monospace when dark</div>");
    check("scheme", &first, &after, &compiled("scheme", &reference));
}
