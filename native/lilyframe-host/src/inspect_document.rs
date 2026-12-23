//! The inspector over a retained document that an application embeds in its own process (docs/inspector.md,
//! milestone 2). There is no page, no DOM and no view here: only the core's document, which the application builds
//! and draws itself. The inspector reads it through the core's C ABI:
//!
//! - its whole tree (`lf_ui_document_read_tree`), kept until the document's revision changes;
//! - each node's style as the application sent it (`lf_ui_document_read_styles`) and its boxes (`read_boxes`);
//! - its paint list (`read_paint`), which is what the application draws: `paint.at` reads it;
//! - the node under a point (`hit_test`), for pick mode.
//!
//! Nodes are named `n<key>`, the key being the node's slot and generation, so a name stays the node's own for as long
//! as it lives, and names nothing once it is removed. The document's own root is shown under `n` + [`DOCUMENT_KEY`], a
//! row that stands for the document itself, as a page's tree starts at its document node.
//!
//! Coordinates: the application draws the document at an origin and a zoom inside the bounds it gives each frame
//! ([`DocumentTarget`]). Every rectangle answered (`node.describe`'s box, `paint.at`'s items) and every point asked
//! (`paint.at`, pick mode) is in the application's coordinates, the overlay's draw items too, so a rectangle the UI
//! sends back (`paint.highlight`) is drawn where it was read.
//!
//! The document is read, never changed: there is nothing to edit, hide, remove or undo.

use super::*;
use crate::core::{
    self, BUFFER_TOO_SMALL, LayoutBox, NodeId, OK, PaintCommand, PaintGlyph, PaintInfo, PointerResult, TreeInfo, TreeNode,
};
use crate::draw::{Tilt, composed, drawn_corners, undone};
use crate::style::{STYLE_SIZE, Style};

/// The key of the row that stands for the document itself (its tree's top, above the document's root node).
pub const DOCUMENT_KEY: usize = usize::MAX;

/// The most a tree read may ask for: a document's node limit, and its strings' bytes.
const MAX_TREE_NODES: u32 = core::DOCUMENT_MAX_NODES;
const MAX_TREE_TEXT: u32 = 256 << 20;
/// The most a paint read may ask for (as the host's document reads: past what any document draws).
const MAX_PAINT_COMMANDS: u32 = 1 << 22;
const MAX_PAINT_GLYPHS: u32 = 1 << 24;
/// The flex or grid items a box outlines, the children its layout lists.
const MAX_ITEMS: usize = 256;

/// A protocol node's key for a core node: its slot and generation.
pub fn key_of(node: NodeId) -> usize {
    ((u64::from(node.generation) << 32) | u64::from(node.slot)) as usize
}

/// The core's functions the inspector reads a document with: those of the core linked into this library
/// ([`CoreReader::LINKED`]), or those of another copy of the core the application loaded on its own (a
/// `liblilyframe_ui` beside this library), which must then be the ones its documents were made by. Each function reads
/// a document through the copy that made it, so a document is never read with another copy's idea of its layout.
#[derive(Clone, Copy, Debug)]
pub struct CoreReader {
    /// `lf_ui_document_abi_version`: the reader is taken only at this crate's [`core::DOCUMENT_ABI`].
    pub abi_version: unsafe extern "C" fn() -> u32,
    pub read_tree: unsafe extern "C" fn(*mut core::Document, *mut TreeNode, u32, *mut u8, u32, *mut TreeInfo) -> u32,
    pub read_boxes:
        unsafe extern "C" fn(*mut core::Document, *const NodeId, u32, *mut LayoutBox, u32, *mut PointerResult) -> u32,
    pub read_styles:
        unsafe extern "C" fn(*mut core::Document, *const NodeId, u32, *mut Style, u32, *mut PointerResult) -> u32,
    pub hit_test:
        unsafe extern "C" fn(*mut core::Document, *const core::Point, u32, *mut NodeId, u32, *mut PointerResult) -> u32,
    pub read_paint:
        unsafe extern "C" fn(*mut core::Document, *mut PaintCommand, u32, *mut PaintGlyph, u32, *mut PaintInfo) -> u32,
}

unsafe extern "C" fn linked_abi_version() -> u32 {
    // SAFETY: takes nothing, cannot fail.
    unsafe { core::lf_ui_document_abi_version() }
}

impl CoreReader {
    /// The core linked into this library.
    pub const LINKED: CoreReader = CoreReader {
        abi_version: linked_abi_version,
        read_tree: core::lf_ui_document_read_tree,
        read_boxes: core::lf_ui_document_read_boxes,
        read_styles: core::lf_ui_document_read_styles,
        hit_test: core::lf_ui_document_hit_test,
        read_paint: core::lf_ui_document_read_paint,
    };

    /// Whether the core behind these functions lays its structures out as this crate reads them.
    pub fn compatible(&self) -> bool {
        // SAFETY: the reader's maker promised the core's functions (`DocumentRef::with_reader`); this one takes nothing.
        unsafe { (self.abi_version)() == core::DOCUMENT_ABI }
    }
}

impl Default for CoreReader {
    fn default() -> Self {
        CoreReader::LINKED
    }
}

/// A pointer to a document of the core, which the application owns, and the core's functions it is read with.
#[derive(Clone, Copy, Debug)]
pub struct DocumentRef(*mut core::Document, CoreReader);

impl DocumentRef {
    /// # Safety
    /// `document` is null or a live `lf_ui_document` made by the core this library links (its `lf_ui_document_create`),
    /// used by no other call while this value is, and alive for as long as it is used.
    pub unsafe fn new(document: *mut core::Document) -> Option<DocumentRef> {
        (!document.is_null()).then_some(DocumentRef(document, CoreReader::LINKED))
    }

    /// A document of the core whose functions `reader` holds (another copy than this library's, loaded by the
    /// application), refused when that core's document ABI is not this crate's.
    ///
    /// # Safety
    /// As for [`DocumentRef::new`], with the core whose functions `reader` holds in place of the linked one: the document
    /// was made by that core's `lf_ui_document_create`, and the functions are that core's exports of their names.
    pub unsafe fn with_reader(document: *mut core::Document, reader: CoreReader) -> Option<DocumentRef> {
        (!document.is_null() && reader.compatible()).then_some(DocumentRef(document, reader))
    }

    /// The document's address: the tree kept is read again for another document.
    pub fn address(&self) -> usize {
        self.0 as usize
    }

    /// The tree's counts and the document's revision, nothing copied.
    pub fn tree_info(&self) -> Option<TreeInfo> {
        let mut info = TreeInfo::default();
        // SAFETY: a live document (`new`); no buffer, a writable info.
        let status =
            unsafe { (self.1.read_tree)(self.0, std::ptr::null_mut(), 0, std::ptr::null_mut(), 0, &mut info) };
        matches!(status, OK | BUFFER_TOO_SMALL).then_some(info)
    }

    /// The whole tree into `nodes` and `text` (grown as the core asks, within its limits).
    pub fn read_tree(&self, nodes: &mut Vec<TreeNode>, text: &mut Vec<u8>) -> Option<TreeInfo> {
        // (A third try only if the document changed between two reads, which nothing does while it is lent here.)
        for _ in 0..3 {
            let mut info = TreeInfo::default();
            let (node_ptr, text_ptr) = (
                if nodes.is_empty() { std::ptr::null_mut() } else { nodes.as_mut_ptr() },
                if text.is_empty() { std::ptr::null_mut() } else { text.as_mut_ptr() },
            );
            // SAFETY: a live document; the buffers live, distinct and as long as passed.
            let status = unsafe {
                (self.1.read_tree)(self.0, node_ptr, nodes.len() as u32, text_ptr, text.len() as u32, &mut info)
            };
            if status == OK {
                nodes.truncate(info.node_count as usize);
                text.truncate(info.text_bytes as usize);
                return Some(info);
            }
            if status != BUFFER_TOO_SMALL || info.node_count > MAX_TREE_NODES || info.text_bytes > MAX_TREE_TEXT {
                return None;
            }
            nodes.resize(info.node_count as usize, TreeNode::default());
            text.resize(info.text_bytes as usize, 0);
        }
        None
    }

    /// A node's boxes, when it has some (laid out, displayed).
    pub fn layout_box(&self, node: NodeId) -> Option<LayoutBox> {
        let mut boxes = [LayoutBox::default()];
        let mut result = PointerResult::default();
        // SAFETY: a live document; one identifier, room for one box.
        let status = unsafe { (self.1.read_boxes)(self.0, &node, 1, boxes.as_mut_ptr(), 1, &mut result) };
        (status == OK && boxes[0].flags & core::BOX_LAID_OUT != 0).then_some(boxes[0])
    }

    /// Each node's style as the application sent it (all zero for a node no longer in the document).
    pub fn styles(&self, nodes: &[NodeId]) -> Vec<Style> {
        let mut styles = vec![Style([0; STYLE_SIZE]); nodes.len()];
        if nodes.is_empty() {
            return styles;
        }
        let mut result = PointerResult::default();
        // SAFETY: a live document; as many styles as identifiers.
        let status = unsafe {
            (self.1.read_styles)(
                self.0,
                nodes.as_ptr(),
                nodes.len() as u32,
                styles.as_mut_ptr(),
                styles.len() as u32,
                &mut result,
            )
        };
        if status != OK {
            styles.iter_mut().for_each(|s| *s = Style([0; STYLE_SIZE]));
        }
        styles
    }

    /// The node at a point of the document, as the core hit-tests (every box, painted or not).
    pub fn hit(&self, x: f64, y: f64) -> Option<NodeId> {
        let point = core::Point { x, y };
        let mut hit = NodeId::default();
        let mut result = PointerResult::default();
        // SAFETY: a live document; one point, room for one hit.
        let status = unsafe { (self.1.hit_test)(self.0, &point, 1, &mut hit, 1, &mut result) };
        (status == OK && !hit.is_none()).then_some(hit)
    }

    /// The paint list, what the application draws, into `commands` and `glyphs`.
    pub fn read_paint(&self, commands: &mut Vec<PaintCommand>, glyphs: &mut Vec<PaintGlyph>) -> Option<PaintInfo> {
        for _ in 0..3 {
            let mut info = PaintInfo::default();
            let (command_ptr, glyph_ptr) = (
                if commands.is_empty() { std::ptr::null_mut() } else { commands.as_mut_ptr() },
                if glyphs.is_empty() { std::ptr::null_mut() } else { glyphs.as_mut_ptr() },
            );
            // SAFETY: a live document; the buffers live, distinct and as long as passed.
            let status = unsafe {
                (self.1.read_paint)(
                    self.0,
                    command_ptr,
                    commands.len() as u32,
                    glyph_ptr,
                    glyphs.len() as u32,
                    &mut info,
                )
            };
            if status == OK {
                commands.truncate(info.command_count as usize);
                glyphs.truncate(info.glyph_count as usize);
                return Some(info);
            }
            if status != BUFFER_TOO_SMALL || info.command_count > MAX_PAINT_COMMANDS || info.glyph_count > MAX_PAINT_GLYPHS {
                return None;
            }
            commands.resize(info.command_count as usize, PaintCommand::default());
            glyphs.resize(info.glyph_count as usize, PaintGlyph::default());
        }
        None
    }
}

/// The document's tree as last read, and what the inspector keeps between frames.
#[derive(Default)]
pub struct DocumentPage {
    /// The document it was read from, and the counts and revision then.
    address: usize,
    info: TreeInfo,
    read: bool,
    nodes: Vec<TreeNode>,
    text: Vec<u8>,
    /// The document's identifier half (every node of a document has the same).
    epoch: u64,
    /// Each node's entry by its key.
    entries: HashMap<usize, u32>,
    /// Each entry's children's entries: `kids[kid_start[e]..kid_start[e + 1]]`.
    kid_start: Vec<u32>,
    kids: Vec<u32>,
    /// The paint list's room, kept from one read to the next.
    commands: Vec<PaintCommand>,
    glyphs: Vec<PaintGlyph>,
}

impl DocumentPage {
    pub fn new() -> DocumentPage {
        DocumentPage::default()
    }

    /// Reads the tree again when the document changed since (another document, another revision or other counts).
    /// False when the core refused it (the tree is then empty).
    pub fn refresh(&mut self, document: DocumentRef) -> bool {
        let Some(info) = document.tree_info() else {
            self.forget();
            return false;
        };
        if self.read && self.address == document.address() && self.info == info {
            return true;
        }
        let Some(info) = document.read_tree(&mut self.nodes, &mut self.text) else {
            self.forget();
            return false;
        };
        self.address = document.address();
        self.info = info;
        self.read = true;
        self.epoch = self.nodes.first().map_or(0, |n| n.node.document);
        self.entries.clear();
        self.entries.extend(self.nodes.iter().enumerate().map(|(e, n)| (key_of(n.node), e as u32)));
        // Children in tree order: counted by parent, then placed (a node's entry comes before its children's).
        let count = self.nodes.len();
        self.kid_start.clear();
        self.kid_start.resize(count + 1, 0);
        for n in &self.nodes {
            if let Some(slot) = self.kid_start.get_mut(n.parent as usize + 1) {
                *slot += 1;
            }
        }
        for e in 0..count {
            self.kid_start[e + 1] += self.kid_start[e];
        }
        self.kids.clear();
        self.kids.resize(self.kid_start[count] as usize, 0);
        let mut fill = self.kid_start.clone();
        for (e, n) in self.nodes.iter().enumerate() {
            if let Some(at) = fill.get_mut(n.parent as usize) {
                self.kids[*at as usize] = e as u32;
                *at += 1;
            }
        }
        true
    }

    fn forget(&mut self) {
        self.read = false;
        self.nodes.clear();
        self.text.clear();
        self.entries.clear();
        self.kid_start.clear();
        self.kids.clear();
    }

    /// The nodes in tree order.
    pub fn nodes(&self) -> &[TreeNode] {
        &self.nodes
    }

    /// The document's revision when the tree was read.
    pub fn revision(&self) -> u64 {
        self.info.document_revision
    }

    pub fn entry(&self, key: usize) -> Option<usize> {
        self.entries.get(&key).map(|&e| e as usize)
    }

    /// The identifier of a node by its key (as of the last read: a node removed since names nothing in the core).
    pub fn id_of(&self, key: usize) -> NodeId {
        let key = key as u64;
        NodeId { document: self.epoch, slot: key as u32, generation: (key >> 32) as u32 }
    }

    pub fn children(&self, entry: usize) -> &[u32] {
        match (self.kid_start.get(entry), self.kid_start.get(entry + 1)) {
            (Some(&a), Some(&b)) => &self.kids[a as usize..b as usize],
            _ => &[],
        }
    }

    fn string(&self, start: u32, length: u32) -> &str {
        let (a, b) = (start as usize, start as usize + length as usize);
        self.text.get(a..b).and_then(|bytes| std::str::from_utf8(bytes).ok()).unwrap_or("")
    }

    /// A text leaf's string (empty for none).
    pub fn text_of(&self, entry: usize) -> &str {
        let n = &self.nodes[entry];
        if n.flags & core::TREE_TEXT == 0 { "" } else { self.string(n.text_start, n.text_length) }
    }

    /// A node's label (empty for none).
    pub fn label_of(&self, entry: usize) -> &str {
        let n = &self.nodes[entry];
        if n.flags & core::TREE_LABEL == 0 { "" } else { self.string(n.label_start, n.label_length) }
    }

    /// What the tree calls a node: its role, `#text` for a text leaf, `box` for a node with neither.
    pub fn tag_of(&self, entry: usize) -> &'static str {
        let n = &self.nodes[entry];
        match role_name(n.role) {
            Some(role) => role,
            None if n.flags & core::TREE_TEXT != 0 => "#text",
            None => "box",
        }
    }

    /// How a node is named in a list (a search's, the paint pane's) and on the overlay's tag: its tag, and its label or
    /// the start of its text.
    pub fn name_of(&self, entry: usize) -> String {
        let tag = self.tag_of(entry);
        let words = match self.label_of(entry) {
            "" => self.text_of(entry),
            label => label,
        };
        if words.trim().is_empty() { tag.to_string() } else { format!("{tag} \"{}\"", preview(words, 40)) }
    }
}

/// A role's name as ARIA spells it, None for none.
pub fn role_name(role: u32) -> Option<&'static str> {
    Some(match role {
        1 => "button",
        2 => "checkbox",
        3 => "radio",
        4 => "switch",
        5 => "link",
        6 => "text",
        7 => "textbox",
        8 => "heading",
        9 => "img",
        10 => "list",
        11 => "listitem",
        12 => "group",
        13 => "dialog",
        14 => "slider",
        15 => "progressbar",
        16 => "tab",
        17 => "tablist",
        18 => "tabpanel",
        19 => "menu",
        20 => "menuitem",
        21 => "scrollarea",
        _ => return None,
    })
}

/// A document lent for one frame's requests and overlay, and where the application draws it.
pub struct DocumentTarget<'a> {
    pub document: DocumentRef,
    pub page: &'a mut DocumentPage,
    /// Where the document is shown, in the application's coordinates: the overlay is clipped to it and dims the rest of
    /// it. The document's origin is at its top left.
    pub bounds: Rect,
    /// The application's units a document unit (1: drawn as laid out).
    pub zoom: f32,
    pub info: HostInfo,
    /// The frames the application has drawn with the inspector on (`stats`).
    pub frames: u64,
}

impl DocumentTarget<'_> {
    /// A rectangle of the document in the application's coordinates.
    pub fn to_view(&self, x: f64, y: f64, w: f64, h: f64) -> Rect {
        let z = f64::from(self.zoom);
        Rect::new(
            (f64::from(self.bounds.x) + x * z) as f32,
            (f64::from(self.bounds.y) + y * z) as f32,
            (w * z) as f32,
            (h * z) as f32,
        )
    }

    /// A point of the application in the document's coordinates.
    pub fn to_document(&self, x: f32, y: f32) -> (f64, f64) {
        let z = f64::from(self.zoom.max(1e-6));
        ((f64::from(x) - f64::from(self.bounds.x)) / z, (f64::from(y) - f64::from(self.bounds.y)) / z)
    }

    /// A node's border box where it is drawn, in the application's coordinates, and its boxes.
    pub fn drawn(&self, key: usize) -> Option<(Rect, LayoutBox)> {
        if key == DOCUMENT_KEY {
            return None;
        }
        let b = self.document.layout_box(self.page.id_of(key))?;
        Some((self.to_view(b.drawn_x, b.drawn_y, b.drawn_width, b.drawn_height), b))
    }

    /// The node the application shows at a point of its own (None outside the document's bounds).
    pub fn node_at(&self, x: f32, y: f32) -> Option<NodeRef> {
        if !self.bounds.contains(x, y) {
            return None;
        }
        let (dx, dy) = self.to_document(x, y);
        self.document.hit(dx, dy).map(|id| NodeRef::Core(key_of(id)))
    }
}

/// A protocol node's key on a document (`n<key>`; an element's name names nothing here).
fn document_key(request: &Json) -> Result<usize, String> {
    match request.get("node").and_then(Json::str).and_then(NodeRef::parse) {
        Some(NodeRef::Core(key)) => Ok(key),
        _ => Err("no such node".to_string()),
    }
}

/// A key's entry in the tree as read, or why it has none.
fn entry_of(t: &DocumentTarget, key: usize) -> Result<usize, String> {
    t.page.entry(key).ok_or_else(|| "no such node (removed from the document?)".to_string())
}

/// The kinds of the core's paint commands, as `paint.at` names them (None: a command that draws nothing).
fn paint_kind(kind: u32) -> Option<&'static str> {
    match kind {
        core::PAINT_FILL => Some("fill"),
        core::PAINT_BORDER => Some("border"),
        core::PAINT_TEXT => Some("text"),
        core::PAINT_CONTENT => Some("content"),
        core::PAINT_OUTLINE => Some("outline"),
        core::PAINT_COLUMN_RULE => Some("column-rule"),
        _ => None,
    }
}

const IDENTITY: Tilt = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The point a map undone (`undone`) finds under (`x`, `y`): none behind the eye.
fn under(back: &Tilt, x: f64, y: f64) -> Option<(f64, f64)> {
    let [u, v, near] = back.map(|row| row[0] * x + row[1] * y + row[2]);
    (near > 0.0).then_some((u / near, v / near))
}

/// The bounds of a rectangle drawn through a map.
fn mapped_bounds(m: &Tilt, r: &core::PaintRect) -> (f64, f64, f64, f64) {
    let (x, y) = (f64::from(r.x), f64::from(r.y));
    let (corners, count) = drawn_corners(m, [x, y, x + f64::from(r.width), y + f64::from(r.height)]);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for [cx, cy, _] in &corners[..count] {
        (x0, y0, x1, y1) = (x0.min(*cx), y0.min(*cy), x1.max(*cx), y1.max(*cy));
    }
    if count == 0 { (0.0, 0.0, 0.0, 0.0) } else { (x0, y0, x1 - x0, y1 - y0) }
}

fn inside(r: &core::PaintRect, x: f64, y: f64) -> bool {
    x >= f64::from(r.x)
        && y >= f64::from(r.y)
        && x < f64::from(r.x) + f64::from(r.width)
        && y < f64::from(r.y) + f64::from(r.height)
}

/// One paint command over a point: its index, the map and clip it was drawn through (the clip's bounds, in the
/// document's coordinates), how many clips held it.
struct PaintHit {
    index: usize,
    matrix: Tilt,
    clip: Option<(f64, f64, f64, f64)>,
    clips: usize,
}

/// Every command of a paint list over a point of the document, in paint order (the topmost last). A command is over it
/// when the point, taken back through the command's map, is inside its rectangle and inside every clip around it.
fn paint_hits(commands: &[PaintCommand], x: f64, y: f64) -> Vec<PaintHit> {
    // The maps in force (each composed with those around it), each with what undoes it (None: it flattens the plane, nothing
    // drawn through it is under any point) and, of a plane seen in depth, what its context is in.
    let mut maps: Vec<(Tilt, Option<Tilt>, Option<Tilt>)> = vec![(IDENTITY, Some(IDENTITY), None)];
    // The clips in force: whether the point is inside it and every clip around it, and its bounds in the document.
    let mut clips: Vec<(bool, (f64, f64, f64, f64))> = Vec::new();
    let mut hits = Vec::new();
    for (index, c) in commands.iter().enumerate() {
        let (m, back, _) = *maps.last().unwrap_or(&(IDENTITY, Some(IDENTITY), None));
        let local = back.and_then(|back| under(&back, x, y));
        match c.kind {
            core::PAINT_PUSH_TRANSFORM => {
                let plane = c.flags & core::PAINT_PLANE != 0;
                let outside = maps.iter().rev().find_map(|map| map.2).filter(|_| c.flags & core::PAINT_PLANE_INSIDE != 0);
                let around = if plane { outside.unwrap_or(m) } else { m };
                let next = composed(&around, &crate::planes::map_of(c, (0.0, 0.0)));
                maps.push((next, undone(&next), plane.then_some(around)));
            }
            core::PAINT_POP_TRANSFORM => {
                if maps.len() > 1 {
                    maps.pop();
                }
            }
            core::PAINT_PUSH_CLIP => {
                let held = clips.last().is_none_or(|c| c.0) && local.is_some_and(|(lx, ly)| inside(&c.rect, lx, ly));
                let mut bounds = mapped_bounds(&m, &c.rect);
                if let Some(&(_, (px, py, pw, ph))) = clips.last() {
                    let (x0, y0) = (bounds.0.max(px), bounds.1.max(py));
                    let (x1, y1) = ((bounds.0 + bounds.2).min(px + pw), (bounds.1 + bounds.3).min(py + ph));
                    bounds = (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0));
                }
                clips.push((held, bounds));
            }
            core::PAINT_POP_CLIP => {
                clips.pop();
            }
            kind if paint_kind(kind).is_some() => {
                if clips.last().is_none_or(|c| c.0) && local.is_some_and(|(lx, ly)| inside(&c.rect, lx, ly)) {
                    hits.push(PaintHit { index, matrix: m, clip: clips.last().map(|c| c.1), clips: clips.len() });
                }
            }
            _ => {}
        }
    }
    hits
}

/// A node's corners in a border box of this size: its style's radii (in the document's units, times `zoom`), scaled down
/// together so that no two meet on a side.
fn radii_in(style: &Style, width: f32, height: f32, zoom: f32) -> Corners {
    let r = style.radii().map(|v| v.max(0.0) as f32 * zoom);
    let mut f = 1.0f32;
    for (length, sum) in [(width, r[0] + r[1]), (width, r[3] + r[2]), (height, r[0] + r[3]), (height, r[1] + r[2])] {
        if sum > 0.0 {
            f = f.min(length / sum);
        }
    }
    r.map(|v| v * f)
}

fn length_text(l: crate::style::Length) -> String {
    match l {
        crate::style::Length::Auto => "auto".into(),
        crate::style::Length::Points(p) => format!("{}px", (p * 100.0).round() / 100.0),
        crate::style::Length::Percent(p) => format!("{}%", (p * 100.0).round() / 100.0),
    }
}

fn colour_text(rgba: u32) -> String {
    let a = (rgba & 0xFF) as f64 / 255.0;
    format!("rgba({}, {}, {}, {})", rgba >> 24, (rgba >> 16) & 0xFF, (rgba >> 8) & 0xFF, (a * 1000.0).round() / 1000.0)
}

fn direction_name(d: u32) -> &'static str {
    match d {
        0 => "row",
        1 => "row-reverse",
        2 => "column",
        3 => "column-reverse",
        _ => "other",
    }
}

fn wrap_name(w: u32) -> &'static str {
    match w {
        0 => "nowrap",
        1 => "wrap",
        2 => "wrap-reverse",
        3 => "balance",
        4 => "wrap-reverse balance",
        _ => "other",
    }
}

fn justify_name(j: u32) -> &'static str {
    match j & 0xFF {
        0 => "flex-start",
        1 => "flex-end",
        2 => "center",
        3 => "space-between",
        4 => "space-around",
        5 => "space-evenly",
        6 => "stretch",
        7 => "baseline",
        8 => "last baseline",
        _ => "other",
    }
}

fn align_name(a: u32) -> &'static str {
    match a & 0xFF {
        0 => "auto",
        1 => "flex-start",
        2 => "flex-end",
        3 => "center",
        4 => "stretch",
        5 => "baseline",
        6 => "normal",
        7 => "last baseline",
        _ => "other",
    }
}

impl Inspector {
    /// Answers a batch of requests (a JSON array, or one request) about an embedded document: one answer per request, in
    /// order, as JSON texts.
    pub fn handle_document_batch(&mut self, batch: &str, t: &mut DocumentTarget) -> Vec<String> {
        let Some(parsed) = json::parse_limited(batch, 32) else {
            return vec![json::stringify(&obj(vec![("error", s("malformed request"))]))];
        };
        let requests: Vec<Json> = match parsed {
            Json::Array(a) => a,
            one => vec![one],
        };
        t.page.refresh(t.document);
        requests.iter().map(|r| json::stringify(&self.handle_document(r, t))).collect()
    }

    /// Answers one request about an embedded document: `{"id": n, "result": …}` or `{"id": n, "error": "…"}`.
    pub fn handle_document(&mut self, request: &Json, t: &mut DocumentTarget) -> Json {
        let id = request.get("id").cloned().unwrap_or(Json::Null);
        let op = request.get("op").and_then(Json::str).unwrap_or("");
        match self.answer_document(op, request, t) {
            Ok(result) => obj(vec![("id", id), ("result", result)]),
            Err(e) => obj(vec![("id", id), ("error", s(e))]),
        }
    }

    fn answer_document(&mut self, op: &str, r: &Json, t: &mut DocumentTarget) -> Result<Json, String> {
        match op {
            "hello" => Ok(self.document_hello(t)),
            "tree.root" => {
                let children = Self::document_children(t, DOCUMENT_KEY);
                Ok(obj(vec![("node", s(NodeRef::Core(DOCUMENT_KEY).name())), ("children", Json::Array(children))]))
            }
            "tree.children" => {
                let key = document_key(r)?;
                Ok(Json::Array(Self::document_children(t, key)))
            }
            "tree.path" => {
                let key = document_key(r)?;
                Ok(Json::Array(Self::document_path(t, key)?.into_iter().map(|k| s(NodeRef::Core(k).name())).collect()))
            }
            "overlay.highlight" => {
                self.highlight = match r.get("node").and_then(Json::str).and_then(NodeRef::parse) {
                    Some(NodeRef::Core(key)) if key != DOCUMENT_KEY => Some(NodeRef::Core(key)),
                    _ => None,
                };
                self.quiet = r.get("quiet").and_then(Json::boolean) == Some(true);
                Ok(ok())
            }
            "overlay.pick" => {
                self.pick = r.get("on").and_then(Json::boolean).unwrap_or(!self.pick);
                if !self.pick {
                    self.highlight = self.selected;
                    self.quiet = true;
                }
                Ok(obj(vec![("pick", Json::Bool(self.pick))]))
            }
            "node.select" => {
                let key = document_key(r)?;
                if key != DOCUMENT_KEY {
                    entry_of(t, key)?;
                }
                self.selected = Some(NodeRef::Core(key));
                self.highlight = (key != DOCUMENT_KEY).then_some(NodeRef::Core(key));
                self.quiet = true;
                Ok(ok())
            }
            "node.describe" => {
                let key = document_key(r)?;
                self.document_describe(t, key)
            }
            "node.query" => Ok(Self::document_query(t, r)),
            "paint.at" => {
                let (x, y) =
                    (r.get("x").and_then(Json::num).unwrap_or(0.0) as f32, r.get("y").and_then(Json::num).unwrap_or(0.0) as f32);
                Ok(Self::document_paint_at(t, x, y))
            }
            "paint.highlight" => {
                self.paint_highlight = r.get("rect").map(|a| {
                    let v: Vec<f32> = a.array().iter().map(|x| x.num().unwrap_or(0.0) as f32).collect();
                    Rect::new(
                        *v.first().unwrap_or(&0.0),
                        *v.get(1).unwrap_or(&0.0),
                        *v.get(2).unwrap_or(&0.0),
                        *v.get(3).unwrap_or(&0.0),
                    )
                });
                Ok(ok())
            }
            "stats" => Ok(Self::document_stats(t)),
            "changes" => Ok(Json::Array(Vec::new())),
            "agent.context" => self.document_context(t, r),
            "console.read" => Ok(obj(vec![("next", n(0.0)), ("messages", Json::Array(Vec::new()))])),
            "dock" => match r.get("side").and_then(Json::str).unwrap_or("window") {
                "window" => {
                    self.dock_request = Some("window".to_string());
                    Ok(ok())
                }
                side => Err(format!("an embedded document's inspector has a window of its own: it cannot dock {side}")),
            },
            "close" => {
                self.close_request = true;
                Ok(ok())
            }
            "open" => {
                self.open_request = true;
                Ok(ok())
            }
            "prefs.set" => self.set_pref(r),
            "device.get" => {
                let mut state = self.device.to_json();
                if let Json::Object(m) = &mut state {
                    m.insert("presets".to_string(), Device::presets_json());
                }
                Ok(state)
            }
            "device.set" => Err("an embedded document has no device mode: the application lays it out".into()),
            "style.toggle" | "style.set" | "inline.set" | "class.toggle" | "attr.set" | "node.hide" | "node.remove" | "undo" => {
                Err("an embedded document is read-only".into())
            }
            "console.eval" => Err("an embedded document runs no scripts".into()),
            _ => Err(format!("unknown request {op}")),
        }
    }

    fn document_hello(&self, t: &DocumentTarget) -> Json {
        let features = ["tree", "overlay", "pick", "describe", "paint", "stats", "prefs", "query", "performance"];
        obj(vec![
            ("host", s(t.info.host.clone())),
            ("title", s(t.info.title.clone())),
            ("url", s(t.info.url.clone())),
            ("kind", s("core")),
            ("document", Json::Bool(true)),
            ("features", Json::Array(features.into_iter().map(s).collect())),
            ("changes", Json::Array(Vec::new())),
            ("selected", self.selected.map_or(Json::Null, |n| s(n.name()))),
            ("agents", n(self.agents as f64)),
            ("prefs", Json::Object(self.prefs.clone())),
            ("device", self.device.to_json()),
        ])
    }

    /// A node's children as the tree shows them (the document's row: its root node).
    fn document_children(t: &DocumentTarget, key: usize) -> Vec<Json> {
        let entries: Vec<usize> = if key == DOCUMENT_KEY {
            if t.page.nodes().is_empty() { Vec::new() } else { vec![0] }
        } else {
            match t.page.entry(key) {
                Some(e) => t.page.children(e).iter().map(|&c| c as usize).collect(),
                None => return Vec::new(),
            }
        };
        let ids: Vec<NodeId> = entries.iter().map(|&e| t.page.nodes()[e].node).collect();
        let styles = t.document.styles(&ids);
        entries.iter().zip(&styles).map(|(&e, style)| Self::document_row(t.page, e, style)).collect()
    }

    fn document_row(page: &DocumentPage, entry: usize, style: &Style) -> Json {
        let node = &page.nodes()[entry];
        let text = node.flags & core::TREE_TEXT != 0;
        let mut attrs = Vec::new();
        let label = page.label_of(entry);
        if !label.is_empty() {
            attrs.push(Json::Array(vec![s("label"), s(preview(label, 80))]));
        }
        let mut fields = vec![
            ("node", s(NodeRef::Core(key_of(node.node)).name())),
            ("kind", s(if text && page.children(entry).is_empty() { "text" } else { "element" })),
            ("tag", s(page.tag_of(entry))),
            ("attrs", Json::Array(attrs)),
            ("children", n(page.children(entry).len() as f64)),
            ("shown", Json::Bool(style.display() != crate::style::DISPLAY_NONE)),
        ];
        if text {
            fields.push(("text", s(preview(page.text_of(entry), TEXT_PREVIEW))));
        }
        obj(fields)
    }

    /// A node's ancestors, the document's row first, itself last.
    fn document_path(t: &DocumentTarget, key: usize) -> Result<Vec<usize>, String> {
        if key == DOCUMENT_KEY {
            return Ok(vec![DOCUMENT_KEY]);
        }
        let mut entry = entry_of(t, key)?;
        let nodes = t.page.nodes();
        let mut out = vec![key];
        while let Some(parent) = nodes.get(entry).map(|n| n.parent as usize).filter(|&p| p < nodes.len()) {
            out.push(key_of(nodes[parent].node));
            entry = parent;
        }
        out.push(DOCUMENT_KEY);
        out.reverse();
        Ok(out)
    }

    fn document_describe(&mut self, t: &mut DocumentTarget, key: usize) -> Result<Json, String> {
        let name = NodeRef::Core(key).name();
        if key == DOCUMENT_KEY {
            return Ok(obj(vec![
                ("node", s(name)),
                ("label", s("document")),
                ("tag", s("#document")),
                ("rules", Json::Array(Vec::new())),
                ("computed", Json::Object(BTreeMap::new())),
                ("editable", Json::Bool(false)),
            ]));
        }
        let entry = entry_of(t, key)?;
        let page = &*t.page;
        let node = page.nodes()[entry];
        let mut fields: Vec<(&str, Json)> =
            vec![("node", s(name)), ("label", s(page.name_of(entry))), ("tag", s(page.tag_of(entry)))];
        let text = page.text_of(entry);
        if node.flags & core::TREE_TEXT != 0 {
            fields.push(("text", s(preview(text, 2000))));
        }
        let mut attrs = Vec::new();
        if let Some(role) = role_name(node.role) {
            attrs.push(Json::Array(vec![s("role"), s(role)]));
        }
        let label = page.label_of(entry);
        if !label.is_empty() {
            attrs.push(Json::Array(vec![s("label"), s(label)]));
        }
        fields.push(("classes", Json::Array(Vec::new())));
        fields.push(("attrs", Json::Array(attrs)));
        let style = t.document.styles(&[node.node]).pop().unwrap_or(Style([0; STYLE_SIZE]));
        // What applies, property by property: the style as the application sent it, then the used sizes from layout.
        let mut computed: BTreeMap<String, Json> = BTreeMap::new();
        let mut put = |k: &str, v: String, from: &str| {
            computed.insert(k.to_string(), obj(vec![("value", s(v)), ("from", s(from))]));
        };
        put("display", display_name(style.display()).to_string(), "style");
        put("position", position_name(style.position()).to_string(), "style");
        put("overflow-x", overflow_name(style.overflow()).to_string(), "style");
        put("overflow-y", overflow_name(style.overflow_y()).to_string(), "style");
        put("box-sizing", if style.u32_at(36) == 1 { "border-box" } else { "content-box" }.to_string(), "style");
        if layout_name(style.display()) == Some("flex") {
            put("flex-direction", direction_name(style.u32_at(4)).to_string(), "style");
            put("flex-wrap", wrap_name(style.u32_at(8)).to_string(), "style");
            put("justify-content", justify_name(style.u32_at(12)).to_string(), "style");
            put("align-items", align_name(style.u32_at(16)).to_string(), "style");
        }
        put("align-self", align_name(style.u32_at(20)).to_string(), "style");
        put("order", style.i32_at(40).to_string(), "style");
        put("flex-grow", format!("{}", style.f64_at(48)), "style");
        put("flex-shrink", format!("{}", style.f64_at(56)), "style");
        let inset = style.inset();
        for (i, side) in ["left", "top", "right", "bottom"].iter().enumerate() {
            put(side, length_text(inset[i]), "style");
        }
        put("background-color", colour_text(style.rgba()), "style");
        put("border-color", colour_text(style.border_rgba()), "style");
        let radii = style.radii();
        put(
            "border-radius",
            radii.iter().map(|r| format!("{}px", (r * 100.0).round() / 100.0)).collect::<Vec<_>>().join(" "),
            "style",
        );
        if node.flags & core::TREE_TEXT != 0 || style.f64_at(512) > 0.0 {
            put("color", colour_text(style.text_rgba()), "style");
            put("font-size", format!("{}px", (style.f64_at(512) * 100.0).round() / 100.0), "style");
            let lh = style.f64_at(520);
            put(
                "line-height",
                if lh > 0.0 { format!("{}", (lh * 1000.0).round() / 1000.0) } else { "normal".to_string() },
                "style",
            );
        }
        if style.u32_at(580) == 1 {
            put("z-index", style.i32_at(584).to_string(), "style");
        }
        if let Some((r, b)) = t.drawn(key) {
            let sides = |v: [f64; 4]| Json::Array(v.iter().map(|&x| n(x)).collect());
            fields.push((
                "box",
                obj(vec![
                    ("rect", rect_json(r)),
                    ("width", n(b.width)),
                    ("height", n(b.height)),
                    ("margin", sides(b.margin)),
                    ("border", sides(b.border)),
                    ("padding", sides(b.padding)),
                    ("client", Json::Array(vec![n(b.client_width), n(b.client_height)])),
                    ("scroll", Json::Array(vec![n(b.scroll_width), n(b.scroll_height), n(b.scroll_x), n(b.scroll_y)])),
                    ("scrolls", Json::Bool(b.flags & core::BOX_SCROLLS != 0)),
                    ("fixed", Json::Bool(b.flags & core::BOX_FIXED != 0)),
                    ("inline", Json::Bool(b.flags & core::BOX_INLINE != 0)),
                ]),
            ));
            let px = |v: f64| format!("{}px", (v * 100.0).round() / 100.0);
            let border_box = style.u32_at(36) == 1;
            let (w, h) = if border_box {
                (b.width, b.height)
            } else {
                (
                    b.width - b.border[0] - b.border[2] - b.padding[0] - b.padding[2],
                    b.height - b.border[1] - b.border[3] - b.padding[1] - b.padding[3],
                )
            };
            put("width", px(w.max(0.0)), "layout");
            put("height", px(h.max(0.0)), "layout");
            for (i, side) in ["left", "top", "right", "bottom"].iter().enumerate() {
                put(&format!("margin-{side}"), px(b.margin[i]), "layout");
                put(&format!("padding-{side}"), px(b.padding[i]), "layout");
                put(&format!("border-{side}-width"), px(b.border[i]), "layout");
            }
            let kids: Vec<u32> = page.children(entry).to_vec();
            let mut layout = vec![
                ("display", s(display_name(style.display()))),
                ("position", s(position_name(style.position()))),
                ("overflow", s(format!("{} {}", overflow_name(style.overflow()), overflow_name(style.overflow_y())))),
                ("clips", Json::Bool(style.clips())),
                ("scrolls", Json::Bool(style.user_scrolls())),
                ("stacking", Json::Bool(style.stacking_context())),
                ("transformed", Json::Bool(style.transformed())),
                ("children", n(kids.len() as f64)),
            ];
            if style.u32_at(580) == 1 {
                layout.push(("zIndex", n(f64::from(style.i32_at(584)))));
            }
            let items: Vec<Json> = kids
                .iter()
                .take(MAX_ITEMS)
                .filter_map(|&c| t.drawn(key_of(t.page.nodes()[c as usize].node)).map(|(cr, _)| rect_json(cr)))
                .collect();
            layout.push(("items", Json::Array(items)));
            fields.push(("layout", obj(layout)));
        }
        fields.push(("rules", Json::Array(Vec::new())));
        fields.push(("computed", Json::Object(computed)));
        fields.push(("editable", Json::Bool(false)));
        Ok(obj(fields))
    }

    /// What a search finds, in tree order (`node.query {text, limit}`): every node whose role, label or text contains the
    /// text, ignoring case. `{nodes: [{node, label}], count, how: "text"}`.
    fn document_query(t: &DocumentTarget, r: &Json) -> Json {
        let text = r.get("text").or_else(|| r.get("selector")).and_then(Json::str).unwrap_or("").trim().to_lowercase();
        let limit = r.get("limit").and_then(Json::int).unwrap_or(200).clamp(1, 1000) as usize;
        let needle = text.trim_start_matches('<').trim_end_matches('>');
        let page = &*t.page;
        let found: Vec<usize> = if needle.is_empty() {
            Vec::new()
        } else {
            (0..page.nodes().len())
                .filter(|&e| {
                    page.tag_of(e).contains(needle)
                        || page.label_of(e).to_lowercase().contains(needle)
                        || page.text_of(e).to_lowercase().contains(needle)
                })
                .collect()
        };
        let nodes = found
            .iter()
            .take(limit)
            .map(|&e| obj(vec![("node", s(NodeRef::Core(key_of(page.nodes()[e].node)).name())), ("label", s(page.name_of(e)))]))
            .collect();
        obj(vec![("nodes", Json::Array(nodes)), ("count", n(found.len() as f64)), ("how", s("text"))])
    }

    /// Every command of the document's paint list over a point of the application, the topmost first, with the node it
    /// was drawn for. Rectangles are their bounds in the application's coordinates.
    fn document_paint_at(t: &mut DocumentTarget, x: f32, y: f32) -> Json {
        let (dx, dy) = t.to_document(x, y);
        let mut commands = std::mem::take(&mut t.page.commands);
        let mut glyphs = std::mem::take(&mut t.page.glyphs);
        let read = t.document.read_paint(&mut commands, &mut glyphs).is_some();
        let mut out = Vec::new();
        if read && t.bounds.contains(x, y) {
            for hit in paint_hits(&commands, dx, dy).into_iter().rev().take(24) {
                let c = &commands[hit.index];
                let (bx, by, bw, bh) = mapped_bounds(&hit.matrix, &c.rect);
                let mut fields = vec![
                    ("index", n(hit.index as f64)),
                    ("kind", s(paint_kind(c.kind).unwrap_or("other"))),
                    ("rgba", s(rgba_hex(c.rgba))),
                    ("rect", rect_json(t.to_view(bx, by, bw, bh))),
                ];
                if hit.clips > 0 {
                    fields.push(("layers", n(hit.clips as f64)));
                }
                if let Some((cx, cy, cw, ch)) = hit.clip {
                    fields.push(("clip", rect_json(t.to_view(cx, cy, cw, ch))));
                }
                if hit.matrix != IDENTITY {
                    // (`[a, b, c, d, e, f]`, x' = a x + c y + e, y' = b x + d y + f; on a plane seen in depth, also the three
                    // that make what those are divided by.)
                    let [x, y, w] = hit.matrix;
                    let depth = if w == IDENTITY[2] { &[][..] } else { &w[..] };
                    let numbers = [x[0], y[0], x[1], y[1], x[2], y[2]];
                    fields.push(("matrix", Json::Array(numbers.iter().chain(depth).map(|&v| n(v)).collect())));
                }
                if c.radii[0] > 0.0 && c.kind != core::PAINT_TEXT {
                    fields.push(("radius", n(f64::from(c.radii[0]))));
                }
                if c.kind == core::PAINT_TEXT {
                    let text: String = glyphs
                        .get(c.first_glyph as usize..(c.first_glyph as usize + c.glyph_count as usize))
                        .unwrap_or(&[])
                        .iter()
                        .filter_map(|g| g.character())
                        .take(40)
                        .collect();
                    fields.push(("text", s(text)));
                }
                if !c.node.is_none() {
                    let key = key_of(c.node);
                    fields.push(("node", s(NodeRef::Core(key).name())));
                    if let Some(e) = t.page.entry(key) {
                        fields.push(("label", s(t.page.name_of(e))));
                    }
                }
                out.push(obj(fields));
            }
        }
        t.page.commands = commands;
        t.page.glyphs = glyphs;
        obj(vec![("x", n(f64::from(x))), ("y", n(f64::from(y))), ("items", Json::Array(out))])
    }

    fn document_stats(t: &mut DocumentTarget) -> Json {
        let mut commands = std::mem::take(&mut t.page.commands);
        let mut glyphs = std::mem::take(&mut t.page.glyphs);
        let read = t.document.read_paint(&mut commands, &mut glyphs).is_some();
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        let (mut clips, mut matrices) = (0usize, 0usize);
        if read {
            for c in &commands {
                match c.kind {
                    core::PAINT_PUSH_CLIP => clips += 1,
                    core::PAINT_PUSH_TRANSFORM => matrices += 1,
                    kind => {
                        if let Some(name) = paint_kind(kind) {
                            *count.entry(name).or_default() += 1;
                        }
                    }
                }
            }
        }
        let items = count.values().sum::<usize>();
        let kinds = count.into_iter().map(|(k, v)| (k.to_string(), n(v as f64))).collect();
        t.page.commands = commands;
        t.page.glyphs = glyphs;
        obj(vec![
            ("frameMs", n(t.info.frame_ms)),
            ("fps", n(t.info.fps)),
            ("memoryMb", n(t.info.memory_mb)),
            ("frames", n(t.frames as f64)),
            ("pageNodes", n(t.page.nodes().len() as f64)),
            ("domNodes", n(0.0)),
            ("items", n(items as f64)),
            ("kinds", Json::Object(kinds)),
            ("layers", n(0.0)),
            ("masks", n(0.0)),
            ("clips", n(clips as f64)),
            ("matrices", n(matrices as f64)),
            ("changes", n(0.0)),
            ("requests", n(0.0)),
            ("revision", n(t.page.revision() as f64)),
        ])
    }

    /// What a model needs to help with the selection, in one answer, kept small (as a page's `agent.context`).
    fn document_context(&mut self, t: &mut DocumentTarget, r: &Json) -> Result<Json, String> {
        let node = match r.get("node").and_then(Json::str).and_then(NodeRef::parse) {
            Some(NodeRef::Core(key)) => Some(key),
            Some(NodeRef::Element(_)) => return Err("no such node".into()),
            None => match self.selected {
                Some(NodeRef::Core(key)) => Some(key),
                _ => None,
            },
        };
        let mut fields = vec![
            ("host", s(t.info.host.clone())),
            ("title", s(t.info.title.clone())),
            ("url", s(t.info.url.clone())),
            ("viewport", rect_json(t.bounds)),
            ("changes", Json::Array(Vec::new())),
            ("nodes", n(t.page.nodes().len() as f64)),
        ];
        let Some(key) = node else {
            fields.push(("selection", Json::Null));
            return Ok(obj(fields));
        };
        let described = self.document_describe(t, key)?;
        fields.push(("selection", s(NodeRef::Core(key).name())));
        if let Some(entry) = t.page.entry(key) {
            let page = &*t.page;
            let line = |e: usize| format!("{} {}", NodeRef::Core(key_of(page.nodes()[e].node)).name(), page.name_of(e));
            let parent = page.nodes()[entry].parent as usize;
            if parent < page.nodes().len() {
                fields.push(("parent", s(line(parent))));
            }
            fields.push(("children", Json::Array(page.children(entry).iter().take(30).map(|&c| s(line(c as usize))).collect())));
        }
        for k in ["box", "layout", "computed", "label", "text"] {
            if let Some(v) = described.get(k) {
                fields.push((k, v.clone()));
            }
        }
        Ok(obj(fields))
    }

    /// The pointer moved (`press`: pressed) over the application in pick mode: what is under it in the document is
    /// highlighted (`hovered`), a press selects it (`picked`) and ends pick mode. True when the event is the inspector's,
    /// not the application's.
    pub fn pick_document_pointer(&mut self, t: &DocumentTarget, x: f32, y: f32, press: bool) -> bool {
        if !self.pick {
            return false;
        }
        let node = t.node_at(x, y);
        self.quiet = false;
        if node != self.highlight {
            self.highlight = node;
            if let Some(node) = node {
                self.event("hovered", vec![("node", s(node.name()))]);
            }
        }
        if press {
            self.pick = false;
            self.quiet = true;
            if let Some(node) = node {
                if self.motion {
                    self.glide.pulse = Some(std::time::Instant::now());
                }
                self.selected = Some(node);
                self.event("picked", vec![("node", s(node.name())), ("x", n(f64::from(x))), ("y", n(f64::from(y)))]);
            }
        }
        true
    }

    /// Draws the overlay over an embedded document, in the application's coordinates, clipped to its bounds: the draw item
    /// `paint.highlight` named, and the highlighted node's boxes as over a page (`draw_overlay`).
    pub fn draw_document_overlay(&mut self, t: &mut DocumentTarget, host: &mut dyn Host, list: &mut DrawList) {
        list.push_clip(t.bounds);
        self.draw_paint_highlight(list);
        let found = match self.highlight {
            Some(NodeRef::Core(key)) => t.drawn(key).map(|(r, b)| (key, r, b)),
            _ => None,
        };
        let Some((key, target, b)) = found else {
            self.glide = Glide::default();
            list.pop_clip();
            return;
        };
        let style = t.document.styles(&[t.page.id_of(key)]).pop().unwrap_or(Style([0; STYLE_SIZE]));
        let now = std::time::Instant::now();
        let (r, alpha) = self.glide.at(target, now, self.motion);
        let radii = radii_in(&style, r.w, r.h, t.zoom);
        let layout = layout_name(style.display());
        let mut items = Vec::new();
        let entry = t.page.entry(key);
        if layout.is_some()
            && !self.quiet_now()
            && let Some(e) = entry
        {
            let kids: Vec<usize> =
                t.page.children(e).iter().take(MAX_ITEMS).map(|&c| key_of(t.page.nodes()[c as usize].node)).collect();
            items.extend(kids.into_iter().filter_map(|k| t.drawn(k).map(|(cr, _)| cr)));
        }
        let name = entry.map_or_else(|| "box".to_string(), |e| t.page.name_of(e));
        let side = |v: [f64; 4]| v.map(|x| x as f32 * t.zoom);
        let shown = ShownBox {
            target,
            r,
            alpha,
            radii,
            margin: side(b.margin),
            border: side(b.border),
            padding: side(b.padding),
            layout,
            items,
            name,
        };
        self.paint_box(host, list, t.bounds, shown, now);
        list.pop_clip();
    }
}

#[cfg(test)]
#[path = "inspect_document_tests.rs"]
pub(crate) mod tests;
