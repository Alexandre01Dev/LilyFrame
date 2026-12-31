//! The page laid out and painted by the core (the C# host's LilyDocument): its retained document built from the
//! page's nodes in one batch, one core font per face and size (measured as a browser measures, from the font file,
//! kerned), every later change sent as one patch batch, and the display list and scene read back.

mod metrics;

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::ptr;

use crate::core::{self, NodeId, Op};
use crate::page::{Node, Page, TextStyle};
use crate::style::{
    CONTENT_BREAK, CONTENT_NONE, CONTENT_REPLACED, CONTENT_TEXT, DISPLAY_INLINE, LINE_HEIGHT_LENGTH, LINE_HEIGHT_NORMAL, Length, Style, field, semantic,
};
use crate::truetype::{TrueType, common_characters};

/// A face's kerning in font units. Zoom changes the pixel scale but keeps this
/// table, whose GPOS lookup otherwise visits every pair of characters again.
struct KerningSet {
    file: String,
    /// `TrueType::kerning_table`: an optical size's own.
    table: u64,
    characters: Vec<u32>,
    units: Box<[(u32, u32, f64)]>,
    measured: bool,
}

impl KerningSet {
    /// TrueType::kerning_pairs checks the Cartesian product in code point order.
    /// A nonempty result proves every lookup succeeded (a malformed pair makes
    /// the reader discard the whole result). Filtering that ordered list gives
    /// exactly the pairs for a smaller set. An archive entry covers its own
    /// request only, and an empty result cannot prove the table was sound.
    fn subset(&self, (file, table): (&str, u64), chars: &[u32]) -> Option<Vec<metrics::Pair>> {
        if !self.measured || self.units.is_empty() || self.characters.len() <= chars.len() || self.table != table || self.file != file {
            return None;
        }
        // Both keys are collected from BTreeSets. The common ASCII prefix
        // usually matches in full, with only a few extra characters after it.
        let mut available = self.characters.iter();
        if !chars.iter().all(|c| available.any(|v| v == c)) {
            return None;
        }
        Some(self.units.iter().copied().filter(|(l, r, _)| chars.binary_search(l).is_ok() && chars.binary_search(r).is_ok()).collect())
    }
}

/// The fonts a page names: the page's own face (""), and each face's file.
pub struct FontFiles {
    pub default_file: String,
    pub faces: HashMap<String, String>,
    loaded: HashMap<String, Option<std::rc::Rc<TrueType>>>,
    kerning: Vec<KerningSet>,
    archive: Option<Box<metrics::Archive>>,
}

impl FontFiles {
    pub fn new(default_file: String, faces: HashMap<String, String>) -> Self {
        let faces = faces.into_iter().map(|(face, file)| (face, platform_font_file(&file))).collect();
        Self {
            default_file: platform_font_file(&default_file),
            faces,
            loaded: HashMap::new(),
            kerning: Vec::new(),
            archive: metrics::Archive::capture(),
        }
    }

    fn kerning_units(
        &mut self,
        face: &str,
        font: &TrueType,
        characters: Vec<u32>,
        prepared: Option<Vec<metrics::Pair>>,
    ) -> Cow<'_, [metrics::Pair]> {
        if !font.kerns() {
            return Cow::Borrowed(&[]);
        }
        // The compiler's optical instances keep cmap and kern verbatim, and GPOS unless its kerning varies with the size
        // (San Francisco's: `table` tells them apart). Share just the pairs when this file belongs to that registration.
        // Advances and outlines still come from the individual instance.
        let file = self.file_of(face);
        let base = lilyframe_compiler::var_instance::base_face(face);
        let origin = if base != face && lilyframe_compiler::site::face_file(face).as_deref() == Some(file) {
            lilyframe_compiler::site::face_file(&base)
        } else {
            None
        };
        // The ligatures' stand-ins kern as the glyphs they stand for, each named by its number (`glyph_code_point`); they are
        // this file's own. (The character, its glyph, whether it ends the ligature.)
        let stands: Vec<(u32, u32, bool)> = characters
            .iter()
            .filter_map(|&c| crate::clusters::glyph_of(file, c).map(|(glyph, ends)| (c, lilyframe_truetype::GLYPH_CODE_POINTS + glyph, ends)))
            .collect();
        let file = if stands.is_empty() { origin.as_deref().unwrap_or(file) } else { file };
        let table = font.kerning_table();
        if let Some(index) = self.kerning.iter().position(|set| set.table == table && set.file == file && set.characters == characters) {
            return Cow::Borrowed(&self.kerning[index].units);
        }
        // Requesting one em gives a scale of exactly one. The bundle stores
        // these same units, so a first zoom reuses the loaded pairs too.
        let measured = prepared.is_none();
        let units = prepared
            .or_else(|| self.kerning.iter().find_map(|set| set.subset((file, table), &characters)))
            .unwrap_or_else(|| {
                let em = font.em;
                if stands.is_empty() {
                    return font.kerning_pairs(&characters, em);
                }
                let glyph = |c: u32| stands.iter().find(|s| s.0 == c).map_or(c, |s| s.1);
                let drawn: Vec<u32> = characters.iter().map(|&c| glyph(c)).collect();
                // (On the left of a pair a ligature is its last character, on the right its first.)
                let own = |c: u32, ends: bool| -> Vec<u32> {
                    let stood: Vec<u32> = stands.iter().filter(|s| s.1 == c && s.2 == ends).map(|s| s.0).collect();
                    if stood.is_empty() && !stands.iter().any(|s| s.1 == c) { vec![c] } else { stood }
                };
                let mut pairs: Vec<metrics::Pair> = Vec::new();
                for (l, r, value) in font.kerning_pairs(&drawn, em) {
                    for left in own(l, true) {
                        pairs.extend(own(r, false).into_iter().map(|right| (left, right, value)));
                    }
                }
                pairs.sort_unstable_by_key(|&(l, r, _)| (l, r));
                pairs
            });
        // Bound both the number and size of retained subsets as text changes.
        if characters.len() <= 512 && units.len() <= 4096 {
            let file = file.to_owned();
            if self.kerning.len() == 16 {
                self.kerning.remove(0);
            }
            self.kerning.push(KerningSet { file, table, characters, units: units.into_boxed_slice(), measured });
            return Cow::Borrowed(&self.kerning.last().unwrap().units);
        }
        Cow::Owned(units)
    }

    fn scale_pairs(units: &[metrics::Pair], font: &TrueType, size: f64) -> Vec<core::KernPair> {
        let scale = size / font.em;
        units.iter().map(|&(left, right, value)| core::KernPair { left, right, adjustment: value * scale }).collect()
    }

    /// The font files another page's document already read (its iframes' pages measure with the same, not read twice).
    pub fn share_loaded(&mut self, from: &FontFiles) {
        for (file, font) in &from.loaded {
            self.loaded.entry(file.clone()).or_insert_with(|| font.clone());
        }
    }

    /// The font file a face is drawn and measured in: its own, else the page's font.
    pub fn file_of(&self, face: &str) -> &str {
        if face.is_empty() {
            return &self.default_file;
        }
        match self.faces.get(face) {
            Some(f) if !f.is_empty() => f,
            _ => &self.default_file,
        }
    }

    /// The font file of a face the texts name, `None` for the page's font or a face without a file of its own (the C#
    /// host's faceFiles): what the engine shapes emoji sequences in (clusters). A host rasterizing complete emoji
    /// sequences uses the same fallback file as its glyph callback, including for the page's default font.
    pub fn face_file(&self, face: &str) -> Option<&str> {
        if crate::clusters::emoji::enabled() {
            return Some(self.file_of(face));
        }
        if face.is_empty() {
            return None;
        }
        self.faces.get(face).map(String::as_str).filter(|f| !f.is_empty())
    }

    /// A face the page's texts name that the page did not use when it was compiled (its bundle lists only those): its
    /// file looked up as the bundle's were, a site's own (`@font-face`) before the platform's, and kept. Nothing for the
    /// page's font, for a face already known (with or without a file of its own), or for one without a file anywhere
    /// (drawn in the page's font). Without it, `p { font-family: monospace } p.x { font-family: inherit }` with `.x`
    /// taken off by a script restyled the text into Menlo and measured and drew it in Times New Roman; and a fallback
    /// face a script's text first needed (VS Code's U+FF4D in its editor's font at 19 px) was measured 0 px wide, so
    /// VS Code took its font reading for a failed one and made it again and again.
    fn learn(&mut self, face: &str) {
        if !face.is_empty()
            && !self.faces.contains_key(face)
            && let Some(file) = lilyframe_compiler::site::face_file(face)
        {
            self.faces.insert(face.to_owned(), file);
        }
    }

    /// Why a page has no font for a face. (`lib.rs` names Windows' Times New Roman when the machine gave none: elsewhere
    /// that says nothing of what is missing.)
    fn unread(&self, face: &str) -> CoreError {
        let file = self.file_of(face);
        if !cfg!(windows) && file.to_ascii_lowercase().contains("/windows/fonts/") {
            return CoreError("this machine has no font: install one, or give the page its own (@font-face)".to_owned());
        }
        CoreError(format!("the font file of '{face}' ({file}) cannot be read"))
    }

    /// The face read as a browser reads it. A face whose own file cannot be read (a damaged font, a file that is not
    /// one) is measured and drawn in the page's font from then on, rather than failing the page (the C# host's
    /// `LilyFrameView.LoadedFace`).
    pub fn metrics(&mut self, face: &str) -> Option<std::rc::Rc<TrueType>> {
        let file = self.file_of(face).to_owned();
        // (A face that stands in for another font has that one's lines: a font of its own, whatever its file.)
        let lines = lilyframe_compiler::fallback::stand_in_lines(face);
        let archive = &mut self.archive;
        let font = self
            .loaded
            .entry(if lines.is_some() { format!("{file}\u{1}") } else { file.clone() })
            .or_insert_with(|| {
                let font = match (archive, lines) {
                    (_, Some((ascent, descent, gap, em))) => TrueType::load(&file).map(|f| f.with_lines(ascent, descent, gap, em)),
                    (Some(archive), None) => archive.read_font(&file),
                    (None, None) => TrueType::load(&file),
                };
                font.map(std::rc::Rc::new)
            })
            .clone();
        if font.is_none() && !face.is_empty() && file != self.default_file {
            eprintln!(
                "froglight: the font file of '{}' ({}) cannot be read; its texts are set in the page's font",
                crate::files::printable(face),
                crate::files::printable(&file)
            );
            self.faces.insert(face.to_string(), String::new());
            return self.metrics(face);
        }
        font
    }
}

/// A font file as this machine has it. A bundle written on Windows names Windows' files (`C:/Windows/Fonts/times.ttf`);
/// where that file is not, macOS has the same faces under their full names in its own font folders. Unchanged when
/// the file is there, on Windows, or when no equivalent is found.
pub fn platform_font_file(path: &str) -> String {
    if path.is_empty() || cfg!(windows) || std::path::Path::new(path).exists() {
        return path.to_string();
    }
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    if !lower.contains("/windows/fonts/") {
        return path.to_string();
    }
    let name = lower.rsplit('/').next().unwrap_or("");
    // Windows' file names, as Windows ships them, and the same faces on macOS (Supplemental fonts).
    const MAC: &[(&str, &str)] = &[
        ("times.ttf", "Times New Roman.ttf"), ("timesbd.ttf", "Times New Roman Bold.ttf"),
        ("timesi.ttf", "Times New Roman Italic.ttf"), ("timesbi.ttf", "Times New Roman Bold Italic.ttf"),
        ("arial.ttf", "Arial.ttf"), ("arialbd.ttf", "Arial Bold.ttf"), ("ariali.ttf", "Arial Italic.ttf"),
        ("arialbi.ttf", "Arial Bold Italic.ttf"), ("ariblk.ttf", "Arial Black.ttf"),
        ("georgia.ttf", "Georgia.ttf"), ("georgiab.ttf", "Georgia Bold.ttf"), ("georgiai.ttf", "Georgia Italic.ttf"),
        ("georgiaz.ttf", "Georgia Bold Italic.ttf"),
        ("verdana.ttf", "Verdana.ttf"), ("verdanab.ttf", "Verdana Bold.ttf"), ("verdanai.ttf", "Verdana Italic.ttf"),
        ("verdanaz.ttf", "Verdana Bold Italic.ttf"),
        ("cour.ttf", "Courier New.ttf"), ("courbd.ttf", "Courier New Bold.ttf"), ("couri.ttf", "Courier New Italic.ttf"),
        ("courbi.ttf", "Courier New Bold Italic.ttf"),
        ("tahoma.ttf", "Tahoma.ttf"), ("tahomabd.ttf", "Tahoma Bold.ttf"),
        ("trebuc.ttf", "Trebuchet MS.ttf"), ("trebucbd.ttf", "Trebuchet MS Bold.ttf"),
        ("comic.ttf", "Comic Sans MS.ttf"), ("comicbd.ttf", "Comic Sans MS Bold.ttf"), ("impact.ttf", "Impact.ttf"),
        // No Segoe UI or Consolas on a Mac: Arial and Courier New stand in, as macOS browsers fall back.
        ("segoeui.ttf", "Arial.ttf"), ("segoeuib.ttf", "Arial Bold.ttf"), ("segoeuii.ttf", "Arial Italic.ttf"),
        ("consola.ttf", "Courier New.ttf"), ("consolab.ttf", "Courier New Bold.ttf"),
    ];
    let Some(&(_, mac)) = MAC.iter().find(|(win, _)| *win == name) else { return path.to_string() };
    let mut folders = vec![
        std::path::PathBuf::from("/System/Library/Fonts/Supplemental"),
        std::path::PathBuf::from("/System/Library/Fonts"),
        std::path::PathBuf::from("/Library/Fonts"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        folders.push(std::path::Path::new(&home).join("Library/Fonts"));
    }
    folders.into_iter().map(|f| f.join(mac)).find(|p| p.exists()).map_or_else(|| path.to_string(), |p| p.to_string_lossy().into_owned())
}

/// On which side of its lines a text's emphasis marks take room, those of a ruby on none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Marks {
    None,
    Over,
    Under,
}

/// What tells the core's fonts apart: a face, a size's bits and the marks of the texts set in it.
type FontKey = (String, u64, Marks);

struct FontEntry {
    font: *mut core::TextFont,
    number: u32,
    characters: BTreeSet<u32>,
}

/// An error from the core, with what was being done.
#[derive(Debug, Clone)]
pub struct CoreError(pub String);

/// `buffer` made `len` long, or an error when that much memory cannot be had, instead of the abort `resize` gives: a
/// display list too large to hold is a page this view cannot draw, not a reason to end the process (audit of
/// 2026-11-25, A1: a display list of 640 million column rules asked for 83 GB).
fn grow<T: Clone + Default>(buffer: &mut Vec<T>, len: usize, what: &str) -> Result<(), CoreError> {
    buffer
        .try_reserve(len.saturating_sub(buffer.len()))
        .map_err(|_| CoreError(format!("reading the display list: no room for {len} {what}")))?;
    buffer.resize(len, T::default());
    Ok(())
}

/// A buffer's room past a quarter more than it holds given back, when that room is four times what it holds and more
/// than a few thousand entries: a page that shrank (offscreen dormancy) keeps none of its larger lists' buffers.
fn give_back_room<T>(buffer: &mut Vec<T>) {
    let len = buffer.len();
    if buffer.capacity() > 4 * len + 4096 {
        buffer.shrink_to(len + len / 4 + 16);
    }
}

/// A number for each of the core's nodes, found by its slot: 8 bytes a slot, where a map by identifier took 40 a node
/// (0.8 MB of a page of 20,000 nodes for each of two such maps). A slot's generation tells the node it holds from the
/// one it held.
#[derive(Default)]
struct BySlot {
    document: u64,
    /// By slot: its node's generation and its number from 1, 0 without one.
    at: Vec<(u32, u32)>,
}

impl BySlot {
    fn get(&self, id: &NodeId) -> Option<usize> {
        let &(generation, number) = self.at.get(id.slot as usize).filter(|_| id.document == self.document)?;
        (generation == id.generation).then_some(number)?.checked_sub(1).map(|n| n as usize)
    }

    fn insert(&mut self, id: &NodeId, number: usize) {
        if id.document != self.document {
            self.document = id.document;
            self.at.clear();
        }
        let slot = id.slot as usize;
        if self.at.len() <= slot {
            self.at.resize(slot + 1, (0, 0));
        }
        self.at[slot] = (id.generation, number as u32 + 1);
    }

    fn remove(&mut self, id: &NodeId) {
        if self.get(id).is_some() {
            self.at[id.slot as usize] = (0, 0);
        }
    }

    /// Each of `items` its place in the list, and no other node a number.
    fn number<T>(&mut self, items: &[T], id: impl Fn(&T) -> NodeId) {
        let slots = items.iter().map(|item| id(item).slot as usize + 1).max().unwrap_or(0);
        self.at.clear();
        if self.at.capacity() < slots || self.at.capacity() > 2 * slots + 64 {
            self.at = Vec::with_capacity(slots + slots / 16);
        }
        self.at.resize(slots, (0, 0));
        for (number, item) in items.iter().enumerate() {
            self.insert(&id(item), number);
        }
    }

    /// The numbers from `first` on made `place`'s, the nodes it gives none forgotten.
    fn renumber(&mut self, first: usize, place: impl Fn(usize) -> Option<usize>) {
        for (_, number) in &mut self.at {
            if *number as usize > first {
                *number = place(*number as usize - 1).map_or(0, |n| n as u32 + 1);
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many times `Document::is_at` was asked.
    pub(crate) static BOXES_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod by_slot_tests {
    use super::{BySlot, NodeId};

    #[test]
    fn a_node_is_found_by_its_slot_and_its_generation() {
        let id = |slot, generation| NodeId { document: 7, slot, generation };
        let ids = [id(0, 1), id(3, 2), id(1, 1)];
        let mut places = BySlot::default();
        places.number(&ids, |id| *id);
        assert_eq!(ids.map(|id| places.get(&id)), [Some(0), Some(1), Some(2)]);
        // A slot's former node, a slot without one, one past the last, another document's.
        for other in [id(3, 1), id(2, 1), id(9, 1), NodeId { document: 8, ..id(0, 1) }, NodeId::default()] {
            assert_eq!(places.get(&other), None, "{other:?}");
        }
        places.remove(&id(3, 1));
        assert_eq!(places.get(&id(3, 2)), Some(1));
        places.remove(&id(3, 2));
        places.renumber(1, |n| (n != 0).then_some(n + 4));
        places.insert(&id(3, 3), 1);
        assert_eq!([id(0, 1), id(3, 3), id(1, 1)].map(|id| places.get(&id)), [Some(0), Some(1), Some(6)]);
        // Another document's nodes: none of the first's left.
        places.insert(&NodeId { document: 8, ..id(1, 1) }, 0);
        assert_eq!(places.get(&id(1, 1)), None);
        assert_eq!(places.get(&NodeId { document: 8, ..id(1, 1) }), Some(0));
    }
}

/// A colour patch held back from the core (`Document::deferred`) put under a later patch of its node: the later one's
/// values win; the held-back background stands only where it gives none (None is the page's own).
fn under_held(later: &mut Pending, held: Pending) {
    if later.fields & field::RGBA == 0 {
        later.rgba = held.rgba;
    }
    later.fields |= held.fields;
}

#[cfg(test)]
#[test]
fn a_buffer_too_large_to_hold_is_an_error() {
    let mut buffer: Vec<core::PaintCommand> = Vec::new();
    assert!(grow(&mut buffer, usize::MAX / 2, "paint commands").is_err());
    assert!(buffer.is_empty());
    grow(&mut buffer, 40, "paint commands").unwrap();
    assert_eq!(buffer.len(), 40);
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Default)]
struct Pending {
    fields: u32,
    semantics: u32,
    rgba: Option<u32>,
    /// Its paint flags changed, which go with its background's colour: the list is read again.
    commands: bool,
}

/// The core's document for a page.
/// The most commands a display list read takes: 16 a node of the largest document (2^20 nodes), as the C#
/// `UiDisplayList.MaxCommands`; a count past it is refused, never allocated.
pub const MAX_PAINT_COMMANDS: u32 = 1 << 24;
/// The most glyphs a read takes (the C# `UiDisplayList.MaxGlyphs`).
pub const MAX_PAINT_GLYPHS: u32 = 1 << 27;

pub struct Document {
    doc: *mut core::Document,
    pub fonts: FontFiles,
    /// Fonts by face and size (the size's bits: one core font per fractional CSS size, as the C# host registers them).
    by_size: HashMap<FontKey, FontEntry>,
    /// Metadata `(face, size, ascent)` for every registered core font number, including superseded subsets still used by unchanged nodes.
    font_info: HashMap<u32, (String, f64, f64)>,
    pub ids: Vec<NodeId>,
    nodes_by_id: BySlot,
    pending: Vec<(usize, Pending)>,
    pending_index: HashMap<usize, usize>,
    /// The core was given batches it did not lay out (`hold_layout`): the next `layout` sends one, empty if need be.
    layout_owed: bool,
    /// Some box of the page leaves its plane (`Node::leaves_plane`): the core is told what each is to depth.
    deep: bool,
    text: Vec<u8>,
    revision: u64,
    built: bool,
    /// The screen's pixels a CSS pixel its fonts' line metrics are rounded to (`screen` when it was built).
    screen_scale: f64,
    /// The page's zoom (`set_zoom`).
    zoom: f64,
    width: f64,
    height: f64,
    pub batches: u32,
    /// How many times the display list was read (for measures).
    pub paint_reads: u64,
    // The display list, read again when the document changed.
    paint_revision: u64,
    // The revision whose display list the core refused (its command budget): not read again until the document
    // changes or a box scrolls, so a refused page is not walked in the core every frame.
    paint_refused: u64,
    pub paint: Vec<core::PaintCommand>,
    pub glyphs: Vec<core::PaintGlyph>,
    scene_revision: u64,
    pub scene: Vec<core::SceneItem>,
    scene_index: BySlot,
    cursor_images: Vec<crate::page::Cursor>,
    /// The replaced elements' natural sizes and ratios, by content key less one (boxed: the measure callback reads them
    /// through a pointer while the document may move).
    naturals: Box<Vec<(f64, f64, f64)>>,
    natural_keys: HashMap<(u64, u64, u64), u64>,
    /// Bumped by every batch but those that only recolour (a background, a text, a border's colour): what depends on the
    /// boxes' places and sizes (the scene, the content's height) is read again only when this changes.
    geometry_revision: u64,
    scene_geometry: u64,
    /// Bumped by every batch that may change the painting order (a node added or removed, a box's position, display,
    /// overflow, size…), not by one that only recolours or turns a transformation (the C# `OrderRevision`): the view
    /// plans the order again only when this or the display list's shape changed.
    order_revision: u64,
    /// What decides where a box is painted, as last sent under Position (by node): that field's members but the
    /// transformation's numbers (its position scheme, z-index, float), whether it is transformed, its z-index.
    sent_position: HashMap<NodeId, (([u8; 20], bool), Option<i32>, bool)>,
    /// The colours given since the display list was read (a fill's, a text's, by node), while every batch since was
    /// colours only and the list current before them: the list stands, drawn with them (`fill_rgba`, `text_rgba`).
    recoloured: HashMap<NodeId, (Option<u32>, Option<u32>)>,
    recolour_current: bool,
    /// The milliseconds the core took inserting the last rebase's new nodes (`trace::live`: the part of a rebase that is
    /// the new nodes' own, apart from the host's renumbering).
    pub inserts_ms: f64,
    /// A scroll container moved since the display list was read (the core's offsets leave the document's revision as it
    /// is): read again at the next paint.
    scrolled_since_read: bool,
    /// The band of the page the core paints (`set_paint_window`); None: all of it.
    paint_window: Option<(f64, f64)>,
    /// The device pixels a CSS pixel covers, as the core was told (`set_paint_scale`).
    paint_scale: f64,
    /// The scroll containers moved since the page's scripts last heard (`take_scrolled`): their scroll events.
    pub(crate) scrolled: Vec<usize>,
    /// The scroll containers away from their origin, by the core's identifier, and how far (the core's offsets as set,
    /// read again after each batch, which clamps them or removes their node): what is in each is drawn moved up and left
    /// by it, which the scene does not show (`scroll_offsets`, `View::hit_test_page`).
    offsets: Vec<(NodeId, f64, f64)>,
    /// Counts the changes of those offsets, and when the last one was set (`scroll_serial`, `scrolled_when`).
    offsets_serial: u64,
    offsets_when: Option<std::time::Instant>,
    /// Those colours' patches, not sent to the core yet: they go with the next batch that does more (the core applying
    /// even a colour patch walked its whole document, all of it back in memory).
    deferred: Vec<(usize, Pending)>,
    /// The nodes with a fill in the list last read (a colour can only be given to a fill that is drawn).
    filled: Option<std::collections::HashSet<NodeId>>,
    /// What the documents this one replaced (`start_afresh`) counted in all: the revision it shows goes on from there.
    revision_base: u64,
    /// The most nodes the core's document held (`wants_afresh`): its stores keep room for them whatever it holds now.
    high_water: usize,
    /// What a document made afresh puts back once built: the scroll containers' offsets (by node) and the band it
    /// paints.
    restore: Option<(Vec<(usize, f64, f64)>, Option<(f64, f64)>)>,
    /// The anchor records the core holds (`sync_anchors`), by node; the numbers anchor names are sent as; and what they
    /// were made for (the view's subtrees' version, the window's scroll when one is a fixed box's).
    anchor_records: HashMap<NodeId, Vec<u8>>,
    anchor_names: HashMap<String, u32>,
    anchors_for: Option<(u64, Option<[f64; 2]>)>,
}

/// A document holding this many times fewer nodes than it once held, past `AFRESH_MIN` nodes, is made again from
/// nothing (`View`'s offscreen dormancy: 6,800 nodes left in a document that held 57,000, whose stores kept 41 MB of room
/// for them).
const AFRESH_FACTOR: usize = 4;
const AFRESH_MIN: usize = 16_384;

/// What the core asks of a replaced element's leaf (the C# `NaturalSizes.Answer`): a side it fixed gives the other by
/// the ratio (none: the natural length); both fixed, as given; none, the natural size.
pub fn natural_answer(width: f64, height: f64, ratio: f64, across: core::MeasureAxis, down: core::MeasureAxis) -> core::Size {
    let (fixed_width, fixed_height) = (across.mode == core::MEASURE_EXACTLY, down.mode == core::MEASURE_EXACTLY);
    match (fixed_width, fixed_height) {
        (true, true) => core::Size { width: across.size, height: down.size },
        (true, false) => core::Size { width: across.size, height: if ratio > 0.0 { across.size / ratio } else { height } },
        (false, true) => core::Size { width: if ratio > 0.0 { down.size * ratio } else { width }, height: down.size },
        (false, false) => core::Size { width, height },
    }
}

/// The measure callback: each request's leaf answered from its natural size; returns how many it answered.
unsafe extern "C" fn measure_naturals(context: *mut std::ffi::c_void, requests: *const core::MeasureRequest, count: u32, sizes: *mut core::Size) -> u32 {
    // SAFETY: the context is the document's boxed natural sizes, alive during the apply that calls this; the core passes
    // `count` requests and as many sizes to fill.
    let (naturals, requests, sizes) = unsafe {
        (&*(context as *const Vec<(f64, f64, f64)>), std::slice::from_raw_parts(requests, count as usize), std::slice::from_raw_parts_mut(sizes, count as usize))
    };
    for (request, size) in requests.iter().zip(sizes.iter_mut()) {
        *size = match naturals.get((request.content as usize).wrapping_sub(1)) {
            Some(&(w, h, ratio)) if request.content > 0 => natural_answer(w, h, ratio, request.width, request.height),
            _ => core::Size::default(),
        };
    }
    // How many it answered (anything but count is LF_UI_MEASUREMENT_FAILED).
    count
}

impl Drop for Document {
    fn drop(&mut self) {
        // SAFETY: each pointer came from the core and is destroyed once.
        unsafe {
            core::lf_ui_document_destroy(self.doc);
            for entry in self.by_size.values() {
                core::lf_ui_text_font_destroy(entry.font);
            }
        }
    }
}

fn text_style_raw(t: &TextStyle) -> core::TextStyleRaw {
    core::TextStyleRaw { font_size: t.font_size, line_height: t.line_height, letter_spacing: t.letter_spacing }
}

impl Document {
    pub(crate) fn trim_idle(&mut self) {
        // SAFETY: this is our own live handle, created by the linked UI core.
        // The idle path holds the document exclusively, outside apply or measure.
        unsafe { &mut *self.doc.cast::<lilyframe_ui::UiDocumentHandle>() }.trim_idle();
    }

    /// The fonts this document was made with (their files read once), for the document a page compiled again gets.
    pub fn take_fonts(&mut self) -> FontFiles {
        std::mem::replace(&mut self.fonts, FontFiles::new(String::new(), HashMap::new()))
    }

    pub fn new(fonts: FontFiles, node_count: usize) -> Result<Document, CoreError> {
        core::link();
        let mut doc = ptr::null_mut();
        // SAFETY: the out pointer is valid.
        let status = unsafe { core::lf_ui_document_create(core::DOCUMENT_ABI, (node_count as u32).min(core::DOCUMENT_MAX_NODES), &mut doc) };
        if status != core::OK || doc.is_null() {
            return Err(CoreError(format!("the core refused to create a document (status {status}; document ABI {})", unsafe {
                core::lf_ui_document_abi_version()
            })));
        }
        // SAFETY: the document made above. (Told so, it writes no scene commands: `apply_batch_moving` gives no buffer.)
        unsafe { core::lf_ui_document_want_scene(doc, 0) };
        // SAFETY: as above. (A page is shown whatever lengths it has: one box too far left it blank.)
        unsafe { core::lf_ui_document_bound_boxes(doc, 1) };
        Ok(Document {
            doc,
            fonts,
            by_size: HashMap::new(),
            font_info: HashMap::new(),
            ids: Vec::new(),
            nodes_by_id: BySlot::default(),
            pending: Vec::new(),
            pending_index: HashMap::new(),
            layout_owed: false,
            deep: false,
            text: Vec::new(),
            revision: 0,
            built: false,
            screen_scale: 1.0,
            zoom: 1.0,
            width: -1.0,
            height: -1.0,
            batches: 0,
            paint_reads: 0,
            paint_revision: u64::MAX,
            paint_refused: u64::MAX,
            paint: Vec::new(),
            glyphs: Vec::new(),
            scene_revision: u64::MAX,
            geometry_revision: 0,
            scene_geometry: u64::MAX,
            order_revision: 0,
            sent_position: HashMap::new(),
            recoloured: HashMap::new(),
            recolour_current: false,
            inserts_ms: 0.0,
            scrolled_since_read: false,
            paint_window: None,
            paint_scale: 1.0,
            scrolled: Vec::new(),
            offsets: Vec::new(),
            offsets_serial: 0,
            offsets_when: None,
            deferred: Vec::new(),
            filled: None,
            scene: Vec::new(),
            scene_index: BySlot::default(),
            cursor_images: Vec::new(),
            naturals: Box::default(),
            natural_keys: HashMap::new(),
            revision_base: 0,
            high_water: 0,
            restore: None,
            anchor_records: HashMap::new(),
            anchor_names: HashMap::new(),
            anchors_for: None,
        })
    }

    /// Whether the core's document holds many times fewer nodes than it once did (`AFRESH_FACTOR`): it keeps room for
    /// all of them, which only a document made afresh gives back (`start_afresh`).
    pub fn wants_afresh(&self) -> bool {
        self.built && self.high_water > AFRESH_MIN && self.ids.len() * AFRESH_FACTOR < self.high_water
    }

    /// The core's document made again from nothing for the same page, its next layout building it whole: what the old
    /// one kept for nodes long gone (its slots, styles, strings, the layout's pools) given back. The scroll containers'
    /// offsets and the painted band are put back once it is built; the focus is the caller's to put back
    /// (`View::refocus`). The revisions the view reads go on from where they were; the fonts' files, the replaced
    /// elements' natural sizes and the cursors' images are kept.
    pub fn start_afresh(&mut self) -> Result<(), CoreError> {
        let offsets: Vec<(usize, f64, f64)> = self.scroll_offsets().collect();
        let mut fresh = Document::new(self.take_fonts(), self.ids.len())?;
        fresh.revision_base = self.revision_base + self.revision + 1;
        fresh.geometry_revision = self.geometry_revision + 1;
        fresh.order_revision = self.order_revision + 1;
        fresh.offsets_serial = self.offsets_serial + 1;
        fresh.batches = self.batches;
        fresh.paint_reads = self.paint_reads + 1;
        fresh.scrolled = std::mem::take(&mut self.scrolled);
        fresh.cursor_images = std::mem::take(&mut self.cursor_images);
        fresh.naturals = std::mem::take(&mut self.naturals);
        fresh.natural_keys = std::mem::take(&mut self.natural_keys);
        fresh.restore = Some((offsets, self.paint_window));
        fresh.set_paint_scale(self.paint_scale);
        fresh.zoom = self.zoom;
        *self = fresh;
        Ok(())
    }

    pub fn revision(&self) -> u64 {
        self.revision_base + self.revision
    }

    pub fn node_of(&self, id: NodeId) -> Option<usize> {
        self.nodes_by_id.get(&id)
    }

    /// The font size of a document font a text command names.
    pub fn font_size_of(&self, number: u32) -> f64 {
        self.font_info.get(&number).map(|e| e.1).unwrap_or(16.0)
    }

    /// The ascent of the document font a text command names (its face's, at its size): where its lines go (the C# host's
    /// `AscentOf`; 0.9 of its size for a font not known).
    pub fn ascent_of(&self, number: u32) -> f64 {
        self.font_info.get(&number).map(|e| e.2).unwrap_or_else(|| self.font_size_of(number) * 0.9)
    }

    /// The face a document font was made for.
    pub fn font_face_of(&self, number: u32) -> &str {
        self.font_info.get(&number).map(|e| e.0.as_str()).unwrap_or("")
    }

    fn create_font(&mut self, key: &FontKey, used: impl Iterator<Item = u32>) -> Result<(), CoreError> {
        let _zoomed = self.zoomed();
        let (face, size, marks) = (key.0.as_str(), f64::from_bits(key.1), key.2);
        // Measured at the font the browser makes for the size (platform_size), set at the size itself: the core scales
        // nothing.
        let measured = platform_size(size, lilyframe_truetype::screen_scale());
        // A fallback run's font of an explicit line height (text_key: "face\u{1}element face"): its face's glyphs and
        // kerning, its element's line metrics (the C# MixedFontSource).
        let (glyph_face, metrics_face) = face.split_once('\u{1}').unwrap_or((face, face));
        // A face the page did not name when it was compiled has no file in the bundle: looked up now, whichever change
        // first names it (a script's new text, a class or a state that restyles a kept text or strut into it).
        self.fonts.learn(glyph_face);
        self.fonts.learn(metrics_face);
        let source = self
            .fonts
            .metrics(glyph_face)
            .ok_or_else(|| self.fonts.unread(glyph_face))?;
        let line_source = if metrics_face == glyph_face {
            source.clone()
        } else {
            self.fonts
                .metrics(metrics_face)
                .ok_or_else(|| self.fonts.unread(metrics_face))?
        };
        // Printable ASCII and what the page uses (a character typed later rebuilds the font): the C# host adds Latin-1
        // too, which measures nothing differently but multiplies the kerning pairs the core keeps per font.
        let mut characters: BTreeSet<u32> = common_characters().into_iter().filter(|&c| c <= 0x7E).collect();
        // A clamped line can end in a generated ellipsis absent from the source text.
        characters.insert(0x2026);
        // Beyond the BMP too (emoji, plane 2's Han): the core keys glyphs by code point.
        characters.extend(used.filter(|&c| !(0xD800..=0xDFFF).contains(&c)));
        // The hyphen drawn where a line breaks at a soft one.
        if characters.contains(&0xAD) {
            characters.insert(0x2D);
        }
        if let Some(old) = self.by_size.get(key) {
            characters.extend(old.characters.iter().copied());
        }
        // (The archive knows a font by its file's tables, which are not where a stand-in's lines come from.)
        let stand_in = [glyph_face, metrics_face].iter().any(|f| lilyframe_compiler::fallback::stand_in_lines(f).is_some());
        let request = self.fonts.archive.as_ref().filter(|_| !stand_in).and_then(|archive| {
            // Sequence advances come from the host, not the font tables in the archive.
            if crate::clusters::emoji::enabled()
                && characters.range(0x231A..).any(|&c| crate::clusters::advance(self.fonts.file_of(glyph_face), c, measured).is_some())
            {
                return None;
            }
            archive.request(self.fonts.file_of(glyph_face), self.fonts.file_of(metrics_face), size, measured, &characters)
        });
        let (metrics, glyphs, prepared) = if let Some(record) = request.as_ref().and_then(|r| r.load(size, &characters)) {
            (record.metrics, record.glyphs, Some(record.units))
        } else {
            let (ascent, descent, gap) = line_source.line_metrics(measured);
            // (A few fonts say a negative gap, macOS's Tamil Sangam MN: a line keeps a height, or the core refuses the page.)
            let metrics =
                core::FontMetrics { pixel_size: size, ascent, descent: -descent, line_gap: gap.max(-ascent - descent), missing_advance: 0.0, x_height: line_source.x_height(measured), cap_height: line_source.cap_height(measured) };
            // A stand-in of an emoji sequence takes its cluster's advance, a continuation none (clusters).
            let cluster_file = self.fonts.face_file(glyph_face).unwrap_or_default();
            let glyphs: Vec<core::GlyphAdvance> = characters
                .iter()
                .filter_map(|&c| {
                    let advance = crate::clusters::advance(cluster_file, c, measured).or_else(|| source.advance(c, measured)).or_else(|| source.box_advance(c, measured))?;
                    (advance.is_finite() && advance >= 0.0).then_some(core::GlyphAdvance { codepoint: c, reserved: 0, advance })
                })
                .collect();
            (metrics, glyphs, None)
        };
        let list: Vec<u32> = characters.iter().copied().collect();
        let units = self.fonts.kerning_units(glyph_face, &source, list, prepared);
        if let Some(request) = request {
            request.save(&metrics, &glyphs, &units);
        }
        let pairs = FontFiles::scale_pairs(&units, &source, measured);
        drop(units);
        let room = if marks == Marks::None { 0.0 } else { lilyframe_compiler::compiler::emphasis::height(size) };
        let traits = core::FontTraits {
            over: if marks == Marks::Over { room } else { 0.0 },
            under: if marks == Marks::Under { room } else { 0.0 },
            em_ascent: source.em_ascent(size).clamp(0.0, size),
            // (HarfBuzz gives each glyph of a pair half of a `kern` or `kerx` table's kerning, GPOS says which moves.)
            flags: if source.kerns() && source.kerning_table() == 0 { core::FONT_SPLIT_KERNING } else { 0 },
            reserved: 0,
            upright: source.upright(measured).0,
        };
        let mut font = ptr::null_mut();
        // SAFETY: the arrays live through the call.
        let status = unsafe {
            core::lf_ui_text_font_create_with(
                core::TEXT_ABI,
                &metrics,
                glyphs.as_ptr(),
                glyphs.len() as u32,
                pairs.as_ptr(),
                pairs.len() as u32,
                &traits,
                &mut font,
            )
        };
        if status != core::OK || font.is_null() {
            return Err(CoreError(format!("the core refused the font '{face}' at {size} px: status {status}")));
        }
        let mut number = 0u32;
        // SAFETY: the document and the font are live.
        let status = unsafe { core::lf_ui_document_add_font(self.doc, font, &mut number) };
        if status != core::OK {
            unsafe { core::lf_ui_text_font_destroy(font) };
            return Err(CoreError(format!("registering the font '{face}' at {size} px: status {status}")));
        }
        if let Some(old) = self.by_size.remove(key) {
            // SAFETY: the document keeps its own reference; this one is ours.
            unsafe { core::lf_ui_text_font_destroy(old.font) };
        }
        self.font_info.insert(number, (key.0.clone(), size, metrics.ascent.abs()));
        self.by_size.insert(key.clone(), FontEntry { font, number, characters });
        Ok(())
    }

    // A text's or strut's font: its face at its size, a size of 0 (CSS font-size: 0, document ABI 40) the face's 1 px
    // font (the C# LilyDocument.KeyOf and StrutKey), its pixel size staying positive.
    fn key_of(t: &TextStyle) -> FontKey {
        let marks = match t.emphasis.as_deref() {
            Some(e) if e.clear.is_none() => if e.under { Marks::Under } else { Marks::Over },
            _ => Marks::None,
        };
        (t.face.clone(), t.font_size.max(1.0).to_bits(), marks)
    }

    // A text leaf's font: key_of its text style; a run of a text in a fallback face (a leaf of an anonymous "#text-runs"
    // box) of an explicit line height takes its element's metrics, as Blink lets a fallback font lift a line only when
    // line-height is normal: "face\u{1}element face" (the C# LilyDocument.KeyOf).
    fn text_key(page: &Page, n: usize) -> FontKey {
        let node = &page.nodes[n];
        let (face, size, marks) = Self::key_of(&node.text_style);
        if node.text_style.line_height > 0.0
            && node.parent.is_some_and(|p| page.nodes[p].name.as_deref() == Some("#text-runs"))
            && let Some(element) = Self::element_face(page, n)
            && element != face
        {
            return (format!("{face}\u{1}{element}"), size, marks);
        }
        (face, size, marks)
    }

    // A text leaf's text as the core is given it: its emoji sequences as its face shapes them, each a stand-in the engine
    // draws as the shaped cluster (clusters; the C# LilyDocument.CoreText). As many characters, and as long in UTF-16, as
    // the leaf's own text. Then the letters its face draws as one glyph (`ffi`, an icon font's words), but in a text whose
    // letters are set apart, as Blink does (CSS Text 3 §8.2), or that asks for none.
    pub(crate) fn core_text(&mut self, page: &Page, n: usize) -> Option<String> {
        let text = page.nodes[n].text.as_deref()?;
        let (face, ..) = Self::text_key(page, n);
        let glyph_face = face.split_once('\u{1}').map_or(face.as_str(), |(glyph, _)| glyph);
        self.fonts.learn(glyph_face);
        let Some(file) = self.fonts.face_file(glyph_face).map(str::to_owned) else { return Some(text.to_owned()) };
        let font = self.fonts.metrics(glyph_face);
        let text = crate::marks::composed(text, |c| font.as_ref().is_some_and(|font| font.advance(c as u32, 1.0).is_some()));
        let shaped = crate::clusters::shaped(&file, &text);
        let style = &page.nodes[n].text_style;
        if style.unligated || style.letter_spacing != 0.0 || !crate::clusters::joins() {
            return Some(shaped);
        }
        let Some(font) = self.fonts.metrics(glyph_face).filter(|font| font.may_join(&shaped)) else { return Some(shaped) };
        let groups = font.joined(&shaped.chars().collect::<Vec<_>>());
        Some(if groups.is_empty() { shaped } else { crate::clusters::joined(&file, &shaped, &groups) })
    }

    // What the lines of a text leaf that break at its soft hyphens end with; None without one. `auto` is the font's hyphen
    // (U+2010), or a hyphen-minus when it has none (Blink's `ComputedStyle::HyphenString`).
    fn hyphen_of(&mut self, page: &Page, n: usize) -> Option<String> {
        let node = &page.nodes[n];
        node.text.as_deref().filter(|text| text.contains('\u{AD}'))?;
        if let Some(hyphen) = node.text_style.hyphen.as_deref() {
            // (A line break in it is as wide as a space, and breaks nothing.)
            return Some(hyphen.replace(['\n', '\r', '\t', '\u{C}'], " "));
        }
        let (face, ..) = Self::text_key(page, n);
        let glyph_face = face.split_once('\u{1}').map_or(face.as_str(), |(glyph, _)| glyph);
        self.fonts.learn(glyph_face);
        let own = self.fonts.metrics(glyph_face).is_some_and(|font| font.advance(0x2010, 1.0).is_some());
        Some(if own { "\u{2010}" } else { "-" }.to_owned())
    }

    // The characters a text leaf's font needs: its text's, and its hyphen's.
    fn drawn_characters(&mut self, page: &Page, n: usize) -> Vec<u32> {
        let mut text = self.core_text(page, n).unwrap_or_default();
        text.push_str(&self.hyphen_of(page, n).unwrap_or_default());
        text.chars().map(|c| c as u32).collect()
    }

    // The face of the element a text is in: its nearest box with a font of its own (a strut).
    fn element_face(page: &Page, n: usize) -> Option<String> {
        let mut at = page.nodes[n].parent;
        let mut first_line = page.nodes[n].style.first_line();
        while let Some(p) = at {
            let node = &page.nodes[p];
            // (On the first line, the one the element has there: the first node in its box.)
            let there = node.children.first().filter(|_| first_line).map(|&c| &page.nodes[c]).filter(|c| c.style.first_line());
            if let Some(strut) = there.and_then(|c| c.strut.as_ref()).or(node.strut.as_ref()) {
                return Some(strut.face.clone());
            }
            first_line |= node.style.first_line();
            at = node.parent;
        }
        None
    }

    fn append_text(&mut self, s: &str) -> (u32, u32) {
        if s.is_empty() {
            return (0, 0);
        }
        let offset = self.text.len() as u32;
        self.text.extend_from_slice(s.as_bytes());
        (offset, s.len() as u32)
    }

    /// What node `n` is to depth, in the batch's text as the core reads it (`LF_UI_EXTRA_DEPTH`): empty for a flat box, None
    /// while no box of the page leaves its plane.
    fn append_depth(&mut self, page: &Page, n: usize) -> Option<(u32, u32)> {
        self.deep.then(|| {
            let text = page.nodes[n].depth_text();
            self.append_text(&text)
        })
    }

    /// Whether some box of the page has left its plane since the document was built.
    pub fn is_deep(&self) -> bool {
        self.deep
    }

    /// A box of the page leaves its plane from now on: what each box is to depth sent at the next layout.
    fn look_deep(&mut self, page: &Page) {
        self.deep = true;
        self.tell_depths(page);
    }

    /// What each box is to depth sent again at the next layout, on a page where some box left its plane.
    pub fn tell_depths(&mut self, page: &Page) {
        for n in 0..page.nodes.len() {
            if self.deep && !page.nodes[n].depth_text().is_empty() {
                self.pending_for(n).fields |= field::POSITION;
            }
        }
    }

    fn cursor_image_id(&mut self, cursor: &crate::page::Cursor) -> u32 {
        if let Some(i) = self.cursor_images.iter().position(|c| c == cursor) {
            return i as u32 + 1;
        }
        self.cursor_images.push(cursor.clone());
        self.cursor_images.len() as u32
    }

    /// A node's whole style for the core (LilyDocument.StyleOf): its style, its pointer and focus semantics, its text.
    /// The content key of a natural size and ratio (one per distinct triple, from 1).
    fn natural_key(&mut self, width: f64, height: f64, ratio: f64) -> u64 {
        let naturals = &mut self.naturals;
        *self.natural_keys.entry((width.to_bits(), height.to_bits(), ratio.to_bits())).or_insert_with(|| {
            naturals.push((width, height, ratio));
            naturals.len() as u64
        })
    }

    fn style_of(&mut self, page: &Page, n: usize) -> Style {
        let node: &Node = &page.nodes[n];
        let mut style: Style = (*node.style).clone();
        style.set_u32(752, node.cursor.keyword as u32 + 1);
        let image = if node.cursor.images.is_empty() { 0 } else { self.cursor_image_id(&node.cursor.clone()) };
        let node = &page.nodes[n];
        style.set_u32(756, image);
        style.set_u32(760, if node.selectable { core::USER_SELECT_TEXT } else { core::USER_SELECT_NONE });
        style.set_u32(
            764,
            if node.field.is_some() { core::POINTER_EDITABLE } else { 0 } | if node.no_pointer { core::POINTER_NONE } else { 0 },
        );
        if node.corner_radius > 0.0 && style.radii() == [0.0; 4] {
            style.set_radii([node.corner_radius as f64; 4]);
        }
        style.bound_radii();
        let set_focusable = |style: &mut Style, tab: i32| {
            style.set_u32(536, core::FOCUS_FOCUSABLE);
            style.set_i32(540, tab);
        };
        if node.is_clickable() {
            set_focusable(&mut style, 0);
            style.set_u32(544, if node.href.is_some() { core::ROLE_LINK } else { core::ROLE_BUTTON });
        } else if node.field.as_ref().is_some_and(|f| !f.disabled) {
            set_focusable(&mut style, node.tab_index.unwrap_or(0));
            style.set_u32(544, core::ROLE_TEXT_FIELD);
        } else if node.tab_index.is_some() || node.control == crate::page::Control::Button {
            set_focusable(&mut style, node.tab_index.unwrap_or(0));
            if node.control == crate::page::Control::Button {
                style.set_u32(544, core::ROLE_BUTTON);
            }
        }
        let set_strut = |style: &mut Style, font: u32, t: Option<&TextStyle>| {
            style.set_u32(440, CONTENT_NONE);
            style.set_u32(448, 0);
            style.set_u32(452, 0);
            style.set_u32(496, font);
            style.set_u32(500, 0);
            style.set_u32(504, 0);
            let t = t.cloned().unwrap_or_default();
            style.set_f64(512, t.font_size);
            style.set_f64(520, t.line_height);
            style.set_u32(576, if t.line_height == 0.0 { LINE_HEIGHT_NORMAL } else { 1 });
            style.set_f64(528, t.letter_spacing);
        };
        // A line height the page gave as a length sent as a length (document ABI 11's LF_UI_LINE_HEIGHT_LENGTH), not as its
        // ratio to the font size: the core rounds a length to 1/64 px and a number as Chromium's float percent, as Edge does
        // (the ratio the text style carries multiplied back; the C# host's 529e75d5, `LineHeightAsLength`). A text of size 0
        // carries the length itself.
        let as_length = |style: &mut Style, unit: u32| -> bool {
            if unit != LINE_HEIGHT_LENGTH {
                return false;
            }
            let size = style.f64_at(512);
            let length = style.f64_at(520) * if size == 0.0 { 1.0 } else { size };
            style.set_f64(520, length);
            style.set_u32(576, LINE_HEIGHT_LENGTH);
            true
        };
        if node.line_break {
            let strut = node.strut.clone();
            let unit = node.style.line_height_unit();
            let number = strut.as_ref().and_then(|s| self.by_size.get(&Self::key_of(s)).map(|e| e.number));
            match (number, strut.as_ref()) {
                (Some(number), Some(s)) => {
                    set_strut(&mut style, number, Some(s));
                    // (A line height of 0 is one, as a strut's below.)
                    if !as_length(&mut style, unit) && s.line_height == 0.0 && unit != LINE_HEIGHT_NORMAL {
                        style.set_u32(576, unit);
                    }
                }
                _ => set_strut(&mut style, 0, None),
            }
            if !node.style.first_line() {
                style.set_u32(0, DISPLAY_INLINE);
            }
            style.set_u32(440, CONTENT_BREAK);
        } else if node.text.is_none()
            && let Some(&(width, height)) = node.natural.as_deref()
            && node.children.is_empty()
        {
            // A replaced element: a leaf the core measures by its natural size, its ratio the style's, and sizes as CSS
            // sizes replaced boxes (document ABI 35); it has no text fields (white space, alignment and line height are
            // its lines', and it has none; nor text flags, document ABI 41: the core refuses them on a measured leaf).
            // (Below zero, the ratio of its content box, which is what is measured.)
            let ratio = style.f64_at(64).abs();
            let key = self.natural_key(width, height, ratio);
            style.set_u32(440, CONTENT_REPLACED);
            style.set_u32(448, key as u32);
            style.set_u32(452, (key >> 32) as u32);
            style.set_u32(568, 0);
            style.set_u32(572, 0);
            style.set_u32(576, 0);
            style.set_u32(932, 0);
            style.clear_text_indent();
        } else if node.text.is_none()
            && let Some(strut) = node.strut.clone()
            && let Some(number) = self.by_size.get(&Self::key_of(&strut)).map(|e| e.number)
        {
            // The box's own font: its lines' strut, or an inline box's content area (a size of 0 included, document
            // ABI 40: its font is the face's 1 px one, scaled by 0).
            let unit = page.nodes[n].style.line_height_unit();
            set_strut(&mut style, number, Some(&strut));
            if !as_length(&mut style, unit) && strut.line_height == 0.0 && unit != LINE_HEIGHT_NORMAL {
                style.set_u32(576, unit);
            }
        } else if node.text.is_none() {
            // A box sent without a font has no lines of its own to indent (document ABI 38: the indent goes with the strut
            // fields; the core refuses text fields on a box without one).
            style.clear_text_indent();
        }
        let node = &page.nodes[n];
        let label = node.label.clone().filter(|l| !l.is_empty());
        let grid = node.grid.clone();
        let placement = node.grid_placement.clone();
        let text = self.core_text(page, n);
        let text_style = node.text_style.clone();
        let unit = node.style.line_height_unit();
        let hyphen = self.hyphen_of(page, n).map_or(0, |hyphen| {
            // SAFETY: the string's own bytes, which live through the call.
            unsafe { core::lf_ui_hyphen(hyphen.as_ptr(), hyphen.len() as u32) }
        });
        let (lo, ll) = match label {
            Some(l) => self.append_text(&l),
            None => (0, 0),
        };
        style.set_u32(552, if ll == 0 { 0 } else { lo });
        style.set_u32(556, ll);
        if let Some(g) = grid {
            for (i, s) in g.iter().enumerate() {
                let (o, l) = self.append_text(s);
                style.set_u32(640 + 8 * i, if l == 0 { 0 } else { o });
                style.set_u32(644 + 8 * i, l);
            }
        }
        if let Some(lines) = placement {
            // Row start, row end, column start, column end at 688, 704, 720, 736.
            for (i, line) in lines.iter().enumerate() {
                let at = 688 + 16 * i;
                let (o, l) = if line.name.is_empty() { (0, 0) } else { self.append_text(&line.name) };
                style.set_u32(at, line.kind);
                style.set_i32(at + 4, line.integer);
                style.set_u32(at + 8, o);
                style.set_u32(at + 12, l);
            }
        }
        if let Some(t) = text {
            let number = self.by_size.get(&Self::text_key(page, n)).map(|e| e.number).unwrap_or(0);
            style.set_u32(460, text_style.rgba);
            let (o, l) = self.append_text(&t);
            style.set_u32(440, CONTENT_TEXT);
            style.set_u32(448, hyphen);
            style.set_u32(452, 0);
            style.set_u32(496, number);
            style.set_u32(500, o);
            style.set_u32(504, l);
            style.set_f64(512, text_style.font_size as f64);
            style.set_f64(520, text_style.line_height);
            style.set_u32(576, if text_style.line_height == 0.0 { LINE_HEIGHT_NORMAL } else { 1 });
            style.set_f64(528, text_style.letter_spacing);
            if !as_length(&mut style, unit) && text_style.line_height == 0.0 && unit != LINE_HEIGHT_NORMAL {
                style.set_u32(576, unit);
            }
        }
        style
    }

    /// Lays the page out at this size: the first call builds the document in one batch, later ones send what changed.
    pub fn layout(&mut self, page: &Page, width: f64, height: f64) -> Result<(), CoreError> {
        let (width, height) = (width.max(0.0), height.max(0.0));
        if !self.built {
            return self.build(page, width, height);
        }
        if width != self.width || height != self.height {
            self.pending_for(page.root()).fields |= field::WIDTH | field::HEIGHT;
            self.width = width;
            self.height = height;
        }
        if !self.pending.is_empty() || self.layout_owed {
            self.apply_pending(page)?;
        }
        Ok(())
    }

    /// Lays out what `rebase` left to the next `layout`, what is pending kept for that one: an event is looked for among
    /// boxes that are all placed. (Refused, it is left to the next `layout`, which says why.)
    pub fn settle(&mut self) {
        if !std::mem::take(&mut self.layout_owed) {
            return;
        }
        self.text.clear();
        self.layout_owed = self.apply_batch_moving(&[], &mut [], true, true).is_err();
    }

    /// Whether what `rebase` sent is still to be laid out.
    pub(crate) fn owes_layout(&self) -> bool {
        self.layout_owed
    }

    /// Whether its boxes are those of the page as it is, whatever the window.
    pub(crate) fn is_laid_out(&self) -> bool {
        self.built && self.pending.is_empty() && !self.layout_owed
    }

    /// Whether its boxes are those of the page as it is, in a window of this size. (What a script changed is applied at the
    /// end of its turn, and laid out by the next frame, which another script may come before: a timer, an animation frame, a
    /// message. It read a box added before it as 0 high, one changed as it was.)
    pub(crate) fn has_viewport(&self, width: f64, height: f64) -> bool {
        self.built && self.pending.is_empty() && !self.layout_owed && self.width == width && self.height == height && !self.for_another_screen()
    }

    /// Whether its fonts were measured for a screen of another scale than the window's now (`set_screen_scale`): their
    /// lines are then other heights, and it is made afresh (`View::fit_screen`).
    pub(crate) fn for_another_screen(&self) -> bool {
        self.built && self.screen_scale != self.screen()
    }

    /// The screen's pixels a CSS pixel covered when its fonts were measured: they are drawn at the sizes they were measured at.
    pub(crate) fn measured_screen(&self) -> f64 {
        self.screen_scale
    }

    /// The page is zoomed so much (`View::set_zoom`), or is in an iframe of one that is: another zoom has it made afresh, as
    /// another screen (`for_another_screen`).
    pub(crate) fn set_zoom(&mut self, zoom: f64) {
        self.zoom = zoom;
    }

    pub(crate) fn zoom(&self) -> f64 {
        self.zoom
    }

    /// While it is held, what is measured is measured for the page's zoom.
    fn zoomed(&self) -> crate::Zoomed {
        crate::Zoomed::new(self.zoom)
    }

    /// The screen's pixels a CSS pixel of the page covers, zoomed as it is: what its lines are rounded to.
    pub(crate) fn screen(&self) -> f64 {
        let _zoomed = self.zoomed();
        lilyframe_truetype::screen_scale()
    }

    fn build(&mut self, page: &Page, width: f64, height: f64) -> Result<(), CoreError> {
        if self.fonts.archive.is_none() {
            self.fonts.archive = metrics::Archive::capture();
        }
        self.screen_scale = self.screen();
        let mut groups: HashMap<FontKey, Vec<usize>> = HashMap::new();
        for n in 0..page.nodes.len() {
            if page.nodes[n].text.is_some() {
                groups.entry(Self::text_key(page, n)).or_default().push(n);
            }
        }
        let mut keys: Vec<_> = groups.keys().cloned().collect();
        keys.sort();
        for key in keys {
            let nodes = groups.remove(&key).unwrap();
            let mut used: Vec<u32> = Vec::new();
            for &n in &nodes {
                used.extend(self.drawn_characters(page, n));
            }
            self.create_font(&key, used.into_iter())?;
        }
        let mut struts: Vec<FontKey> =
            page.nodes.iter().filter(|n| n.text.is_none()).filter_map(|n| n.strut.as_deref().map(Self::key_of)).collect();
        struts.sort();
        struts.dedup();
        for key in struts {
            if !self.by_size.contains_key(&key) {
                self.create_font(&key, std::iter::empty())?;
            }
        }
        // The first layout may happen after the opening scope. Release the
        // archive here and never look up new text or zoom sizes on disk.
        self.fonts.archive = None;
        self.deep = page.nodes.iter().any(|n| n.leaves_plane());
        // The tree in preorder, in batches of at most the core's LF_UI_MAX_OPERATIONS (a page of more nodes, up to the
        // document's 2^20, is built in several applies): a parent in an earlier batch is named by its id.
        self.text.clear();
        let mut all_ids = vec![NodeId::default(); page.nodes.len()];
        let mut ops: Vec<Op> = Vec::with_capacity(page.nodes.len().min(core::MAX_OPERATIONS));
        let mut batch: Vec<usize> = Vec::new();
        let mut in_batch: HashMap<usize, u32> = HashMap::new();
        for n in page.preorder() {
            if self.batch_is_full(&ops) {
                // (Laid out once, with the last batch: a long article of 20 000 nodes was laid out three times.)
                self.hold_layout(true);
                let built = self.flush_build(page, &mut ops, &mut batch, &mut all_ids);
                self.hold_layout(false);
                built?;
                in_batch.clear();
            }
            let mut style = self.style_of(page, n);
            // (A float's shape, document ABI 52: in the batch's text, as the grid's strings.)
            let shape = self.append_text(page.nodes[n].shape.as_deref().unwrap_or_default());
            let depth = self.append_depth(page, n).filter(|depth| depth.1 > 0);
            if n == page.root() {
                style.set_width(Length::Points(width));
                style.set_height(Length::Points(height));
            }
            let parent = match page.nodes[n].parent {
                Some(p) => match in_batch.get(&p) {
                    Some(&at) => core::NodeRef::inserted(at),
                    None => core::NodeRef::existing(all_ids[p]),
                },
                None => core::NodeRef::default(),
            };
            in_batch.insert(n, ops.len() as u32);
            batch.push(n);
            ops.push(Op {
                kind: core::OP_INSERT,
                fields: field::ALL,
                target: core::NodeRef::default(),
                parent,
                before: core::NodeRef::default(),
                style,
                semantics: semantic::ALL,
                // A MathML box's layout (bundle prop MATH, document ABI 42).
                extras: page.nodes[n].math.as_deref().map_or(0, Op::extras_of) | core::Multicol::extras_of(page.nodes[n].multicol.as_deref()),
                math: page.nodes[n].math.as_deref().copied().unwrap_or_default(),
                // Its columns (document ABI 44).
                multicol: page.nodes[n].multicol.as_deref().copied().unwrap_or_default(),
                shape_offset: 0,
                shape_length: 0,
                depth_offset: 0,
                depth_length: 0,
            }.shaped(shape).seen(depth));
        }
        self.flush_build(page, &mut ops, &mut batch, &mut all_ids)?;
        self.layout_owed = false;
        self.nodes_by_id.number(&all_ids, |id| *id);
        self.ids = all_ids;
        self.width = width;
        self.height = height;
        self.built = true;
        // The build's buffer given back: the batch text it sized for the whole page (a later batch grows it again only as
        // far as it needs).
        self.text = Vec::new();
        self.high_water = self.ids.len();
        // A document made afresh (`start_afresh`): its scroll containers where they were, its band as it was.
        if let Some((offsets, window)) = self.restore.take() {
            for (n, x, y) in offsets {
                self.scroll(n, x, y);
            }
            if window.is_some() {
                self.set_paint_window(window);
            }
        }
        Ok(())
    }

    /// Whether what follows `ops` goes in another batch: the core refuses one of more operations, or of more text.
    fn batch_is_full(&self, ops: &[Op]) -> bool {
        ops.len() >= core::MAX_OPERATIONS || self.text.len() >= core::FULL_TEXT
    }

    /// One batch of the build applied: its nodes' ids into `all_ids`.
    fn flush_build(&mut self, page: &Page, ops: &mut Vec<Op>, batch: &mut Vec<usize>, all_ids: &mut [NodeId]) -> Result<(), CoreError> {
        if ops.is_empty() {
            return Ok(());
        }
        let mut ids = vec![NodeId::default(); ops.len()];
        self.apply_batch(ops, &mut ids).map_err(|e| {
            let detail = e
                .1
                .and_then(|i| batch.get(i as usize))
                .and_then(|&n| page.nodes.get(n))
                .map(|n| {
                    format!(
                        " The node: {} (display {}, content {}).",
                        n.name.clone().unwrap_or_default(),
                        n.style.display(),
                        n.style.content_kind()
                    )
                })
                .unwrap_or_default();
            CoreError(format!("{}{detail}", e.0))
        })?;
        for (i, &n) in batch.iter().enumerate() {
            all_ids[n] = ids[i];
        }
        ops.clear();
        batch.clear();
        self.text.clear();
        Ok(())
    }

    fn apply_batch(&mut self, ops: &[Op], ids: &mut [NodeId]) -> Result<(), (String, Option<u32>)> {
        // A document built or its tree changed: what was sent of positions is forgotten (each node's next Position patch
        // counts as one that may reorder).
        self.sent_position.clear();
        self.apply_batch_moving(ops, ids, true, true)
    }

    /// A batch; `reorders`: whether it may change the painting order, `moves`: whether it may move boxes (both false for
    /// one that only recolours; `reorders` false too for one that only turns transformations).
    fn apply_batch_moving(&mut self, ops: &[Op], ids: &mut [NodeId], reorders: bool, moves: bool) -> Result<(), (String, Option<u32>)> {
        let _zoomed = self.zoomed();
        // The list read no longer stands: read again (and the colours given since forgotten) at the next paint. Every
        // batch, a rebase's too (the scripts' new nodes and those they took out): a recolouring before one left the list
        // taken for current, drawn as read before the batch (VS Code's title bar toolbars, inserted after a hover's
        // colour, were drawn as the nodes they replaced, out of the paint order, under the title bar, until a hover).
        self.recolour_current = false;
        if reorders {
            self.order_revision += 1;
        }
        if moves {
            self.geometry_revision += 1;
        }
        let mut result = core::BatchResult::default();
        // (No scene commands: this document reads its boxes and its paint, `lf_ui_document_want_scene`.)
        // SAFETY: every buffer is live and sized as passed.
        let status = unsafe {
            core::lf_ui_document_apply(
                self.doc,
                self.revision,
                ops.as_ptr(),
                ops.len() as u32,
                if self.text.is_empty() { ptr::null() } else { self.text.as_ptr() },
                self.text.len() as u32,
                if ids.is_empty() { ptr::null_mut() } else { ids.as_mut_ptr() },
                ids.len() as u32,
                ptr::null_mut(),
                0,
                Some(measure_naturals),
                &*self.naturals as *const Vec<(f64, f64, f64)> as *mut std::ffi::c_void,
                &mut result,
            )
        };
        if status != core::OK {
            let at = (result.error_operation != core::NO_OPERATION).then_some(result.error_operation);
            return Err((
                format!(
                    "The LilyFrame core refused the batch: status {status}{}.",
                    at.map(|a| format!(" at operation {a}")).unwrap_or_default()
                ),
                at,
            ));
        }
        self.revision = result.document_revision;
        self.batches += 1;
        // (A batch clamps the offsets again to what now overflows, and drops a removed node's.)
        if !self.offsets.is_empty() {
            self.read_offsets();
        }
        Ok(())
    }

    fn pending_for(&mut self, n: usize) -> &mut Pending {
        let i = *self.pending_index.entry(n).or_insert_with(|| {
            self.pending.push((n, Pending::default()));
            self.pending.len() - 1
        });
        &mut self.pending[i].1
    }

    /// Sends these fields of a node's style again at the next layout.
    pub fn restyle(&mut self, page: &Page, n: usize, fields: u32, semantics: u32) {
        if fields & field::CONTENT != 0
            && page.nodes[n].text.is_none()
            && let Some(strut) = page.nodes[n].strut.clone()
            && !self.by_size.contains_key(&Self::key_of(&strut))
        {
            let _ = self.create_font(&Self::key_of(&strut), std::iter::empty());
        }
        let p = self.pending_for(n);
        p.fields |= fields;
        p.semantics |= semantics & (semantic::FOCUS | semantic::ROLE | semantic::POINTER);
    }

    /// A node restyled gained or lost an outline or a stacking context: no colour alone, the core's list is another.
    pub fn commands_changed(&mut self, n: usize) {
        self.pending_for(n).commands = true;
    }

    /// Gives a node this background at the next layout (hover, pressed, back to its own).
    pub fn set_background(&mut self, n: usize, rgba: u32) {
        let p = self.pending_for(n);
        p.fields |= field::RGBA;
        p.rgba = Some(rgba);
    }

    /// A text leaf's colour changed, nothing else of it: its colour sent alone (nothing measured again).
    pub fn text_recoloured(&mut self, n: usize) {
        self.pending_for(n).fields |= field::TEXT_RGBA;
    }

    /// Whether a pending change is a colour the display list can take without being read again: a background that is
    /// drawn (it has a fill) and is no image's or control's marker, a text leaf's colour, a border's colour on a border
    /// of no width (currentColor following the text).
    fn recolourable(&mut self, page: &Page, n: usize, p: &Pending, rgba: u32) -> bool {
        const COLOURS: u32 = field::RGBA | field::TEXT_RGBA | field::BORDER_RGBA;
        if p.fields & !COLOURS != 0 || p.semantics != 0 || p.commands {
            return false;
        }
        let node = &page.nodes[n];
        if p.fields & field::TEXT_RGBA != 0 && node.text.is_none() {
            return false;
        }
        if p.fields & field::BORDER_RGBA != 0 && node.style.border().iter().any(|&w| w != 0.0) {
            return false;
        }
        if p.fields & field::RGBA != 0 {
            if rgba == crate::view::FILL_MARKER || node.style.rgba() == crate::view::FILL_MARKER {
                return false;
            }
            let paint = &self.paint;
            let filled = self.filled.get_or_insert_with(|| {
                paint.iter().filter(|c| c.kind == core::PAINT_FILL && c.rgba != crate::view::FILL_MARKER).map(|c| c.node).collect()
            });
            // A background not drawn stays so while it stays transparent; one that appears needs the list read again.
            if !filled.contains(&self.ids[n]) && rgba & 0xFF != 0 {
                return false;
            }
        }
        true
    }

    /// A fill command's colour as it is now (a colour given since the list was read wins).
    pub fn fill_rgba(&self, c: &core::PaintCommand) -> u32 {
        match self.recoloured.get(&c.node) {
            Some(&(Some(fill), _)) => fill,
            _ => c.rgba,
        }
    }

    /// A text command's colour as it is now (a colour given since the list was read wins).
    pub fn text_rgba(&self, c: &core::PaintCommand) -> u32 {
        match self.recoloured.get(&c.node) {
            Some(&(_, Some(text))) => text,
            _ => c.rgba,
        }
    }

    /// The boxes' revision: changed by every batch that may move them, not by one that only recolours.
    pub fn geometry_revision(&self) -> u64 {
        self.geometry_revision
    }

    /// The painting order's revision: changed by every batch that may reorder the page, not by one that only recolours
    /// or turns transformations.
    pub fn order_revision(&self) -> u64 {
        self.order_revision
    }

    // Whether a node sent again under Position keeps the position scheme, z-index, transformed-or-not and plane-or-not it
    // was last sent with (only its transformation's numbers changed); notes what it is sent with now.
    fn same_paint_position(&mut self, page: &Page, n: usize) -> bool {
        let node = &page.nodes[n];
        let now = (node.style.paint_position(), node.z_index, self.deep && page.is_own_side(n));
        self.sent_position.insert(self.ids[n], now) == Some(now)
    }

    /// The core's document revision as it is now (a probe of its scene, nothing read).
    fn core_revision(&self) -> u64 {
        let mut info = core::SceneInfo::default();
        // SAFETY: no buffer, the info only.
        unsafe { core::lf_ui_document_read_scene(self.doc, ptr::null_mut(), 0, &mut info) };
        info.document_revision
    }

    /// A text leaf's text or look changed: sent again (with a new font when it has a character the old one lacks).
    pub fn text_changed(&mut self, page: &Page, n: usize) {
        let key = Self::text_key(page, n);
        let used = self.drawn_characters(page, n);
        let missing = match self.by_size.get(&key) {
            Some(entry) => used.iter().any(|c| !entry.characters.contains(c)),
            None => true,
        };
        if missing {
            let _ = self.create_font(&key, used.into_iter());
        }
        self.pending_for(n).fields |= field::CONTENT | field::TEXT_RGBA;
    }

    /// The page's tree changed (its scripts' changes compiled into it, `Page::rebase` done): the subtrees taken out
    /// removed from the core, the new nodes inserted (in pre-order, each before the next kept sibling), the changed ones
    /// sent again whole, and what is kept by place numbered again (`TreeChange::place`): only the places a splice moved.
    pub fn rebase(&mut self, page: &Page, change: &crate::live::TreeChange) -> Result<(), CoreError> {
        self.inserts_ms = 0.0;
        let place = |o: usize| change.place(o);
        let pending: Vec<(usize, Pending)> = std::mem::take(&mut self.pending).into_iter().filter_map(|(n, p)| place(n).map(|m| (m, p))).collect();
        self.pending_index = pending.iter().enumerate().map(|(i, (n, _))| (*n, i)).collect();
        self.pending = pending;
        // The colours held back from the core go with the next layout's batch: this rebase's batches go without them, and
        // the list read after them (from the core) would not have them.
        for (m, held) in std::mem::take(&mut self.deferred).into_iter().filter_map(|(n, p)| place(n).map(|m| (m, p))).collect::<Vec<_>>() {
            under_held(self.pending_for(m), held);
        }
        self.filled = None;
        if !self.built {
            // Built from the page as it is at the first layout.
            return Ok(());
        }
        if self.ids.len() != change.old_count {
            return Err(CoreError(format!("a change of {} places for a document of {}", change.old_count, self.ids.len())));
        }
        // The page is laid out once, by the batch the next `layout` sends, not after each of these.
        self.hold_layout(true);
        // The topmost of each subtree taken out, a batch at most LF_UI_MAX_OPERATIONS long (elements put to sleep take
        // out tens of thousands: `LiveStates::sleep`).
        let mut ops: Vec<Op> = Vec::new();
        for &o in &change.removed_roots {
            if ops.len() >= core::MAX_OPERATIONS {
                self.flush_inserts(page, &mut ops, &mut Vec::new())?;
            }
            self.recoloured.remove(&self.ids[o]);
            ops.push(Op {
                kind: core::OP_REMOVE_SUBTREE,
                fields: 0,
                target: core::NodeRef::existing(self.ids[o]),
                parent: core::NodeRef::default(),
                before: core::NodeRef::default(),
                style: Style::default(),
                semantics: 0,
                extras: 0,
                math: core::Math::default(),
                multicol: core::Multicol::default(),
                shape_offset: 0,
                shape_length: 0,
                depth_offset: 0,
                depth_length: 0,
            });
        }
        // The ids by place, spliced (the new ones given by the core as they are inserted), and the places by id numbered
        // again where they moved.
        for s in &change.splices {
            for id in &self.ids[s.at..s.at + s.removed] {
                self.nodes_by_id.remove(id);
            }
        }
        crate::live::splice_all(&mut self.ids, &change.splices, std::iter::repeat_n(NodeId::default(), change.added()));
        if let Some(first) = change.splices.first().map(|s| s.at) {
            self.nodes_by_id.renumber(first, place);
        }
        // The fonts the new and changed texts, struts and line breaks need (a face the page did not use yet, a character
        // a font lacks: the font made again).
        let mut wanted: HashMap<FontKey, BTreeSet<u32>> = HashMap::new();
        for &(p, _) in &change.records {
            let n = &page.nodes[p];
            match (&n.text, &n.strut) {
                // (As the core is given it: a stand-in its font does not have would take no room.)
                (Some(_), _) => {
                    let used = self.drawn_characters(page, p);
                    wanted.entry(Self::text_key(page, p)).or_default().extend(used);
                }
                (None, Some(s)) => { wanted.entry(Self::key_of(s)).or_default(); }
                _ => {}
            };
        }
        let mut missing: Vec<_> = wanted.into_iter().filter(|(key, chars)| {
            self.by_size.get(key).is_none_or(|entry| {
                chars.iter().any(|&c| !(0xD800..=0xDFFF).contains(&c) && !entry.characters.contains(&c))
            })
        }).collect();
        // Several sizes of one face often arrive with a single subtree. Give
        // smaller runs a chance to reuse the more complete kerning table.
        missing.sort_unstable_by_key(|(_, chars)| std::cmp::Reverse(chars.len()));
        for (key, chars) in missing {
            // (A face the page did not use yet gets its file in `create_font`.)
            let _ = self.create_font(&key, chars.into_iter());
        }
        if !self.deep && change.inserted().any(|p| page.nodes[p].leaves_plane()) {
            self.look_deep(page);
        }
        // The new nodes in pre-order, a batch at most LF_UI_MAX_OPERATIONS long (a parent in an earlier batch is named by
        // its id).
        self.text.clear();
        // A box that had nothing in it may have been a picture (`content: url()`), under which the core takes nothing: it is
        // told what the box is now before what is put in it. (Refused, the page was compiled again whole at each such change.)
        for &(p, _) in &change.records {
            let node = &page.nodes[p];
            if change.is_new(p) || node.children.is_empty() || !node.children.iter().all(|&c| change.is_new(c)) {
                continue;
            }
            if self.batch_is_full(&ops) {
                self.flush_inserts(page, &mut ops, &mut Vec::new())?;
            }
            let style = self.pending_style(page, p, &Pending { fields: field::CONTENT, ..Pending::default() }).masked(field::CONTENT, 0);
            ops.push(Op {
                kind: core::OP_PATCH,
                fields: field::CONTENT,
                target: core::NodeRef::existing(self.ids[p]),
                parent: core::NodeRef::default(),
                before: core::NodeRef::default(),
                style,
                semantics: 0,
                extras: 0,
                math: core::Math::default(),
                multicol: core::Multicol::default(),
                shape_offset: 0,
                shape_length: 0,
                depth_offset: 0,
                depth_length: 0,
            });
        }
        let mut batch: Vec<usize> = Vec::new();
        let mut in_batch: HashMap<usize, u32> = HashMap::new();
        for p in change.inserted() {
            if self.batch_is_full(&ops) {
                self.flush_inserts(page, &mut ops, &mut batch)?;
                in_batch.clear();
            }
            let Some(q) = page.nodes[p].parent else {
                return Err(CoreError("a new root".into()));
            };
            let parent = match in_batch.get(&q) {
                Some(&at) => core::NodeRef::inserted(at),
                None => core::NodeRef::existing(self.ids[q]),
            };
            // Before the next kept sibling (the new ones after it go before it too, in order); last under a new parent.
            let before = if in_batch.contains_key(&q) || change.is_new(q) {
                core::NodeRef::default()
            } else {
                let siblings = &page.nodes[q].children;
                let at = siblings.partition_point(|&c| c <= p);
                siblings[at..].iter().find(|&&s| !change.is_new(s)).map_or(core::NodeRef::default(), |&s| core::NodeRef::existing(self.ids[s]))
            };
            let style = self.style_of(page, p);
            let shape = self.append_text(page.nodes[p].shape.as_deref().unwrap_or_default());
            let depth = self.append_depth(page, p).filter(|depth| depth.1 > 0);
            in_batch.insert(p, ops.len() as u32);
            batch.push(p);
            let math = page.nodes[p].math.as_deref().copied().unwrap_or_default();
            let multicol = page.nodes[p].multicol.as_deref().copied();
            let extras = Op::extras_of(&math) | core::Multicol::extras_of(multicol.as_ref());
            ops.push(Op { kind: core::OP_INSERT, fields: field::ALL, target: core::NodeRef::default(), parent, before, style, semantics: semantic::ALL, extras, math, multicol: multicol.unwrap_or_default(), shape_offset: 0, shape_length: 0, depth_offset: 0, depth_length: 0 }.shaped(shape).seen(depth));
        }
        self.flush_inserts(page, &mut ops, &mut batch)?;
        self.text.clear();
        self.hold_layout(false);
        self.high_water = self.high_water.max(change.old_count).max(self.ids.len());
        // The kept nodes whose content changed: sent again whole at the next layout.
        for &(p, _) in &change.records {
            if !change.is_new(p) {
                let pending = self.pending_for(p);
                pending.fields |= field::ALL;
                pending.semantics |= semantic::FOCUS | semantic::ROLE | semantic::POINTER;
            }
        }
        Ok(())
    }

    /// Whether the anchor records were made for this version of the view's subtrees, the window scrolled so.
    pub(crate) fn anchors_current(&self, version: u64, scroll: [f64; 2]) -> bool {
        self.anchors_for.is_some_and(|(at, scrolled)| at == version && scrolled.is_none_or(|by| by == scroll))
    }

    /// Gives the core the anchor records of `nodes` (each a page node with an anchor spec, and whether the core places
    /// it: its rules and fallbacks sent, else only its names), made for `version` of the view's subtrees; those it held
    /// for other nodes are taken away. `window`: those fixed in the window, in order, and how far it is scrolled. What changed is sent, and laid out by the next `layout`. Returns whether a
    /// record changed.
    pub(crate) fn sync_anchors(&mut self, page: &Page, nodes: &[(usize, bool)], window: (&[usize], [f64; 2]), version: u64) -> bool {
        self.anchors_for = Some((version, (!window.0.is_empty()).then_some(window.1)));
        let (mut records, used) = self.anchor_records_of(page, nodes, window);
        // The names no record uses forgotten once they are many (a script naming its anchors anew each frame): all
        // numbered again, every record made again with them (those whose bytes stay the same mean the same).
        if self.anchor_names.len() > 2 * used + 64 {
            self.anchor_names.clear();
            records = self.anchor_records_of(page, nodes, window).0;
        }
        let held = std::mem::take(&mut self.anchor_records);
        let mut changed = false;
        for id in held.keys().filter(|id| !records.contains_key(id)) {
            changed |= self.set_anchors(*id, &[]);
        }
        // (One the core refused, which a record made here never is, is not kept: sent again next time.)
        records.retain(|id, record| {
            if held.get(id).is_some_and(|old| old == record) {
                return true;
            }
            let taken = self.set_anchors(*id, record);
            changed |= taken;
            taken
        });
        self.anchor_records = records;
        self.layout_owed |= changed;
        changed
    }

    /// The records of `nodes` (`sync_anchors`) by their core identifiers, and how many names they use.
    fn anchor_records_of(&mut self, page: &Page, nodes: &[(usize, bool)], (fixed, scroll): (&[usize], [f64; 2])) -> (HashMap<NodeId, Vec<u8>>, usize) {
        let mut records = HashMap::with_capacity(nodes.len());
        let mut used = std::collections::HashSet::new();
        for &(n, places) in nodes {
            let (Some(spec), Some(&id)) = (page.nodes[n].anchor.as_deref(), self.ids.get(n)) else { continue };
            let mut record = self.anchor_record(spec, places, &mut used);
            if scroll != [0.0; 2] && fixed.binary_search(&n).is_ok() {
                record.push(7);
                scroll.iter().for_each(|by| record.extend(by.to_le_bytes()));
            }
            if !record.is_empty() && id != NodeId::default() {
                records.insert(id, record);
            }
        }
        (records, used.len())
    }

    /// The core's record of an anchor spec (`lf_ui_document_set_anchors`): its names and, when `places`, its default
    /// anchor, its rules (the first of each property, its numbers finite), its fallbacks and its tries, within the core's bounds.
    /// The numbers of the names it uses are noted in `used`.
    fn anchor_record(&mut self, spec: &lilyframe_compiler::anchor::AnchorSpec, places: bool, used: &mut std::collections::HashSet<u32>) -> Vec<u8> {
        let names = &mut self.anchor_names;
        let mut intern = |name: &str| {
            let next = names.len() as u32 + 1;
            let number = *names.entry(name.to_owned()).or_insert(next);
            used.insert(number);
            number
        };
        let mut bytes = Vec::new();
        let count = spec.names.len().min(core::MAX_ANCHOR_NAMES);
        if count > 0 {
            bytes.extend([1, count as u8]);
            for name in &spec.names[..count] {
                bytes.extend(intern(name).to_le_bytes());
            }
        }
        if spec.visibility != 0 {
            bytes.extend([9, spec.visibility & 15]);
        }
        if !places {
            return bytes;
        }
        if spec.order != 0 {
            bytes.extend([10, spec.order]);
        }
        if let Some(target) = spec.target.as_deref() {
            bytes.push(2);
            bytes.extend(intern(target).to_le_bytes());
        }
        // (The core's coordinate range, `LAYOUT_UNIT_MAX`.)
        let pixels = |v: f64| v.clamp(-33_554_431.0, 33_554_431.0).to_le_bytes();
        let mut numbers = HashMap::new();
        for formula in spec.formulas.iter().chain(spec.tries.iter().flat_map(|tried| &tried.formulas)) {
            for name in formula.names() {
                numbers.insert(name, intern(name));
            }
        }
        // The rules it takes, the first of each property, each without its tag; and a default anchor's number.
        let mut rules_of = |rules: &[lilyframe_compiler::anchor::AnchorRule], target: Option<&str>| {
            let (mut seen, mut out) = (0u8, Vec::new());
            for rule in rules {
                let valid = rule.property <= 7 && rule.along.is_finite() && rule.along.abs() <= 1000.0 && rule.offset.is_finite();
                if !valid || seen & (1 << rule.property) != 0 {
                    continue;
                }
                seen |= 1 << rule.property;
                let mut bytes = vec![rule.property];
                bytes.extend(rule.name.as_deref().map_or(0, &mut intern).to_le_bytes());
                bytes.extend(rule.along.to_le_bytes());
                bytes.extend(pixels(rule.offset));
                out.push(bytes);
            }
            (out, target.map_or(0, &mut intern))
        };
        // (Each without its tag.)
        let formula_of = |formula: &lilyframe_compiler::anchor::AnchorFormula, numbers: &HashMap<&str, u32>| {
            use lilyframe_compiler::anchor::AnchorTerm;
            let mut out = vec![formula.property, formula.terms.len() as u8];
            for term in &formula.terms {
                match term {
                    AnchorTerm::Length(px, percent) => {
                        out.push(0);
                        out.extend(pixels(*px));
                        out.extend(percent.clamp(-1e6, 1e6).to_le_bytes());
                    }
                    AnchorTerm::Anchor { size, name, along, fallback } => {
                        out.push(1 + u8::from(*size));
                        out.extend(name.as_ref().map_or(0, |name| numbers[name.as_str()]).to_le_bytes());
                        out.extend(along.clamp(-1000.0, 1000.0).to_le_bytes());
                        out.push(*fallback);
                    }
                    AnchorTerm::Add => out.push(3),
                    AnchorTerm::Subtract => out.push(4),
                    AnchorTerm::Multiply(by) => {
                        out.push(5);
                        out.extend(pixels(*by));
                    }
                    AnchorTerm::Min => out.push(6),
                    AnchorTerm::Max => out.push(7),
                }
            }
            out
        };
        for rule in rules_of(&spec.rules, None).0 {
            bytes.push(3);
            bytes.extend(rule);
        }
        for formula in &spec.formulas {
            bytes.push(8);
            bytes.extend(formula_of(formula, &numbers));
        }
        let zone = |zone: lilyframe_compiler::anchor::AnchorZone| [zone.tracks[0], zone.tracks[1], zone.autos, zone.ways];
        if let Some(own) = spec.zone {
            bytes.push(6);
            bytes.extend(zone(own));
        }
        let mut tries = spec.tries.iter();
        for &flips in spec.fallbacks.iter().take(core::MAX_ANCHOR_FALLBACKS) {
            let tried = if flips & lilyframe_compiler::anchor::TRY != 0 { tries.next() } else { None };
            let flips = flips & !lilyframe_compiler::anchor::TRY;
            let Some(tried) = tried else {
                if flips & !3 == 0 {
                    bytes.extend([4, flips]);
                }
                continue;
            };
            let (rules, target) = rules_of(&tried.rules, tried.target.as_deref());
            bytes.extend([5, flips & 3]);
            bytes.extend(target.to_le_bytes());
            bytes.extend(tried.alignment);
            bytes.push(tried.lengths.len() as u8);
            for (property, length) in &tried.lengths {
                bytes.extend([*property, length.is_some() as u8]);
                if let Some([px, percent]) = length {
                    bytes.extend(pixels(*px));
                    bytes.extend(percent.clamp(-1e6, 1e6).to_le_bytes());
                }
            }
            bytes.push(rules.len() as u8);
            bytes.extend(rules.concat());
            bytes.extend(zone(tried.zone.unwrap_or_default()));
            bytes.push(tried.formulas.len() as u8);
            tried.formulas.iter().for_each(|formula| bytes.extend(formula_of(formula, &numbers)));
        }
        bytes
    }

    /// Sends one node's anchor record; whether the core took it.
    fn set_anchors(&mut self, id: NodeId, record: &[u8]) -> bool {
        if record.len() > core::MAX_ANCHOR_RECORD {
            return false;
        }
        // SAFETY: the document is live; the record is `record.len()` readable bytes apart from it.
        let status = unsafe { core::lf_ui_document_set_anchors(self.doc, id, record.as_ptr(), record.len() as u32) };
        status == core::OK
    }

    /// Whether the core leaves the layout of the next batches to a later one (`rebase`'s, to the next `layout`).
    fn hold_layout(&mut self, held: bool) {
        // SAFETY: the document is live.
        let status = unsafe { core::lf_ui_document_hold_layout(self.doc, held as u32) };
        self.layout_owed |= held && status == core::OK;
    }

    /// One batch of a rebase applied (removals, then insertions): the inserted nodes' ids given to their places.
    fn flush_inserts(&mut self, page: &Page, ops: &mut Vec<Op>, batch: &mut Vec<usize>) -> Result<(), CoreError> {
        if ops.is_empty() {
            return Ok(());
        }
        let mut ids = vec![NodeId::default(); ops.len()];
        let started = std::time::Instant::now();
        let applied = self.apply_batch(ops, &mut ids);
        self.inserts_ms += started.elapsed().as_secs_f64() * 1000.0;
        applied.map_err(|e| {
            let detail = e.1.and_then(|i| ops.get(i as usize)).map(|op| format!(" (operation kind {})", op.kind)).unwrap_or_default();
            CoreError(format!("{}{detail} while compiling the scripts' changes in", e.0))
        })?;
        // The core writes the inserted nodes' ids in the order of the insert operations (the removals before them none).
        for (i, &p) in batch.iter().enumerate() {
            self.ids[p] = ids[i];
            self.nodes_by_id.insert(&ids[i], p);
        }
        let _ = page;
        ops.clear();
        batch.clear();
        self.text.clear();
        Ok(())
    }

    /// The style a pending patch sends for node `n`.
    fn pending_style(&mut self, page: &Page, n: usize, p: &Pending) -> Style {
        let mut style = if p.fields & (field::CONTENT | field::TEXT_RGBA | field::DISPLAY) != 0 || p.semantics != 0 {
            self.style_of(page, n)
        } else {
            (*page.nodes[n].style).clone()
        };
        style.bound_radii();
        if let Some(rgba) = p.rgba {
            style.set_rgba(rgba);
        }
        if n == page.root() {
            style.set_width(Length::Points(self.width));
            style.set_height(Length::Points(self.height));
        }
        style
    }

    fn apply_pending(&mut self, page: &Page) -> Result<(), CoreError> {
        self.text.clear();
        // Its first box to leave its plane: what the others are to depth was not told.
        if !self.deep && self.pending.iter().any(|(n, _)| page.nodes[*n].leaves_plane()) {
            self.look_deep(page);
        }
        let mut pending = std::mem::take(&mut self.pending);
        self.pending_index.clear();
        const COLOURS: u32 = field::RGBA | field::TEXT_RGBA | field::BORDER_RGBA;
        // What a batch may patch without changing the painting order: colours, corners, a text's content, or box lengths
        // and offsets (insets, width, height, margins, paddings — none of which creates or reorders stacking contexts;
        // `View::same_shape` still catches any command list shape change such as a box becoming empty or a line wrapping).
        const PAINT_ONLY: u32 =
            COLOURS | field::RADII | field::CONTENT | field::INSET | field::WIDTH | field::HEIGHT | field::MARGIN | field::PADDING;
        // A transformation that only changes its numbers (a spinner turning: the box stays transformed, at the same
        // position scheme and z-index) neither reorders the paint nor moves a box: the plan and the boxes read hold
        // (the C# host's a0c04e7e). Every frame of a page's running animations otherwise planned its whole paint again.
        let (mut reorders, mut moves) = (false, false);
        for (n, p) in &pending {
            let mut fields = p.fields;
            if fields & field::POSITION != 0 && self.same_paint_position(page, *n) {
                fields &= !field::POSITION;
            }
            reorders |= fields & !PAINT_ONLY != 0 || p.semantics != 0;
            moves |= fields & !COLOURS != 0 || p.semantics != 0;
        }
        // Colours only, on a list read and current: drawn from here with them (see refresh_paint), and kept from the core
        // until a batch that does more.
        let current = self.paint_revision != u64::MAX && (self.paint_revision == self.revision || self.recolour_current);
        // (What a rebase left to lay out goes with this batch, and moves boxes.)
        let owed = std::mem::take(&mut self.layout_owed);
        (reorders, moves) = (reorders || owed, moves || owed);
        if current && !moves {
            let mut given = Vec::with_capacity(pending.len());
            for (n, p) in &pending {
                let style = self.pending_style(page, *n, p);
                if !self.recolourable(page, *n, p, style.rgba()) {
                    given.clear();
                    break;
                }
                let fill = (p.fields & field::RGBA != 0).then(|| style.rgba());
                let text = (p.fields & field::TEXT_RGBA != 0).then(|| page.nodes[*n].text_style.rgba);
                given.push((self.ids[*n], fill, text));
            }
            if given.len() == pending.len() {
                for (node, fill, text) in given {
                    let was = self.recoloured.get(&node).copied().unwrap_or_default();
                    self.recoloured.insert(node, (fill.or(was.0), text.or(was.1)));
                }
                self.recolour_current = true;
                for (n, p) in pending {
                    match self.deferred.iter_mut().find(|d| d.0 == n) {
                        Some(d) => {
                            // A later background wins, the page's own (None) too.
                            if p.fields & field::RGBA != 0 {
                                d.1.rgba = p.rgba;
                            }
                            d.1.fields |= p.fields;
                        }
                        None => self.deferred.push((n, p)),
                    }
                }
                return Ok(());
            }
        }
        // Anything else: the colours held back go with it (the node's later values winning).
        for (n, d) in std::mem::take(&mut self.deferred) {
            match pending.iter_mut().find(|p| p.0 == n) {
                Some(p) => under_held(&mut p.1, d),
                None => pending.push((n, d)),
            }
        }
        let mut ops: Vec<Op> = Vec::with_capacity(pending.len().min(core::MAX_OPERATIONS));
        for (n, p) in pending {
            if self.batch_is_full(&ops) {
                // (Laid out once, with the last batch.)
                self.hold_layout(true);
                let sent = self.flush_patches(&mut ops, reorders, moves);
                self.hold_layout(false);
                sent?;
            }
            let style = self.pending_style(page, n, &p);
            // (And its float's shape, document ABI 52: in the batch's text, as the grid's strings.)
            let shape = if p.fields & field::DISPLAY != 0 { self.append_text(page.nodes[n].shape.as_deref().unwrap_or_default()) } else { (0, 0) };
            // What it is to depth goes with its position and transformation.
            let depth = if p.fields & field::POSITION != 0 { self.append_depth(page, n) } else { None };
            ops.push(Op {
                kind: core::OP_PATCH,
                fields: p.fields,
                target: core::NodeRef::existing(self.ids[n]),
                parent: core::NodeRef::default(),
                before: core::NodeRef::default(),
                style: style.masked(p.fields, p.semantics),
                semantics: p.semantics,
                // A display patch carries the box's columns (document ABI 44): its own, or none again.
                extras: if p.fields & field::DISPLAY != 0 { core::EXTRA_MULTICOL } else { 0 },
                math: core::Math::default(),
                multicol: if p.fields & field::DISPLAY != 0 { page.nodes[n].multicol.as_deref().copied().unwrap_or_default() } else { core::Multicol::default() },
                shape_offset: 0,
                shape_length: 0,
                depth_offset: 0,
                depth_length: 0,
            }.shaped(shape).seen(depth));
        }
        let sent = self.flush_patches(&mut ops, reorders, moves);
        // (Refused, what was sent before is left to the next `layout`.)
        self.layout_owed = sent.is_err() && (owed || self.layout_owed);
        sent
    }

    /// One batch of the changes applied.
    fn flush_patches(&mut self, ops: &mut Vec<Op>, reorders: bool, moves: bool) -> Result<(), CoreError> {
        self.apply_batch_moving(ops, &mut [], reorders, moves).map_err(|e| {
            let place = e.1.and_then(|i| ops.get(i as usize)).map(|op| self.nodes_by_id.get(&op.target.id).unwrap_or(usize::MAX));
            CoreError(format!("{}{}", e.0, place.map(|p| format!(" (node {p})")).unwrap_or_default()))
        })?;
        ops.clear();
        self.text.clear();
        Ok(())
    }

    /// The display list of the committed document (read again only when it changed).
    /// The document revision the display list was last read at.
    pub fn paint_revision(&self) -> u64 {
        self.paint_revision
    }

    /// Whether the display list as last read is the page's as it is now: nothing changed since, nor waits to be laid out.
    pub(crate) fn paint_is_current(&self) -> bool {
        !self.scrolled_since_read
            && !self.layout_owed
            && self.pending.is_empty()
            && (self.paint_revision == self.revision || self.recolour_current)
            && self.core_revision() == self.revision
    }

    pub fn refresh_paint(&mut self) -> Result<(), CoreError> {
        // A box scrolled since (`scroll`): the list is read again, the document's revision having stayed.
        let scrolled = std::mem::take(&mut self.scrolled_since_read);
        if !scrolled && self.paint_revision == self.revision {
            return Ok(());
        }
        if !scrolled && self.paint_refused == self.revision {
            return Err(CoreError("reading the display list: refused by the core at this revision".to_string()));
        }
        // Only colours changed since the list was read (a hover's), and nothing else in the core: the list stands, drawn
        // with them. Reading a big page's list again walked its whole document in the core, all of it back in memory.
        if !scrolled && self.recolour_current && self.core_revision() == self.revision {
            return Ok(());
        }
        // Read again for a scroll alone, the colours given since and held from the core still stand over it.
        if !(scrolled && self.recolour_current && self.core_revision() == self.revision) {
            self.recolour_current = false;
            self.recoloured.clear();
        }
        self.filled = None;
        let _zoomed = self.zoomed();
        let mut info = core::PaintInfo::default();
        let read = |doc: &mut Document, info: &mut core::PaintInfo| unsafe {
            // SAFETY: the buffers are live and sized as passed.
            core::lf_ui_document_read_paint(
                doc.doc,
                if doc.paint.is_empty() { ptr::null_mut() } else { doc.paint.as_mut_ptr() },
                doc.paint.len() as u32,
                if doc.glyphs.is_empty() { ptr::null_mut() } else { doc.glyphs.as_mut_ptr() },
                doc.glyphs.len() as u32,
                info,
            )
        };
        // The room the last reads made (truncated after each read, the capacity stays).
        let (commands, glyphs) = (self.paint.capacity(), self.glyphs.capacity());
        self.paint.resize(commands, core::PaintCommand::default());
        self.glyphs.resize(glyphs, core::PaintGlyph::default());
        let mut status = read(self, &mut info);
        if status == core::BUFFER_TOO_SMALL {
            // A count past what any page draws (the C# UiDisplayList's bounds) is refused, never allocated.
            if info.command_count > MAX_PAINT_COMMANDS || info.glyph_count > MAX_PAINT_GLYPHS {
                self.forget_paint();
                return Err(CoreError(format!("reading the display list: {} commands and {} glyphs asked", info.command_count, info.glyph_count)));
            }
            // A quarter more than asked: a page laid out again at another width rarely needs a second read.
            let more = |n: u32, max: u32| (n as usize + n as usize / 4 + 16).min(max as usize);
            grow(&mut self.paint, more(info.command_count, MAX_PAINT_COMMANDS), "paint commands")?;
            grow(&mut self.glyphs, more(info.glyph_count, MAX_PAINT_GLYPHS), "glyphs")?;
            status = read(self, &mut info);
        }
        if status != core::OK {
            self.forget_paint();
            return Err(CoreError(format!("reading the display list: status {status}")));
        }
        self.paint.truncate(info.command_count as usize);
        self.glyphs.truncate(info.glyph_count as usize);
        // (The room a far larger list left given back: each read fills the buffers to their capacity.)
        give_back_room(&mut self.paint);
        give_back_room(&mut self.glyphs);
        self.paint_revision = self.revision;
        self.paint_reads += 1;
        Ok(())
    }

    /// A list the core refused, or one past what a page draws: nothing of it is kept, neither the commands it wrote
    /// nor the list before it (the audit of the command budget, finding 4: the buffers held a mix of both, which the
    /// colours-only path of `refresh_paint` could draw), and it is not read again at this revision.
    fn forget_paint(&mut self) {
        self.paint.clear();
        self.glyphs.clear();
        self.paint_revision = u64::MAX;
        self.recolour_current = false;
        self.recoloured.clear();
        self.paint_refused = self.revision;
    }

    /// How many times the display list was read: what the view's plan and the text's lines were made from (the list
    /// read again at the same revision after a box scrolled).
    pub fn paint_read(&self) -> u64 {
        self.paint_reads
    }

    /// The band of the page the core paints, top and bottom in the page's space; None: all of it.
    pub fn paint_window(&self) -> Option<(f64, f64)> {
        self.paint_window
    }

    /// The device pixels a CSS pixel covers: where the core paints, and hits, the boxes that settle on a whole one
    /// (`Style::settles`). Another one has the list read again.
    pub fn set_paint_scale(&mut self, scale: f64) {
        if self.paint_scale == scale {
            return;
        }
        // SAFETY: the document handle is live for the document's life.
        if unsafe { core::lf_ui_document_set_paint_scale(self.doc, scale) } == core::OK {
            self.paint_scale = scale;
            self.scrolled_since_read = true;
        }
    }

    pub fn paint_scale(&self) -> f64 {
        self.paint_scale
    }

    /// Has the core paint only the in-flow boxes with content in the band from `top` to `bottom` of the page (a long
    /// page's window and a margin), or all of it (None): the list is read again at the next `refresh_paint`.
    pub fn set_paint_window(&mut self, window: Option<(f64, f64)>) {
        if self.paint_window == window {
            return;
        }
        let (enabled, top, bottom) = window.map_or((0, 0.0, 0.0), |(t, b)| (1, t, b));
        // SAFETY: the document handle is live for the document's life.
        let status = unsafe { core::lf_ui_document_set_paint_window(self.doc, enabled, top, bottom) };
        if status == core::OK {
            self.paint_window = window;
            self.scrolled_since_read = true;
        }
    }

    /// Scrolls a scroll container of the page (document ABI 18) to (`x`, `y`), clamped to how far it scrolls: hit-testing
    /// in the core and the display list then see its content moved (the scene and `box_of` keep the boxes where they are
    /// laid out). Its state after; None for a node with no box. The C# `LilyDocument.Scroll`.
    pub fn scroll(&mut self, n: usize, x: f64, y: f64) -> Option<core::Scroll> {
        let id = *self.ids.get(n)?;
        let entry = core::Scroll { node: id, x, y, ..core::Scroll::default() };
        let mut state = core::Scroll::default();
        let mut out = core::PointerResult::default();
        // SAFETY: one entry and room for one state, as passed.
        let status = unsafe { core::lf_ui_document_set_scroll(self.doc, &entry, 1, &mut state, 1, &mut out) };
        if status != core::OK || state.node == core::NodeId::default() {
            return None;
        }
        // The commands' places changed, not their order: the list is read again (the plan holds while its shape does).
        self.scrolled_since_read = true;
        if !self.scrolled.contains(&n) {
            self.scrolled.push(n);
        }
        self.set_offset(id, state.x, state.y);
        // (The core lays out again what is anchored in it, and nothing when nothing is.)
        self.layout_owed |= !self.anchor_records.is_empty();
        Some(state)
    }

    /// `scroll` for many boxes at once, where each was put (None: a node with no box). It is said of none that it moved
    /// (`take_scrolled`): they are put back where they were.
    pub(crate) fn scroll_back(&mut self, boxes: &[(usize, f64, f64)]) -> Vec<Option<(f64, f64)>> {
        /// What the core takes in one call.
        const MOST: usize = 10_000;
        let mut put = Vec::with_capacity(boxes.len());
        for boxes in boxes.chunks(MOST) {
            let entry = |&(n, x, y): &(usize, f64, f64)| core::Scroll { node: self.ids.get(n).copied().unwrap_or_default(), x, y, ..Default::default() };
            let entries: Vec<core::Scroll> = boxes.iter().map(entry).collect();
            let mut states = vec![core::Scroll::default(); entries.len()];
            let mut out = core::PointerResult::default();
            let count = entries.len() as u32;
            // SAFETY: as many entries as said, and room for a state each.
            let status = unsafe { core::lf_ui_document_set_scroll(self.doc, entries.as_ptr(), count, states.as_mut_ptr(), count, &mut out) };
            let has_box = |state: &core::Scroll| status == core::OK && state.node != core::NodeId::default();
            put.extend(states.iter().map(|state| has_box(state).then_some((state.x, state.y))));
        }
        if put.iter().all(Option::is_none) {
            return put;
        }
        self.scrolled_since_read = true;
        self.layout_owed |= !self.anchor_records.is_empty();
        let moved = |(&(n, ..), put): (&(usize, f64, f64), &Option<(f64, f64)>)| Some((self.ids[n], (*put)?));
        let mut moved: std::collections::HashMap<NodeId, (f64, f64)> = boxes.iter().zip(&put).filter_map(moved).collect();
        for (id, x, y) in &mut self.offsets {
            if let Some(to) = moved.remove(id) {
                (*x, *y) = to;
            }
        }
        // (In the order asked for, those that had none.)
        let new = boxes.iter().filter_map(|&(n, ..)| moved.remove_entry(self.ids.get(n)?)).map(|(id, (x, y))| (id, x, y));
        self.offsets.extend(new);
        self.offsets.retain(|&(_, x, y)| x != 0.0 || y != 0.0);
        self.offsets_serial += 1;
        self.offsets_when = Some(std::time::Instant::now());
        put
    }

    /// A scroll container's offset as the core has it now (none at the origin).
    fn set_offset(&mut self, id: NodeId, x: f64, y: f64) {
        let at = self.offsets.iter().position(|o| o.0 == id);
        let was = at.map(|i| (self.offsets[i].1, self.offsets[i].2));
        let now = (x != 0.0 || y != 0.0).then_some((x, y));
        if was == now {
            return;
        }
        match (at, now) {
            (Some(i), Some((x, y))) => self.offsets[i] = (id, x, y),
            (Some(i), None) => {
                self.offsets.swap_remove(i);
            }
            (None, Some((x, y))) => self.offsets.push((id, x, y)),
            (None, None) => {}
        }
        self.offsets_serial += 1;
        self.offsets_when = Some(std::time::Instant::now());
    }

    /// The offsets read again from the core after a batch.
    fn read_offsets(&mut self) {
        for (id, x, y) in std::mem::take(&mut self.offsets) {
            let mut state = core::Scroll::default();
            let mut out = core::PointerResult::default();
            // SAFETY: one node and room for one state, as passed.
            let status = unsafe { core::lf_ui_document_scroll_states(self.doc, &id, 1, &mut state, 1, &mut out) };
            let now = if status == core::OK && state.node != core::NodeId::default() { (state.x, state.y) } else { (0.0, 0.0) };
            if now != (0.0, 0.0) {
                self.offsets.push((id, now.0, now.1));
            }
            if now != (x, y) {
                self.offsets_serial += 1;
                self.offsets_when = Some(std::time::Instant::now());
            }
        }
    }

    /// The page's scroll containers away from their origin, and how far (document ABI 18): the core draws and hit-tests
    /// what is in each moved up and left by it; the scene keeps every box where it is laid out.
    pub fn scroll_offsets(&self) -> impl Iterator<Item = (usize, f64, f64)> + '_ {
        self.offsets.iter().filter_map(|&(id, x, y)| self.node_of(id).map(|n| (n, x, y)))
    }

    /// Counts the changes of the scroll containers' offsets (`scroll_offsets`): a box scrolled, or clamped by a batch.
    pub fn scroll_serial(&self) -> u64 {
        self.offsets_serial
    }

    /// Counts the readings of the scene (`refresh_scene`): the document's revision at the last one.
    pub fn scene_serial(&self) -> u64 {
        self.scene_revision
    }

    /// When a scroll container's offset last changed.
    pub fn scrolled_when(&self) -> Option<std::time::Instant> {
        self.offsets_when
    }

    /// The scroll containers moved since the last call (each once), for the page's scripts.
    pub fn take_scrolled(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.scrolled)
    }

    /// A scroll container's state: where it is scrolled and how far it scrolls (zeros for a box that does not); None for a
    /// node with no box. The C# `LilyDocument.ScrollStateOf`.
    pub fn scroll_state(&self, n: usize) -> Option<core::Scroll> {
        let id = *self.ids.get(n)?;
        let mut state = core::Scroll::default();
        let mut out = core::PointerResult::default();
        // SAFETY: one node and room for one state, as passed.
        let status = unsafe { core::lf_ui_document_scroll_states(self.doc, &id, 1, &mut state, 1, &mut out) };
        (status == core::OK && state.node != core::NodeId::default()).then_some(state)
    }

    /// The committed scene, in painter order: every node's border box.
    pub fn refresh_scene(&mut self) -> Result<(), CoreError> {
        // The boxes: read again only when a batch may have moved them (not after a recolour).
        if self.scene_revision == self.revision || self.scene_geometry == self.geometry_revision {
            return Ok(());
        }
        let mut info = core::SceneInfo::default();
        let mut status = unsafe {
            // SAFETY: as above.
            core::lf_ui_document_read_scene(self.doc, self.scene.as_mut_ptr(), self.scene.len() as u32, &mut info)
        };
        if status == core::BUFFER_TOO_SMALL {
            // (Room for the boxes and a sixteenth more: a page that grows a little is not copied again.)
            let count = info.item_count as usize;
            self.scene.clear();
            self.scene.reserve_exact(count + count / 16);
            self.scene.resize(count, core::SceneItem::default());
            status =
                unsafe { core::lf_ui_document_read_scene(self.doc, self.scene.as_mut_ptr(), self.scene.len() as u32, &mut info) };
        }
        if status != core::OK {
            return Err(CoreError(format!("reading the scene: status {status}")));
        }
        self.scene.truncate(info.item_count as usize);
        give_back_room(&mut self.scene);
        self.scene_index.number(&self.scene, |item| item.id);
        self.scene_revision = self.revision;
        self.scene_geometry = self.geometry_revision;
        Ok(())
    }

    /// A node's border box as last laid out (refresh the scene first).
    /// A node's boxes as the CSSOM View reads them (document ABI 26), and its offset parent: None when it has no box
    /// (display none on it or an ancestor, display contents, not laid out yet).
    pub fn read_box(&self, n: usize) -> Option<(core::LayoutBox, Option<usize>)> {
        let id = *self.ids.get(n)?;
        let mut boxes = [core::LayoutBox::default()];
        let mut result = core::PointerResult::default();
        // SAFETY: one live identifier, one box to fill.
        let status = unsafe { core::lf_ui_document_read_boxes(self.doc, &id, 1, boxes.as_mut_ptr(), 1, &mut result) };
        let b = boxes[0];
        if status != core::OK || b.flags & core::BOX_LAID_OUT == 0 {
            return None;
        }
        let parent = if b.offset_parent.is_none() { None } else { self.node_of(b.offset_parent) };
        Some((b, parent))
    }

    /// Asks the core the tracks of a node, a grid or a flex box (`told_tracks`), or no more: it lays it out again for them.
    pub fn tell_tracks(&mut self, n: usize, asked: bool) {
        let Some(&id) = self.ids.get(n) else { return };
        // SAFETY: this is our own live handle, held exclusively, outside apply or measure.
        let core = unsafe { &mut *self.doc.cast::<lilyframe_ui::UiDocumentHandle>() };
        self.layout_owed |= core.tell_tracks((id.document, id.slot, id.generation), asked);
    }

    /// The tracks of a node asked for them, as it was last laid out.
    pub fn told_tracks(&mut self, n: usize) -> Option<lilyframe_ui::flex::Told> {
        let id = *self.ids.get(n)?;
        // SAFETY: as in `tell_tracks`.
        unsafe { &mut *self.doc.cast::<lilyframe_ui::UiDocumentHandle>() }.told_tracks((id.document, id.slot, id.generation))
    }

    /// The containing block an inline box is for the absolute boxes in it, from its first line's start to its last one's
    /// end, where `read_box` has its box: x, y, width and height. None for a node that is no such block.
    pub fn read_inline_containing_block(&self, n: usize) -> Option<(f64, f64, f64, f64)> {
        let id = *self.ids.get(n)?;
        let mut block = [0.0f64; 4];
        // SAFETY: a live document, and four values to fill.
        let status = unsafe { core::lf_ui_document_inline_containing_block(self.doc, id, block.as_mut_ptr()) };
        (status == core::OK).then(|| block.into())
    }

    /// What a sticky box may move by up and down as the window scrolls, in the document's coordinates at a scroll of 0:
    /// where the flow puts its top, how far its margin box is from its containing block's top and bottom, and its `top`
    /// and `bottom` in pixels. None for a node that is no sticky box or has no box.
    pub fn read_sticky_room(&self, n: usize) -> Option<(f64, [f64; 2], [Option<f64>; 2])> {
        let id = *self.ids.get(n)?;
        let mut room = [0.0f64; 10];
        // SAFETY: a live document, and ten values to fill.
        let status = unsafe { core::lf_ui_document_sticky_room(self.doc, id, room.as_mut_ptr()) };
        let inset = |at: usize| (!room[at].is_nan()).then_some(room[at]);
        (status == core::OK).then(|| (room[1], [room[3], room[5]], [inset(7), inset(9)]))
    }

    /// Where nodes' boxes are: `read_box`'s records with the flags, the border and drawn boxes, the border widths and
    /// the client size alone, which cost no walk of a node's children. One for each node, given to `each` in order: None
    /// for a node without a box.
    pub fn read_places(&mut self, nodes: impl IntoIterator<Item = Option<usize>>, mut each: impl FnMut(Option<&core::LayoutBox>)) {
        // (The core remembers the way up from what it was asked for one call: a thousand share most of theirs.)
        const AT_ONCE: usize = 1024;
        // (A node it does not know: an identifier that names none, answered as one without a box.)
        let mut ids = nodes.into_iter().map(|n| n.and_then(|n| self.ids.get(n).copied()).unwrap_or_default());
        let mut asked: Vec<NodeId> = Vec::new();
        let mut boxes: Vec<core::LayoutBox> = Vec::new();
        loop {
            asked.clear();
            asked.extend(ids.by_ref().take(AT_ONCE));
            if asked.is_empty() {
                return;
            }
            let count = asked.len();
            boxes.resize(boxes.len().max(count), core::LayoutBox::default());
            let mut result = core::PointerResult::default();
            // SAFETY: `count` identifiers and at least as many boxes to fill.
            let status = unsafe {
                core::lf_ui_document_read_places(self.doc, asked.as_ptr(), count as u32, boxes.as_mut_ptr(), count as u32, &mut result)
            };
            for b in &boxes[..count] {
                each((status == core::OK && b.flags & core::BOX_LAID_OUT != 0).then_some(b));
            }
        }
    }

    /// The top and the bottom, in the page's space, of all that the core draws of a node and of what is in it, however many boxes
    /// that is; None, never what they were, when a change waits or came since the display list was read (colours aside, which
    /// move nothing), and where a box's place does not say it (`UiDocument::reach_of`). What this host draws past a box is not
    /// counted: its shadows, its filters.
    pub fn reach_of(&mut self, n: usize) -> Option<(f64, f64)> {
        if !self.pending.is_empty() {
            return None;
        }
        let id = *self.ids.get(n)?;
        // SAFETY: this is our own live handle, held exclusively, outside apply or measure.
        unsafe { &mut *self.doc.cast::<lilyframe_ui::UiDocumentHandle>() }.reach_of((id.document, id.slot, id.generation))
    }

    pub fn box_of(&self, n: usize) -> Option<core::SceneItem> {
        let id = self.ids.get(n)?;
        self.scene_index.get(id).map(|i| self.scene[i])
    }

    /// A node's place in the committed scene, which is in tree order (refresh the scene first).
    pub fn scene_position(&self, n: usize) -> Option<usize> {
        let id = self.ids.get(n)?;
        self.scene_index.get(id)
    }

    /// The glyphs of a TEXT command.
    pub fn glyphs_of(&self, c: &core::PaintCommand) -> &[core::PaintGlyph] {
        let start = c.first_glyph as usize;
        let end = (start + c.glyph_count as usize).min(self.glyphs.len());
        &self.glyphs[start.min(end)..end]
    }

    fn keys(&mut self, input: core::KeyInput) {
        let mut events = vec![core::KeyEvent::default(); 8];
        let mut paths = vec![NodeId::default(); 64];
        let mut result = core::PointerResult::default();
        let mut status = unsafe {
            // SAFETY: as above.
            core::lf_ui_document_key_events(
                self.doc,
                &input,
                1,
                events.as_mut_ptr(),
                events.len() as u32,
                paths.as_mut_ptr(),
                paths.len() as u32,
                &mut result,
            )
        };
        if status == core::BUFFER_TOO_SMALL {
            events.resize((result.count as usize).max(16), core::KeyEvent::default());
            paths.resize((result.path_count as usize).max(128), NodeId::default());
            status = unsafe {
                core::lf_ui_document_key_events(
                    self.doc,
                    &input,
                    1,
                    events.as_mut_ptr(),
                    events.len() as u32,
                    paths.as_mut_ptr(),
                    paths.len() as u32,
                    &mut result,
                )
            };
        }
        let _ = status;
    }

    /// The page's node at a point of the document (its coordinates: the view's scroll added), as the core hit-tests:
    /// every box, painted or not (a page's transparent containers, VS Code's editor), `pointer-events: none` let
    /// through; None where nothing is or the core cannot say.
    pub fn hit_test(&self, x: f64, y: f64) -> Option<usize> {
        let point = core::Point { x, y };
        let mut hit = NodeId::default();
        let mut result = core::PointerResult::default();
        // SAFETY: one point in, room for one hit, the out pointers valid.
        let status = unsafe { core::lf_ui_document_hit_test(self.doc, &point, 1, &mut hit, 1, &mut result) };
        if status != core::OK {
            return None;
        }
        self.node_of(hit)
    }

    /// A node's boxes where they are drawn (`getClientRects`): one for each line an inline box or a text is on, else its box;
    /// none for a node without one.
    pub fn client_rects(&self, n: usize) -> Vec<[f64; 4]> {
        let Some(&id) = self.ids.get(n) else { return Vec::new() };
        let mut rects = vec![[0.0f64; 4]; 4];
        // (Again when there are more than there was room for.)
        for _ in 0..2 {
            let mut count = 0;
            // SAFETY: a live document, `rects.len()` boxes of four values to fill, and their count.
            let status = unsafe {
                core::lf_ui_document_read_client_rects(self.doc, id, rects.as_mut_ptr().cast(), rects.len() as u32, &mut count)
            };
            if status == core::OK {
                rects.truncate(count as usize);
                return rects;
            }
            if status != core::BUFFER_TOO_SMALL {
                break;
            }
            rects.resize(count as usize, [0.0; 4]);
        }
        Vec::new()
    }

    /// The fragments of a transformed box the columns broke, each drawn through its transformation about that one: x, y, width
    /// and height. None for a box drawn at once.
    pub fn parts(&self, n: usize) -> Vec<[f64; 4]> {
        let Some(&id) = self.ids.get(n) else { return Vec::new() };
        let mut count = 0;
        // SAFETY: a live document, and the count to fill: 0 for almost every box.
        let status = unsafe { core::lf_ui_document_read_parts(self.doc, id, std::ptr::null_mut(), 0, &mut count) };
        if status != core::BUFFER_TOO_SMALL {
            return Vec::new();
        }
        let mut parts = vec![[0.0f64; 4]; count as usize];
        // SAFETY: a live document, `parts.len()` parts of four values to fill, and their count.
        let status = unsafe { core::lf_ui_document_read_parts(self.doc, id, parts.as_mut_ptr().cast(), count, &mut count) };
        if status == core::OK { parts } else { Vec::new() }
    }

    /// Whether a node whose rectangle in the scene holds a point is there: an inline box or a text on one of its lines (the
    /// rectangle of a wrapped link holds the text beside it too), a box broken by the columns in one of its fragments.
    pub fn is_at(&self, id: NodeId, x: f64, y: f64) -> bool {
        #[cfg(test)]
        BOXES_ASKED.with(|asked| asked.set(asked.get() + 1));
        let mut there = 1;
        // SAFETY: a live document, and one value to fill.
        let status = unsafe { core::lf_ui_document_is_at(self.doc, id, x, y, &mut there) };
        status != core::OK || there != 0
    }

    /// The cursor at a point of the document (its coordinates: the view's scroll added), as the core resolves it:
    /// the box's `cursor`, `auto` worked out as a browser does (the I-beam over text and over what a page says is
    /// text, the hand over what is clickable), from every box, painted or not. None where nothing is hit or the core
    /// cannot say. The keyword is LilyFrame's numbering (0 auto, 5 pointer, 10 text... 35 zoom-out).
    pub fn cursor_at(&self, x: f64, y: f64) -> Option<u32> {
        let point = core::Point { x, y };
        let mut cursor = core::CursorAt::default();
        let mut result = core::PointerResult::default();
        // SAFETY: one point in, room for one cursor, the out pointers valid.
        let status = unsafe { core::lf_ui_document_cursor_at(self.doc, &point, 1, &mut cursor, 1, &mut result) };
        if status != core::OK || cursor.node == core::NodeId::default() {
            return None;
        }
        Some(cursor.cursor)
    }

    /// The node the core has focused, and whether its focus is visible.
    pub fn focused(&self) -> (Option<usize>, bool) {
        let (mut id, mut visible) = (NodeId::default(), 0u32);
        // SAFETY: the out pointers are valid.
        unsafe { core::lf_ui_document_focused(self.doc, &mut id, &mut visible) };
        (self.node_of(id), visible != 0)
    }

    /// Moves the focus to the next (or previous) node in tab order, visibly.
    pub fn move_focus(&mut self, backwards: bool) -> Option<usize> {
        self.keys(core::KeyInput {
            kind: if backwards { core::KEY_FOCUS_PREVIOUS } else { core::KEY_FOCUS_NEXT },
            ..Default::default()
        });
        self.focused().0
    }

    /// Whether this document has laid node `n` out: a page compiled again (`View::replace_page`) has a new document,
    /// which has no boxes before its first layout.
    pub fn has_laid_out(&self, n: usize) -> bool {
        n < self.ids.len()
    }

    /// Focuses a node (not visibly unless asked), or nothing. A node this document has not laid out yet is left as it
    /// is (`View::focus_for_script` focuses it after the layout).
    pub fn focus(&mut self, page: &Page, n: Option<usize>, visible: bool) {
        match n.filter(|&n| page.nodes.get(n).is_some_and(|node| node.is_focusable())) {
            Some(n) => self.focus_node(n, visible),
            None => self.keys(core::KeyInput { kind: core::KEY_BLUR, ..Default::default() }),
        }
    }

    /// The focus given to a node the page's DOM chose (a list, a check box: not among those a press focuses here).
    pub fn focus_node(&mut self, n: usize, visible: bool) {
        let Some(&node) = self.ids.get(n) else { return };
        let flags = if visible { core::KEY_INPUT_FOCUS_VISIBLE } else { 0 };
        self.keys(core::KeyInput { kind: core::KEY_FOCUS_NODE, flags, node, ..Default::default() })
    }

    /// One line of a text leaf's font, as the core lays it out.
    pub fn line_metrics(&mut self, t: &TextStyle) -> (f64, f64) {
        let _zoomed = self.zoomed();
        match self.fonts.metrics(&t.face) {
            Some(f) => {
                let (a, d, _) = f.line_metrics(t.font_size);
                (a, d)
            }
            None => (t.font_size * 0.8, t.font_size * 0.2),
        }
    }

    /// How far a character advances in a text leaf, as the core measures it: its face at its size, its letter spacing
    /// (after every character, spaces included) and, after a space or a no-break space, its word spacing (document ABI
    /// 38).
    pub fn advance(&mut self, t: &TextStyle, word_spacing: f64, c: char) -> f64 {
        let own = if t.font_size > 0.0 { self.glyph_width(&t.face, t.font_size, c as u32) } else { 0.0 };
        own + t.letter_spacing + if c == ' ' || c == '\u{A0}' { word_spacing } else { 0.0 }
    }

    /// How wide a glyph of the core's text (`core_text`) is in a face at a size.
    pub(crate) fn glyph_width(&mut self, face: &str, size: f64, code: u32) -> f64 {
        let _zoomed = self.zoomed();
        let size = platform_size(size, lilyframe_truetype::screen_scale());
        let stands = self.fonts.face_file(face).and_then(|file| crate::clusters::advance(file, code, size));
        stands.or_else(|| self.fonts.metrics(face).and_then(|f| f.advance(code, size).or_else(|| f.box_advance(code, size)))).unwrap_or(0.0)
    }

    /// Whether a character of the core's text (`core_text`) only goes on with the one before it, in a text's face.
    pub(crate) fn continues(&self, t: &TextStyle, c: char) -> bool {
        self.fonts.face_file(&t.face).is_some_and(|file| crate::clusters::continues(file, c))
    }

    /// The height of one line, measured by the core.
    pub fn line_height(&mut self, t: &TextStyle) -> f64 {
        let Some(entry) = self.by_size.get(&Self::key_of(t)) else { return t.font_size * 1.15 };
        let _zoomed = self.zoomed();
        let request = core::MeasureRequest::default();
        let mut size = core::Size::default();
        let style = text_style_raw(t);
        // SAFETY: the font is live; the text is static.
        unsafe { core::lf_ui_text_measure(entry.font, b"Ag".as_ptr(), 2, &style, &request, &mut size) };
        size.height
    }
}

/// The size Chromium makes a font at for a CSS size, as the C# host's BrowserFontSource.PlatformSize: its font cache
/// keys sizes in hundredths of a pixel, computed in single precision and truncated (FontCacheKey,
/// kFontSizePrecisionMultiplier), and the font it lays out and draws with is that one. An h3's 18.72px is a font of
/// 18.71 (18.72f * 100f is 1871.9999), 13.333px one of 13.33; 13.28px stays 13.28. The hundredths are of the screen's
/// pixels, `screen` of them a CSS pixel (`Document::screen`): on a Retina screen or at a zoom of 200 %, 13.333px is a font
/// of 26.66 of them, 13.33, and 10.358px one of 20.71, 10.355.
pub fn platform_size(size: f64, screen: f64) -> f64 {
    if screen == 1.0 {
        return f64::from((size as f32 * 100.0).floor() / 100.0);
    }
    f64::from((size as f32 * screen as f32 * 100.0).floor() / 100.0) / screen
}

#[test]
fn a_font_s_size_is_cut_in_hundredths_of_the_screen_s_pixels() {
    let at = |size: f64, screen: f64| (platform_size(size, screen) * 1e4).round() / 1e4;
    assert_eq!([18.72, 13.333, 13.28, 10.358, 16.0].map(|size| at(size, 1.0)), [18.71, 13.33, 13.28, 10.35, 16.0]);
    // Chromium 152 at a device scale of 2: the font of each size, from the width of 880 letters of Arial set in it.
    let asked = [18.72, 18.715, 18.71, 13.333, 13.33, 13.28, 10.358, 10.355, 10.35, 16.0, 14.4, 17.6];
    let fonts = [18.715, 18.715, 18.705, 13.33, 13.33, 13.28, 10.355, 10.355, 10.35, 16.0, 14.4, 17.6];
    assert_eq!(asked.map(|size| at(size, 2.0)), fonts);
}

#[test]
fn kerning_subset_requires_a_complete_measurement_for_the_same_face() {
    let mut set = KerningSet {
        file: "a".into(),
        table: 7,
        characters: vec![65, 86, 89],
        units: vec![(65, 86, -15.0), (65, 89, -12.0), (86, 65, -3.0), (89, 65, -5.0)].into_boxed_slice(),
        measured: true,
    };
    assert_eq!(set.subset(("a", 7), &[65, 86]), Some(vec![(65, 86, -15.0), (86, 65, -3.0)]));
    assert_eq!(set.subset(("a", 7), &[86, 89]), Some(vec![]));
    assert_eq!(set.subset(("a", 7), &[65, 87]), None);
    assert_eq!(set.subset(("b", 7), &[65, 86]), None);
    assert_eq!(set.subset(("a", 8), &[65, 86]), None);
    set.measured = false;
    assert_eq!(set.subset(("a", 7), &[65, 86]), None);
    set.measured = true;
    set.units = Box::default();
    assert_eq!(set.subset(("a", 7), &[65, 86]), None);
}

/// San Francisco kerns « aT » by -150 units at 17 px and under, by -260 at 28 px and over: an optical size's document kept the
/// pairs of the first one measured.
#[test]
#[cfg(target_os = "macos")]
fn an_optical_size_kerns_by_its_own_table() {
    use lilyframe_compiler::{site, var_instance};
    let Some(face) = site::platform_faces().iter().find(|(_, file)| file.ends_with("/SFNS.ttf")).map(|(face, _)| face.clone()) else { return };
    let mut faces = HashMap::new();
    let mut named = Vec::new();
    for size in [16.0, 20.0, 32.0] {
        let name = var_instance::optical_face(&face, size, true, "").unwrap_or_else(|| face.clone());
        faces.insert(name.clone(), site::face_file(&name).unwrap());
        named.push(name);
    }
    let mut files = FontFiles::new(String::new(), faces);
    let units: Vec<f64> = named
        .iter()
        .map(|name| {
            let font = files.metrics(name).unwrap();
            let pairs = files.kerning_units(name, &font, vec!['T' as u32, 'a' as u32], None);
            pairs.iter().find(|(l, r, _)| (*l, *r) == ('a' as u32, 'T' as u32)).unwrap().2
        })
        .collect();
    assert_eq!(units, [-150.0, -176.0, -260.0]);
}

#[test]
fn kerning_of_smaller_runs_matches_fresh_measurement() {
    let paths = ["C:/Windows/Fonts/arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"];
    let Some(font) = paths.into_iter().find_map(|path| TrueType::load(path).filter(TrueType::kerns)) else { return };
    let mut files = FontFiles::new(String::new(), HashMap::new());
    let chars: Vec<u32> = (32..=126).chain([0xe9, 0x2026]).collect();
    let _ = files.kerning_units("", &font, chars, None);
    let smaller: Vec<u32> = "ATVYo…".chars().map(u32::from).collect();
    let units = files.kerning_units("", &font, smaller.clone(), None);
    for size in [11.0, 14.72, 22.0] {
        let expected = font.kerning_pairs(&smaller, size);
        let actual = FontFiles::scale_pairs(&units, &font, size);
        assert_eq!(actual.len(), expected.len());
        for (p, (left, right, adjustment)) in actual.iter().zip(expected) {
            assert_eq!((p.left, p.right, p.adjustment.to_bits()), (left, right, adjustment.to_bits()));
        }
    }
}

#[test]
fn kerning_is_reused_at_every_zoom_size_for_the_same_face_and_characters() {
    let paths = ["C:/Windows/Fonts/arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"];
    let Some(font) = paths.into_iter().find_map(|path| TrueType::load(path).filter(TrueType::kerns)) else { return };
    let mut files = FontFiles::new(String::new(), HashMap::new());
    for text in ["ATVYo", "ATVYoé"] {
        let characters: Vec<_> = text.chars().map(u32::from).collect();
        for size in [14.0, 18.71, 6.0, 80.0, 14.0] {
            let expected = font.kerning_pairs(&characters, size);
            let units = files.kerning_units("", &font, characters.clone(), None);
            let actual = FontFiles::scale_pairs(&units, &font, size);
            assert_eq!(actual.len(), expected.len());
            for (p, (left, right, adjustment)) in actual.iter().zip(expected) {
                assert_eq!((p.left, p.right, p.adjustment.to_bits()), (left, right, adjustment.to_bits()));
            }
        }
    }
    assert_eq!(files.kerning.len(), 2);
}

#[cfg(test)]
mod recolour_tests {
    use super::*;

    /// The anchor names no record uses are forgotten once they are many (`Document::sync_anchors`): a page whose anchor
    /// takes a new name each frame keeps a bounded table (twice the names in use and 64), its box still placed by it.
    #[test]
    fn anchor_names_no_record_uses_are_forgotten() {
        let page = "<!doctype html><html><head><style>body { margin: 0 }\
            #b { position: absolute; left: 40px; top: 30px; width: 100px; height: 20px; anchor-name: --btn }\
            #t { position: absolute; position-anchor: --btn; top: anchor(bottom); left: anchor(right); width: 10px; height: 10px }\
            </style></head><body><div id=b></div><div id=t></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-anchor-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        let named = |page: &Page, id: &str| page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        let (b, t) = (named(&view.page, "b"), named(&view.page, "t"));
        let mut most = 0;
        for frame in 0..500u64 {
            let name = format!("--n{frame}");
            view.page.nodes[b].anchor.as_mut().unwrap().names = vec![name.clone()];
            view.page.nodes[t].anchor.as_mut().unwrap().target = Some(name);
            view.doc.sync_anchors(&view.page, &[(b, true), (t, true)], (&[], [0.0; 2]), u64::MAX - frame);
            most = most.max(view.doc.anchor_names.len());
        }
        assert_eq!(most, 2 + 64);
        view.doc.layout(&view.page, 400.0, 300.0).unwrap();
        let (laid, _) = view.doc.read_box(t).unwrap();
        assert_eq!((laid.x, laid.y), (140.0, 50.0));
    }

    /// Two boxes, `#a` with a background, as a site's page: its view's document laid out and its list read.
    fn opened(tag: &str) -> Option<crate::Opened> {
        let arial = ["C:/Windows/Fonts/arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf"];
        if !arial.iter().any(|f| std::path::Path::new(f).exists()) {
            return None;
        }
        let page = "<!doctype html><html><head><style>body { font: 16px Arial; margin: 0 } div { height: 20px }</style></head>\
                    <body><div id=\"a\" style=\"background: #eeeeee\"></div><div id=\"b\"></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-recolour-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.doc.layout(&view.page, 400.0, 300.0).unwrap();
        view.doc.refresh_paint().unwrap();
        Some(opened)
    }

    fn fill_of(doc: &Document, n: usize) -> Option<u32> {
        doc.paint.iter().find(|c| c.kind == core::PAINT_FILL && c.node == doc.ids[n]).map(|c| doc.fill_rgba(c))
    }

    /// A page changed in one script's turn, a box of it asked in the next, no frame between them: the box is the new one.
    #[test]
    fn a_box_asked_before_the_frame_that_lays_out_a_change_is_the_new_one() {
        let Some(mut opened) = opened("asked") else { return };
        let view = &mut opened.view;
        view.bounds = crate::draw::Rect::new(0.0, 0.0, 400.0, 300.0);
        let a = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("a")).expect("#a");
        assert!(view.doc.has_viewport(400.0, 300.0));
        assert_eq!(view.doc.read_box(a).unwrap().0.height, 20.0);
        view.page.nodes[a].style.set_height(Length::Points(50.0));
        view.doc.restyle(&view.page, a, field::HEIGHT, 0);
        assert!(!view.doc.has_viewport(400.0, 300.0));
        view.ensure_viewport_layout();
        assert_eq!(view.doc.read_box(a).unwrap().0.height, 50.0);
        assert!(view.doc.has_viewport(400.0, 300.0));
    }

    /// A hover's colour drawn over the list read (not sent to the core), then the scripts insert a node (a rebase,
    /// nothing kept changed: no patch follows it): the list is read again, the new node in it and every command's node
    /// known, and the colour still drawn. The list was kept as read before the rebase: VS Code's title bar toolbars,
    /// inserted after a hover's colour, were drawn as the nodes they replaced (none of the page's: out of the paint
    /// order, under the title bar) until the next hover.
    #[test]
    fn a_rebase_after_a_recolouring_reads_the_list_again_and_keeps_the_colour() {
        let Some(mut opened) = opened("rebase") else { return };
        let view = &mut opened.view;
        let (doc, page) = (&mut view.doc, &mut view.page);
        let a = page.nodes.iter().position(|n| n.name.as_deref() == Some("a")).expect("#a");
        let reads = doc.paint_reads;
        assert_eq!(fill_of(doc, a), Some(0xEEEEEEFF));

        doc.set_background(a, 0xFF0000FF);
        doc.layout(page, 400.0, 300.0).unwrap();
        doc.refresh_paint().unwrap();
        assert_eq!(doc.paint_reads, reads, "a colour alone keeps the list");
        assert_eq!(fill_of(doc, a), Some(0xFF0000FF));

        // `#c`, a box like `#a`, appended to the body: one place put in at the end (its record is the page's node; the
        // document reads only the change's places).
        let body = page.nodes[a].parent.unwrap();
        let c = page.nodes.len();
        let mut node = page.nodes[a].clone();
        node.children.clear();
        node.name = Some("c".into());
        page.nodes.push(node);
        page.nodes[body].children.push(c);
        let change = crate::live::TreeChange {
            old_count: c,
            count: c + 1,
            splices: vec![crate::live::Splice { at: c, removed: 0, inserted: 1, to: c }],
            inserted_parents: vec![body],
            records: vec![(c, 0)],
            ..Default::default()
        };
        doc.rebase(page, &change).unwrap();
        doc.layout(page, 400.0, 300.0).unwrap();
        doc.refresh_paint().unwrap();

        assert!(doc.paint_reads > reads, "the list read again");
        assert!(doc.paint.iter().all(|cmd| doc.node_of(cmd.node).is_some()), "a command of a node the page no longer has");
        assert_eq!(fill_of(doc, c), Some(0xEEEEEEFF), "the new box drawn");
        assert_eq!(fill_of(doc, a), Some(0xFF0000FF), "the hover's colour kept");
    }

    /// A box shown by its `content: url()`, a picture to the core, then by what is in it again: told so before its text is put
    /// in it. The core refused the text, and the page was compiled again whole.
    #[test]
    fn a_box_that_was_a_picture_takes_its_content_again() {
        let Some(mut opened) = opened("was-a-picture") else { return };
        let view = &mut opened.view;
        let (doc, page) = (&mut view.doc, &mut view.page);
        let a = page.nodes.iter().position(|n| n.name.as_deref() == Some("b")).expect("#b");
        assert!(page.nodes[a].children.is_empty());
        page.nodes[a].natural = Some(Box::new((7.0, 5.0)));
        doc.pending_for(a).fields |= field::ALL;
        doc.layout(page, 400.0, 300.0).unwrap();
        // Its picture taken away, a box put in it.
        page.nodes[a].natural = None;
        let c = a + 1;
        let mut child = page.nodes[a].clone();
        (child.parent, child.name) = (Some(a), Some("c".into()));
        child.style.set_height(Length::Points(37.0));
        assert_eq!(c, page.nodes.len(), "the last node");
        page.nodes.push(child);
        page.nodes[a].children.push(c);
        let change = crate::live::TreeChange {
            old_count: c,
            count: c + 1,
            splices: vec![crate::live::Splice { at: c, removed: 0, inserted: 1, to: c }],
            inserted_parents: vec![a],
            records: vec![(a, 0), (c, 0)],
            ..Default::default()
        };
        doc.rebase(page, &change).expect("taken as it is");
        doc.layout(page, 400.0, 300.0).unwrap();
        assert_eq!(doc.read_box(c).map(|(b, _)| b.height), Some(37.0));
    }

    /// Changes the scripts made one after another (`rebase`) are laid out once, by the next `layout` though nothing else
    /// is pending, or by `settle` for an event before it: the same boxes as the page built whole.
    #[test]
    fn rebases_are_laid_out_once_by_the_next_layout() {
        for settled in [false, true] {
            let Some(mut opened) = opened(if settled { "held-settled" } else { "held" }) else { return };
            let view = &mut opened.view;
            let (doc, page) = (&mut view.doc, &mut view.page);
            let a = page.nodes.iter().position(|n| n.name.as_deref() == Some("a")).expect("#a");
            let body = page.nodes[a].parent.unwrap();
            for name in ["c", "d"] {
                let at = page.nodes.len();
                let mut node = page.nodes[a].clone();
                node.children.clear();
                node.name = Some(name.into());
                node.style.set_height(Length::Points(37.0));
                page.nodes.push(node);
                page.nodes[body].children.push(at);
                let change = crate::live::TreeChange {
                    old_count: at,
                    count: at + 1,
                    splices: vec![crate::live::Splice { at, removed: 0, inserted: 1, to: at }],
                    inserted_parents: vec![body],
                    records: vec![(at, 0)],
                    ..Default::default()
                };
                doc.rebase(page, &change).unwrap();
                assert!(doc.owes_layout() && doc.pending.is_empty(), "left to the next layout");
            }
            let last = page.nodes.len() - 1;
            if settled {
                doc.settle();
                assert!(!doc.owes_layout());
                assert_eq!(doc.read_box(last).map(|(b, _)| b.height), Some(37.0), "placed before the next layout");
            }
            doc.layout(page, 400.0, 300.0).unwrap();
            assert!(!doc.owes_layout());
            doc.refresh_scene().unwrap();
            let boxes = |doc: &Document| (0..=last).map(|n| doc.box_of(n).map(|b| (b.x, b.y, b.width, b.height))).collect::<Vec<_>>();
            let changed = boxes(doc);
            assert_eq!(changed[last].map(|b| b.3), Some(37.0));
            doc.start_afresh().unwrap();
            doc.layout(page, 400.0, 300.0).unwrap();
            doc.refresh_scene().unwrap();
            assert_eq!(boxes(doc), changed);
        }
    }

    /// A page of more nodes than one batch carries is built in several, laid out with the last: every box is placed, those
    /// of the first batch too, and nothing is owed to the next layout.
    #[test]
    fn a_page_of_several_batches_is_laid_out_with_the_last() {
        let Some(mut opened) = opened("several-batches") else { return };
        let (doc, page) = (&mut opened.view.doc, &mut opened.view.page);
        let a = page.nodes.iter().position(|n| n.name.as_deref() == Some("a")).expect("#a");
        let body = page.nodes[a].parent.unwrap();
        let first = page.nodes.len();
        for _ in 0..core::MAX_OPERATIONS + 5 {
            let mut node = page.nodes[a].clone();
            node.children.clear();
            node.style.set_height(Length::Points(2.0));
            page.nodes.push(node);
            let at = page.nodes.len() - 1;
            page.nodes[body].children.push(at);
        }
        doc.start_afresh().unwrap();
        let batches = doc.batches;
        doc.layout(page, 400.0, 300.0).unwrap();
        assert!(!doc.owes_layout());
        doc.refresh_scene().unwrap();
        assert!(doc.batches >= batches + 2);
        let last = page.nodes.len() - 1;
        let y = |n: usize| doc.box_of(n).map(|b| b.y).expect("placed");
        assert_eq!((y(last) - y(first)) as f64, 2.0 * (last - first) as f64);
        assert_eq!(doc.box_of(first).map(|b| b.height), Some(2.0));
    }

    /// More changes than one batch carries, and more text (what boxes are to depth: 200 of the most maps there may be),
    /// go in several, laid out with the last.
    #[test]
    fn changes_past_what_a_batch_carries_are_sent_in_several() {
        let Some(mut opened) = opened("several-patches") else { return };
        let (doc, page) = (&mut opened.view.doc, &mut opened.view.page);
        let a = page.nodes.iter().position(|n| n.name.as_deref() == Some("a")).expect("#a");
        let body = page.nodes[a].parent.unwrap();
        let first = page.nodes.len();
        for _ in 0..core::MAX_OPERATIONS + 5 {
            let mut node = page.nodes[a].clone();
            node.children.clear();
            node.style.set_height(Length::Points(2.0));
            page.nodes.push(node);
            let at = page.nodes.len() - 1;
            page.nodes[body].children.push(at);
        }
        let last = page.nodes.len() - 1;
        doc.start_afresh().unwrap();
        doc.layout(page, 400.0, 300.0).unwrap();
        let y = |doc: &Document, n: usize| doc.box_of(n).map(|b| b.y as f64).expect("placed");
        for n in first..=last {
            page.nodes[n].style.set_height(Length::Points(3.0));
            doc.restyle(page, n, field::HEIGHT, 0);
        }
        let batches = doc.batches;
        doc.layout(page, 400.0, 300.0).unwrap();
        assert_eq!(doc.batches, batches + 2);
        assert!(!doc.owes_layout());
        doc.refresh_scene().unwrap();
        assert_eq!(y(doc, last) - y(doc, first), 3.0 * (last - first) as f64);
        // Each box's maps: fifteen kilobytes.
        let far = "perspective(123.45678901234px) translateX(12.345678901234%) ".repeat(127);
        let source = lilyframe_compiler::compiler::transform::TransformSource::of(Some(far.trim()), None, None, None, None, &lilyframe_compiler::compiler::transform::compiled_length).unwrap();
        let maps = source.factors().unwrap();
        assert!(maps.0.len() > 250, "{}", maps.0.len());
        for n in first..first + 1200 {
            page.nodes[n].factors = Some(Box::new(maps.clone()));
            doc.restyle(page, n, field::POSITION, 0);
        }
        let said: usize = (first..first + 1200).map(|n| page.nodes[n].depth_text().len()).sum();
        assert!(said > 1 << 24, "{said}");
        doc.layout(page, 400.0, 300.0).unwrap();
        doc.start_afresh().unwrap();
        doc.layout(page, 400.0, 300.0).unwrap();
        assert!(!doc.owes_layout());
        doc.refresh_scene().unwrap();
        assert_eq!(y(doc, last) - y(doc, first), 3.0 * (last - first) as f64);
    }

    /// A document made afresh (`start_afresh`) is built whole at its next layout: the same boxes, the same list, its
    /// scroll container where it was, its revision past the old one's (what the view keys its caches by).
    #[test]
    fn a_document_made_afresh_is_built_again_as_it_was() {
        let arial = ["C:/Windows/Fonts/arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf"];
        if !arial.iter().any(|f| std::path::Path::new(f).exists()) {
            return;
        }
        let page = "<!doctype html><html><head><style>body { font: 16px Arial; margin: 0 } #s { height: 100px; overflow: auto } \
                    #s div { height: 40px }</style></head><body><div id=\"a\" style=\"background: #eeeeee\">a</div>\
                    <div id=\"s\"><div>1</div><div>2</div><div>3</div><div>4</div><div>5</div></div></body></html>";
        let dir = std::env::temp_dir().join(format!("lf-afresh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        let (doc, page) = (&mut view.doc, &mut view.page);
        doc.layout(page, 400.0, 300.0).unwrap();
        let a = page.nodes.iter().position(|n| n.name.as_deref() == Some("a")).expect("#a");
        let scroller = page.nodes.iter().position(|n| n.name.as_deref() == Some("s")).expect("#s");
        assert!(doc.scroll(scroller, 0.0, 50.0).is_some());
        doc.refresh_scene().unwrap();
        doc.refresh_paint().unwrap();
        let boxes: Vec<Option<core::SceneItem>> = (0..page.nodes.len()).map(|n| doc.box_of(n)).collect();
        let commands = doc.paint.len();
        let (revision, geometry, reads) = (doc.revision(), doc.geometry_revision(), doc.paint_read());

        doc.start_afresh().unwrap();
        assert!(!doc.wants_afresh());
        doc.layout(page, 400.0, 300.0).unwrap();
        doc.refresh_scene().unwrap();
        doc.refresh_paint().unwrap();

        assert!(doc.revision() > revision && doc.geometry_revision() > geometry && doc.paint_read() > reads);
        assert_eq!(doc.scroll_offsets().collect::<Vec<_>>(), vec![(scroller, 0.0, 50.0)], "the scroll container where it was");
        for (n, was) in boxes.iter().enumerate() {
            let now = doc.box_of(n);
            assert_eq!(now.map(|b| (b.x, b.y, b.width, b.height)), was.map(|b| (b.x, b.y, b.width, b.height)), "node {n}");
        }
        assert_eq!(doc.paint.len(), commands);
        assert!(doc.paint.iter().all(|cmd| doc.node_of(cmd.node).is_some()));
        assert_eq!(fill_of(doc, a), Some(0xEEEEEEFF));
    }
}
