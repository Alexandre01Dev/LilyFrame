//! Writing modes (CSS Writing Modes 3): the pass lays every box's content out in the box's own writing mode as if it
//! were `horizontal-tb`, in logical terms. A box's frame is its writing mode; in a frame, `width` is the inline size,
//! `height` the block size, `x` the inline offset from the inline-start edge and `y` the block offset from the
//! block-start edge, and edges are top = block-start, bottom = block-end, left = inline-start, right = inline-end.
//! Writing modes have the same flex, grid and alignment properties (they are logical already) and the same `float`,
//! `clear` and `vertical-align` (line-relative).
//!
//! - A style is read in the frame the box being laid out is in: a box reads its own style, and its children's, in its
//!   own writing mode ([`logical`]).
//! - A box whose writing mode is not its parent's (a frame root, CSS Writing Modes 3 §3.1) is the root of a
//!   formatting context of its own: a block container among them is a flow root (an inline box an inline-block). Its
//!   parent sizes and places it in the parent's frame; it lays itself and its content out in its own, its sizes and
//!   constraints turned across ([`super::Pass`]'s `across`), and its record turned back. An orthogonal one's auto
//!   inline size fits its content within the room its containing block's block size gives, else the viewport's
//!   (§7.3).
//! - Records stay in their parent's frame; placing them turns them into physical rectangles ([`physical_rect`]).

use super::super::style::{Display, EdgeLengths, Edges, Style, WritingMode};

/// The four edges of a physical box (`left`, `top`, `right`, `bottom`) in a frame's logical terms.
macro_rules! to_logical {
    ($edges:expr, $frame:expr, $ty:ident) => {{
        let e = $edges;
        match $frame {
            WritingMode::HorizontalTb => e,
            WritingMode::VerticalRl | WritingMode::SidewaysRl => $ty {
                top: e.right,
                bottom: e.left,
                left: e.top,
                right: e.bottom,
            },
            WritingMode::VerticalLr => $ty {
                top: e.left,
                bottom: e.right,
                left: e.top,
                right: e.bottom,
            },
            WritingMode::SidewaysLr => $ty {
                top: e.left,
                bottom: e.right,
                left: e.bottom,
                right: e.top,
            },
        }
    }};
}

/// The inverse of `to_logical`.
macro_rules! to_physical {
    ($edges:expr, $frame:expr, $ty:ident) => {{
        let e = $edges;
        match $frame {
            WritingMode::HorizontalTb => e,
            WritingMode::VerticalRl | WritingMode::SidewaysRl => $ty {
                right: e.top,
                left: e.bottom,
                top: e.left,
                bottom: e.right,
            },
            WritingMode::VerticalLr => $ty {
                left: e.top,
                right: e.bottom,
                top: e.left,
                bottom: e.right,
            },
            WritingMode::SidewaysLr => $ty {
                left: e.top,
                right: e.bottom,
                bottom: e.left,
                top: e.right,
            },
        }
    }};
}

fn logical_lengths(edges: EdgeLengths, frame: WritingMode) -> EdgeLengths {
    to_logical!(edges, frame, EdgeLengths)
}

fn physical_lengths(edges: EdgeLengths, frame: WritingMode) -> EdgeLengths {
    to_physical!(edges, frame, EdgeLengths)
}

/// Physical edges in a frame's terms.
pub(crate) fn logical_edges(edges: Edges, frame: WritingMode) -> Edges {
    to_logical!(edges, frame, Edges)
}

/// A frame's edges, physical.
pub(crate) fn physical_edges(edges: Edges, frame: WritingMode) -> Edges {
    to_physical!(edges, frame, Edges)
}

/// Edges in `from`'s terms in `to`'s.
pub(crate) fn reframe(edges: Edges, from: WritingMode, to: WritingMode) -> Edges {
    if from == to {
        edges
    } else {
        logical_edges(physical_edges(edges, from), to)
    }
}

/// A style's sizes, edges and ratio turned between the physical axes and a vertical frame's (the same both ways).
fn turn(style: &Style) -> Style {
    let mut turned = *style;
    turned.width = style.height;
    turned.height = style.width;
    turned.min_width = style.min_height;
    turned.min_height = style.min_width;
    turned.max_width = style.max_height;
    turned.max_height = style.max_width;
    turned.aspect_ratio = style.aspect_ratio.map(|ratio| 1.0 / ratio);
    turned.table.spacing_x = style.table.spacing_y;
    turned.table.spacing_y = style.table.spacing_x;
    turned
}

/// A box's (physical) style in `frame`'s terms; a frame root's makes it a formatting context of its own.
pub(crate) fn logical(style: &Style, frame: WritingMode, root: bool) -> Style {
    let mut view = if frame.is_vertical() {
        let mut view = turn(style);
        view.margin = logical_lengths(style.margin, frame);
        view.padding = logical_lengths(style.padding, frame);
        view.inset = logical_lengths(style.inset, frame);
        view.border = logical_edges(style.border, frame);
        view
    } else {
        *style
    };
    if root && view.display == Display::Block {
        view.display = Display::FlowRoot;
    }
    view
}

/// A style in `from`'s terms in `to`'s (a flex item's base-size variant made in its container's frame).
pub(crate) fn relogical(style: &Style, from: WritingMode, to: WritingMode) -> Style {
    if from == to {
        return *style;
    }
    let physical = if from.is_vertical() {
        let mut physical = turn(style);
        physical.margin = physical_lengths(style.margin, from);
        physical.padding = physical_lengths(style.padding, from);
        physical.inset = physical_lengths(style.inset, from);
        physical.border = physical_edges(style.border, from);
        physical
    } else {
        *style
    };
    logical(&physical, to, false)
}

/// A record's box (`x`, `y`, `width`, `height` in its parent's frame, from the parent's border-box origin) in physical
/// coordinates from the same origin, the parent's border box being `parent` (width, height) physically.
pub(crate) fn physical_rect(
    (x, y, width, height): (f64, f64, f64, f64),
    frame: WritingMode,
    (parent_width, parent_height): (f64, f64),
) -> (f64, f64, f64, f64) {
    match frame {
        WritingMode::HorizontalTb => (x, y, width, height),
        WritingMode::VerticalRl | WritingMode::SidewaysRl => {
            (parent_width - y - height, x, height, width)
        }
        WritingMode::VerticalLr => (y, x, height, width),
        WritingMode::SidewaysLr => (y, parent_height - x - width, height, width),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edges() -> Edges {
        Edges {
            left: 1.0,
            top: 2.0,
            right: 3.0,
            bottom: 4.0,
        }
    }

    #[test]
    fn edges_turn_there_and_back() {
        for frame in [
            WritingMode::HorizontalTb,
            WritingMode::VerticalRl,
            WritingMode::VerticalLr,
            WritingMode::SidewaysRl,
            WritingMode::SidewaysLr,
        ] {
            assert_eq!(
                physical_edges(logical_edges(edges(), frame), frame),
                edges()
            );
        }
        // vertical-rl: blocks stack from the right, lines run down.
        let rl = logical_edges(edges(), WritingMode::VerticalRl);
        assert_eq!((rl.top, rl.bottom, rl.left, rl.right), (3.0, 1.0, 2.0, 4.0));
    }

    #[test]
    fn rects_come_out_physical() {
        // A box 50 wide in the block axis, 100 along the line, 10 from the block start, in a vertical-rl box 300 wide.
        assert_eq!(
            physical_rect(
                (0.0, 10.0, 100.0, 50.0),
                WritingMode::VerticalRl,
                (300.0, 200.0)
            ),
            (240.0, 0.0, 50.0, 100.0)
        );
        assert_eq!(
            physical_rect(
                (0.0, 10.0, 100.0, 50.0),
                WritingMode::VerticalLr,
                (300.0, 200.0)
            ),
            (10.0, 0.0, 50.0, 100.0)
        );
        assert_eq!(
            physical_rect(
                (0.0, 10.0, 100.0, 50.0),
                WritingMode::SidewaysLr,
                (300.0, 200.0)
            ),
            (10.0, 100.0, 50.0, 100.0)
        );
    }
}
