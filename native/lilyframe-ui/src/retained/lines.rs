//! Where an inline box or a text is on each of the lines it goes over: its rectangle is what surrounds them all, which
//! holds what is beside it on its first and last lines. The lines of a container are broken for it when somebody asks
//! (a press in such a box, `getClientRects`), as the painter breaks them (`UiDocument::told_lines`), and the last ones asked for
//! are kept until the layout changes: no page pays for it at its layout.

use super::paint::{LineBox, PaintRect};
use super::{LayoutIdentity, NodeId, Rect, UiDocument, committed_node};
use crate::flex::pass::multicol::FragmentRun;
use crate::flex::{Display, Edges, Float};
use crate::layout::MAX_DEPTH;

/// The containers whose lines are kept: a pointer goes back and forth over a few of them.
const KEPT: usize = 8;
/// The boxes on lines kept for them all, but for the last one's, which are kept however many they are.
const KEPT_BOXES: usize = 1 << 14;

/// The most fragments of a box in columns a point is looked for in; past them, it is where its rectangle is.
const MOST_FRAGMENTS: usize = 1 << 12;

/// A container's boxes on its lines, by slot and then from the first line; for one layout of it.
#[derive(Debug)]
struct Lines {
    container: u32,
    laid: (LayoutIdentity, PaintRect),
    boxes: Vec<LineBox>,
}

/// The lines last asked for, the latest last (`UiDocument::kept_lines`), for one scene revision.
#[derive(Debug, Default)]
pub(crate) struct KeptLines {
    scene: u64,
    of: Vec<Lines>,
}

impl KeptLines {
    pub(super) fn heap_bytes(&self) -> usize {
        let boxes: usize = self.of.iter().map(|lines| lines.boxes.capacity()).sum();
        self.of.capacity() * size_of::<Lines>() + boxes * size_of::<LineBox>()
    }

    /// `slot`'s in the lines of `container`, when they are kept.
    fn find(&mut self, container: u32, laid: &(LayoutIdentity, PaintRect), slot: u32) -> Option<&[LineBox]> {
        let index = self.of.iter().position(|lines| lines.container == container && lines.laid == *laid)?;
        // (The latest last.)
        self.of[index..].rotate_left(1);
        let boxes = &self.of.last()?.boxes;
        let from = boxes.partition_point(|part| part.slot < slot);
        let to = from + boxes[from..].partition_point(|part| part.slot == slot);
        Some(&boxes[from..to])
    }

    fn keep(&mut self, lines: Lines) {
        self.of.retain(|kept| kept.container != lines.container);
        let mut boxes = lines.boxes.len();
        let mut from = self.of.len();
        while from > 0 && self.of.len() - from + 1 < KEPT {
            boxes = boxes.saturating_add(self.of[from - 1].boxes.len());
            if boxes > KEPT_BOXES {
                break;
            }
            from -= 1;
        }
        self.of.drain(..from);
        self.of.push(lines);
    }
}

impl UiDocument {
    /// Whether `slot` is an inline box or a text set in its container's lines.
    pub(super) fn on_a_line(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        style.content.is_none()
            && style.layout.inline
            && style.layout.display == Display::Block
            && style.layout.float == Float::None
            && !style.layout.position.out_of_flow()
    }

    /// The block container in whose lines `slot` is set; None for a box that is in none.
    fn lines_of(&self, slot: u32) -> Option<u32> {
        let boxes = self.boxes();
        let mut at = slot;
        for _ in 0..MAX_DEPTH {
            if !self.on_a_line(at) {
                // (A flex or grid item is laid out by itself.)
                return (at != slot && self.styles[at as usize].layout.display.is_block()).then_some(at);
            }
            at = boxes.parent(at)?;
        }
        None
    }

    /// Whether the columns took lines of the container `slot` elsewhere than where its layout set them, in a single column.
    fn lines_moved(&self, slot: u32) -> bool {
        self.multicols > 0
            && self.slots[slot as usize].node.as_ref().and_then(|node| node.layout).is_some_and(|LayoutIdentity { era, children, .. }| {
                self.engine.column_lines(era, children).is_some_and(|(_, shifts)| !shifts.is_empty())
                    || self.engine.column_runs(era, children).is_some()
            })
    }

    /// Whether `slot` is an inline box or a text the columns took elsewhere than its layout put it (`set_at`).
    pub(super) fn moved_on_lines(&self, slot: u32) -> bool {
        self.multicols > 0
            && self.on_a_line(slot)
            // (A `<br>` is placed by the layout: Chromium maps it through the first fragment of its block.)
            && !self.styles[slot as usize].line_break
            && self.lines_of(slot).is_some_and(|container| self.lines_moved(container))
    }

    /// Where `slot`, placed at `rect`, is: an inline box or a text in lines the columns moved was placed in a single column, and
    /// is what surrounds its boxes on them, the empty ones aside (`gfx::RectF::Union`, as Chromium's
    /// `getBoundingClientRect`).
    pub(super) fn set_at(&self, slot: u32, rect: Rect) -> Rect {
        if !self.moved_on_lines(slot) {
            return rect;
        }
        let around = |boxes: &[LineBox]| {
            let mut around: Option<[f64; 4]> = None;
            for PaintRect { x, y, width, height } in boxes.iter().map(|part| part.rect) {
                let empty = width <= 0.0 || height <= 0.0;
                around = Some(match around {
                    Some(own) if empty => own,
                    Some([left, top, right, bottom]) if right > left && bottom > top => {
                        [left.min(x), top.min(y), right.max(x + width), bottom.max(y + height)]
                    }
                    _ => [x, y, x + width, y + height],
                });
            }
            around
        };
        match self.look_at_lines(slot, around).flatten() {
            Some([left, top, right, bottom]) => Rect { x: left, y: top, width: right - left, height: bottom - top },
            None => rect,
        }
    }

    /// The tallest `slot`, set in lines, is on one line: its content area and its edges (percentages of its container's
    /// width taken as none, a height too small rather than too large).
    fn line_reach(&self, slot: u32) -> f64 {
        let style = &self.styles[slot as usize];
        let (over, under) = self.line_area(slot);
        if style.text.is_some() {
            return over + under;
        }
        let (border, padding) = (style.layout.border, style.layout.padding.resolve(None));
        let edges = |edges: Edges| if style.layout.writing_mode.is_vertical() { edges.horizontal() } else { edges.vertical() };
        over + under + edges(border) + edges(padding)
    }

    /// `slot`'s boxes on its lines, from the first, given to `look`; None for a box that is not set in lines, and for one
    /// whose lines are not known, whose rectangle says all there is to say.
    pub(super) fn look_at_lines<T>(&self, slot: u32, look: impl FnOnce(&[LineBox]) -> T) -> Option<T> {
        let container = self.lines_of(slot)?;
        let node = self.slots.get(container as usize)?.node.as_ref()?;
        let content_box = self.content_box_of(container)?;
        let laid = (node.layout?, content_box);
        // (Asked for while they are looked at: broken for this one alone.)
        let Ok(mut kept) = self.kept_lines.try_borrow_mut() else { return None };
        if kept.scene != self.scene_revision() {
            kept.of.clear();
            kept.scene = self.scene_revision();
        }
        if !kept.of.iter().any(|lines| lines.container == container && lines.laid == laid) {
            let boxes = self.told_lines(container, content_box);
            kept.keep(Lines { container, laid, boxes });
        }
        kept.find(container, &laid, slot).filter(|boxes| !boxes.is_empty()).map(look)
    }

    /// Whether `slot`, whose rectangle `rect` holds the point, is there: on one of its lines, for what is set in several; in one
    /// of its fragments, for a box the columns broke.
    pub(super) fn on_its_lines(&self, slot: u32, rect: Rect, (x, y): (f64, f64)) -> bool {
        const PAST: f64 = 0.05;
        if !self.on_a_line(slot) {
            let in_one = |runs: &[FragmentRun]| {
                runs.iter().any(|run| {
                    (0..run.count).any(|index| {
                        let [left, top, width, height] = run.fragment(index);
                        Rect { x: rect.x + left, y: rect.y + top, width, height }.contains(x, y)
                    })
                })
            };
            return self.multicols == 0 || self.fragments_of(slot, MOST_FRAGMENTS).is_none_or(in_one);
        }
        let across = if self.styles[slot as usize].layout.writing_mode.is_vertical() { rect.width } else { rect.height };
        // (On one line, as most are; the columns can put two lines side by side.)
        if across <= self.line_reach(slot) + PAST && !self.moved_on_lines(slot) {
            return true;
        }
        let holds = |part: &LineBox| {
            let rect = part.rect;
            x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height
        };
        self.look_at_lines(slot, |boxes| boxes.iter().any(holds)).unwrap_or(true)
    }

    /// A live node's boxes where they are drawn, as `getClientRects` gives them (CSSOM View 1 §6): one for each line an
    /// inline box or a text is on and one for each column a box is broken in, else its box (`NodePlace::drawn_box`); none for
    /// a node without a box, and for an identifier naming no live node of this document.
    pub fn client_rects(&self, node: NodeId) -> Vec<crate::flex::Rect> {
        let slot = node.slot;
        let Some(rect) = committed_node(&self.slots, self.epoch, node).and_then(|entry| entry.rect) else { return Vec::new() };
        let place = self.node_place(node, &mut super::cssom::WaysUp::default()).unwrap_or_default();
        if place.flags & super::box_flags::LAID_OUT == 0 {
            return Vec::new();
        }
        let rect = self.set_at(slot, rect);
        let parts = self.pieces_of(slot, rect);
        if parts.len() < 2 {
            return vec![place.drawn_box];
        }
        parts.into_iter().map(|part| self.part_drawn(slot, rect, part, &place)).collect()
    }

    /// The boxes of `slot`, which are around `rect` as laid out: those of an inline box or a text on its lines, those of a box
    /// the columns broke in them; none for any other.
    pub(super) fn pieces_of(&self, slot: u32, rect: Rect) -> Vec<Rect> {
        let whole = |part: &LineBox| Rect { x: part.rect.x, y: part.rect.y, width: part.rect.width, height: part.rect.height };
        let mut parts: Vec<Rect> = self.look_at_lines(slot, |boxes| boxes.iter().map(whole).collect()).unwrap_or_default();
        if self.multicols > 0 && !self.on_a_line(slot) {
            let runs = self.fragments_of(slot, MOST_FRAGMENTS).unwrap_or_default();
            parts.extend(runs.iter().flat_map(|run| (0..run.count).map(|index| run.fragment(index))).map(|[x, y, width, height]| {
                Rect { x: rect.x + x, y: rect.y + y, width, height }
            }));
        }
        parts
    }

    /// Whether the box of a live node is at a point, as it is laid out (its rounded corners aside): its rectangle, and for an
    /// inline box or a text one of its lines.
    pub fn is_at(&self, node: NodeId, x: f64, y: f64) -> bool {
        let Some(rect) = committed_node(&self.slots, self.epoch, node).and_then(|entry| entry.rect) else { return false };
        let rect = self.set_at(node.slot, rect);
        rect.contains(x, y) && self.on_its_lines(node.slot, rect, (x, y))
    }
}
