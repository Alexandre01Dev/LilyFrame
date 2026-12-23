//! Where an inline box with nothing of its own to show is, for scripts. Chromium 152 lays none out (it is "culled",
//! `InlineItemsBuilder::BoxInfo`): getBoundingClientRect and offsetHeight give what surrounds the texts and boxes in it, a
//! padded or shifted one included. The core keeps the box of its own font; this is found when it is asked for.

use crate::core::LayoutBox;
use crate::document::Document;
use crate::page::{Node, Page};
use crate::style::{DISPLAY_CONTENTS, DISPLAY_INLINE, DISPLAY_NONE, Length, POSITION_ABSOLUTE, POSITION_FIXED, POSITION_STATIC};
use crate::view::View;
use std::ops::Range;

/// How many such boxes in each other are looked through; one with more in it answers with its own box.
const DEPTH: usize = 64;

/// The pieces an inline box is around.
#[derive(Default)]
struct Pieces {
    nodes: Vec<usize>,
    /// Whether one may reach out of the box of the font.
    reaches: bool,
}

fn any(sides: [Length; 4]) -> bool {
    sides.iter().any(|&side| !matches!(side, Length::Auto | Length::Points(0.0)))
}

/// Whether its own values give an inline box a box: something drawn, room on its sides, a place it is moved to.
fn boxed(node: &Node) -> bool {
    let style = &node.style;
    style.position() != POSITION_STATIC
        || style.rgba() != 0
        || style.border() != [0.0; 4]
        || any(style.padding())
        || any(style.margin())
        || node.background.is_some()
        || node.border_image.is_some()
        || node.shadows.is_some()
        || node.outline.is_some()
        || node.group_opacity.is_some()
        || node.filter.is_some()
        || node.backdrop.is_some()
        || node.blend != 0
        || node.mask.is_some()
        || node.clip_path.is_some()
        || node.anchor.is_some()
}

/// A text drawn in several fonts, a leaf each, is in a box of the compiler's.
fn runs(node: &Node) -> bool {
    node.name.as_deref() == Some("#text-runs")
}

/// Such a leaf's box as high as the lines of its text's own font, which Chromium's texts are: the core has it as high as those
/// of the font that draws it, unless the text gives a line height.
fn on_own_lines(page: &Page, doc: &mut Document, n: usize, b: &mut LayoutBox) {
    let node = &page.nodes[n];
    let Some(around) = node.parent.map(|p| &page.nodes[p]).filter(|p| runs(p) && node.text_style.line_height <= 0.0) else { return };
    let Some(own) = around.parent.and_then(|p| page.nodes[p].strut.as_ref()) else { return };
    if around.style.axes().0 {
        return;
    }
    let ((ascent, descent), (above, below)) = (doc.line_metrics(own), doc.line_metrics(&node.text_style));
    (b.y, b.height) = (b.y + above - ascent, b.height + ascent + descent - above - below);
    (b.drawn_y, b.drawn_height) = (b.drawn_y + above - ascent, b.drawn_height + ascent + descent - above - below);
}

/// Adds the pieces of the inline box `n`; false, with none added, for one that has a box.
fn gather(page: &Page, doc: &mut Document, n: usize, depth: usize, pieces: &mut Pieces) -> bool {
    let node = &page.nodes[n];
    if depth == DEPTH || boxed(node) {
        return false;
    }
    let first = pieces.nodes.len();
    for &c in &node.children {
        let child = &page.nodes[c];
        let style = &child.style;
        if style.display() == DISPLAY_NONE || matches!(style.position(), POSITION_ABSOLUTE | POSITION_FIXED) || style.float() != 0 {
            continue;
        }
        if child.text.is_some() || child.line_break {
            pieces.nodes.push(c);
            continue;
        }
        if runs(child) {
            pieces.nodes.extend(&child.children);
            continue;
        }
        // An atomic inline or a block in it, a box with margins, off the baseline or of another font: it needs its own.
        let plain = match style.display() {
            DISPLAY_CONTENTS => true,
            DISPLAY_INLINE => {
                !any(style.margin())
                    && style.vertical_align() == 0
                    && match (&node.strut, &child.strut) {
                        (Some(own), Some(other)) => {
                            own.face == other.face && own.font_size == other.font_size || doc.line_metrics(own) == doc.line_metrics(other)
                        }
                        _ => true,
                    }
            }
            _ => false,
        };
        if !plain {
            pieces.nodes.truncate(first);
            return false;
        }
        if !gather(page, doc, c, depth + 1, pieces) {
            pieces.nodes.push(c);
            pieces.reaches |= any(style.padding()) || style.border() != [0.0; 4] || style.position() != POSITION_STATIC;
        }
    }
    true
}

/// `b`, the box of an inline box, put around its pieces; as it is when none shows.
fn around(b: &LayoutBox, pieces: &[Option<LayoutBox>]) -> LayoutBox {
    let mut out = *b;
    let mut shown = pieces.iter().flatten().filter(|p| p.width > 0.0 || p.height > 0.0).peekable();
    let Some(first) = shown.peek() else { return out };
    // (offsetTop is its first piece's.)
    out.offset_y += first.y - b.y;
    let mut edges = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut drawn = edges;
    for p in shown {
        for (edges, [x, y, w, h]) in [(&mut edges, [p.x, p.y, p.width, p.height]), (&mut drawn, [p.drawn_x, p.drawn_y, p.drawn_width, p.drawn_height])] {
            *edges = [edges[0].min(x), edges[1].min(y), edges[2].max(x + w), edges[3].max(y + h)];
        }
    }
    [out.x, out.y, out.width, out.height] = [edges[0], edges[1], edges[2] - edges[0], edges[3] - edges[1]];
    [out.drawn_x, out.drawn_y, out.drawn_width, out.drawn_height] = [drawn[0], drawn[1], drawn[2] - drawn[0], drawn[3] - drawn[1]];
    out
}

impl View {
    /// The pieces of `n`, among `pieces`, when Chromium has no box for it and they may reach out of the one the core has.
    fn culled(&mut self, n: usize, pieces: &mut Pieces) -> Option<Range<usize>> {
        let node = self.page.nodes.get(n)?;
        if node.style.display() != DISPLAY_INLINE || node.children.is_empty() {
            return None;
        }
        let first = pieces.nodes.len();
        pieces.reaches = false;
        if gather(&self.page, &mut self.doc, n, 0, pieces) && pieces.reaches {
            return Some(first..pieces.nodes.len());
        }
        pieces.nodes.truncate(first);
        None
    }

    fn pieces_read(&mut self, pieces: &Pieces) -> Vec<Option<LayoutBox>> {
        let mut read = Vec::with_capacity(pieces.nodes.len());
        if !pieces.nodes.is_empty() {
            self.doc.read_places(pieces.nodes.iter().map(|&n| Some(n)), |b| read.push(b.copied()));
            for (&n, b) in pieces.nodes.iter().zip(&mut read) {
                if let Some(b) = b {
                    on_own_lines(&self.page, &mut self.doc, n, b);
                }
            }
        }
        read
    }

    /// `Document::read_box`, for a script.
    pub fn read_box(&mut self, n: usize) -> Option<(LayoutBox, Option<usize>)> {
        let (b, parent) = self.doc.read_box(n)?;
        let mut pieces = Pieces::default();
        if self.culled(n, &mut pieces).is_none() {
            return Some((b, parent));
        }
        let read = self.pieces_read(&pieces);
        Some((around(&b, &read), parent))
    }

    /// `Document::read_places`, for a script.
    pub fn read_places(&mut self, nodes: &[Option<usize>], mut each: impl FnMut(Option<&LayoutBox>)) {
        let mut pieces = Pieces::default();
        let mut culled = Vec::new();
        for (at, n) in nodes.iter().enumerate() {
            if let Some(range) = n.and_then(|n| self.culled(n, &mut pieces)) {
                culled.push((at, range));
            }
        }
        let read = self.pieces_read(&pieces);
        let mut culled = culled.into_iter().peekable();
        let mut at = 0;
        self.doc.read_places(nodes.iter().copied(), |b| {
            match culled.next_if(|(of, _)| *of == at) {
                Some((_, range)) => each(b.map(|b| around(b, &read[range])).as_ref()),
                None => each(b),
            }
            at += 1;
        });
    }
}
