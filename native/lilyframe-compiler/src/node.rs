//! The compiler's output, ported from the C# `LilyNode` and its parts (`LilyNode.cs`, `LilyBorders.cs`,
//! `LilyCursor.cs`, `LilyField.cs`, `LilyImages.cs`, `LilyMedia.cs`, `LilyShadowPainter.cs`, the grid records): a
//! tree of boxes and text leaves in an arena, each with the core's style and what the host draws or does beside it.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hash, Hasher, RandomState};
use std::rc::Rc;

use crate::ui::{UiCorners, UiGridLineKind, UiStyle};

pub type NodeId = usize;

/// A node's style, shared with the nodes of the same style once they are interned (a page of 27,000 nodes has a few
/// hundred distinct styles), copied when one of them changes it: reads and writes go through it as through the style.
#[derive(Clone, Default, PartialEq)]
pub struct SharedStyle(Rc<UiStyle>);

impl SharedStyle {
    /// The one copy of this style in `table` (added there when it is new), found by its bytes.
    pub fn interned(&self, table: &mut Styles) -> SharedStyle {
        // One already shared was most often asked about before, by another that shares it: found by where it is.
        let at = Rc::as_ptr(&self.0);
        let shared = Rc::strong_count(&self.0) > 1;
        if let Some((_, one)) = table.asked.get(&at).filter(|_| shared) {
            return one.clone();
        }
        let asked = ByBytes(self.clone());
        let one = match table.kept.get(&asked) {
            Some(one) => one.0.clone(),
            None => {
                table.kept.insert(asked);
                self.clone()
            }
        };
        if shared {
            table.asked.insert(at, (self.clone(), one.clone()));
        }
        one
    }
}

/// One copy of each of a page's styles (`SharedStyle::interned`), hashed eight bytes at a time: with a copy of its 976
/// bytes for each node asked about and SipHash over them, they were a tenth of Wikipedia's compilation.
#[derive(Default)]
pub struct Styles {
    kept: HashSet<ByBytes, StyleHashing>,
    /// The shared styles asked about, by where each is, with its one copy (held, so that no other takes its place).
    asked: HashMap<*const UiStyle, (SharedStyle, SharedStyle)>,
}

/// A style as its bytes tell it from others (0 and -0, or two NaNs, are not one style: the core is handed the bytes).
struct ByBytes(SharedStyle);

impl PartialEq for ByBytes {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0.0, &other.0.0) || self.0.0.as_bytes() == other.0.0.as_bytes()
    }
}

impl Eq for ByBytes {}

impl Hash for ByBytes {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write(self.0.0.as_bytes());
    }
}

/// A start of its own for each table, drawn at random: no page can write styles that all fall in one place.
struct StyleHashing(u64);

impl Default for StyleHashing {
    fn default() -> Self {
        StyleHashing(RandomState::new().hash_one(0u8))
    }
}

impl BuildHasher for StyleHashing {
    type Hasher = StyleHasher;
    fn build_hasher(&self) -> StyleHasher {
        StyleHasher(self.0)
    }
}

/// Each eight bytes mixed in with a 64 by 64 bit product, its halves folded together.
struct StyleHasher(u64);

impl Hasher for StyleHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut mix = |word: u64| {
            let product = u128::from(self.0 ^ word) * 0x9E37_79B9_7F4A_7C15;
            self.0 = (product as u64 ^ (product >> 64) as u64).wrapping_add(0xF39C_C060_5CED_C835);
        };
        let mut words = bytes.chunks_exact(8);
        for word in &mut words {
            mix(u64::from_le_bytes(word.try_into().expect("eight bytes")));
        }
        let rest = words.remainder();
        if !rest.is_empty() {
            let mut word = [0; 8];
            word[..rest.len()].copy_from_slice(rest);
            mix(u64::from_le_bytes(word));
        }
    }
}

impl From<UiStyle> for SharedStyle {
    fn from(style: UiStyle) -> Self {
        SharedStyle(Rc::new(style))
    }
}

impl std::ops::Deref for SharedStyle {
    type Target = UiStyle;
    fn deref(&self) -> &UiStyle {
        &self.0
    }
}

impl std::ops::DerefMut for SharedStyle {
    fn deref_mut(&mut self) -> &mut UiStyle {
        Rc::make_mut(&mut self.0)
    }
}

impl std::fmt::Debug for SharedStyle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// Its text's emphasis marks (CSS Text Decoration 3 §3): a character of half its size over each of its characters.
#[derive(Clone, Debug, PartialEq)]
pub struct Emphasis {
    pub mark: char,
    /// On the under side of its lines, the left one of vertical lines.
    pub under: bool,
    /// The marks' colour, 0 for the text's.
    pub rgba: u32,
    /// The face that draws the mark, when the text's own has none.
    pub face: Option<String>,
    /// In a ruby, whose column makes the marks' room: how far past the text's em box they are (CSS pixels), over the
    /// annotation of that side. `None`: the lines leave their room.
    pub clear: Option<f64>,
}

/// How a text leaf looks (`LilyTextStyle`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyle {
    /// The size in CSS pixels, fractional as CSS computes it (13.333px, an h3's 18.72px).
    pub font_size: f64,
    pub rgba: u32,
    pub line_height: f64,
    pub letter_spacing: f64,
    pub face: Option<String>,
    pub underline: bool,
    /// A line over each text line (text-decoration: overline), drawn by the host.
    pub overline: bool,
    /// A line through each text line (text-decoration: line-through), drawn by the host over the text.
    pub line_through: bool,
    /// Drawn without the system's font smoothing (-webkit-font-smoothing: antialiased): on macOS its strokes are lighter.
    pub unsmoothed: bool,
    /// Its letters are never drawn joined in one glyph (font-variant-ligatures: none).
    pub unligated: bool,
    /// The lines' colour (the decorating box's text-decoration-color), 0 for the text's own.
    pub decoration_rgba: u32,
    /// Its text-shadow (CSS Text Decoration 3 §4): shadows of its glyphs and lines under them, the first on top (text
    /// shadow steps); None for none. Drawn by the host; it moves nothing.
    pub shadow: Option<crate::filter::NodeFilter>,
    /// The lines' style (the decorating box's text-decoration-style): 0 solid, 1 double, 2 dotted, 3 dashed, 4 wavy.
    pub decoration_style: u8,
    /// How far under the baseline its underline is drawn (text-underline-offset, CSS pixels), None for auto.
    pub underline_offset: Option<f64>,
    /// Its lines' thickness (text-decoration-thickness, CSS pixels), None for auto.
    pub decoration_thickness: Option<f64>,
    /// Its emphasis marks, drawn by the host (a box's strut has them for the boxes on its lines).
    pub emphasis: Option<Box<Emphasis>>,
    /// What its lines lose at their ends (`text-decoration-inset`); None for nothing.
    pub inset: Option<Box<TextInset>>,
    /// The line along its glyphs' outlines (`-webkit-text-stroke`), drawn by the host; None for none.
    pub stroke: Option<Box<TextStroke>>,
    /// What its lines broken at a soft hyphen end with (`hyphenate-character`), None for auto: the font's hyphen.
    pub hyphen: Option<Box<str>>,
}

/// What the lines under, over and through a text lose (or gain, below 0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextInset {
    /// Those on the first of its own lines, then those on the last: on the left and on the right, each in CSS pixels and a share of
    /// the width of all the lines of the box they are of.
    pub cut: [[[f32; 2]; 2]; 2],
    /// How many boxes up that one is.
    pub up: u8,
    /// They are of the first and of the last text of that box on each of its lines.
    pub each: bool,
}

/// A text's stroke: how wide it is (CSS pixels, half on each side of the outline), its colour, and whether the glyphs' fill is
/// over it (`paint-order`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStroke {
    pub width: f32,
    pub rgba: u32,
    pub under: bool,
}

/// A value most of its owners have at its first value (`none`): they hold nothing then, the others a box of it.
#[derive(Clone)]
pub struct Apart<T>(Option<Box<T>>);

/// A value whose first value is one for the whole process.
pub trait OrNone: 'static {
    fn none() -> &'static Self;
}

/// A static whose members are all at their first value (`Rare::NONE`, `TextStyle::PLAIN`), read from any thread.
pub struct Always<T>(T);

impl<T> Always<T> {
    /// # Safety
    /// `value` holds no shared count and no cell: nothing that two threads reading it would write.
    pub const unsafe fn new(value: T) -> Always<T> {
        Always(value)
    }

    pub fn get(&self) -> &T {
        &self.0
    }
}

// SAFETY: never written, and nothing in it that a read would write (`Always::new`).
unsafe impl<T> Sync for Always<T> {}

impl<T: OrNone + Clone + PartialEq> Apart<T> {
    pub fn get(&self) -> &T {
        self.0.as_deref().unwrap_or_else(|| T::none())
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.0.get_or_insert_with(|| Box::new(T::none().clone()))
    }

    /// The box of a first value let go.
    pub fn tidy(&mut self) {
        if self.0.as_deref().is_some_and(|v| *v == *T::none()) {
            self.0 = None;
        }
    }

    /// Whether it holds a box of its own.
    pub fn is_apart(&self) -> bool {
        self.0.is_some()
    }
}

impl<T> Default for Apart<T> {
    fn default() -> Self {
        Apart(None)
    }
}

impl<T: OrNone + Clone + PartialEq> PartialEq for Apart<T> {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            _ => *self.get() == *other.get(),
        }
    }
}

impl<T: OrNone + Clone + PartialEq + std::fmt::Debug> std::fmt::Debug for Apart<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.get().fmt(f)
    }
}

/// A look (a text's style) the nodes that have the same share.
pub trait Look: OrNone + Clone + PartialEq {
    /// A quick hash of what tells most looks apart.
    fn quick_hash(&self) -> u64;
    /// This thread's table of them.
    fn with_table<R>(f: impl FnOnce(&mut Looks<Self>) -> R) -> R;
}

/// A thread's looks, one copy each, found by a hash of them. Those no node has any more are let go as it grows.
pub struct Looks<T> {
    by_hash: HashMap<u64, Vec<Rc<T>>>,
    held: usize,
    kept: usize,
}

impl<T> Default for Looks<T> {
    fn default() -> Self {
        Looks { by_hash: HashMap::new(), held: 0, kept: 0 }
    }
}

impl<T> Looks<T> {
    pub fn prune(&mut self) {
        self.by_hash.retain(|_, list| {
            list.retain(|t| Rc::strong_count(t) > 1);
            !list.is_empty()
        });
        self.held = self.by_hash.values().map(Vec::len).sum();
        self.kept = self.held;
    }
}

/// How a text looks, shared by the nodes of the same look (a page of 24,000 nodes has some fifty), copied when one of
/// them changes it; a box, which has no text, holds none. Read and written as the style it is.
pub struct SharedLook<T>(Option<Rc<T>>);

pub type SharedText = SharedLook<TextStyle>;

impl<T> Clone for SharedLook<T> {
    fn clone(&self) -> Self {
        SharedLook(self.0.clone())
    }
}

impl<T> Default for SharedLook<T> {
    fn default() -> Self {
        SharedLook(None)
    }
}

impl<T: Look> SharedLook<T> {
    /// `look`, shared with the nodes of this thread that have the same.
    pub fn of(look: T) -> SharedLook<T> {
        if look == *T::none() {
            return SharedLook(None);
        }
        T::with_table(|table| {
            let list = table.by_hash.entry(look.quick_hash()).or_default();
            if let Some(found) = list.iter().find(|t| ***t == look) {
                return SharedLook(Some(found.clone()));
            }
            let look = Rc::new(look);
            list.push(look.clone());
            table.held += 1;
            if table.held > 2 * table.kept + 256 {
                table.prune();
            }
            SharedLook(Some(look))
        })
    }

    /// One a change made its own shared again.
    pub fn share(&mut self) {
        if self.0.as_ref().is_some_and(|t| Rc::strong_count(t) == 1) {
            *self = SharedLook::of((**self).clone());
        }
    }
}

impl<T: Look> From<T> for SharedLook<T> {
    fn from(look: T) -> Self {
        SharedLook::of(look)
    }
}

impl<T: OrNone> std::ops::Deref for SharedLook<T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0.as_deref().unwrap_or_else(|| T::none())
    }
}

impl<T: OrNone + Clone> std::ops::DerefMut for SharedLook<T> {
    fn deref_mut(&mut self) -> &mut T {
        Rc::make_mut(self.0.get_or_insert_with(|| Rc::new(T::none().clone())))
    }
}

impl<T: OrNone + PartialEq> PartialEq for SharedLook<T> {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) if Rc::ptr_eq(a, b) => true,
            _ => **self == **other,
        }
    }
}

impl<T: OrNone + std::fmt::Debug> std::fmt::Debug for SharedLook<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl OrNone for TextStyle {
    fn none() -> &'static TextStyle {
        // SAFETY: every member is empty, a number or a flag.
        static PLAIN: Always<TextStyle> = unsafe { Always::new(TextStyle::PLAIN) };
        PLAIN.get()
    }
}

/// The ids and tags of this thread's pages, one copy each.
#[derive(Default)]
struct Names {
    all: std::collections::HashSet<Rc<str>>,
    kept: usize,
}

impl Names {
    fn prune(&mut self) {
        self.all.retain(|n| Rc::strong_count(n) > 1);
        self.kept = self.all.len();
    }
}

thread_local! {
    static TEXTS: std::cell::RefCell<Looks<TextStyle>> = std::cell::RefCell::default();
    static NAMES: std::cell::RefCell<Names> = std::cell::RefCell::default();
}

impl Look for TextStyle {
    fn quick_hash(&self) -> u64 {
        self.hash()
    }

    fn with_table<R>(f: impl FnOnce(&mut Looks<Self>) -> R) -> R {
        TEXTS.with_borrow_mut(f)
    }
}

/// Lets go of the looks and names no node of this thread has any more.
pub fn prune_shared() {
    TEXTS.with_borrow_mut(Looks::prune);
    NAMES.with_borrow_mut(Names::prune);
}

/// `name` (an id, a tag) as this thread's one copy of it.
pub fn shared_name(name: &str) -> Rc<str> {
    NAMES.with_borrow_mut(|names| {
        if let Some(found) = names.all.get(name) {
            return found.clone();
        }
        if names.all.len() > 2 * names.kept + 256 {
            names.prune();
        }
        let name: Rc<str> = name.into();
        names.all.insert(name.clone());
        name
    })
}

impl TextStyle {
    /// Every member at its first value: a box's.
    pub const PLAIN: TextStyle = TextStyle {
        font_size: 0.0,
        rgba: 0,
        line_height: 0.0,
        letter_spacing: 0.0,
        face: None,
        underline: false,
        overline: false,
        line_through: false,
        unsmoothed: false,
        unligated: false,
        decoration_rgba: 0,
        shadow: None,
        decoration_style: 0,
        underline_offset: None,
        decoration_thickness: None,
        emphasis: None,
        inset: None,
        stroke: None,
        hyphen: None,
    };

    /// A quick hash of what tells most looks apart.
    fn hash(&self) -> u64 {
        let mut h: u64 = 0;
        let mut add = |w: u64| h = (h.rotate_left(5) ^ w).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
        add(self.font_size.to_bits());
        add(self.line_height.to_bits());
        add(self.letter_spacing.to_bits());
        add(u64::from(self.rgba) << 32 | u64::from(self.decoration_rgba));
        add(u64::from(self.underline) | u64::from(self.overline) << 1 | u64::from(self.line_through) << 2 | u64::from(self.unsmoothed) << 3 | u64::from(self.unligated) << 4);
        for chunk in self.face.as_deref().unwrap_or("").as_bytes().chunks(8) {
            let mut w = [0u8; 8];
            w[..chunk.len()].copy_from_slice(chunk);
            add(u64::from_le_bytes(w));
        }
        h
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum BorderLine {
    #[default]
    Solid,
    Dashed,
    Dotted,
    Double,
    TwoTone,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BorderSide {
    pub line: BorderLine,
    pub rgba: u32,
    pub inner_rgba: u32,
    pub css_style: Option<String>,
    pub css_rgba: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BorderSides {
    pub top: BorderSide,
    pub right: BorderSide,
    pub bottom: BorderSide,
    pub left: BorderSide,
}

/// Chromium's lighter or darker shade of a colour (groove, ridge, inset, outset), `LilyBorderSides.Shade`.
pub fn shade(rgba: u32, light: bool) -> u32 {
    let alpha = rgba & 0xFF;
    let r = (rgba >> 24) as i32;
    let g = ((rgba >> 16) & 0xFF) as i32;
    let b = ((rgba >> 8) & 0xFF) as i32;
    if r == 0 && g == 0 && b == 0 {
        return (if light { 0xA8A8A800u32 } else { 0x54545400u32 }) | alpha;
    }
    let far = if light {
        (255 - r) * (255 - r) + (255 - g) * (255 - g) + (255 - b) * (255 - b)
    } else {
        r * r + g * g + b * b
    };
    if far <= if light { 3 * 20 * 20 } else { 3 * 32 * 32 } {
        return rgba;
    }
    let v = r.max(g.max(b)) as f32 / 255f32;
    let multiplier = if light { (v + 0.33f32).min(1f32) / v } else { ((v - 0.33f32) / v).max(0f32) };
    const SCALE: f32 = 255.99998f32;
    let channel = |c: i32| -> u32 { ((multiplier * (c as f32 / 255f32) * SCALE) as i32).clamp(0, 255) as u32 };
    channel(r) << 24 | channel(g) << 16 | channel(b) << 8 | alpha
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum CursorKind {
    #[default]
    Auto,
    Default,
    None,
    ContextMenu,
    Help,
    Pointer,
    Progress,
    Wait,
    Cell,
    Crosshair,
    Text,
    VerticalText,
    Alias,
    Copy,
    Move,
    NoDrop,
    NotAllowed,
    Grab,
    Grabbing,
    AllScroll,
    ColResize,
    RowResize,
    NResize,
    EResize,
    SResize,
    WResize,
    NeResize,
    NwResize,
    SeResize,
    SwResize,
    EwResize,
    NsResize,
    NeswResize,
    NwseResize,
    ZoomIn,
    ZoomOut,
}

/// The CSS keyword of each cursor kind, in the enumeration's order.
pub const CURSOR_NAMES: &[&str] = &[
    "auto", "default", "none", "context-menu", "help", "pointer", "progress", "wait", "cell", "crosshair", "text",
    "vertical-text", "alias", "copy", "move", "no-drop", "not-allowed", "grab", "grabbing", "all-scroll", "col-resize",
    "row-resize", "n-resize", "e-resize", "s-resize", "w-resize", "ne-resize", "nw-resize", "se-resize", "sw-resize",
    "ew-resize", "ns-resize", "nesw-resize", "nwse-resize", "zoom-in", "zoom-out",
];

impl CursorKind {
    pub fn from_index(i: usize) -> CursorKind {
        // SAFETY: CursorKind is repr(u8) with 36 variants numbered from 0, and i is checked.
        assert!(i < CURSOR_NAMES.len());
        unsafe { std::mem::transmute::<u8, CursorKind>(i as u8) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CursorImage {
    pub address: String,
    pub hotspot_x: Option<f64>,
    pub hotspot_y: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cursor {
    pub keyword: CursorKind,
    pub images: Vec<CursorImage>,
}

impl Cursor {
    pub fn auto() -> Cursor {
        Cursor::default()
    }

    /// `LilyCursor.Parse`: a `cursor` value (lower case) and as written (for the urls).
    pub fn parse(value: &str, cased: &str, resolve: &dyn Fn(&str) -> Option<String>) -> Option<Cursor> {
        let parts = top_level_commas(value);
        let cased_parts = top_level_commas(cased);
        if parts.is_empty() || parts.len() != cased_parts.len() {
            return None;
        }
        let last = parts.last().unwrap().trim();
        let last = match last {
            "-webkit-grab" => "grab",
            "-webkit-grabbing" => "grabbing",
            "-webkit-zoom-in" => "zoom-in",
            "-webkit-zoom-out" => "zoom-out",
            other => other,
        };
        let keyword = CursorKind::from_index(CURSOR_NAMES.iter().position(|n| *n == last)?);
        let mut images = Vec::new();
        for part in &cased_parts[..cased_parts.len() - 1] {
            let part = part.trim();
            if !part.get(..4).is_some_and(|start| start.eq_ignore_ascii_case("url(")) {
                return None;
            }
            let close = part.find(')').filter(|&c| c > 0)?;
            let url = part[4..close].trim().trim_matches(['"', '\'']);
            let hotspot: Vec<&str> = part[close + 1..].split(' ').filter(|s| !s.is_empty()).collect();
            let (mut x, mut y) = (None, None);
            if hotspot.len() == 2 {
                match (crate::number::parse_double(hotspot[0]), crate::number::parse_double(hotspot[1])) {
                    (Some(hx), Some(hy)) => (x, y) = (Some(hx), Some(hy)),
                    _ => return None,
                }
            } else if !hotspot.is_empty() {
                return None;
            }
            if let Some(address) = resolve(url) {
                images.push(CursorImage { address, hotspot_x: x, hotspot_y: y });
            }
        }
        Some(Cursor { keyword, images })
    }
}

fn top_level_commas(value: &str) -> Vec<&str> {
    let b = value.as_bytes();
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for i in 0..b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b',' if depth == 0 => {
                parts.push(&value[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum FieldKind {
    #[default]
    Text,
    Password,
    Email,
    Search,
    Url,
    Tel,
    Number,
    TextArea,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldFocus {
    pub background: Option<u32>,
    pub border: Option<u32>,
    pub text: Option<u32>,
    pub outline: bool,
}

/// An editable field (`LilyField`), as the compiler makes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub kind: FieldKind,
    pub value: String,
    pub placeholder: String,
    pub name: Option<String>,
    pub read_only: bool,
    pub disabled: bool,
    pub max_length: i32,
    pub value_rgba: u32,
    pub placeholder_rgba: u32,
    pub caret_rgba: u32,
    pub focus: Option<FieldFocus>,
    pub native_look: bool,
    /// `spellcheck="false"`, its own or of an element around it: its words are not checked.
    pub spelling_off: bool,
    /// The text leaf it shows its text in.
    pub leaf: Option<NodeId>,
}

impl Field {
    pub fn new(kind: FieldKind, value: &str, placeholder: &str) -> Field {
        Field { kind, value: clean(kind, value), placeholder: placeholder.to_string(), max_length: -1, ..Default::default() }
    }

    pub fn shows_placeholder(&self) -> bool {
        self.value.is_empty()
    }

    /// What the field shows: its placeholder when empty, a password's bullets, else its value. A placeholder's Arabic
    /// letters are in their contextual forms (`arabic::shape`, as any text leaf's: the core then places the leaf's
    /// right-to-left text in visual order); a value is left as typed, the caret counts its characters.
    pub fn shown(&self) -> String {
        if self.value.is_empty() {
            if self.kind == FieldKind::TextArea && self.placeholder.is_empty() {
                return LAST_LINE.into();
            }
            crate::arabic::shape(&self.placeholder).into_owned()
        } else if self.kind == FieldKind::Password {
            "•".repeat(self.value.encode_utf16().count())
        } else {
            let last = if self.kind == FieldKind::TextArea && self.value.ends_with('\n') { LAST_LINE } else { "" };
            self.value.clone() + last
        }
    }
}

/// What holds the line after a text area's last newline, after which a text of the page has none (Chromium's editor has a
/// `<br>` there), and the only line of an empty one.
pub const LAST_LINE: &str = "\u{200B}";

fn clean(kind: FieldKind, text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if kind == FieldKind::TextArea { text } else { text.replace('\n', "") }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Control {
    #[default]
    None,
    TextField,
    TextArea,
    Button,
    Checkbox,
    Radio,
    Select,
    /// A list box (select multiple, or a size over one): its options in rows.
    ListBox,
    /// An option of a list box: `checked` when chosen.
    ListOption,
    /// A slider (input type=range).
    Range,
    /// A colour well (input type=color).
    ColorWell,
    Progress,
    Meter,
}

/// A slider's, progress bar's or meter's value, its range and a meter's regions (HTML's defaults resolved); a colour
/// well's colour in `rgba` (the C# `LilyGauge`). A slider's `low` and `high` are its step (0 for any value) and where its
/// steps start from (`slider::Slider`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gauge {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub low: f64,
    pub high: f64,
    pub optimum: f64,
    pub indeterminate: bool,
    pub rgba: u32,
}

/// An `<iframe>`: the page it shows and how (the C# `LilyIframe`, its site and options aside).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Iframe {
    /// The `src` attribute as written (trimmed); None without one.
    pub source: Option<String>,
    /// The file `source` names in the site (absolute), None when it names none there.
    pub file: Option<String>,
    /// The http or https address `source` names.
    pub url: Option<String>,
    /// The `srcdoc` attribute: the page itself, which wins over `source`.
    pub srcdoc: Option<String>,
    pub name: Option<String>,
    pub title: Option<String>,
    /// Whether its scripts may run (not in a `sandbox` without `allow-scripts`).
    pub scripts: bool,
    /// `scrolling="no"`.
    pub no_scrolling: bool,
    /// `loading="lazy"`.
    pub lazy: bool,
    /// `data-lily-webview`: shown by the platform's web view (the web view module).
    pub webview: bool,
    /// A web view's delays when hidden, in seconds (None: the module's defaults), and never suspended nor unloaded.
    pub suspend_after: Option<f64>,
    pub unload_after: Option<f64>,
    pub keep_alive: bool,
    /// Its `sandbox` attribute read (format 7's flag 32, `SANDBOX_KNOWN`): a compiler that writes `opaque_origin` sets
    /// it always, so that a record without it (an older bundle) is told apart and read as unknown, so closed.
    pub sandbox_known: bool,
    /// A `sandbox` attribute without the `allow-same-origin` token (flag 64, `OPAQUE_ORIGIN`): its page's origin is
    /// opaque, and it may learn nothing of the page around it (HTML §4.8.5, the sandboxed origin browsing context flag).
    pub opaque_origin: bool,
    /// What its document's request says of the page it is in: its `referrerpolicy`, else its page's `<meta name=referrer>`,
    /// as its place in `REFERRER_POLICIES` from 1 (flag 128 and a byte at the record's end); 0 when neither says.
    pub referrer_policy: u8,
    /// What its `sandbox` keeps its page from besides (`Sandbox::kept`): the upper half of that byte.
    pub kept: u8,
}

/// An iframe's `sandbox` attribute read (HTML §4.8.5: an unordered set of unique space-separated tokens, ASCII
/// case-insensitive): what a page in it may not do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sandbox {
    /// No `allow-scripts`.
    pub scriptless: bool,
    /// No `allow-same-origin`.
    pub opaque: bool,
    /// Sending the page around elsewhere (`TOP`: 0 no sandbox, 1 it may, 2 on the user's gesture only, 3 never), its forms
    /// (`NO_FORMS`), its other windows (`NO_POPUPS`).
    pub kept: u8,
}

impl Sandbox {
    pub const TOP: u8 = 3;
    pub const NO_FORMS: u8 = 4;
    pub const NO_POPUPS: u8 = 8;

    pub fn of(attribute: Option<&str>) -> Sandbox {
        let Some(attribute) = attribute else { return Sandbox::default() };
        let allows = |token: &str| attribute.split([' ', '\t', '\n', '\r', '\x0C']).any(|t| t.eq_ignore_ascii_case(token));
        let top = if allows("allow-top-navigation") {
            1
        } else if allows("allow-top-navigation-by-user-activation") {
            2
        } else {
            3
        };
        let kept = top | if allows("allow-forms") { 0 } else { Sandbox::NO_FORMS } | if allows("allow-popups") { 0 } else { Sandbox::NO_POPUPS };
        Sandbox { scriptless: !allows("allow-scripts"), opaque: !allows("allow-same-origin"), kept }
    }
}

/// The policies of Referrer Policy, in the order `Iframe::referrer_policy` numbers them.
pub const REFERRER_POLICIES: [&str; 8] = [
    "no-referrer",
    "no-referrer-when-downgrade",
    "same-origin",
    "origin",
    "strict-origin",
    "origin-when-cross-origin",
    "strict-origin-when-cross-origin",
    "unsafe-url",
];

/// What a request says that its page's answer has the last word on what it says of the page, whatever its `<meta
/// name=referrer>` does: one of an element before the first of them.
pub const ANSWERS_POLICY: u8 = 9;

/// The number `name` has in `REFERRER_POLICIES`, from 1; 0 for none of them. (As it is written: with spaces around it, it is
/// none, in Chromium 152.)
pub fn referrer_policy(name: &str) -> u8 {
    REFERRER_POLICIES.iter().position(|p| p.eq_ignore_ascii_case(name)).map_or(0, |i| i as u8 + 1)
}

/// The number of the policy a `<meta name=referrer>`'s `content` says, or an img's or an iframe's `referrerpolicy`, the words
/// older pages use for some included (HTML's standard metadata names); 0 for none.
pub fn meta_referrer_policy(content: &str) -> u8 {
    let content = content.to_ascii_lowercase();
    referrer_policy(match content.as_str() {
        "never" => "no-referrer",
        "default" => "strict-origin-when-cross-origin",
        "always" => "unsafe-url",
        "origin-when-crossorigin" => "origin-when-cross-origin",
        other => other,
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub width: f64,
    pub offset: f64,
    pub rgba: u32,
    pub auto: bool,
    pub line: BorderLine,
    pub sides: Option<BorderSides>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    pub columns: Option<String>,
    pub rows: Option<String>,
    pub areas: Option<String>,
    pub auto_columns: Option<String>,
    pub auto_rows: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GridLine {
    pub kind: UiGridLineKind,
    pub integer: i32,
    pub name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GridPlacement {
    pub row_start: GridLine,
    pub row_end: GridLine,
    pub column_start: GridLine,
    pub column_end: GridLine,
}

/// An element's backdrop-filter as the view draws it: its functions (as filter's, possibly none), and its opacity()
/// functions multiplied, the alpha the filtered picture is drawn at (the C# `LilyBackdrop`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Backdrop {
    pub filter: crate::filter::NodeFilter,
    pub opacity: f64,
}

/// How a mask's layer is put with what its lower layers make (CSS Masking 1 §7.8, mask-composite): over it, where it is
/// not, only where both are, only where one of the two is.
pub const MASK_ADD: u8 = 0;
pub const MASK_SUBTRACT: u8 = 1;
pub const MASK_INTERSECT: u8 = 2;
pub const MASK_EXCLUDE: u8 = 3;
/// With one of them: the layer's picture masks by its light (`mask-mode: luminance`), not by its alpha alone.
pub const MASK_LUMINANCE: u8 = 0x80;

/// A picture (`LilyImage`): an image element's, or a background.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub address: String,
    pub is_background: bool,
    pub size: String,
    pub position: String,
    pub repeat: String,
    pub alpha: f64,
    /// A background layer's origin and clip box (BACKGROUND_CLIP_*: its padding box and its border box unless
    /// background-origin or background-clip say otherwise; written apart, BACKGROUND_BOXES).
    pub origin: u8,
    pub clip: u8,
    /// How a mask's layer is put with the ones under it (MASK_*; add unless mask-composite says otherwise).
    pub composite: u8,
    /// The background layer under this one (CSS Backgrounds 3 §2.2: the first listed is on top), and so on down.
    pub under: Option<Box<Image>>,
}

impl Image {
    pub fn new(address: &str) -> Image {
        Image {
            address: address.to_string(),
            is_background: false,
            size: "auto".into(),
            position: "0% 0%".into(),
            repeat: "repeat".into(),
            alpha: 1.0,
            origin: BACKGROUND_CLIP_PADDING_BOX,
            clip: BACKGROUND_CLIP_BORDER_BOX,
            composite: MASK_ADD,
            under: None,
        }
    }
}

/// One of a border-image's lengths, a side each: a number is a count of its picture's pixels (slice), or how many times
/// the border's width (width, outset); auto is its slice's own size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BorderImageLength {
    Auto,
    Number(f32),
    Px(f32),
    Percent(f32),
}

/// How a border-image's edges fill their side (`BorderImage::repeat`).
pub const BORDER_IMAGE_STRETCH: u8 = 0;
pub const BORDER_IMAGE_REPEAT: u8 = 1;
pub const BORDER_IMAGE_ROUND: u8 = 2;
pub const BORDER_IMAGE_SPACE: u8 = 3;

/// An element's border-image (CSS Backgrounds 3 §6): its picture, a url() or a gradient, cut in nine by its slices and
/// laid over the border area in place of the border's styles.
#[derive(Clone, Debug, PartialEq)]
pub struct BorderImage {
    pub image: Image,
    /// Top, right, bottom, left, as the lists below.
    pub slice: [BorderImageLength; 4],
    /// Its middle drawn too.
    pub fill: bool,
    pub width: [BorderImageLength; 4],
    pub outset: [BorderImageLength; 4],
    /// Its horizontal edges, its vertical ones (BORDER_IMAGE_*).
    pub repeat: [u8; 2],
}

/// A video (`LilyMedia`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub address: Option<String>,
    pub controls: bool,
    pub autoplay: bool,
    pub looping: bool,
    pub muted: bool,
    pub poster: Option<Image>,
    pub auto_width: bool,
    pub auto_height: bool,
    pub controls_list: Vec<String>,
    pub no_picture_in_picture: bool,
    /// An address of the web asked for only once it is to play (`preload="none"`, without autoplay).
    pub on_play: bool,
    /// Its picture's size and position in its box (`object-fit`, `object-position`), when not a video's own (contain,
    /// in the middle).
    pub fit: Option<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shadow {
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
    pub rgba: Option<u32>,
    pub inset: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counter {
    pub label: NodeId,
    pub one: String,
    pub many: String,
}

/// One node: a box, or a text leaf. What few nodes have is apart (`Rare`, read and written through the node as its own
/// members): a page of 24,000 nodes held 20 MB of 744-byte nodes, nine tenths of them zeros.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Shared with the nodes of the same style once the page is interned (`Tree::intern_styles`).
    pub style: SharedStyle,
    pub text: Option<String>,
    pub text_style: SharedText,
    pub strut: Option<SharedText>,
    pub cursor: Cursor,
    pub children: Vec<NodeId>,
    pub parent: Option<NodeId>,
    pub name: Option<Rc<str>>,
    pub tag: Option<Rc<str>>,
    pub selection_rgba: u32,
    pub selection_text_rgba: u32,
    /// Its visibility as drawn, then as it computes (record VISIBILITY; `VISIBLE`, `HIDDEN`, `COLLAPSE`), [0, 0] when
    /// both are visible. An element's differ while a transition of its visibility runs (`Compilation::visibility_held`,
    /// Blink's `CSSVisibilityInterpolationType`), which its host runs; a text leaf's are its element's as drawn.
    pub visibility: [u8; 2],
    pub control: Control,
    pub line_break: bool,
    /// A text leaf whose line height is a length: it keeps its pixels while a transition moves its size.
    pub line_height_fixed: bool,
    pub click: bool,
    pub fixed: bool,
    pub selectable: bool,
    /// Never the pointer's target (`pointer-events: none`, `visibility: hidden`): hit-testing passes through it to
    /// what is under it (its children may still be targets).
    pub no_pointer: bool,
    /// Of an inline svg: nor is anything it draws, whatever that says (`inert`, hidden, cut to nothing).
    pub buried: bool,
    /// What few nodes have; none, as every member at its first value.
    rare: Apart<Rare>,
}

/// What few nodes have (`Node`'s other members, reached through it).
#[derive(Clone, Debug, PartialEq)]
pub struct Rare {
    pub field: Option<Box<Field>>,
    pub tab_index: Option<i32>,
    pub outline: Option<Box<Outline>>,
    /// Its columns (document ABI 44): a multi-column container's count, width, fill and rule, or a child's breaks; None
    /// for a box with none of them (the C# `Multicol`). Sent with `LF_UI_EXTRA_MULTICOL`.
    pub multicol: Option<Box<crate::ui::UiMulticol>>,
    /// The shape the lines beside a float keep to (`clip_path::ShapeOutside::text`).
    pub shape: Option<Box<str>>,
    pub grid: Option<Box<Grid>>,
    pub grid_placement: Option<Box<GridPlacement>>,
    pub media: Option<Box<Media>>,
    pub border_sides: Option<Box<BorderSides>>,
    /// Its border-image, drawn in place of its border's colours and styles (bundle prop BORDER_IMAGE 65).
    pub border_image: Option<Box<BorderImage>>,
    pub corner_radius: f32,
    pub image: Option<Box<Image>>,
    pub background: Option<Box<Image>>,
    /// Its mask (CSS mask-image, each layer sized, placed, repeated and put with the ones under it): its background shows only through the
    /// picture's alpha (bundle prop MASK 41).
    pub mask: Option<Box<Image>>,
    /// A drop-down list's options' texts; None for anything else.
    pub options: Option<Vec<String>>,
    /// The chosen option of a drop-down list.
    pub selected_index: i32,
    pub checked: bool,
    pub disabled: bool,
    pub radio_name: Option<String>,
    pub label_for: Option<String>,
    /// A date or time input's fields as Chromium edits them (bundle prop DATE_INPUT 44).
    pub date_input: Option<Box<crate::dates::DateInput>>,
    pub shadows: Option<Vec<Shadow>>,
    /// The corners' horizontal radii's percentages of the border box's width (RADII_PERCENT): None for none (boxed,
    /// with the vertical ones: most boxes have none, and a node of a page of 60,000 elements was 776 bytes).
    pub radii_percent: Option<Box<UiCorners>>,
    /// The corners' vertical radii's percentages of the border box's height (document ABI 45, RADII_Y_PERCENT), as
    /// written: the horizontal ones' for a circular corner (`border-radius: 50%` is an ellipse on a rectangle).
    pub radii_y_percent: Option<Box<UiCorners>>,
    /// The radii their box alone says (`Computed::radii_math`, RADII_MATH).
    pub radii_math: Option<Rc<[Option<Rc<str>>; 8]>>,
    pub hover_rgba: u32,
    pub pressed_rgba: u32,
    pub counter: Option<Box<Counter>>,
    pub label: Option<String>,
    pub href: Option<String>,
    /// `app-region`: `APP_REGION_DRAG` (a press there drags the window), `APP_REGION_NO_DRAG` (it does not, inside a
    /// drag region), or 0.
    pub app_region: u8,
    /// A form control the page draws (`appearance: none`): its own border and background, no arrow; it still acts as
    /// the control.
    pub page_look: bool,
    /// The used CSS colour and scheme for native checkboxes, radios and gauges.
    pub control_accent: Option<u32>,
    pub control_dark: bool,
    pub mixed: bool,
    pub z_index: Option<i32>,
    /// A replaced element's natural size (an image's file, a canvas's bitmap, an svg's width and height, an iframe's 300
    /// by 150): the host has the core measure the leaf by it where the page leaves a side auto (`LilyNode.NaturalSize`).
    pub natural: Option<Box<(f64, f64)>>,
    /// A slider's, progress bar's or meter's value and range, a colour well's colour.
    pub gauge: Option<Box<Gauge>>,
    /// A list box that lets several options be chosen.
    pub multiple: bool,
    /// A `display: contents` box's children that are parts of a table.
    pub table_parts: TableParts,
    /// A list box's text colour, its options' when not chosen.
    pub list_text_rgba: u32,
    /// An iframe's page and how it is shown.
    pub iframe: Option<Box<Iframe>>,
    /// The element's transitions and animations, and the opacity an animation moves (the C# `Transitions`,
    /// `Animations`, `AnimatedOpacity`).
    /// Its transformation's functions (`transform`, `translate`, `rotate`, `scale` and `transform-origin`), when it
    /// has one: a transition of it interpolates them as Blink does (a chevron turned about its centre stays there), not
    /// its matrix.
    pub transform_source: Option<Box<crate::compiler::transform::TransformSource>>,
    /// What it is to the depth of those it holds, and its back (record DEPTH).
    pub depth: Option<Box<Depth>>,
    /// How it snaps what it scrolls, or is snapped to (record SCROLL_SNAP).
    pub snap: Option<Box<ScrollSnap>>,
    pub motion: Option<Box<NodeMotion>>,
    /// An element drawn as one picture faded as a whole (CSS's group opacity: its opacity under 1, or moved by an
    /// animation): its own opacity, everything inside it compiled unfaded (the C# `LilyNode.GroupOpacity`).
    pub group_opacity: Option<f64>,
    /// An element's filter's colour functions as one matrix: drawn as a layer through it, a stacking context (the C#
    /// `LilyNode.Filter`); its opacity() is in `group_opacity`.
    pub filter: Option<crate::filter::NodeFilter>,
    /// An element's clip-path shape (CSS Masking 1 §3; not one that leaves nothing): drawn, with all it holds, as one
    /// picture through the shape's coverage in its border box, a stacking context (the C# `LilyNode.ClipPath`).
    pub clip_path: Option<Box<crate::clip_path::ClipPath>>,
    /// An element's border-shape of one shape (CSS Borders 4 §7): its background and what it holds drawn through the
    /// shape and its stroke, its border the stroke (BORDER_SHAPE), its border radii ignored; a stacking context.
    pub border_shape: Option<Box<crate::clip_path::BorderShape>>,
    /// The rules in its gaps (GAP_RULES), but plain ones between columns, which are the core's.
    pub gap_rules: Option<Box<crate::gap_rules::GapRules>>,
    /// Its anchor positioning (ANCHOR), which the host resolves once the page is laid out.
    pub anchor: Option<Box<crate::anchor::AnchorSpec>>,
    /// An element's backdrop-filter (Filter Effects 2 §3): what is under its border box drawn through it first, in its
    /// layer, a stacking context (the C# `LilyNode.Backdrop`).
    pub backdrop: Option<Box<Backdrop>>,
    /// A box of the top layer (CSS Positioned Layout 4 §5.1: a modal dialog, an open popover, their `::backdrop`): its
    /// place among them, twice the order its element was opened in, one more for the element than for its backdrop; 0
    /// for the others. `Tree::placed` puts it, whatever holds it here, last under the page's top.
    pub top_layer: u32,
    /// Whether it has a `view-transition-name`: a view transition of the page shows it apart (`LiveStates::view_transitions`).
    pub transitions: bool,
    /// Of a box that shows a view transition's picture: its size there and its place, as a background's (`object_fit`).
    pub fit: Option<Box<(String, String)>>,
    /// An element's mix-blend-mode: 0 normal, else the bundle's BLEND byte; drawn, with all it holds, as one picture
    /// blended with what is under it, a stacking context (the C# `LilyNode.Blend`).
    pub blend: u8,
    /// A box that scrolls: the bars its style gives it (CSS Scrollbars 1's scrollbar-width and scrollbar-color, or
    /// `::-webkit-scrollbar`), the host's to draw (bundle prop SCROLLBAR); None, the platform's.
    pub scrollbar: Option<Box<crate::computed::CompiledScrollbar>>,
    /// text-overflow: ellipsis on a block container that clips its overflow (CSS Overflow 4 §4): on each of its lines, the
    /// text past its content edge hidden and an ellipsis drawn after what still fits (the C# `LilyNode.TextOverflowEllipsis`).
    pub text_overflow: bool,
    /// How far its background (colour and images) reaches (background-clip, its bottom layer's): its border box (0),
    /// inside its border (1), inside its padding (2); the C# `LilyBackgroundClip`.
    pub background_clip: u8,
    /// A MathML box's layout (MathML Core, document ABI 42): its kind and distances in points, which the core lays it
    /// out by (a `display: math` box, or an `mtable`'s inline table); None for any other node (the C# `MathLayout`).
    pub math: Option<Box<crate::ui::UiMath>>,
}

/// What a box declares of scroll snapping (CSS Scroll Snap 1): of what it scrolls, and of itself in what scrolls it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollSnap {
    /// scroll-snap-type's axes, x then y, and whether it is mandatory (else by proximity).
    pub axes: [bool; 2],
    pub mandatory: bool,
    /// scroll-snap-align: along the block axis, then the inline one (whose writing mode: the host knows by its size).
    pub align: [SnapAlign; 2],
    /// scroll-snap-stop: always.
    pub always: bool,
    /// scroll-padding (pixels and a percentage of the scrollport; auto: 0) and scroll-margin, left, top, right, bottom.
    pub padding: [[f64; 2]; 4],
    pub margin: [f64; 4],
}

impl Default for ScrollSnap {
    fn default() -> Self {
        Self {
            axes: [false; 2],
            mandatory: false,
            align: [SnapAlign::None; 2],
            always: false,
            padding: [[0.0; 2]; 4],
            margin: [0.0; 4],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum SnapAlign {
    #[default]
    None = 0,
    Start = 1,
    End = 2,
    Center = 3,
}

/// What a box says of depth beside its transformation (CSS Transforms 2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Depth {
    /// transform-style: preserve-3d, as used: those it holds are in its 3D rendering context.
    pub preserves: bool,
    /// backface-visibility: hidden.
    pub hides_back: bool,
    /// How far from the page the eye that sees those it holds is, None: they are seen from no point.
    pub perspective: Option<f64>,
    /// Where on its border box that eye faces (perspective-origin).
    pub origin: (crate::compiler::transform::Length, crate::compiler::transform::Length),
}

/// What moves an element's values over time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeMotion {
    /// Its transitions (CSS Transitions 1), from its computed `transition-*` lists; None for none.
    pub transitions: Option<Vec<crate::motion::TransitionSpec>>,
    /// Its animations (CSS Animations 1), its keyframes as its values; None for none.
    pub animations: Option<Vec<crate::motion::Animation>>,
    /// An element whose opacity an animation moves: its own opacity, the element compiled at opacity 1.
    pub animated_opacity: Option<f64>,
}

/// What a `display: contents` box has to do with a table around it: the anonymous boxes CSS puts around a table's parts
/// out of place hold those of several such boxes together, so that the parts stand beside the box, in its parent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableParts {
    #[default]
    None,
    /// Some of its children, through boxes like it, are parts of a table.
    Held,
    /// They are its parent's children now, after it, and it has none.
    Moved,
}

/// `Node::visibility`'s values (record VISIBILITY).
pub const VISIBLE: u8 = 0;
pub const HIDDEN: u8 = 1;
pub const COLLAPSE: u8 = 2;

/// A computed visibility as `Node::visibility` gives it.
pub fn visibility_code(visible: bool, collapsed: bool) -> u8 {
    if visible { VISIBLE } else if collapsed { COLLAPSE } else { HIDDEN }
}

impl Rare {
    /// Every member at its first value: a node with none of them.
    pub const NONE: Rare = Rare {
        field: None,
        tab_index: None,
        outline: None,
        multicol: None,
        shape: None,
        grid: None,
        grid_placement: None,
        media: None,
        border_sides: None,
        border_image: None,
        corner_radius: 0.0,
        image: None,
        background: None,
        mask: None,
        options: None,
        selected_index: 0,
        checked: false,
        disabled: false,
        radio_name: None,
        label_for: None,
        date_input: None,
        shadows: None,
        radii_percent: None,
        radii_y_percent: None,
        radii_math: None,
        hover_rgba: 0,
        pressed_rgba: 0,
        counter: None,
        label: None,
        href: None,
        app_region: 0,
        page_look: false,
        control_accent: None,
        control_dark: false,
        mixed: false,
        z_index: None,
        natural: None,
        gauge: None,
        multiple: false,
        table_parts: TableParts::None,
        list_text_rgba: 0,
        iframe: None,
        transform_source: None,
        depth: None,
        snap: None,
        motion: None,
        group_opacity: None,
        filter: None,
        clip_path: None,
        border_shape: None,
        gap_rules: None,
        anchor: None,
        backdrop: None,
        top_layer: 0,
        transitions: false,
        fit: None,
        blend: 0,
        scrollbar: None,
        text_overflow: false,
        background_clip: BACKGROUND_CLIP_BORDER_BOX,
        math: None,
    };
}

impl OrNone for Rare {
    fn none() -> &'static Rare {
        // SAFETY: every member is empty, a number or a flag.
        static NONE: Always<Rare> = unsafe { Always::new(Rare::NONE) };
        NONE.get()
    }
}

impl std::ops::Deref for Node {
    type Target = Rare;
    fn deref(&self) -> &Rare {
        self.rare.get()
    }
}

impl std::ops::DerefMut for Node {
    /// (A box made for a node without one: `Node::tidy` lets go of those that say nothing.)
    fn deref_mut(&mut self) -> &mut Rare {
        self.rare.get_mut()
    }
}

impl Node {
    /// A box.
    pub fn new(style: UiStyle) -> Node {
        Node {
            style: style.into(),
            text: None,
            text_style: SharedText::default(),
            strut: None,
            cursor: Cursor::auto(),
            children: Vec::new(),
            parent: None,
            name: None,
            tag: None,
            selection_rgba: 0,
            selection_text_rgba: 0,
            visibility: [VISIBLE; 2],
            control: Control::None,
            line_break: false,
            line_height_fixed: false,
            click: false,
            fixed: false,
            selectable: true,
            no_pointer: false,
            buried: false,
            rare: Apart(None),
        }
    }

    /// A text leaf.
    pub fn text(text: &str, text_style: TextStyle, style: Option<UiStyle>) -> Node {
        let mut n = Node::new(style.unwrap_or_else(UiStyle::initial));
        n.text = Some(text.to_string());
        n.text_style = text_style.into();
        n
    }

    /// Lets go of a box of rare members that says nothing (each built node writes them all, most at their first value).
    pub fn tidy(&mut self) {
        self.rare.tidy();
    }

    pub fn is_clickable(&self) -> bool {
        self.click || self.counter.is_some() || self.href.is_some()
    }

    pub fn is_focusable(&self) -> bool {
        self.is_clickable() || self.field.as_ref().is_some_and(|f| !f.disabled) || self.control == Control::Button || self.tab_index.is_some()
    }

    pub fn is_interactive(&self) -> bool {
        self.hover_rgba != 0
            || self.pressed_rgba != 0
            || self.is_clickable()
            || self.field.is_some()
            || self.control != Control::None
            || self.tag.as_deref() == Some("label")
    }
}

/// background-clip: border-box (the initial value), padding-box, content-box (the C# `LilyBackgroundClip`).
/// `app-region: drag` (`Node::app_region`).
pub const APP_REGION_DRAG: u8 = 1;
/// `app-region: no-drag`.
pub const APP_REGION_NO_DRAG: u8 = 2;

pub const BACKGROUND_CLIP_BORDER_BOX: u8 = 0;
pub const BACKGROUND_CLIP_PADDING_BOX: u8 = 1;
pub const BACKGROUND_CLIP_CONTENT_BOX: u8 = 2;
/// Its text (background-clip: text, 3fd9d1de): seen only through the glyphs of its text and its descendants'.
pub const BACKGROUND_CLIP_TEXT: u8 = 3;
/// What its border covers (CSS Backgrounds 4, border-area): its widths and lines, whatever their colours.
pub const BACKGROUND_CLIP_BORDER_AREA: u8 = 4;

/// The nodes a compilation makes.
/// Corners as a node keeps them (`Node::radii_percent`): None for none.
pub fn boxed_corners(corners: UiCorners) -> Option<Box<UiCorners>> {
    (corners != UiCorners::default()).then(|| Box::new(corners))
}

/// A node's corners (`Node::radii_percent`), none as zeros.
pub fn corners_of(corners: &Option<Box<UiCorners>>) -> UiCorners {
    corners.as_deref().copied().unwrap_or_default()
}

#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
}

impl std::ops::Index<NodeId> for Tree {
    type Output = Node;
    fn index(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }
}

impl std::ops::IndexMut<NodeId> for Tree {
    fn index_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id]
    }
}

impl Tree {
    /// Each node's style is the first equal one's, numbers compared as numbers (0 and -0 are equal): one copy for the
    /// nodes that have it. The C# compiler shares equal styles so while it compiles a page (`LilyNode.SharingStyles`, by
    /// .NET's equality): a node whose style differs from an earlier one's only by a zero's sign carries the earlier
    /// one's (`margin-left: -0.00px` after `+00px`).
    pub fn share_equal_styles(&mut self) {
        let hashing = StyleHashing::default();
        // By the hash of their bytes once every zero is positive: those bytes, and the first style that has them.
        let mut first: HashMap<u64, Vec<(Box<UiStyle>, SharedStyle)>> = HashMap::new();
        for node in &mut self.nodes {
            let mut key = *node.style;
            key.zeroes_positive();
            let same = first.entry(hashing.hash_one(key.as_bytes())).or_default();
            match same.iter().find(|(known, _)| known.as_bytes() == key.as_bytes()) {
                Some((_, style)) => node.style = style.clone(),
                None => same.push((Box::new(key), node.style.clone())),
            }
        }
    }

    /// One copy of each distinct style (in `table`), shared by the nodes that have it, and child lists no longer than
    /// their children (a page kept for its states: 28,000 nodes of wikipedia-earth have a few hundred styles).
    pub fn intern_styles(&mut self, table: &mut Styles) {
        for node in &mut self.nodes {
            node.style = node.style.interned(table);
            node.children.shrink_to_fit();
            node.tidy();
        }
        self.nodes.shrink_to_fit();
    }

    /// The styles no other node shares (each node a pass built has its own, 976 bytes) shared as `intern_styles` shares
    /// them; the ones already shared kept. A script that built a page of 57,000 nodes after its first compile left 26 MB
    /// of copies of a few hundred styles.
    pub fn intern_unshared(&mut self) {
        let mut table = Styles::default();
        for node in &mut self.nodes {
            if Rc::strong_count(&node.style.0) == 1 {
                node.style = node.style.interned(&mut table);
            }
            node.text_style.share();
            node.tidy();
        }
    }

    pub fn add_node(&mut self, mut node: Node) -> NodeId {
        node.tidy();
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    /// Appends `children` to `parent` (each without a parent yet).
    pub fn add(&mut self, parent: NodeId, children: &[NodeId]) {
        for &c in children {
            debug_assert!(self.nodes[c].parent.is_none(), "a node has one parent");
            self.nodes[c].parent = Some(parent);
            self.nodes[parent].children.push(c);
        }
    }

    /// The nodes the core and the host are handed, in pre-order from `root`: the tree's, those of the top layer taken
    /// out of what holds them and put last under `root`, in their order. So nothing around them in the document clips,
    /// moves, fades or covers them (Blink's boxes of the top layer are the LayoutView's children).
    pub fn placed(&self, root: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut top: Vec<NodeId> = Vec::new();
        self.walk_placed(root, &mut out, &mut top);
        let (mut next, mut layers) = (0, Vec::new());
        while let Some(&n) = top.get(next) {
            let mut layer = Vec::new();
            self.walk_placed(n, &mut layer, &mut top);
            layers.push((self[n].top_layer, layer));
            next += 1;
        }
        layers.sort_by_key(|l| l.0);
        out.extend(layers.into_iter().flat_map(|l| l.1));
        out
    }

    /// `from` and what stays under it, in pre-order; those of the top layer it holds, to be walked apart, into `top`.
    fn walk_placed(&self, from: NodeId, out: &mut Vec<NodeId>, top: &mut Vec<NodeId>) {
        // Each with whether something above it is display: none, whose content is in no layer.
        let mut stack = vec![(from, false)];
        while let Some((n, hidden)) = stack.pop() {
            if n != from && !hidden && self[n].top_layer != 0 {
                top.push(n);
                continue;
            }
            out.push(n);
            let hidden = hidden || self[n].style.display == crate::ui::UiDisplay::None;
            stack.extend(self[n].children.iter().rev().map(|&c| (c, hidden)));
        }
    }

    /// Whether `placed` puts the node under the page's top: one of the top layer, under no display: none.
    pub fn in_top_layer(&self, id: NodeId) -> bool {
        self[id].top_layer != 0 && {
            let mut at = self[id].parent;
            while let Some(p) = at {
                if self[p].style.display == crate::ui::UiDisplay::None {
                    return false;
                }
                at = self[p].parent;
            }
            true
        }
    }

    /// The node a node is under as `placed` puts them.
    pub fn placed_parent(&self, id: NodeId) -> Option<NodeId> {
        let mut parent = self[id].parent?;
        if self.in_top_layer(id) {
            while let Some(p) = self[parent].parent {
                parent = p;
            }
        }
        Some(parent)
    }

    /// This node and every node under it, in pre-order.
    pub fn descendants_and_self(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            out.push(n);
            for &c in self.nodes[n].children.iter().rev() {
                stack.push(c);
            }
        }
        out
    }
}
