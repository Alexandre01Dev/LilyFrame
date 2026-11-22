//! The display list: what a renderer draws for the committed document, in painter order.
//!
//! The document is walked in tree (pre)order, the order of the scene and of hit-testing. For each node:
//!
//! 1. `Fill`, its background, when it is visible (nonzero alpha) and its box is not empty;
//! 2. `Border`, when a border width is positive and the border color visible;
//! 3. `PushClip`, its padding box, when its overflow is not `visible` and it has something inside to clip;
//! 4. its content: one `Text` per line of a text leaf (its glyphs in the glyph list), or `Content` for a leaf the host
//!    measured and draws itself (an image);
//! 5. its children, then `PopClip` if it pushed one.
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
use crate::layout::MAX_DEPTH;
use crate::text::{self, LineSink};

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
        let mut out = Counting {
            sink,
            counts: PaintCounts::default(),
            clips: 0,
        };
        let Some(root) = self.root else {
            return out.counts;
        };
        let mut frames = [NO_FRAME; MAX_DEPTH as usize + 1];
        let mut depth = 0usize;
        let mut current = root;
        // The root's containing block has no width (the document is laid out unconstrained).
        let mut containing: Option<f64> = None;
        // Bounded even on a corrupted arena: every live node is entered at most once.
        let mut budget = self.live_count;
        while let Some(node) = self.slots.get(current as usize).and_then(|slot| slot.node) {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let (frame, enter) = self.paint_node(current, containing, &mut out);
            frames[depth] = frame;
            if enter
                && let Some(child) = node.first_child
                && depth + 1 < frames.len()
            {
                depth += 1;
                current = child;
                containing = Some(self.containing_width(child, &frames, depth - 1));
                continue;
            }
            // Leave this node and every ancestor that has no next sibling.
            loop {
                let frame = frames[depth];
                if frame.clipped {
                    out.command(PaintCommand::PopClip {
                        node: self.id_of(frame.slot),
                    });
                }
                if depth == 0 {
                    return out.counts;
                }
                let next = self.slots[frame.slot as usize]
                    .node
                    .and_then(|node| node.next_sibling);
                if let Some(next) = next {
                    current = next;
                    containing = Some(self.containing_width(next, &frames, depth - 1));
                    break;
                }
                depth -= 1;
            }
        }
        // Only a corrupted arena ends here: close what was opened.
        while out.clips > 0 {
            out.command(PaintCommand::PopClip {
                node: self.id_of(frames[0].slot),
            });
        }
        out.counts
    }

    /// The whole display list in vectors: [`Self::paint`] into a [`DisplayList`].
    pub fn display_list(&self) -> DisplayList {
        let mut list = DisplayList::default();
        self.paint(&mut list);
        list
    }

    fn id_of(&self, slot: u32) -> NodeId {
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

    /// Paint one node's own commands; returns its frame and whether its children are painted.
    fn paint_node<S: PaintSink>(
        &self,
        slot: u32,
        containing: Option<f64>,
        out: &mut Counting<'_, S>,
    ) -> (Frame, bool) {
        let entry: &Slot = &self.slots[slot as usize];
        let style: &Style = &self.styles[slot as usize];
        let mut frame = Frame { slot, ..NO_FRAME };
        let Some(rect) = entry.node.and_then(|node| node.rect) else {
            return (frame, false);
        };
        if style.layout.display == Display::None {
            return (frame, false);
        }
        let node = self.id_of(slot);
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
        frame.content_width = content_box.width;
        frame.padding_width = padding_box.width;
        let radii = clamped(style.radii, border_box);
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
        let has_inside = entry.node.is_some_and(|node| node.first_child.is_some())
            || style.text.is_some()
            || style.content.is_some();
        if style.layout.overflow != Overflow::Visible && has_inside {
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
        (frame, true)
    }
}

#[cfg(test)]
mod tests;
