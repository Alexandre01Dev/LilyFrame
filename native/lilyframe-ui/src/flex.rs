//! Flexbox layout in Rust: a port of `LilyFrame.Layout` (L5), the C# engine checked against Chromium.
//!
//! Same algorithm and the same answers: CSS Flexbox §9 (lines, flexible lengths §9.7, auto margins, wrap,
//! `align-content`, percentages, intrinsic sizes, aspect ratio, baseline alignment), block flow with vertical
//! margin collapsing (CSS 2.1 §8.3.1), relative and absolute positioning. It is checked against the very fixtures L5 is checked against
//! (`tests/LilyFrame.Layout.Tests/Fixtures/flex.json`, verified in Chromium) and against L5's behaviour tests.
//!
//! [`compute_layout`] lays out a whole tree in one call. The retained document (`retained.rs`) runs the same pass
//! through a [`pass::Workspace`] it keeps, which reuses results across commits and allocates nothing in steady state.
#![forbid(unsafe_code)]

pub(crate) mod pass;
mod style;
pub(crate) use style::{in_units, of_units};

pub use style::{
    Align, AlignContent, Bound, BoxSizing, Clear, Display, EdgeLengths, Edges, FlexDirection, FlexWrap,
    Float, JustifyContent, Length, Overflow, Position, Style, TableStyle, VerticalAlign,
};
pub use style::{
    Direction, GridLine, GridStyle, Justify, JustifyAlign, WritingMode, contain, margin_trim, text_box,
};
pub use style::{MATH_PARAMS, MathKind, MathStyle, math_flags};
pub use style::{BaselineEdge, BaselineSource, InitialLetter, InlineBaseline, SizeBasis, SizeBound};
pub use pass::told::{Told, ToldItem};
pub use style::{ClipMarginEdge, ColumnWrap, Multicol, OverflowClipMargin, ScrollbarGutter, column_rule, multicol_flags};
pub(crate) use style::LAYOUT_UNIT_MAX;
pub use pass::anchor::{
    AnchorFormula, AnchorRecordError, AnchorRule, AnchorTerm, AnchorTry, AnchorZone, Anchoring, FLIP_BLOCK, FLIP_INLINE, MAX_ANCHOR_FALLBACKS, MAX_ANCHOR_NAMES,
    MAX_ANCHOR_RULES,
};

/// Deepest tree accepted: the root is level 0 and level 128 is the last, as in L5.
pub const MAX_FLEX_DEPTH: usize = 128;

/// A node of a [`FlexTree`]: its index in insertion order. The root is node 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(pub u32);

impl NodeId {
    pub const ROOT: NodeId = NodeId(0);

    fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexError {
    /// A parent that does not exist, or a node added under a measured leaf.
    InvalidTree,
    /// A measured node has children: content measurement is for leaves only.
    MeasuredNodeHasChildren,
    /// A style value that is negative where it may not be, not finite, or `align-items: auto`.
    InvalidStyle(NodeId),
    /// The tree is deeper than [`MAX_FLEX_DEPTH`].
    DepthLimit,
    /// An available width or height that is negative or not finite.
    InvalidConstraint,
    /// The tree has measured leaves and no measurer was given.
    MissingMeasurer,
    /// The measurer returned a size that is negative or not finite.
    InvalidMeasurement(NodeId),
    /// The arithmetic left the finite range.
    NotFinite,
    /// Flexible-length resolution did not freeze every item (it always should: each round freezes one).
    NotConverged,
    /// Memory for the layout could not be reserved.
    AllocationFailed,
}

/// How a leaf's content is asked to size itself along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasureMode {
    /// Max-content.
    Undefined,
    Exactly,
    AtMost,
    /// The smallest unbreakable contribution.
    MinContent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureAxis {
    pub mode: MeasureMode,
    pub size: f64,
}

impl MeasureAxis {
    pub const fn new(mode: MeasureMode, size: f64) -> MeasureAxis {
        MeasureAxis { mode, size }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureRequest {
    pub width: MeasureAxis,
    pub height: MeasureAxis,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// Measures a leaf's content box, without margins, border or padding. It must be deterministic and return finite,
/// nonnegative sizes; the engine enforces `Exactly`/`AtMost` and measures again after flexing.
pub trait ContentMeasurer {
    fn measure(&mut self, node: NodeId, request: MeasureRequest) -> Size;

    /// The leaf's first baseline, from the top of its content box, when its content has one (text: its first line's);
    /// `None` synthesizes one from the border box where baseline alignment needs it.
    fn baseline(&mut self, _node: NodeId) -> Option<f64> {
        None
    }

    /// The leaf's last baseline, from the top of its content box, when its content is `height` high (text: its last
    /// line's); `None` takes its first. Asked only of a leaf with a first baseline.
    fn last_baseline(&mut self, _node: NodeId, _height: f64) -> Option<f64> {
        None
    }

    /// How wide the leaf's content is when it is laid out `width` wide, when that is wider (text: a word longer than
    /// the line): it counts in a scroll container's scrollable overflow, as Chromium counts line boxes. `None` when it
    /// fits, or when the measurer does not know.
    fn overflow_width(&mut self, _node: NodeId, _width: f64) -> Option<f64> {
        None
    }

    /// An inline-level leaf's content in a line: a text run or a forced break (`None` for content the measurer
    /// sizes, which is one atomic box).
    fn inline_content(&self, _node: NodeId) -> Option<InlineContent<'_>> {
        None
    }

    /// A block container's strut (its own font's line box, on every line it lays out) and the alignment of its
    /// lines; `None` without a font of its own.
    fn strut(&self, _node: NodeId) -> Option<Strut> {
        None
    }

    /// The tab stops of the lines a block container lays out; `None` without a font of its own.
    fn stops(&self, _node: NodeId) -> Option<crate::text::Stops> {
        None
    }

    /// `strut`, its text `fit` times as large (`text-fit`).
    fn fitted_strut(&self, _node: NodeId, _fit: f64) -> Option<Strut> {
        None
    }

    /// Whether a box's own style keeps its lines whole (`inline::Source::unwrapped`).
    fn unwrapped(&self, _node: NodeId) -> bool {
        false
    }

    /// How wide the ellipsis of a block container's last clamped line is, in its own font.
    fn ellipsis(&self, _node: NodeId) -> f64 {
        0.0
    }
}

/// What an inline-level leaf holds, for line layout.
#[derive(Clone, Copy, Debug)]
pub enum InlineContent<'a> {
    Text {
        font: &'a crate::text::Font,
        text: &'a str,
        style: &'a crate::text::TextStyle,
    },
    Break,
}

/// A block container's line boxes' strut and alignment; an inline box's own font in its lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strut {
    pub metrics: Option<crate::text::LineMetrics>,
    pub align: crate::text::TextAlign,
    /// `text-align-last`: the last line's alignment, and an empty line's.
    pub align_last: crate::text::TextAlignLast,
    /// `text-justify`, and a ruby column's `ruby-align`: where a justified line takes its room.
    pub justify: crate::text::TextJustify,
    /// `text-wrap-style`: how its lines are chosen.
    pub wrap_style: crate::text::WrapStyle,
    /// The font's content area (ascent above the baseline, descent below; zero without a font): an inline box's
    /// background and borders go around it.
    pub area: (f64, f64),
    /// The font's size (zero without a font): sub- and superscripts refer to it.
    pub size: f64,
    /// Its x-height (`text::x_height`): `middle` refers to it.
    pub x_height: f64,
    /// Its capitals' height (`text::cap_height`): `text-box-edge: cap` refers to it.
    pub cap_height: f64,
    /// How much of its em is over the baseline (0: not known), and the height of its emphasis marks over and under it
    /// (`text::FontTraits`).
    pub em_ascent: f64,
    pub marks: (f64, f64),
    /// The container's `text-indent` (its first line's).
    pub indent: crate::text::TextIndent,
    /// An inline box's `unicode-bidi` (document ABI 41).
    pub bidi: crate::text::UnicodeBidi,
    /// Its lines take nothing of it where they hold none of its text (`TextStyle::hollow`).
    pub hollow: bool,
    /// `text-fit`: how its lines are scaled.
    pub fit: crate::text::TextFit,
    /// `text-orientation: sideways`: a vertical container's baseline is the alphabetic one, not the central one.
    pub sideways: bool,
}

#[derive(Clone, Debug)]
struct TreeNode {
    style: Style,
    children: Vec<usize>,
    next_sibling: Option<u32>,
    parent: Option<u32>,
    measured: bool,
    /// Replaced content (`FlexTree::set_replaced`).
    replaced: bool,
    /// The containing block of its absolute and fixed descendants (`FlexTree::set_contains_positioned`).
    contains_positioned: bool,
    /// Its grid strings (`pass::LayoutSource::grid_text`).
    grid: Option<String>,
    /// Its columns, or its place among its parent's (`FlexTree::set_multicol`, document ABI 44).
    multicol: Option<Multicol>,
    /// Kept whole in columns (`FlexTree::set_unbreakable`).
    unbreakable: bool,
    /// Its anchor record (`FlexTree::set_anchoring`).
    anchoring: Option<Anchoring>,
    /// Where its transformation draws it, at the size it is laid out at (`FlexTree::set_drawing`).
    drawing: Option<Box<pass::anchor::Drawing>>,
    /// How far it has scrolled what is in it (`FlexTree::set_scrolled`).
    scrolled: (f64, f64),
}

/// The input tree: styles, children in document order, and which leaves have measured content.
#[derive(Clone, Debug)]
pub struct FlexTree {
    nodes: Vec<TreeNode>,
    /// Its measured texts may have emphasis marks (`LayoutSource::annotated`).
    #[cfg(test)]
    pub(crate) marked: bool,
    /// Some node has an anchor record.
    anchors: bool,
}

impl FlexTree {
    pub fn new(root: Style) -> FlexTree {
        FlexTree {
            #[cfg(test)]
            marked: false,
            nodes: vec![TreeNode {
                style: root,
                children: Vec::new(),
                next_sibling: None,
                parent: None,
                measured: false,
                replaced: false,
                contains_positioned: false,
                grid: None,
                multicol: None,
                unbreakable: false,
                anchoring: None,
                drawing: None,
                scrolled: (0.0, 0.0),
            }],
            anchors: false,
        }
    }

    /// Give a node its grid strings (`crate::grid`'s syntax, by part, NUL between them).
    pub fn set_grid_text(&mut self, node: NodeId, text: &str) -> Result<(), FlexError> {
        let node = self
            .nodes
            .get_mut(node.index())
            .ok_or(FlexError::InvalidTree)?;
        node.grid = Some(text.to_owned());
        Ok(())
    }

    /// Mark a node as replaced content (an image, a canvas): a percentage width or maximum width of it resolves
    /// against zero in its container's min-content width (CSS Sizing 3 §5.2.2).
    pub fn set_replaced(&mut self, node: NodeId) -> Result<(), FlexError> {
        let node = self
            .nodes
            .get_mut(node.index())
            .ok_or(FlexError::InvalidTree)?;
        node.replaced = true;
        Ok(())
    }

    /// Keep a node whole in columns ([`pass::LayoutSource::unbreakable`]: it is drawn once, on a plane seen in depth).
    pub fn set_unbreakable(&mut self, node: NodeId) -> Result<(), FlexError> {
        let node = self
            .nodes
            .get_mut(node.index())
            .ok_or(FlexError::InvalidTree)?;
        node.unbreakable = true;
        Ok(())
    }

    /// Give a node its columns (a multi-column container) or its place among its parent's (document ABI 44); a
    /// record [`Multicol::is_valid`] refuses is `InvalidStyle`.
    pub fn set_multicol(&mut self, node: NodeId, multicol: Multicol) -> Result<(), FlexError> {
        if !multicol.is_valid() {
            return Err(FlexError::InvalidStyle(node));
        }
        let node = self
            .nodes
            .get_mut(node.index())
            .ok_or(FlexError::InvalidTree)?;
        node.multicol = Some(multicol);
        Ok(())
    }

    /// Give a node its anchor record (CSS Anchor Positioning 1, `pass/anchor.rs`).
    pub fn set_anchoring(&mut self, node: NodeId, anchoring: Anchoring) -> Result<(), FlexError> {
        let node = self
            .nodes
            .get_mut(node.index())
            .ok_or(FlexError::InvalidTree)?;
        node.anchoring = Some(anchoring);
        self.anchors = true;
        Ok(())
    }

    /// Give a node the drawing of its transformation at the size it is laid out at, for the anchors in it.
    pub(crate) fn set_drawing(&mut self, node: NodeId, drawing: pass::anchor::Drawing) -> Result<(), FlexError> {
        self.nodes.get_mut(node.index()).ok_or(FlexError::InvalidTree)?.drawing = Some(Box::new(drawing));
        Ok(())
    }

    /// Scroll what is in a node, for the anchors in it.
    pub(crate) fn set_scrolled(&mut self, node: NodeId, by: (f64, f64)) -> Result<(), FlexError> {
        self.nodes.get_mut(node.index()).ok_or(FlexError::InvalidTree)?.scrolled = by;
        Ok(())
    }

    /// Make a node the containing block of its absolute and fixed descendants without its being positioned, as a box
    /// with a transformation is (CSS Transforms 1 §2).
    pub fn set_contains_positioned(&mut self, node: NodeId) -> Result<(), FlexError> {
        let node = self
            .nodes
            .get_mut(node.index())
            .ok_or(FlexError::InvalidTree)?;
        node.contains_positioned = true;
        Ok(())
    }

    /// A tree whose root is a measured leaf (a lone text, as L5 allows); it can have no children.
    pub fn new_measured(root: Style) -> FlexTree {
        let mut tree = FlexTree::new(root);
        tree.nodes[0].measured = true;
        tree
    }

    /// Replace a node's style.
    pub fn set_style(&mut self, node: NodeId, style: Style) -> Result<(), FlexError> {
        let node = self
            .nodes
            .get_mut(node.index())
            .ok_or(FlexError::InvalidTree)?;
        node.style = style;
        Ok(())
    }

    /// The parent of every node; the root's is `None`.
    #[cfg(test)]
    pub(crate) fn parents(&self) -> Vec<Option<u32>> {
        let mut parents = vec![None; self.nodes.len()];
        for (index, node) in self.nodes.iter().enumerate() {
            for &child in &node.children {
                parents[child] = Some(index as u32);
            }
        }
        parents
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// Appends a child after `parent`'s existing children.
    pub fn add(&mut self, parent: NodeId, style: Style) -> Result<NodeId, FlexError> {
        self.insert(parent, style, false)
    }

    /// Appends a leaf whose content the [`ContentMeasurer`] sizes (text, an image).
    pub fn add_measured(&mut self, parent: NodeId, style: Style) -> Result<NodeId, FlexError> {
        self.insert(parent, style, true)
    }

    pub fn style(&self, node: NodeId) -> Option<&Style> {
        self.nodes.get(node.index()).map(|node| &node.style)
    }

    pub fn children(&self, node: NodeId) -> impl ExactSizeIterator<Item = NodeId> + '_ {
        self.nodes[node.index()]
            .children
            .iter()
            .map(|&child| NodeId(child as u32))
    }

    fn insert(
        &mut self,
        parent: NodeId,
        style: Style,
        measured: bool,
    ) -> Result<NodeId, FlexError> {
        let parent_index = parent.index();
        if parent_index >= self.nodes.len() || self.nodes[parent_index].measured {
            return Err(FlexError::InvalidTree);
        }
        let index = self.nodes.len();
        let id = u32::try_from(index).map_err(|_| FlexError::InvalidTree)?;
        self.nodes.push(TreeNode {
            style,
            children: Vec::new(),
            next_sibling: None,
            parent: Some(parent_index as u32),
            measured,
            replaced: false,
            contains_positioned: false,
            grid: None,
            multicol: None,
            unbreakable: false,
            anchoring: None,
            drawing: None,
            scrolled: (0.0, 0.0),
        });
        if let Some(&last) = self.nodes[parent_index].children.last() {
            self.nodes[last].next_sibling = Some(id);
        }
        self.nodes[parent_index].children.push(index);
        Ok(NodeId(id))
    }
}

impl FlexTree {
    /// A `display: contents` node: the pass sees its children in its place.
    fn contents(&self, node: u32) -> bool {
        self.nodes[node as usize].style.display == Display::Contents
    }

    /// `node`, or when it has no box the first node inside it or after it that has one.
    fn boxed(&self, mut node: Option<u32>) -> Option<u32> {
        while let Some(current) = node {
            if !self.contents(current) {
                return Some(current);
            }
            node = self.nodes[current as usize]
                .children
                .first()
                .map(|&child| child as u32)
                .or_else(|| self.after(current));
        }
        None
    }

    /// The node after `node` among its box's children (past the contents nodes it ends).
    fn after(&self, node: u32) -> Option<u32> {
        let mut current = node;
        loop {
            let entry = &self.nodes[current as usize];
            if let Some(next) = entry.next_sibling {
                return Some(next);
            }
            let parent = entry.parent?;
            if !self.contents(parent) || self.nodes[parent as usize].parent.is_none() {
                return None;
            }
            current = parent;
        }
    }
}

impl pass::LayoutSource for FlexTree {
    fn capacity(&self) -> usize {
        self.nodes.len()
    }

    fn style(&self, node: u32) -> &Style {
        &self.nodes[node as usize].style
    }

    // As boxes see the tree: a `display: contents` node's children in its place.
    fn first_child(&self, node: u32) -> Option<u32> {
        self.boxed(
            self.nodes[node as usize]
                .children
                .first()
                .map(|&child| child as u32),
        )
    }

    fn next_sibling(&self, node: u32) -> Option<u32> {
        self.boxed(self.after(node))
    }

    fn parent(&self, node: u32) -> Option<u32> {
        let mut parent = self.nodes[node as usize].parent?;
        while self.contents(parent) {
            match self.nodes[parent as usize].parent {
                Some(above) => parent = above,
                None => break,
            }
        }
        Some(parent)
    }

    fn is_measured(&self, node: u32) -> bool {
        self.nodes[node as usize].measured
    }

    fn is_replaced(&self, node: u32) -> bool {
        self.nodes[node as usize].replaced
    }

    fn unbreakable(&self, node: u32) -> bool {
        self.nodes[node as usize].unbreakable
    }

    fn contains_positioned(&self, node: u32) -> bool {
        self.nodes[node as usize].contains_positioned
    }

    fn grid_text(&self, node: u32) -> Option<&str> {
        self.nodes[node as usize].grid.as_deref()
    }

    fn multicol(&self, node: u32) -> Option<&Multicol> {
        self.nodes[node as usize].multicol.as_ref()
    }

    fn has_anchors(&self) -> bool {
        self.anchors
    }

    fn anchoring(&self, node: u32) -> Option<&Anchoring> {
        self.nodes[node as usize].anchoring.as_ref()
    }

    fn drawing(&self, node: u32, _width: f64, _height: f64) -> Option<pass::anchor::Drawing> {
        self.nodes[node as usize].drawing.as_deref().copied()
    }

    fn scrolled(&self, node: u32) -> (f64, f64) {
        self.nodes[node as usize].scrolled
    }

    fn writing_modes(&self) -> bool {
        self.nodes
            .iter()
            .any(|node| pass::frame::Frame::of(&node.style) != pass::frame::Frame::HORIZONTAL)
    }

    fn annotated(&self) -> bool {
        #[cfg(test)]
        if self.marked {
            return true;
        }
        self.nodes.iter().any(|node| node.style.contain & contain::RUBY_COLUMN != 0)
    }
}

/// Containing-block dimensions in points for the root. `None` is indefinite, never infinity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Constraints {
    pub width: Option<f64>,
    pub height: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// One node's used geometry. `bounds` is its border box relative to its parent's border-box origin (the root's is
/// relative to the available space). `margins` are the used margins, distributed auto margins included. Nodes with
/// `display: none`, and their descendants, get an empty box at the origin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeLayout {
    pub bounds: Rect,
    pub padding: Edges,
    pub border: Edges,
    pub margins: Edges,
}

impl NodeLayout {
    /// The content box, local to this box.
    pub fn content_bounds(&self) -> Rect {
        Rect {
            x: self.border.left + self.padding.left,
            y: self.border.top + self.padding.top,
            width: (self.bounds.width - self.border.horizontal() - self.padding.horizontal())
                .max(0.0),
            height: (self.bounds.height - self.border.vertical() - self.padding.vertical())
                .max(0.0),
        }
    }
}

/// The result of [`compute_layout`]: one [`NodeLayout`] per node of the tree, indexed by [`NodeId`].
#[derive(Clone, Debug, PartialEq)]
pub struct FlexLayout {
    nodes: Vec<NodeLayout>,
}

impl FlexLayout {
    pub fn node(&self, node: NodeId) -> &NodeLayout {
        &self.nodes[node.index()]
    }

    pub fn nodes(&self) -> &[NodeLayout] {
        &self.nodes
    }
}

/// Lays out `tree` in horizontal LTR coordinates (x right, y down). An auto-width root fills a definite available
/// width; an auto-height root fits its content. The available height is a percentage reference, not an exact
/// root height. Deterministic: no clock, cache or state outlives the call.
pub fn compute_layout(
    tree: &FlexTree,
    available: Constraints,
    measurer: Option<&mut dyn ContentMeasurer>,
) -> Result<FlexLayout, FlexError> {
    compute_layout_in(&mut pass::Workspace::default(), tree, available, measurer)
}

/// [`compute_layout`] in a caller-kept workspace, whose cached results are reused: the caller must have invalidated
/// every node whose subtree changed since the workspace last laid this tree out.
pub(crate) fn compute_layout_in(
    workspace: &mut pass::Workspace,
    tree: &FlexTree,
    available: Constraints,
    measurer: Option<&mut dyn ContentMeasurer>,
) -> Result<FlexLayout, FlexError> {
    validate_constraint(available.width)?;
    validate_constraint(available.height)?;
    validate(tree, measurer.is_some())?;
    let root = workspace
        .layout(tree, 0, available, measurer)
        .map_err(|failure| failure.error)?;
    let mut nodes = Vec::new();
    nodes
        .try_reserve_exact(tree.len())
        .map_err(|_| FlexError::AllocationFailed)?;
    nodes.resize(tree.len(), NodeLayout::default());
    flatten(
        workspace,
        tree,
        root,
        &mut nodes,
        pass::frame::Frame::HORIZONTAL,
        (0.0, 0.0),
    );
    Ok(FlexLayout { nodes })
}

/// A record and its children, physical: `frame` is the writing mode its parent laid it out in, `parent` the
/// parent's border box (width, height).
fn flatten(
    workspace: &pass::Workspace,
    tree: &FlexTree,
    record: u32,
    nodes: &mut [NodeLayout],
    frame: pass::frame::Frame,
    parent: (f64, f64),
) {
    let laid_out = *workspace.record(record);
    let node = workspace.source_of(laid_out.node) as usize;
    let style = &tree.nodes[node].style;
    let (x, y, width, height) = pass::frame::physical_rect(
        (laid_out.x, laid_out.y, laid_out.width, laid_out.height),
        frame,
        parent,
    );
    nodes[node] = NodeLayout {
        bounds: Rect {
            x,
            y,
            width,
            height,
        },
        padding: pass::frame::physical_edges(laid_out.padding, frame),
        border: if style.display == Display::None {
            Edges::default()
        } else {
            style.border
        },
        margins: pass::frame::physical_edges(laid_out.margins, frame),
    };
    // What an inline box holds is on its container's lines, in its container's frame.
    let inner = if pass::on_lines(style) { frame } else { pass::frame::Frame::of(style) };
    for &child in workspace.children_of(&laid_out) {
        flatten(
            workspace,
            tree,
            child,
            nodes,
            inner,
            (width, height),
        );
    }
}

fn validate_constraint(value: Option<f64>) -> Result<(), FlexError> {
    match value {
        Some(value) if !value.is_finite() || value < 0.0 => Err(FlexError::InvalidConstraint),
        _ => Ok(()),
    }
}

/// L5's `LayoutValidation`, plus what C# rejects when the value is built: every length must be finite.
fn validate(tree: &FlexTree, has_measurer: bool) -> Result<(), FlexError> {
    // Iterative walk: depth is checked before any recursion happens in the engine.
    let mut stack = vec![(0usize, 0usize)];
    while let Some((index, depth)) = stack.pop() {
        if depth > MAX_FLEX_DEPTH {
            return Err(FlexError::DepthLimit);
        }
        let node = &tree.nodes[index];
        let id = NodeId(index as u32);
        if node.measured && !node.children.is_empty() {
            return Err(FlexError::MeasuredNodeHasChildren);
        }
        if node.measured && !has_measurer {
            return Err(FlexError::MissingMeasurer);
        }
        if !valid_style(&node.style) {
            return Err(FlexError::InvalidStyle(id));
        }
        stack.extend(node.children.iter().map(|&child| (child, depth + 1)));
    }
    Ok(())
}

/// What [`compute_layout`] accepts in one style; see `FlexError::InvalidStyle`.
pub(crate) fn valid_style(style: &Style) -> bool {
    let nonnegative = |value: f64| value.is_finite() && value >= 0.0;
    let border = style.border;
    let nonnegative_lengths = [
        style.width,
        style.height,
        style.min_width,
        style.min_height,
        style.max_width,
        style.max_height,
        style.basis,
        style.row_gap,
        style.column_gap,
    ]
    .into_iter()
    .chain(style.padding.lengths());
    let finite_lengths = style
        .margin
        .lengths()
        .into_iter()
        .chain(style.inset.lengths());
    nonnegative(style.grow)
        && nonnegative(style.shrink)
        && nonnegative(style.scrollbar_width)
        && [border.left, border.top, border.right, border.bottom]
            .into_iter()
            .all(nonnegative)
        && style
            .aspect_ratio
            .is_none_or(|ratio| ratio.is_finite() && ratio > 0.0)
        && nonnegative_lengths
            .into_iter()
            .all(|length| nonnegative(length.value()))
        && finite_lengths
            .into_iter()
            .all(|length| length.value().is_finite())
        && style.align_items != Align::Auto
        && style.vertical_align.value().is_finite()
        && nonnegative(style.table.spacing_x)
        && nonnegative(style.table.spacing_y)
}

#[cfg(test)]
pub(crate) mod tests;
