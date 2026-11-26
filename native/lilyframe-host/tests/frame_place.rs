//! Where an iframe's page is shown in the top page (`View::frame_place`, the scripts' `frame`): what its observers with
//! the implicit root see through, as Edge 158 has it (the top page's viewport is their root). Measured in Edge on this
//! page: an iframe 400 × 300 with a 5 px border, 100 px into a scrolling box of the page, in an 800 × 450 window. Laid
//! out by the real core; needs Windows' fonts (skipped elsewhere).

use std::cell::Cell;
use std::rc::Rc;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scripts::JsWorld;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{FramePlace, Glyph, Host, ImageTexture, View};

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

const PAGE: &str = r#"<!doctype html><html><head><style>
  body { margin: 0; }
  #box { position: absolute; left: 50px; top: 300px; width: 450px; height: 200px; overflow: auto; }
  #f { display: block; width: 400px; height: 300px; border: 5px solid #333; margin-top: 100px; }
</style></head><body>
<div style="height: 3000px"></div>
<div id="box"><iframe id="f" src="child.html"></iframe><div style="height: 600px"></div></div>
<iframe id="far" src="child.html" style="position: absolute; left: 0; top: 2000px; width: 300px; height: 150px; border: 0"></iframe>
<div style="position: absolute; left: 600px; top: 0; transform: translate(10px, 20px) scale(0.5)"><iframe id="moved" src="child.html" style="display: block; width: 100px; height: 100px; border: 0"></iframe></div>
<div style="position: absolute; left: 600px; top: 100px; transform: translate(10px, 20px) rotate(90deg)"><iframe id="turned" src="child.html" style="display: block; width: 100px; height: 50px; border: 0"></iframe></div>
<div style="position: absolute; left: 600px; top: 200px; width: 150px; height: 50px; overflow: hidden"><div style="margin-top: 100px; height: 100px; overflow: hidden"><iframe id="hidden" src="child.html" style="display: block; width: 100px; height: 100px; border: 0"></iframe></div></div>
<iframe id="boxed" sandbox="allow-scripts" src="outer.html" style="position: absolute; left: 600px; top: 300px; width: 150px; height: 120px; border: 0"></iframe>
<iframe id="farboxed" sandbox src="child.html" style="position: absolute; left: 0; top: 2400px; width: 300px; height: 150px; border: 0"></iframe>
<iframe id="open" src="outer.html" style="position: absolute; left: 0; top: 100px; width: 150px; height: 120px; border: 0"></iframe>
</body></html>"#;

/// A page with an iframe of its own (in a frame, its page is opened from a bundle, whose attributes the host cannot read).
const OUTER: &str = r#"<!doctype html><html><body style="margin: 0"><iframe id="inner" src="child.html" style="display: block; width: 100px; height: 80px; border: 0"></iframe></body></html>"#;

const CHILD: &str = r#"<!doctype html><html><body style="margin: 0"><div style="height: 1200px; background: #9cf"></div></body></html>"#;

fn draw(view: &mut View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 450.0), 1.0).expect("a frame");
}

fn node(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// The frame's place, as [origin x, y, visible left, top, right, bottom] (None: out of sight).
fn place(view: &View, f: usize) -> (f32, f32, Option<(f32, f32, f32, f32)>) {
    let frame = view.iframe_view(f).unwrap_or_else(|| panic!("no view for the frame: {:?}", view.iframe_error(f)));
    assert!(!frame.frame_withheld, "a frame without sandbox is told its place");
    let p: FramePlace = frame.frame_place.expect("the frame placed");
    assert_eq!(p.top, Rect::new(0.0, 0.0, 800.0, 450.0), "the top page's viewport");
    (p.origin.0, p.origin.1, p.visible.map(|v| (v.x, v.y, v.right(), v.bottom())))
}

#[test]
fn an_iframes_page_is_placed_where_the_top_page_shows_it() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-frame-place-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    std::fs::write(dir.join("child.html"), CHILD).unwrap();
    std::fs::write(dir.join("outer.html"), OUTER).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 450.0, None).unwrap();
    let view = &mut opened.view;
    // Its iframes' pages in its site's folder (given by the host, as FrogLight gives it: never taken from the page).
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder.clone() });
    draw(view);
    // A frame far below the window (loaded as Edge loads it, never drawn): placed from the frame it is loaded in, before
    // its scripts first run, nothing of it showing; its own viewport never taken for the top one.
    assert_eq!(place(view, node(view, "far")), (0.0, 2000.0, None));
    draw(view);
    // A `sandbox` iframe (with allow-scripts, without allow-same-origin: an opaque origin), drawn or far below: told
    // nothing of the page around it, no place, nor the top viewport. Nor are the frames within it (here its page's own
    // iframe, which has no sandbox).
    for id in ["boxed", "farboxed"] {
        let frame = view.iframe_view(node(view, id)).unwrap_or_else(|| panic!("no view for #{id}"));
        assert!(frame.frame_withheld && frame.frame_place.is_none(), "#{id}: {:?}", frame.frame_place);
    }
    let inner_of = |view: &View, outer: &str| {
        let outer = view.iframe_view(node(view, outer)).unwrap_or_else(|| panic!("no view for #{outer}"));
        let inner = outer.page.nodes.iter().position(|n| n.name.as_deref() == Some("inner")).expect("#inner");
        let inner = outer.iframe_view(inner).unwrap_or_else(|| panic!("no view for #inner: {:?}", outer.iframe_error(inner)));
        (inner.frame_withheld, inner.frame_place.is_none())
    };
    assert_eq!(inner_of(view, "boxed"), (true, true));
    // The same page in a frame without sandbox: placed, and its own iframe too.
    assert_eq!(place(view, node(view, "open")), (0.0, 100.0, Some((0.0, 100.0, 150.0, 220.0))));
    assert_eq!(inner_of(view, "open"), (false, false));
    let (b, f) = (node(view, "box"), node(view, "f"));
    assert!(view.frame_place.is_none(), "the top page is no frame's");
    // One in a box translated and scaled about its centre: where they put it (its page drawn at half its size there).
    assert_eq!(place(view, node(view, "moved")), (635.0, 45.0, Some((635.0, 45.0, 685.0, 95.0))));
    // One in a box translated and turned a quarter about its centre (drawn through a matrix): the bounds of where it
    // lands, the top viewport where it was.
    assert_eq!(place(view, node(view, "turned")), (635.0, 95.0, Some((635.0, 95.0, 685.0, 195.0))));
    // One in a box (300 to 400) that its own box (200 to 250) clips away: nothing, though the clip the draw list makes
    // of the two (clamped to no height at 300) touches it.
    assert_eq!(place(view, node(view, "hidden")), (600.0, 300.0, None));
    // At the start (Edge: the frame's border box at 50, 400): its content at 55, 405, the window's bottom showing its
    // top 45 px.
    assert_eq!(place(view, f), (55.0, 405.0, Some((55.0, 405.0, 455.0, 450.0))));
    // The page scrolled 150 and the box 120 (Edge: the border box at 50, 130): content at 55, 135, the box (150 to
    // 350 in the window) showing 150 to 350 of it.
    view.set_scroll_y(150.0);
    view.doc.scroll(b, 0.0, 120.0).unwrap();
    draw(view);
    assert_eq!(place(view, f), (55.0, 135.0, Some((55.0, 150.0, 455.0, 350.0))));
    // The box scrolled to its end (the frame above its scrollport): nothing of the frame shows.
    view.doc.scroll(b, 0.0, 1000.0).unwrap();
    draw(view);
    assert_eq!(place(view, f).2, None);
    // The page drawn under a translation (as an iframe's page is, under the transformations around its iframe): its
    // frames measured where the draw list puts them, the top viewport with them. The turned one (95 to 195 in the page,
    // scrolled 150) moved by 5, 7, showing its 7 to 52.
    let mut list = DrawList::new();
    list.push_matrix([1.0, 0.0, 0.0, 1.0, 5.0, 7.0]);
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 450.0), 1.0).expect("a frame");
    let p = view.iframe_view(node(view, "turned")).and_then(|v| v.frame_place).expect("the frame placed");
    assert_eq!(p, FramePlace { origin: (640.0, -48.0), visible: Some(Rect::new(640.0, 7.0, 50.0, 45.0)), top: Rect::new(5.0, 7.0, 800.0, 450.0) });

    // The frame's scripts read it in the top page (`frame`): [origin, visible, the top viewport], from the top
    // viewport's corner (here 10, 20 on screen); none for the top page.
    let mut world = AskWorld::default();
    let frame_view = view.iframe_view_mut(f).expect("the frame's view");
    frame_view.frame_place = Some(FramePlace { origin: (65.0, 155.0), visible: Some(Rect::new(65.0, 170.0, 400.0, 200.0)), top: Rect::new(10.0, 20.0, 800.0, 450.0) });
    let mut scripts = lilyframe_host::scripts::Scripts::start(&mut world, frame_view, &dom(), &[], (400.0, 300.0));
    scripts.call_function(&mut world, frame_view, "host.frame", "");
    frame_view.frame_place = Some(FramePlace { origin: (55.0, 900.0), visible: None, top: Rect::new(0.0, 0.0, 800.0, 450.0) });
    scripts.call_function(&mut world, frame_view, "host.frame", "");
    frame_view.frame_place = None;
    scripts.call_function(&mut world, frame_view, "host.frame", "");
    // Told nothing (a `sandbox` iframe's page): `[]`, whatever place it would have.
    frame_view.frame_withheld = true;
    frame_view.frame_place = Some(FramePlace { origin: (55.0, 135.0), visible: None, top: Rect::new(0.0, 0.0, 800.0, 450.0) });
    scripts.call_function(&mut world, frame_view, "host.frame", "");
    assert_eq!(world.answers, ["[55,135,55,150,455,350,800,450]", "[55,900,0,0,-1,-1,800,450]", "", "[]"]);

    // The same page from a bundle file, whose iframe records do not say `sandbox` yet: every frame told nothing (closed
    // until the record says it).
    let mut site = lilyframe_host::live::LiveSite::open(&folder, "index.html", 800.0, 450.0).unwrap();
    let mut bundle = site.compile().unwrap();
    assert!(bundle.sandboxed.as_ref().is_some_and(|s| s.len() == 2), "compiled here: #boxed and #farboxed");
    bundle.sandboxed = None;
    let mut from_file = lilyframe_host::open_bundle(bundle, None).unwrap();
    let view = &mut from_file.view;
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder.clone() });
    draw(view);
    draw(view);
    for id in ["f", "open", "boxed"] {
        let frame = view.iframe_view(node(view, id)).unwrap_or_else(|| panic!("no view for #{id}"));
        assert!(frame.frame_withheld && frame.frame_place.is_none(), "#{id} from a bundle file");
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// A JS world that asks the host an operation as the bridge does (`host.<op>`), keeping the answers.
#[derive(Default)]
struct AskWorld {
    answers: Vec<String>,
}

impl lilyframe_host::scripts::JsWorld for AskWorld {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        if let Some(op) = name.strip_prefix("host.") {
            self.answers.push(lilyframe_host::scripts::host_op(op, arg).unwrap_or_default());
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

fn dom() -> lilyframe_host::scripts::Dom {
    lilyframe_host::scripts::Dom {
        href: "file:///child.html".into(),
        document: r##"{"i":0,"t":"#document","a":{},"c":[]}"##.into(),
        map: vec![],
        sources: Default::default(),
    }
}

/// A frame's world that counts how often the host told it the page was laid out or placed again (`__lily_relaid`).
#[derive(Clone, Default)]
struct RelaidWorld {
    relaid: Rc<Cell<u32>>,
}

impl JsWorld for RelaidWorld {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if name == "__lily_relaid" {
            self.relaid.set(self.relaid.get() + 1);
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

#[test]
fn a_frame_just_out_of_the_window_goes_on_and_hears_it_is_out_of_sight() {
    // The paint reaches what is within its margin of the window (128 px) without drawing it: a frame scrolled just above
    // the window is neither drawn nor undrawn, and its scripts still run, told its place changed (Edge 158 tells its
    // observers it went out of sight).
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    const EDGE: &str = r#"<!doctype html><html><body style="margin: 0"><div style="height: 3000px"></div>
<iframe id="e" src="child.html" style="position: absolute; left: 0; top: 100px; width: 200px; height: 100px; border: 0"></iframe>
</body></html>"#;
    const SCRIPTED: &str = r#"<!doctype html><html><body style="margin: 0"><div style="height: 300px"></div><script>var seen = 0;</script></body></html>"#;
    let dir = std::env::temp_dir().join(format!("lilyframe-host-frame-edge-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), EDGE).unwrap();
    std::fs::write(dir.join("child.html"), SCRIPTED).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 450.0, None).unwrap();
    let view = &mut opened.view;
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder.clone() });
    let world = RelaidWorld::default();
    let relaid = world.relaid.clone();
    view.worlds = Some(Rc::new(move || Some(Box::new(world.clone()) as Box<dyn JsWorld>)));
    draw(view);
    draw(view);
    let e = node(view, "e");
    assert_eq!(place(view, e), (0.0, 100.0, Some((0.0, 100.0, 200.0, 200.0))));
    let before = relaid.get();
    assert!(before >= 1, "its scripts run");
    // Scrolled 250: the frame from -150 to -50, within the paint's margin.
    view.set_scroll_y(250.0);
    draw(view);
    draw(view);
    assert_eq!(place(view, e), (0.0, -150.0, None));
    assert_eq!(relaid.get(), before + 1, "told once that it moved out of sight");
    std::fs::remove_dir_all(&dir).ok();
}

/// A top page's world whose scripts make the given changes, one batch per frame after their run (popped from the end).
struct Changes {
    batches: Vec<String>,
    ran: bool,
}

impl JsWorld for Changes {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if name == "__lily_run" {
            self.ran = true;
        }
        Ok(if name == "__lily_mutations" && self.ran { self.batches.pop().unwrap_or_else(|| "[]".into()) } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

/// The JS id of the element whose JSON holds `needle`.
fn js_id(doc: &str, needle: &str) -> i64 {
    let at = doc.find(needle).unwrap_or_else(|| panic!("no {needle}"));
    let start = doc[..at].rfind("{\"i\":").unwrap();
    doc[start + 5..].split(|c: char| !c.is_ascii_digit() && c != '-').next().unwrap().parse().unwrap()
}

#[test]
fn a_sandboxed_iframe_stays_told_nothing_when_the_pages_tree_changes() {
    // Audit N1 of step 4 (its probe H3): the page's iframes with a sandbox are known by node place, and a tree change
    // moves the places. The page's scripts insert a sandboxed iframe before a plain one (taking its old place), then a node before a kept
    // sandboxed one, then set `sandbox` and a new `src` on a plain one (a new navigation, sandboxed), then remove `sandbox`
    // from a kept one (Chromium keeps a frame's sandbox until it navigates); a lazy sandboxed one is reached last.
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    const S: &str = "display: block; width: 300px; height: 40px; border: 0";
    let page = format!(
        r#"<!doctype html><html><body style="margin: 0"><div id="top" style="height: 10px"></div>
<iframe id="a" sandbox="allow-scripts" src="child.html" style="{S}"></iframe>
<iframe id="b" src="child.html" style="{S}"></iframe>
<iframe id="c" src="child.html" style="{S}"></iframe>
<iframe id="lazybox" sandbox="allow-scripts" loading="lazy" src="child.html" style="position: absolute; top: 3000px; {S}"></iframe>
<div style="height: 4000px"></div><script>var x = 1;</script></body></html>"#
    );
    let dir = std::env::temp_dir().join(format!("lilyframe-host-frame-rebase-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (file, text) in [("index.html", page.as_str()), ("child.html", CHILD), ("child2.html", CHILD)] {
        std::fs::write(dir.join(file), text).unwrap();
    }
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 450.0, None).unwrap();
    opened.view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder.clone() });
    let dom = opened.dom.clone().expect("a DOM");
    let live = opened.live.take();
    let doc = &dom.document;
    let (body, top, a, b, c) = (js_id(doc, "\"t\":\"body\""), js_id(doc, "\"id\":\"top\""), js_id(doc, "\"id\":\"a\""), js_id(doc, "\"id\":\"b\""), js_id(doc, "\"id\":\"c\""));
    let batches = vec![
        format!(r#"[{{"o":"attr","i":{a},"n":"sandbox","v":null}}]"#),
        format!(r#"[{{"o":"attr","i":{c},"n":"sandbox","v":"allow-scripts"}},{{"o":"attr","i":{c},"n":"src","v":"child2.html"}}]"#),
        format!(r#"[{{"o":"insert","p":{body},"b":{top},"n":{{"i":901,"t":"div","a":{{"style":"height: 3px"}},"c":[]}}}}]"#),
        format!(r#"[{{"o":"insert","p":{body},"b":{b},"n":{{"i":900,"t":"iframe","a":{{"id":"new","sandbox":"allow-scripts","src":"child.html","style":"{S}"}},"c":[]}}}}]"#),
    ];
    let mut world = Changes { batches, ran: false };
    let view = &mut opened.view;
    draw(view);
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, view, &dom, &[], (800.0, 450.0), live);
    // Whether each frame is told nothing (None: no frame yet).
    let withheld = |view: &View, id: &str| {
        let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id))?;
        view.iframe_view(n).map(|f| (f.frame_withheld, f.frame_place.is_some()))
    };
    draw(view);
    draw(view);
    let told_nothing = Some((true, false));
    let placed = Some((false, true));
    assert_eq!(["a", "b", "c", "lazybox"].map(|id| withheld(view, id)), [told_nothing, placed, placed, None], "at the start");
    // Each step: the sandboxed frames told nothing; #b, kept and plain, still placed. #c, plain until step 3, comes out
    // of the tree change as a new node (its frame started again): not known, so told nothing too, closed until the
    // iframe's record says it (the compilers' opaque-origin bit) — not asserted before step 3.
    for (step, c_sandboxed) in [
        ("a sandboxed iframe inserted", false),
        ("a div inserted before them", false),
        ("sandbox and a new src set on #c", true),
        ("sandbox removed from #a", true),
    ] {
        scripts.frame(&mut world, view);
        for _ in 0..3 {
            draw(view);
        }
        let known = ["new", "a", "b", "c"].map(|id| view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).map(|n| (n, view.page.iframe_sandboxed(n))));
        let now = ["new", "a", "b", "c"].map(|id| withheld(view, id));
        assert_eq!(now[..3], [told_nothing, told_nothing, placed], "{step}: nodes and sandbox known {known:?}");
        if c_sandboxed {
            assert_eq!(now[3], told_nothing, "{step}: #c sandboxed, its page another");
        }
    }
    view.set_scroll_y(2800.0);
    for _ in 0..3 {
        draw(view);
    }
    assert_eq!(withheld(view, "lazybox"), told_nothing, "the lazy one, reached after the tree changed");
    std::fs::remove_dir_all(&dir).ok();
}
