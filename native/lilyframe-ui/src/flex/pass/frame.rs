//! Writing modes and directions (CSS Writing Modes 3): the pass lays every box's content out in the box's own frame,
//! its writing mode and direction, as if it were `horizontal-tb` and `ltr`, in logical terms. In a frame, `width` is
//! the inline size, `height` the block size, `x` the inline offset from the inline-start edge and `y` the block offset
//! from the block-start edge, and edges are top = block-start, bottom = block-end, left = inline-start, right =
//! inline-end. Frames have the same flex, grid and alignment properties (they are logical already) and the same
//! `vertical-align`; `float` and `clear` are line-relative (line-left is the inline start but in `rtl`).
//!
//! - A style is read in the frame the box being laid out is in: a box reads its own style, and its children's, in its
//!   own frame ([`logical`]).
//! - A box whose writing mode is not its parent's (a frame root, CSS Writing Modes 3 §3.1) is the root of a
//!   formatting context of its own: a block container among them is a flow root (an inline box an inline-block). A
//!   box whose frame is not its parent's is sized and placed in the parent's frame; it lays itself and its content out
//!   in its own, its sizes and constraints turned across ([`super::Pass`]'s `across`), and its record turned back. An
//!   orthogonal one's auto inline size fits its content within the room its containing block's block size gives, else
//!   the viewport's (§7.3). One in another direction only keeps its margins collapsing and its baselines.
//! - Records stay in their parent's frame; placing them turns them into physical rectangles ([`physical_rect`]).

use super::super::style::{
    Clear, Direction, Display, EdgeLengths, Edges, Float, Style, WritingMode,
};

/// A box's frame: its writing mode and its direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Frame {
    pub mode: WritingMode,
    pub rtl: bool,
}

impl Frame {
    /// `horizontal-tb`, `ltr`: logical terms are physical.
    pub(crate) const HORIZONTAL: Frame = Frame {
        mode: WritingMode::HorizontalTb,
        rtl: false,
    };

    pub(crate) fn of(style: &Style) -> Frame {
        Frame {
            mode: style.writing_mode,
            rtl: style.text_direction == Direction::Rtl,
        }
    }

    /// Lines run vertically: the inline axis is the physical vertical one.
    pub(crate) fn is_vertical(self) -> bool {
        self.mode.is_vertical()
    }

    /// Blocks stack right to left.
    pub(crate) fn block_reversed(self) -> bool {
        matches!(self.mode, WritingMode::VerticalRl | WritingMode::SidewaysRl)
    }

    /// Lines run right to left, or bottom to top.
    pub(crate) fn inline_reversed(self) -> bool {
        (self.mode == WritingMode::SidewaysLr) != self.rtl
    }
}

/// The four edges of a physical box (`left`, `top`, `right`, `bottom`) in a frame's logical terms.
macro_rules! to_logical {
    ($edges:expr, $frame:expr, $ty:ident) => {{
        let (e, f) = ($edges, $frame);
        let reversed = f.inline_reversed();
        if f.is_vertical() {
            let (left, right) = if reversed {
                (e.bottom, e.top)
            } else {
                (e.top, e.bottom)
            };
            let (top, bottom) = if f.block_reversed() {
                (e.right, e.left)
            } else {
                (e.left, e.right)
            };
            $ty {
                left,
                top,
                right,
                bottom,
            }
        } else if reversed {
            $ty {
                left: e.right,
                right: e.left,
                ..e
            }
        } else {
            e
        }
    }};
}

/// The inverse of `to_logical`.
macro_rules! to_physical {
    ($edges:expr, $frame:expr, $ty:ident) => {{
        let (l, f) = ($edges, $frame);
        let reversed = f.inline_reversed();
        if f.is_vertical() {
            let (top, bottom) = if reversed {
                (l.right, l.left)
            } else {
                (l.left, l.right)
            };
            let (left, right) = if f.block_reversed() {
                (l.bottom, l.top)
            } else {
                (l.top, l.bottom)
            };
            $ty {
                left,
                top,
                right,
                bottom,
            }
        } else if reversed {
            $ty {
                left: l.right,
                right: l.left,
                ..l
            }
        } else {
            l
        }
    }};
}

fn logical_lengths(edges: EdgeLengths, frame: Frame) -> EdgeLengths {
    to_logical!(edges, frame, EdgeLengths)
}

fn physical_lengths(edges: EdgeLengths, frame: Frame) -> EdgeLengths {
    to_physical!(edges, frame, EdgeLengths)
}

/// Physical edges in a frame's terms.
pub(crate) fn logical_edges(edges: Edges, frame: Frame) -> Edges {
    to_logical!(edges, frame, Edges)
}

/// A frame's edges, physical.
pub(crate) fn physical_edges(edges: Edges, frame: Frame) -> Edges {
    to_physical!(edges, frame, Edges)
}

/// `border-style: hidden` sides (`TableStyle::hidden_borders`: bit 0 top, 1 right, 2 bottom, 3 left) mapped as `map`
/// maps edges.
fn map_sides(sides: u8, map: impl Fn(Edges) -> Edges) -> u8 {
    let side = |bit: u8| if sides & bit != 0 { 1.0 } else { 0.0 };
    let mapped = map(Edges { left: side(8), top: side(1), right: side(2), bottom: side(4) });
    u8::from(mapped.top > 0.0) | u8::from(mapped.right > 0.0) << 1 | u8::from(mapped.bottom > 0.0) << 2 | u8::from(mapped.left > 0.0) << 3
}

/// Edges in `from`'s terms in `to`'s.
pub(crate) fn reframe(edges: Edges, from: Frame, to: Frame) -> Edges {
    if from == to {
        edges
    } else {
        logical_edges(physical_edges(edges, from), to)
    }
}

/// A style's sizes, edges and ratio turned between the physical axes and a vertical frame's (the same both ways).
/// `border-spacing` stays: its first value is the spacing in the table's inline axis, its second in its block axis
/// (Chromium 152 probed: a `vertical-lr` table with `border-spacing: 10px 0` has its cells 10 apart from top to bottom,
/// its rows touching; WPT css-writing-modes `border-spacing-vlr-003`).
fn turn(style: &Style) -> Style {
    let mut turned = *style;
    turned.width = style.height;
    turned.height = style.width;
    turned.min_width = style.min_height;
    turned.min_height = style.min_width;
    turned.max_width = style.max_height;
    turned.max_height = style.max_width;
    turned.aspect_ratio = style.aspect_ratio.map(|ratio| 1.0 / ratio);
    turned.contain_intrinsic_width = style.contain_intrinsic_height;
    turned.contain_intrinsic_height = style.contain_intrinsic_width;
    // `overflow` is the inline axis's value in a frame, `overflow_y` the block axis's.
    if let Some(vertical) = style.overflow_y {
        turned.overflow = vertical;
        turned.overflow_y = Some(style.overflow);
    }
    turned
}

/// Line-left and line-right as the inline start and end (swapped in `rtl`; the same both ways).
fn sides(style: &mut Style, frame: Frame) {
    if frame.rtl {
        style.float = match style.float {
            Float::Left => Float::Right,
            Float::Right => Float::Left,
            other => other,
        };
        style.clear = match style.clear {
            Clear::Left => Clear::Right,
            Clear::Right => Clear::Left,
            other => other,
        };
    }
}

/// A box's (physical) style in `frame`'s terms; a frame root's makes it a formatting context of its own.
pub(crate) fn logical(style: &Style, frame: Frame, root: bool) -> Style {
    let mut view = if frame.is_vertical() {
        turn(style)
    } else {
        *style
    };
    if frame != Frame::HORIZONTAL {
        view.margin = logical_lengths(style.margin, frame);
        view.padding = logical_lengths(style.padding, frame);
        view.inset = logical_lengths(style.inset, frame);
        view.border = logical_edges(style.border, frame);
        view.table.hidden_borders = map_sides(style.table.hidden_borders, |edges| logical_edges(edges, frame));
        sides(&mut view, frame);
    }
    if root && view.display == Display::Block {
        view.display = Display::FlowRoot;
    }
    view
}

/// A style in `from`'s terms in `to`'s (a flex item's base-size variant made in its container's frame).
pub(crate) fn relogical(style: &Style, from: Frame, to: Frame) -> Style {
    if from == to {
        return *style;
    }
    let mut physical = if from.is_vertical() {
        turn(style)
    } else {
        *style
    };
    physical.margin = physical_lengths(style.margin, from);
    physical.padding = physical_lengths(style.padding, from);
    physical.inset = physical_lengths(style.inset, from);
    physical.border = physical_edges(style.border, from);
    physical.table.hidden_borders = map_sides(style.table.hidden_borders, |edges| physical_edges(edges, from));
    sides(&mut physical, from);
    logical(&physical, to, false)
}

/// A record's box (`x`, `y`, `width`, `height` in its parent's frame, from the parent's border-box origin) in physical
/// coordinates from the same origin, the parent's border box being `parent` (width, height) physically.
pub(crate) fn physical_rect(
    (x, y, width, height): (f64, f64, f64, f64),
    frame: Frame,
    (parent_width, parent_height): (f64, f64),
) -> (f64, f64, f64, f64) {
    let reversed = frame.inline_reversed();
    if frame.is_vertical() {
        let left = if frame.block_reversed() {
            parent_width - y - height
        } else {
            y
        };
        let top = if reversed {
            parent_height - x - width
        } else {
            x
        };
        (left, top, height, width)
    } else if reversed {
        (parent_width - x - width, y, width, height)
    } else {
        (x, y, width, height)
    }
}

/// The inverse of [`physical_rect`]: a physical box (from its parent's border-box top left corner, the parent's border
/// box being `parent` physically) in `frame`'s terms.
pub(crate) fn logical_rect(
    (left, top, width, height): (f64, f64, f64, f64),
    frame: Frame,
    (parent_width, parent_height): (f64, f64),
) -> (f64, f64, f64, f64) {
    let reversed = frame.inline_reversed();
    if frame.is_vertical() {
        let y = if frame.block_reversed() {
            parent_width - left - width
        } else {
            left
        };
        let x = if reversed {
            parent_height - top - height
        } else {
            top
        };
        (x, y, height, width)
    } else if reversed {
        (parent_width - left - width, top, width, height)
    } else {
        (left, top, width, height)
    }
}

/// A box in `from`'s terms in `to`'s, both from the same parent's border box, `parent` physically (an absolute box
/// laid out in its containing block's frame and placed in its static parent's: Chromium `out_of_flow_layout_part.cc`
/// turns a static position to physical and back the same way).
pub(crate) fn reframe_rect(
    rect: (f64, f64, f64, f64),
    from: Frame,
    to: Frame,
    parent: (f64, f64),
) -> (f64, f64, f64, f64) {
    if from == to {
        rect
    } else {
        logical_rect(physical_rect(rect, from, parent), to, parent)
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

    fn frame(mode: WritingMode, rtl: bool) -> Frame {
        Frame { mode, rtl }
    }

    #[test]
    fn edges_turn_there_and_back() {
        for mode in [
            WritingMode::HorizontalTb,
            WritingMode::VerticalRl,
            WritingMode::VerticalLr,
            WritingMode::SidewaysRl,
            WritingMode::SidewaysLr,
        ] {
            for rtl in [false, true] {
                let frame = frame(mode, rtl);
                assert_eq!(
                    physical_edges(logical_edges(edges(), frame), frame),
                    edges()
                );
            }
        }
        // vertical-rl: blocks stack from the right, lines run down.
        let rl = logical_edges(edges(), frame(WritingMode::VerticalRl, false));
        assert_eq!((rl.top, rl.bottom, rl.left, rl.right), (3.0, 1.0, 2.0, 4.0));
        // rtl: lines start at the right.
        let rtl = logical_edges(edges(), frame(WritingMode::HorizontalTb, true));
        assert_eq!((rtl.left, rtl.right), (3.0, 1.0));
        // vertical-rl, rtl: lines start at the bottom.
        let up = logical_edges(edges(), frame(WritingMode::VerticalRl, true));
        assert_eq!((up.left, up.right), (4.0, 2.0));
    }

    #[test]
    fn rects_come_out_physical() {
        // A box 50 wide in the block axis, 100 along the line, 10 from the block start, in a box 300 x 200.
        let rect = (0.0, 10.0, 100.0, 50.0);
        let parent = (300.0, 200.0);
        assert_eq!(
            physical_rect(rect, frame(WritingMode::VerticalRl, false), parent),
            (240.0, 0.0, 50.0, 100.0)
        );
        assert_eq!(
            physical_rect(rect, frame(WritingMode::VerticalLr, false), parent),
            (10.0, 0.0, 50.0, 100.0)
        );
        assert_eq!(
            physical_rect(rect, frame(WritingMode::SidewaysLr, false), parent),
            (10.0, 100.0, 50.0, 100.0)
        );
        // rtl: 20 from the inline start is 20 from the right.
        assert_eq!(
            physical_rect(
                (20.0, 0.0, 100.0, 50.0),
                frame(WritingMode::HorizontalTb, true),
                parent
            ),
            (180.0, 0.0, 100.0, 50.0)
        );
        assert_eq!(
            physical_rect(rect, frame(WritingMode::VerticalLr, true), parent),
            (10.0, 100.0, 50.0, 100.0)
        );
        // And back.
        for mode in [
            WritingMode::HorizontalTb,
            WritingMode::VerticalRl,
            WritingMode::VerticalLr,
            WritingMode::SidewaysRl,
            WritingMode::SidewaysLr,
        ] {
            for rtl in [false, true] {
                let frame = frame(mode, rtl);
                assert_eq!(
                    logical_rect(physical_rect(rect, frame, parent), frame, parent),
                    rect
                );
            }
        }
    }

    #[test]
    fn rects_turn_there_and_back() {
        let rect = (20.0, 10.0, 100.0, 50.0);
        let parent = (300.0, 200.0);
        let modes = [
            WritingMode::HorizontalTb,
            WritingMode::VerticalRl,
            WritingMode::VerticalLr,
            WritingMode::SidewaysRl,
            WritingMode::SidewaysLr,
        ];
        for mode in modes {
            for rtl in [false, true] {
                let frame = frame(mode, rtl);
                assert_eq!(
                    logical_rect(physical_rect(rect, frame, parent), frame, parent),
                    rect
                );
                assert_eq!(
                    reframe_rect(reframe_rect(rect, Frame::HORIZONTAL, frame, parent), frame, Frame::HORIZONTAL, parent),
                    rect
                );
            }
        }
        // 20 from the left of a parent 300 wide, 100 wide: 180 from the right, where right-to-left lines start.
        assert_eq!(
            reframe_rect(rect, Frame::HORIZONTAL, frame(WritingMode::HorizontalTb, true), parent),
            (180.0, 10.0, 100.0, 50.0)
        );
        // In vertical-rl its inline offset is its top, its block offset its distance from the right.
        assert_eq!(
            reframe_rect(rect, Frame::HORIZONTAL, frame(WritingMode::VerticalRl, false), parent),
            (10.0, 180.0, 50.0, 100.0)
        );
    }
}
