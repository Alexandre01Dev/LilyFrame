//! The display list: what a renderer draws for the committed document, in painter order.
//!
//! Boxes are painted in CSS 2 Appendix E's stacking order, which hit-testing follows backwards. A stacking context is
//! the root, a positioned box (`position` other than static) or a flex item with an integer `z-index`, or a fixed,
//! sticky or transformed box, or one whose style marks it as a context (document ABI 45: `isolation`, opacity, a
//! filter, as the host's compiler finds them), whatever its `z-index` (0 for auto). Within one, in this order:
//!
//! 1. its own box;
//! 2. the stacking contexts it holds with a negative `z-index`, from the lowest, in tree order for equal ones;
//! 3. its in-flow boxes that are not positioned, in tree order, each with the in-flow boxes inside it;
//! 4. its positioned boxes with `z-index` auto, and its contexts with `z-index: 0`, in tree order: a positioned box
//!    paints its own box and the in-flow boxes inside it there, and the positioned boxes inside it follow;
//! 5. its contexts with a positive `z-index`, from the lowest.
//!
//! Outlines (document ABI 43, `Outline` for a node whose style has one) go where Chromium paints them
//! (`PaintLayerPainter`): a box painted atomically (a float, an atomic inline, a flex or grid item: CSS 2 Appendix E,
//! Flexbox §5.4) gives the outlines of the in-flow boxes inside it, then its own, right after what is painted inside
//! it; the other in-flow boxes' come after step 3, in tree order, then the context's own (or a positioned box's, after
//! the in-flow boxes inside it), before step 4. Each is clipped by its ancestors' clips, never by its own.
//!
//! An inline box of a block's lines that is positioned, or a stacking context, is painted there too: its background, its
//! borders and its text are set with the lines, kept apart, and drawn in its turn (`UiDocument::paint_sorted_runs`).
//!
//! "Its" boxes are those inside it that are not inside a stacking context it holds, which paints its own. When every
//! box is positioned (the core's initial `position` is relative) or none is, and no `z-index` is set, this is tree
//! (pre)order. Floats and inline content do not exist yet, and a flex item is painted as an in-flow box, not as an
//! atomic inline-block. A box's own commands:
//!
//! 1. `Fill`, its background, when it is visible (nonzero alpha) and its box is not empty;
//! 2. `Border`, when a border width is positive and the border color visible;
//! 3. `PushClip`, its padding box, when its overflow is not `visible` and it has something inside to clip;
//! 4. its content: one `Text` per line of a text leaf (its glyphs in the glyph list), or `Content` for a leaf the host
//!    measured and draws itself (an image);
//! 5. what is painted inside it, then `PopClip` if it pushed one.
//!
//! Clips go by the tree: a box painted away from its ancestors (a positioned box after the in-flow boxes, a context in
//! its layer) is clipped by every one of them whose overflow clips, pushed again around it (only when something there
//! is painted). The scene (`last_scene_commands`) stays in tree order.
//!
//! A node with `display: none` paints nothing, nor does anything inside it; a clip with an empty padding box hides
//! everything inside, which is then not emitted, but the fixed boxes, which are out of it. Corner radii are those of the
//! border box, elliptical (document ABI 45), scaled down together when adjacent radii overlap (CSS); a clip's radii are
//! the inner ones, each horizontal radius less its side's border, each vertical one less its top's or bottom's (CSS
//! Backgrounds 3 §5.2).
//!
//! The renderer recomputes nothing: rectangles are absolute, text is broken into lines and each glyph placed. Reading
//! the list allocates nothing; see [`UiDocument::paint`].
#![forbid(unsafe_code)]

pub(crate) mod runs;
mod stretches;

pub(crate) use stretches::Stretches;
#[cfg(test)]
pub(crate) use stretches::AsInAProgram;
use stretches::Turn as StretchTurn;

use super::parts::Part;
use super::space::{Around, Map4, Space};
use super::{Corners, NodeId, Radii, Rect, Slot, Style, UiDocument};
#[cfg(test)]
use crate::flex::Overflow;
use crate::flex::pass::frame::{Frame as LineFrame, logical_edges};
use crate::flex::pass::inline_run::{InlineKind, LineMode, kind_of};
use crate::flex::{Display, Edges, Position, contain};
use crate::inline::{self, Breaker, Em, Item, Run, Sink};
use crate::layout::{MAX_COORDINATE, MAX_DEPTH};
use crate::text::{self, Font, LineSink, TextAlign};

/// An absolute rectangle, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PaintRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl PaintRect {
    fn is_empty(&self) -> bool {
        !(self.width > 0.0 && self.height > 0.0)
    }
}

/// One display-list command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaintCommand {
    /// Fill `rect` (a border box) with `rgba`, its corners rounded by `radii`.
    Fill {
        node: NodeId,
        rect: PaintRect,
        radii: Radii,
        rgba: u32,
    },
    /// Stroke the border of `rect` (a border box): the band between its edges and the edges moved in by `widths`,
    /// with `rgba`, the outer corners rounded by `radii` (the inner curves follow from them, as in CSS).
    Border {
        node: NodeId,
        rect: PaintRect,
        radii: Radii,
        widths: Edges,
        rgba: u32,
    },
    /// One line of a text leaf: `line` is its line box, `baseline` the absolute y its glyphs sit on, and its glyphs
    /// are `glyph_count` entries of the glyph list from `first_glyph`, in `font` (a document font) at `font_size`.
    Text {
        node: NodeId,
        line: PaintRect,
        baseline: f64,
        font: u32,
        font_size: f64,
        rgba: u32,
        first_glyph: u32,
        glyph_count: u32,
    },
    /// A measured leaf the host draws itself: `key` names its content and `rect` is its content box.
    Content {
        node: NodeId,
        rect: PaintRect,
        key: u64,
    },
    /// Clip what follows, until the matching `PopClip`, to `rect` (a padding box) with `radii`, within the clips
    /// already pushed.
    PushClip {
        node: NodeId,
        rect: PaintRect,
        radii: Radii,
    },
    /// Draw what follows, until the matching `PopTransform`, through `matrix` (document ABI 37): `[a, b, c, d, e, f]`
    /// with `x' = a x + c y + e`, `y' = b x + d y + f`, from the commands' coordinates to where they are drawn (within
    /// the transformations already pushed). A box rotated, skewed or flipped: its commands and those inside it come as
    /// laid out, the transformation (with its ancestors' scroll offsets and axis-aligned transformations) here.
    PushTransform { node: NodeId, matrix: [f64; 6] },
    /// Draw what follows, until the matching `PopTransform`, on a plane seen in depth (document ABI 52, `space`): `map`'s
    /// rows x, y, z and w of a point (x, y, 1) of the commands, measured from `from`; the point is drawn at x / w, y / w
    /// where w is positive, and not where it is not, and of two points drawn at one place the one with the greater z / w is
    /// the nearer. `inside`: in the 3D rendering context of the plane it comes in; its map holds those of the planes around
    /// it up to the context's first box, and the planes of a context are to be drawn from the farthest to the nearest.
    PushPlane { node: NodeId, map: [[f64; 3]; 4], from: (f64, f64), inside: bool },
    /// End the transformation or the plane `node` pushed.
    PopTransform { node: NodeId },
    /// End the clip `node` pushed.
    PopClip { node: NodeId },
    /// `node`'s outline (document ABI 43): `rect` is its border box, around which the host draws the ring (its width,
    /// style, colour and offset are the host's), where Chromium paints it in the stacking order.
    Outline { node: NodeId, rect: PaintRect },
    /// A rule between two columns of the multi-column container `node` (document ABI 44): `rect` is the rule, `rgba`
    /// its colour, `style` its `column-rule-style` (`flex::column_rule`), which the host draws as one side of a border.
    ColumnRule {
        node: NodeId,
        rect: PaintRect,
        rgba: u32,
        style: u32,
    },
}

/// A glyph of a `Text` command: a character drawn with its origin at (`x`, the line's baseline).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintGlyph {
    pub character: char,
    pub x: f64,
    /// It stands upright on a vertical line, whose text the command's matrix lays on its side: `x` is where its cell starts.
    pub upright: bool,
}

/// Receives the display list. Glyphs are numbered in the order they arrive, from 0; a `Text` command arrives after
/// its glyphs.
pub trait PaintSink {
    fn command(&mut self, command: PaintCommand);
    fn glyph(&mut self, glyph: PaintGlyph);
}

/// What a display list holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaintCounts {
    pub commands: usize,
    pub glyphs: usize,
    /// The deepest clip nesting.
    pub clip_depth: usize,
    /// The list asks for more commands than the document's budget ([`UiDocument::command_budget`]): it is refused.
    /// The walk stops there: `commands` and `glyphs` are what it had asked for when it stopped (past the budget),
    /// the sink was given the commands within it only, and they are not a display list.
    pub over_budget: bool,
}

/// How far a slot's subtree reaches, top and bottom, where its parent lays it out (nothing in it: +inf, -inf): what
/// cannot show is passed over without walking it (`Painter::out_of_band`, `Painter::unseen`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Extent {
    /// Its own box with its in-flow content's.
    flow: (f64, f64),
    /// All that is in it, as far as it is known (`everywhere`).
    whole: (f64, f64),
    /// It holds a box painted out of the flow (positioned, or a stacking context), itself not counted.
    layered: bool,
    /// It has, or holds, an outline.
    outlined: bool,
    /// It is, or holds, a fixed box: where that one is drawn, `whole` does not say.
    fixed: bool,
    /// So does a sticky box, or one turned, not inside a clip of its own.
    moved: bool,
    /// So does an absolute box whose containing block is above it: neither its clips nor its scroll are.
    loose: bool,
    /// It holds a stacking context of its own stacking context in another layer than 0 (`Painter::gather`).
    raised: bool,
    /// It is, or holds, a box of columns.
    columns: bool,
    /// There is a float among the boxes painted from it (`Painter::flow_from`): in the flow, in no box painted whole.
    floats: bool,
    /// How many nodes there are in it, itself counted.
    nodes: u32,
}

impl Default for Extent {
    fn default() -> Extent {
        let nowhere = (f64::INFINITY, f64::NEG_INFINITY);
        Extent { flow: nowhere, whole: nowhere, layered: false, outlined: false, fixed: false, moved: false, loose: false, raised: false, columns: false, floats: false, nodes: 1 }
    }
}

impl Extent {
    /// Something in it is drawn where `whole` does not say.
    fn everywhere(&self) -> bool {
        self.fixed || self.moved || self.loose
    }
}

/// Every slot's extent, for one scene and document revision, and what the display list may hold at them.
#[derive(Debug, Default)]
pub(crate) struct Extents {
    found_at: Option<(u64, u64)>,
    /// What was counted of the document's changes then (`changes::Changes`), and its root: from there, only what changed is
    /// found again. None when boxes were in columns or in depth: what a box is there may change with others.
    since: Option<(u32, Option<u32>)>,
    budget: CommandBudget,
    of: Vec<Extent>,
    /// The walk's own, kept so that a warm document finds them without allocating: a slot, whether what is in it is found, and
    /// whether the box around it changed itself.
    stack: Vec<(u32, bool, bool)>,
    /// Those of many children, by runs of them.
    runs: runs::Runs,
}

impl Extents {
    /// Whether there is a float among the boxes painted from a box, once it is one others are painted from.
    pub(super) fn holds_floats(&self, slot: u32) -> bool {
        self.of.get(slot as usize).is_some_and(|extent| extent.floats)
    }
}

/// What a display list may hold ([`UiDocument::command_budget`]): its `Text` commands against its text, every other
/// command against its nodes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommandBudget {
    /// Every command but `Text`: [`COMMANDS_PER_NODE`] for each live node and [`COMMANDS_PAST_NODES`].
    pub others: usize,
    /// `Text` commands, a line each: a byte of the live text leaves for each (a line holds a byte at least), and a
    /// line for each leaf (an empty one draws a line).
    pub text: usize,
}

/// The commands a display list may hold for each live node of its document ([`UiDocument::command_budget`]).
pub const COMMANDS_PER_NODE: usize = 32;
/// The commands a display list may hold past its nodes' and its text's.
pub const COMMANDS_PAST_NODES: usize = 4096;

/// A whole display list, for Rust callers and tests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayList {
    pub commands: Vec<PaintCommand>,
    pub glyphs: Vec<PaintGlyph>,
}

impl PaintSink for DisplayList {
    fn command(&mut self, command: PaintCommand) {
        self.commands.push(command);
    }

    fn glyph(&mut self, glyph: PaintGlyph) {
        self.glyphs.push(glyph);
    }
}

/// Where a node's subtree stands while its descendants are painted.
#[derive(Clone, Copy, Debug)]
struct Frame {
    slot: u32,
    clipped: bool,
    /// The containing block width of its in-flow children (its content box) and of its absolute children (its padding
    /// box), against which their percentage paddings resolve, as the layout resolved them.
    content_width: f64,
    padding_width: f64,
    /// Where its children are drawn from where they are laid out: its own scroll offset and its ancestors', and the
    /// transformations of its ancestors and its own; and where its own box is.
    inner: Map,
    outer: Map,
    /// It pushed a transformation (a rotated, skewed or flipped box): popped after what is inside it.
    pushed: bool,
    /// Its clip, if it has one, is closed while an absolute box below it, out of it, is painted (`Painter::escape`).
    closed: bool,
    /// It is, or is in, a box the host keeps on the screen as the page scrolls (fixed, sticky) or one drawn in a space of
    /// its own: where the page's scroll puts it is not known here, so all of it is painted (`Painter::outside`).
    held: bool,
    /// Where what is in it can show, top and bottom as drawn: within the clips it is in (`Painter::band_in`).
    band: (f64, f64),
    /// It is broken by the columns in a box drawn in parts: of what is in it, that in the part drawn now (`Painter::part`).
    parted: bool,
}

/// No clip: everything can show.
const EVERYWHERE: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);

/// How much further than its clip a box is painted: what it draws out of its extent (a shadow, a letter's tail, a
/// blur), and pictures a host makes ready before they scroll in.
const BAND_MARGIN: f64 = 256.0;

/// How the display list moves points from where they are laid out to where they are drawn: the scroll offsets of the
/// boxes they are inside and the axis-aligned transformations of those boxes (document ABI 37), as
/// `x' = sx x + tx`, `y' = sy y + ty`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Map {
    pub(super) sx: f64,
    pub(super) sy: f64,
    pub(super) tx: f64,
    pub(super) ty: f64,
    /// Of `tx` and `ty`, what came of settling the boxes on the way on whole device pixels (`UiDocument::settled`), in
    /// their own space: what the next one's place is counted with.
    pub(super) settled: (f64, f64),
}

impl Map {
    pub(super) const IDENTITY: Map = Map {
        sx: 1.0,
        sy: 1.0,
        tx: 0.0,
        ty: 0.0,
        settled: (0.0, 0.0),
    };

    /// What is inside a box scrolled by `(x, y)`: drawn that much up and left (in the box's own space).
    pub(super) fn scrolled(self, x: f64, y: f64) -> Map {
        Map {
            tx: self.tx - self.sx * x,
            ty: self.ty - self.sy * y,
            ..self
        }
    }

    /// A box's own transformation (`Transform::axis_map`), applied before this.
    pub(super) fn then(self, (sx, sy, tx, ty): (f64, f64, f64, f64)) -> Map {
        Map {
            sx: self.sx * sx,
            sy: self.sy * sy,
            tx: self.sx * tx + self.tx,
            ty: self.sy * ty + self.ty,
            settled: self.settled,
        }
    }

    pub(super) fn x(self, x: f64) -> f64 {
        self.sx * x + self.tx
    }

    pub(super) fn y(self, y: f64) -> f64 {
        self.sy * y + self.ty
    }

    fn rect(self, rect: PaintRect) -> PaintRect {
        PaintRect {
            x: self.x(rect.x),
            y: self.y(rect.y),
            width: rect.width * self.sx,
            height: rect.height * self.sy,
        }
    }

    /// Corners scaled with the box: each axis's radii by that axis's scale (elliptical corners, document ABI 45), by
    /// its size when the axis is flipped: a radius is never negative (the audit of document ABI 45, F4: `scale(-1, 1)`
    /// gave negative horizontal radii).
    pub(super) fn corners(self, radii: Radii) -> Radii {
        let scale = |corners: Corners, s: f64| Corners {
            top_left: corners.top_left * s,
            top_right: corners.top_right * s,
            bottom_right: corners.bottom_right * s,
            bottom_left: corners.bottom_left * s,
        };
        Radii { x: scale(radii.x, self.sx.abs()), y: scale(radii.y, self.sy.abs()) }
    }

    fn edges(self, edges: Edges) -> Edges {
        Edges {
            left: edges.left * self.sx,
            top: edges.top * self.sy,
            right: edges.right * self.sx,
            bottom: edges.bottom * self.sy,
        }
    }
}

const NO_FRAME: Frame = Frame {
    slot: 0,
    clipped: false,
    content_width: 0.0,
    padding_width: 0.0,
    inner: Map::IDENTITY,
    outer: Map::IDENTITY,
    pushed: false,
    held: false,
    band: EVERYWHERE,
    closed: false,
    parted: false,
};

/// Counts what goes to the sink, moved by `shift` (the scroll offsets and transformations of the boxes it is inside).
/// The column rules a display list draws past one per live node: a page's frames are documents of their own, each with
/// this much, so a small one (the counter-check of ABI 44's audit: 1 000 `srcdoc` frames, each one container of
/// 65 535 columns filled by one cut block, asked 6.5e7 rules when it was 65 535) adds 256 at most. Columns a page means
/// to rule are far fewer than its nodes: a real multi-column container has tens of columns at most.
const RULES_PAST_NODES: usize = 256;

struct Counting<'a, S: PaintSink> {
    sink: &'a mut S,
    counts: PaintCounts,
    clips: usize,
    shift: Map,
    /// The commands the list may hold ([`UiDocument::command_budget`]), and its `Text` commands so far.
    budget: CommandBudget,
    texts: usize,
    /// The column rules the display list may still draw: the document's live nodes and [`RULES_PAST_NODES`], for the
    /// whole list. A container's columns are as many as its content fills, and since step 2a an empty block cut into
    /// 65 535 columns fills them alone: without this, 5 000 containers of one such block would draw 3e8 rules. Within it
    /// the display list stays as large as the document (audit of ABI 44, A1).
    rules: usize,
    /// The fragments whose background and border the display list may still draw (multicol step 2c): four for each
    /// of the document's live nodes and `FRAGMENTS_PAST_NODES`, for the whole list. A real box spans a few columns,
    /// as many as hold its content; an empty block cut into 131 070 columns would otherwise draw as many fills and
    /// borders, and 5 000 of them 1.3e9 (rule 6b). Past it, a box is drawn once, over the union of its fragments.
    fragments: usize,
    /// Of what is in a transformed box the columns broke, what is drawn now: the fragments and the lines in this part of it
    /// (`parts`); None: all.
    part: Option<Part>,
    /// How many times more the document may be gone through for parts after the first ones: [`PARTS_WORK`] shared out.
    passes: usize,
    /// The commands all but the first parts of a box may still add to the budget: each gives what it drew.
    parts_room: usize,
    /// What reached the sink since a block's runs began to be set (`UiDocument::paint_runs_cached`), to draw them
    /// again from the cache: None when nothing is being kept.
    tape: Option<Vec<Taped>>,
    /// What reached the sink of a stretch of the list being kept (`stretches`).
    stretch: Option<stretches::Tape>,
}

/// A command or glyph as it reached the sink (moved), kept for a block's runs (`CachedRuns`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Taped {
    Command(PaintCommand),
    Glyph(PaintGlyph),
}

/// A block container's inline runs as the painter last set them (`UiDocument::run_cache`): the commands and glyphs
/// they gave the sink, a `Text` command's first glyph counted from the runs' first. Drawn again while `key` holds: the
/// same layout of the block's subtree and a content box of the same size, wherever it is now (`CachedRuns::moved`; a
/// touched node in it drops it, `UiDocument::forget_runs`).
#[derive(Clone, Debug)]
pub(crate) struct CachedRuns {
    key: (super::LayoutIdentity, PaintRect, Map),
    tape: Vec<Taped>,
    /// What is not painted with the lines: each inline box with a layer of its own (`UiDocument::lifted`), and what is in
    /// it but in no other such box, as `tape` holds the rest.
    lifted: Vec<(u32, Vec<Taped>)>,
    /// False once something in the block changed (`UiDocument::forget_runs`): set again into the same tape, so that a
    /// paint in a steady state allocates nothing.
    pub(crate) valid: bool,
    /// Whether all of it moves with the block: not what a vertical block's lines are turned through, whose matrices
    /// hold their place.
    moves: bool,
}

impl CachedRuns {
    /// What moves the runs from where they were set to where the block is now; None when they are to be set again.
    fn moved(&self, (identity, content_box, shift): (super::LayoutIdentity, PaintRect, Map)) -> Option<Map> {
        let (of, was, from) = self.key;
        if !self.valid || of != identity || was.width != content_box.width || was.height != content_box.height || from.sx != shift.sx || from.sy != shift.sy {
            return None;
        }
        // (In one sum, so that a block that did not move gives nought.)
        let tx = shift.sx * (content_box.x - was.x) + (shift.tx - from.tx);
        let ty = shift.sy * (content_box.y - was.y) + (shift.ty - from.ty);
        ((tx, ty) == (0.0, 0.0) || self.moves).then_some(Map { tx, ty, ..Map::IDENTITY })
    }

    /// The layout of the block they are of.
    pub(super) fn laid_out(&mut self) -> &mut super::LayoutIdentity {
        &mut self.key.0
    }
}

/// The nodes and bytes of text a paint may go through again to draw transformed boxes part after part (`Counting::passes`):
/// a hundred thousand of them forty times. Past it, a box is drawn once, through the transformation about the whole of it.
const PARTS_WORK: usize = 1 << 22;
/// The commands a list may hold past its budget for transformed boxes drawn part after part: each part opens the clips and
/// pushes the transformations of what is in several of them again (`Counting::parts_room`).
const PARTS_COMMANDS: usize = 1 << 14;

/// The fragments a display list draws for each live node (`Counting::fragments`).
const FRAGMENTS_PER_NODE: usize = 4;
/// The fragments a display list draws past its nodes' (`Counting::fragments`): a few boxes cut into many columns.
const FRAGMENTS_PAST_NODES: usize = 256;

impl<S: PaintSink> Counting<'_, S> {
    /// What is laid out at `rect` is in another part than the one drawn now.
    fn elsewhere(&self, PaintRect { x, y, width, height }: PaintRect) -> bool {
        self.part.is_some_and(|part| !part.holds(super::Rect { x, y, width, height }))
    }

    fn command(&mut self, command: PaintCommand) {
        match command {
            PaintCommand::PushClip { .. } => {
                self.clips += 1;
                self.counts.clip_depth = self.counts.clip_depth.max(self.clips);
            }
            PaintCommand::PopClip { .. } => self.clips -= 1,
            _ => {}
        }
        // Refused already: nothing more is counted or given (the clips above are still followed, which the walk's
        // end closes), so the count of a refused list is its budget and one.
        if self.counts.over_budget {
            return;
        }
        self.counts.commands += 1;
        if matches!(command, PaintCommand::Text { .. }) {
            self.texts += 1;
        }
        let shift = self.shift;
        let command = if shift == Map::IDENTITY {
            command
        } else {
            match command {
                PaintCommand::Fill {
                    node,
                    rect,
                    radii,
                    rgba,
                } => PaintCommand::Fill {
                    node,
                    rect: shift.rect(rect),
                    radii: shift.corners(radii),
                    rgba,
                },
                PaintCommand::Border {
                    node,
                    rect,
                    radii,
                    widths,
                    rgba,
                } => PaintCommand::Border {
                    node,
                    rect: shift.rect(rect),
                    radii: shift.corners(radii),
                    widths: shift.edges(widths),
                    rgba,
                },
                PaintCommand::Text {
                    node,
                    line,
                    baseline,
                    font,
                    font_size,
                    rgba,
                    first_glyph,
                    glyph_count,
                } => PaintCommand::Text {
                    node,
                    line: shift.rect(line),
                    baseline: shift.y(baseline),
                    font,
                    // A scaled box's text is set at its drawn size (its glyphs are placed by the horizontal scale).
                    font_size: font_size * shift.sy,
                    rgba,
                    first_glyph,
                    glyph_count,
                },
                PaintCommand::Content { node, rect, key } => PaintCommand::Content {
                    node,
                    rect: shift.rect(rect),
                    key,
                },
                PaintCommand::PushClip { node, rect, radii } => PaintCommand::PushClip {
                    node,
                    rect: shift.rect(rect),
                    radii: shift.corners(radii),
                },
                PaintCommand::PopClip { node } => PaintCommand::PopClip { node },
                // Composed when it is emitted (see `Painter::paint_node`): not moved again.
                PaintCommand::PushTransform { node, matrix } => {
                    PaintCommand::PushTransform { node, matrix }
                }
                PaintCommand::PushPlane { .. } | PaintCommand::PopTransform { .. } => command,
                PaintCommand::Outline { node, rect } => PaintCommand::Outline {
                    node,
                    rect: shift.rect(rect),
                },
                PaintCommand::ColumnRule {
                    node,
                    rect,
                    rgba,
                    style,
                } => PaintCommand::ColumnRule {
                    node,
                    rect: shift.rect(rect),
                    rgba,
                    style,
                },
            }
        };
        // Past the budget the list is refused (`PaintCounts::over_budget`): the sink is given nothing more, and the
        // painter's walks stop (`Painter::stopped`). Text lines are held to the text, the rest to the nodes: text that
        // draws nothing (under `display: none`) buys no fills, clips or borders (the audit of the budget, finding 1).
        if self.counts.over_budget
            || self.texts > self.budget.text
            || self.counts.commands - self.texts > self.budget.others
        {
            self.counts.over_budget = true;
            return;
        }
        if let Some(tape) = self.tape.as_mut() {
            tape.push(Taped::Command(command));
        }
        if let Some(own) = self.stretch.as_mut() {
            own.commands.push(command);
        }
        self.sink.command(command);
    }

    fn glyph(&mut self, glyph: PaintGlyph) {
        self.counts.glyphs += 1;
        if self.counts.over_budget {
            return;
        }
        let glyph = PaintGlyph {
            x: self.shift.x(glyph.x),
            ..glyph
        };
        if let Some(tape) = self.tape.as_mut() {
            tape.push(Taped::Glyph(glyph));
        }
        if let Some(own) = self.stretch.as_mut() {
            own.glyphs.push(glyph);
        }
        self.sink.glyph(glyph);
    }
}

/// Draws again what was kept (`CachedRuns`), moved by `moved`: its glyphs counted from where the list is now.
fn replay<S: PaintSink>(tape: &[Taped], moved: Map, out: &mut Counting<'_, S>) {
    let (shift, base) = (out.shift, out.counts.glyphs as u32);
    out.shift = moved;
    for taped in tape {
        match *taped {
            Taped::Glyph(glyph) => out.glyph(glyph),
            Taped::Command(PaintCommand::Text { node, line, baseline, font, font_size, rgba, first_glyph, glyph_count }) => {
                out.command(PaintCommand::Text { node, line, baseline, font, font_size, rgba, first_glyph: first_glyph + base, glyph_count })
            }
            Taped::Command(command) => out.command(command),
        }
    }
    out.shift = shift;
}

/// The node a command draws.
fn drawn(command: &PaintCommand) -> NodeId {
    match *command {
        PaintCommand::Fill { node, .. }
        | PaintCommand::Border { node, .. }
        | PaintCommand::Text { node, .. }
        | PaintCommand::Content { node, .. }
        | PaintCommand::PushClip { node, .. }
        | PaintCommand::PopClip { node }
        | PaintCommand::PushTransform { node, .. }
        | PaintCommand::PushPlane { node, .. }
        | PaintCommand::PopTransform { node }
        | PaintCommand::Outline { node, .. }
        | PaintCommand::ColumnRule { node, .. } => node,
    }
}

/// Takes a list that is only kept (`Counting::tape`).
struct Nowhere;

impl PaintSink for Nowhere {
    fn command(&mut self, _command: PaintCommand) {}
    fn glyph(&mut self, _glyph: PaintGlyph) {}
}

/// Sets a text leaf's lines into `Text` commands and glyphs.
struct Lines<'a, 'b, S: PaintSink> {
    out: &'a mut Counting<'b, S>,
    node: NodeId,
    content: PaintRect,
    line_height: f64,
    baseline: f64,
    font: u32,
    font_size: f64,
    rgba: u32,
    line: usize,
    first_glyph: usize,
}

impl<S: PaintSink> LineSink for Lines<'_, '_, S> {
    fn glyph(&mut self, character: char, x: f64) {
        self.out.glyph(PaintGlyph {
            character,
            x: self.content.x + x,
            upright: false,
        });
    }

    fn end_line(&mut self, x: f64, width: f64) {
        let top = self.content.y + self.line as f64 * self.line_height;
        let glyphs = self.out.counts.glyphs;
        self.out.command(PaintCommand::Text {
            node: self.node,
            line: PaintRect {
                x: self.content.x + x,
                y: top,
                width,
                height: self.line_height,
            },
            baseline: top + self.baseline,
            font: self.font,
            font_size: self.font_size,
            rgba: self.rgba,
            first_glyph: saturate(self.first_glyph),
            glyph_count: saturate(glyphs - self.first_glyph),
        });
        self.line += 1;
        self.first_glyph = glyphs;
    }
}

fn saturate(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn visible(rgba: u32) -> bool {
    rgba & 0xff != 0
}

/// CSS's corner overlap rule (CSS Backgrounds 3 §5.5): when the radii on a side add up to more than the side (the
/// horizontal ones along the top and the bottom, the vertical ones along the left and the right), every radius is
/// scaled by the smallest such ratio.
pub(super) fn clamped(radii: Radii, rect: PaintRect) -> Radii {
    let mut factor: f64 = 1.0;
    let mut limit = |length: f64, first: f64, second: f64| {
        let sum = first + second;
        if sum > 0.0 {
            factor = factor.min(length / sum);
        }
    };
    let (x, y) = (radii.x, radii.y);
    limit(rect.width, x.top_left, x.top_right);
    limit(rect.width, x.bottom_left, x.bottom_right);
    limit(rect.height, y.top_left, y.bottom_left);
    limit(rect.height, y.top_right, y.bottom_right);
    if factor >= 1.0 {
        return radii;
    }
    let factor = factor.max(0.0);
    let scale = |corners: Corners| Corners {
        top_left: corners.top_left * factor,
        top_right: corners.top_right * factor,
        bottom_right: corners.bottom_right * factor,
        bottom_left: corners.bottom_left * factor,
    };
    Radii { x: scale(x), y: scale(y) }
}

/// The radii of the padding box (CSS Backgrounds 3 §5.2): each horizontal radius less its side's border, each vertical
/// one less its top's or bottom's, never negative (a corner left with 0 on one axis is square).
pub(super) fn inner(radii: Radii, border: Edges) -> Radii {
    let less = |radius: f64, width: f64| (radius - width).max(0.0);
    let (x, y) = (radii.x, radii.y);
    Radii {
        x: Corners {
            top_left: less(x.top_left, border.left),
            top_right: less(x.top_right, border.right),
            bottom_right: less(x.bottom_right, border.right),
            bottom_left: less(x.bottom_left, border.left),
        },
        y: Corners {
            top_left: less(y.top_left, border.top),
            top_right: less(y.top_right, border.top),
            bottom_right: less(y.bottom_right, border.bottom),
            bottom_left: less(y.bottom_left, border.bottom),
        },
    }
}

impl UiDocument {
    /// Write the committed document's display list into `sink`, allocating nothing, and count it.
    /// Paints from now on only the in-flow boxes some of whose in-flow content is in the band from `top` to `bottom`
    /// of the page's space (a window's view of a long page, and a margin), or everything (None). A box is left out with
    /// all it holds, whatever layer it is painted in, when nothing of it reaches the band: not one that is or holds a
    /// fixed or a sticky box (YouTube's cookies, a fixed dialog, lost their text once the page was scrolled) or a turned
    /// one. A box that clips its content vertically bounds it, and with a band what it has scrolled out of its clip is
    /// left out too (a chat's members, 300 rows painted again at each frame of a scroll for the 20 that show). A page of
    /// 60,000 rows painted every one of them, its glyphs and their commands kept and walked at each frame.
    pub fn set_paint_window(&self, window: Option<(f64, f64)>) {
        self.paint_window.set(window.filter(|(top, bottom)| top <= bottom));
    }

    /// The device pixels a point covers (1 at first), for the boxes painted from a whole one (`settled`).
    pub fn set_paint_scale(&self, scale: f64) {
        if scale.is_finite() && scale > 0.0 {
            self.paint_scale.set(scale);
        }
    }

    /// How much further than where it is laid out `slot` is painted, with all that is in it: `by`, what those it is in
    /// were moved by, and for a box that settles (`flex::Style::settles`) what takes its corner so moved to the nearest device
    /// pixel, a half down the page, as `draw::snap` rounds a box's edges in the host. Chromium does so where it paints a
    /// box apart (its paint offset's translation): the fraction of the box's place is dropped for its contents, whose own
    /// fractions then round from a whole pixel. Measured in Edge 159, at scales 1 and 2 (paint/tests/settled.rs): paint
    /// containment, content-visibility, and `will-change` naming transform, rotate, scale, perspective or transform-style,
    /// one in another each rounding again; not `translate`, a transformation, a scroll, a layer or a fixed box.
    pub(super) fn settled(&self, slot: u32, by: (f64, f64)) -> (f64, f64) {
        if self.settling == 0 || !super::settles(&self.styles[slot as usize]) {
            return by;
        }
        let Some(rect) = self.slots[slot as usize].node.and_then(|node| node.rect) else {
            return by;
        };
        let scale = self.paint_scale.get();
        let whole = |v: f64| f64::from(((v as f32) * scale as f32 + 0.5).floor()) / scale;
        (whole(rect.x + by.0) - rect.x, whole(rect.y + by.1) - rect.y)
    }

    /// `map`, what is around `slot`, moved by what settles it (`settled`).
    fn settled_map(&self, slot: u32, map: Map) -> Map {
        if self.settling == 0 {
            return map;
        }
        let settled = self.settled(slot, map.settled);
        let (x, y) = (settled.0 - map.settled.0, settled.1 - map.settled.1);
        Map { settled, ..map.scrolled(-x, -y) }
    }

    /// Each slot's extent (`Extent`), found again when the scene or the document changed since.
    pub(crate) fn extents(&self) -> std::cell::Ref<'_, Extents> {
        let stands = {
            let kept = self.extents.borrow();
            kept.found_at == Some((self.scene_revision, self.document_revision))
        };
        if !stands {
            self.find_extents(&mut self.extents.borrow_mut());
        }
        self.extents.borrow()
    }

    #[inline(never)]
    fn find_extents(&self, extents: &mut Extents) {
        // (In depth, a box's place is not its own matter alone. Nor in columns, but only a layout takes it elsewhere there: a
        // turned box laid nothing out, and an article with its references in columns was gone through whole at each frame of it.)
        let plain = self.space().is_none();
        let stands = |since: u32| plain && (self.multicols == 0 || !self.changes.laid_out_since(since));
        let since = extents.since.filter(|&(since, root)| stands(since) && root == self.root && extents.of.len() <= self.slots.len()).map(|(since, _)| since);
        self.find_extents_since(extents, since);
        #[cfg(test)]
        if since.is_some() && stretches::VERIFY.get() {
            let mut whole = Extents::default();
            self.find_extents_since(&mut whole, None);
            for (slot, own) in self.slots.iter().enumerate().filter(|(_, own)| own.node.is_some()) {
                assert_eq!(extents.of[slot], whole.of[slot], "slot {slot} ({:?}), found from what changed", own.generation);
                let of = slot as u32;
                assert_eq!(extents.runs.get(&of), whole.runs.get(&of), "slot {slot}: the runs of its children, found from what changed");
            }
        }
        extents.since = plain.then_some((self.changes.now(), self.root));
        extents.budget = self.command_budget();
        extents.found_at = Some((self.scene_revision, self.document_revision));
    }

    /// The extents of the slots that changed after `since`, and of those they are in, the others standing; of all: None.
    fn find_extents_since(&self, extents: &mut Extents, since: Option<u32>) {
        let Extents { of, stack, runs, .. } = extents;
        if since.is_none() {
            of.clear();
            runs.clear();
        }
        of.resize(self.slots.len(), Extent::default());
        let changed = |at: u32| since.is_none_or(|since| at > since);
        if let Some(root) = self.root.filter(|&root| changed(self.changes.within(root))) {
            // Post-order without recursion: a slot is summed once its children are.
            stack.clear();
            stack.push((root, false, true));
            let mut steps = self.slots.len().saturating_mul(2) + 2;
            // (`around`, once what is in it is found: it changed itself.)
            while let Some((slot, done, around)) = stack.pop() {
                steps = match steps.checked_sub(1) {
                    Some(s) => s,
                    None => break,
                };
                let Some(node) = self.slots.get(slot as usize).and_then(|s| s.node.as_ref()) else { continue };
                if done {
                    let inside = runs::sum_of(self, slot, node.first_child, of, runs, since, around);
                    of[slot as usize] = self.extent_of(slot, node, inside);
                    continue;
                }
                // (What a box is follows from the one around it too, a `display: contents` between them aside.)
                let itself = changed(self.changes.own(slot)) || around && self.styles[slot as usize].layout.display == Display::Contents;
                stack.push((slot, true, itself));
                let mut child = node.first_child;
                let mut count = self.live_count;
                while let Some(c) = child {
                    if itself || changed(self.changes.within(c)) {
                        stack.push((c, false, itself));
                    }
                    count = match count.checked_sub(1) {
                        Some(n) => n,
                        None => break,
                    };
                    child = self.slots.get(c as usize).and_then(|s| s.node.as_ref()).and_then(|n| n.next_sibling);
                }
            }
        }
    }

    /// How far down from its top the lines of a text leaf that is a box of its own can reach, more than they do: what
    /// does not fit its height is drawn below it, and the layout does not keep how far.
    fn text_reach(&self, slot: u32, rect: Rect) -> f64 {
        let style = &self.styles[slot as usize];
        let Some(text) = &style.text else { return 0.0 };
        // (In its container's lines, its box is its fragments'.)
        if self.in_lines(slot) {
            return 0.0;
        }
        let set = &text.style;
        let string = &self.texts[slot as usize];
        let letters = string.len() as f64;
        let advance = letters * (1.2 * set.font_size + set.letter_spacing.abs()) + letters * set.word_spacing.abs();
        let line = match set.line_height {
            crate::text::LineHeight::Normal => 2.0 * set.font_size,
            crate::text::LineHeight::Number(times) => (times * set.font_size).max(2.0 * set.font_size),
            crate::text::LineHeight::Length(length) => length.max(2.0 * set.font_size),
        };
        let breaks = string.bytes().filter(|&byte| byte == b'\n').count() as f64 + 1.0;
        let edges = style.layout.border.vertical() + rect.width.max(0.0);
        let lines = match set.white_space {
            crate::text::WhiteSpace::NoWrap | crate::text::WhiteSpace::Pre => breaks,
            // Two lines that follow one another hold more than a width together: else they are one.
            _ => breaks + 2.0 * advance / rect.width.max(1.0),
        };
        let down = if style.layout.writing_mode == crate::flex::WritingMode::HorizontalTb { 0.0 } else { advance };
        edges + lines * line + down
    }

    /// `slot`'s extent, what its children are together being `inside`.
    fn extent_of(&self, slot: u32, node: &super::Node, inside: runs::Sum) -> Extent {
        #[cfg(test)]
        EXTENTS_FOUND.set(EXTENTS_FOUND.get() + 1);
        const NOWHERE: (f64, f64) = (f64::INFINITY, f64::NEG_INFINITY);
        let join = |a: (f64, f64), b: (f64, f64)| (a.0.min(b.0), a.1.max(b.1));
        let style = &self.styles[slot as usize];
        let rect = node.rect.map(|rect| self.set_at(slot, rect));
        let own = match rect {
            Some(r) if r.y.is_finite() && r.height.is_finite() => (r.y, r.y + r.height.max(0.0)),
            _ => NOWHERE,
        };
        let set = match rect {
            Some(r) => (own.0, own.1.max(own.0 + self.text_reach(slot, r))),
            None => own,
        };
        let runs::Sum { flow, whole, layered, outlined, fixed, moved, loose, raised, columns, floats, nodes } = inside;
        let (mut flow, mut whole) = (join(set, flow), join(set, whole));
        let (outlined, mut fixed, mut moved, mut loose) = (style.outline | outlined, fixed, moved, loose);
        let (nodes, columns) = (nodes.saturating_add(1), columns | (self.multicols > 0 && super::multicol_container(style)));
        loose &= !self.contains_absolute(slot);
        // What it clips shows in its box, wherever it is moved inside it, but for what is out of the clip.
        if style.layout.clip_axes().1 && node.rect.is_some() {
            flow = own;
            if !loose {
                (whole, moved) = (own, false);
            }
        }
        match style.transform {
            Some(transform) => match node.rect {
                Some(rect) if self.is_mapped(slot, transform) && style.layout.display != Display::Table && self.parts_of(slot).is_empty() => {
                    let (_, sy, _, ty) = transform.axis_map(rect.x, rect.y, rect.width, rect.height);
                    whole = (sy * whole.0 + ty, sy * whole.1 + ty);
                }
                _ => moved = true,
            },
            None => {}
        }
        moved |= self.space().is_some_and(|space| space.plane(slot).is_some());
        fixed |= style.layout.position == Position::Fixed;
        moved |= style.layout.position == Position::Sticky;
        Extent { flow, whole, layered, outlined, fixed, moved, loose, raised, columns, floats, nodes }
    }

    /// The top and the bottom, in the page's space, of all that is drawn of `node` and of what is in it, however many boxes that
    /// is: the scrolls and the transformations around it counted, but not what the host draws past a box (a shadow, a filter).
    /// None, never what was found before, when the document changed since the last list painted; and where a place does not say
    /// it: something turned, stuck, fixed, outlined, in columns or in depth, of it or around it (`Extent::everywhere`).
    pub(crate) fn reach_of(&self, node: NodeId) -> Option<(f64, f64)> {
        super::committed_node(&self.slots, self.epoch, node)?;
        let extents = self.extents.try_borrow().ok()?;
        if extents.found_at != Some((self.scene_revision, self.document_revision)) || self.space().is_some() {
            return None;
        }
        let extent = extents.of.get(node.slot as usize).filter(|extent| !extent.everywhere() && !extent.outlined && !extent.columns)?;
        let (mut top, mut bottom) = extent.whole;
        let (mut current, mut out) = (node.slot, false);
        for _ in 0..crate::layout::MAX_DEPTH {
            let Some(parent) = self.slots[current as usize].node.as_ref()?.parent else {
                return (top.is_finite() && bottom.is_finite()).then_some((top, bottom));
            };
            let style = &self.styles[parent as usize];
            if matches!(style.layout.position, Position::Fixed | Position::Sticky) || super::multicol_container(style) {
                return None;
            }
            // (An absolute box goes past those that do not hold it, their scrolls with them.)
            out = self.passes_by(current, parent, out);
            if !out {
                let scrolled = self.scroll_of(parent).1;
                (top, bottom) = (top - scrolled, bottom - scrolled);
                if let Some(transform) = style.transform {
                    let laid = self.slots[parent as usize].node.as_ref()?.rect.filter(|_| transform.axis_aligned())?;
                    let (_, sy, _, ty) = transform.axis_map(laid.x, laid.y, laid.width, laid.height);
                    (top, bottom) = (sy * top + ty, sy * bottom + ty);
                }
            }
            current = parent;
        }
        None
    }

    pub fn paint(&self, sink: &mut impl PaintSink) -> PaintCounts {
        let counts = self.paint_from(sink, Stretches::taken(self));
        #[cfg(test)]
        if stretches::VERIFY.get() {
            stretches::VERIFY.set(false);
            let (mut again, mut whole) = (DisplayList::default(), DisplayList::default());
            let from_kept = self.paint_from(&mut again, Stretches::taken(self));
            // (Its lines set again too.)
            let runs = self.run_cache.take();
            runs::RUNS.set(false);
            let painted = self.paint_from(&mut whole, Stretches::default());
            runs::RUNS.set(true);
            self.run_cache.replace(runs);
            // (What is not a number is the same written.)
            if (from_kept, &again) != (painted, &whole) && format!("{from_kept:?}{again:?}") != format!("{painted:?}{whole:?}") {
                let at = again.commands.iter().zip(&whole.commands).position(|(a, b)| a != b).unwrap_or(again.commands.len().min(whole.commands.len()));
                let near = |list: &DisplayList| format!("{:?}", &list.commands[at.saturating_sub(3).min(list.commands.len())..(at + 3).min(list.commands.len())]);
                panic!("the list from what was kept is not the page's painted whole: {from_kept:?} for {painted:?}, from command {at}\n kept {}\n whole {}", near(&again), near(&whole));
            }
            stretches::VERIFY.set(true);
        }
        counts
    }

    fn paint_from(&self, sink: &mut impl PaintSink, stretches: Stretches) -> PaintCounts {
        let extents = self.extents();
        let budget = extents.budget;
        let mut painter = Painter {
            document: self,
            extents,
            out: Counting {
                sink,
                counts: PaintCounts::default(),
                clips: 0,
                shift: Map::IDENTITY,
                budget,
                texts: 0,
                rules: self.live_count.saturating_add(RULES_PAST_NODES),
                fragments: self
                    .live_count
                    .saturating_mul(FRAGMENTS_PER_NODE)
                    .saturating_add(FRAGMENTS_PAST_NODES),
                part: None,
                passes: PARTS_WORK / self.live_count.saturating_add(budget.text).max(1),
                parts_room: PARTS_COMMANDS,
                tape: None,
                stretch: None,
            },
            frames: [NO_FRAME; DEPTH],
            pending: [(0, false, Map::IDENTITY); DEPTH],
            pending_len: 0,
            pending_floor: 0,
            hidden_at: usize::MAX,
            layers: self.z_indexed > 0,
            outlines: self.outlined > 0,
            // A paint inside a paint (a sink that paints) finds the list taken and starts an empty one.
            gathered: self.paint_layers.try_borrow_mut().map(|mut kept| std::mem::take(&mut *kept)).unwrap_or_default(),
            chain: [(0, Mark::default()); DEPTH],
            outs: [Out::default(); DEPTH],
            outs_len: 0,
            space: self.space(),
            around: Around::default(),
            starts: Vec::new(),
            part: None,
            phase: Phase::All,
            stretches,
            #[cfg(test)]
            visits: 0,
        };
        #[cfg(test)]
        if let Some(passes) = PARTS_PASSES.get() {
            painter.out.passes = passes;
        }
        if let Some(root) = self.root {
            painter.context(root, 0, None);
            // Only a corrupted arena leaves clips open: close them.
            while painter.out.clips > 0 {
                painter.out.command(PaintCommand::PopClip {
                    node: self.id_of(root),
                });
            }
        }
        #[cfg(test)]
        LAYER_VISITS.with(|visits| visits.set(painter.visits));
        painter.gathered.clear();
        if let Ok(mut kept) = self.paint_layers.try_borrow_mut() {
            *kept = std::mem::take(&mut painter.gathered);
        }
        let counts = painter.out.counts;
        std::mem::take(&mut painter.stretches).given_back(self, !counts.over_budget);
        counts
    }

    /// The commands a display list of this document may hold: [`COMMANDS_PER_NODE`] for each live node, one for each
    /// byte of its text leaves and one for each leaf (a leaf draws a `Text` command a line, and a line holds a byte of
    /// it at least, but for an empty leaf's one line), and
    /// [`COMMANDS_PAST_NODES`]. The corpus draws at most 2.4 commands a node (175 pages, median 0.6; the largest,
    /// 27 676 nodes, 13 606 commands). What nests clips can ask for many times more: each stacking context out of
    /// its ancestors' clips closes and opens them around itself (a fixed box between clipped ones, 120 clips deep:
    /// 240 commands for one box). Past the budget the list is refused whole (`PaintCounts::over_budget`), never cut
    /// short: rule 6b, as the budgets of rules and fragments, which are counted in it.
    ///
    /// `Text` commands are held to the text of the live leaves; every other command to the nodes (the audit of the
    /// budget: one counter let 1 MB of text under `display: none` buy 400 000 clips and fills; a removed node's text
    /// stayed counted).
    pub fn command_budget(&self) -> CommandBudget {
        // A line more for each leaf: an empty one (an empty textarea's) still draws its line, which a page whose only
        // text it was found refused whole.
        let text = self.text_weight;
        #[cfg(test)]
        {
            let whole = (0..self.slots.len())
                .filter(|&slot| self.slots[slot].node.is_some())
                .map(|slot| self.texts[slot].len().saturating_add(usize::from(self.styles[slot].text.is_some())))
                .fold(0, usize::saturating_add);
            assert_eq!(text, whole, "the bytes of the document's text, counted as they changed");
        }
        CommandBudget {
            others: self.live_count.saturating_mul(COMMANDS_PER_NODE).saturating_add(COMMANDS_PAST_NODES),
            text,
        }
    }

    /// The whole display list in vectors: [`Self::paint`] into a [`DisplayList`]; empty when it is refused
    /// (`PaintCounts::over_budget`: [`Self::paint`] says so).
    pub fn display_list(&self) -> DisplayList {
        let mut list = DisplayList::default();
        if self.paint(&mut list).over_budget {
            list = DisplayList::default();
        }
        list
    }

    pub(super) fn id_of(&self, slot: u32) -> NodeId {
        NodeId {
            epoch: self.epoch,
            slot,
            generation: self.slots[slot as usize].generation,
        }
    }

    /// The width a child's percentages refer to: its parent's content box, or for an absolute box its containing
    /// block's padding box (the nearest ancestor that is not static, or the root); `parent` indexes `frames`.
    fn containing_width(&self, child: u32, frames: &[Frame], parent: usize) -> f64 {
        match self.styles[child as usize].layout.position {
            Position::Absolute => {}
            // A fixed box's is the padding box of the transformed box it is in, or the root's.
            Position::Fixed => {
                let at = (1..=parent).rev().find(|&at| self.contains_fixed(frames[at].slot));
                return frames[at.unwrap_or(0)].padding_width;
            }
            _ => return frames[parent].content_width,
        }
        let mut depth = parent;
        while depth > 0 && !self.contains_absolute(frames[depth].slot) {
            depth -= 1;
        }
        frames[depth].padding_width
    }

    /// Whether `slot` is the containing block of the absolute boxes in it: a positioned box, one with a transformation
    /// (CSS Transforms 1 §2) or whose style says so (`contain::HOLDS_ABSOLUTES`), or the root. A `display: contents`
    /// node has no box to be one.
    pub(crate) fn contains_absolute(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        Some(slot) == self.root
            || (style.layout.display != Display::Contents
                && (style.layout.position != Position::Static
                    || style.layout.contain & contain::HOLDS_ABSOLUTES != 0
                    || super::transformed(style)))
    }

    /// Whether `slot` is the containing block of the fixed boxes in it: a box with a transformation (CSS Transforms 1
    /// §2) or whose style says so, or the root.
    pub(crate) fn contains_fixed(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        Some(slot) == self.root
            || (style.layout.display != Display::Contents && style.layout.contain & contain::HOLDS_FIXED != 0)
            || super::transformed(style)
    }

    /// The transformed box a fixed `slot` is placed in, which scrolls and clips it as an absolute one; None: the root,
    /// which nothing moves.
    pub(crate) fn fixed_in(&self, slot: u32) -> Option<u32> {
        let mut at = slot;
        for _ in 0..super::MAX_DEPTH {
            at = self.slots.get(at as usize)?.node.as_ref()?.parent?;
            if self.contains_fixed(at) {
                return (Some(at) != self.root).then_some(at);
            }
        }
        None
    }

    /// Whether an absolute box below `slot` is out of its clip and of its scroll: `slot` is no containing block of it
    /// (CSS 2 §11.1.1: a clip holds what has the box in its containing block chain).
    pub(crate) fn lets_absolute_out(&self, slot: u32) -> bool {
        self.slots[slot as usize].node.is_some_and(|node| node.absolute_inside) && !self.contains_absolute(slot)
    }

    /// Whether a box below `slot` is out of its clip, whatever its size: an absolute one (`lets_absolute_out`), or a
    /// fixed one, whose containing block is the root. The root clips all; a transformed box is the containing block of
    /// the fixed boxes in it, and clips them.
    pub(crate) fn lets_out(&self, slot: u32) -> bool {
        Some(slot) != self.root
            && ((!self.contains_fixed(slot)
                && self.slots[slot as usize].node.is_some_and(|node| node.fixed_inside))
                || self.lets_absolute_out(slot))
    }

    /// A placed, shown node's boxes, as the display list draws them; `None` for a node `display: none` or not
    /// placed, which paints nothing.
    fn geometry(&self, slot: u32, containing: Option<f64>) -> Option<Geometry> {
        let entry: &Slot = &self.slots[slot as usize];
        let style: &Style = &self.styles[slot as usize];
        let rect = entry.node.and_then(|node| node.rect)?;
        if style.layout.display == Display::None || self.unseen(slot) {
            return None;
        }
        // A table's captions are outside its border: its background, border and clip go around its grid.
        let border_box = if style.layout.display == Display::Table {
            self.table_box(slot, rect)
        } else {
            PaintRect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            }
        };
        let PaintRect {
            x,
            y,
            width,
            height,
        } = border_box;
        // A cell of a collapsing table is laid out with half its border inside it (the other half is across its
        // edges, `table`).
        let collapsed = self.collapsed_cell(slot);
        let border = if collapsed {
            half(style.layout.border)
        } else {
            style.layout.border
        };
        let padding = style.layout.padding.resolve(containing);
        let padding_box = PaintRect {
            x: x + border.left,
            y: y + border.top,
            width: (width - border.horizontal()).max(0.0),
            height: (height - border.vertical()).max(0.0),
        };
        let content_box = PaintRect {
            x: padding_box.x + padding.left,
            y: padding_box.y + padding.top,
            width: (width - border.horizontal() - padding.horizontal()).max(0.0),
            height: (height - border.vertical() - padding.vertical()).max(0.0),
        };
        let has_inside = entry.node.is_some_and(|node| node.first_child.is_some())
            || style.text.is_some()
            || style.content.is_some();
        let radii = clamped(style.border_radii(), border_box);
        // The clip: the padding box with the border box's corners moved in; with one axis alone clipped
        // (`overflow-x: clip` beside `overflow-y: visible`), a band of the padding box's extent on that axis, as far
        // as coordinates go on the other, its corners square (Blink: `LayoutBox::OverflowClipRect` and
        // `ApplyVisibleOverflowToClipRect`, core/layout/layout_box.cc; a rounded clip needs both axes,
        // `NeedsInnerBorderRadiusClip`, core/paint/paint_property_tree_builder.cc).
        let (clips_x, clips_y) = style.layout.clip_axes();
        let (clip_box, clip_radii) = if clips_x == clips_y {
            (padding_box, inner(radii, style.layout.border))
        } else if clips_x {
            (
                PaintRect { y: -MAX_COORDINATE, height: 2.0 * MAX_COORDINATE, ..padding_box },
                Radii::default(),
            )
        } else {
            (
                PaintRect { x: -MAX_COORDINATE, width: 2.0 * MAX_COORDINATE, ..padding_box },
                Radii::default(),
            )
        };
        Some(Geometry {
            border_box,
            padding_box,
            content_box,
            radii,
            clips: (clips_x || clips_y) && has_inside,
            clip_box,
            clip_radii,
        })
    }

    /// The `clip` of `slot` and its corners, or those of its part drawn now.
    fn clip_of(&self, slot: u32, part: Option<Part>, clip: (PaintRect, Radii)) -> (PaintRect, Radii) {
        part.filter(|part| part.slot == slot).map_or(clip, |part| self.clip_in(&part))
    }

    /// The content box of `slot`, `padding` its padding; None for a box that is not shown.
    pub(super) fn content_box_within(&self, slot: u32, padding: Edges) -> Option<PaintRect> {
        let around = self.geometry(slot, None)?.padding_box;
        Some(PaintRect {
            x: around.x + padding.left,
            y: around.y + padding.top,
            width: (around.width - padding.horizontal()).max(0.0),
            height: (around.height - padding.vertical()).max(0.0),
        })
    }

    /// How far over and under its baseline the content area of an inline box or a text reaches on a line.
    pub(super) fn line_area(&self, slot: u32) -> (f64, f64) {
        match self.styles[slot as usize].text {
            Some(leaf) => self.font(leaf.font).map_or((0.0, 0.0), |font| text::content_area(font, &leaf.style)),
            None => self.inline_font(slot, 1.0).1,
        }
    }

    /// Where the inline boxes and the texts in the lines of the block container `slot` are on each of them, as laid out: by
    /// slot, each from its first line. Its lines are set as the painter sets them, and nothing is painted. Empty past
    /// [`MOST_TOLD`].
    #[inline(never)]
    pub(super) fn told_lines(&self, slot: u32, content_box: PaintRect) -> Vec<LineBox> {
        #[cfg(test)]
        LINES_TOLD.with(|told| told.set(told.get() + 1));
        let mut told = Told { boxes: Vec::new(), room: MOST_TOLD, lost: false };
        let mut nowhere = DisplayList::default();
        let mut out = Counting {
            sink: &mut nowhere,
            counts: PaintCounts::default(),
            clips: 0,
            shift: Map::IDENTITY,
            budget: CommandBudget::default(),
            texts: 0,
            rules: 0,
            fragments: 0,
            part: None,
            passes: 0,
            parts_room: 0,
            tape: None,
            stretch: None,
        };
        let turn = Turn::of(self.styles[slot as usize].layout.writing_mode, content_box, Map::IDENTITY);
        self.set_runs(slot, content_box, turn, &mut out, Some(&mut told));
        if told.lost {
            return Vec::new();
        }
        // (In the order of the lines, for each.)
        told.boxes.sort_by_key(|part| part.slot);
        told.boxes
    }

    /// Paint one node's own commands, `out` moved by its ancestors' scroll offsets; returns its frame and whether
    /// what is inside it is painted. Its content (its text, its lines) moves with its own offset too. `placed`: on a
    /// plane pushed already, its transformation in it (`Painter::open_plane`). `whole`: with what is set in it (`paint_set`), which
    /// is painted after the floats beside it otherwise.
    fn paint_node<S: PaintSink>(
        &self,
        slot: u32,
        containing: Option<f64>,
        placed: bool,
        whole: bool,
        out: &mut Counting<'_, S>,
    ) -> (Frame, bool) {
        let style: &Style = &self.styles[slot as usize];
        let (own_x, own_y) = self.scroll_of(slot);
        let geometry = self.geometry(slot, containing);
        // The box and everything inside it are drawn through its transformation (document ABI 37), about its border
        // box as laid out.
        let caller = if placed { out.shift } else { self.settled_map(slot, out.shift) };
        // (Each of its parts about its own box.)
        let about = geometry.as_ref().map(|geometry| match out.part.filter(|part| part.slot == slot) {
            Some(Part { rect, .. }) => PaintRect { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
            None => geometry.border_box,
        });
        let mut outer = if placed { Map::IDENTITY } else { self.transformed(slot, caller, about) };
        let mut pushed = placed;
        // Rotated, skewed or flipped, or a text squashed: the whole map so far pushed as a matrix, the box and what is
        // inside it drawn as laid out within it (document ABI 37).
        if let (Some(transform), Some(b)) = (style.transform, about)
            && !self.is_mapped(slot, transform)
            && !placed
        {
            let [a, bb, c, d, e, f] = transform.absolute(b.x, b.y, b.width, b.height);
            let m = caller;
            out.command(PaintCommand::PushTransform {
                node: self.id_of(slot),
                matrix: [
                    m.sx * a,
                    m.sy * bb,
                    m.sx * c,
                    m.sy * d,
                    m.sx * e + m.tx,
                    m.sy * f + m.ty,
                ],
            });
            outer = Map { settled: caller.settled, ..Map::IDENTITY };
            pushed = true;
        }
        let mut frame = Frame {
            slot,
            inner: outer.scrolled(own_x, own_y),
            outer,
            pushed,
            ..NO_FRAME
        };
        let Some(Geometry {
            border_box,
            padding_box,
            content_box,
            radii,
            clips,
            clip_box,
            clip_radii,
        }) = geometry
        else {
            return (frame, false);
        };
        // (Each part clips to its own fragment.)
        let (clip_box, clip_radii) = self.clip_of(slot, out.part, (clip_box, clip_radii));
        out.shift = outer;
        let node = self.id_of(slot);
        let border = style.layout.border;
        frame.content_width = content_box.width;
        frame.padding_width = padding_box.width;
        // An inline box or a text run in its container's lines: its fragments are painted with the lines.
        let lined = self.in_lines(slot) && style.content.is_none();
        if lined {
            out.shift = caller;
            return (frame, true);
        }
        let bordered =
            border.left > 0.0 || border.top > 0.0 || border.right > 0.0 || border.bottom > 0.0;
        // A box the columns placed over several columns (multicol step 2c): its background and border in each
        // fragment, sliced (`box-decoration-break: slice`) or whole (`clone`: `paint_fragments`).
        // Past the list's budget (`Counting::fragments`), the union of them once, as a box in one piece (audit of step
        // 2c, C3: a later box drew nothing).
        let fragments = self.fragments_of(slot, out.fragments);
        if let Some(fragments) = fragments {
            let fills = visible(style.rgba);
            let borders = bordered && visible(style.border_rgba);
            if fills || borders {
                self.paint_fragments(slot, fragments, border_box, radii, (fills, borders), out);
            }
        } else if visible(style.rgba) && !border_box.is_empty() {
            out.command(PaintCommand::Fill {
                node,
                rect: border_box,
                radii,
                rgba: style.rgba,
            });
        }
        if fragments.is_none() && bordered && visible(style.border_rgba) && !border_box.is_empty() {
            // A collapsing table's cell draws its whole border centred on its edges: neighbours with the same border
            // draw the same line, and a wider one covers a narrower one.
            let rect = if self.collapsed_cell(slot) {
                let half = half(border);
                PaintRect {
                    x: border_box.x - half.left,
                    y: border_box.y - half.top,
                    width: border_box.width + half.horizontal(),
                    height: border_box.height + half.vertical(),
                }
            } else {
                border_box
            };
            out.command(PaintCommand::Border {
                node,
                rect,
                radii,
                widths: border,
                rgba: style.border_rgba,
            });
        }
        if clips {
            if clip_box.is_empty() {
                // Everything inside is clipped away.
                out.shift = caller;
                return (frame, false);
            }
            out.command(PaintCommand::PushClip {
                node,
                rect: clip_box,
                radii: clip_radii,
            });
            frame.clipped = true;
        }
        out.shift = frame.inner;
        // Column rules (document ABI 44) after the box's background and border, as Blink paints gap decorations
        // (`paint/box_fragment_painter.cc` @158.0.8127.100), with what scrolls inside it.
        if let Some(multicol) = style.multicol.filter(|multicol| multicol.is_container() && multicol.has_rule()) {
            self.column_rules(slot, &multicol, content_box, out);
        }
        if whole {
            self.paint_set(slot, content_box, (outer, frame.inner), out);
        }
        out.shift = caller;
        (frame, true)
    }

    /// What is set in a node: its text, its lines, what the host draws in it. `outer` and `inner`: where its box is drawn, and what
    /// it scrolls.
    fn paint_set<S: PaintSink>(&self, slot: u32, content_box: PaintRect, (outer, inner): (Map, Map), out: &mut Counting<'_, S>) {
        let (style, node): (&Style, _) = (&self.styles[slot as usize], self.id_of(slot));
        out.shift = inner;
        if let Some(leaf) = style.text
            && visible(style.text_rgba)
            && let Some(font) = self.font(leaf.font)
        {
            let metrics = text::line_metrics(font, &leaf.style);
            let first_glyph = out.counts.glyphs;
            let mut lines = Lines {
                out,
                node,
                content: content_box,
                line_height: metrics.height,
                baseline: metrics.baseline,
                font: leaf.font,
                font_size: leaf.style.font_size,
                rgba: style.text_rgba,
                line: 0,
                first_glyph,
            };
            text::set(
                font,
                &self.texts[slot as usize],
                &leaf.style,
                content_box.width,
                &mut lines,
            );
        } else if let Some(key) = style.content {
            // What the host draws is the box's, not content it scrolls.
            out.shift = outer;
            out.command(PaintCommand::Content {
                node,
                rect: content_box,
                key,
            });
        }
        if style.layout.display.is_block() {
            out.shift = inner;
            self.paint_runs_cached(slot, content_box, out);
        }
    }

    /// Whether something is set in a node (`paint_set`): a text, boxes in its lines, what the host draws.
    fn is_set_in(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        if style.text.is_some() || style.content.is_some() {
            return true;
        }
        let boxes = self.boxes();
        let mut child = if style.layout.display.is_block() { boxes.first_child(slot) } else { None };
        for _ in 0..self.live_count {
            let Some(current) = child else { return false };
            if self.lined(current) || self.styles[current as usize].layout.display == Display::Contents {
                return true;
            }
            child = self.slots[current as usize].node.as_ref().and_then(|node| node.next_sibling);
        }
        false
    }

    /// The fragments of a box the columns placed over several (runs of them, `Workspace::box_fragments`), no more than `most`.
    pub(super) fn fragments_of(&self, slot: u32, most: usize) -> Option<&[crate::flex::pass::multicol::FragmentRun]> {
        let identity = self.slots[slot as usize].node?.layout?;
        let runs = self.engine.box_fragments(identity.era, identity.children)?;
        (runs.iter().fold(0usize, |all, run| all.saturating_add(run.count as usize)) <= most).then_some(runs)
    }

    /// A box's outline, around each of its fragments when the columns placed it over several (Chromium 152, by a picture: a
    /// whole ring around each, in both values of `box-decoration-break`).
    fn paint_outline<S: PaintSink>(&self, slot: u32, border_box: PaintRect, out: &mut Counting<'_, S>) {
        let node = self.id_of(slot);
        let Some(runs) = self.fragments_of(slot, out.fragments) else {
            return out.command(PaintCommand::Outline { node, rect: border_box });
        };
        for run in runs {
            out.fragments = out.fragments.saturating_sub(run.count as usize);
            for index in 0..run.count {
                let [x, y, width, height] = run.fragment(index);
                let rect = PaintRect { x: border_box.x + x, y: border_box.y + y, width, height };
                if !rect.is_empty() && !out.elsewhere(rect) {
                    out.command(PaintCommand::Outline { node, rect });
                }
            }
        }
    }

    /// The background and border of a box the columns placed over several columns (multicol step 2c), drawn in each
    /// of its `fragments` (a run for each row of columns) from its border box `border_box` (the union of them), as
    /// Blink paints a fragmented box with `box-decoration-break: slice` (`paint/box_fragment_painter.cc`, `NGPhysicalBoxFragment::SidesToInclude`
    /// @158.0.8127.100, BSD): its block-start border and corners in its first fragment only, its block-end ones in its
    /// last. Within the list's budget (`Counting::fragments`): past it, `paint_node` draws the box once, over the union.
    fn paint_fragments<S: PaintSink>(
        &self,
        slot: u32,
        fragments: &[crate::flex::pass::multicol::FragmentRun],
        border_box: PaintRect,
        radii: Radii,
        (fills, borders): (bool, bool),
        out: &mut Counting<'_, S>,
    ) {
        let style = &self.styles[slot as usize];
        let node = self.id_of(slot);
        let last_run = fragments.len().saturating_sub(1);
        let (clone, across) = (self.clones_edges(slot), super::parts::start_right(fragments));
        for (at, run) in fragments.iter().enumerate() {
            out.fragments = out.fragments.saturating_sub(run.count as usize);
            for index in 0..run.count {
                let [x, y, width, height] = run.fragment(index);
                let first = clone || at == 0 && index == 0;
                let last = clone || at == last_run && index + 1 == run.count;
                let ends = (first, last, across);
                self.paint_fragment(node, style, [x, y, width, height], ends, border_box, radii, (fills, borders), out);
            }
        }
    }

    /// One fragment of `paint_fragments`: its border box from the box's, whether it is the box's first and last, and
    /// in a vertical writing mode whether its block start is on the right (`across`: its left and right edges cut).
    #[allow(clippy::too_many_arguments)]
    fn paint_fragment<S: PaintSink>(
        &self,
        node: NodeId,
        style: &Style,
        [x, y, width, height]: [f64; 4],
        (first, last, across): (bool, bool, Option<bool>),
        border_box: PaintRect,
        radii: Radii,
        (fills, borders): (bool, bool),
        out: &mut Counting<'_, S>,
    ) {
        {
            let rect = PaintRect { x: border_box.x + x, y: border_box.y + y, width, height };
            if rect.is_empty() || out.elsewhere(rect) {
                return;
            }
            let (kept, widths) = super::parts::fragment_edges(radii, style.layout.border, (first, last), across);
            let radii = clamped(kept, rect);
            if fills {
                out.command(PaintCommand::Fill { node, rect, radii, rgba: style.rgba });
            }
            if borders {
                out.command(PaintCommand::Border { node, rect, radii, widths, rgba: style.border_rgba });
            }
        }
    }

    /// A multi-column container's rules: one in the middle of each gap between two columns that hold content, as
    /// tall as its content box, `rule_width` wide. How many columns hold content is what its layout filled
    /// (`Node::columns`), not what the children's boxes suggest: a child moved by a margin or an inset stays in its
    /// column, and the rules are never more than the columns (audit of 2026-11-25, A1: one child 1e7 px to the right
    /// made 640 million rules).
    fn column_rules<S: PaintSink>(
        &self,
        slot: u32,
        multicol: &crate::flex::Multicol,
        content: PaintRect,
        out: &mut Counting<'_, S>,
    ) {
        let style = &self.styles[slot as usize];
        // In a vertical writing mode the columns follow one another along its lines, down the page (up in
        // `sideways-lr`), their rules across it, from the block start (on the right in `vertical-rl` and
        // `sideways-rl`); a row's top and height are in its block direction.
        let mode = style.layout.writing_mode;
        let vertical = mode.is_vertical();
        let width = if vertical { content.height } else { content.width };
        let columns = crate::flex::pass::multicol::columns_for(multicol, &style.layout, width);
        let pitch = columns.width + columns.gap;
        if !(pitch > 0.0 && pitch.is_finite()) {
            return;
        }
        let rtl = style.layout.text_direction == crate::flex::Direction::Rtl;
        let used = self.slots[slot as usize].node.map_or(0, |node| node.columns);
        let node = self.id_of(slot);
        // With spanners, each row of columns its own rules, as tall as the row (`Workspace::column_rows`).
        let rows = self.slots[slot as usize]
            .node
            .and_then(|node| node.layout)
            .and_then(|identity| self.engine.column_rows(identity.era, identity.children, identity.child_count));
        let whole = [[0.0, if vertical { content.width } else { content.height }, f64::from(used)]];
        for &[top, height, filled] in rows.unwrap_or(&whole) {
            // Within the list's budget (`Counting::rules`): past it, a container draws its first rules only.
            let rules = ((filled as usize).saturating_sub(1)).min(out.rules);
            out.rules -= rules;
            for gap_index in 1..=rules {
                let middle = gap_index as f64 * pitch - columns.gap / 2.0;
                let rect = if vertical {
                    use crate::flex::WritingMode;
                    let up = rtl != (mode == WritingMode::SidewaysLr);
                    let y = if up { content.y + width - middle } else { content.y + middle };
                    let x = match mode {
                        WritingMode::VerticalLr | WritingMode::SidewaysLr => content.x + top,
                        _ => content.x + content.width - top - height,
                    };
                    PaintRect { x, y: y - multicol.rule_width / 2.0, width: height, height: multicol.rule_width }
                } else {
                    let x = if rtl { content.x + width - middle } else { content.x + middle };
                    PaintRect { x: x - multicol.rule_width / 2.0, y: content.y + top, width: multicol.rule_width, height }
                };
                if out.elsewhere(rect) {
                    continue;
                }
                out.command(PaintCommand::ColumnRule {
                    node,
                    rect,
                    rgba: multicol.rule_rgba,
                    style: multicol.rule_style,
                });
            }
        }
    }

    /// Whether the display list carries a box's transformation in the rectangles of what is drawn in it (`Map`): one along
    /// the axes, but not one that scales a text more one way than the other. A text comes with one size, its letters'
    /// height: under `scale(1.14, 0.5)` they were made smaller, and set as far apart as if they were wide. Through a
    /// matrix, they are squashed.
    pub(super) fn is_mapped(&self, slot: u32, transform: super::Transform) -> bool {
        transform.axis_aligned() && ((transform.a - transform.d).abs() <= 1e-4 * transform.a.max(transform.d) || !self.holds_text(slot))
    }

    /// Whether there is a text in a box, at any depth.
    fn holds_text(&self, slot: u32) -> bool {
        let node_of = |slot: u32| self.slots[slot as usize].node.as_ref();
        let mut left: Vec<u32> = node_of(slot).and_then(|node| node.first_child).into_iter().collect();
        while let Some(at) = left.pop() {
            if self.styles[at as usize].text.is_some() {
                return true;
            }
            let Some(node) = node_of(at) else { continue };
            left.extend(node.next_sibling);
            left.extend(node.first_child);
        }
        false
    }

    /// `map` with a box's transformation applied first, when it has one the display list can carry (`is_mapped`),
    /// about its border box `rect` as laid out.
    fn transformed(&self, slot: u32, map: Map, rect: Option<PaintRect>) -> Map {
        match (self.styles[slot as usize].transform, rect) {
            (Some(transform), Some(rect)) if self.is_mapped(slot, transform) => {
                map.then(transform.axis_map(rect.x, rect.y, rect.width, rect.height))
            }
            _ => map,
        }
    }

    /// A table's border box without its captions (outside its border; in CSS, in its wrapper box): its box from
    /// below its top captions' margin boxes to above its bottom ones. Its rect, captions included, is its bounds.
    fn table_box(&self, slot: u32, rect: Rect) -> PaintRect {
        let (mut top, mut bottom) = (rect.y, rect.y + rect.height);
        let mut child = self.slots[slot as usize]
            .node
            .and_then(|node| node.first_child);
        while let Some(current) = child {
            let node = self.slots[current as usize].node;
            let layout = &self.styles[current as usize].layout;
            if layout.display == Display::TableCaption
                && let Some(caption) = node.and_then(|node| node.rect)
            {
                let margins = layout.margin.resolve(Some(rect.width));
                if layout.table.caption_bottom {
                    bottom = bottom.min(caption.y - margins.top);
                } else {
                    top = top.max(caption.y + caption.height + margins.bottom);
                }
            }
            child = node.and_then(|node| node.next_sibling);
        }
        PaintRect {
            x: rect.x,
            y: top,
            width: rect.width,
            height: (bottom - top).max(0.0),
        }
    }

    /// A cell in a row of a table whose borders collapse (the row in the table or in one of its row groups): the
    /// cells the layout puts in the grid. A cell anywhere else is not in a grid (`table`).
    fn collapsed_cell(&self, slot: u32) -> bool {
        let display = |slot: u32| self.styles[slot as usize].layout.display;
        let parent = |slot: u32| self.slots[slot as usize].node.and_then(|node| node.parent);
        if display(slot) != Display::TableCell {
            return false;
        }
        let Some(row) = parent(slot).filter(|&row| display(row) == Display::TableRow) else {
            return false;
        };
        let mut table = parent(row);
        if let Some(group) = table.filter(|&group| {
            matches!(
                display(group),
                Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup
            )
        }) {
            table = parent(group);
        }
        table.is_some_and(|table| {
            let layout = &self.styles[table as usize].layout;
            layout.display == Display::Table && layout.table.collapse
        })
    }

    /// An inline box or a text run set in its block container's lines (not on its own).
    fn in_lines(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        // `display: inline` (an inline-flex or inline-block text leaf is one box that sets its own text).
        style.layout.inline
            && style.layout.display == Display::Block
            && !style.layout.position.out_of_flow()
            && self
                .boxes()
                .parent(slot)
                .is_some_and(|parent| self.styles[parent as usize].layout.display.is_block())
    }

    /// The text of a block container's runs of inline-level children, set as its lines put it (`inline`).
    /// `paint_runs`, from the cache when the block's runs were set with the same layout, content box and move since
    /// nothing in it changed (`CachedRuns`): setting the lines of a page's text again is most of a paint (Tadpole's
    /// code panel, 2 252 blocks: 23 of 26 ms each time a wire moved). The sink gets the same commands and glyphs.
    fn paint_runs_cached<S: PaintSink>(&self, slot: u32, content_box: PaintRect, out: &mut Counting<'_, S>) {
        if self.lifts(slot) {
            return self.paint_sorted_runs(slot, None, content_box, out);
        }
        // (Of a part, its lines alone: not what is kept.)
        let Some(identity) = self.slots[slot as usize].node.and_then(|node| node.layout).filter(|_| out.part.is_none()) else {
            self.paint_runs(slot, content_box, out);
            return;
        };
        let key = (identity, content_box, out.shift);
        if out.tape.is_none()
            && let Ok(cache) = self.run_cache.try_borrow()
            && let Some((runs, moved)) = cache.get(&slot).filter(|runs| runs.lifted.is_empty()).and_then(|runs| Some((runs, runs.moved(key)?)))
        {
            // Moved already, but for what the block moved since.
            replay(&runs.tape, moved, out);
            return;
        }
        // (A paint inside a paint keeps nothing: its own list.)
        let keep = out.tape.is_none() && !out.counts.over_budget && self.run_cache.try_borrow_mut().is_ok();
        let base = out.counts.glyphs as u32;
        if keep {
            // The block's last tape, its room kept.
            let mut tape = self
                .run_cache
                .try_borrow_mut()
                .ok()
                .and_then(|mut cache| cache.get_mut(&slot).map(|runs| std::mem::take(&mut runs.tape)))
                .unwrap_or_default();
            tape.clear();
            out.tape = Some(tape);
        }
        self.paint_runs(slot, content_box, out);
        if !keep {
            return;
        }
        let mut tape = out.tape.take().unwrap_or_default();
        let valid = !out.counts.over_budget;
        let moves = !tape.iter().any(|taped| matches!(taped, Taped::Command(PaintCommand::PushTransform { .. } | PaintCommand::PushPlane { .. })));
        for taped in &mut tape {
            if let Taped::Command(PaintCommand::Text { first_glyph, .. }) = taped {
                *first_glyph = first_glyph.wrapping_sub(base);
            }
        }
        if let Ok(mut cache) = self.run_cache.try_borrow_mut() {
            match cache.get_mut(&slot) {
                Some(runs) => *runs = CachedRuns { key, tape, lifted: Vec::new(), valid, moves },
                None => {
                    cache.insert(slot, CachedRuns { key, tape, lifted: Vec::new(), valid, moves });
                }
            }
        }
    }

    /// An inline box or a text run whose fragments are painted with its container's lines.
    pub(super) fn lined(&self, slot: u32) -> bool {
        self.in_lines(slot) && self.styles[slot as usize].content.is_none()
    }

    /// An inline box of a block's lines that is not painted with them: positioned, or a stacking context. (Never a run of
    /// text, whatever its style says: only elements are.)
    fn lifted_box(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        style.text.is_none() && !style.line_break && self.lined(slot) && self.layer(slot) != Layer::Flow
    }

    /// The inline box in whose turn `node`, of the lines of `container`, is painted: the nearest around it, itself
    /// included, that is positioned or a stacking context; None for what is painted with the lines.
    fn lifted(&self, container: u32, node: u32) -> Option<u32> {
        let mut current = node;
        for _ in 0..DEPTH {
            if current == container {
                return None;
            }
            if self.lifted_box(current) {
                return Some(current);
            }
            current = self.slots.get(current as usize)?.node?.parent?;
        }
        None
    }

    /// Whether the lines of `container` hold an inline box that is not painted with them (`lifted`).
    fn lifts(&self, container: u32) -> bool {
        // (Nothing in it is out of the flow: most blocks of text.)
        if self.extents.try_borrow().is_ok_and(|extents| extents.of.get(container as usize).is_some_and(|extent| !extent.layered)) {
            return false;
        }
        let boxes = self.boxes();
        let mut next = boxes.first_child(container);
        for _ in 0..self.live_count {
            let Some(current) = next else { return false };
            if self.lifted_box(current) {
                return true;
            }
            next = (if self.lined(current) { boxes.first_child(current) } else { None }).or_else(|| boxes.after_subtree(current, container));
        }
        false
    }

    /// The runs of a block some of whose inline boxes are painted later than its lines (`lifts`): what is painted with the
    /// lines, or what is in the box `of` (`lifted`). Set once, sorted, and drawn from what is kept.
    fn paint_sorted_runs<S: PaintSink>(&self, slot: u32, of: Option<u32>, content_box: PaintRect, out: &mut Counting<'_, S>) {
        let mine = |runs: &CachedRuns, moved: Map, out: &mut Counting<'_, S>| match of {
            None => replay(&runs.tape, moved, out),
            Some(of) => {
                if let Some((_, tape)) = runs.lifted.iter().find(|(node, _)| *node == of) {
                    replay(tape, moved, out);
                }
            }
        };
        // (Of a part, its lines alone: not what is kept.)
        let identity = self.slots[slot as usize].node.and_then(|node| node.layout).filter(|_| out.part.is_none() && out.tape.is_none());
        if let Some(identity) = identity
            && let Ok(cache) = self.run_cache.try_borrow()
            && let Some((runs, moved)) = cache
                .get(&slot)
                .filter(|runs| !runs.lifted.is_empty())
                .and_then(|runs| Some((runs, runs.moved((identity, content_box, out.shift))?)))
        {
            return mine(runs, moved, out);
        }
        let mut nowhere = Nowhere;
        let mut set = Counting {
            sink: &mut nowhere,
            counts: PaintCounts::default(),
            clips: 0,
            shift: out.shift,
            budget: out.budget,
            texts: 0,
            rules: 0,
            fragments: out.fragments,
            part: out.part,
            passes: 0,
            parts_room: 0,
            tape: Some(Vec::new()),
            stretch: None,
        };
        self.paint_runs(slot, content_box, &mut set);
        let (all, refused) = (set.tape.take().unwrap_or_default(), set.counts.over_budget);
        // (More than a whole list may hold: refused as it would have been.)
        out.counts.over_budget |= refused;
        let glyphs: Vec<PaintGlyph> = all.iter().filter_map(|taped| if let Taped::Glyph(glyph) = taped { Some(*glyph) } else { None }).collect();
        let (mut tape, mut lifted) = (Vec::new(), Vec::<(u32, Vec<Taped>)>::new());
        let mut last: Option<(NodeId, Option<u32>)> = None;
        for taped in all {
            let Taped::Command(command) = taped else { continue };
            let node = drawn(&command);
            let turn = match last {
                Some((before, turn)) if before == node => turn,
                _ => self.lifted(slot, node.slot()),
            };
            last = Some((node, turn));
            let into = match turn {
                None => &mut tape,
                Some(of) => match lifted.iter().position(|(node, _)| *node == of) {
                    Some(at) => &mut lifted[at].1,
                    None => {
                        lifted.push((of, Vec::new()));
                        &mut lifted.last_mut().expect("just added").1
                    }
                },
            };
            match command {
                PaintCommand::Text { node, line, baseline, font, font_size, rgba, first_glyph, glyph_count } => {
                    let first = into.iter().filter(|taped| matches!(taped, Taped::Glyph(_))).count();
                    let from = (first_glyph as usize).min(glyphs.len());
                    let to = from.saturating_add(glyph_count as usize).min(glyphs.len());
                    into.extend(glyphs[from..to].iter().map(|glyph| Taped::Glyph(*glyph)));
                    into.push(Taped::Command(PaintCommand::Text { node, line, baseline, font, font_size, rgba, first_glyph: saturate(first), glyph_count }));
                }
                command => into.push(Taped::Command(command)),
            }
        }
        if lifted.is_empty() {
            // (Nothing of theirs shows: kept all the same, as sorted.)
            lifted.push((u32::MAX, Vec::new()));
        }
        let moves = |tape: &[Taped]| !tape.iter().any(|taped| matches!(taped, Taped::Command(PaintCommand::PushTransform { .. } | PaintCommand::PushPlane { .. })));
        let runs = CachedRuns {
            // (Without a layout of its own, not kept.)
            key: (identity.unwrap_or(super::LayoutIdentity { era: 0, children: 0, child_count: 0 }), content_box, out.shift),
            moves: moves(&tape) && lifted.iter().all(|(_, tape)| moves(tape)),
            valid: !refused,
            tape,
            lifted,
        };
        mine(&runs, Map::IDENTITY, out);
        if identity.is_some()
            && let Ok(mut cache) = self.run_cache.try_borrow_mut()
        {
            cache.insert(slot, runs);
        }
    }

    fn paint_runs<S: PaintSink>(
        &self,
        slot: u32,
        content_box: PaintRect,
        out: &mut Counting<'_, S>,
    ) {
        // A vertical container's lines are set in its own frame and turned onto the page through matrices that hold
        // the moves around it (`Turn`): what they draw is not moved again.
        let caller = out.shift;
        let turn = Turn::of(self.styles[slot as usize].layout.writing_mode, content_box, caller);
        if turn.is_some() {
            out.shift = Map::IDENTITY;
        }
        self.set_runs(slot, content_box, turn, out, None);
        out.shift = caller;
    }

    fn set_runs<S: PaintSink>(
        &self,
        slot: u32,
        content_box: PaintRect,
        turn: Option<Turn>,
        out: &mut Counting<'_, S>,
        mut told: Option<&mut Told>,
    ) {
        // A block the columns broke between its lines (multicol step 2b): its lines are broken again in its first
        // fragment's content box (`frame`, from its own: the union of its fragments'), and each later group of them
        // moved to its column.
        let moved = self.slots[slot as usize]
            .node
            .and_then(|node| node.layout)
            .and_then(|identity| self.engine.column_lines(identity.era, identity.children));
        let content_box = match moved {
            Some((frame, _)) => PaintRect {
                x: content_box.x + frame[0],
                y: content_box.y + frame[1],
                width: frame[2],
                height: frame[3],
            },
            None => content_box,
        };
        let shifts = moved.map_or(&[][..], |(_, shifts)| shifts);
        // Its lines' length: turned, the content box's height.
        let inline_size = if turn.is_some() { content_box.height } else { content_box.width };
        // Its runs between blocks the columns broke between their lines (multicol step 2b): each its own shifts, from
        // where its first line went (`Workspace::column_runs`, in the order of the runs, by their first child).
        let (column_runs, all_shifts) = self.slots[slot as usize]
            .node
            .and_then(|node| node.layout)
            .and_then(|identity| self.engine.column_runs(identity.era, identity.children))
            .unwrap_or((&[], &[]));
        let mut run_at = 0;
        let level = |child: u32| {
            let layout = &self.styles[child as usize].layout;
            layout.inline
                && !layout.position.out_of_flow()
                && layout.display != Display::None
                && layout.float == crate::flex::Float::None
        };
        let flowing = |child: u32| {
            let layout = &self.styles[child as usize].layout;
            !layout.position.out_of_flow() && layout.display != Display::None
        };
        // (A float between them does not end a run: its lines go on beside it.)
        let floating = |child: u32| flowing(child) && self.styles[child as usize].layout.float != crate::flex::Float::None;
        let boxes = self.boxes();
        let next = |child: u32| boxes.next_sibling(child);
        let strut = self.styles[slot as usize].strut;
        let frame = LineFrame::of(&self.styles[slot as usize].layout);
        let sideways = strut.is_some_and(|strut| strut.style.orientation == text::TextOrientation::Sideways);
        let mode = LineMode::of(frame, sideways);
        let metrics = strut.and_then(|strut| {
            self.font(strut.font)
                .map(|font| mode.metrics(text::line_metrics(font, &strut.style), text::content_area(font, &strut.style)))
        });
        let align = strut.map_or(TextAlign::Start, |strut| strut.style.align);
        // The layout sets a right-to-left container's lines in its own frame, start on the left, then mirrors them
        // (`frame.rs`): the painter does the same (`MirrorSink`; To do 0j: an `rtl` line "ABC" laid out at 541 was
        // painted at 0, and its pieces in the order of the start edge).
        let mirror = frame.rtl.then_some(inline_size);
        let mut em = self.em_of(slot);
        (em.ascent, em.descent) = mode.area((em.ascent, em.descent));
        let mut source = PaintSource {
            document: self,
            containing: inline_size,
            annotated: self.annotated(),
            later_indents: strut.map_or([0.0; 2], |strut| {
                let [_, forced, soft] = strut.style.indent.lines(inline_size);
                [forced, soft]
            }),
            clones: self.cloned_boxes > 0,
            columned: self.ruby_columns > 0
                && boxes.parent(slot).is_some_and(|column| self.styles[column as usize].layout.contain & crate::flex::contain::RUBY_COLUMN != 0),
            frame,
            mode,
            lettered: false,
            first: None,
        };
        let mut child = boxes.first_child(slot);
        // The container's first child that is shown, in flow and not a float: its first line's (`text-indent`); and whether
        // an `initial-letter` comes before it.
        // And what gives the container its style on that line, if anything does.
        let mut lettered = false;
        let mut dressed = None;
        let starts = {
            let mut current = child;
            let mut steps = self.live_count;
            while let Some(node) = current
                && !(flowing(node)
                    && self.styles[node as usize].layout.float == crate::flex::Float::None)
                && steps > 0
            {
                lettered |= self.styles[node as usize].layout.initial_letter.is_some();
                if self.first_line_node(node) {
                    dressed = Some(node);
                }
                current = next(node);
                steps -= 1;
            }
            current
        };
        let mut steps = self.live_count;
        while let Some(first) = child {
            if !level(first) {
                child = next(first);
                steps = steps.saturating_sub(1);
                if steps == 0 {
                    return;
                }
                continue;
            }
            // The run: inline-level children, with out-of-flow ones between them; whether it has inline boxes or
            // text runs with a background or borders, whose fragments are painted before the text.
            let mut fragments = self.has_fragments(first);
            let mut end = next(first);
            while let Some(current) = end
                && (level(current) || !flowing(current) || floating(current))
            {
                fragments |= level(current) && self.has_fragments(current);
                end = next(current);
                steps = steps.saturating_sub(1);
                if steps == 0 {
                    return;
                }
            }
            // Beside floats, the lines get the rooms the layout gave them (in the order it asked); and which of them ends
            // with a line clamp's ellipsis.
            let (rooms, clamped) = self.slots[slot as usize]
                .node
                .and_then(|node| node.layout)
                .and_then(|identity| self.engine.run_lines(identity.era, identity.children, first))
                .unwrap_or((&[], 0));
            let replay = (!rooms.is_empty()).then(|| crate::flex::pass::float::ReplayShape {
                rooms,
                width: inline_size,
                next: std::cell::Cell::new(0),
            });
            source.lettered = lettered && starts == Some(first);
            source.first = dressed.filter(|_| starts == Some(first));
            // (A first line may have a background of its own.)
            fragments |= source.first.is_some_and(|node| has_paint(&self.styles[node as usize]));
            let breaker = Breaker {
                source: &source,
                run: Run {
                    container: slot,
                    first,
                    end,
                    fit: 1.0,
                },
                width: inline_size,
                shape: replay
                    .as_ref()
                    .map(|replay| replay as &dyn crate::inline::Shape),
                strut: metrics,
                align,
                align_last: strut.map_or(Default::default(), |strut| strut.style.align_last),
                justify: strut.map_or(Default::default(), |strut| strut.style.justify),
                wrap_style: strut.map_or(Default::default(), |strut| strut.style.wrap.style),
                em,
                rtl: frame.rtl,
                bidi: strut.map_or(Default::default(), |strut| strut.style.bidi),
                fit: strut.map_or(Default::default(), |strut| strut.style.fit),
                // As the layout indents it: the run that starts the container's content.
                indent: match strut {
                    Some(strut) if starts == Some(first) && !lettered => {
                        strut.style.indent.lines(inline_size)[0]
                    }
                    Some(strut) if starts != Some(first) => {
                        strut.style.indent.lines(inline_size)[2]
                    }
                    _ => 0.0,
                },
            };
            // A run the columns broke between its lines starts where its first line went, and each later group of
            // them moves by its own shift; the others are laid out where the block's lines are. The runs come in the
            // order of their children, so one step each (a run the layout kept that is not met here holds the later
            // ones back, drawn as the block's lines are: never more than one look per run).
            let (shifts, anchor) = match column_runs.get(run_at).filter(|run| run.lead == first) {
                Some(run) => {
                    run_at += 1;
                    let start = run.start as usize;
                    (
                        all_shifts.get(start..start + run.count as usize).unwrap_or(&[]),
                        Some(content_box.y + run.top),
                    )
                }
                None => (shifts, None),
            };
            // Turned, the run is set in its frame (`Turn`); a block the columns broke between its lines from where the
            // frame of its lines starts along them (a right-to-left one's first column at its end).
            let (left, anchor) = match turn {
                Some(turn) if moved.is_some() => (turn.start_of(content_box), None),
                Some(_) => (0.0, None),
                None => (content_box.x, anchor),
            };
            if fragments || told.is_some() {
                let mut sink = FragmentPainter {
                    told: told.as_deref_mut(),
                    document: self,
                    out: &mut *out,
                    shifts: Shifts::of(self, slot, content_box),
                    left,
                    containing: inline_size,
                    anchor,
                    held: anchor.is_some() || !shifts.is_empty(),
                    mode,
                    frame,
                    mirror,
                    open: [OpenBox::NONE; MAX_OPEN],
                    depth: 0,
                    lost: 0,
                    within: (u32::MAX, 0),
                    first: source.first,
                    order: 1,
                    fragments: [Fragment::NONE; MAX_FRAGMENTS],
                    count: 0,
                    line_left: f64::INFINITY,
                    line_right: f64::NEG_INFINITY,
                    text: None,
                    text_started: None,
                    turn,
                    seed: None,
                    placed: None,
                    middle: None,
                    fit: 1.0,
                };
                lay_out_in_frame(&breaker, &mut sink, shifts, mirror.is_some());
                sink.end();
                if let Some(replay) = &replay {
                    replay.next.set(0);
                }
            }
            if told.is_some() {
                child = end;
                continue;
            }
            let mut sink = RunPainter {
                document: self,
                out: &mut *out,
                shifts: Shifts::of(self, slot, content_box),
                left,
                anchor,
                kept: anchor.is_some() || !shifts.is_empty(),
                mode,
                current: None,
                turn,
                seed: None,
                placed: None,
                held: [None; TURNED_PER_LINE],
                holding: 0,
                middle: 0.0,
                fit: 1.0,
            };
            lay_out_moved(&breaker, &mut sink, shifts, mirror, clamped as usize);
            sink.end();
            child = end;
        }
    }

    /// Whether an inline-level child of a block container actually has any inline box or text run with a background
    /// or borders (`has_paint`), avoiding a redundant `FragmentPainter` line-breaking pass for plain styled spans.
    fn has_fragments(&self, child: u32) -> bool {
        let style = &self.styles[child as usize];
        let layout = &style.layout;
        if !layout.inline || layout.display != Display::Block || style.content.is_some() {
            return false;
        }
        if has_paint(style) {
            return true;
        }
        let boxes = self.boxes();
        let Some(mut cur) = boxes.first_child(child) else {
            return false;
        };
        let mut budget = self.live_count;
        loop {
            if budget == 0 {
                return true;
            }
            budget -= 1;
            let st = &self.styles[cur as usize];
            let ly = &st.layout;
            let in_line = ly.display != Display::None
                && !ly.position.out_of_flow()
                && ly.inline
                && ly.display == Display::Block
                && st.content.is_none();
            if in_line && has_paint(st) {
                return true;
            }
            let descend = in_line && st.text.is_none() && !st.line_break;
            if descend && let Some(first) = boxes.first_child(cur) {
                cur = first;
                continue;
            }
            let Some(next) = boxes.after_subtree(cur, child) else {
                return false;
            };
            cur = next;
        }
    }

    /// Whether a node is on its container's first line only, in place of another (`contain::FIRST_LINE`).
    fn first_line_node(&self, slot: u32) -> bool {
        let layout = &self.styles[slot as usize].layout;
        layout.display == Display::None && layout.contain & crate::flex::contain::FIRST_LINE != 0
    }

    /// What is on the first line in place of the text, or the break, `slot`.
    fn stand_in(&self, slot: u32) -> Option<u32> {
        self.boxes().next_sibling(slot).filter(|&next| self.first_line_node(next))
    }

    /// What gives the inline box `slot` its look on the first line.
    fn dressing(&self, slot: u32) -> Option<u32> {
        self.boxes().first_child(slot).filter(|&first| self.first_line_node(first))
    }

    /// The font a box's inline-level children align to (its strut's), as the pass reads it; `None` without a font.
    fn em(&self, slot: u32) -> Option<Em> {
        self.fitted_em(slot, 1.0)
    }

    /// `em`, on a line whose text is `fit` times as large (`text-fit`).
    fn fitted_em(&self, slot: u32, fit: f64) -> Option<Em> {
        let strut = self.styles[slot as usize].strut?;
        let font = self.font(strut.font)?;
        let style = strut.style.fitted(fit);
        let (ascent, descent) = text::content_area(font, &style);
        Some(Em {
            size: style.font_size,
            x_height: text::x_height(font, &style),
            ascent,
            descent,
            em_ascent: text::scaled_traits(font, &style).em_ascent,
        })
    }

    fn em_of(&self, slot: u32) -> Em {
        self.em(slot).unwrap_or_default()
    }

    /// An inline box's own font's line box and content area (its strut), as the pass reads them, on a line whose text is
    /// `fit` times as large (`text-fit`).
    fn inline_font(&self, slot: u32, fit: f64) -> (Option<text::LineMetrics>, (f64, f64)) {
        let Some(strut) = self.styles[slot as usize].strut else {
            return (None, (0.0, 0.0));
        };
        let style = strut.style.fitted(fit);
        match self.font(strut.font) {
            Some(font) => (Some(text::line_metrics(font, &style)), text::content_area(font, &style)),
            None => (None, (0.0, 0.0)),
        }
    }
}

/// A box's border and padding, on each side.
fn insets(layout: &crate::flex::Style, containing: f64) -> Edges {
    let padding = layout.padding.resolve(Some(containing));
    Edges {
        left: layout.border.left + padding.left,
        top: layout.border.top + padding.top,
        right: layout.border.right + padding.right,
        bottom: layout.border.bottom + padding.bottom,
    }
}

/// Half of each border.
fn half(border: Edges) -> Edges {
    Edges {
        left: border.left / 2.0,
        top: border.top / 2.0,
        right: border.right / 2.0,
        bottom: border.bottom / 2.0,
    }
}

/// Whether a box paints a background or borders.
fn has_paint(style: &Style) -> bool {
    let border = style.layout.border;
    visible(style.rgba)
        || (visible(style.border_rgba)
            && (border.left > 0.0 || border.top > 0.0 || border.right > 0.0 || border.bottom > 0.0))
}

/// A node's boxes for painting: border, padding and content boxes, the border box's radii, and whether it clips what
/// is inside it.
#[derive(Clone, Copy, Debug)]
struct Geometry {
    border_box: PaintRect,
    padding_box: PaintRect,
    content_box: PaintRect,
    radii: Radii,
    clips: bool,
    /// What it clips to when it `clips`, and that clip's corners.
    clip_box: PaintRect,
    clip_radii: Radii,
}

/// A block container's runs as the committed boxes give them: atomic inlines' margin boxes and baselines from their
/// boxes, text from the document.
struct PaintSource<'d> {
    document: &'d UiDocument,
    /// The document holds ruby columns or fonts with emphasis marks.
    annotated: bool,
    later_indents: [f64; 2],
    /// The document holds boxes that have their edges on each of their lines.
    clones: bool,
    /// The run's container is in a ruby column.
    columned: bool,
    /// The container's writing mode and direction, in whose terms its lines are set, and how they hold what is on them.
    frame: LineFrame,
    mode: LineMode,
    /// The length of the container's lines, which inline-level margins refer to.
    containing: f64,
    /// Whether the run goes on from an `initial-letter`.
    lettered: bool,
    /// What gives the container its style on the run's first line, when it is the container's and has its own.
    first: Option<u32>,
}

impl PaintSource<'_> {
    /// An inline box, with the edges and the font of `node`.
    fn boxed(&self, node: u32) -> Item<'_> {
        let layout = &self.document.styles[node as usize].layout;
        let margins = logical_edges(layout.margin.resolve(Some(self.containing)), self.frame);
        let inset = logical_edges(insets(layout, self.containing), self.frame);
        Item::Inline {
            start: crate::inline::edge([margins.left, inset.left, 0.0]),
            end: crate::inline::edge([inset.right, margins.right, 0.0]),
            strut: self.strut(node),
            em: self.document.em(node).map(|em| self.settled(em)),
        }
    }

    /// The line box of an inline box's own font about the lines' baseline.
    fn strut(&self, node: u32) -> Option<text::LineMetrics> {
        let (metrics, area) = self.document.inline_font(node, 1.0);
        metrics.map(|metrics| self.mode.metrics(metrics, area))
    }

    /// A font's content area about the lines' baseline.
    fn settled(&self, em: Em) -> Em {
        let (ascent, descent) = self.mode.area((em.ascent, em.descent));
        Em { ascent, descent, ..em }
    }

    /// An atomic inline: its margin box in the container's frame, and its baseline as the layout found it.
    fn atomic(&self, node: u32) -> Item<'_> {
        let document = self.document;
        let own = &document.styles[node as usize].layout;
        let turned;
        let layout = if self.frame.is_vertical() {
            turned = crate::flex::pass::frame::logical(own, self.frame, false);
            &turned
        } else {
            own
        };
        let (rect, baseline, bar) = document.slots[node as usize]
            .node
            .map_or((Rect::EMPTY, f64::NAN, 0.0), |entry| (entry.rect.unwrap_or(Rect::EMPTY), entry.baseline, f64::from(entry.scroller[3])));
        let (width, height) = if self.frame.is_vertical() { (rect.height, rect.width) } else { (rect.width, rect.height) };
        let margins = layout.margin.resolve(Some(self.containing));
        let inset = insets(layout, self.containing);
        let baseline = self.mode.atomic_baseline(
            layout,
            (!baseline.is_nan()).then_some(baseline),
            height,
            margins,
            (inset.top, inset.bottom),
            bar,
        );
        // (Without a font of its own, a percentage `vertical-align` refers to its parent's line height, which it inherits.)
        let line = match document.inline_font(node, 1.0).0 {
            None if matches!(own.vertical_align, crate::flex::VerticalAlign::Percent(_)) => {
                document.boxes().parent(node).and_then(|parent| document.inline_font(parent, 1.0).0)
            }
            line => line,
        };
        Item::Atomic {
            width: width + margins.horizontal(),
            height: height + margins.vertical(),
            baseline,
            line_height: line.map_or(0.0, |line| line.height),
        }
    }

    fn text(&self, node: u32) -> Option<Item<'_>> {
        let leaf = self.document.styles[node as usize].text.as_ref()?;
        Some(Item::Text { font: self.document.font(leaf.font)?, text: &self.document.texts[node as usize], style: &leaf.style })
    }
}

impl inline::Source for PaintSource<'_> {
    fn lettered(&self) -> bool {
        self.lettered
    }

    fn annotated(&self) -> bool {
        self.annotated
    }

    fn later_indents(&self) -> [f64; 2] {
        self.later_indents
    }

    fn clones(&self) -> bool {
        self.clones
    }

    fn unwrapped(&self, node: u32) -> bool {
        super::unwrapped(&self.document.styles[node as usize])
    }

    fn cloned(&self, node: u32) -> bool {
        self.document.styles[node as usize].multicol.as_ref().is_some_and(crate::flex::Multicol::clones)
    }

    fn columned(&self) -> bool {
        self.columned
    }

    fn annotations(&self, node: u32) -> Option<inline::Annotations> {
        let style = self.document.styles.get(node as usize)?;
        let layout = &style.layout;
        if layout.contain & crate::flex::contain::RUBY_COLUMN == 0 {
            let strut = style.strut?;
            let text::FontTraits { over, under, .. } = text::scaled_traits(self.document.font(strut.font)?, &strut.style);
            return (over > 0.0 || under > 0.0).then_some(inline::Annotations { over, under, base: None, ruby: None });
        }
        let margins = logical_edges(layout.margin.resolve(Some(self.containing)), self.frame);
        let sides = if self.mode.turned() { (margins.bottom, margins.top) } else { (margins.top, margins.bottom) };
        Some(inline::Annotations::of(sides, self.settled(self.document.em_of(node)), &layout.inset, layout.basis))
    }

    fn combined(&self, node: u32) -> Option<(&str, (text::TextWrap, bool))> {
        if !self.mode.central() {
            return None;
        }
        let document = self.document;
        inline::combined_text(node, |at| inline::Source::first_child(self, at), |at| {
            let leaf = document.styles.get(at as usize)?.text.as_ref()?;
            Some((&document.texts[at as usize], &leaf.style))
        })
    }

    fn central(&self) -> bool {
        self.mode.central()
    }

    fn turned_over(&self) -> bool {
        self.mode.turned()
    }

    fn text_metrics(&self, font: &Font, style: &text::TextStyle) -> text::LineMetrics {
        let metrics = text::line_metrics(font, style);
        if self.mode.central() { self.mode.metrics(metrics, text::content_area(font, style)) } else { metrics }
    }

    fn text_area(&self, font: &Font, style: &text::TextStyle) -> (f64, f64) {
        self.mode.area(text::content_area(font, style))
    }

    fn fitted(&self, node: u32, fit: f64) -> (Option<text::LineMetrics>, Option<Em>) {
        let (metrics, area) = self.document.inline_font(node, fit);
        (metrics.map(|metrics| self.mode.metrics(metrics, area)), self.document.fitted_em(node, fit).map(|em| self.settled(em)))
    }

    fn first_line(&self) -> Option<(Option<text::LineMetrics>, Em)> {
        let node = self.first?;
        Some((self.strut(node), self.settled(self.document.em_of(node))))
    }

    // (As the layout's, `flex/pass/inline_run.rs`.)
    fn first_item(&self, node: u32) -> Item<'_> {
        let document = self.document;
        let style = &document.styles[node as usize];
        let holds = || document.boxes().first_child(node).is_some();
        if document.first_line_node(node) {
            return match self.text(node) {
                Some(text) => text,
                None if holds() => Item::Inline { start: 0.0, end: 0.0, strut: None, em: None },
                None => Item::Skip,
            };
        }
        match document.stand_in(node) {
            Some(first) if style.line_break => return Item::Break { strut: self.strut(first) },
            Some(_) => return Item::Skip,
            None => {}
        }
        match document.dressing(node) {
            Some(first) if style.layout.inline && style.layout.display == Display::Block => self.boxed(first),
            _ => self.item(node),
        }
    }

    fn first_vertical_align(&self, node: u32) -> crate::flex::VerticalAlign {
        self.vertical_align(self.document.stand_in(node).or_else(|| self.document.dressing(node)).unwrap_or(node))
    }

    fn spaced(&self, node: u32) -> bool {
        self.document.styles[node as usize].layout.contain & crate::flex::contain::SPACED != 0
    }

    fn embedding(&self, node: u32) -> Option<(crate::text::UnicodeBidi, bool)> {
        let style = self.document.styles.get(node as usize)?;
        let bidi = style.strut?.style.bidi;
        (bidi != crate::text::UnicodeBidi::Normal)
            .then_some((bidi, style.layout.text_direction == crate::flex::Direction::Rtl))
    }

    fn item(&self, node: u32) -> Item<'_> {
        let document = self.document;
        let style = &document.styles[node as usize];
        let Some(entry) = document.slots[node as usize].node else {
            return Item::Skip;
        };
        let layout = &style.layout;
        let kind = kind_of(
            layout,
            || document.boxes().first_child(node).is_some(),
            || style.line_break || style.text.is_some_and(|leaf| document.font(leaf.font).is_some()),
            || style.is_measured(),
        );
        match kind {
            InlineKind::Text if style.line_break => Item::Break { strut: self.strut(node) },
            InlineKind::Text => self.text(node).unwrap_or(Item::Skip),
            InlineKind::Box => self.boxed(node),
            InlineKind::Atomic => self.atomic(node),
            // A block in an inline box: a line of its own (what its margins are, once those of its blocks collapsed through
            // them, the box does not say: what comes after it is placed from its own box, `Sink::block`).
            InlineKind::Block => {
                let rect = entry.rect.unwrap_or(Rect::EMPTY);
                let margins = logical_edges(layout.margin.resolve(Some(self.containing)), self.frame);
                let (width, height) = if self.frame.is_vertical() { (rect.height, rect.width) } else { (rect.width, rect.height) };
                Item::Block {
                    width: width + margins.horizontal(),
                    height: height + margins.vertical(),
                    margins: [margins.top, margins.bottom],
                    baselines: [f64::NAN; 2],
                    through: false,
                }
            }
            InlineKind::Other | InlineKind::First => Item::Skip,
        }
    }

    fn stops(&self, container: u32) -> Option<text::Stops> {
        super::stops(&self.document.styles[container as usize], &self.document.fonts)
    }

    fn overrides(&self, container: u32) -> bool {
        inline::Source::embedding(self, container).is_some_and(|(bidi, rtl)| rtl && bidi.overrides())
    }

    fn right_to_left(&self, container: u32) -> bool {
        self.document.styles.get(container as usize).is_some_and(|style| style.layout.text_direction == crate::flex::Direction::Rtl)
    }

    fn parts(&self, node: u32) -> bool {
        self.document.styles.get(node as usize).map(|style| &style.layout).is_some_and(|style| {
            style.display != Display::None && (style.position.out_of_flow() || style.float != crate::flex::Float::None)
        })
    }

    fn floating(&self, node: u32) -> bool {
        self.document.styles.get(node as usize).map(|style| &style.layout).is_some_and(|style| {
            style.display != Display::None && !style.position.out_of_flow() && style.float != crate::flex::Float::None
        })
    }

    fn hollow(&self, node: u32) -> bool {
        self.document.styles.get(node as usize).and_then(|style| style.strut).is_some_and(|strut| strut.style.hollow)
    }

    fn edged(&self, node: u32, end: bool) -> bool {
        let inset = logical_edges(insets(&self.document.styles[node as usize].layout, self.containing), self.frame);
        if end { inset.right != 0.0 } else { inset.left != 0.0 }
    }

    fn first_child(&self, node: u32) -> Option<u32> {
        self.document.boxes().first_child(node)
    }

    fn next_sibling(&self, node: u32) -> Option<u32> {
        self.document.boxes().next_sibling(node)
    }

    fn parent(&self, node: u32) -> Option<u32> {
        self.document.boxes().parent(node)
    }

    fn vertical_align(&self, node: u32) -> crate::flex::VerticalAlign {
        self.document.styles[node as usize].layout.vertical_align
    }

    fn clear(&self, node: u32) -> crate::flex::Clear {
        self.document.styles[node as usize].layout.clear
    }
}

/// How deep inline boxes nest for their fragments to be painted, and how many fragments a line holds before they are
/// painted as they come rather than in tree order.
const MAX_OPEN: usize = 32;
const MAX_FRAGMENTS: usize = 64;

/// An inline box open on the line being painted.
#[derive(Clone, Copy)]
struct OpenBox {
    node: u32,
    /// Its place in tree order: a line's fragments are painted in it.
    order: u32,
    /// Its start border edge, on the line that edge is on (`first`).
    left: f64,
    first: bool,
    /// From where to where what it holds reaches on the line.
    from: f64,
    to: f64,
    /// Its end border edge, when it has one on the line and goes on to the next.
    end: Option<f64>,
    /// Its baseline where its start edge is (NaN on the lines after), and how much lower than the line's it is: it is moved so
    /// on each of its lines (`vertical-align`).
    baseline: f64,
    lower: f64,
}

impl OpenBox {
    const NONE: OpenBox = OpenBox {
        node: u32::MAX,
        order: 0,
        left: 0.0,
        first: false,
        from: f64::INFINITY,
        to: f64::NEG_INFINITY,
        end: None,
        baseline: f64::NAN,
        lower: 0.0,
    };
}

/// An inline box's (or a painted text run's) part on one line: its border box between `left` and `right` (from
/// the content box's left), around its content area on `baseline` (in the run); `first` and `last` when its start
/// and end edges are on the line.
#[derive(Clone, Copy)]
struct Fragment {
    node: u32,
    /// The box it is of, when `node` is what a first line has for it.
    of: u32,
    order: u32,
    left: f64,
    right: f64,
    baseline: f64,
    first: bool,
    last: bool,
}

impl Fragment {
    const NONE: Fragment = Fragment {
        node: u32::MAX,
        of: u32::MAX,
        order: 0,
        left: 0.0,
        right: 0.0,
        baseline: 0.0,
        first: false,
        last: false,
    };
}

/// Where an inline box or a text is on one of its container's lines: its border box there, as laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LineBox {
    pub(super) slot: u32,
    pub(super) rect: PaintRect,
}

#[cfg(test)]
thread_local! {
    /// The containers whose lines were set to be told (`UiDocument::told_lines`): held to a count.
    pub(crate) static LINES_TOLD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The boxes one container's lines may give (20 MB of them): each of its texts is on as many as it has lines, and each inline
/// box on as many as what it holds, those deep in one another each on all of them.
const MOST_TOLD: usize = 1 << 19;

/// The boxes a container's lines give when they are asked and not painted (`UiDocument::told_lines`), and how many more
/// there may be.
struct Told {
    boxes: Vec<LineBox>,
    room: usize,
    lost: bool,
}

impl Told {
    fn tell(&mut self, slot: u32, rect: PaintRect) {
        self.lost |= self.room == 0 || self.boxes.try_reserve(1).is_err();
        if !self.lost {
            self.room -= 1;
            self.boxes.push(LineBox { slot, rect });
        }
    }
}

/// Paints a run's inline boxes' fragments (and those of text runs with a background or borders), line by line in tree
/// order, before its text: a fragment has its box's background and its top and bottom borders, its left border and
/// left corners on the line the box starts on, its right ones on the line it ends on (`box-decoration-break: slice`).
/// How far the relatively positioned inline boxes of a container's lines move what they hold.
#[derive(Clone, Copy)]
struct Shifts {
    container: u32,
    width: Option<f64>,
    height: Option<f64>,
}

impl Shifts {
    fn of(document: &UiDocument, container: u32, content_box: PaintRect) -> Shifts {
        // A percentage across the lines is of the container's size there when that is its own, not one of what it holds.
        let across = document.slots[container as usize].node.is_some_and(|node| node.definite);
        let vertical = document.styles[container as usize].layout.writing_mode.is_vertical();
        Shifts {
            container,
            width: (across || !vertical).then_some(content_box.width),
            height: (across || vertical).then_some(content_box.height),
        }
    }

    /// The offsets of `node`'s inline boxes, its own included, up to the container.
    fn at(self, document: &UiDocument, node: u32) -> (f64, f64) {
        let (mut x, mut y) = (0.0, 0.0);
        let mut current = node;
        for _ in 0..DEPTH {
            if current == self.container {
                break;
            }
            let layout = &document.styles[current as usize].layout;
            if layout.inline && layout.display == Display::Block {
                let (dx, dy) = layout.relative_offset(self.width, self.height);
                x += dx;
                y += dy;
            }
            let Some(parent) = document.slots[current as usize]
                .node
                .and_then(|node| node.parent)
            else {
                break;
            };
            current = parent;
        }
        (x, y)
    }
}

/// How a vertical container's runs reach the page (CSS Writing Modes 3 §7.1). They are set in the container's own
/// frame, lines as long as its content box is high, then each line is turned a quarter: its glyphs sideways, their
/// tops to the line's over side (the right in `vertical-rl`, `vertical-lr` and `sideways-rl`, the left in
/// `sideways-lr`). A run's frame: `u` along its lines from their start, `v` across them from the run's top.
#[derive(Clone, Copy, Debug)]
struct Turn {
    mode: crate::flex::WritingMode,
    /// The container's content box on the page, as laid out.
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// The scroll offsets and transformations of the boxes it is inside (`Counting::shift`), applied after the turn.
    caller: Map,
}

impl Turn {
    fn of(mode: crate::flex::WritingMode, content_box: PaintRect, caller: Map) -> Option<Turn> {
        mode.is_vertical().then_some(Turn {
            mode,
            x: content_box.x,
            y: content_box.y,
            width: content_box.width,
            height: content_box.height,
            caller,
        })
    }

    /// Where the run's top stands across the lines (`v` 0, as `matrix` takes it), from the first text leaf it sets:
    /// its box on the page (`left`, `width` wide, not moved by its inline boxes: its lines' content areas) starts, on
    /// the block's start side, with its first line's, whose glyphs are set on `baseline` (from the run's top) with
    /// `ascent` and `descent` in the line whose middle is `center`. The glyphs' tops face the over side.
    fn anchor(self, left: f64, width: f64, baseline: f64, ascent: f64, descent: f64, center: f64) -> f64 {
        use crate::flex::WritingMode;
        match self.mode {
            // The first line on the left, its baseline `descent` in.
            WritingMode::VerticalLr => left + descent - self.x - 2.0 * center + baseline,
            // The first line on the left, its baseline `ascent` in.
            WritingMode::SidewaysLr => left + ascent - self.x - baseline,
            // The first line on the right, its baseline `ascent` in.
            _ => self.x + self.width - (left + width) + ascent - baseline,
        }
    }

    /// The matrix from the run's frame to the page for the line whose middle is `center` (from the run's top).
    /// `vertical-rl` and `sideways-rl` stack their lines leftwards: a quarter turn clockwise about the content box's
    /// top right. `vertical-lr` stacks them rightwards with their over side still on the right: each line turned
    /// clockwise in its own place. `sideways-lr` sets them bottom to top: a quarter turn anticlockwise about the bottom
    /// left. Composed with `caller`, as a transformed box's is (`Painter::paint_node`).
    fn matrix(self, anchor: f64, center: f64) -> [f64; 6] {
        use crate::flex::WritingMode;
        let [a, b, c, d, e, f] = match self.mode {
            WritingMode::VerticalLr => [0.0, 1.0, -1.0, 0.0, self.x + anchor + 2.0 * center, self.y],
            WritingMode::SidewaysLr => [0.0, -1.0, 1.0, 0.0, self.x + anchor, self.y + self.height],
            _ => [0.0, 1.0, -1.0, 0.0, self.x + self.width - anchor, self.y],
        };
        let m = self.caller;
        [m.sx * a, m.sy * b, m.sx * c, m.sy * d, m.sx * e + m.tx, m.sy * f + m.ty]
    }

    /// Where `frame`, a part of the content box on the page, starts along the lines, from where the box does.
    fn start_of(self, frame: PaintRect) -> f64 {
        match self.mode {
            crate::flex::WritingMode::SidewaysLr => (self.y + self.height) - (frame.y + frame.height),
            _ => frame.y - self.y,
        }
    }

    /// A rectangle of the run's frame on the page as laid out (a quarter turn: a rectangle still), in the line whose matrix is
    /// `matrix(placed, center)`.
    fn on_page(self, placed: f64, center: f64, rect: PaintRect) -> PaintRect {
        let [a, b, c, d, e, f] = Turn { caller: Map::IDENTITY, ..self }.matrix(placed, center);
        let corner = |x: f64, y: f64| (a * x + c * y + e, b * x + d * y + f);
        let (from, to) = (corner(rect.x, rect.y), corner(rect.x + rect.width, rect.y + rect.height));
        PaintRect { x: from.0.min(to.0), y: from.1.min(to.1), width: (to.0 - from.0).abs(), height: (to.1 - from.1).abs() }
    }

    /// An offset on the page (`Shifts::at`) in the run's frame: along the lines, across them.
    fn along(self, (dx, dy): (f64, f64)) -> (f64, f64) {
        match self.mode {
            crate::flex::WritingMode::SidewaysLr => (-dy, dx),
            _ => (dy, -dx),
        }
    }

    /// A box's edges on the page in the run's frame: `left` its line-start edge, `top` its over edge.
    fn edges(self, edges: Edges) -> Edges {
        match self.mode {
            crate::flex::WritingMode::SidewaysLr => Edges {
                left: edges.bottom,
                top: edges.left,
                right: edges.top,
                bottom: edges.right,
            },
            _ => Edges {
                left: edges.top,
                top: edges.right,
                right: edges.bottom,
                bottom: edges.left,
            },
        }
    }
}

/// What a turned run's painter holds until its line ends (`Turn`): the commands of one line, drawn through the line's
/// matrix once its middle is known (`vertical-lr` turns each line in its own place). Past this many, the line's
/// commands are drawn about their own text's middle.
const TURNED_PER_LINE: usize = 16;

/// The first text leaf a turned run sets, from which its frame is placed (`Turn::anchor`): its node and baseline.
type Seed = Option<(u32, f64)>;

/// The first text leaf of a turned run, if it has a box: what places the run's frame.
fn seed_of(document: &UiDocument, node: u32, baseline: f64) -> Seed {
    let placed = document.slots[node as usize].node.and_then(|entry| entry.rect).is_some();
    (placed && document.styles[node as usize].text.is_some()).then_some((node, baseline))
}

/// Where a turned run's top stands across its lines (`Turn::anchor`), from its seed set in the line whose middle is
/// `center`.
fn placed(document: &UiDocument, turn: Turn, mode: LineMode, shifts: Shifts, seed: Seed, center: f64) -> Option<f64> {
    let (node, baseline) = seed?;
    let rect = document.slots[node as usize].node?.rect?;
    let leaf = document.styles[node as usize].text?;
    let font = document.font(leaf.font)?;
    let (ascent, descent) = mode.area(text::content_area(font, &leaf.style));
    // Where its box would be, not moved by the inline boxes it is in.
    let moved = shifts.at(document, node).0;
    Some(turn.anchor(rect.x - moved, rect.width, baseline, ascent, descent, center)).filter(|anchor| anchor.is_finite())
}

struct FragmentPainter<'d, 'a, 'b, S: PaintSink> {
    document: &'d UiDocument,
    /// The fragments of all its boxes and texts are told, and none is painted.
    told: Option<&'a mut Told>,
    out: &'a mut Counting<'b, S>,
    shifts: Shifts,
    /// The container's content box's left and width.
    left: f64,
    containing: f64,
    /// From the run's coordinates to absolute ones, vertically (as `RunPainter`'s).
    anchor: Option<f64>,
    /// The anchor is the whole run's (its lines are broken over columns): no box in it says where the next is.
    held: bool,
    /// The container's frame, in whose terms the lines come: from their start, whatever side it is on; the length of the
    /// lines when that is the right (or the bottom) one.
    mode: LineMode,
    frame: LineFrame,
    mirror: Option<f64>,
    open: [OpenBox; MAX_OPEN],
    depth: usize,
    /// Boxes open beyond `MAX_OPEN` (not painted).
    lost: usize,
    /// The last piece's node, and which of the open boxes it is in (a bit each).
    within: (u32, u32),
    /// While the container's first line is set, when it has a style of its own: what gives it to it.
    first: Option<u32>,
    order: u32,
    fragments: [Fragment; MAX_FRAGMENTS],
    count: usize,
    /// What the line holds so far, from its start to its end.
    line_left: f64,
    line_right: f64,
    /// A painted text run's fragment on this line, and the last such run that had one.
    text: Option<Fragment>,
    text_started: Option<u32>,
    /// In a vertical container, as `RunPainter`'s: how its lines are turned, the leaf that places them, where, and the
    /// middle of the line being painted.
    turn: Option<Turn>,
    seed: Seed,
    placed: Option<f64>,
    middle: Option<f64>,
    /// The current line's (`inline::Run::fit`).
    fit: f64,
}

impl<S: PaintSink> FragmentPainter<'_, '_, '_, S> {
    /// What an inline box looks like on the line being set: itself, or what a first line has for it.
    fn look(&self, node: u32) -> u32 {
        self.first.and_then(|_| self.document.dressing(node)).unwrap_or(node)
    }

    /// A piece of the line, `node`'s, reaches from there to there: it is in the open boxes around it, which are not all
    /// those open on a line the bidi algorithm reorders.
    fn hold(&mut self, node: u32, from: f64, to: f64) {
        self.line_left = self.line_left.min(from);
        self.line_right = self.line_right.max(to);
        if self.depth == 0 {
            return;
        }
        if self.within.0 != node {
            self.within = (node, self.around(node));
        }
        let mut inside = self.within.1;
        while inside != 0 {
            let open = &mut self.open[inside.trailing_zeros() as usize];
            (open.from, open.to) = (open.from.min(from), open.to.max(to));
            inside &= inside - 1;
        }
    }

    /// The open boxes `node` is in.
    #[inline(never)]
    fn around(&self, node: u32) -> u32 {
        let boxes = self.document.boxes();
        let (mut inside, mut left) = (0, self.depth);
        let mut at = boxes.parent(node);
        for _ in 0..DEPTH {
            let Some(parent) = at.filter(|_| left > 0) else { break };
            if let Some(index) = self.open[..left].iter().rposition(|open| open.node == parent) {
                inside |= 1 << index;
                left = index;
            }
            at = boxes.parent(parent);
        }
        inside
    }

    /// A piece of a text: it extends the text's own fragment when it has one.
    fn cover(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.hold(node, x, x + width);
        if !has_paint(&self.document.styles[node as usize]) && self.told.is_none() {
            return;
        }
        match self.text.as_mut() {
            Some(fragment) if fragment.node == node => fragment.right = x + width,
            _ => {
                self.flush_text(true);
                let first = self.text_started != Some(node);
                self.text_started = Some(node);
                self.text = Some(Fragment {
                    node,
                    of: node,
                    order: self.order,
                    left: x,
                    right: x + width,
                    baseline,
                    first,
                    last: false,
                });
                self.order += 1;
            }
        }
    }

    fn anchor_at(&mut self, node: u32, baseline: f64) {
        if self.turn.is_some() {
            if self.seed.is_none() {
                self.seed = seed_of(self.document, node, baseline);
                self.anchor = self.seed.map(|_| 0.0);
            }
        } else if self.anchor.is_none() {
            // Where its box would be, not moved by the inline boxes it is in.
            let moved = self.shifts.at(self.document, node).1;
            let entry = self.document.slots[node as usize].node;
            let first = entry.and_then(|entry| Some(entry.rect?.y + entry.baseline));
            self.anchor = first
                .filter(|first| first.is_finite())
                .map(|first| first - moved - baseline);
        }
    }

    fn push(&mut self, fragment: Fragment) {
        if self.count == MAX_FRAGMENTS {
            // Too many on one line to order: paint it now.
            self.paint(fragment);
            return;
        }
        self.fragments[self.count] = fragment;
        self.count += 1;
    }

    fn flush_text(&mut self, last: bool) {
        if let Some(mut fragment) = self.text.take() {
            fragment.last = last;
            self.push(fragment);
        }
    }

    /// Paint the line's fragments in tree order.
    fn paint_line(&mut self) {
        let fragments = &mut self.fragments[..self.count];
        fragments.sort_unstable_by_key(|fragment| fragment.order);
        for index in 0..self.count {
            let fragment = self.fragments[index];
            self.paint(fragment);
        }
        self.count = 0;
    }

    fn paint(&mut self, fragment: Fragment) {
        let Some(anchor) = self.anchor else {
            return;
        };
        // From the lines' start to the page's left (a line's, turned).
        let fragment = match self.mirror {
            Some(width) => Fragment {
                left: width - fragment.right,
                right: width - fragment.left,
                first: fragment.last,
                last: fragment.first,
                ..fragment
            },
            None => fragment,
        };
        let document = self.document;
        let style = &document.styles[fragment.node as usize];
        let layout = &style.layout;
        let (area, inset) = match style.text {
            Some(leaf) => (
                document
                    .font(leaf.font)
                    .map_or((0.0, 0.0), |font| text::content_area(font, &leaf.style.fitted(self.fit))),
                Edges::default(),
            ),
            None => (document.inline_font(fragment.node, self.fit).1, insets(layout, self.containing)),
        };
        let area = self.mode.area(area);
        // Turned: its edges and moves in the run's frame (`Turn`).
        let inset = self.turn.map_or(inset, |turn| turn.edges(inset));
        let shift = self.shifts.at(document, fragment.node);
        let (dx, dy) = self.turn.map_or(shift, |turn| turn.along(shift));
        let baseline = anchor + fragment.baseline + dy;
        let top = baseline - area.0 - inset.top;
        let rect = PaintRect {
            x: self.left + fragment.left + dx,
            y: top,
            width: fragment.right - fragment.left,
            height: baseline + area.1 + inset.bottom - top,
        };
        if self.told.is_some() {
            return self.tell(fragment.of, rect, fragment.baseline + (area.1 - area.0) / 2.0);
        }
        if rect.is_empty() {
            return;
        }
        let node = document.id_of(fragment.node);
        let radii = clamped(
            style.border_radii().keep(fragment.first, fragment.last, fragment.last, fragment.first),
            rect,
        );
        let border = self.turn.map_or(layout.border, |turn| turn.edges(layout.border));
        let widths = Edges {
            left: if fragment.first { border.left } else { 0.0 },
            top: border.top,
            right: if fragment.last { border.right } else { 0.0 },
            bottom: border.bottom,
        };
        let bordered =
            widths.left > 0.0 || widths.top > 0.0 || widths.right > 0.0 || widths.bottom > 0.0;
        let filled = visible(style.rgba);
        let outlined = bordered && visible(style.border_rgba);
        if !filled && !outlined {
            return;
        }
        if self.turn.is_none() && self.out.elsewhere(rect) {
            return;
        }
        // Turned through its line's matrix (about its own middle when the line's is not known yet).
        let mut turned = false;
        if let Some(turn) = self.turn {
            let center = self.middle.unwrap_or(fragment.baseline + (area.1 - area.0) / 2.0);
            if self.placed.is_none() {
                self.placed = placed(document, turn, self.mode, self.shifts, self.seed, center);
            }
            let Some(placed) = self.placed else {
                return;
            };
            if self.out.part.is_some() && self.out.elsewhere(turn.on_page(placed, center, rect)) {
                return;
            }
            self.out.command(PaintCommand::PushTransform { node, matrix: turn.matrix(placed, center) });
            turned = true;
        }
        if filled {
            self.out.command(PaintCommand::Fill {
                node,
                rect,
                radii,
                rgba: style.rgba,
            });
        }
        if outlined {
            self.out.command(PaintCommand::Border {
                node,
                rect,
                radii,
                widths,
                rgba: style.border_rgba,
            });
        }
        if turned {
            self.out.command(PaintCommand::PopTransform { node });
        }
    }

    /// `slot` is at `rect` on the line, in the run's terms (`middle`: its own, when the line's is not known).
    #[inline(never)]
    fn tell(&mut self, slot: u32, rect: PaintRect, middle: f64) {
        let mut rect = rect;
        if let Some(turn) = self.turn {
            let center = self.middle.unwrap_or(middle);
            if self.placed.is_none() {
                self.placed = placed(self.document, turn, self.mode, self.shifts, self.seed, center);
            }
            let Some(placed) = self.placed else { return };
            rect = turn.on_page(placed, center, rect);
        }
        if let Some(told) = self.told.as_deref_mut() {
            told.tell(slot, rect);
        }
    }

    /// The block `node` is on a line of its own in the open boxes: they are there as wide as the lines, and as high as it.
    #[inline(never)]
    fn tell_over(&mut self, node: u32) {
        let Some(block) = self.document.slots[node as usize].node.and_then(|entry| entry.rect) else { return };
        let rect = match self.turn {
            Some(turn) => PaintRect { x: block.x, y: turn.y, width: block.width, height: turn.height },
            None => PaintRect { x: self.left, y: block.y, width: self.containing, height: block.height },
        };
        for open in &self.open[..self.depth] {
            let (dx, dy) = self.shifts.at(self.document, open.node);
            let rect = if self.turn.is_some() { PaintRect { y: rect.y + dy, ..rect } } else { PaintRect { x: rect.x + dx, ..rect } };
            if let Some(told) = self.told.as_deref_mut() {
                told.tell(open.node, rect);
            }
        }
    }

    /// The run is set: paint what is left.
    fn end(&mut self) {
        self.flush_text(true);
        self.paint_line();
    }
}

impl<S: PaintSink> inline::Sink for FragmentPainter<'_, '_, '_, S> {
    fn fit(&mut self, fit: f64) {
        self.fit = fit;
    }

    fn word(&mut self, node: u32, _text: &str, x: f64, width: f64, baseline: f64) {
        self.anchor_at(node, baseline);
        self.cover(node, x, width, baseline);
    }

    fn word_between(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64, (before, after): (f64, f64)) {
        self.word(node, text, x - before, width + before - after, baseline);
    }

    /// (The background of kept spaces is their text's.)
    fn space(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.cover(node, x, width, baseline);
    }

    fn atomic_sized(&mut self, node: u32, x: f64, top: f64, width: f64) {
        self.hold(node, x, x + width);
        // (Turned, the run is placed by its text.)
        if self.turn.is_none()
            && self.anchor.is_none()
            && let Some(rect) = self.document.slots[node as usize].node.and_then(|entry| entry.rect)
        {
            let margins = self.document.styles[node as usize].layout.margin.resolve(Some(self.containing));
            let moved = self.shifts.at(self.document, node).1;
            self.anchor = Some(rect.y - moved - margins.top - top);
        }
    }

    /// (What comes after a block is placed from its own box.)
    fn block(&mut self, node: u32, _x: f64, _top: f64) {
        if self.told.is_some() {
            self.tell_over(node);
        }
        if !self.held {
            (self.anchor, self.seed, self.placed) = (None, None, None);
        }
    }

    fn open_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.anchor_at(node, baseline);
        self.flush_text(true);
        self.hold(node, x, x + width);
        if self.depth == MAX_OPEN {
            self.lost += 1;
            return;
        }
        let layout = &self.document.styles[self.look(node) as usize].layout;
        let left = x + logical_edges(layout.margin.resolve(Some(self.containing)), self.frame).left;
        self.open[self.depth] = OpenBox { node, order: self.order, left, first: true, from: left, to: x + width, end: None, baseline, lower: 0.0 };
        self.within = (u32::MAX, 0);
        self.depth += 1;
        self.order += 1;
    }

    fn again(&mut self, node: u32, x: f64, baseline: f64, width: f64, end: bool) {
        self.anchor_at(node, baseline);
        self.flush_text(false);
        self.hold(node, x, x + width);
        let Some(index) = self.open[..self.depth].iter().rposition(|open| open.node == node) else { return };
        let layout = &self.document.styles[self.look(node) as usize].layout;
        let open = &mut self.open[index];
        if end {
            open.end = Some(x + logical_edges(insets(layout, self.containing), self.frame).right);
            open.to = open.to.max(x + width);
        } else {
            open.left = x + logical_edges(layout.margin.resolve(Some(self.containing)), self.frame).left;
            open.baseline = baseline;
            (open.first, open.from, open.to) = (true, open.left, x + width);
        }
    }

    fn close_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.flush_text(true);
        // (Not always the last opened, on a line the bidi algorithm reorders.)
        let Some(index) = self.open[..self.depth].iter().rposition(|open| open.node == node) else {
            self.lost = self.lost.saturating_sub(1);
            self.hold(node, x, x + width);
            return;
        };
        let open = self.open[index];
        self.open.copy_within(index + 1..self.depth, index);
        self.depth -= 1;
        self.within = (u32::MAX, 0);
        self.hold(node, x, x + width);
        let layout = &self.document.styles[self.look(node) as usize].layout;
        self.push(Fragment {
            node: self.look(node),
            of: node,
            order: open.order,
            left: if open.first { open.left } else { open.from.min(x) },
            right: x + logical_edges(insets(layout, self.containing), self.frame).right,
            baseline,
            first: open.first,
            last: true,
        });
    }

    fn line(&mut self, top: f64, height: f64, baseline: f64) {
        self.flush_text(false);
        // The boxes still open go on to the next line: their fragments here end with what they hold on this one.
        for index in 0..self.depth {
            if !self.open[index].baseline.is_nan() {
                self.open[index].lower = self.open[index].baseline - baseline;
            }
            let open = self.open[index];
            if open.from <= open.to {
                self.push(Fragment {
                    node: self.look(open.node),
                    of: open.node,
                    order: open.order,
                    left: if open.first { open.left } else { open.from },
                    right: open.end.unwrap_or(open.to),
                    baseline: baseline + open.lower,
                    first: open.first,
                    last: open.end.is_some(),
                });
            }
            let next = &mut self.open[index];
            (next.first, next.from, next.to, next.end, next.baseline) = (false, f64::INFINITY, f64::NEG_INFINITY, None, f64::NAN);
        }
        // A first line's own background, behind all it holds: as an inline box around it (Chromium 152
        // `line_box_fragment_painter.cc`, `PaintBackgroundBorderShadow`).
        if let Some(node) = self.first.take()
            && self.told.is_none()
            && self.line_left <= self.line_right
            && has_paint(&self.document.styles[node as usize])
        {
            self.push(Fragment { node, of: node, order: 0, left: self.line_left, right: self.line_right, baseline, first: true, last: true });
        }
        self.middle = Some(top + height / 2.0);
        self.paint_line();
        self.middle = None;
        self.line_left = f64::INFINITY;
        self.line_right = f64::NEG_INFINITY;
    }
}

/// Sets a run's words as `Text` commands: consecutive words of one text run on one line make one.
struct RunPainter<'d, 'a, 'b, S: PaintSink> {
    document: &'d UiDocument,
    out: &'a mut Counting<'b, S>,
    shifts: Shifts,
    /// The container's content box's left.
    left: f64,
    /// From the run's coordinates to absolute ones, vertically: found from the first word's run, whose box knows its
    /// first baseline.
    anchor: Option<f64>,
    /// The anchor is the whole run's, as `FragmentPainter::held`.
    kept: bool,
    mode: LineMode,
    /// The line being set: (node, baseline, its first word's x, its end, its first glyph).
    current: Option<(u32, f64, f64, f64, usize)>,
    /// In a vertical container: how its lines are turned (`Turn`; the run is set in its frame, `left` 0 and `anchor`
    /// 0), the leaf that places them, where (once known), and the line's `Text` commands held until it ends, with the
    /// middle of the last one's text.
    turn: Option<Turn>,
    seed: Seed,
    placed: Option<f64>,
    held: [Option<PaintCommand>; TURNED_PER_LINE],
    holding: usize,
    middle: f64,
    /// The current line's (`inline::Run::fit`).
    fit: f64,
}

impl<S: PaintSink> RunPainter<'_, '_, '_, S> {
    /// A turned run's command, held until its line ends (drawn about the middle of its own text past
    /// `TURNED_PER_LINE`).
    fn hold(&mut self, command: PaintCommand, middle: f64) {
        if self.holding == TURNED_PER_LINE {
            self.turned(self.middle);
        }
        self.held[self.holding] = Some(command);
        self.holding += 1;
        self.middle = middle;
    }

    /// The line's held commands, each through the line's matrix (the line's middle at `center`).
    fn turned(&mut self, center: f64) {
        let Some(turn) = self.turn else {
            return;
        };
        if self.placed.is_none() {
            self.placed = placed(self.document, turn, self.mode, self.shifts, self.seed, center);
        }
        let held = std::mem::take(&mut self.holding);
        let Some(anchor) = self.placed else {
            return;
        };
        let matrix = turn.matrix(anchor, center);
        for index in 0..held {
            if let Some(command @ PaintCommand::Text { node, line, .. }) = self.held[index].take()
                && !(self.out.part.is_some() && self.out.elsewhere(turn.on_page(anchor, center, line)))
            {
                self.out.command(PaintCommand::PushTransform { node, matrix });
                self.out.command(command);
                self.out.command(PaintCommand::PopTransform { node });
            }
        }
    }

    /// The run is set: what is left of its last line.
    fn end(&mut self) {
        self.flush();
        self.turned(self.middle);
    }

    fn flush(&mut self) {
        let Some((slot, baseline, start, end, first_glyph)) = self.current.take() else {
            return;
        };
        let document = self.document;
        let style = &document.styles[slot as usize];
        let (Some(leaf), Some(anchor)) = (style.text, self.anchor) else {
            return;
        };
        let Some(font) = document.font(leaf.font) else {
            return;
        };
        if !visible(style.text_rgba) {
            return;
        }
        let set_in = leaf.style.fitted(self.fit);
        let metrics = text::line_metrics(font, &set_in);
        let shift = self.shifts.at(document, slot);
        let (dx, dy) = self.turn.map_or(shift, |turn| turn.along(shift));
        // Its glyphs' own baseline, which is not the lines' where that is the central one.
        let area = text::content_area(font, &set_in);
        let set = baseline + anchor + area.0 - self.mode.area(area).0;
        let baseline = set + dy;
        let glyphs = self.out.counts.glyphs;
        let command = PaintCommand::Text {
            node: document.id_of(slot),
            line: PaintRect {
                x: self.left + start + dx,
                y: baseline - metrics.baseline,
                width: end - start,
                height: metrics.height,
            },
            baseline,
            font: leaf.font,
            font_size: set_in.font_size,
            rgba: style.text_rgba,
            first_glyph: saturate(first_glyph),
            glyph_count: saturate(glyphs - first_glyph),
        };
        match self.turn {
            Some(_) => self.hold(command, set - metrics.baseline + metrics.height / 2.0),
            None => {
                if let PaintCommand::Text { line, .. } = command
                    && !self.out.elsewhere(line)
                {
                    self.out.command(command);
                }
            }
        }
    }
}

/// Forwards a word's glyphs.
struct GlyphsOut<'a, 'b, S: PaintSink>(&'a mut Counting<'b, S>, text::TextOrientation);

impl<S: PaintSink> LineSink for GlyphsOut<'_, '_, S> {
    fn glyph(&mut self, character: char, x: f64) {
        self.0.glyph(PaintGlyph { character, x, upright: self.1.stands(character) });
    }

    fn end_line(&mut self, _x: f64, _width: f64) {}
}

impl<S: PaintSink> inline::Sink for RunPainter<'_, '_, '_, S> {
    fn fit(&mut self, fit: f64) {
        self.fit = fit;
    }

    /// A line ends its text: a `Text` command is one line of a text leaf, even where the next line sits on the same
    /// baseline (the lines of a block the columns broke, each at the top of its column).
    fn line(&mut self, top: f64, height: f64, _baseline: f64) {
        self.flush();
        self.turned(top + height / 2.0);
    }

    /// (What comes after a block is placed from its own box.)
    fn block(&mut self, _node: u32, _x: f64, _top: f64) {
        if !self.kept {
            (self.anchor, self.seed, self.placed) = (None, None, None);
        }
    }

    /// White space the line keeps: the text run it is in covers it (a run of its own when it is all its leaf has on the
    /// line), so the host draws the leaf's decorations under it as Edge does (`Text::line`). It has no glyph.
    fn space(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        match self.current {
            Some((slot, _, _, ref mut end, _)) if slot == node => *end = end.max(x + width),
            _ => {
                self.flush();
                self.current = Some((node, baseline, x, x + width, self.out.counts.glyphs));
            }
        }
    }

    fn hyphen(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        self.set(node, text, x, width, baseline, true);
    }

    fn word(&mut self, node: u32, word: &str, x: f64, width: f64, baseline: f64) {
        self.set(node, word, x, width, baseline, false);
    }
}

impl<S: PaintSink> RunPainter<'_, '_, '_, S> {
    /// A word's glyphs, or those of the hyphen its line ends with.
    #[inline]
    fn set(&mut self, node: u32, word: &str, x: f64, width: f64, baseline: f64, hyphen: bool) {
        let document = self.document;
        if self.turn.is_some() {
            // Set in its frame: placed by the first leaf that has a box (`Turn::anchor`).
            if self.seed.is_none() {
                self.seed = seed_of(document, node, baseline);
                self.anchor = self.seed.map(|_| 0.0);
            }
        } else if self.anchor.is_none() {
            let moved = self.shifts.at(document, node).1;
            let entry = document.slots[node as usize].node;
            let first = entry.and_then(|entry| Some(entry.rect?.y + entry.baseline));
            self.anchor = first
                .filter(|first| first.is_finite())
                .map(|first| first - moved - baseline);
        }
        let glyphs = self.out.counts.glyphs;
        match self.current {
            // (A run of white space so far, `space`, takes its word's baseline.)
            Some((slot, ref mut line, _, ref mut end, first)) if slot == node && (*line == baseline || first == glyphs) => {
                *line = baseline;
                *end = x + width;
            }
            _ => {
                self.flush();
                self.current = Some((node, baseline, x, x + width, glyphs));
            }
        }
        let style = &document.styles[node as usize];
        if let Some(leaf) = style.text
            && visible(style.text_rgba)
            && let Some(font) = document.font(leaf.font)
        {
            let shift = self.shifts.at(document, node);
            let dx = self.turn.map_or(shift, |turn| turn.along(shift)).0;
            let set_in = leaf.style.fitted(self.fit);
            text::place_word(
                font,
                &if hyphen { text::hyphen_style(&set_in) } else { set_in },
                word,
                self.left + x + dx,
                &mut GlyphsOut(&mut *self.out, if self.turn.is_some() { leaf.style.orientation } else { text::TextOrientation::Mixed }),
            );
        }
    }
}

/// Frames and clip stacks follow the tree's depth.
const DEPTH: usize = MAX_DEPTH as usize + 1;

/// A walk that goes past the runs of children it has nothing to do with (`Painter::past`): `flow`, `positioned`, `gather`,
/// `outlines`.
#[derive(Clone, Copy)]
enum Skips {
    Flow,
    Placed,
    Layers,
    Outlines,
}

/// Where a box goes in its stacking context (CSS 2 Appendix E).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layer {
    /// In flow and not positioned: painted with the in-flow boxes.
    Flow,
    /// Positioned with `z-index` auto: painted with the positioned boxes, not a stacking context.
    Positioned,
    /// A stacking context in this layer of its parent context.
    Context(i32),
}

impl UiDocument {
    /// Where a node is painted in its stacking context: a positioned box, or a flex item, with an integer
    /// `z-index` makes a context of its own (CSS 2 §9.9.1, Flexbox §5.4); a fixed box always does (as Chromium).
    pub(super) fn layer(&self, slot: u32) -> Layer {
        let style = &self.styles[slot as usize];
        // Without a box, no position, no z-index: what it holds is painted as its parent's.
        if style.layout.display == Display::Contents {
            return Layer::Flow;
        }
        // A fixed box always is a context (as Chromium); so is a transformed one (CSS Transforms 1 §3, document ABI
        // 37), a sticky one (CSS Positioned Layout 3 §3.4, as Chromium), one the host marks (document ABI 45:
        // `Style::stacking_context`), and one on a plane of its own (`space`).
        if matches!(style.layout.position, Position::Fixed | Position::Sticky)
            || style.transform.is_some()
            || style.stacking_context
            || self.space().is_some_and(|space| space.plane(slot).is_some())
        {
            return Layer::Context(style.z_index.unwrap_or(0));
        }
        let positioned = style.layout.position != Position::Static;
        if let Some(z) = style.z_index {
            let flex_item = !style.layout.position.out_of_flow()
                && self.slots[slot as usize]
                    .node
                    .and_then(|node| node.parent)
                    .is_some_and(|parent| {
                        self.styles[parent as usize].layout.display == Display::Flex
                    });
            if positioned || flex_item {
                return Layer::Context(z);
            }
        }
        if positioned {
            Layer::Positioned
        } else {
            Layer::Flow
        }
    }
}

impl UiDocument {
    /// Whether a box is painted whole in its turn (`Painter::atomic`).
    pub(super) fn is_atomic(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        let layout = &style.layout;
        if layout.float != crate::flex::Float::None || (layout.inline && (layout.display != Display::Block || style.content.is_some())) {
            return true;
        }
        let parent = self.slots[slot as usize].node.as_ref().and_then(|node| node.parent);
        parent.is_some_and(|parent| matches!(self.styles[parent as usize].layout.display, Display::Flex | Display::Grid))
    }
}

/// What of the boxes in the flow is painted now, in a stacking context, a positioned box or a box painted whole (CSS 2, appendix
/// E.2, steps 4, 5 and 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    /// No float among them: each with what is set in it, in tree order.
    All,
    /// The backgrounds and the borders of the blocks.
    Blocks,
    /// The floats, each whole.
    Floats,
    /// What is set in lines, the boxes in them, the items of a flex box or a grid, what the host draws.
    Lines,
}

/// A stacking context gathered for its layer: its `z-index`, its place among those gathered with it (tree order),
/// and its slot.
pub(crate) type Gathered = (i32, u32, u32);

#[cfg(test)]
thread_local! {
    /// The nodes the last paint's layer walks visited (`Painter::gather` and the chains of `layers_of`): the audit of
    /// document ABI 45, H1, held to a count instead of a clock.
    pub(crate) static LAYER_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Paints take `layers_by_walks`, the walk of a context for each of its layers: what `layers_of` is checked against.
    pub(crate) static LAYERS_BY_WALKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The extents found (`UiDocument::extent_of`).
    pub(crate) static EXTENTS_FOUND: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many times more a paint may go through the document for parts, in place of its own (`Counting::passes`).
    pub(crate) static PARTS_PASSES: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Which stacking contexts a layer walk looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sign {
    Negative,
    Positive,
}

impl Sign {
    fn holds(self, z: i32) -> bool {
        match self {
            Sign::Negative => z < 0,
            Sign::Positive => z > 0,
        }
    }
}

/// The painter's walks over one stacking context and what they share: the sink, the frame of every node on the
/// current path (by depth, the root at 0), and the clipping ancestors a walk went through without painting, pushed
/// only once something inside them is painted.
struct Painter<'d, 'a, S: PaintSink> {
    document: &'d UiDocument,
    extents: std::cell::Ref<'d, Extents>,
    out: Counting<'a, S>,
    frames: [Frame; DEPTH],
    /// (slot, pushed, its scroll shift) for each clipping ancestor entered without painting it.
    pending: [(u32, bool, Map); DEPTH],
    pending_len: usize,
    /// Inside a fixed box, or an absolute one out of some clip: the pending clips above it are never pushed (those it is
    /// in are already).
    pending_floor: usize,
    /// Where `pending` holds the outermost clip with no room the walk is in (`usize::MAX`: none): nothing is painted
    /// there but the boxes that are out of it.
    hidden_at: usize,
    /// The document holds a `z-index`: layers other than 0 can exist.
    layers: bool,
    /// The document holds an outline (document ABI 43): the outline walks run.
    outlines: bool,
    /// The contexts gathered for the layers being painted, a stack: each `layers_of` adds its own at the end and
    /// takes them off (the document keeps the list between paints, `UiDocument::paint_layers`).
    gathered: Vec<Gathered>,
    /// By depth: the box entered without being painted on the way to the context `layers_of` is painting, and the
    /// mark to leave it with.
    chain: [(u32, Mark); DEPTH],
    /// The absolute boxes entered without being painted that are out of a clip above them, the outermost first.
    outs: [Out; DEPTH],
    outs_len: usize,
    /// The document's planes (None in one without any), and the first boxes of the 3D rendering contexts the walk is in,
    /// each with the map of what is around it.
    space: Option<&'d Space>,
    around: Around,
    starts: Vec<(u32, Map)>,
    /// The part of the innermost box drawn in parts the walk is in (`parts`).
    part: Option<Part>,
    /// What of the flow is painted (`Painter::flow_from`).
    phase: Phase,
    /// What the last paint gave of the boxes nothing changed in.
    stretches: Stretches,
    #[cfg(test)]
    visits: usize,
}

/// What `Painter::open_plane` found of a stacking context: no plane; one, pushed; or one painted already, all that shows of
/// it (its back is to the eye).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plane {
    None,
    Open,
    Behind,
}

/// Where the walk was before it entered a box, to leave it with (`Painter::leave`): how many pending clips there were, and
/// how many boxes entered out of a clip.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Mark {
    pending: usize,
    outs: usize,
}

/// An absolute box entered without being painted, out of the clips of the boxes at `above + 1` to `depth`
/// (`Painter::escape`): how many pending clips there were, and what `come_back` puts back once it is left.
#[derive(Clone, Copy, Debug, Default)]
struct Out {
    above: usize,
    depth: usize,
    pending: usize,
    floor: usize,
    hidden: usize,
}

impl<S: PaintSink> Painter<'_, '_, S> {
    /// The width `slot`'s percentages refer to, its parent being at `parent` in `frames` (none for the root).
    fn containing(&self, slot: u32, parent: Option<usize>) -> Option<f64> {
        parent.map(|parent| self.document.containing_width(slot, &self.frames, parent))
    }

    fn first_child(&self, slot: u32) -> Option<u32> {
        self.document.slots[slot as usize]
            .node
            .and_then(|node| node.first_child)
    }

    /// The next sibling, while `steps` last: siblings outnumbering the document's nodes are a corrupted arena.
    fn next_sibling(&self, slot: u32, steps: &mut usize) -> Option<u32> {
        *steps = steps.checked_sub(1)?;
        self.document.slots[slot as usize]
            .node
            .and_then(|node| node.next_sibling)
    }

    /// The list is past its budget: refused whatever follows, so the walks stop (the audit of the budget, finding 3:
    /// a refused list took 525 ms to count to its end).
    fn stopped(&self) -> bool {
        self.out.counts.over_budget
    }

    /// A stacking context at `depth`: its own box, then its layers, the clips it is in pushed before it. A fixed box is
    /// drawn where it is laid out, out of every clip but the root's: the others open on the path are closed around it,
    /// and opened again after. An absolute box is out of those between it and its containing block (`escape`).
    fn context(&mut self, slot: u32, depth: usize, parent: Option<usize>) {
        if self.stopped() {
            return;
        }
        let position = self.document.styles[slot as usize].layout.position;
        let fixed = parent.is_some() && position == Position::Fixed;
        let parent_depth = parent.unwrap_or(0);
        let floor = self.pending_floor;
        let hidden = self.hidden_at;
        let mut above = parent_depth;
        // A fixed box in a transformed one is placed by it, in its clips: out of those between them alone, up to the
        // nearest fixed box's, those above it being closed already.
        let holder = if fixed {
            (1..=parent_depth).rev().find(|&at| self.document.contains_fixed(self.frames[at].slot))
        } else {
            None
        };
        let fixed = fixed && holder.is_none();
        let mut reopened = parent_depth;
        if let Some(holder) = holder {
            let outside = self.clips_from(parent_depth).max(holder + 1) - 1;
            if outside < parent_depth {
                reopened = self.leave_clips(outside, parent_depth);
            }
            if reopened == parent_depth {
                self.flush();
            }
            if outside == parent_depth || reopened != parent_depth {
                above = holder;
            }
        } else if fixed {
            self.close_clips(self.clips_from(parent_depth), parent_depth);
            self.pending_floor = self.pending_len;
            self.hidden_at = usize::MAX;
        } else {
            if position == Position::Absolute && parent.is_some() {
                above = self.escape(parent_depth);
                reopened = above;
            }
            if above == parent_depth {
                self.flush();
            }
        }
        let containing = self.containing(slot, parent);
        self.out.shift = match parent {
            Some(_) if fixed => Map::IDENTITY,
            Some(_) => self.frames[above].inner,
            None => Map::IDENTITY,
        };
        let band = match parent {
            Some(_) if !fixed => self.frames[above].band,
            _ => EVERYWHERE,
        };
        let held = parent.is_some_and(|p| self.frames[p].held);
        let parted = parent.is_some_and(|p| self.frames[p].parted);
        if !self.paint_parts(slot, depth, containing, held, band, parted) {
            let parted = self.parted_in(slot, parted);
            self.paint_context(slot, depth, containing, held, band, parted);
        }
        if fixed {
            self.pending_floor = floor;
            self.hidden_at = hidden;
            self.open_clips(self.clips_from(parent_depth), parent_depth);
        } else if reopened != parent_depth {
            self.come_back(reopened, parent_depth, floor, hidden);
        }
    }

    /// Before an absolute box, a child of the box at `depth`, is painted: the depth of its containing block, when it is
    /// out of a clip between them (CSS 2 §11.1.1: a clip holds what has its box in its containing block chain; so does a
    /// scroll offset), those clips closed; else `depth`, nothing done. The clips from its containing block up are pushed:
    /// it is in them. After it, `come_back`.
    fn escape(&mut self, depth: usize) -> usize {
        let mut above = depth;
        let mut clips = false;
        while above > 0 && !self.document.contains_absolute(self.frames[above].slot) {
            let layout = &self.document.styles[self.frames[above].slot as usize].layout;
            let (x, y) = layout.clip_axes();
            clips |= (x || y) && layout.display != Display::Contents;
            above -= 1;
        }
        if !clips { depth } else { self.leave_clips(above, depth) }
    }

    /// `escape` from the clips of the boxes at `above + 1` to `depth`; `depth`, nothing done, when the box is in a clip
    /// with no room all the same: nothing of it is painted.
    #[inline(never)]
    fn leave_clips(&mut self, above: usize, depth: usize) -> usize {
        // The pending clips are on the path in its order: those of the boxes below `above` are the last.
        let mut held = self.pending_len;
        for at in (above + 1..=depth).rev() {
            if held > self.pending_floor && self.pending[held - 1].0 == self.frames[at].slot {
                held -= 1;
            }
        }
        if self.hidden_at < held {
            return depth;
        }
        self.flush_to(held);
        self.close_clips(above + 1, depth);
        // (A fixed box in it closes the clips on the path: not these again.)
        for frame in &mut self.frames[above + 1..=depth] {
            frame.closed = true;
        }
        self.pending_floor = self.pending_len;
        self.hidden_at = usize::MAX;
        above
    }

    /// After the box `escape` took out of the clips of the boxes at `above + 1` to `depth`: `pending_floor` and
    /// `hidden_at` as they were before it, and those clips opened again.
    #[inline(never)]
    fn come_back(&mut self, above: usize, depth: usize, floor: usize, hidden: usize) {
        (self.pending_floor, self.hidden_at) = (floor, hidden);
        for frame in &mut self.frames[above + 1..=depth] {
            frame.closed = false;
        }
        self.open_clips(above + 1, depth);
    }

    /// The clips open on the path from the root's child to the frame at `depth`, outermost first: painted frames'
    /// and pending ones already pushed, each with how far its box is moved.
    fn open_clip(&self, at: usize) -> Option<(u32, Map)> {
        let frame = self.frames[at];
        if frame.closed {
            return None;
        }
        if frame.clipped {
            return Some((frame.slot, frame.outer));
        }
        self.pending[..self.pending_len]
            .iter()
            .find(|(slot, pushed, _)| *pushed && *slot == frame.slot)
            .map(|&(slot, _, shift)| (slot, shift))
    }

    /// The first depth whose clip a fixed box at `depth + 1` closes: past the nearest fixed box on the path (the clips
    /// above it are closed already), else past the root.
    fn clips_from(&self, depth: usize) -> usize {
        (1..=depth)
            .rev()
            .find(|&at| {
                self.document.styles[self.frames[at].slot as usize]
                    .layout
                    .position
                    == Position::Fixed
            })
            .unwrap_or(1)
    }

    /// Closes the clips open on the path at `from` to `depth`, the innermost first; `open_clips` opens them again.
    fn close_clips(&mut self, from: usize, depth: usize) {
        for at in (from..=depth).rev() {
            if let Some((slot, _)) = self.open_clip(at) {
                self.out.command(PaintCommand::PopClip {
                    node: self.document.id_of(slot),
                });
            }
        }
    }

    fn open_clips(&mut self, from: usize, depth: usize) {
        for at in from..=depth {
            if let Some((slot, shift)) = self.open_clip(at)
                && let Some(geometry) = self.document.geometry(slot, None)
            {
                let (rect, radii) = self.document.clip_of(slot, self.part, (geometry.clip_box, geometry.clip_radii));
                self.out.shift = shift;
                self.out.command(PaintCommand::PushClip { node: self.document.id_of(slot), rect, radii });
            }
        }
    }

    /// The walk is in a clip with no room.
    fn hidden(&self) -> bool {
        self.hidden_at != usize::MAX
    }

    /// `slot` itself painted, unless the walk is in a clip with no room, and whether to walk what is inside it. Inside a
    /// clip with no room (its own, held as pending until `leave`), it is walked for the boxes out of it alone.
    /// `placed`: as `UiDocument::paint_node`'s.
    fn paint_box(&mut self, slot: u32, containing: Option<f64>, placed: bool) -> (Frame, bool) {
        if self.hidden() {
            return (Frame { slot, ..NO_FRAME }, self.document.lets_out(slot));
        }
        let (frame, enter) = self.document.paint_node(slot, containing, placed, !self.holds_floats(slot), &mut self.out);
        if enter || !self.document.lets_out(slot) || self.document.geometry(slot, containing).is_none() {
            return (frame, enter);
        }
        self.hide(slot, frame.outer);
        (frame, true)
    }

    /// Enter `slot`'s clip, which has no room.
    fn hide(&mut self, slot: u32, outer: Map) {
        self.hidden_at = self.hidden_at.min(self.pending_len);
        self.pending[self.pending_len] = (slot, false, outer);
        self.pending_len += 1;
    }

    /// Whether what is in `slot`, in a box whose own fragments are drawn part after part (`parted`), is too (`elsewhere` else).
    fn parted_in(&self, slot: u32, parted: bool) -> bool {
        parted && self.document.goes_on(slot)
    }

    /// The box `current`, in the box at `depth`, is in another part than the one drawn now, with all it holds.
    fn elsewhere(&self, current: u32, depth: usize) -> bool {
        self.frames[depth].parted
            && self.part.is_some_and(|part| {
                !self.parted_in(current, true)
                    && self.document.slots[current as usize].node.and_then(|node| node.rect).is_some_and(|rect| !part.holds(rect))
            })
    }

    /// The context `slot` drawn once for each fragment the columns broke it in, through its transformation about that one;
    /// false for one drawn at once.
    #[inline(never)]
    fn paint_parts(&mut self, slot: u32, depth: usize, containing: Option<f64>, held: bool, band: (f64, f64), parted: bool) -> bool {
        if self.document.multicols == 0 || self.document.styles[slot as usize].transform.is_none() || self.hidden() {
            return false;
        }
        let around = self.part;
        let mut parts = self.document.parts_of(slot);
        // (In a box drawn in parts itself: its fragments in the part drawn now.)
        parts.retain(|own| !parted || around.is_none_or(|part| part.holds(own.rect)));
        if parts.is_empty() || parts.len() - 1 > self.out.passes || self.out.parts_room == 0 {
            return false;
        }
        self.out.passes -= parts.len() - 1;
        let shift = self.out.shift;
        for part in parts {
            if self.stopped() {
                break;
            }
            let others = |out: &Counting<'_, S>| out.counts.commands - out.texts;
            let before = others(&self.out);
            (self.part, self.out.shift) = (Some(part), shift);
            self.paint_context(slot, depth, containing, held, band, true);
            let more = (others(&self.out) - before).min(self.out.parts_room);
            self.out.parts_room -= more;
            self.out.budget.others = self.out.budget.others.saturating_add(more);
        }
        self.part = around;
        true
    }

    /// A stacking context's own box and its layers, `out` moved for it.
    fn paint_context(&mut self, slot: u32, depth: usize, containing: Option<f64>, held: bool, band: (f64, f64), parted: bool) {
        let (entered, shown) = (self.mark(), !self.hidden());
        self.out.part = self.part.filter(|_| parted);
        let plane = match self.space {
            Some(space) if shown => self.open_plane(space, slot, depth, containing),
            _ => Plane::None,
        };
        if plane == Plane::Behind {
            return;
        }
        let (mut frame, enter) = self.paint_box(slot, containing, plane == Plane::Open);
        frame.held = held || self.holds(slot, &frame);
        frame.band = self.band_in(slot, &frame, band);
        frame.parted = parted;
        self.frames[depth] = frame;
        self.lifted_lines(slot, depth);
        if enter && depth + 1 < DEPTH {
            let mark = self.pending_len;
            if self.layers {
                self.layers_of(slot, depth, Sign::Negative);
            }
            self.flow_from(slot, depth);
            self.outlines(slot, depth);
            debug_assert_eq!(self.pending_len, mark);
        }
        if shown {
            self.own_outline(slot, frame, containing, true);
        }
        if enter && depth + 1 < DEPTH {
            let mark = self.pending_len;
            self.positioned(slot, depth);
            if self.layers {
                self.layers_of(slot, depth, Sign::Positive);
            }
            debug_assert_eq!(self.pending_len, mark);
        }
        self.leave(entered);
        if frame.clipped {
            self.out.command(PaintCommand::PopClip {
                node: self.document.id_of(slot),
            });
        }
        if frame.pushed {
            self.pop_transform(slot);
        }
    }

    /// `slot`, at `depth`, painted out of the flow: when it is an inline box of a block's lines, what of them is in it (its
    /// background, its borders and its text, set with the lines: `UiDocument::paint_sorted_runs`).
    #[inline(never)]
    fn lifted_lines(&mut self, slot: u32, depth: usize) {
        if self.hidden() || !self.document.lifted_box(slot) {
            return;
        }
        // The block whose lines they are: the nearest box around it that is not in lines.
        let boxed = |at: &usize| {
            let around = self.frames[*at].slot;
            !self.transparent(around) && !self.document.lined(around)
        };
        let Some(at) = (0..depth).rev().find(boxed) else { return };
        let container = self.frames[at].slot;
        let Some(geometry) = self.document.geometry(container, self.containing(container, at.checked_sub(1))) else { return };
        let shift = std::mem::replace(&mut self.out.shift, self.frames[at].inner);
        self.document.paint_sorted_runs(container, Some(slot), geometry.content_box, &mut self.out);
        self.out.shift = shift;
    }

    fn pop_transform(&mut self, slot: u32) {
        self.out.command(PaintCommand::PopTransform {
            node: self.document.id_of(slot),
        });
        if self.starts.last().is_some_and(|&(first, _)| first == slot) {
            self.starts.pop();
        }
    }

    /// Pushes the plane `slot` is, when it is one: its own box and what is flat on it are painted next, as laid out. One
    /// seen from behind that hides its back is painted here: nothing of it but the planes of its context in it.
    #[inline(never)]
    fn open_plane(&mut self, space: &Space, slot: u32, depth: usize, containing: Option<f64>) -> Plane {
        let Some(seen) = space.plane(slot) else { return Plane::None };
        let rect = self.document.rect_of(slot);
        let map = self.document.plane_map(space, slot, rect, &self.around);
        let behind = self.document.turned_away(space, slot, rect, &map);
        if behind && !seen.holds() {
            return Plane::Behind;
        }
        // Where the first box of its context lies, for all of them.
        let around = match self.starts.last() {
            Some(&(_, around)) if seen.inside() => around,
            _ => self.out.shift,
        };
        if seen.starts() {
            self.starts.push((slot, around));
        }
        let from = (rect.x, rect.y);
        let [x, y, z, w] = map.after(&Map4::moved(from.0, from.1)).rows();
        // (A point at x / w is moved by the map of what is around it: s x / w + t.)
        let moved = |row: [f64; 3], s: f64, t: f64| std::array::from_fn(|at| s * row[at] + t * w[at]);
        let map = [moved(x, around.sx, around.tx), moved(y, around.sy, around.ty), z, w];
        self.out.command(PaintCommand::PushPlane { node: self.document.id_of(slot), map, from, inside: seen.inside() });
        if !behind {
            return Plane::Open;
        }
        if depth + 1 < DEPTH
            && let Some(geometry) = self.document.geometry(slot, containing)
        {
            let (own_x, own_y) = self.document.scroll_of(slot);
            self.frames[depth] = Frame {
                slot,
                content_width: geometry.content_box.width,
                padding_width: geometry.padding_box.width,
                inner: Map::IDENTITY.scrolled(own_x, own_y),
                pushed: true,
                held: true,
                ..NO_FRAME
            };
            let base = self.gathered.len();
            for (order, plane) in space.planes_of(self.document, slot).into_iter().enumerate() {
                let z = self.document.styles[plane as usize].z_index.unwrap_or(0);
                self.gathered.push((z, order as u32, plane));
            }
            self.paint_gathered(slot, depth, base);
        }
        self.pop_transform(slot);
        Plane::Behind
    }

    /// `Extents::holds_floats`: its own box is then painted without what is set in it.
    fn holds_floats(&self, slot: u32) -> bool {
        self.extents.holds_floats(slot)
    }

    /// The boxes painted from `slot` (at `depth`), a stacking context, a positioned box or one painted whole: those in its flow. In
    /// one walk; or, with a float among them, the blocks, then the floats, then what is in lines, that of `slot` itself first.
    fn flow_from(&mut self, slot: u32, depth: usize) {
        let around = std::mem::replace(&mut self.phase, Phase::All);
        if self.holds_floats(slot) {
            for phase in [Phase::Blocks, Phase::Floats, Phase::Lines] {
                self.phase = phase;
                if phase == Phase::Lines {
                    self.set_in(slot, depth);
                }
                self.flow(slot, depth);
            }
        } else {
            self.flow(slot, depth);
        }
        self.phase = around;
    }

    /// What is set in `slot`, painted or entered at `depth`: in its turn after the floats.
    #[inline(never)]
    fn set_in(&mut self, slot: u32, depth: usize) {
        if self.hidden() || self.document.lined(slot) || !self.document.is_set_in(slot) {
            return;
        }
        let containing = self.containing(slot, depth.checked_sub(1));
        let Some(geometry) = self.document.geometry(slot, containing) else { return };
        self.flush();
        let frame = self.frames[depth];
        self.out.part = self.part.filter(|_| frame.parted);
        let shift = self.out.shift;
        self.document.paint_set(slot, geometry.content_box, (frame.outer, frame.inner), &mut self.out);
        self.out.shift = shift;
    }

    /// The in-flow boxes inside `slot` (at `depth`) that are not positioned, with theirs, in tree order: what is painted of them
    /// in this phase.
    fn flow(&mut self, slot: u32, depth: usize) {
        // A fixed box is a context, never in the flow.
        if self.hidden() {
            return;
        }
        let mut child = self.first_child(slot);
        let mut steps = self.document.live_count;
        let mut runs = runs::Passing::among(&self.extents, slot, false);
        while let Some(current) = child {
            if self.stopped() {
                return;
            }
            if runs.meets(current)
                && let Some(last) = self.past(&mut runs, depth, Skips::Flow)
            {
                child = self.next_sibling(last, &mut steps);
                continue;
            }
            if self.document.layer(current) == Layer::Flow && self.transparent(current) {
                self.frames[depth + 1] = self.through(current, depth);
                if depth + 2 < DEPTH {
                    self.flow(current, depth + 1);
                }
            } else if self.document.layer(current) == Layer::Flow && !self.out_of_band(current, depth) {
                match self.phase {
                    Phase::All => self.in_turn(current, depth, StretchTurn::Flow, |painter| painter.flow_box(current, depth)),
                    phase => self.flow_in(phase, current, depth),
                }
            }
            child = self.next_sibling(current, &mut steps);
        }
    }

    /// `flow`'s step beside floats: what is painted in `phase` of the in-flow box `current` (a child of the box at `depth`).
    #[inline(never)]
    fn flow_in(&mut self, phase: Phase, current: u32, depth: usize) {
        let floating = self.document.styles[current as usize].layout.float != crate::flex::Float::None;
        if self.atomic(current) {
            if phase == if floating { Phase::Floats } else { Phase::Lines } {
                self.flush();
                self.in_turn(current, depth, StretchTurn::Flow, |painter| painter.flow_box(current, depth));
            }
            return;
        }
        let turn = match phase {
            Phase::Blocks => return self.in_turn(current, depth, StretchTurn::Blocks, |painter| painter.flow_box(current, depth)),
            Phase::Floats if !self.holds_floats(current) => return,
            Phase::Floats => StretchTurn::Floats,
            _ => StretchTurn::Lines,
        };
        self.in_turn(current, depth, turn, |painter| {
            if let Some(mark) = painter.enter_unpainted(current, depth) {
                if phase == Phase::Lines {
                    painter.set_in(current, depth + 1);
                }
                painter.flow(current, depth + 1);
                painter.leave(mark);
            }
        });
    }

    /// Whether `slot`, painted as `frame`, holds what is in it where the page's scroll does not take it (`Frame::held`).
    fn holds(&self, slot: u32, frame: &Frame) -> bool {
        frame.pushed || matches!(self.document.styles[slot as usize].layout.position, Position::Fixed | Position::Sticky)
    }

    /// The last child of the run a walk is at, when it has nothing to do with any of it (`runs`), among the children of the box at
    /// `depth`.
    // (As `out_of_band`: out of the walks' frames.)
    #[inline(never)]
    fn past(&self, runs: &mut runs::Passing, depth: usize, walk: Skips) -> Option<u32> {
        let run = runs.take(&self.extents)?;
        let outside = |reach| self.outside(reach, depth);
        let skips = match walk {
            Skips::Flow => run.flows_out(outside),
            Skips::Placed => run.places_out(outside),
            Skips::Layers => run.is_level(),
            Skips::Outlines => run.is_bare(),
        };
        skips.then_some(run.last)
    }

    /// Whether the in-flow box `current` (a child of the box at `depth`) and all its in-flow content are painted where
    /// nothing shows (`outside`).
    // Kept out of `flow`, which recurses as deep as the tree: inlined, its frame grew every level's.
    #[inline(never)]
    fn out_of_band(&self, current: u32, depth: usize) -> bool {
        self.elsewhere(current, depth) || self.extents.of.get(current as usize).is_some_and(|extent| self.outside(extent.flow, depth))
    }

    /// Whether nothing of `current`, a child of the box at `depth`, whatever layer it is painted in, shows: neither it
    /// nor what it holds is walked. Not known of a box that holds a fixed or a sticky one, a turned one, or an absolute
    /// one out of it.
    #[inline(never)]
    fn unseen(&self, current: u32, depth: usize) -> bool {
        if self.elsewhere(current, depth) {
            return true;
        }
        let Some(extent) = self.extents.of.get(current as usize).filter(|extent| !extent.everywhere()) else { return false };
        // An absolute box is where its containing block takes it, not always the box it is in.
        if self.document.styles[current as usize].layout.position == Position::Absolute
            && !self.document.contains_absolute(self.frames[depth].slot)
        {
            return false;
        }
        self.outside(extent.whole, depth)
    }

    /// Whether what reaches from `from` to `to`, placed by the box at `depth`, is painted out of the band the document
    /// paints (`UiDocument::set_paint_window`) or out of the clips it is in (`Frame::band`: the rows a list has
    /// scrolled away).
    fn outside(&self, (from, to): (f64, f64), depth: usize) -> bool {
        let Some((top, bottom)) = self.document.paint_window.get() else { return false };
        if !(from <= to) {
            return false;
        }
        let frame = &self.frames[depth];
        let (a, b) = (frame.inner.y(from), frame.inner.y(to));
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        (!frame.held && (b < top || a > bottom)) || b < frame.band.0 || a > frame.band.1
    }

    /// Where what is in `slot`, painted as `frame` in a box whose content shows in `band`, can show: in its own clip
    /// too. A box the host keeps on the screen, or one drawn in a space of its own, is not where `band` says: its own
    /// clip alone.
    #[inline(never)]
    fn band_in(&self, slot: u32, frame: &Frame, band: (f64, f64)) -> (f64, f64) {
        let layout = &self.document.styles[slot as usize].layout;
        let band = if self.holds(slot, frame) { EVERYWHERE } else { band };
        if self.document.paint_window.get().is_none()
            || Some(slot) == self.document.root
            || layout.display == Display::Contents
            || !layout.clip_axes().1
        {
            return band;
        }
        let Some(geometry) = self.document.geometry(slot, None) else { return band };
        let clip = geometry.clip_box;
        let (a, b) = (frame.outer.y(clip.y), frame.outer.y(clip.y + clip.height));
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        if !(a <= b) {
            return band;
        }
        (band.0.max(a - BAND_MARGIN), band.1.min(b + BAND_MARGIN))
    }

    /// `flow`'s step for an in-flow box that paints itself (`current`, a child of the box at `depth`): it, its
    /// in-flow boxes, and its outlines when it is atomic.
    fn flow_box(&mut self, current: u32, depth: usize) {
        let containing = self.containing(current, Some(depth));
        self.out.shift = self.frames[depth].inner;
        let parted = self.parted_in(current, self.frames[depth].parted);
        self.out.part = self.part.filter(|_| parted);
        // (Of a block beside floats, its own box alone: `flow_in`.)
        let whole = self.phase != Phase::Blocks && !self.holds_floats(current);
        let (mut frame, enter) = self.document.paint_node(current, containing, false, whole, &mut self.out);
        frame.parted = parted;
        frame.held = self.frames[depth].held || frame.pushed;
        frame.band = self.band_in(current, &frame, self.frames[depth].band);
        self.frames[depth + 1] = frame;
        let atomic = self.outlines && self.atomic(current);
        if enter && depth + 2 < DEPTH {
            // (In one walk, a box that has floats of its own is painted whole: else those around it would have them.)
            if self.phase == Phase::Blocks || self.phase == Phase::All && !self.holds_floats(current) {
                self.flow(current, depth + 1);
            } else {
                self.flow_from(current, depth + 1);
            }
            if atomic {
                self.outlines(current, depth + 1);
            }
        }
        if frame.clipped {
            self.out.command(PaintCommand::PopClip {
                node: self.document.id_of(current),
            });
        }
        if atomic {
            self.own_outline(current, frame, containing, false);
        }
    }

    /// The positioned boxes inside `slot` with `z-index` auto, and its contexts at 0, in tree order (step 4).
    fn positioned(&mut self, slot: u32, depth: usize) {
        let mut child = self.first_child(slot);
        let mut steps = self.document.live_count;
        let mut runs = runs::Passing::among(&self.extents, slot, false);
        while let Some(current) = child {
            if self.stopped() {
                return;
            }
            if runs.meets(current)
                && let Some(last) = self.past(&mut runs, depth, Skips::Placed)
            {
                child = self.next_sibling(last, &mut steps);
                continue;
            }
            match self.document.layer(current) {
                _ if self.unseen(current, depth) => {}
                Layer::Context(0) => {
                    self.in_turn(current, depth, StretchTurn::Placed, |painter| painter.context(current, depth + 1, Some(depth)));
                }
                Layer::Context(_) => {}
                Layer::Positioned => self.in_turn(current, depth, StretchTurn::Placed, |painter| painter.positioned_box(current, depth)),
                Layer::Flow => {
                    if self.extents.of.get(current as usize).is_none_or(|extent| extent.layered) {
                        self.in_turn(current, depth, StretchTurn::Placed, |painter| painter.positioned_inside(current, depth));
                    }
                }
            }
            child = self.next_sibling(current, &mut steps);
        }
    }

    /// `positioned`'s step for an in-flow box: the positioned ones inside it.
    fn positioned_inside(&mut self, current: u32, depth: usize) {
        if let Some(mark) = self.enter_unpainted(current, depth) {
            self.positioned(current, depth + 1);
            self.leave(mark);
        }
    }

    /// `positioned`'s step for a positioned box with `z-index` auto (`current`, a child of the box at `depth`): it, its
    /// in-flow boxes and their outlines, its own outline, then its positioned boxes.
    fn positioned_box(&mut self, current: u32, depth: usize) {
        let (floor, hidden) = (self.pending_floor, self.hidden_at);
        let above = match self.document.styles[current as usize].layout.position {
            Position::Absolute => self.escape(depth),
            _ => depth,
        };
        if above == depth {
            self.flush();
        }
        let (entered, shown) = (self.mark(), !self.hidden());
        let containing = self.containing(current, Some(depth));
        self.out.shift = self.frames[above].inner;
        let parted = self.parted_in(current, self.frames[depth].parted);
        self.out.part = self.part.filter(|_| parted);
        let (mut frame, enter) = self.paint_box(current, containing, false);
        frame.parted = parted;
        frame.held = self.frames[depth].held || self.holds(current, &frame);
        frame.band = self.band_in(current, &frame, self.frames[above].band);
        self.frames[depth + 1] = frame;
        self.lifted_lines(current, depth + 1);
        let inside = enter && depth + 2 < DEPTH;
        if inside {
            self.flow_from(current, depth + 1);
            self.outlines(current, depth + 1);
        }
        if shown {
            self.own_outline(current, frame, containing, true);
        }
        if inside {
            self.positioned(current, depth + 1);
        }
        self.leave(entered);
        if frame.clipped {
            self.out.command(PaintCommand::PopClip {
                node: self.document.id_of(current),
            });
        }
        if above != depth {
            self.come_back(above, depth, floor, hidden);
        }
    }

    /// The contexts of one sign inside `slot`'s stacking context, layer by layer from the lowest (steps 2 and 5), in
    /// tree order within a layer. They are gathered in one walk and sorted, then each is painted inside the boxes
    /// between `slot` and it, entered without being painted and shared with the context before it: the commands are
    /// those of a walk of the whole context for each layer (`layers_by_walks`, which a list that cannot grow falls
    /// back to) less each clip popped and pushed again at once between two layers, which cost the contexts times the layers (the audit of document ABI 45, H1: 10 000
    /// positioned boxes of different z-indices took 3.5 s a paint, 40 000 took 54 s).
    fn layers_of(&mut self, slot: u32, depth: usize, sign: Sign) {
        let base = self.gathered.len();
        #[cfg(test)]
        if LAYERS_BY_WALKS.with(|walks| walks.get()) {
            return self.layers_by_walks(slot, depth, sign);
        }
        if !self.gather(slot, depth, sign, base) {
            self.gathered.truncate(base);
            self.layers_by_walks(slot, depth, sign);
            return;
        }
        self.paint_gathered(slot, depth, base);
    }

    /// Paints the contexts gathered from `base` on, inside `slot` at `depth`, and takes them off.
    fn paint_gathered(&mut self, slot: u32, depth: usize, base: usize) {
        // By layer, then in tree order (the order they were gathered in): no allocation, unlike a stable sort.
        self.gathered[base..].sort_unstable();
        // The boxes entered on the way to the last context painted: `chain[depth..depth + open]`.
        let mut open = 0;
        for index in base..self.gathered.len() {
            if self.stopped() {
                break;
            }
            let (_, _, context) = self.gathered[index];
            open = self.layer_context(slot, depth, context, open);
        }
        if open > 0 {
            self.leave(self.chain[depth].1);
        }
        self.gathered.truncate(base);
    }

    /// `layers_of`'s step for one gathered context: painted inside the boxes between `slot` and it, entered without
    /// being painted, the first `open` of them (`chain[depth..]`) shared with the context before it. Returns how many
    /// of those boxes are open after it.
    fn layer_context(&mut self, slot: u32, depth: usize, context: u32, mut open: usize) -> usize {
        // The boxes between `slot` and the context, the nearest to `slot` first: found from the context up.
        let mut between = 0;
        let mut at = self.document.slots[context as usize].node.and_then(|node| node.parent);
        while let Some(ancestor) = at.filter(|&ancestor| ancestor != slot) {
            between += 1;
            at = self.document.slots[ancestor as usize].node.and_then(|node| node.parent);
        }
        #[cfg(test)]
        {
            self.visits += between + 1;
        }
        // Gathered through them, so within the depth; a corrupted arena's would not be.
        if at != Some(slot) || depth + between + 2 >= DEPTH {
            return open;
        }
        // How many of the open boxes this context is in too, whatever the layer of the context before it: a walk
        // for each layer leaves them and enters them again with nothing painted between, clips popped and pushed
        // back for each context (120 clipping ancestors over 10 000 contexts of as many z-indices: 2 400 000
        // commands for 10 000 boxes; the audit of the layers, H1's display list).
        let shared = self.shared_open(context, between, depth, open);
        if open > shared {
            self.leave(self.chain[depth + shared].1);
            open = shared;
        }
        // Enter the others from the nearest to `slot`: their slots first, from the context up.
        let mut ancestor = self.document.slots[context as usize].node.and_then(|node| node.parent);
        for level in (shared..between).rev() {
            let Some(current) = ancestor else { break };
            self.chain[depth + level].0 = current;
            ancestor = self.document.slots[current as usize].node.and_then(|node| node.parent);
        }
        let mut entered = true;
        for level in shared..between {
            let Some(mark) = self.enter_unpainted(self.chain[depth + level].0, depth + level) else {
                entered = false;
                break;
            };
            self.chain[depth + level].1 = mark;
            open = level + 1;
        }
        if entered && !self.unseen(context, depth + between) {
            let around = depth + between;
            self.in_turn(context, around, StretchTurn::Placed, |painter| painter.context(context, around + 1, Some(around)));
        }
        open
    }

    /// How many of the `open` boxes entered (`chain[depth..]`) a context is in too, `between` boxes below the
    /// stacking context: found from the context up.
    fn shared_open(&self, context: u32, between: usize, depth: usize, open: usize) -> usize {
        let mut ancestor = self.document.slots[context as usize].node.and_then(|node| node.parent);
        for level in (0..between).rev() {
            let Some(current) = ancestor else { break };
            if level < open && self.chain[depth + level].0 == current {
                return level + 1;
            }
            ancestor = self.document.slots[current as usize].node.and_then(|node| node.parent);
        }
        0
    }

    /// Adds to `gathered` the contexts of `sign` inside `slot` that are its stacking context's own, in tree order
    /// (numbered from `base`); false when the list cannot grow.
    fn gather(&mut self, slot: u32, depth: usize, sign: Sign, base: usize) -> bool {
        let mut child = self.first_child(slot);
        let mut steps = self.document.live_count;
        let mut runs = runs::Passing::among(&self.extents, slot, false);
        while let Some(current) = child {
            #[cfg(test)]
            {
                self.visits += 1;
            }
            if runs.meets(current)
                && let Some(last) = self.past(&mut runs, depth, Skips::Layers)
            {
                child = self.next_sibling(last, &mut steps);
                continue;
            }
            match self.document.layer(current) {
                Layer::Context(z) => {
                    if sign.holds(z) {
                        if self.gathered.try_reserve(1).is_err() {
                            return false;
                        }
                        let order = (self.gathered.len() - base) as u32;
                        self.gathered.push((z, order, current));
                    }
                }
                _ => {
                    if depth + 2 < DEPTH
                        && self.extents.of.get(current as usize).is_none_or(|extent| extent.raised)
                        && self.visible_inside(current)
                        && !self.gather(current, depth + 1, sign, base)
                    {
                        return false;
                    }
                }
            }
            child = self.next_sibling(current, &mut steps);
        }
        true
    }

    /// `layers_of` by a walk of the context for each layer: what it falls back to.
    fn layers_by_walks(&mut self, slot: u32, depth: usize, sign: Sign) {
        let mut above = None;
        while !self.stopped()
            && let Some(z) = self.next_layer(slot, depth, sign, above)
        {
            self.layer(slot, depth, z);
            above = Some(z);
        }
    }

    /// The lowest `z-index` of `sign` above `above` among the contexts inside `slot` that are its stacking
    /// context's own.
    fn next_layer(
        &mut self,
        slot: u32,
        depth: usize,
        sign: Sign,
        above: Option<i32>,
    ) -> Option<i32> {
        let mut lowest: Option<i32> = None;
        let mut child = self.first_child(slot);
        let mut steps = self.document.live_count;
        while let Some(current) = child {
            #[cfg(test)]
            {
                self.visits += 1;
            }
            match self.document.layer(current) {
                Layer::Context(z) => {
                    if sign.holds(z) && above.is_none_or(|above| z > above) {
                        lowest = Some(lowest.map_or(z, |lowest| lowest.min(z)));
                    }
                }
                _ => {
                    if depth + 2 < DEPTH
                        && self.visible_inside(current)
                        && let Some(z) = self.next_layer(current, depth + 1, sign, above)
                    {
                        lowest = Some(lowest.map_or(z, |lowest| lowest.min(z)));
                    }
                }
            }
            child = self.next_sibling(current, &mut steps);
        }
        lowest
    }

    /// The contexts at `z` inside `slot` that are its stacking context's own, in tree order.
    fn layer(&mut self, slot: u32, depth: usize, z: i32) {
        let mut child = self.first_child(slot);
        let mut steps = self.document.live_count;
        while let Some(current) = child {
            #[cfg(test)]
            {
                self.visits += 1;
            }
            match self.document.layer(current) {
                Layer::Context(layer) => {
                    if layer == z && !self.unseen(current, depth) {
                        self.context(current, depth + 1, Some(depth));
                    }
                }
                _ => {
                    if let Some(mark) = self.enter_unpainted(current, depth) {
                        self.layer(current, depth + 1, z);
                        self.leave(mark);
                    }
                }
            }
            child = self.next_sibling(current, &mut steps);
        }
    }

    /// The outlines of the in-flow boxes inside `slot` (at `depth`) that are not painted atomically, with those inside
    /// them, in tree order (Chromium's `kDescendantOutlinesOnly` phase); an atomic one gave its own and its boxes'
    /// when it was painted. Their ancestors' clips are pushed only when an outline is there to draw.
    fn outlines(&mut self, slot: u32, depth: usize) {
        if self.stopped() {
            return;
        }
        if !self.outlines || self.hidden() {
            return;
        }
        let mut child = self.first_child(slot);
        let mut steps = self.document.live_count;
        let mut runs = runs::Passing::among(&self.extents, slot, false);
        while let Some(current) = child {
            if runs.meets(current)
                && let Some(last) = self.past(&mut runs, depth, Skips::Outlines)
            {
                child = self.next_sibling(last, &mut steps);
                continue;
            }
            if self.document.layer(current) == Layer::Flow
                && self.extents.of.get(current as usize).is_none_or(|extent| extent.outlined)
                && !self.atomic(current)
                && !self.unseen(current, depth)
            {
                self.descendant_outline(current, depth);
                if let Some(mark) = self.enter_unpainted(current, depth) {
                    self.outlines(current, depth + 1);
                    self.leave(mark);
                }
            }
            child = self.next_sibling(current, &mut steps);
        }
    }

    /// `outlines`' step for an in-flow box not painted atomically (`current`, inside the box at `depth`): its outline,
    /// when it has one and is shown.
    fn descendant_outline(&mut self, current: u32, depth: usize) {
        if !self.document.styles[current as usize].outline || self.transparent(current) {
            return;
        }
        let containing = self.containing(current, Some(depth));
        if let Some(geometry) = self.document.geometry(current, containing) {
            self.flush();
            self.out.shift = self.document.transformed(current, self.frames[depth].inner, Some(geometry.border_box));
            self.out.part = self.part.filter(|_| self.parted_in(current, self.frames[depth].parted));
            self.document.paint_outline(current, geometry.border_box, &mut self.out);
        }
    }

    /// `slot`'s own outline, around its border box where `frame` draws it. `reopen`: the clip it pushed is still open
    /// (what follows is inside it); it is closed around the outline, which it does not clip, and opened again.
    fn own_outline(&mut self, slot: u32, frame: Frame, containing: Option<f64>, reopen: bool) {
        if !self.outlines || !self.document.styles[slot as usize].outline || self.transparent(slot) {
            return;
        }
        let Some(geometry) = self.document.geometry(slot, containing) else {
            return;
        };
        let node = self.document.id_of(slot);
        let reopen = reopen && frame.clipped;
        if reopen {
            self.out.command(PaintCommand::PopClip { node });
        }
        self.out.shift = frame.outer;
        self.out.part = self.part.filter(|_| frame.parted);
        self.document.paint_outline(slot, geometry.border_box, &mut self.out);
        if reopen {
            let (rect, radii) = self.document.clip_of(slot, self.part, (geometry.clip_box, geometry.clip_radii));
            self.out.command(PaintCommand::PushClip { node, rect, radii });
        }
    }

    /// Whether `slot` is painted atomically, all its phases at once (CSS 2 Appendix E for floats and inline-blocks,
    /// Flexbox §5.4 and Grid §9 for items): a float, an atomic inline (an inline-level box that is not an inline box:
    /// inline-block, inline-flex, inline-grid, inline-table, a measured leaf), a flex or grid item.
    fn atomic(&self, slot: u32) -> bool {
        self.document.is_atomic(slot)
    }

    /// A `display: contents` node: no box, no clip, no scroll of its own.
    fn transparent(&self, slot: u32) -> bool {
        self.document.styles[slot as usize].layout.display == Display::Contents
    }

    /// A contents node's frame (its child at `depth` + 1): its parent's (at `depth`), as what it holds is the parent's.
    fn through(&self, slot: u32, depth: usize) -> Frame {
        let parent = self.frames[depth];
        Frame {
            slot,
            clipped: false,
            closed: false,
            outer: parent.inner,
            ..parent
        }
    }

    /// Whether anything inside `slot` can be painted: it is shown and placed, and not a clip with no room, or one a
    /// box below it is out of.
    fn visible_inside(&self, slot: u32) -> bool {
        if self.transparent(slot) {
            return true;
        }
        self.document
            .geometry(slot, None)
            .is_some_and(|geometry| {
                !geometry.clips || !geometry.clip_box.is_empty() || self.document.lets_out(slot)
            })
    }

    /// Enter `slot` (a child of the node at `depth`) without painting it: its frame, and its clip as pending.
    /// Returns the mark to leave it with, or `None` when nothing inside it can be painted. An absolute box out of a clip
    /// above it is so until it is left.
    fn enter_unpainted(&mut self, slot: u32, depth: usize) -> Option<Mark> {
        if depth + 2 >= DEPTH {
            return None;
        }
        if self.transparent(slot) {
            self.frames[depth + 1] = self.through(slot, depth);
            return Some(self.mark());
        }
        let containing = self.containing(slot, Some(depth));
        let geometry = self.document.geometry(slot, containing)?;
        let empty = geometry.clips && geometry.clip_box.is_empty();
        let mark = self.mark();
        let above = match self.document.styles[slot as usize].layout.position {
            Position::Absolute => self.enter_out(depth),
            _ => depth,
        };
        if (empty || self.hidden()) && !self.document.lets_out(slot) {
            self.leave(mark);
            return None;
        }
        let outer =
            self.document
                .transformed(slot, self.document.settled_map(slot, self.frames[above].inner), Some(geometry.border_box));
        let (own_x, own_y) = self.document.scroll_of(slot);
        let band = self.frames[above].band;
        self.frames[depth + 1] = Frame {
            slot,
            clipped: false,
            content_width: geometry.content_box.width,
            padding_width: geometry.padding_box.width,
            inner: outer.scrolled(own_x, own_y),
            outer,
            // A transformed box is a context, painted by `context`, never entered unpainted with a push of its own.
            pushed: false,
            held: self.frames[depth].held,
            band,
            closed: false,
            parted: self.parted_in(slot, self.frames[depth].parted),
        };
        self.frames[depth + 1].band = self.band_in(slot, &self.frames[depth + 1], band);
        if empty {
            self.hide(slot, outer);
        } else if geometry.clips {
            self.pending[self.pending_len] = (slot, false, outer);
            self.pending_len += 1;
        }
        Some(mark)
    }

    /// Push every pending clip not pushed yet, outermost first: something inside them is about to be painted.
    /// Nothing is, inside a clip with no room.
    fn flush(&mut self) {
        if self.hidden() {
            return;
        }
        self.flush_to(self.pending_len);
    }

    /// Push the pending clips not pushed yet before the one at `end` in `pending`.
    fn flush_to(&mut self, end: usize) {
        for index in self.pending_floor..end {
            let (slot, pushed, shift) = self.pending[index];
            if pushed {
                continue;
            }
            self.pending[index].1 = true;
            if let Some(geometry) = self.document.geometry(slot, None) {
                self.out.shift = shift;
                self.out.command(PaintCommand::PushClip {
                    node: self.document.id_of(slot),
                    rect: geometry.clip_box,
                    radii: geometry.clip_radii,
                });
            }
        }
    }

    fn mark(&self) -> Mark {
        Mark { pending: self.pending_len, outs: self.outs_len }
    }

    /// `escape` for an absolute box entered without being painted: noted, for `leave` to come back from it.
    fn enter_out(&mut self, depth: usize) -> usize {
        let (floor, hidden, pending) = (self.pending_floor, self.hidden_at, self.pending_len);
        let above = self.escape(depth);
        // (As many as the path's boxes at most.)
        if above != depth && self.outs_len < DEPTH {
            self.outs[self.outs_len] = Out { above, depth, pending, floor, hidden };
            self.outs_len += 1;
        }
        above
    }

    /// Leave the boxes entered since `mark`: their pending clips, and the clips the absolute ones were out of opened again.
    fn leave(&mut self, mark: Mark) {
        while self.outs_len > mark.outs {
            self.outs_len -= 1;
            let Out { above, depth, pending, floor, hidden } = self.outs[self.outs_len];
            self.leave_pending(pending);
            self.come_back(above, depth, floor, hidden);
        }
        self.leave_pending(mark.pending);
    }

    /// Leave the pending clips above `mark`, popping those that were pushed.
    fn leave_pending(&mut self, mark: usize) {
        if self.hidden() && self.hidden_at >= mark {
            self.hidden_at = usize::MAX;
        }
        while self.pending_len > mark {
            self.pending_len -= 1;
            let (slot, pushed, _) = self.pending[self.pending_len];
            if pushed {
                self.out.command(PaintCommand::PopClip {
                    node: self.document.id_of(slot),
                });
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

/// Lays a run out into `sink`: mirrored into a right-to-left container's content box `mirror` wide when it is one
/// (`MirrorSink`), its lines moved by `shifts` when there are any (`ShiftSink`).
fn lay_out_moved<Source: inline::Source>(
    breaker: &Breaker<'_, Source>,
    sink: &mut dyn Sink,
    shifts: &[crate::flex::pass::multicol::LineShift],
    mirror: Option<f64>,
    limit: usize,
) -> inline::Lines {
    match (shifts.is_empty(), mirror) {
        (true, None) => breaker.lay_out_with_clamp(sink, limit),
        (false, None) => breaker.lay_out_with_clamp(&mut ShiftSink::new(sink, shifts), limit),
        (true, Some(width)) => breaker.lay_out_with_clamp(&mut MirrorSink::new(sink, width), limit),
        (false, Some(width)) => {
            let mut shifted = ShiftSink::new(sink, shifts);
            breaker.lay_out_with_clamp(&mut MirrorSink::new(&mut shifted, width), limit)
        }
    }
}

/// Lays a run out into a sink that reads its lines from their start, `mirrored` when that is their right.
fn lay_out_in_frame<Source: inline::Source>(
    breaker: &Breaker<'_, Source>,
    sink: &mut dyn Sink,
    shifts: &[crate::flex::pass::multicol::LineShift],
    mirrored: bool,
) {
    if shifts.is_empty() {
        breaker.lay_out_with_clamp(sink, 0);
    } else {
        let mut shifted = ShiftSink::new(sink, shifts);
        shifted.along = if mirrored { -1.0 } else { 1.0 };
        shifted.dx *= shifted.along;
        breaker.lay_out_with_clamp(&mut shifted, 0);
    }
}

/// A piece of a line `MirrorSink` holds until the line ends.
enum Mirrored {
    /// (With `Sink::word_between`'s shares.)
    Word { node: u32, text: String, x: f64, width: f64, baseline: f64, shares: (f64, f64) },
    Space { node: u32, x: f64, width: f64, baseline: f64 },
    Hyphen { node: u32, text: String, x: f64, width: f64, baseline: f64 },
    Atomic { node: u32, x: f64, top: f64, width: f64 },
    Block { node: u32, x: f64, top: f64 },
    Open { node: u32, x: f64, baseline: f64, width: f64 },
    Close { node: u32, x: f64, baseline: f64, width: f64 },
    Again { node: u32, x: f64, baseline: f64, width: f64, end: bool },
    Break { node: u32, x: f64, baseline: f64, flat: bool },
}

/// A right-to-left container's run as the layout lays it out: in the container's own frame, its start on the left
/// (`flex::pass::frame`), then mirrored into its content box `width` wide. Each line's pieces come out in reverse, each
/// at `width - x - its width`, an inline box's start edge as its end edge and the other way round: what the painters
/// read still goes left to right, a box opening before what it holds.
struct MirrorSink<'a> {
    inner: &'a mut dyn Sink,
    width: f64,
    held: Vec<Mirrored>,
}

impl<'a> MirrorSink<'a> {
    fn new(inner: &'a mut dyn Sink, width: f64) -> Self {
        MirrorSink { inner, width, held: Vec::new() }
    }
}

impl Sink for MirrorSink<'_> {
    // (Told between two lines: nothing of the one before is held.)
    fn fit(&mut self, fit: f64) {
        self.inner.fit(fit);
    }
    fn word(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        self.word_between(node, text, x, width, baseline, (0.0, 0.0));
    }
    fn word_between(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64, shares: (f64, f64)) {
        self.held.push(Mirrored::Word { node, text: text.to_string(), x, width, baseline, shares });
    }
    fn space(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.held.push(Mirrored::Space { node, x, width, baseline });
    }
    fn hyphen(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        self.held.push(Mirrored::Hyphen { node, text: text.to_string(), x, width, baseline });
    }
    fn atomic(&mut self, node: u32, x: f64, top: f64) {
        self.held.push(Mirrored::Atomic { node, x, top, width: 0.0 });
    }
    fn atomic_sized(&mut self, node: u32, x: f64, top: f64, width: f64) {
        self.held.push(Mirrored::Atomic { node, x, top, width });
    }
    fn block(&mut self, node: u32, x: f64, top: f64) {
        self.held.push(Mirrored::Block { node, x, top });
    }
    fn open(&mut self, node: u32, x: f64, baseline: f64) {
        self.held.push(Mirrored::Open { node, x, baseline, width: 0.0 });
    }
    fn open_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.held.push(Mirrored::Open { node, x, baseline, width });
    }
    fn close(&mut self, node: u32, x: f64, baseline: f64) {
        self.held.push(Mirrored::Close { node, x, baseline, width: 0.0 });
    }
    fn close_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.held.push(Mirrored::Close { node, x, baseline, width });
    }
    fn again(&mut self, node: u32, x: f64, baseline: f64, width: f64, end: bool) {
        self.held.push(Mirrored::Again { node, x, baseline, width, end });
    }
    fn line_break(&mut self, node: u32, x: f64, baseline: f64, flat: bool) {
        self.held.push(Mirrored::Break { node, x, baseline, flat });
    }
    fn line(&mut self, top: f64, height: f64, baseline: f64) {
        let width = self.width;
        for piece in self.held.drain(..).rev() {
            match piece {
                Mirrored::Word { node, text, x, width: own, baseline, shares: (before, after) } => {
                    self.inner.word_between(node, &text, width - x - own, own, baseline, (-after, -before));
                }
                Mirrored::Space { node, x, width: own, baseline } => self.inner.space(node, width - x - own, own, baseline),
                Mirrored::Hyphen { node, text, x, width: own, baseline } => self.inner.hyphen(node, &text, width - x - own, own, baseline),
                Mirrored::Atomic { node, x, top, width: own } => self.inner.atomic_sized(node, width - x - own, top, own),
                Mirrored::Block { node, x, top } => self.inner.block(node, x, top),
                Mirrored::Open { node, x, baseline, width: own } => {
                    self.inner.close_sized(node, width - x - own, baseline, own);
                }
                Mirrored::Close { node, x, baseline, width: own } => {
                    self.inner.open_sized(node, width - x - own, baseline, own);
                }
                Mirrored::Again { node, x, baseline, width: own, end } => {
                    self.inner.again(node, width - x - own, baseline, own, !end);
                }
                Mirrored::Break { node, x, baseline, flat } => self.inner.line_break(node, width - x, baseline, flat),
            }
        }
        self.inner.line(top, height, baseline);
    }
}

/// A sink that moves a block's lines to the columns they were broken into (multicol step 2b,
/// `Workspace::column_lines`): from each shift's line on, every piece of a line and the line itself by the shift's
/// `dx` and `dy`. Lines come piece by piece, then their `line` event.
struct ShiftSink<'a> {
    inner: &'a mut dyn Sink,
    shifts: &'a [crate::flex::pass::multicol::LineShift],
    line: u32,
    next: usize,
    /// 1, or -1 for lines whose start is their right.
    along: f64,
    dx: f64,
    dy: f64,
}

impl<'a> ShiftSink<'a> {
    fn new(inner: &'a mut dyn Sink, shifts: &'a [crate::flex::pass::multicol::LineShift]) -> Self {
        let mut sink = ShiftSink { inner, shifts, line: 0, next: 0, along: 1.0, dx: 0.0, dy: 0.0 };
        sink.settle();
        sink
    }

    /// The shift of the current line.
    fn settle(&mut self) {
        while let Some(shift) = self.shifts.get(self.next)
            && shift.from <= self.line
        {
            (self.dx, self.dy) = (shift.dx * self.along, shift.dy);
            self.next += 1;
        }
    }
}

impl Sink for ShiftSink<'_> {
    fn fit(&mut self, fit: f64) {
        self.inner.fit(fit);
    }
    fn word(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        self.inner.word(node, text, x + self.dx, width, baseline + self.dy);
    }
    fn word_between(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64, shares: (f64, f64)) {
        self.inner.word_between(node, text, x + self.dx, width, baseline + self.dy, shares);
    }
    fn space(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.inner.space(node, x + self.dx, width, baseline + self.dy);
    }
    fn hyphen(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        self.inner.hyphen(node, text, x + self.dx, width, baseline + self.dy);
    }
    fn atomic_sized(&mut self, node: u32, x: f64, top: f64, width: f64) {
        self.inner.atomic_sized(node, x + self.dx, top + self.dy, width);
    }
    fn block(&mut self, node: u32, x: f64, top: f64) {
        self.inner.block(node, x + self.dx, top + self.dy);
    }
    fn open_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.inner.open_sized(node, x + self.dx, baseline + self.dy, width);
    }
    fn close_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.inner.close_sized(node, x + self.dx, baseline + self.dy, width);
    }
    fn again(&mut self, node: u32, x: f64, baseline: f64, width: f64, end: bool) {
        self.inner.again(node, x + self.dx, baseline + self.dy, width, end);
    }
    fn line_break(&mut self, node: u32, x: f64, baseline: f64, flat: bool) {
        self.inner.line_break(node, x + self.dx, baseline + self.dy, flat);
    }
    fn line(&mut self, top: f64, height: f64, baseline: f64) {
        self.inner.line(top + self.dy, height, baseline + self.dy);
        self.line = self.line.saturating_add(1);
        self.settle();
    }
}
