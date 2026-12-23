//! Study: the staged document laid out by Taffy (https://github.com/DioxusLabs/taffy, MIT) instead of the core's
//! own flexbox pass, behind the `taffy` cargo feature, to measure both against the browser on the same bench.
//!
//! Taffy's low-level API runs on the document's own arena (no copy of the tree into a Taffy tree): every live slot is
//! a Taffy node, its children are its staged children, measured leaves are measured as the core measures them.
//! Taffy's results are written into the staged nodes as the core's pass writes its own.
//!
//! For a fair timing, the view outlives the batch as the core's workspace does: converted styles, children lists and
//! Taffy's per-node caches are kept, and a batch converts again and clears the caches of the slots it invalidated
//! (the changed nodes and their ancestors, the very set the core's workspace forgets); a rolled-back batch makes the
//! next layout convert everything. The write-back still visits every node (Taffy does not say which boxes moved).

use taffy::prelude::*;
use taffy::{
    AvailableSpace, BlockContext, Cache, CacheTree, LayoutBlockContainer, LayoutContainingBlock,
    LayoutFlexboxContainer, LayoutInput, LayoutOutput, LayoutPartialTree, RunMode,
    TraversePartialTree, TraverseTree, compute_block_layout, compute_cached_layout,
    compute_flexbox_layout, compute_hidden_layout, compute_leaf_layout, compute_oof_layout,
    compute_root_layout,
};

use super::{Failure, LayoutIdentity, Measuring, Rect, RetainedError, UiDocument};
use crate::flex::{self, ContentMeasurer, MeasureAxis, MeasureMode, MeasureRequest};
use crate::layout::{MAX_COORDINATE, MAX_DEPTH};

/// The scrollbar width Taffy reserves for `overflow: scroll` (Taffy's fixtures and their base stylesheet use 15 px).
const SCROLLBAR: f32 = 15.0;

/// The staged arena as Taffy sees it.
struct View<'a, 'm, 'h> {
    styles: Vec<taffy::Style>,
    children: Vec<Vec<NodeId>>,
    measured: Vec<bool>,
    layouts: Vec<taffy::Layout>,
    caches: Vec<Cache>,
    /// The containing block of an absolutely positioned node Taffy hoisted (its box is relative to it).
    containing_block: Vec<Option<usize>>,
    hoisted: Vec<Vec<NodeId>>,
    measuring: &'m mut Measuring<'a, 'h>,
    measure_failed: bool,
}

impl TraversePartialTree for View<'_, '_, '_> {
    type ChildIter<'b>
        = core::iter::Copied<core::slice::Iter<'b, NodeId>>
    where
        Self: 'b;

    fn child_ids(&self, parent: NodeId) -> Self::ChildIter<'_> {
        self.children[usize::from(parent)].iter().copied()
    }

    fn child_count(&self, parent: NodeId) -> usize {
        self.children[usize::from(parent)].len()
    }

    fn get_child_id(&self, parent: NodeId, index: usize) -> NodeId {
        self.children[usize::from(parent)][index]
    }
}

impl TraverseTree for View<'_, '_, '_> {}

impl View<'_, '_, '_> {
    fn child_layout(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            return compute_hidden_layout(self, node);
        }
        compute_cached_layout(self, node, inputs, |tree, node, inputs| {
            let index = usize::from(node);
            let display = tree.styles[index].display;
            let has_children = !tree.children[index].is_empty();
            let mut output = match (display, has_children) {
                (Display::None, _) => compute_hidden_layout(tree, node),
                (Display::Block, true) => compute_block_layout(tree, node, inputs, block_ctx),
                (Display::Flex, true) => compute_flexbox_layout(tree, node, inputs),
                (_, _) if tree.measured[index] => {
                    let style = tree.styles[index].clone();
                    let measuring = &mut *tree.measuring;
                    let mut failed = false;
                    let output = compute_leaf_layout(
                        inputs,
                        &style,
                        |_, _| 0.0,
                        |known, available| {
                            let axis = |known: Option<f32>, available: AvailableSpace| match (
                                known, available,
                            ) {
                                (Some(size), _) => {
                                    MeasureAxis::new(MeasureMode::Exactly, f64::from(size))
                                }
                                (None, AvailableSpace::Definite(size)) => {
                                    MeasureAxis::new(MeasureMode::AtMost, f64::from(size))
                                }
                                (None, AvailableSpace::MinContent) => {
                                    MeasureAxis::new(MeasureMode::MinContent, 0.0)
                                }
                                (None, AvailableSpace::MaxContent) => {
                                    MeasureAxis::new(MeasureMode::Undefined, 0.0)
                                }
                            };
                            let request = MeasureRequest {
                                width: axis(known.width, available.width),
                                height: axis(known.height, available.height),
                            };
                            let size = measuring.measure(flex::NodeId(index as u32), request);
                            if !(size.width.is_finite() && size.height.is_finite()) {
                                failed = true;
                                return Size::ZERO;
                            }
                            Size {
                                width: known.width.unwrap_or(size.width as f32),
                                height: known.height.unwrap_or(size.height as f32),
                            }
                        },
                    );
                    tree.measure_failed |= failed;
                    output
                }
                (_, _) => compute_leaf_layout(
                    inputs,
                    &tree.styles[index].clone(),
                    |_, _| 0.0,
                    |_, _| Size::ZERO,
                ),
            };
            if inputs.run_mode == RunMode::PerformLayout {
                compute_oof_layout(tree, node, &mut output);
            }
            output
        })
    }
}

impl LayoutPartialTree for View<'_, '_, '_> {
    type CoreContainerStyle<'b>
        = &'b taffy::Style
    where
        Self: 'b;

    type CustomIdent = String;

    fn get_core_container_style(&self, node: NodeId) -> Self::CoreContainerStyle<'_> {
        &self.styles[usize::from(node)]
    }

    fn set_unrounded_layout(&mut self, node: NodeId, layout: &taffy::Layout) {
        self.layouts[usize::from(node)] = *layout;
    }

    fn compute_child_layout(&mut self, node: NodeId, inputs: LayoutInput) -> LayoutOutput {
        self.child_layout(node, inputs, None)
    }
}

impl LayoutContainingBlock for View<'_, '_, '_> {
    type OofItemStyle<'b>
        = &'b taffy::Style
    where
        Self: 'b;

    fn get_oof_item_style(&self, node: NodeId) -> Self::OofItemStyle<'_> {
        &self.styles[usize::from(node)]
    }

    fn clear_hoisted_children(&mut self, node: NodeId) {
        let index = usize::from(node);
        for child in std::mem::take(&mut self.hoisted[index]) {
            if self.containing_block[usize::from(child)] == Some(index) {
                self.containing_block[usize::from(child)] = None;
            }
        }
    }

    fn add_hoisted_children(&mut self, node: NodeId, hoisted: &[NodeId]) {
        let index = usize::from(node);
        for &child in hoisted {
            self.containing_block[usize::from(child)] = Some(index);
        }
        self.hoisted[index].extend_from_slice(hoisted);
    }
}

impl CacheTree for View<'_, '_, '_> {
    fn cache_get(&self, node: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        self.caches[usize::from(node)].get(input)
    }

    fn cache_store(&mut self, node: NodeId, input: &LayoutInput, output: LayoutOutput) {
        self.caches[usize::from(node)].store(input, output);
    }

    fn cache_clear(&mut self, node: NodeId) {
        self.caches[usize::from(node)].clear();
    }
}

impl LayoutFlexboxContainer for View<'_, '_, '_> {
    type FlexboxContainerStyle<'b>
        = &'b taffy::Style
    where
        Self: 'b;

    type FlexboxItemStyle<'b>
        = &'b taffy::Style
    where
        Self: 'b;

    fn get_flexbox_container_style(&self, node: NodeId) -> Self::FlexboxContainerStyle<'_> {
        &self.styles[usize::from(node)]
    }

    fn get_flexbox_child_style(&self, child: NodeId) -> Self::FlexboxItemStyle<'_> {
        &self.styles[usize::from(child)]
    }
}

impl LayoutBlockContainer for View<'_, '_, '_> {
    type BlockContainerStyle<'b>
        = &'b taffy::Style
    where
        Self: 'b;

    type BlockItemStyle<'b>
        = &'b taffy::Style
    where
        Self: 'b;

    fn get_block_container_style(&self, node: NodeId) -> Self::BlockContainerStyle<'_> {
        &self.styles[usize::from(node)]
    }

    fn get_block_child_style(&self, child: NodeId) -> Self::BlockItemStyle<'_> {
        &self.styles[usize::from(child)]
    }

    fn compute_block_child_layout(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.child_layout(node, inputs, block_ctx)
    }
}

/// The core's style as Taffy's. Percentages are fractions in Taffy; static, relative and absolute boxes mean the same
/// in both (an absolute box's containing block is its nearest positioned ancestor).
fn convert(style: &flex::Style) -> taffy::Style {
    fn dimension(length: flex::Length) -> Dimension {
        match length {
            flex::Length::Points(value) => Dimension::length(value as f32),
            flex::Length::Percent(value) => Dimension::percent(value as f32 / 100.0),
            _ => Dimension::auto(),
        }
    }
    fn auto(length: flex::Length) -> LengthPercentageAuto {
        match length {
            flex::Length::Points(value) => LengthPercentageAuto::length(value as f32),
            flex::Length::Percent(value) => LengthPercentageAuto::percent(value as f32 / 100.0),
            _ => LengthPercentageAuto::auto(),
        }
    }
    fn fixed(length: flex::Length) -> LengthPercentage {
        match length {
            flex::Length::Points(value) => LengthPercentage::length(value as f32),
            flex::Length::Percent(value) => LengthPercentage::percent(value as f32 / 100.0),
            _ => LengthPercentage::length(0.0),
        }
    }
    fn edges_auto(edges: &flex::EdgeLengths) -> taffy::Rect<LengthPercentageAuto> {
        taffy::Rect {
            left: auto(edges.left),
            right: auto(edges.right),
            top: auto(edges.top),
            bottom: auto(edges.bottom),
        }
    }
    fn align(value: flex::Align) -> Option<AlignItems> {
        match value {
            flex::Align::Auto => None,
            flex::Align::FlexStart => Some(AlignItems::FLEX_START),
            flex::Align::FlexEnd => Some(AlignItems::FLEX_END),
            flex::Align::Center => Some(AlignItems::CENTER),
            flex::Align::Stretch => Some(AlignItems::STRETCH),
            flex::Align::Baseline => Some(AlignItems::BASELINE),
            flex::Align::Normal => None,
            flex::Align::LastBaseline => Some(AlignItems::BASELINE),
        }
    }
    let overflow = |axis: flex::Overflow| match axis {
        flex::Overflow::Visible => taffy::Overflow::Visible,
        flex::Overflow::Clip => taffy::Overflow::Clip,
        flex::Overflow::Hidden | flex::Overflow::Auto => taffy::Overflow::Hidden,
        flex::Overflow::Scroll => taffy::Overflow::Scroll,
    };
    let mut converted = taffy::Style::DEFAULT;
    converted.display = match style.display {
        flex::Display::Flex => Display::Flex,
        flex::Display::None => Display::None,
        // Taffy 0.15 has no tables: the study lays them out as blocks.
        _ => Display::Block,
    };
    converted.box_sizing = match style.box_sizing {
        flex::BoxSizing::BorderBox => BoxSizing::BorderBox,
        flex::BoxSizing::ContentBox => BoxSizing::ContentBox,
    };
    converted.position = match style.position {
        flex::Position::Relative | flex::Position::Sticky => Position::Relative,
        flex::Position::Absolute | flex::Position::Fixed => Position::Absolute,
        flex::Position::Static => Position::Static,
    };
    converted.overflow = taffy::Point {
        x: overflow(style.overflow),
        y: overflow(style.overflow_y()),
    };
    converted.scrollbar_width = SCROLLBAR;
    converted.inset = edges_auto(&style.inset);
    converted.size = Size {
        width: dimension(style.width),
        height: dimension(style.height),
    };
    converted.min_size = Size {
        width: auto(style.min_width),
        height: auto(style.min_height),
    };
    converted.max_size = Size {
        width: auto(style.max_width),
        height: auto(style.max_height),
    };
    converted.aspect_ratio = style.aspect_ratio.map(|ratio| ratio as f32);
    converted.margin = edges_auto(&style.margin);
    converted.padding = taffy::Rect {
        left: fixed(style.padding.left),
        right: fixed(style.padding.right),
        top: fixed(style.padding.top),
        bottom: fixed(style.padding.bottom),
    };
    converted.border = taffy::Rect {
        left: LengthPercentage::length(style.border.left as f32),
        right: LengthPercentage::length(style.border.right as f32),
        top: LengthPercentage::length(style.border.top as f32),
        bottom: LengthPercentage::length(style.border.bottom as f32),
    };
    converted.gap = Size {
        width: fixed(style.column_gap),
        height: fixed(style.row_gap),
    };
    converted.flex_direction = match style.direction {
        flex::FlexDirection::Row => FlexDirection::Row,
        flex::FlexDirection::RowReverse => FlexDirection::RowReverse,
        flex::FlexDirection::Column => FlexDirection::Column,
        flex::FlexDirection::ColumnReverse => FlexDirection::ColumnReverse,
    };
    converted.flex_wrap = match style.wrap {
        flex::FlexWrap::NoWrap => FlexWrap::NoWrap,
        flex::FlexWrap::Wrap | flex::FlexWrap::Balance => FlexWrap::Wrap,
        flex::FlexWrap::WrapReverse | flex::FlexWrap::BalanceReverse => FlexWrap::WrapReverse,
    };
    converted.justify_content = match style.justify_content {
        flex::JustifyContent::FlexStart | flex::JustifyContent::Baseline => JustifyContent::FLEX_START,
        flex::JustifyContent::FlexEnd | flex::JustifyContent::LastBaseline => JustifyContent::FLEX_END,
        flex::JustifyContent::Center => JustifyContent::CENTER,
        flex::JustifyContent::SpaceBetween => JustifyContent::SPACE_BETWEEN,
        flex::JustifyContent::SpaceAround => JustifyContent::SPACE_AROUND,
        flex::JustifyContent::SpaceEvenly => JustifyContent::SPACE_EVENLY,
        flex::JustifyContent::Stretch => JustifyContent::STRETCH,
    };
    converted.align_items = align(style.align_items).unwrap_or(AlignItems::STRETCH);
    converted.align_self = align(style.align_self);
    converted.align_content = match style.align_content {
        flex::AlignContent::FlexStart | flex::AlignContent::Baseline => AlignContent::FLEX_START,
        flex::AlignContent::FlexEnd | flex::AlignContent::LastBaseline => AlignContent::FLEX_END,
        flex::AlignContent::Center => AlignContent::CENTER,
        // The core's default is CSS's `normal` (stretch in a flex container): an explicit `stretch` would make every
        // block an independent formatting context in Taffy (css-align-3 §5.1.1), so that no margin would collapse.
        flex::AlignContent::Stretch => AlignContent::NORMAL,
        flex::AlignContent::SpaceBetween => AlignContent::SPACE_BETWEEN,
        flex::AlignContent::SpaceAround => AlignContent::SPACE_AROUND,
        flex::AlignContent::SpaceEvenly => AlignContent::SPACE_EVENLY,
    };
    converted.flex_basis = dimension(style.basis);
    converted.flex_grow = style.grow as f32;
    converted.flex_shrink = style.shrink as f32;
    converted
}

/// What the Taffy view keeps between batches.
#[derive(Default)]
pub(super) struct TaffyState {
    styles: Vec<taffy::Style>,
    children: Vec<Vec<NodeId>>,
    measured: Vec<bool>,
    layouts: Vec<taffy::Layout>,
    caches: Vec<Cache>,
    containing_block: Vec<Option<usize>>,
    hoisted: Vec<Vec<NodeId>>,
    built: bool,
    /// The next layout converts every node again (after a rolled-back batch).
    pub(super) stale: bool,
}

impl UiDocument {
    /// Convert one slot again and forget what Taffy cached for it.
    fn refresh_taffy_node(&self, state: &mut TaffyState, index: usize) {
        state.caches[index].clear();
        state.children[index].clear();
        let Some(node) = self.slots[index].node.as_ref() else {
            state.styles[index] = taffy::Style::DEFAULT;
            state.measured[index] = false;
            return;
        };
        state.styles[index] = convert(&self.styles[index].layout);
        state.measured[index] = self.styles[index].is_measured();
        let mut child = node.first_child;
        while let Some(slot) = child {
            state.children[index].push(NodeId::from(slot as usize));
            child = self.slots[slot as usize]
                .node
                .as_ref()
                .and_then(|n| n.next_sibling);
        }
    }

    /// The staged tree laid out by Taffy, written into the staged nodes (absolute boxes, depths, bounds).
    pub(super) fn layout_staged_taffy(
        &mut self,
        measurer: Option<&mut dyn super::Measurer>,
    ) -> Result<(), Failure> {
        let Some(root) = self.staged_root else {
            return Ok(());
        };
        let count = self.slots.len();
        let mut state = std::mem::take(&mut self.taffy);
        let full = !state.built || state.stale || state.styles.len() > count;
        if full {
            state = TaffyState::default();
        }
        let old = state.styles.len();
        state.styles.resize(count, taffy::Style::DEFAULT);
        state.children.resize_with(count, Vec::new);
        state.measured.resize(count, false);
        state.layouts.resize(count, taffy::Layout::new());
        state.caches.resize_with(count, Cache::new);
        state.containing_block.resize(count, None);
        state.hoisted.resize_with(count, Vec::new);
        for index in old..count {
            self.refresh_taffy_node(&mut state, index);
        }
        if !full {
            for index in 0..self.invalidated.len() {
                let slot = self.invalidated[index] as usize;
                if slot < old {
                    self.refresh_taffy_node(&mut state, slot);
                }
            }
        }
        state.built = true;
        state.stale = false;
        let mut measuring = Measuring {
            slots: &self.slots,
            styles: &self.styles,
            texts: &self.texts,
            fonts: &self.fonts,
            epoch: self.epoch,
            host: measurer,
            failed: false,
            missing: false,
        };
        let mut view = View {
            styles: std::mem::take(&mut state.styles),
            children: std::mem::take(&mut state.children),
            measured: std::mem::take(&mut state.measured),
            layouts: std::mem::take(&mut state.layouts),
            caches: std::mem::take(&mut state.caches),
            containing_block: std::mem::take(&mut state.containing_block),
            hoisted: std::mem::take(&mut state.hoisted),
            measuring: &mut measuring,
            measure_failed: false,
        };
        compute_root_layout(&mut view, NodeId::from(root as usize), Size::MAX_CONTENT);
        let failed = view.measure_failed;
        state.styles = view.styles;
        state.children = view.children;
        state.measured = view.measured;
        state.layouts = view.layouts;
        state.caches = view.caches;
        state.containing_block = view.containing_block;
        state.hoisted = view.hoisted;
        let (missing, host_failed) = (measuring.missing, measuring.failed);
        if failed {
            state.stale = true;
            self.taffy = state;
            let error = if missing {
                RetainedError::MissingMeasurer
            } else if host_failed {
                RetainedError::MeasurementFailed
            } else {
                RetainedError::InvalidMeasurement
            };
            return Err(Failure::of(error));
        }
        let outcome = self.write_taffy_boxes(root, &state);
        if outcome.is_err() {
            state.stale = true;
        }
        self.taffy = state;
        outcome
    }

    /// Taffy's boxes into the staged nodes: absolute boxes top-down, bounds bottom-up.
    fn write_taffy_boxes(&mut self, root: u32, state: &TaffyState) -> Result<(), Failure> {
        let count = self.slots.len();
        let (layouts, containing_block, children) =
            (&state.layouts, &state.containing_block, &state.children);
        // Absolute boxes, top-down: a box is relative to its parent, or to the containing block Taffy hoisted it to.
        let mut absolute = vec![(0.0f64, 0.0f64); count];
        let mut order = Vec::with_capacity(count);
        let mut stack = vec![(root as usize, 0.0f64, 0.0f64, 1u32)];
        while let Some((index, parent_x, parent_y, depth)) = stack.pop() {
            if depth > MAX_DEPTH {
                return Err(Failure::of(RetainedError::DepthLimit));
            }
            let layout = layouts[index];
            let (origin_x, origin_y) = match containing_block[index] {
                Some(block) => absolute[block],
                None => (parent_x, parent_y),
            };
            let rect = Rect {
                x: origin_x + f64::from(layout.location.x),
                y: origin_y + f64::from(layout.location.y),
                width: f64::from(layout.size.width),
                height: f64::from(layout.size.height),
            };
            let within = |value: f64| value.is_finite() && value.abs() <= MAX_COORDINATE;
            if !(within(rect.x)
                && within(rect.y)
                && within(rect.x + rect.width)
                && within(rect.y + rect.height))
            {
                return Err(Failure::of(RetainedError::GeometryLimit));
            }
            absolute[index] = (rect.x, rect.y);
            let node = self.node_mut(index as u32).map_err(Failure::of)?;
            node.rect = Some(rect);
            node.depth = depth;
            node.layout = Some(LayoutIdentity {
                era: u64::MAX,
                children: 0,
                child_count: 0,
            });
            order.push(index);
            for &child in children[index].iter().rev() {
                stack.push((usize::from(child), rect.x, rect.y, depth + 1));
            }
        }
        // Bounds bottom-up: the union of each subtree's boxes.
        for &index in order.iter().rev() {
            let rect = self.staged_node(index as u32)?.rect.unwrap_or(Rect::EMPTY);
            let mut bounds = Rect::EMPTY.union(rect);
            for &child in &children[index] {
                bounds = bounds.union(self.staged_node(usize::from(child) as u32)?.bounds);
            }
            self.node_mut(index as u32).map_err(Failure::of)?.bounds = bounds;
        }
        self.placed = order.len();
        Ok(())
    }
}
