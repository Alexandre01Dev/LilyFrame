//! The display list: what a renderer draws for the committed document, in painter order.
//!
//! Boxes are painted in CSS 2 Appendix E's stacking order, which hit-testing follows backwards. A stacking context is
//! the root, or a positioned box (`position` other than static) or a flex item with an integer `z-index`. Within
//! one, in this order:
//!
//! 1. its own box;
//! 2. the stacking contexts it holds with a negative `z-index`, from the lowest, in tree order for equal ones;
//! 3. its in-flow boxes that are not positioned, in tree order, each with the in-flow boxes inside it;
//! 4. its positioned boxes with `z-index` auto, and its contexts with `z-index: 0`, in tree order: a positioned box
//!    paints its own box and the in-flow boxes inside it there, and the positioned boxes inside it follow;
//! 5. its contexts with a positive `z-index`, from the lowest.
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
//! everything inside, which is then not emitted. Corner radii are those of the border box, scaled down together when
//! adjacent radii overlap (CSS); a clip's radii are the inner ones, each radius less the wider adjacent border.
//!
//! The renderer recomputes nothing: rectangles are absolute, text is broken into lines and each glyph placed. Reading
//! the list allocates nothing; see [`UiDocument::paint`].
#![forbid(unsafe_code)]

use super::{Corners, NodeId, Rect, Slot, Style, UiDocument};
use crate::flex::{Display, Edges, Overflow, Position};
use crate::inline::{self, Breaker, Item, Run};
use crate::layout::MAX_DEPTH;
use crate::text::{self, LineSink, TextAlign};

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
        radii: Corners,
        rgba: u32,
    },
    /// Stroke the border of `rect` (a border box): the band between its edges and the edges moved in by `widths`,
    /// with `rgba`, the outer corners rounded by `radii` (the inner curves follow from them, as in CSS).
    Border {
        node: NodeId,
        rect: PaintRect,
        radii: Corners,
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
        radii: Corners,
    },
    /// End the clip `node` pushed.
    PopClip { node: NodeId },
}

/// A glyph of a `Text` command: a character drawn with its origin at (`x`, the line's baseline).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintGlyph {
    pub character: char,
    pub x: f64,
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
}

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
}

const NO_FRAME: Frame = Frame {
    slot: 0,
    clipped: false,
    content_width: 0.0,
    padding_width: 0.0,
};

/// Counts what goes to the sink.
struct Counting<'a, S: PaintSink> {
    sink: &'a mut S,
    counts: PaintCounts,
    clips: usize,
}

impl<S: PaintSink> Counting<'_, S> {
    fn command(&mut self, command: PaintCommand) {
        match command {
            PaintCommand::PushClip { .. } => {
                self.clips += 1;
                self.counts.clip_depth = self.counts.clip_depth.max(self.clips);
            }
            PaintCommand::PopClip { .. } => self.clips -= 1,
            _ => {}
        }
        self.counts.commands += 1;
        self.sink.command(command);
    }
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
        self.out.counts.glyphs += 1;
        self.out.sink.glyph(PaintGlyph {
            character,
            x: self.content.x + x,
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

/// CSS's corner overlap rule: when the radii on a side add up to more than the side, every radius is scaled by the
/// smallest such ratio.
pub(super) fn clamped(radii: Corners, rect: PaintRect) -> Corners {
    let mut factor: f64 = 1.0;
    let mut limit = |length: f64, first: f64, second: f64| {
        let sum = first + second;
        if sum > 0.0 {
            factor = factor.min(length / sum);
        }
    };
    limit(rect.width, radii.top_left, radii.top_right);
    limit(rect.width, radii.bottom_left, radii.bottom_right);
    limit(rect.height, radii.top_left, radii.bottom_left);
    limit(rect.height, radii.top_right, radii.bottom_right);
    if factor >= 1.0 {
        return radii;
    }
    let factor = factor.max(0.0);
    Corners {
        top_left: radii.top_left * factor,
        top_right: radii.top_right * factor,
        bottom_right: radii.bottom_right * factor,
        bottom_left: radii.bottom_left * factor,
    }
}

/// The radii of the padding box: each corner less the wider of its two borders, never negative.
pub(super) fn inner(radii: Corners, border: Edges) -> Corners {
    let less = |radius: f64, first: f64, second: f64| (radius - first.max(second)).max(0.0);
    Corners {
        top_left: less(radii.top_left, border.left, border.top),
        top_right: less(radii.top_right, border.right, border.top),
        bottom_right: less(radii.bottom_right, border.right, border.bottom),
        bottom_left: less(radii.bottom_left, border.left, border.bottom),
    }
}

impl UiDocument {
    /// Write the committed document's display list into `sink`, allocating nothing, and count it.
    pub fn paint(&self, sink: &mut impl PaintSink) -> PaintCounts {
        let mut painter = Painter {
            document: self,
            out: Counting {
                sink,
                counts: PaintCounts::default(),
                clips: 0,
            },
            frames: [NO_FRAME; DEPTH],
            pending: [(0, false); DEPTH],
            pending_len: 0,
            layers: self.z_indexed > 0,
        };
        if let Some(root) = self.root {
            painter.context(root, 0, None);
            // Only a corrupted arena leaves clips open: close them.
            while painter.out.clips > 0 {
                painter.out.command(PaintCommand::PopClip {
                    node: self.id_of(root),
                });
            }
        }
        painter.out.counts
    }

    /// The whole display list in vectors: [`Self::paint`] into a [`DisplayList`].
    pub fn display_list(&self) -> DisplayList {
        let mut list = DisplayList::default();
        self.paint(&mut list);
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
        if self.styles[child as usize].layout.position != Position::Absolute {
            return frames[parent].content_width;
        }
        let mut depth = parent;
        while depth > 0
            && self.styles[frames[depth].slot as usize].layout.position == Position::Static
        {
            depth -= 1;
        }
        frames[depth].padding_width
    }

    /// A placed, shown node's boxes, as the display list draws them; `None` for a node `display: none` or not
    /// placed, which paints nothing.
    fn geometry(&self, slot: u32, containing: Option<f64>) -> Option<Geometry> {
        let entry: &Slot = &self.slots[slot as usize];
        let style: &Style = &self.styles[slot as usize];
        let rect = entry.node.and_then(|node| node.rect)?;
        if style.layout.display == Display::None {
            return None;
        }
        let Rect {
            x,
            y,
            width,
            height,
        } = rect;
        let border_box = PaintRect {
            x,
            y,
            width,
            height,
        };
        let border = style.layout.border;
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
        Some(Geometry {
            border_box,
            padding_box,
            content_box,
            radii: clamped(style.radii, border_box),
            clips: style.layout.overflow != Overflow::Visible && has_inside,
        })
    }

    /// Paint one node's own commands; returns its frame and whether what is inside it is painted.
    fn paint_node<S: PaintSink>(
        &self,
        slot: u32,
        containing: Option<f64>,
        out: &mut Counting<'_, S>,
    ) -> (Frame, bool) {
        let style: &Style = &self.styles[slot as usize];
        let mut frame = Frame { slot, ..NO_FRAME };
        let Some(Geometry {
            border_box,
            padding_box,
            content_box,
            radii,
            clips,
        }) = self.geometry(slot, containing)
        else {
            return (frame, false);
        };
        let node = self.id_of(slot);
        let border = style.layout.border;
        frame.content_width = content_box.width;
        frame.padding_width = padding_box.width;
        if visible(style.rgba) && !border_box.is_empty() {
            out.command(PaintCommand::Fill {
                node,
                rect: border_box,
                radii,
                rgba: style.rgba,
            });
        }
        let bordered =
            border.left > 0.0 || border.top > 0.0 || border.right > 0.0 || border.bottom > 0.0;
        if bordered && visible(style.border_rgba) && !border_box.is_empty() {
            out.command(PaintCommand::Border {
                node,
                rect: border_box,
                radii,
                widths: border,
                rgba: style.border_rgba,
            });
        }
        if clips {
            if padding_box.is_empty() {
                // Everything inside is clipped away.
                return (frame, false);
            }
            out.command(PaintCommand::PushClip {
                node,
                rect: padding_box,
                radii: inner(radii, border),
            });
            frame.clipped = true;
        }
        if let Some(leaf) = style.text
            && visible(style.text_rgba)
            && !self.in_lines(slot)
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
            out.command(PaintCommand::Content {
                node,
                rect: content_box,
                key,
            });
        }
        if style.layout.display.is_block() {
            self.paint_runs(slot, content_box, out);
        }
        (frame, true)
    }

    /// A text run set in its block container's lines (not on its own).
    fn in_lines(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        // `display: inline` (an inline-flex or inline-block text leaf is one box that sets its own text).
        style.layout.inline
            && style.layout.display == Display::Block
            && style.layout.position != Position::Absolute
            && self.slots[slot as usize]
                .node
                .and_then(|node| node.parent)
                .is_some_and(|parent| self.styles[parent as usize].layout.display.is_block())
    }

    /// The text of a block container's runs of inline-level children, set as its lines put it (`inline`).
    fn paint_runs<S: PaintSink>(
        &self,
        slot: u32,
        content_box: PaintRect,
        out: &mut Counting<'_, S>,
    ) {
        let level = |child: u32| {
            let layout = &self.styles[child as usize].layout;
            layout.inline
                && layout.position != Position::Absolute
                && layout.display != Display::None
        };
        let flowing = |child: u32| {
            let layout = &self.styles[child as usize].layout;
            layout.position != Position::Absolute && layout.display != Display::None
        };
        let next = |child: u32| {
            self.slots[child as usize]
                .node
                .and_then(|node| node.next_sibling)
        };
        let strut = self.styles[slot as usize].strut;
        let metrics = strut.and_then(|strut| {
            self.font(strut.font)
                .map(|font| text::line_metrics(font, &strut.style))
        });
        let align = strut.map_or(TextAlign::Start, |strut| strut.style.align);
        let source = PaintSource {
            document: self,
            containing: content_box.width,
        };
        let mut child = self.slots[slot as usize]
            .node
            .and_then(|node| node.first_child);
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
            // The run: inline-level children, with out-of-flow ones between them.
            let mut end = next(first);
            while let Some(current) = end
                && (level(current) || !flowing(current))
            {
                end = next(current);
                steps = steps.saturating_sub(1);
                if steps == 0 {
                    return;
                }
            }
            let breaker = Breaker {
                source: &source,
                run: Run {
                    container: slot,
                    first,
                    end,
                },
                width: content_box.width,
                strut: metrics,
                align,
            };
            let mut sink = RunPainter {
                document: self,
                out: &mut *out,
                left: content_box.x,
                anchor: None,
                current: None,
            };
            breaker.lay_out(&mut sink);
            sink.flush();
            child = end;
        }
    }
}

/// A node's boxes for painting: border, padding and content boxes, the border box's radii, and whether it clips what
/// is inside it.
#[derive(Clone, Copy, Debug)]
struct Geometry {
    border_box: PaintRect,
    padding_box: PaintRect,
    content_box: PaintRect,
    radii: Corners,
    clips: bool,
}

/// A block container's runs as the committed boxes give them: atomic inlines' margin boxes and baselines from their
/// boxes, text from the document.
struct PaintSource<'d> {
    document: &'d UiDocument,
    /// The container's content box width, which inline-level margins refer to.
    containing: f64,
}

impl inline::Source for PaintSource<'_> {
    fn item(&self, node: u32) -> Item<'_> {
        let document = self.document;
        let style = &document.styles[node as usize];
        let Some(entry) = document.slots[node as usize].node else {
            return Item::Skip;
        };
        let layout = &style.layout;
        if layout.display == Display::None || layout.position == Position::Absolute {
            return Item::Skip;
        }
        let atomic = || {
            let rect = entry.rect.unwrap_or(Rect::EMPTY);
            let margins = layout.margin.resolve(Some(self.containing));
            let height = rect.height + margins.vertical();
            let baseline = if entry.baseline.is_nan() || layout.overflow != Overflow::Visible {
                height
            } else {
                margins.top + entry.baseline
            };
            Item::Atomic {
                width: rect.width + margins.horizontal(),
                height,
                baseline,
            }
        };
        if !layout.inline || layout.display != Display::Block {
            return atomic();
        }
        if entry.first_child.is_some() {
            return Item::Inline;
        }
        if style.line_break {
            return Item::Break;
        }
        if let Some(leaf) = style.text.as_ref()
            && let Some(font) = document.font(leaf.font)
        {
            return Item::Text {
                font,
                text: &document.texts[node as usize],
                style: &leaf.style,
            };
        }
        if style.content.is_some() {
            atomic()
        } else {
            Item::Skip
        }
    }

    fn first_child(&self, node: u32) -> Option<u32> {
        self.document.slots[node as usize]
            .node
            .and_then(|node| node.first_child)
    }

    fn next_sibling(&self, node: u32) -> Option<u32> {
        self.document.slots[node as usize]
            .node
            .and_then(|node| node.next_sibling)
    }

    fn parent(&self, node: u32) -> Option<u32> {
        self.document.slots[node as usize]
            .node
            .and_then(|node| node.parent)
    }
}

/// Sets a run's words as `Text` commands: consecutive words of one text run on one line make one.
struct RunPainter<'d, 'a, 'b, S: PaintSink> {
    document: &'d UiDocument,
    out: &'a mut Counting<'b, S>,
    /// The container's content box's left.
    left: f64,
    /// From the run's coordinates to absolute ones, vertically: found from the first word's run, whose box knows its
    /// first baseline.
    anchor: Option<f64>,
    /// The line being set: (node, baseline, its first word's x, its end, its first glyph).
    current: Option<(u32, f64, f64, f64, usize)>,
}

impl<S: PaintSink> RunPainter<'_, '_, '_, S> {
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
        let metrics = text::line_metrics(font, &leaf.style);
        let baseline = baseline + anchor;
        let glyphs = self.out.counts.glyphs;
        self.out.command(PaintCommand::Text {
            node: document.id_of(slot),
            line: PaintRect {
                x: self.left + start,
                y: baseline - metrics.baseline,
                width: end - start,
                height: metrics.height,
            },
            baseline,
            font: leaf.font,
            font_size: leaf.style.font_size,
            rgba: style.text_rgba,
            first_glyph: saturate(first_glyph),
            glyph_count: saturate(glyphs - first_glyph),
        });
    }
}

/// Forwards a word's glyphs.
struct GlyphsOut<'a, 'b, S: PaintSink>(&'a mut Counting<'b, S>);

impl<S: PaintSink> LineSink for GlyphsOut<'_, '_, S> {
    fn glyph(&mut self, character: char, x: f64) {
        self.0.counts.glyphs += 1;
        self.0.sink.glyph(PaintGlyph { character, x });
    }

    fn end_line(&mut self, _x: f64, _width: f64) {}
}

impl<S: PaintSink> inline::Sink for RunPainter<'_, '_, '_, S> {
    fn word(&mut self, node: u32, word: &str, x: f64, width: f64, baseline: f64) {
        let document = self.document;
        if self.anchor.is_none() {
            let entry = document.slots[node as usize].node;
            let first = entry.and_then(|entry| Some(entry.rect?.y + entry.baseline));
            self.anchor = first
                .filter(|first| first.is_finite())
                .map(|first| first - baseline);
        }
        match self.current {
            Some((slot, line, _, ref mut end, _)) if slot == node && line == baseline => {
                *end = x + width;
            }
            _ => {
                self.flush();
                self.current = Some((node, baseline, x, x + width, self.out.counts.glyphs));
            }
        }
        let style = &document.styles[node as usize];
        if let Some(leaf) = style.text
            && visible(style.text_rgba)
            && let Some(font) = document.font(leaf.font)
        {
            text::place_word(
                font,
                &leaf.style,
                word,
                self.left + x,
                &mut GlyphsOut(&mut *self.out),
            );
        }
    }
}

/// Frames and clip stacks follow the tree's depth.
const DEPTH: usize = MAX_DEPTH as usize + 1;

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
    /// `z-index` makes a context of its own (CSS 2 §9.9.1, Flexbox §5.4).
    pub(super) fn layer(&self, slot: u32) -> Layer {
        let style = &self.styles[slot as usize];
        let positioned = style.layout.position != Position::Static;
        if let Some(z) = style.z_index {
            let flex_item = style.layout.position != Position::Absolute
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
    out: Counting<'a, S>,
    frames: [Frame; DEPTH],
    /// (slot, pushed) for each clipping ancestor entered without painting it.
    pending: [(u32, bool); DEPTH],
    pending_len: usize,
    /// The document holds a `z-index`: layers other than 0 can exist.
    layers: bool,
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

    /// A stacking context at `depth`: its own box, then its layers.
    fn context(&mut self, slot: u32, depth: usize, parent: Option<usize>) {
        let containing = self.containing(slot, parent);
        let (frame, enter) = self.document.paint_node(slot, containing, &mut self.out);
        self.frames[depth] = frame;
        if enter && depth + 1 < DEPTH {
            let mark = self.pending_len;
            if self.layers {
                self.layers_of(slot, depth, Sign::Negative);
            }
            self.flow(slot, depth);
            self.positioned(slot, depth);
            if self.layers {
                self.layers_of(slot, depth, Sign::Positive);
            }
            debug_assert_eq!(self.pending_len, mark);
        }
        if frame.clipped {
            self.out.command(PaintCommand::PopClip {
                node: self.document.id_of(slot),
            });
        }
    }

    /// The in-flow boxes inside `slot` (at `depth`) that are not positioned, with theirs, in tree order.
    fn flow(&mut self, slot: u32, depth: usize) {
        let mut child = self.first_child(slot);
        let mut steps = self.document.live_count;
        while let Some(current) = child {
            if self.document.layer(current) == Layer::Flow {
                let containing = self.containing(current, Some(depth));
                let (frame, enter) = self.document.paint_node(current, containing, &mut self.out);
                self.frames[depth + 1] = frame;
                if enter && depth + 2 < DEPTH {
                    self.flow(current, depth + 1);
                }
                if frame.clipped {
                    self.out.command(PaintCommand::PopClip {
                        node: self.document.id_of(current),
                    });
                }
            }
            child = self.next_sibling(current, &mut steps);
        }
    }

    /// The positioned boxes inside `slot` with `z-index` auto, and its contexts at 0, in tree order (step 4).
    fn positioned(&mut self, slot: u32, depth: usize) {
        let mut child = self.first_child(slot);
        let mut steps = self.document.live_count;
        while let Some(current) = child {
            match self.document.layer(current) {
                Layer::Context(0) => {
                    self.flush();
                    self.context(current, depth + 1, Some(depth));
                }
                Layer::Context(_) => {}
                Layer::Positioned => {
                    self.flush();
                    let containing = self.containing(current, Some(depth));
                    let (frame, enter) =
                        self.document.paint_node(current, containing, &mut self.out);
                    self.frames[depth + 1] = frame;
                    if enter && depth + 2 < DEPTH {
                        self.flow(current, depth + 1);
                        self.positioned(current, depth + 1);
                    }
                    if frame.clipped {
                        self.out.command(PaintCommand::PopClip {
                            node: self.document.id_of(current),
                        });
                    }
                }
                Layer::Flow => {
                    if let Some(mark) = self.enter_unpainted(current, depth) {
                        self.positioned(current, depth + 1);
                        self.leave(mark);
                    }
                }
            }
            child = self.next_sibling(current, &mut steps);
        }
    }

    /// The contexts of one sign inside `slot`'s stacking context, layer by layer from the lowest (steps 2 and 5).
    fn layers_of(&mut self, slot: u32, depth: usize, sign: Sign) {
        let mut above = None;
        while let Some(z) = self.next_layer(slot, depth, sign, above) {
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
            match self.document.layer(current) {
                Layer::Context(layer) => {
                    if layer == z {
                        self.flush();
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

    /// Whether anything inside `slot` can be painted: it is shown and placed, and not a clip with no room.
    fn visible_inside(&self, slot: u32) -> bool {
        self.document
            .geometry(slot, None)
            .is_some_and(|geometry| !geometry.clips || !geometry.padding_box.is_empty())
    }

    /// Enter `slot` (a child of the node at `depth`) without painting it: its frame, and its clip as pending.
    /// Returns the pending mark to leave it with, or `None` when nothing inside it can be painted.
    fn enter_unpainted(&mut self, slot: u32, depth: usize) -> Option<usize> {
        if depth + 2 >= DEPTH {
            return None;
        }
        let containing = self.containing(slot, Some(depth));
        let geometry = self.document.geometry(slot, containing)?;
        if geometry.clips && geometry.padding_box.is_empty() {
            return None;
        }
        let mark = self.pending_len;
        self.frames[depth + 1] = Frame {
            slot,
            clipped: false,
            content_width: geometry.content_box.width,
            padding_width: geometry.padding_box.width,
        };
        if geometry.clips {
            self.pending[self.pending_len] = (slot, false);
            self.pending_len += 1;
        }
        Some(mark)
    }

    /// Push every pending clip not pushed yet, outermost first: something inside them is about to be painted.
    fn flush(&mut self) {
        for index in 0..self.pending_len {
            let (slot, pushed) = self.pending[index];
            if pushed {
                continue;
            }
            self.pending[index].1 = true;
            if let Some(geometry) = self.document.geometry(slot, None) {
                let border = self.document.styles[slot as usize].layout.border;
                self.out.command(PaintCommand::PushClip {
                    node: self.document.id_of(slot),
                    rect: geometry.padding_box,
                    radii: inner(geometry.radii, border),
                });
            }
        }
    }

    /// Leave the pending clips above `mark`, popping those that were pushed.
    fn leave(&mut self, mark: usize) {
        while self.pending_len > mark {
            self.pending_len -= 1;
            let (slot, pushed) = self.pending[self.pending_len];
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
