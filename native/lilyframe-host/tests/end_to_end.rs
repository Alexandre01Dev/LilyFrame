//! A page written as a bundle here (no .NET), opened, laid out by the core and drawn by a view with a host that only
//! counts: what FrogLight runs, without a window. Needs Arial (Windows' or macOS's; skipped elsewhere).

use std::collections::HashMap;

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::scroll::ScrollBehavior;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::style::{Length, Style};
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};
use lilyframe_host::{Pointer, PointerKind, keys};

const ARIAL: &str = if cfg!(target_os = "macos") { "/System/Library/Fonts/Supplemental/Arial.ttf" } else { "C:/Windows/Fonts/arial.ttf" };

fn block(rgba: u32) -> Style {
    let mut s = Style::default();
    s.set_u32(0, 1); // display block
    s.set_u32(16, 4); // align-items stretch
    s.set_u32(24, 3); // align-content stretch
    s.set_u32(28, 2); // position static
    s.set_f64(56, 1.0); // shrink
    for at in [184, 200, 216, 232, 248, 264, 280, 296, 312, 328] {
        s.set_length(at, Length::Points(0.0)); // gaps, padding, margin
    }
    s.set_rgba(rgba);
    s
}

fn prop(out: &mut Vec<(u16, Vec<u8>)>, tag: u16, bytes: Vec<u8>) {
    out.push((tag, bytes));
}

fn str_bytes(s: &str) -> Vec<u8> {
    let mut v = (s.len() as i32).to_le_bytes().to_vec();
    v.extend_from_slice(s.as_bytes());
    v
}

fn text_style(size: f64, rgba: u32) -> Vec<u8> {
    let mut v = size.to_le_bytes().to_vec();
    v.extend_from_slice(&rgba.to_le_bytes());
    v.extend_from_slice(&0f64.to_le_bytes());
    v.extend_from_slice(&0f64.to_le_bytes());
    v.push(0);
    v.extend(str_bytes(""));
    v
}

fn record(props: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut v = (props.len() as u16).to_le_bytes().to_vec();
    for (tag, bytes) in props {
        v.extend_from_slice(&tag.to_le_bytes());
        v.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        v.extend_from_slice(bytes);
    }
    v
}

struct Node {
    parent: i32,
    props: Vec<(u16, Vec<u8>)>,
}

fn box_node(parent: i32, style: Style, name: Option<&str>, extra: Vec<(u16, Vec<u8>)>) -> Node {
    let mut props = Vec::new();
    prop(&mut props, 1, style.0.to_vec());
    prop(&mut props, 5, 2u32.to_le_bytes().to_vec()); // selectable
    if let Some(n) = name {
        prop(&mut props, 21, n.as_bytes().to_vec());
    }
    props.extend(extra);
    Node { parent, props }
}

fn text_node(parent: i32, text: &str) -> Node {
    let mut s = block(0);
    s.set_u32(0, 4); // inline
    let mut props = Vec::new();
    prop(&mut props, 1, s.0.to_vec());
    prop(&mut props, 2, text.as_bytes().to_vec());
    prop(&mut props, 3, text_style(16.0, 0x000000FF));
    prop(&mut props, 5, 2u32.to_le_bytes().to_vec());
    Node { parent, props }
}

fn section(out: &mut Vec<u8>, tag: &[u8; 4], body: Vec<u8>) {
    out.extend_from_slice(tag);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(body.len() as u64).to_le_bytes());
    out.extend(body);
}

/// A bundle: nodes, and states as (hover map entries: node -> delta) with deltas as (node, record) lists.
fn bundle(nodes: &[Node], deltas: &[Vec<(i32, Vec<u8>)>], hover: &[(usize, i32)]) -> Vec<u8> {
    let mut out = b"LFBUNDLE".to_vec();
    out.extend_from_slice(&6u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let mut meta = 2i32.to_le_bytes().to_vec();
    for (k, v) in [("states", "1"), ("viewport.width", "400")] {
        meta.extend(str_bytes(k));
        meta.extend(str_bytes(v));
    }
    section(&mut out, b"META", meta);
    let mut faces = 1i32.to_le_bytes().to_vec();
    faces.extend(str_bytes(""));
    faces.extend(str_bytes(ARIAL));
    section(&mut out, b"FACE", faces);
    let mut body = (nodes.len() as i32).to_le_bytes().to_vec();
    for n in nodes {
        body.extend_from_slice(&n.parent.to_le_bytes());
        body.extend(record(&n.props));
    }
    section(&mut out, b"NODE", body);
    let mut stat = (deltas.len() as i32).to_le_bytes().to_vec();
    for d in deltas {
        stat.extend_from_slice(&(d.len() as i32).to_le_bytes());
        for (node, rec) in d {
            stat.extend_from_slice(&node.to_le_bytes());
            stat.extend_from_slice(rec);
        }
    }
    for map in 0..4 {
        stat.extend_from_slice(&(nodes.len() as i32).to_le_bytes());
        for i in 0..nodes.len() {
            let d = if map == 0 { hover.iter().find(|h| h.0 == i).map(|h| h.1).unwrap_or(-1) } else { -1 };
            stat.extend_from_slice(&d.to_le_bytes());
        }
    }
    section(&mut out, b"STAT", stat);
    // One script's bytecode envelope (the JS bridge's format), and one that is not ours.
    let mut jsbc = 2i32.to_le_bytes().to_vec();
    for (source, payload, tamper) in [("document.title = 'x'", b"\x02code".as_slice(), false), ("y()", b"zz".as_slice(), true)] {
        let mut e = b"LFJSBC\0\x01".to_vec();
        e.extend_from_slice(&0u32.to_le_bytes());
        e.extend_from_slice(b"0.18.0\0\0\0\0\0\0\0\0\0\0");
        e.extend_from_slice(&lilyframe_host::bytecode::fnv1a64(source.as_bytes()).to_le_bytes());
        e.extend_from_slice(&lilyframe_host::bytecode::fnv1a64(payload).to_le_bytes());
        e.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        e.extend_from_slice(payload);
        if tamper {
            *e.last_mut().unwrap() ^= 0x40;
        }
        jsbc.extend_from_slice(&lilyframe_host::bytecode::fnv1a64(source.as_bytes()).to_le_bytes());
        jsbc.extend_from_slice(&(e.len() as i32).to_le_bytes());
        jsbc.extend(e);
    }
    section(&mut out, b"JSBC", jsbc);
    out.extend_from_slice(b"END\0");
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out
}

#[derive(Default)]
struct FakeHost {
    clipboard: String,
    textures: u32,
}

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        self.textures += 1;
        self.textures
    }
}

impl Host for FakeHost {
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
    fn clipboard_set(&mut self, text: &str) {
        self.clipboard = text.to_owned();
    }
    fn clipboard_get(&mut self) -> Option<String> {
        Some(self.clipboard.clone())
    }
}

fn write(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("lilyframe-host-{name}-{}-{n}.lfb", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A viewport that scrolls, a 200 px card (light grey, blue when hovered), a paragraph, and a 2000 px spacer.
fn page() -> Option<std::path::PathBuf> {
    if !std::path::Path::new(ARIAL).exists() {
        return None;
    }
    let mut root = block(0xFFFFFFFF);
    root.set_u32(32, 3); // overflow auto
    root.set_f64(560, 15.0); // scrollbar width
    let mut card = block(0xEEEEEEFF);
    card.set_length(104, Length::Points(200.0));
    let mut spacer = block(0);
    spacer.set_length(104, Length::Points(2000.0));
    let nodes = vec![
        box_node(-1, root, Some("#viewport"), vec![]),
        box_node(0, card.clone(), Some("card"), vec![]),
        box_node(0, block(0), None, vec![]),
        text_node(2, "Hello wide world"),
        box_node(0, spacer, None, vec![]),
    ];
    let mut hovered = card;
    hovered.set_rgba(0x3366FFFF);
    let delta = vec![(1, record(&[(1, hovered.0.to_vec()), (5, 2u32.to_le_bytes().to_vec()), (21, b"card".to_vec())]))];
    Some(write("page", &bundle(&nodes, &[delta], &[(1, 0)])))
}

fn options() -> ViewOptions {
    ViewOptions { behavior: ScrollBehavior::instant(), ..ViewOptions::default() }
}

#[test]
fn draws_the_page_with_its_text() {
    let Some(path) = page() else { return };
    let mut opened = lilyframe_host::open(&path, Some(options())).unwrap();
    let mut host = FakeHost::default();
    let mut list = DrawList::new();
    opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
    let rects: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::Rect).collect();
    assert!(rects.iter().any(|i| i.rgba == 0xEEEEEEFF && i.rect.h == 200.0), "the card's background");
    // "Hello wide world": 14 glyphs drawn (spaces have none).
    assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::Glyph).count(), 14);
    // The script's bytecode came with it; the tampered one did not.
    assert_eq!(opened.scripts.len(), 1);
    assert!(lilyframe_host::bytecode::Bytecode::for_source(&opened.scripts, "document.title = 'x'").is_some());
    // The page scrolls: the scrollbar's thumb is drawn.
    assert!(opened.view.max_scroll_y() > 1500.0);
    std::fs::remove_file(path).ok();
}

#[test]
fn hover_applies_the_precomputed_state() {
    let Some(path) = page() else { return };
    let mut opened = lilyframe_host::open(&path, Some(options())).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 50.0, y: 50.0, button: 0, notches: 0.0, shift: false });
    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert!(list.items.iter().any(|i| i.rgba == 0x3366FFFF && i.rect.h == 200.0), "the card hovered");
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 50.0, y: 250.0, button: 0, notches: 0.0, shift: false });
    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert!(list.items.iter().any(|i| i.rgba == 0xEEEEEEFF && i.rect.h == 200.0), "back at rest");
    std::fs::remove_file(path).ok();
}

#[test]
fn wheel_keys_and_selection() {
    let Some(path) = page() else { return };
    let mut opened = lilyframe_host::open(&path, Some(options())).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    let notch = ScrollBehavior::instant().wheel_delta(1.0, 300.0) as f32;
    opened
        .view
        .pointer(&mut host, Pointer { kind: PointerKind::Scroll, x: 50.0, y: 50.0, button: 0, notches: 1.0, shift: false });
    assert_eq!(opened.view.scroll_y(), notch);
    opened.view.key(&mut host, keys::HOME, keys::PRESS, 0);
    assert_eq!(opened.view.scroll_y(), 0.0);
    opened.view.key(&mut host, keys::END, keys::PRESS, 0);
    assert_eq!(opened.view.scroll_y(), opened.view.max_scroll_y());
    opened.view.key(&mut host, keys::HOME, keys::PRESS, 0);
    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    opened.view.select_all();
    assert_eq!(opened.view.selected_text(), "Hello wide world");
    opened.view.key(&mut host, keys::C, keys::PRESS, keys::MOD_CONTROL);
    assert_eq!(host.clipboard, "Hello wide world");
    std::fs::remove_file(path).ok();
}

#[test]
fn a_bundle_that_is_not_one_is_refused() {
    let path = write("garbage", b"not a bundle at all");
    assert!(lilyframe_host::open(&path, None).is_err());
    std::fs::remove_file(path).ok();
    let _ = HashMap::<u8, u8>::new();
}

#[test]
fn the_c_abi_opens_draws_and_scrolls() {
    use lilyframe_host::ffi::*;
    let Some(path) = page() else { return };
    unsafe extern "C" fn glyph(_: *mut std::ffi::c_void, _: *const std::ffi::c_char, _: i32, cp: u32, out: *mut LfhGlyph) -> i32 {
        if cp == ' ' as u32 {
            return 0;
        }
        unsafe {
            out.write(LfhGlyph {
                texture: 3,
                width: 7.0,
                height: 10.0,
                bearing_x: 0.0,
                bearing_y: 10.0,
                uv: Rect::new(0.0, 0.0, 1.0, 1.0),
            })
        };
        1
    }
    let host = LfhHost { glyph: Some(glyph), ..LfhHost::new() };
    let c_path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    let mut view = std::ptr::null_mut();
    unsafe {
        assert_eq!(lfh_view_open(HOST_ABI_VERSION + 1, c_path.as_ptr(), &mut view), LFH_ABI_MISMATCH);
        assert_eq!(lfh_view_open(HOST_ABI_VERSION, c_path.as_ptr(), &mut view), LFH_OK);
        let (mut items, mut clips) = (0u32, 0u32);
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips), LFH_OK);
        assert!(items > 10);
        let first = *lfh_view_items(view);
        assert_eq!(first.rgba, 0xFFFFFFFF, "the canvas first");
        lfh_view_set_scroll_y(view, 120.0);
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips), LFH_OK);
        assert_eq!(lfh_view_scroll_y(view), 120.0);
        assert_eq!(lfh_view_pointer(view, &host, 9, 0.0, 0.0, 0, 0.0, 0), LFH_INVALID_ARGUMENT);
        lfh_view_destroy(view);
    }
    std::fs::remove_file(path).ok();
}

/// ABI 2 (plan §2.3b, H4.1): a filtered, faded box comes through the C ABI as the renderer reads it in Rust: its
/// LAYER_BEGIN (alpha, filter index), the filter's steps flattened in order, and the frame's flags and counts.
#[test]
fn the_c_abi_gives_the_whole_draw_list() {
    use lilyframe_host::draw::{DrawList, ItemKind};
    use lilyframe_host::ffi::*;
    // A box with group opacity 0.5 and filter: blur(4px) drop-shadow(2px 3px 5px #11223344) (bundle props 36 and 40).
    let mut steps = vec![2u8];
    steps.push(2);
    steps.extend(4.0f32.to_le_bytes());
    steps.push(3);
    for v in [2.0f32, 3.0, 5.0] {
        steps.extend(v.to_le_bytes());
    }
    steps.extend(0x1122_3344u32.to_le_bytes());
    let mut root = block(0xFFFFFFFF);
    root.set_u32(32, 3);
    let mut card = block(0x3366FFFF);
    card.set_length(104, Length::Points(100.0));
    let nodes = vec![
        box_node(-1, root, Some("#viewport"), vec![]),
        box_node(0, card, Some("card"), vec![(36, 0.5f64.to_le_bytes().to_vec()), (40, steps)]),
    ];
    let bytes = bundle(&nodes, &[], &[]);
    // LFH_FIXTURE_DIR (scripts/test-host-abi.sh): the same bundle left for the C# binding's test to read back.
    if let Some(dir) = std::env::var_os("LFH_FIXTURE_DIR") {
        std::fs::write(std::path::Path::new(&dir).join("abi2.lfb"), &bytes).unwrap();
    }
    let path = write("abi2", &bytes);
    let host = LfhHost::new();
    let c_path = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    let mut view = std::ptr::null_mut();
    unsafe {
        assert_eq!(lfh_abi_version(), 3);
        assert_eq!(lfh_view_open(2, c_path.as_ptr(), &mut view), LFH_ABI_MISMATCH, "ABI 2 hosts are refused");
        assert_eq!(lfh_view_open(HOST_ABI_VERSION, c_path.as_ptr(), &mut view), LFH_OK);
        let (mut items, mut clips) = (0u32, 0u32);
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips), LFH_OK);
        let mut info = LfhFrameInfo::default();
        assert_eq!(lfh_view_frame_info(view, &mut info), LFH_OK);
        assert_eq!(lfh_view_frame_info(view, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert!(info.flags & LFH_FRAME_LAYERS != 0, "{info:?}");
        assert_eq!(info.flags & (LFH_FRAME_BACKDROPS | LFH_FRAME_BLENDS), 0);
        assert_eq!((info.filter_count, info.filter_op_count), (1, 2), "{info:?}");
        let list = std::slice::from_raw_parts(lfh_view_items(view), items as usize);
        let begin = list.iter().find(|i| i.kind == ItemKind::LayerBegin).expect("the box's layer");
        assert_eq!(begin.thickness, 0.5);
        assert_eq!(begin.texture, 1, "its filter, 1 + index");
        assert!(!DrawList::is_isolated(begin));
        assert_eq!(list.iter().filter(|i| i.kind == ItemKind::LayerEnd).count(), 1);
        let filter = *lfh_view_filters(view);
        assert_eq!(filter, LfhFilter { first_op: 0, op_count: 2 });
        let ops = std::slice::from_raw_parts(lfh_view_filter_ops(view), 2);
        assert_eq!((ops[0].kind, ops[0].sigma), (2, 4.0));
        assert_eq!((ops[1].kind, ops[1].dx, ops[1].dy, ops[1].sigma, ops[1].rgba), (3, 2.0, 3.0, 5.0, 0x1122_3344));
        assert_eq!(info.matrix_count, 0);
        // A second frame of the same page gives the same tables (they are rebuilt, not appended to).
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips), LFH_OK);
        let mut again = LfhFrameInfo::default();
        lfh_view_frame_info(view, &mut again);
        assert_eq!(again, info);
        lfh_view_destroy(view);
    }
    std::fs::remove_file(path).ok();
}

/// A world that answers as the JS bridge would: its mutation records are the ones given.
struct FakeWorld {
    records: Vec<String>,
    calls: Vec<String>,
}

impl lilyframe_host::scripts::JsWorld for FakeWorld {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        // The load's argument kept whole (its colour scheme, its viewport), the others' lengths.
        self.calls.push(if name == "__lily_load" { format!("{name} {arg}") } else { format!("{name} {}", arg.len()) });
        Ok(if name == "__lily_mutations" { self.records.pop().unwrap_or_else(|| "[]".into()) } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

#[test]
fn scripts_change_a_text_in_place_and_count_what_needs_the_compiler() {
    let Some(path) = page() else { return };
    let mut opened = lilyframe_host::open(&path, Some(options())).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
    // Element 7 is the paragraph (node 2, its text leaf node 3); element 9 the card.
    let dom = lilyframe_host::scripts::Dom {
        href: "file:///page.html".into(),
        document: r##"{"i":0,"t":"#document","a":{},"c":[{"i":7,"t":"p","a":{},"c":[{"i":8,"x":"Hello wide world"}]}]}"##.into(),
        map: vec![(7, 2), (9, 1)],
        sources: Default::default(),
    };
    let mut world = FakeWorld {
        records: vec![
            r#"[{"o":"data","i":8,"x":"Bonjour wide world"},{"o":"attr","i":9,"n":"class","v":"big"},{"o":"attr","i":9,"n":"onclick","v":"x()"},{"o":"insert","p":7,"b":null,"n":{"i":-1,"x":"!"}}]"#.into(),
            "[]".into(),
        ],
        calls: Vec::new(),
    };
    let scripts = lilyframe_host::scripts::Scripts::start(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0));
    let load = world.calls.iter().find(|c| c.starts_with("__lily_load ")).expect("the page's load");
    // The scripts' prefers-color-scheme: the system's for a bundle, as LilyFrameDesktop compiled it (the C# 8fc8de90).
    let scheme = if lilyframe_compiler::site::platform_dark() { "dark" } else { "light" };
    assert!(load.contains(&format!("\"colorScheme\":\"{scheme}\"")), "{}", &load[..120.min(load.len())]);
    assert!(world.calls.iter().any(|c| c.starts_with("__lily_run")));
    assert_eq!(opened.view.page.nodes[3].text.as_deref(), Some("Bonjour wide world"));
    assert_eq!(scripts.texts_in_place, 1);
    // The class (may restyle) and the insert need the compiler; the handler does not.
    assert_eq!(scripts.needs_compile, 2);
    list.clear();
    opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
    assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::Glyph).count(), 16, "Bonjour wide world: 16 glyphs");
    std::fs::remove_file(path).ok();
}

/// A host drawing at 2x: glyphs rasterized in device pixels, so their bearings are halves of logical pixels.
struct RetinaHost(FakeHost);

impl Textures for RetinaHost {
    fn texture(&mut self, key: &str, w: u32, h: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        self.0.texture(key, w, h, make)
    }
}

impl Host for RetinaHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        // A narrow glyph ('l' in Arial at 16px on a 2x screen): 3 device px wide, its ink 3 device px right of the pen.
        Some(Glyph { texture: 7, width: 1.5, height: 11.5, bearing_x: 1.5, bearing_y: 11.5, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn snap(&self, v: f32) -> f32 {
        (v * 2.0).round_ties_even() / 2.0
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

#[test]
fn glyphs_are_placed_on_the_device_pixel_grid_not_the_logical_one() {
    // At 1x the pen and the bearing round to the whole pixel, as before.
    let mut one = FakeHost::default();
    assert_eq!(one.place_glyph("f", 16.0, 'l' as u32, 10.4).map(|(_, x)| x), Some(10.0));
    assert_eq!(one.place_glyph("f", 16.0, 'l' as u32, 10.6).map(|(_, x)| x), Some(11.0));
    // At 2x to the half pixel: the pen's error is at most a quarter of a logical pixel (it was half of one, and the
    // bearing's rounding to logical pixels added as much: the uneven gaps around narrow glyphs).
    let mut two = RetinaHost(FakeHost::default());
    assert_eq!(two.place_glyph("f", 16.0, 'l' as u32, 10.1).map(|(_, x)| x), Some(11.5));
    assert_eq!(two.place_glyph("f", 16.0, 'l' as u32, 10.3).map(|(_, x)| x), Some(12.0));
    assert_eq!(two.snap(20.0 - 11.5), 8.5);
}

#[test]
fn a_trackpad_scrolls_at_once_by_its_pixels_and_keeps_the_scroller_it_began_over() {
    use lilyframe_host::scroll_phase::{BEGAN, CHANGED, ENDED, NONE};
    let Some(path) = page() else { return };
    // Chromium's wheel (smooth): a notch animates, a trackpad's pixels never do.
    let mut opened = lilyframe_host::open(&path, Some(ViewOptions::default())).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    let view = &mut opened.view;
    view.pointer(&mut host, Pointer { kind: PointerKind::Scroll, x: 50.0, y: 50.0, button: 0, notches: 1.0, shift: false });
    assert!(view.animating(), "a wheel notch eases to its target");
    assert_eq!(view.scroll_y(), 0.0);
    // A gesture: began without movement, then 12.5 px a step, applied as they come; frames after them move nothing (the
    // wheel's animation is stopped, nothing eases to a target).
    assert!(!view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 0.0, BEGAN, NONE));
    for step in 1..=4 {
        assert!(view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 12.5, CHANGED, NONE));
        assert_eq!(view.scroll_y(), 12.5 * step as f32);
        std::thread::sleep(std::time::Duration::from_millis(20));
        list.clear();
        view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
        assert_eq!(view.scroll_y(), 12.5 * step as f32);
    }
    // Back up past the top: the page held at 0, drawn past it on the elastic band (less than the fingers moved).
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, -80.0, CHANGED, NONE);
    assert_eq!(view.scroll_y(), 0.0);
    let pulled = view.stretched();
    assert!(pulled < 0.0 && pulled > -30.0, "pulled {pulled} past the top for 30 px of the fingers");
    // The fingers leave: it springs back, and is at rest within half a second.
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 0.0, ENDED, NONE);
    assert!(view.animating());
    std::thread::sleep(std::time::Duration::from_millis(600));
    list.clear();
    view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert_eq!(view.stretched(), 0.0);
    assert_eq!(view.scroll_y(), 0.0);
    // A new gesture and the system's momentum after it: applied as they come.
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 0.0, BEGAN, NONE);
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 0.0, ENDED, NONE);
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 30.0, NONE, BEGAN);
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 20.0, NONE, CHANGED);
    assert_eq!(view.scroll_y(), 50.0);
    // The momentum reaches the bottom: held at the end, bouncing with its speed; the rest of it is not applied.
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 1.0e6, NONE, CHANGED);
    assert_eq!(view.scroll_y(), view.max_scroll_y());
    assert!(view.animating(), "the page bounces at the end");
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, -40.0, NONE, CHANGED);
    assert_eq!(view.scroll_y(), view.max_scroll_y());
    std::thread::sleep(std::time::Duration::from_millis(800));
    list.clear();
    view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert_eq!(view.stretched(), 0.0);
    std::fs::remove_file(path).ok();
}

#[test]
fn a_root_with_overscroll_behavior_none_stops_at_its_ends_without_a_band() {
    use lilyframe_host::scroll_phase::{BEGAN, CHANGED, ENDED, NONE};
    let Some(path) = page() else { return };
    let mut opened = lilyframe_host::open(&path, Some(ViewOptions::default())).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    let view = &mut opened.view;
    view.page.overscroll_none = true;
    // The fingers past the top: held at 0, not drawn past it.
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 0.0, BEGAN, NONE);
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 30.0, CHANGED, NONE);
    assert_eq!(view.scroll_y(), 30.0);
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, -80.0, CHANGED, NONE);
    assert_eq!((view.scroll_y(), view.stretched()), (0.0, 0.0));
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 0.0, ENDED, NONE);
    assert!(!view.animating(), "nothing springs back");
    // A momentum into the bottom: held at the end, no bounce.
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 30.0, NONE, BEGAN);
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 1.0e6, NONE, CHANGED);
    assert_eq!((view.scroll_y(), view.stretched()), (view.max_scroll_y(), 0.0));
    assert!(!view.animating(), "no bounce at the end");
    std::fs::remove_file(path).ok();
}

#[test]
fn the_page_zooms_by_levels_by_ctrl_and_the_wheel_and_by_a_pinch_when_the_options_allow_it() {
    use lilyframe_host::pinch_phase::{BEGAN, CHANGED, ENDED};
    use lilyframe_host::view::View;
    let Some(path) = page() else { return };
    let mut opened = lilyframe_host::open(&path, Some(options())).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    let view = &mut opened.view;
    // Chromium's levels, within 25 to 500 %.
    view.zoom_step(-1);
    assert_eq!(view.zoom(), 0.9);
    view.set_zoom(2.0);
    view.zoom_step(1);
    assert_eq!(view.zoom(), 2.5);
    view.set_zoom(40.0);
    assert_eq!(view.zoom(), View::ZOOM_LEVELS[16]);
    view.set_zoom(1.0);
    // A pinch magnifies the page as a browser's does: around the fingers, the page's zoom (its layout) untouched, the
    // magnification kept once they lift.
    assert!(view.pinch(1.5, 200.0, 150.0, BEGAN | CHANGED));
    let (s, x, y) = view.pinch_scale();
    assert_eq!(s, 1.5);
    // The point under the fingers stays there: the part shown starts at (200 - 200 / 1.5, 150 - 150 / 1.5).
    assert!((x - (200.0 - 200.0 / 1.5)).abs() < 1e-3 && (y - (150.0 - 150.0 / 1.5)).abs() < 1e-3, "{x}, {y}");
    assert_eq!(view.zoom(), 1.0);
    assert!(view.pinch(1.2, 200.0, 150.0, CHANGED));
    view.pinch(1.0, 200.0, 150.0, ENDED);
    assert!((view.pinch_scale().0 - 1.8).abs() < 1e-4, "{:?}", view.pinch_scale());
    assert_eq!(view.zoom(), 1.0);
    // Laid out as before: the frame lays the page out for the same viewport.
    list.clear();
    view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert_eq!(view.zoom(), 1.0);
    // Past the limit the pinch stops at it; pinched back below 1, the page is as it was.
    view.pinch(100.0, 200.0, 150.0, BEGAN | CHANGED | ENDED);
    assert_eq!(view.pinch_scale().0, lilyframe_host::pinch::MAX_SCALE);
    view.pinch(0.01, 200.0, 150.0, BEGAN | CHANGED | ENDED);
    assert_eq!(view.pinch_scale(), (1.0, 0.0, 0.0));
    // The page's own zoom options also govern the pinch.
    view.options.pinch_zoom = false;
    assert!(!view.pinch(2.0, 200.0, 150.0, BEGAN | CHANGED));
    assert_eq!(view.pinch_scale().0, 1.0);
    view.options.pinch_zoom = true;
    // Ctrl and the wheel: a level up (the page does not scroll).
    view.key(&mut host, 341, keys::PRESS, keys::MOD_CONTROL);
    view.pointer(&mut host, Pointer { kind: PointerKind::Scroll, x: 50.0, y: 50.0, button: 0, notches: -1.0, shift: false });
    assert_eq!(view.zoom(), 1.1);
    assert_eq!(view.scroll_y(), 0.0);
    view.key(&mut host, 341, keys::RELEASE, 0);
    // Ctrl 0: back to 100 %.
    view.key(&mut host, 48, keys::PRESS, keys::MOD_CONTROL);
    assert_eq!(view.zoom(), 1.0);
    // The wheel's zoom off (an Electron app's window, VsCompiled): Ctrl and the wheel scroll, the keys still zoom.
    view.options.wheel_zoom = false;
    view.key(&mut host, 341, keys::PRESS, keys::MOD_CONTROL);
    view.pointer(&mut host, Pointer { kind: PointerKind::Scroll, x: 50.0, y: 50.0, button: 0, notches: 1.0, shift: false });
    assert_eq!(view.zoom(), 1.0);
    assert!(view.scroll_y() > 0.0, "Ctrl and the wheel scroll when the wheel does not zoom");
    view.key(&mut host, 341, keys::RELEASE, 0);
    view.key(&mut host, 61, keys::PRESS, keys::MOD_CONTROL);
    assert_eq!(view.zoom(), 1.1);
    view.options.wheel_zoom = true;
    std::fs::remove_file(&path).ok();

    // The pinch off (or the zoom off): the fingers do nothing; the zoom off, Ctrl and the wheel scrolls.
    let Some(path) = page() else { return };
    let mut off = lilyframe_host::open(&path, Some(ViewOptions { pinch_zoom: false, ..options() })).unwrap();
    off.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    off.view.pinch(2.0, 200.0, 150.0, BEGAN | CHANGED | ENDED);
    assert_eq!(off.view.zoom(), 1.0);
    std::fs::remove_file(&path).ok();
    let Some(path) = page() else { return };
    let mut off = lilyframe_host::open(&path, Some(ViewOptions { zoom_enabled: false, ..options() })).unwrap();
    off.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    off.view.pinch(2.0, 200.0, 150.0, BEGAN | CHANGED | ENDED);
    off.view.key(&mut host, 341, keys::PRESS, keys::MOD_CONTROL);
    off.view.pointer(&mut host, Pointer { kind: PointerKind::Scroll, x: 50.0, y: 50.0, button: 0, notches: 1.0, shift: false });
    off.view.key(&mut host, 61, keys::PRESS, keys::MOD_CONTROL);
    assert_eq!(off.view.zoom(), 1.0);
    assert!(off.view.scroll_y() > 0.0, "Ctrl and the wheel scrolls a page that does not zoom");
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_page_wider_than_its_window_scrolls_sideways_and_a_straight_swipe_keeps_its_axis() {
    use lilyframe_host::scroll_phase::{BEGAN, CHANGED, NONE};
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    // A viewport that scrolls (overlay bar), a 1200 px wide strip, 2000 px of height.
    let mut root = block(0xFFFFFFFF);
    root.set_u32(32, 3); // overflow auto
    let mut strip = block(0x3366CCFF);
    strip.set_width(Length::Points(1200.0));
    strip.set_height(Length::Points(2000.0));
    let nodes = vec![box_node(-1, root, Some("#viewport"), vec![]), box_node(0, strip, Some("strip"), vec![])];
    let path = write("wide", &bundle(&nodes, &[], &[]));
    // Three lines a wheel notch, whatever the machine's setting (Windows' SPI_GETWHEELSCROLLLINES may be 7).
    let mut behavior = ScrollBehavior::instant();
    behavior.lines_per_notch = Some(3);
    let mut opened = lilyframe_host::open(&path, Some(ViewOptions { behavior, ..ViewOptions::default() })).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    let view = &mut opened.view;
    assert_eq!(view.max_scroll_x(), 800.0);
    // A sideways swipe: 30 px right a step, the page drawn 90 px further left.
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 0.0, BEGAN, NONE);
    for _ in 0..3 {
        view.precise_scroll(&mut host, 50.0, 50.0, 30.0, 1.0, CHANGED, NONE);
    }
    assert_eq!((view.scroll_x(), view.scroll_y()), (90.0, 0.0), "locked sideways: the small vertical moves are dropped");
    list.clear();
    view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    let strip = list.items.iter().find(|i| i.rgba == 0x3366CCFF).expect("the strip is drawn");
    assert_eq!(strip.rect.x, -90.0);
    // A new gesture, straight down: the small sideways moves are dropped.
    view.precise_scroll(&mut host, 50.0, 50.0, 0.0, 0.0, BEGAN, NONE);
    view.precise_scroll(&mut host, 50.0, 50.0, 2.0, 40.0, CHANGED, NONE);
    assert_eq!((view.scroll_x(), view.scroll_y()), (90.0, 40.0));
    // A horizontal wheel: 100/3 px a line, three lines a notch; held at the end.
    view.wheel_sideways(1.0);
    assert_eq!(view.scroll_x(), 190.0);
    view.wheel_sideways(100.0);
    assert_eq!(view.scroll_x(), 800.0);
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_zoomed_page_keeps_its_scrollbar_at_its_own_size_unless_the_bars_zoom() {
    use lilyframe_host::scrollbar::ScrollbarStyle;
    // The track drawn by a Windows 10 bar (#F0F0F0) in a 15 px gutter: 16 px wide (a pixel past the window's edge).
    let track = |list: &DrawList| list.items.iter().find(|i| i.rgba == 0xF0F0F0FF).map(|i| i.rect.w);
    for (zooms, expected) in [(false, 8.0), (true, 16.0)] {
        let Some(path) = page() else { return };
        let options = ViewOptions { scrollbar: ScrollbarStyle::windows10(), scrollbar_zooms: zooms, ..options() };
        let mut opened = lilyframe_host::open(&path, Some(options)).unwrap();
        let (mut host, mut list) = (FakeHost::default(), DrawList::new());
        opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
        assert_eq!(track(&list), Some(16.0));
        // At 200 %, as FrogLight lays it out: the window's size over the zoom, drawn twice as large.
        opened.view.set_zoom(2.0);
        list.clear();
        opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 200.0, 150.0), 2.0).unwrap();
        assert_eq!(track(&list), Some(expected), "bars zoom: {zooms}");
        std::fs::remove_file(&path).ok();
    }
}

/// A 200 px card translated by `rest` (no transformation for None), by `hovered` when hovered, a 2000 px spacer.
fn translated_card(rest: Option<f64>, hovered: f64) -> Option<std::path::PathBuf> {
    if !std::path::Path::new(ARIAL).exists() {
        return None;
    }
    let translated = |style: &mut Style, x: f64| style.set_transform(&[1.0, 0.0, 0.0, 1.0, x, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let mut root = block(0xFFFFFFFF);
    root.set_u32(32, 3); // overflow auto
    let mut card = block(0xEEEEEEFF);
    card.set_length(104, Length::Points(200.0));
    if let Some(x) = rest {
        translated(&mut card, x);
    }
    let mut spacer = block(0);
    spacer.set_length(104, Length::Points(2000.0));
    let nodes = vec![
        box_node(-1, root, Some("#viewport"), vec![]),
        box_node(0, card.clone(), Some("card"), vec![]),
        box_node(0, spacer, None, vec![]),
    ];
    let mut over = card;
    translated(&mut over, hovered);
    let delta = vec![(1, record(&[(1, over.0.to_vec()), (5, 2u32.to_le_bytes().to_vec()), (21, b"card".to_vec())]))];
    Some(write("translated", &bundle(&nodes, &[delta], &[(1, 0)])))
}

#[test]
fn a_transformation_that_only_changes_its_numbers_keeps_the_paint_plan() {
    // (translated at rest, plans made by hovering, leaving and hovering again after the first)
    for (rest, again) in [(Some(5.0), 0), (None, 3)] {
        let Some(path) = translated_card(rest, 10.0) else { return };
        let mut opened = lilyframe_host::open(&path, Some(options())).unwrap();
        let (mut host, mut list) = (FakeHost::default(), DrawList::new());
        let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
        opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
        let mut moves = |view: &mut lilyframe_host::view::View, y: f32| {
            view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 50.0, y, button: 0, notches: 0.0, shift: false });
            list.clear();
            view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
        };
        // The first hover: the card sent under Position for the first time, planned again.
        moves(&mut opened.view, 50.0);
        let (reads, plans) = (opened.view.paint_reads(), opened.view.plans);
        for y in [250.0, 50.0, 250.0] {
            moves(&mut opened.view, y);
        }
        // Each move read the display list again; a card staying translated kept the plan, one becoming translated and no
        // longer made it again each time.
        assert_eq!(opened.view.paint_reads() - reads, 3, "rest {rest:?}");
        assert_eq!(opened.view.plans - plans, again, "rest {rest:?}");
        std::fs::remove_file(&path).ok();
    }
}

#[test]
fn a_text_at_font_size_zero_draws_nothing() {
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    // "Seen" at 16 px, "Gone" at 0 (CSS font-size: 0, document ABI 40: set in Arial's 1 px font, scaled by 0).
    let mut zero = text_node(0, "Gone");
    zero.props.retain(|p| p.0 != 3);
    prop(&mut zero.props, 3, text_style(0.0, 0x000000FF));
    let nodes = vec![box_node(-1, block(0xFFFFFFFF), Some("#viewport"), vec![]), text_node(0, "Seen"), zero];
    let path = write("zero", &bundle(&nodes, &[], &[]));
    let mut opened = lilyframe_host::open(&path, Some(options())).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
    assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::Glyph).count(), 4, "only \"Seen\"'s glyphs");
    std::fs::remove_file(path).ok();
}

/// A bundle carries the core's style as it is (document ABIs 41 and 43): a calc() length, a text's flags and an outline's
/// paint flag are laid out and drawn; values out of their domain (a NaN percentage, a paint flag or a text flag the
/// core has no meaning for) come back as the core's refusal, never as a panic of the host.
#[test]
fn a_bundles_abi_41_and_43_fields_are_taken_and_out_of_domain_ones_refused_without_a_panic() {
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    let calc = |percent: f32, px: f64| {
        let mut l = [0u8; 16];
        l[0..4].copy_from_slice(&7u32.to_le_bytes());
        l[4..8].copy_from_slice(&percent.to_bits().to_le_bytes());
        l[8..16].copy_from_slice(&px.to_le_bytes());
        l
    };
    let page = |card_width: [u8; 16], paint_flags: u32, text_flags: u32| {
        let mut card = block(0xEEEEEEFF);
        card.0[88..104].copy_from_slice(&card_width);
        card.set_length(104, Length::Points(50.0));
        card.set_u32(684, paint_flags);
        let mut text = text_node(1, "word");
        let mut style = Style::from_bytes(&text.props[0].1).unwrap();
        style.set_u32(932, text_flags);
        text.props[0].1 = style.0.to_vec();
        let nodes = vec![box_node(-1, block(0xFFFFFFFF), Some("#viewport"), vec![]), box_node(0, card, Some("card"), vec![]), text];
        write("abi43", &bundle(&nodes, &[], &[]))
    };
    let frame = |path: &std::path::Path| -> Result<lilyframe_host::view::View, String> {
        let mut opened = lilyframe_host::open(path, Some(options())).map_err(|e| format!("{e:?}"))?;
        let mut list = DrawList::new();
        opened.view.frame(&mut FakeHost::default(), &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).map_err(|e| format!("{e:?}"))?;
        Ok(opened.view)
    };
    // calc(50% - 10px) of 400: 190; overflow-wrap: anywhere and an outline.
    let ok = page(calc(50.0, -10.0), 1, 2);
    let view = frame(&ok).expect("taken");
    assert_eq!(view.doc.box_of(1).map(|b| b.width), Some(190.0));
    std::fs::remove_file(ok).ok();
    for (width, paint, text) in [(calc(f32::NAN, 0.0), 0, 0), (calc(1.0, f64::INFINITY), 0, 0), (calc(50.0, 0.0), 1 << 31, 0), (calc(50.0, 0.0), 0, 1 << 15), (calc(50.0, 0.0), 0, 7 << 4)] {
        let bad = page(width, paint, text);
        assert!(frame(&bad).is_err(), "refused: paint {paint:#x}, text {text:#x}");
        std::fs::remove_file(bad).ok();
    }
}

#[test]
fn frames_share_their_page_s_mathml_assembly_glyphs() {
    // Security audit R1: each iframe compiled with a budget of its own let a page of small frames have tens of gigabytes
    // of nodes; they now share the page's, through the path FrogLight opens them by.
    use lilyframe_compiler::compiler::MathBudget;
    if !std::path::Path::new("C:/Windows/Fonts/cambria.ttc").exists() {
        return;
    }
    let srcdoc = format!(
        "<!DOCTYPE html><html><body><math><mrow><mspace height=\"10000000px\" width=\"1px\"></mspace>{}</mrow></math></body></html>",
        "<mo>(</mo>".repeat(150)
    );
    let budget = MathBudget::new();
    let root = std::env::temp_dir().to_string_lossy().into_owned();
    let mut taken = Vec::new();
    for _ in 0..3 {
        let key = budget.key();
        let mut live = lilyframe_host::live::LiveSite::open_frame(&root, &root, Some(&srcdoc), None, "", false, 400.0, 300.0, Some((budget.clone(), key)))
            .expect("a frame")
            .expect("its page");
        live.compile().expect("compiled");
        taken.push(16384 - budget.left(budget.key()));
    }
    // The first frame takes most of the budget, the next ones what it leaves: never more than the page's in all.
    assert!(taken[0] > 1000, "{taken:?}");
    assert_eq!(taken[2], 16384, "{taken:?}");
}

/// A bundle's MULTICOL record (document ABI 44) is the box's columns as the core takes them; one out of the core's
/// domain (a count past 65535, a NaN or huge width, an unknown flag or rule style) is left out, the box laid out without
/// columns, never a refused batch nor a panic.
#[test]
fn a_bundles_multicol_record_is_taken_and_one_out_of_the_cores_domain_left_out() {
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    let record = |count: u32, flags: u32, width: f64, rule: f64, style: u32| {
        let mut v = count.to_le_bytes().to_vec();
        v.extend_from_slice(&flags.to_le_bytes());
        v.extend_from_slice(&width.to_le_bytes());
        v.extend_from_slice(&rule.to_le_bytes());
        v.extend_from_slice(&0xFF0000FFu32.to_le_bytes());
        v.extend_from_slice(&style.to_le_bytes());
        v
    };
    let open = |multicol: Vec<u8>| {
        let mut card = block(0xEEEEEEFF);
        card.set_length(88, Length::Points(300.0));
        let mut child = block(0x00FF00FF);
        child.set_length(104, Length::Points(40.0));
        let nodes = vec![
            box_node(-1, block(0xFFFFFFFF), Some("#viewport"), vec![]),
            box_node(0, card, Some("card"), vec![(51, multicol)]),
            box_node(1, child.clone(), None, vec![]),
            box_node(1, child, None, vec![]),
        ];
        let path = write("multicol", &bundle(&nodes, &[], &[]));
        let mut opened = lilyframe_host::open(&path, Some(options())).expect("opened");
        let mut list = DrawList::new();
        opened.view.frame(&mut FakeHost::default(), &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("laid out");
        std::fs::remove_file(path).ok();
        opened.view
    };
    // Two columns of 150: the second child beside the first.
    let view = open(record(2, 0, 0.0, 2.0, 4));
    assert_eq!(view.page.nodes[1].multicol.as_deref().map(|m| m.column_count), Some(2));
    assert_eq!(view.doc.box_of(3).map(|b| (b.x, b.y)), Some((150.0, 0.0)));
    // `box-decoration-break: clone` (bit 9) is taken, not left out as unknown.
    let view = open(record(2, 1 << 9, 0.0, 0.0, 0));
    assert_eq!(view.page.nodes[1].multicol.as_deref().map(|m| m.flags), Some(1 << 9));
    assert_eq!(view.doc.box_of(3).map(|b| (b.x, b.y)), Some((150.0, 0.0)));
    for bad in [record(70_000, 0, 0.0, 0.0, 0), record(2, 1 << 10, 0.0, 0.0, 0), record(2, (1 << 5) | (1 << 6), 0.0, 0.0, 0), record(0, 0, f64::NAN, 0.0, 0), record(0, 0, 2e9, 0.0, 0), record(2, 0, 0.0, f64::INFINITY, 4), record(2, 0, 0.0, 1.0, 10)] {
        let view = open(bad);
        assert_eq!(view.page.nodes[1].multicol, None);
        assert_eq!(view.doc.box_of(3).map(|b| (b.x, b.y)), Some((0.0, 40.0)));
    }
}

/// Document ABI 50: a MULTICOL record of 40 bytes carries the container's `column-height` after the 32 before it (the
/// compiler writes it when the box has one): two columns 20 high, `column-wrap: nowrap`, for two empty blocks 40 high
/// cut at the columns' ends, the second in the third and fourth columns, past the container. A height out of the core's
/// domain leaves the record out.
#[test]
fn a_bundles_multicol_record_carries_its_column_height() {
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    let record = |height: f64| {
        let mut v = 2u32.to_le_bytes().to_vec();
        v.extend_from_slice(&(1u32 << 5).to_le_bytes());
        v.extend_from_slice(&0f64.to_le_bytes());
        v.extend_from_slice(&0f64.to_le_bytes());
        v.extend_from_slice(&0u32.to_le_bytes());
        v.extend_from_slice(&0u32.to_le_bytes());
        v.extend_from_slice(&height.to_le_bytes());
        v
    };
    let open = |multicol: Vec<u8>| {
        let mut card = block(0xEEEEEEFF);
        card.set_length(88, Length::Points(300.0));
        let mut child = block(0x00FF00FF);
        child.set_length(104, Length::Points(40.0));
        let nodes = vec![
            box_node(-1, block(0xFFFFFFFF), Some("#viewport"), vec![]),
            box_node(0, card, Some("card"), vec![(51, multicol)]),
            box_node(1, child.clone(), None, vec![]),
            box_node(1, child, None, vec![]),
        ];
        let path = write("multicol-height", &bundle(&nodes, &[], &[]));
        let mut opened = lilyframe_host::open(&path, Some(options())).expect("opened");
        let mut list = DrawList::new();
        opened.view.frame(&mut FakeHost::default(), &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("laid out");
        std::fs::remove_file(path).ok();
        opened.view
    };
    let view = open(record(20.0));
    assert_eq!(view.page.nodes[1].multicol.as_deref().map(|m| m.column_height), Some(20.0));
    assert_eq!(view.doc.box_of(3).map(|b| (b.x, b.y)), Some((300.0, 0.0)));
    for bad in [f64::NAN, 2e9, -1.0] {
        let view = open(record(bad));
        assert_eq!(view.page.nodes[1].multicol, None, "{bad}");
    }
}

/// Runs `f` with the stack a page nested some hundreds deep takes. A debug build's frames go past a test thread's 2 MiB
/// (measured on macOS arm64, 2026-12-21: 3 MiB are enough); a release build is held to those 2 MiB.
fn on_a_deep_stack(f: fn()) {
    // (An unoptimised build keeps every value of a function in its frame; an optimised one takes 1.1 MB at the deepest.)
    let size = if cfg!(debug_assertions) { 16 << 20 } else { 2 << 20 };
    if let Err(panic) = std::thread::Builder::new().stack_size(size).spawn(f).unwrap().join() {
        std::panic::resume_unwind(panic);
    }
}

#[test]
fn a_page_nested_deeper_than_the_core_lays_out_is_flattened_and_drawn() {
    on_a_deep_stack(deep_a_page_nested_deeper_than_the_core_lays_out_is_flattened_and_drawn);
}

fn deep_a_page_nested_deeper_than_the_core_lays_out_is_flattened_and_drawn() {
    // The audit of 2026-11-25, D2: the compiler nests as deep as Chromium's parser (512), the core lays out no deeper
    // than LF_UI_MAX_DEPTH; the compiler reads that from the core's header, and flattens the tree it hands the core.
    assert_eq!(lilyframe_compiler::record::CORE_MAX_DEPTH, lilyframe_ui::MAX_DEPTH as usize);
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    for n in [126, 127, 200, 600] {
        let folder = std::env::temp_dir().join(format!("lilyframe-host-deep-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("index.html"), format!("<!DOCTYPE html><body>{}deep{}<p>after</p>", "<div>".repeat(n), "</div>".repeat(n))).unwrap();
        let mut opened = lilyframe_host::open_site(folder.to_str().unwrap(), "index.html", 400.0, 300.0, Some(options()))
            .unwrap_or_else(|e| panic!("{n} divs: {e}"));
        let mut host = FakeHost::default();
        let mut list = DrawList::new();
        opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap_or_else(|e| panic!("{n} divs: {e:?}"));
        // "deep" and "after": nine glyphs.
        assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::Glyph).count(), 9, "{n} divs");
        std::fs::remove_dir_all(&folder).ok();
    }
}

#[test]
fn flattening_hides_what_a_display_none_holds_and_refuses_what_it_would_unclip() {
    on_a_deep_stack(deep_flattening_hides_what_a_display_none_holds_and_refuses_what_it_would_unclip);
}

fn deep_flattening_hides_what_a_display_none_holds_and_refuses_what_it_would_unclip() {
    // The audit of 2026-11-25's decision (N6): past the core's depth a node flattened beside an element display: none is
    // not shown; one flattened beside an element whose clip, opacity, filter, transform or position it would lose makes
    // the page refused, with why, instead of shown otherwise than Edge shows it.
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    let open = |style: &str| {
        let folder = std::env::temp_dir().join(format!("lilyframe-host-flat-{}-{}", std::process::id(), style.len()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut html = String::from("<!DOCTYPE html><body>");
        for k in 1..=200 {
            html.push_str(if k == 150 { "<div class=x>" } else { "<div>" });
            if k == 140 {
                html.push_str("seen");
            }
        }
        html.push_str("SECRET");
        html.push_str(&"</div>".repeat(200));
        std::fs::write(folder.join("index.html"), format!("<style>.x {{ {style} }}</style>{html}")).unwrap();
        let opened = lilyframe_host::open_site(folder.to_str().unwrap(), "index.html", 400.0, 300.0, Some(options()));
        std::fs::remove_dir_all(&folder).ok();
        opened
    };
    let glyphs = |mut opened: lilyframe_host::Opened| {
        let mut list = DrawList::new();
        opened.view.frame(&mut FakeHost::default(), &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
        list.items.iter().filter(|i| i.kind == ItemKind::Glyph).count()
    };
    // "seen" (4) and "SECRET" (6); under display: none only "seen".
    assert_eq!(glyphs(open("color: black").unwrap()), 10);
    assert_eq!(glyphs(open("display: none").unwrap()), 4);
    // A relative element its insets do not move is no containing block the flattening loses (as the anonymous boxes).
    assert_eq!(glyphs(open("position: relative").unwrap()), 10);
    // A margin that does not move it off screen is none the flattening loses either.
    assert_eq!(glyphs(open("margin-left: 10px").unwrap()), 10);
    for style in [
        "overflow: hidden; height: 0",
        "opacity: 0",
        "filter: opacity(0)",
        "transform: translateX(-9999px)",
        "position: relative; left: -9999px",
        // The audit's counter-check, M-2: a negative margin, floated or not, and a negative indent.
        "margin-left: -9999px",
        "float: left; margin-left: -9999px",
        "text-indent: -9999px",
    ] {
        let refused = open(style).err().unwrap_or_else(|| panic!("{style}: shown"));
        assert!(refused.contains("deeper than the core lays out"), "{style}: {refused}");
    }
}

#[test]
fn a_restyle_past_the_cores_depth_hides_what_flattening_put_beside_and_a_lost_effect_shows_the_page_no_more() {
    // The audit's counter-check of 2026-11-25, M-1: a :hover giving display: none to an element 150 deep re-sent it
    // alone, what flattening put beside it still drawn (SECRET); one giving it opacity: 0 too, and a refusal left the
    // image before shown. Now the restyle carries what flattening put beside it, and a lost effect is refused, after
    // which the view draws nothing.
    use lilyframe_host::live::{LiveStates, Restyled};
    let states = |style: &str| {
        let mut html = format!("<!DOCTYPE html><style>#x:hover {{ {style} }}</style><body>");
        for k in 1..=200 {
            html.push_str(if k == 150 { "<div id=x>" } else { "<div>" });
        }
        html.push_str("SECRET");
        html.push_str(&"</div>".repeat(200));
        let page = lilyframe_compiler::compiler::compile(
            &html,
            lilyframe_compiler::compiler::CompileOptions { viewport_width: 400.0, viewport_height: 300.0, best_effort: true, states: true, ..Default::default() },
        );
        let root = page.root.unwrap();
        let order = page.tree.descendants_and_self(root);
        let x = order.iter().position(|&n| page.tree[n].name.as_deref() == Some("x")).unwrap();
        (LiveStates::new(page, order, 0), x)
    };
    let (mut live, x) = states("display: none");
    let sent = match live.apply(Some(x), None, None) {
        Restyled::Records(records) => records.len(),
        Restyled::Tree(change) => change.records.len(),
        Restyled::Refused(why) => panic!("refused: {why}"),
    };
    assert!(sent > 1, "#x re-sent alone");
    let (mut live, x) = states("opacity: 0");
    assert!(matches!(live.apply(Some(x), None, None), Restyled::Refused(why) if why.contains("opacity")));
    let (mut live, x) = states("color: red");
    assert!(!matches!(live.apply(Some(x), None, None), Restyled::Refused(_)));
    // Refused, the view draws nothing (not the image before).
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    let Some(path) = page() else { return };
    let mut opened = lilyframe_host::open(&path, Some(options())).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert!(!list.items.is_empty());
    opened.view.page.refuse("a test".into());
    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert!(list.items.is_empty());
    std::fs::remove_file(path).ok();
}

#[test]
fn a_width_or_an_animation_past_the_cores_depth_is_refused_as_a_state_is() {
    // The audit of 2026-11-25, M-1-bis: a resize reaching @media { opacity: 0 } on an element 150 deep drew what
    // flattening put beside it (SECRET), where the same rule at load and a state were refused; and an animation the host
    // plays (to opacity: 0, to a transform) did too. A width is refused as a state is; an element past the depth an
    // animation moves is refused at load.
    use lilyframe_host::live::{LiveStates, Restyled};
    let live = |css: &str| {
        let mut html = format!("<!DOCTYPE html><style>{css}</style><body>");
        for k in 1..=200 {
            html.push_str(if k == 150 { "<div id=x>" } else { "<div>" });
        }
        html.push_str("SECRET");
        html.push_str(&"</div>".repeat(200));
        let page = lilyframe_compiler::compiler::compile(
            &html,
            lilyframe_compiler::compiler::CompileOptions { viewport_width: 400.0, viewport_height: 300.0, best_effort: true, states: true, ..Default::default() },
        );
        let refusal = lilyframe_compiler::record::core_refusal(&page.tree, page.root.unwrap());
        let root = page.root.unwrap();
        let order = page.tree.descendants_and_self(root);
        (LiveStates::new(page, order, 0), refusal)
    };
    for effect in ["opacity: 0", "transform: translateX(-9999px)", "display: none"] {
        let (mut states, refusal) = live(&format!("@media (max-width: 300px) {{ #x {{ {effect} }} }}"));
        assert!(refusal.is_none(), "{effect}: refused at 400 px");
        let resized = states.resize(250.0, 300.0);
        if effect == "display: none" {
            assert!(!matches!(resized, Restyled::Refused(_)), "{effect}");
        } else {
            assert!(matches!(resized, Restyled::Refused(_)), "{effect}: drawn past the core's depth");
        }
    }
    // An animation moving it: refused at load.
    for keyframes in ["to { opacity: 0 }", "to { transform: translateX(-9999px) }"] {
        let (_, refusal) = live(&format!("@keyframes k {{ {keyframes} }} #x {{ animation: k 1s }}"));
        assert!(refusal.is_some(), "{keyframes}");
    }
    let (_, refusal) = live("@keyframes k { to { color: red } } #x { animation: k 1s }");
    assert!(refusal.is_none(), "a colour animation loses nothing");
}

#[test]
fn a_hover_restyles_a_page_compiled_in_the_process() {
    // A page FrogLight opens from its folder (--site, compiled in the process): its :hover restyles it as the pointer
    // moves, at one level and at three (the audit's counter-check of 2026-11-25 saw a hover not applied in such a page).
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    for (levels, at) in [(1usize, 50.0f32), (3, 50.0)] {
        let folder = std::env::temp_dir().join(format!("lilyframe-host-site-hover-{}-{levels}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let html = format!(
            "<!DOCTYPE html><style>body {{ margin: 0 }} div {{ height: 100px }} #x:hover {{ color: rgb(255, 0, 0) }}</style><body>{}<div id=x>SECRET</div>{}",
            "<section>".repeat(levels - 1),
            "</section>".repeat(levels - 1)
        );
        std::fs::write(folder.join("index.html"), html).unwrap();
        let mut opened = lilyframe_host::open_site(folder.to_str().unwrap(), "index.html", 400.0, 300.0, Some(options())).unwrap();
        std::fs::remove_dir_all(&folder).ok();
        let (mut host, mut list) = (FakeHost::default(), DrawList::new());
        let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
        opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
        let red = |list: &DrawList| list.items.iter().filter(|i| i.kind == ItemKind::Glyph && i.rgba == 0xFF0000FF).count();
        assert_eq!(red(&list), 0, "{levels}: red before the hover");
        opened.view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 50.0, y: at, button: 0, notches: 0.0, shift: false });
        list.clear();
        opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
        assert_eq!(red(&list), 6, "{levels}: not red under the pointer");
    }
}

/// Seven rows of 30 pixels, each with something of its own at 20 pixels from the left.
const ROWS: &str = r##"<style>body{margin:0;font:16px/30px sans-serif}div{height:30px}</style>
<div>Words before the buttons.</div>
<div><button>Add one</button> <button>Reset</button></div>
<div><button disabled>Off</button> after it</div>
<div><input type="button" value="An input"> after it</div>
<div><a href="#x">A link</a> after it</div>
<div><span style="user-select:none">No select</span> after it</div>
<div>Words after them.</div>"##;

struct Rows {
    opened: lilyframe_host::Opened,
    host: FakeHost,
}

impl Rows {
    fn open(name: &str) -> Rows {
        let folder = std::env::temp_dir().join(format!("lilyframe-host-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("index.html"), ROWS).unwrap();
        let mut opened = lilyframe_host::open_site(folder.to_str().unwrap(), "index.html", 400.0, 300.0, Some(options())).unwrap();
        std::fs::remove_dir_all(&folder).ok();
        let (mut host, mut list) = (FakeHost::default(), DrawList::new());
        opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
        Rows { opened, host }
    }

    fn does(&mut self, kind: PointerKind, (x, y): (f32, f32)) {
        self.opened.view.pointer(&mut self.host, Pointer { kind, x, y, button: 0, notches: 0.0, shift: false });
    }

    /// One press in a row, and what is selected then.
    fn press(&mut self, row: usize) -> String {
        for kind in [PointerKind::Down, PointerKind::Up] {
            self.does(kind, (20.0, 30.0 * row as f32 + 15.0));
        }
        self.opened.view.selected_text()
    }

    /// Two quick presses in a row, the second held and drawn to another row.
    fn draw_by_words(&mut self, from: usize, to: usize) -> String {
        self.does(PointerKind::Down, (300.0, 285.0));
        self.does(PointerKind::Up, (300.0, 285.0));
        assert_eq!(self.press(from), "");
        let at = |row: usize| 30.0 * row as f32 + 15.0;
        self.does(PointerKind::Down, (20.0, at(from)));
        for step in 1..=4 {
            self.does(PointerKind::Move, (20.0, at(from) + (at(to) - at(from)) * step as f32 / 4.0));
        }
        self.does(PointerKind::Up, (20.0, at(to)));
        self.opened.view.selected_text()
    }
}

/// Presses on a button, a link or what is not to be selected neither select nor clear, however many (Chrome 152 was asked: one to
/// six at one place, with a word selected before and without).
#[test]
fn presses_on_a_button_select_nothing() {
    let mut rows = Rows::open("button-presses");
    for had in ["", "Words"] {
        for row in 1..=5 {
            // (Another place each time: the count begins again.)
            rows.press(6);
            if !had.is_empty() {
                rows.press(0);
                assert_eq!(rows.press(0), "Words");
            }
            for n in 1..=6 {
                assert_eq!(rows.press(row), had, "row {row}, press {n}");
            }
        }
    }
    // Beside them it selects as ever; Escape leaves what is selected, a press in plain text does not.
    assert_eq!(rows.press(6), "");
    assert_eq!((rows.press(6), rows.press(6)), ("Words".into(), "Words after them.".into()));
    let Rows { opened, host } = &mut rows;
    opened.view.key(host, keys::ESCAPE, keys::PRESS, 0);
    assert_eq!(opened.view.selected_text(), "Words after them.");
    assert_eq!(rows.press(0), "");
}

/// A double press that is held and drawn goes by whole words, into a button's text too, whichever way (Chrome 152's answers).
#[test]
fn a_double_press_draws_by_words() {
    let mut rows = Rows::open("draws-by-words");
    // (Between two buttons of a line this has a new line where Chrome has a space.)
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let all = "Words before the buttons. Add one Reset Off after it after it A link after it after it Words";
    for (from, to, selected) in [
        (0, 1, "Words before the buttons. Add"),
        (0, 2, "Words before the buttons. Add one Reset Off"),
        (0, 6, all),
        (6, 0, all),
        (6, 1, all.strip_prefix("Words before the buttons. ").unwrap()),
    ] {
        assert_eq!(words(&rows.draw_by_words(from, to)), selected, "from the row {from} to the row {to}");
    }
}

#[test]
fn dragging_an_unselectable_overlay_does_not_highlight_editor_or_sticky_text() {
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    let folder = std::env::temp_dir().join(format!("lilyframe-host-quickinput-drag-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let html = r#"<!DOCTYPE html>
    <style>
        body { margin: 0; }
        .workbench { user-select: none; -webkit-user-select: none; position: relative; width: 400px; height: 300px; }
        .editor { user-select: initial; -webkit-user-select: initial; height: 120px; }
        .sticky { height: 40px; }
        .selectable { user-select: text; height: 40px; }
        .quick-input { position: absolute; left: 80px; top: 140px; width: 240px; height: 80px; background: rgb(37, 37, 38); }
    </style>
    <body>
        <div class="workbench">
            <div class="editor">
                <div class="sticky">62 [ 76 {</div>
                <div class="selectable">code line</div>
            </div>
            <div class="quick-input">Search files by name</div>
        </div>
    </body>"#;
    std::fs::write(folder.join("index.html"), html).unwrap();
    let mut opts = options();
    opts.selection.background = 0xB3D7FFFF;
    let mut opened = lilyframe_host::open_site(folder.to_str().unwrap(), "index.html", 400.0, 300.0, Some(opts)).unwrap();
    std::fs::remove_dir_all(&folder).ok();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();

    // Press on `.quick-input` (a plain non-interactive `<div>` under `.workbench { user-select: none }`) and drag across `.sticky` and `.selectable`.
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Down, x: 150.0, y: 160.0, button: 0, notches: 0.0, shift: false });
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 150.0, y: 60.0, button: 0, notches: 0.0, shift: false });
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 40.0, y: 15.0, button: 0, notches: 0.0, shift: false });
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Up, x: 40.0, y: 15.0, button: 0, notches: 0.0, shift: false });

    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert_eq!(opened.view.selected_text(), "");
    assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::Rect && i.rgba == 0xB3D7FFFF).count(), 0);

    // Pressing directly on `.sticky` inside `.editor { user-select: initial }` under `.workbench { user-select: none }` must also stay unselectable (CSS UI 4 §3.10).
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Down, x: 10.0, y: 10.0, button: 0, notches: 0.0, shift: false });
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 120.0, y: 20.0, button: 0, notches: 0.0, shift: false });
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Up, x: 120.0, y: 20.0, button: 0, notches: 0.0, shift: false });
    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert_eq!(opened.view.selected_text(), "");
    assert_eq!(list.items.iter().filter(|i| i.kind == ItemKind::Rect && i.rgba == 0xB3D7FFFF).count(), 0);
}

#[test]
fn hover_rebase_keeps_canvas_bitmap_mapped_to_its_rebased_node() {
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    let folder = std::env::temp_dir().join(format!("lilyframe-host-hover-canvas-rebase-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let html = r#"<!DOCTYPE html>
    <style>
        body { margin: 0; }
        #btn { display: block; width: 120px; height: 40px; }
        #btn:hover::after { content: "!"; display: inline-block; width: 16px; }
        #minimap { display: block; width: 60px; height: 80px; margin-top: 10px; }
    </style>
    <body>
        <div id="btn">Run</div>
        <canvas id="minimap" width="60" height="80"></canvas>
    </body>"#;
    std::fs::write(folder.join("index.html"), html).unwrap();
    let mut opened = lilyframe_host::open_site(folder.to_str().unwrap(), "index.html", 400.0, 300.0, Some(options())).unwrap();
    std::fs::remove_dir_all(&folder).ok();

    let canvas_node_before = opened
        .view
        .page
        .nodes
        .iter()
        .position(|n| n.name.as_deref() == Some("minimap"))
        .expect("minimap canvas node");
    opened.view.set_canvas(7, Some(canvas_node_before), 2, 2, vec![255, 0, 0, 255].repeat(4));

    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    let imgs_before: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::Image).map(|i| i.rect).collect();
    assert_eq!(imgs_before.len(), 1, "canvas bitmap drawn before hover");

    // Hover `#btn` so `#btn:hover::after` inserts a generated box BEFORE `#minimap`, shifting `#minimap`'s node index via `View::rebase`.
    opened.view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 20.0, y: 20.0, button: 0, notches: 0.0, shift: false });
    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();

    let canvas_node_after = opened
        .view
        .page
        .nodes
        .iter()
        .position(|n| n.name.as_deref() == Some("minimap"))
        .expect("minimap canvas node after hover");
    assert!(canvas_node_after > canvas_node_before, "hover ::after must shift subsequent node indices");

    let imgs_after: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::Image).map(|i| i.rect).collect();
    assert_eq!(imgs_after.len(), 1, "canvas bitmap still drawn after hover rebase");
    assert_eq!(imgs_after[0], imgs_before[0], "canvas bitmap stays on `#minimap` instead of jumping to an earlier node");
}

/// A page much longer than the band painted around the window (`View::follow_paint_window`): 300 lines of 40 px under
/// a root that scrolls. Its far lines are not drawn at the top, are once the page is scrolled to its end (the band
/// follows the root's own scroll), and a selection of all of it, copied, holds every line, painted or not.
#[test]
fn a_page_longer_than_its_painted_band_draws_where_it_is_scrolled_and_copies_whole() {
    if !std::path::Path::new(ARIAL).exists() {
        return;
    }
    let mut root = block(0xFFFFFFFF);
    root.set_u32(32, 3); // overflow auto
    root.set_f64(560, 15.0); // scrollbar width
    let mut nodes = vec![box_node(-1, root, Some("#viewport"), vec![])];
    for i in 0..300 {
        let mut line = block(0);
        line.set_length(104, Length::Points(40.0));
        let at = nodes.len() as i32;
        nodes.push(box_node(0, line, None, vec![]));
        nodes.push(text_node(at, &format!("line{i}")));
    }
    let path = write("long", &bundle(&nodes, &[], &[]));
    let mut opened = lilyframe_host::open(&path, Some(options())).unwrap();
    let (mut host, mut list) = (FakeHost::default(), DrawList::new());
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    let glyphs = |list: &DrawList| list.items.iter().filter(|i| i.kind == ItemKind::Glyph).count();
    let at_top = glyphs(&list);
    assert!(at_top > 0, "the first lines drawn");
    assert!(opened.view.max_scroll_y() > 11_000.0);
    // At the end: the last lines drawn, the band moved with the root's scroll.
    opened.view.key(&mut host, keys::END, keys::PRESS, 0);
    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert!(glyphs(&list) > 0, "the last lines drawn");
    opened.view.key(&mut host, keys::HOME, keys::PRESS, 0);
    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert_eq!(glyphs(&list), at_top, "the same lines at the top again");
    // All of it selected and copied: the lines far below the band too.
    opened.view.select_all();
    let text = opened.view.selected_text();
    assert!(text.contains("line0") && text.contains("line150") && text.contains("line299"), "{}", &text[..text.len().min(200)]);
    opened.view.key(&mut host, keys::C, keys::PRESS, keys::MOD_CONTROL);
    assert!(host.clipboard.contains("line299"));
    // While the selection lasts the whole page is painted; drawn, it is still the window's.
    list.clear();
    opened.view.frame(&mut host, &mut list, bounds, 1.0).unwrap();
    assert!(glyphs(&list) > 0);
    std::fs::remove_file(path).ok();
}
