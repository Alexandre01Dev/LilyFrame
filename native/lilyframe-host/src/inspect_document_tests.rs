//! The inspector over an embedded document: a document of the core built here, as an application would build it, read
//! through the core's C ABI, answered in the application's coordinates.

use super::*;
use crate::core::Op;
use crate::draw::{DrawList, Rect};
use crate::scrollbar::Textures;
use crate::style::{Length, field, semantic};
use crate::view::{Glyph, Host, ImageTexture};

pub(crate) struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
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
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

/// A block box of the given size and colour, no padding, margin or gap.
pub(crate) fn block(width: f64, height: f64, rgba: u32) -> Style {
    let mut s = Style([0; STYLE_SIZE]);
    s.set_u32(0, crate::style::DISPLAY_BLOCK);
    s.set_u32(16, 4); // align-items stretch
    s.set_u32(24, 3); // align-content stretch
    s.set_u32(28, 2); // position static
    s.set_f64(56, 1.0); // shrink
    for at in [184, 200, 216, 232, 248, 264, 280, 296, 312, 328] {
        s.set_length(at, Length::Points(0.0));
    }
    s.set_length(88, Length::Points(width));
    s.set_length(104, Length::Points(height));
    s.set_rgba(rgba);
    s
}

/// A flex box laying its children out in a row (`column`: in a column).
pub(crate) fn flex(width: f64, height: f64, rgba: u32, column: bool) -> Style {
    let mut s = block(width, height, rgba);
    s.set_u32(0, crate::style::DISPLAY_FLEX);
    s.set_u32(4, if column { 2 } else { 0 });
    s
}

fn padding(s: &mut Style, v: f64) {
    for at in [216, 232, 248, 264] {
        s.set_length(at, Length::Points(v));
    }
}

fn margin(s: &mut Style, v: f64) {
    for at in [280, 296, 312, 328] {
        s.set_length(at, Length::Points(v));
    }
}

/// One node to insert: its style, its parent (an earlier node's index in the same batch), its role and its label.
pub(crate) struct Node {
    pub style: Style,
    pub parent: Option<u32>,
    pub role: u32,
    pub label: &'static str,
}

/// A document of the core, built from nodes, destroyed when dropped.
pub(crate) struct Doc {
    pub ptr: *mut core::Document,
    pub ids: Vec<NodeId>,
    pub revision: u64,
}

impl Doc {
    pub fn new(nodes: Vec<Node>) -> Doc {
        core::link();
        let mut ptr = std::ptr::null_mut();
        // SAFETY: a writable out slot.
        assert_eq!(unsafe { core::lf_ui_document_create(core::DOCUMENT_ABI, 0, &mut ptr) }, OK);
        let mut doc = Doc { ptr, ids: Vec::new(), revision: 0 };
        doc.insert(nodes);
        doc
    }

    /// Inserts nodes (a parent index names a node of this batch) and gives their identifiers.
    pub fn insert(&mut self, nodes: Vec<Node>) -> Vec<NodeId> {
        self.insert_under(None, nodes)
    }

    /// Inserts nodes, those without a parent in the batch under `under` (an existing node), or as the root.
    pub fn insert_under(&mut self, under: Option<NodeId>, nodes: Vec<Node>) -> Vec<NodeId> {
        let mut text = String::new();
        let ops: Vec<Op> = nodes
            .into_iter()
            .map(|node| {
                let mut style = node.style;
                style.set_u32(544, node.role);
                if !node.label.is_empty() {
                    style.set_u32(552, text.len() as u32);
                    style.set_u32(556, node.label.len() as u32);
                    text.push_str(node.label);
                }
                Op {
                    kind: core::OP_INSERT,
                    fields: field::ALL,
                    target: core::NodeRef::default(),
                    parent: node
                        .parent
                        .map_or_else(|| under.map_or(core::NodeRef::default(), core::NodeRef::existing), core::NodeRef::inserted),
                    before: core::NodeRef::default(),
                    style,
                    semantics: semantic::ALL,
                    extras: 0,
                    math: Default::default(),
                    multicol: Default::default(),
                }
            })
            .collect();
        let mut ids = vec![NodeId::default(); ops.len()];
        self.apply(&ops, &text, &mut ids);
        self.ids.extend(&ids);
        ids
    }

    /// Takes a node and everything under it out.
    pub fn remove(&mut self, node: NodeId) {
        let op = Op {
            kind: core::OP_REMOVE_SUBTREE,
            fields: 0,
            target: core::NodeRef::existing(node),
            parent: core::NodeRef::default(),
            before: core::NodeRef::default(),
            style: Style([0; STYLE_SIZE]),
            semantics: 0,
            extras: 0,
            math: Default::default(),
            multicol: Default::default(),
        };
        self.apply(&[op], "", &mut []);
    }

    fn apply(&mut self, ops: &[Op], text: &str, ids: &mut [NodeId]) {
        let mut commands = vec![core::SceneCommand::default(); 1024];
        let mut result = core::BatchResult::default();
        // SAFETY: a live document; every buffer live, distinct and as long as passed.
        let status = unsafe {
            core::lf_ui_document_apply(
                self.ptr,
                self.revision,
                ops.as_ptr(),
                ops.len() as u32,
                if text.is_empty() { std::ptr::null() } else { text.as_ptr() },
                text.len() as u32,
                if ids.is_empty() { std::ptr::null_mut() } else { ids.as_mut_ptr() },
                ids.len() as u32,
                commands.as_mut_ptr(),
                commands.len() as u32,
                None,
                std::ptr::null_mut(),
                &mut result,
            )
        };
        assert_eq!(status, OK, "{result:?}");
        self.revision = result.document_revision;
    }

    pub fn document(&self) -> DocumentRef {
        // SAFETY: the document lives as long as `self`, used by one call at a time.
        unsafe { DocumentRef::new(self.ptr) }.unwrap()
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        // SAFETY: made by `new`, destroyed once.
        unsafe { core::lf_ui_document_destroy(self.ptr) };
    }
}

const ROOT_RGBA: u32 = 0xF0F0_F0FF;
const DIALOG_RGBA: u32 = 0xFFFF_FFFF;
const BUTTON_RGBA: u32 = 0x22AA_22FF;
const ITEM_RGBA: u32 = 0x3366_CCFF;

/// A window (a column of 400 by 300, border-box, padded 10) holding a dialog (200 by 120, margin 5, border 2, rounded
/// 8) with an Apply button (80 by 24) and a hidden box, then a list of three items of 50 by 40 in a row.
pub(crate) fn sample() -> Doc {
    let mut root = flex(400.0, 300.0, ROOT_RGBA, true);
    root.set_u32(36, 1);
    padding(&mut root, 10.0);
    let mut dialog = block(200.0, 120.0, DIALOG_RGBA);
    margin(&mut dialog, 5.0);
    for at in [408, 416, 424, 432] {
        dialog.set_f64(at, 2.0);
    }
    dialog.set_border_rgba(0x0000_00FF);
    dialog.set_radii([8.0; 4]);
    let mut hidden = block(10.0, 10.0, 0xFF00_00FF);
    hidden.set_u32(0, crate::style::DISPLAY_NONE);
    let mut nodes = vec![
        Node { style: root, parent: None, role: 12, label: "Window" },
        Node { style: dialog, parent: Some(0), role: 13, label: "Settings" },
        Node { style: block(80.0, 24.0, BUTTON_RGBA), parent: Some(1), role: 1, label: "Apply" },
        Node { style: hidden, parent: Some(1), role: 0, label: "" },
        Node { style: flex(300.0, 40.0, 0, false), parent: Some(0), role: 10, label: "" },
    ];
    for _ in 0..3 {
        nodes.push(Node { style: block(50.0, 40.0, ITEM_RGBA), parent: Some(4), role: 11, label: "" });
    }
    Doc::new(nodes)
}

fn info() -> HostInfo {
    HostInfo {
        host: "Embedder".into(),
        title: "Settings".into(),
        url: "app://settings".into(),
        frame_ms: 4.0,
        fps: 60.0,
        memory_mb: 12.0,
    }
}

const BOUNDS: Rect = Rect::new(100.0, 50.0, 800.0, 600.0);

/// The document shown at (100, 50), twice its size.
fn target<'a>(doc: &Doc, page: &'a mut DocumentPage) -> DocumentTarget<'a> {
    DocumentTarget { document: doc.document(), page, bounds: BOUNDS, zoom: 2.0, info: info(), frames: 0 }
}

fn ask(inspector: &mut Inspector, t: &mut DocumentTarget, request: &str) -> Json {
    let answers = inspector.handle_document_batch(request, t);
    assert_eq!(answers.len(), 1, "{answers:?}");
    json::parse(&answers[0]).unwrap()
}

fn result(inspector: &mut Inspector, t: &mut DocumentTarget, request: &str) -> Json {
    let answer = ask(inspector, t, request);
    assert!(answer.get("error").is_none(), "{request}: {answer:?}");
    answer.get("result").cloned().unwrap()
}

fn name(doc: &Doc, index: usize) -> String {
    NodeRef::Core(key_of(doc.ids[index])).name()
}

fn rect_of(j: &Json) -> Vec<f64> {
    j.array().iter().map(|v| v.num().unwrap()).collect()
}

#[test]
fn hello_says_a_read_only_document() {
    let doc = sample();
    let mut page = DocumentPage::new();
    let mut t = target(&doc, &mut page);
    let mut inspector = Inspector::new();
    let hello = result(&mut inspector, &mut t, r#"{"id":1,"op":"hello"}"#);
    assert_eq!(hello.get("kind").and_then(Json::str), Some("core"));
    assert_eq!(hello.get("document").and_then(Json::boolean), Some(true));
    assert_eq!(hello.get("host").and_then(Json::str), Some("Embedder"));
    let features: Vec<&str> = hello.get("features").unwrap().array().iter().filter_map(Json::str).collect();
    for wanted in ["tree", "overlay", "pick", "describe", "paint", "stats", "query"] {
        assert!(features.contains(&wanted), "{wanted} in {features:?}");
    }
    for absent in ["edit", "console", "device", "rules"] {
        assert!(!features.contains(&absent), "{absent} not in {features:?}");
    }
}

#[test]
fn the_tree_walks_from_the_document_row() {
    let doc = sample();
    let mut page = DocumentPage::new();
    let mut t = target(&doc, &mut page);
    let mut inspector = Inspector::new();
    let root = result(&mut inspector, &mut t, r#"{"id":1,"op":"tree.root"}"#);
    assert_eq!(root.get("node").and_then(Json::str), Some(NodeRef::Core(DOCUMENT_KEY).name().as_str()));
    let rows = root.get("children").unwrap().array();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("node").and_then(Json::str), Some(name(&doc, 0).as_str()));
    assert_eq!(rows[0].get("tag").and_then(Json::str), Some("group"));
    assert_eq!(rows[0].get("children").and_then(Json::num), Some(2.0));
    assert_eq!(rows[0].get("attrs").unwrap().array()[0].array()[1].str(), Some("Window"));

    let kids = result(&mut inspector, &mut t, &format!(r#"{{"id":2,"op":"tree.children","node":"{}"}}"#, name(&doc, 1)));
    let kids = kids.array();
    assert_eq!(kids.len(), 2);
    assert_eq!(kids[0].get("tag").and_then(Json::str), Some("button"));
    assert_eq!(kids[0].get("shown").and_then(Json::boolean), Some(true));
    assert_eq!(kids[1].get("tag").and_then(Json::str), Some("box"));
    assert_eq!(kids[1].get("shown").and_then(Json::boolean), Some(false), "display: none");

    let path = result(&mut inspector, &mut t, &format!(r#"{{"id":3,"op":"tree.path","node":"{}"}}"#, name(&doc, 2)));
    let path: Vec<&str> = path.array().iter().filter_map(Json::str).collect();
    assert_eq!(path, [NodeRef::Core(DOCUMENT_KEY).name(), name(&doc, 0), name(&doc, 1), name(&doc, 2)]);

    let items = result(&mut inspector, &mut t, &format!(r#"{{"id":4,"op":"tree.children","node":"{}"}}"#, name(&doc, 4)));
    assert_eq!(items.array().iter().map(|r| r.get("tag").and_then(Json::str).unwrap()).collect::<Vec<_>>(), ["listitem"; 3]);
}

#[test]
fn describe_answers_in_the_applications_coordinates() {
    let doc = sample();
    let mut page = DocumentPage::new();
    let mut t = target(&doc, &mut page);
    let mut inspector = Inspector::new();
    let button = result(&mut inspector, &mut t, &format!(r#"{{"id":1,"op":"node.describe","node":"{}"}}"#, name(&doc, 2)));
    assert_eq!(button.get("label").and_then(Json::str), Some("button \"Apply\""));
    assert_eq!(button.get("editable").and_then(Json::boolean), Some(false));
    let b = button.get("box").unwrap();
    // The dialog's content starts at 10 + 5 + 2 = 17 in the document: (100 + 17 * 2, 50 + 17 * 2), twice 80 by 24.
    assert_eq!(rect_of(b.get("rect").unwrap()), [134.0, 84.0, 160.0, 48.0]);
    assert_eq!(b.get("width").and_then(Json::num), Some(80.0), "the box's own sizes stay the document's");
    let computed = button.get("computed").unwrap();
    let value = |k: &str| computed.get(k).and_then(|v| v.get("value")).and_then(Json::str).map(str::to_string);
    assert_eq!(value("background-color").as_deref(), Some("rgba(34, 170, 34, 1)"));
    assert_eq!(value("width").as_deref(), Some("80px"));
    assert_eq!(value("display").as_deref(), Some("block"));

    let dialog = result(&mut inspector, &mut t, &format!(r#"{{"id":2,"op":"node.describe","node":"{}"}}"#, name(&doc, 1)));
    let b = dialog.get("box").unwrap();
    assert_eq!(rect_of(b.get("rect").unwrap()), [130.0, 80.0, 408.0, 248.0]);
    assert_eq!(rect_of(b.get("margin").unwrap()), [5.0; 4]);
    assert_eq!(rect_of(b.get("border").unwrap()), [2.0; 4]);
    let computed = dialog.get("computed").unwrap();
    assert_eq!(computed.get("border-radius").and_then(|v| v.get("value")).and_then(Json::str), Some("8px 8px 8px 8px"));

    // The row lists where its three items are drawn.
    let row = result(&mut inspector, &mut t, &format!(r#"{{"id":3,"op":"node.describe","node":"{}"}}"#, name(&doc, 4)));
    let items: Vec<Vec<f64>> = row.get("layout").unwrap().get("items").unwrap().array().iter().map(rect_of).collect();
    let y = 50.0 + (10.0 + 5.0 + 124.0 + 5.0) * 2.0;
    assert_eq!(items, [vec![120.0, y, 100.0, 80.0], vec![220.0, y, 100.0, 80.0], vec![320.0, y, 100.0, 80.0]]);
    assert_eq!(row.get("computed").unwrap().get("flex-direction").and_then(|v| v.get("value")).and_then(Json::str), Some("row"));

    // A hidden box has no box; the document's row is the document.
    let hidden = result(&mut inspector, &mut t, &format!(r#"{{"id":4,"op":"node.describe","node":"{}"}}"#, name(&doc, 3)));
    assert!(hidden.get("box").is_none(), "{hidden:?}");
    let document = result(
        &mut inspector,
        &mut t,
        &format!(r#"{{"id":5,"op":"node.describe","node":"{}"}}"#, NodeRef::Core(DOCUMENT_KEY).name()),
    );
    assert_eq!(document.get("tag").and_then(Json::str), Some("#document"));
}

#[test]
fn paint_at_names_what_the_application_draws_topmost_first() {
    let doc = sample();
    let mut page = DocumentPage::new();
    let mut t = target(&doc, &mut page);
    let mut inspector = Inspector::new();
    // The middle of the button, in the application's coordinates.
    let at = result(&mut inspector, &mut t, r#"{"id":1,"op":"paint.at","x":214,"y":108}"#);
    let items = at.get("items").unwrap().array();
    assert!(items.len() >= 3, "{items:?}");
    assert_eq!(items[0].get("kind").and_then(Json::str), Some("fill"));
    assert_eq!(items[0].get("rgba").and_then(Json::str), Some(rgba_hex(BUTTON_RGBA).as_str()));
    assert_eq!(items[0].get("node").and_then(Json::str), Some(name(&doc, 2).as_str()));
    assert_eq!(items[0].get("label").and_then(Json::str), Some("button \"Apply\""));
    assert_eq!(rect_of(items[0].get("rect").unwrap()), [134.0, 84.0, 160.0, 48.0]);
    let nodes: Vec<&str> = items.iter().filter_map(|i| i.get("node").and_then(Json::str)).collect();
    let (button, dialog, root) = (name(&doc, 2), name(&doc, 1), name(&doc, 0));
    let first = |n: &str| nodes.iter().position(|x| *x == n).unwrap();
    assert!(first(&button) < first(&dialog) && first(&dialog) < first(&root), "{nodes:?}");
    // The dialog's fill is rounded.
    let dialog_fill = items.iter().find(|i| {
        i.get("node").and_then(Json::str) == Some(dialog.as_str()) && i.get("kind").and_then(Json::str) == Some("fill")
    });
    assert_eq!(dialog_fill.and_then(|i| i.get("radius")).and_then(Json::num), Some(8.0));

    // Outside the document: nothing.
    let outside = result(&mut inspector, &mut t, r#"{"id":2,"op":"paint.at","x":10,"y":10}"#);
    assert!(outside.get("items").unwrap().array().is_empty());
    // On the root only.
    let corner = result(&mut inspector, &mut t, r#"{"id":3,"op":"paint.at","x":104,"y":54}"#);
    let corner = corner.get("items").unwrap().array();
    assert_eq!(corner.len(), 1, "{corner:?}");
    assert_eq!(corner[0].get("node").and_then(Json::str), Some(root.as_str()));
}

#[test]
fn pick_mode_hovers_and_picks_in_the_applications_coordinates() {
    let doc = sample();
    let mut page = DocumentPage::new();
    let mut t = target(&doc, &mut page);
    let mut inspector = Inspector::new();
    assert!(!inspector.pick_document_pointer(&t, 214.0, 108.0, false), "not the inspector's while not picking");
    result(&mut inspector, &mut t, r#"{"id":1,"op":"overlay.pick","on":true}"#);
    assert!(inspector.pick_document_pointer(&t, 214.0, 108.0, false));
    assert!(inspector.pick_document_pointer(&t, 214.0, 108.0, true));
    let events = inspector.take_events();
    let button = name(&doc, 2);
    assert!(events.iter().any(|e| e.contains("\"hovered\"") && e.contains(&button)), "{events:?}");
    assert!(events.iter().any(|e| e.contains("\"picked\"") && e.contains(&button)), "{events:?}");
    assert_eq!(inspector.selected, Some(NodeRef::Core(key_of(doc.ids[2]))));
    assert!(!inspector.pick, "a press ends pick mode");
    // Outside the bounds, nothing is under the pointer.
    result(&mut inspector, &mut t, r#"{"id":2,"op":"overlay.pick","on":true}"#);
    assert!(inspector.pick_document_pointer(&t, 5.0, 5.0, true));
    assert_eq!(inspector.selected, Some(NodeRef::Core(key_of(doc.ids[2]))), "a press on nothing selects nothing");
}

#[test]
fn the_overlay_outlines_the_highlighted_node_where_it_is_drawn() {
    let doc = sample();
    let mut page = DocumentPage::new();
    let mut t = target(&doc, &mut page);
    let mut inspector = Inspector::new();
    let mut list = DrawList::new();
    inspector.draw_document_overlay(&mut t, &mut FakeHost, &mut list);
    assert!(list.items.is_empty(), "nothing highlighted, nothing drawn: {:?}", list.items);

    result(&mut inspector, &mut t, &format!(r#"{{"id":1,"op":"overlay.highlight","node":"{}"}}"#, name(&doc, 1)));
    let mut list = DrawList::new();
    inspector.draw_document_overlay(&mut t, &mut FakeHost, &mut list);
    let drawn = &list.items;
    // The dialog's content (200 by 120 twice, inside its border) and its border box (the accent line).
    assert!(drawn.iter().any(|i| i.rgba == CONTENT_TINT && i.rect == Rect::new(134.0, 84.0, 400.0, 240.0)), "{drawn:?}");
    assert!(drawn.iter().any(|i| i.rgba == ACCENT && i.rect == Rect::new(130.0, 80.0, 408.0, 248.0)), "{drawn:?}");
    assert!(drawn.iter().any(|i| i.rgba == MARGIN_TINT), "its margin");
    assert!(drawn.iter().any(|i| i.rgba == SCRIM), "the rest of the document dimmed");
    // Everything is clipped to the document's bounds.
    for item in drawn {
        let clip = usize::try_from(item.clip).ok().and_then(|c| list.clips.get(c)).copied();
        assert!(clip.is_some_and(|c| c.intersect(&BOUNDS) == c), "{item:?} {clip:?}");
    }
    assert!(drawn.iter().any(|i| i.texture == 7), "a tag drawn with the host's glyphs");

    // A paint highlight draws the rectangle the UI sends back.
    result(&mut inspector, &mut t, r#"{"id":2,"op":"overlay.highlight"}"#);
    result(&mut inspector, &mut t, r#"{"id":3,"op":"paint.highlight","rect":[134,84,160,48]}"#);
    let mut list = DrawList::new();
    inspector.draw_document_overlay(&mut t, &mut FakeHost, &mut list);
    assert!(list.items.iter().any(|i| i.rect.x <= 134.0 && i.rect.right() >= 294.0 && i.rect.y <= 84.0), "{:?}", list.items);
}

#[test]
fn edits_are_refused_and_the_document_is_left_alone() {
    let doc = sample();
    let mut page = DocumentPage::new();
    let mut t = target(&doc, &mut page);
    let mut inspector = Inspector::new();
    let button = name(&doc, 2);
    for request in [
        format!(r#"{{"id":1,"op":"style.set","node":"{button}","property":"width","value":"10px"}}"#),
        format!(r#"{{"id":2,"op":"node.hide","node":"{button}"}}"#),
        format!(r#"{{"id":3,"op":"node.remove","node":"{button}"}}"#),
        r#"{"id":4,"op":"undo"}"#.to_string(),
        r#"{"id":5,"op":"console.eval","code":"1"}"#.to_string(),
        r#"{"id":6,"op":"device.set","width":100}"#.to_string(),
        r#"{"id":7,"op":"dock","side":"right"}"#.to_string(),
        r#"{"id":8,"op":"no.such.op"}"#.to_string(),
    ] {
        let answer = ask(&mut inspector, &mut t, &request);
        assert!(answer.get("error").and_then(Json::str).is_some(), "{request}: {answer:?}");
    }
    let revision = doc.document().tree_info().unwrap().document_revision;
    assert_eq!(revision, doc.revision, "nothing applied");
    // An element's name or nonsense names nothing.
    for node in ["e1", "x", "n", ""] {
        let answer = ask(&mut inspector, &mut t, &format!(r#"{{"id":9,"op":"node.describe","node":"{node}"}}"#));
        assert!(answer.get("error").is_some(), "{node}: {answer:?}");
    }
    // Docking as a window is asked for: the embedder opens it.
    result(&mut inspector, &mut t, r#"{"id":10,"op":"dock","side":"window"}"#);
    assert_eq!(inspector.dock_request.as_deref(), Some("window"));
}

#[test]
fn query_finds_by_role_label_and_text() {
    let doc = sample();
    let mut page = DocumentPage::new();
    let mut t = target(&doc, &mut page);
    let mut inspector = Inspector::new();
    let found = result(&mut inspector, &mut t, r#"{"id":1,"op":"node.query","text":"apply"}"#);
    let nodes = found.get("nodes").unwrap().array();
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].get("node").and_then(Json::str), Some(name(&doc, 2).as_str()));
    let items = result(&mut inspector, &mut t, r#"{"id":2,"op":"node.query","text":"listitem","limit":2}"#);
    assert_eq!((items.get("count").and_then(Json::num), items.get("nodes").unwrap().array().len()), (Some(3.0), 2));
    let none = result(&mut inspector, &mut t, r#"{"id":3,"op":"node.query","text":""}"#);
    assert_eq!(none.get("count").and_then(Json::num), Some(0.0));
}

#[test]
fn a_removed_node_names_nothing_and_the_tree_is_read_again() {
    let mut doc = sample();
    let mut page = DocumentPage::new();
    let mut inspector = Inspector::new();
    let dialog = name(&doc, 1);
    {
        let mut t = target(&doc, &mut page);
        result(&mut inspector, &mut t, &format!(r#"{{"id":1,"op":"node.describe","node":"{dialog}"}}"#));
        assert_eq!(t.page.nodes().len(), 8);
    }
    let removed = doc.ids[1];
    doc.remove(removed);
    let mut t = target(&doc, &mut page);
    let answer = ask(&mut inspector, &mut t, &format!(r#"{{"id":2,"op":"node.describe","node":"{dialog}"}}"#));
    assert!(answer.get("error").is_some(), "{answer:?}");
    assert_eq!(t.page.nodes().len(), 5, "the dialog and its two children gone");
    assert!(t.page.entry(key_of(removed)).is_none());
    let root = result(&mut inspector, &mut t, &format!(r#"{{"id":3,"op":"tree.children","node":"{}"}}"#, name(&doc, 0)));
    assert_eq!(root.array().len(), 1, "only the row is left");
}

#[test]
fn stats_and_context_describe_the_document() {
    let doc = sample();
    let mut page = DocumentPage::new();
    let mut t = target(&doc, &mut page);
    let mut inspector = Inspector::new();
    let stats = result(&mut inspector, &mut t, r#"{"id":1,"op":"stats"}"#);
    assert_eq!(stats.get("pageNodes").and_then(Json::num), Some(8.0));
    assert_eq!(stats.get("fps").and_then(Json::num), Some(60.0));
    assert!(stats.get("kinds").unwrap().get("fill").and_then(Json::num).unwrap() >= 6.0, "{stats:?}");
    result(&mut inspector, &mut t, &format!(r#"{{"id":2,"op":"node.select","node":"{}"}}"#, name(&doc, 2)));
    let context = result(&mut inspector, &mut t, r#"{"id":3,"op":"agent.context"}"#);
    assert_eq!(context.get("selection").and_then(Json::str), Some(name(&doc, 2).as_str()));
    assert!(context.get("parent").and_then(Json::str).unwrap().contains("dialog \"Settings\""), "{context:?}");
    assert!(context.get("box").is_some());
}

/// A seeded generator (xorshift).
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// Any request, made of any op the protocol knows (and some it does not), any node name and any numbers, is answered
/// once, with a result or an error, and the document is never changed.
#[test]
fn seeded_random_requests_are_answered_and_change_nothing() {
    let mut doc = sample();
    let mut random = Seeded(0x1D5_EED5);
    // More nodes under the window's list: random boxes, some labelled.
    let mut nodes = Vec::new();
    for i in 0..60u32 {
        let parent = if i == 0 { None } else { Some(random.below(u64::from(i)) as u32) };
        let label = ["", "", "Ok", "Cancel", "ünïcode ✓", "a \"quoted\" label"][random.below(6) as usize];
        let style = if random.below(3) == 0 {
            flex(30.0, 20.0, 0x8080_80FF, random.below(2) == 0)
        } else {
            block(12.0, 8.0, 0x4040_40FF)
        };
        nodes.push(Node { style, parent, role: random.below(22) as u32, label });
    }
    let list = doc.ids[4];
    doc.insert_under(Some(list), nodes);
    let ops = [
        "hello",
        "tree.root",
        "tree.children",
        "tree.path",
        "overlay.highlight",
        "overlay.pick",
        "node.select",
        "node.describe",
        "node.query",
        "paint.at",
        "paint.highlight",
        "stats",
        "changes",
        "agent.context",
        "console.read",
        "dock",
        "close",
        "open",
        "prefs.set",
        "device.get",
        "device.set",
        "style.set",
        "undo",
        "console.eval",
        "bogus",
    ];
    let names: Vec<String> = doc
        .ids
        .iter()
        .map(|&id| NodeRef::Core(key_of(id)).name())
        .chain(["e3".into(), "n0".into(), "n99999999999".into(), "".into(), NodeRef::Core(DOCUMENT_KEY).name()])
        .collect();
    let mut page = DocumentPage::new();
    let mut inspector = Inspector::new();
    let revision = doc.revision;
    for round in 0..400 {
        let op = ops[random.below(ops.len() as u64) as usize];
        let node = &names[random.below(names.len() as u64) as usize];
        let (x, y) = (random.below(1200) as f64 - 100.0, random.below(900) as f64 - 100.0);
        let words = ["ok", "", "listitem", "<button>", "zz"][random.below(5) as usize];
        let request = match random.below(4) {
            0 => format!(r#"{{"id":{round},"op":"{op}"}}"#),
            1 => format!(r#"{{"id":{round},"op":"{op}","node":"{node}","x":{x},"y":{y}}}"#),
            2 => format!(
                r#"{{"id":{round},"op":"{op}","node":"{node}","on":{},"rect":[{x},{y},{},{}],"text":"{words}","side":"window"}}"#,
                random.below(2) == 0,
                random.below(300),
                random.below(300)
            ),
            _ => format!(
                r#"[{{"id":{round},"op":"{op}","node":"{node}"}},{{"id":"b{round}","op":"tree.children","node":"{node}"}}]"#
            ),
        };
        let mut t = target(&doc, &mut page);
        let answers = inspector.handle_document_batch(&request, &mut t);
        let expected = if request.starts_with('[') { 2 } else { 1 };
        assert_eq!(answers.len(), expected, "{request}");
        for answer in &answers {
            let parsed = json::parse(answer).unwrap_or_else(|| panic!("{request} gave {answer}"));
            assert!(parsed.get("result").is_some() != parsed.get("error").is_some(), "{request}: {answer}");
        }
        if random.below(8) == 0 {
            let mut list = DrawList::new();
            inspector.draw_document_overlay(&mut t, &mut FakeHost, &mut list);
            assert!(list.items.iter().all(|i| i.rect.w.is_finite() && i.rect.h.is_finite()));
        }
        if random.below(5) == 0 {
            inspector.pick_document_pointer(&t, x as f32, y as f32, random.below(3) == 0);
        }
    }
    assert_eq!(doc.document().tree_info().unwrap().document_revision, revision, "the document was never changed");
    // Malformed batches are answered too.
    let mut t = target(&doc, &mut page);
    for bad in ["", "{", "[", "null", "[1,2]", "\"x\"", "{\"op\":7}"] {
        let answers = inspector.handle_document_batch(bad, &mut t);
        assert!(!answers.is_empty(), "{bad}");
    }
}

#[test]
fn paint_hits_follow_transforms_and_clips() {
    let fill = |x: f32, y: f32, w: f32, h: f32| core::PaintCommand {
        kind: core::PAINT_FILL,
        rect: core::PaintRect { x, y, width: w, height: h },
        ..Default::default()
    };
    let clip = |x: f32, y: f32, w: f32, h: f32| core::PaintCommand {
        kind: core::PAINT_PUSH_CLIP,
        rect: core::PaintRect { x, y, width: w, height: h },
        ..Default::default()
    };
    let pop_clip = core::PaintCommand { kind: core::PAINT_POP_CLIP, ..Default::default() };
    // Scaled twice and moved by (100, 0): a 10 by 10 square at the origin covers 100..120 across.
    let transform = core::PaintCommand {
        kind: core::PAINT_PUSH_TRANSFORM,
        radii: [2.0, 0.0, 0.0, 2.0],
        rect: core::PaintRect { x: 100.0, y: 0.0, width: 0.0, height: 0.0 },
        ..Default::default()
    };
    let pop_transform = core::PaintCommand { kind: core::PAINT_POP_TRANSFORM, ..Default::default() };
    let flat = core::PaintCommand { kind: core::PAINT_PUSH_TRANSFORM, radii: [0.0; 4], ..Default::default() };
    let list = [
        fill(0.0, 0.0, 50.0, 50.0),     // 0
        transform,                      // 1
        fill(0.0, 0.0, 10.0, 10.0),     // 2
        pop_transform,                  // 3
        clip(0.0, 0.0, 20.0, 20.0),     // 4
        fill(0.0, 0.0, 40.0, 40.0),     // 5: only its top left quarter shows
        pop_clip,                       // 6
        flat,                           // 7
        fill(0.0, 0.0, 1000.0, 1000.0), // 8: drawn through a map that flattens the plane
        pop_transform,                  // 9
    ];
    let at = |x: f64, y: f64| paint_hits(&list, x, y).iter().map(|h| h.index).collect::<Vec<_>>();
    assert_eq!(at(10.0, 10.0), [0, 5]);
    assert_eq!(at(30.0, 30.0), [0], "outside the clip");
    assert_eq!(at(110.0, 10.0), [2], "inside the scaled square");
    assert_eq!(at(121.0, 10.0), Vec::<usize>::new());
    let hit = paint_hits(&list, 110.0, 10.0).pop().unwrap();
    assert_eq!(mapped_bounds(&hit.matrix, &list[2].rect), (100.0, 0.0, 20.0, 20.0));
    let clipped = paint_hits(&list, 10.0, 10.0).pop().unwrap();
    assert_eq!((clipped.clips, clipped.clip), (1, Some((0.0, 0.0, 20.0, 20.0))));
    // Unbalanced pops never underflow.
    let odd = [pop_clip, pop_transform, fill(0.0, 0.0, 5.0, 5.0)];
    assert_eq!(paint_hits(&odd, 1.0, 1.0).len(), 1);
}
