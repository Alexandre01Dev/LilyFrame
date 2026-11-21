//! The layout pass: a step-by-step port of `LillyFrame.Layout`'s `LayoutPass` (`LayoutEngine.cs`,
//! `IntrinsicSizing.cs`, `FlexLayout.cs`, `Positioning.cs`). Operations and sums keep the C# order so both engines
//! round the same way; any change here must keep `flex.json` and the ported L5 behaviour tests green.

use std::collections::HashMap;
use std::rc::Rc;

use super::style::{
    Align, AlignContent, BoxSizing, Display, EdgeLengths, Edges, FlexDirection, FlexWrap,
    JustifyContent, Length, Overflow, Position, Style,
};
use super::{
    Constraints, ContentMeasurer, FlexError, FlexLayout, FlexTree, MeasureAxis, MeasureMode,
    MeasureRequest, NodeId, NodeLayout, Rect, Size,
};

const EPSILON: f64 = 1e-8;
const INFINITY: f64 = f64::INFINITY;

/// A node as the pass sees it. The tree's nodes come first, with the same indices; the flex base-size variants
/// (`basis_node`, C# `BasisNode`) are appended after them and share their source node's children and content.
struct PassNode {
    style: Rc<Style>,
    source: usize,
}

/// C# `LayoutBox`: bounds relative to the parent's border-box origin. Children are shared, so the copies made by
/// placement (C# `box with { … }`) and by the caches are cheap.
#[derive(Clone)]
struct LayoutBox {
    node: usize,
    bounds: Rect,
    padding: Edges,
    border: Edges,
    margins: Edges,
    children: Rc<Vec<LayoutBox>>,
}

type LayoutKey = (usize, [Option<u64>; 6]);
type IntrinsicKey = (usize, bool, bool, Option<u64>, Option<u64>);

/// The cache key of an optional length: equal doubles give equal keys, as C# record equality does (0 and -0 too).
fn key(value: Option<f64>) -> Option<u64> {
    value.map(|value| if value == 0.0 { 0 } else { value.to_bits() })
}

/// A left-to-right sum starting at +0, as `Enumerable.Sum` does.
fn total(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(0.0, |sum, value| sum + value)
}

pub(super) fn calculate(
    tree: &FlexTree,
    available: Constraints,
    measurer: Option<&mut dyn ContentMeasurer>,
) -> Result<FlexLayout, FlexError> {
    let mut pass = Pass {
        tree,
        measurer,
        nodes: tree
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| PassNode {
                style: Rc::new(node.style.clone()),
                source: index,
            })
            .collect(),
        cache: HashMap::new(),
        intrinsic_cache: HashMap::new(),
        basis_nodes: HashMap::new(),
    };
    let root_style = pass.style(0);
    let margins = root_style.margin.resolve(available.width);
    let fill_width = match available.width {
        Some(width) if root_style.width.is_auto() => Some((width - margins.horizontal()).max(0.0)),
        _ => None,
    };
    let mut root = pass.compute(
        0,
        available.width,
        available.height,
        fill_width,
        None,
        None,
        None,
    )?;
    root.bounds.x = margins.left;
    root.bounds.y = margins.top;
    let mut nodes = vec![NodeLayout::default(); tree.len()];
    pass.flatten(&root, &mut nodes);
    Ok(FlexLayout { nodes })
}

struct Pass<'t, 'm> {
    tree: &'t FlexTree,
    measurer: Option<&'m mut dyn ContentMeasurer>,
    nodes: Vec<PassNode>,
    cache: HashMap<LayoutKey, LayoutBox>,
    intrinsic_cache: HashMap<IntrinsicKey, f64>,
    basis_nodes: HashMap<(usize, bool, bool), usize>,
}

impl<'t> Pass<'t, '_> {
    fn style(&self, node: usize) -> Rc<Style> {
        Rc::clone(&self.nodes[node].style)
    }

    fn children(&self, node: usize) -> &'t [usize] {
        let tree: &'t FlexTree = self.tree;
        &tree.nodes[self.nodes[node].source].children
    }

    fn is_measured(&self, node: usize) -> bool {
        self.tree.nodes[self.nodes[node].source].measured
    }

    fn flatten(&self, layout: &LayoutBox, nodes: &mut [NodeLayout]) {
        nodes[self.nodes[layout.node].source] = NodeLayout {
            bounds: layout.bounds,
            padding: layout.padding,
            border: layout.border,
            margins: layout.margins,
        };
        for child in layout.children.iter() {
            self.flatten(child, nodes);
        }
    }

    fn new_box(
        &self,
        node: usize,
        size: Size,
        padding: Edges,
        margins: Edges,
        children: Vec<LayoutBox>,
    ) -> LayoutBox {
        let style = &self.nodes[node].style;
        LayoutBox {
            node,
            bounds: Rect {
                x: 0.0,
                y: 0.0,
                width: size.width,
                height: size.height,
            },
            padding,
            border: if style.display == Display::None {
                Edges::default()
            } else {
                style.border
            },
            margins,
            children: Rc::new(children),
        }
    }

    /// C# `Hidden`: an empty box at the origin, and the same for every descendant.
    fn hidden(&self, node: usize) -> LayoutBox {
        let children = self
            .children(node)
            .iter()
            .map(|&child| self.hidden(child))
            .collect();
        self.new_box(
            node,
            Size::default(),
            Edges::default(),
            Edges::default(),
            children,
        )
    }

    /// The children boxes in document order: laid-out ones where the pass placed them, hidden ones elsewhere.
    fn finish(&self, node: usize, results: Vec<Option<LayoutBox>>) -> Vec<LayoutBox> {
        self.children(node)
            .iter()
            .zip(results)
            .map(|(&child, result)| result.unwrap_or_else(|| self.hidden(child)))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn compute(
        &mut self,
        node: usize,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        forced_width: Option<f64>,
        forced_height: Option<f64>,
        limit_width: Option<f64>,
        limit_height: Option<f64>,
    ) -> Result<LayoutBox, FlexError> {
        let cache_key = (
            node,
            [
                key(cb_width),
                key(cb_height),
                key(forced_width),
                key(forced_height),
                key(limit_width),
                key(limit_height),
            ],
        );
        if let Some(cached) = self.cache.get(&cache_key) {
            return Ok(cached.clone());
        }
        let result = self.compute_core(
            node,
            cb_width,
            cb_height,
            forced_width,
            forced_height,
            limit_width,
            limit_height,
        )?;
        if !result.bounds.width.is_finite() || !result.bounds.height.is_finite() {
            return Err(FlexError::NotFinite);
        }
        self.cache.insert(cache_key, result.clone());
        Ok(result)
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_core(
        &mut self,
        node: usize,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        forced_width: Option<f64>,
        forced_height: Option<f64>,
        limit_width: Option<f64>,
        limit_height: Option<f64>,
    ) -> Result<LayoutBox, FlexError> {
        let style = self.style(node);
        if style.display == Display::None {
            return Ok(self.hidden(node));
        }
        let padding = style.padding.resolve(cb_width);
        let margin = style.margin.resolve(cb_width);
        let extra_width = padding.horizontal() + style.border.horizontal();
        let extra_height = padding.vertical() + style.border.vertical();
        let mut width =
            forced_width.or_else(|| dimension(style.width, cb_width, extra_width, &style));
        let mut height =
            forced_height.or_else(|| dimension(style.height, cb_height, extra_height, &style));
        if let Some(value) = width {
            width = Some(clamp_dimension(value, &style, true, cb_width, extra_width));
        }
        if let Some(value) = height {
            height = Some(clamp_dimension(
                value,
                &style,
                false,
                cb_height,
                extra_height,
            ));
        }
        if let Some(ratio) = style.aspect_ratio {
            match (width, height) {
                (Some(value), None) => {
                    height = Some(transfer(
                        value,
                        extra_width,
                        extra_height,
                        ratio,
                        true,
                        style.box_sizing,
                    ));
                }
                (None, Some(value)) => {
                    width = Some(transfer(
                        value,
                        extra_height,
                        extra_width,
                        ratio,
                        false,
                        style.box_sizing,
                    ));
                }
                _ => {}
            }
        }
        if let Some(value) = width {
            width = Some(clamp_dimension(value, &style, true, cb_width, extra_width));
        }
        if let Some(value) = height {
            height = Some(clamp_dimension(
                value,
                &style,
                false,
                cb_height,
                extra_height,
            ));
        }
        if self.is_measured(node) {
            let request = MeasureRequest {
                width: axis(width, limit_width, extra_width),
                height: axis(height, limit_height, extra_height),
            };
            let mut content = self.measure(node, request)?;
            let measured_width = width.unwrap_or(content.width + extra_width);
            let mut measured_height = height.unwrap_or(content.height + extra_height);
            let measured_width =
                clamp_dimension(measured_width, &style, true, cb_width, extra_width);
            measured_height =
                clamp_dimension(measured_height, &style, false, cb_height, extra_height);
            // Max-width can constrain an initially unbounded leaf. Remeasure wrapping text at that width.
            if width.is_none() && measured_width < content.width + extra_width - EPSILON {
                let exact = MeasureAxis::new(
                    MeasureMode::Exactly,
                    (measured_width - extra_width).max(0.0),
                );
                content = self.measure(
                    node,
                    MeasureRequest {
                        width: exact,
                        ..request
                    },
                )?;
                if height.is_none() {
                    measured_height = clamp_dimension(
                        content.height + extra_height,
                        &style,
                        false,
                        cb_height,
                        extra_height,
                    );
                }
            }
            let size = Size {
                width: measured_width,
                height: measured_height,
            };
            return Ok(self.new_box(node, size, padding, margin, Vec::new()));
        }
        let sizes = Sizing {
            cb_width,
            cb_height,
            width,
            height,
            padding,
            margin,
            extra_width,
            extra_height,
        };
        if style.display == Display::Block {
            self.block(node, sizes, limit_width)
        } else {
            self.flex(node, sizes, limit_width)
        }
    }

    fn measure(&mut self, node: usize, request: MeasureRequest) -> Result<Size, FlexError> {
        let id = NodeId(self.nodes[node].source as u32);
        let measurer = self.measurer.as_mut().ok_or(FlexError::MissingMeasurer)?;
        let size = measurer.measure(id, request);
        if !size.width.is_finite()
            || !size.height.is_finite()
            || size.width < 0.0
            || size.height < 0.0
        {
            return Err(FlexError::InvalidMeasurement(id));
        }
        Ok(Size {
            width: constrain(size.width, request.width),
            height: constrain(size.height, request.height),
        })
    }

    fn place(
        &self,
        mut layout: LayoutBox,
        mut x: f64,
        mut y: f64,
        margins: Edges,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> LayoutBox {
        let style = &self.nodes[layout.node].style;
        if style.position == Position::Relative {
            x += style
                .inset
                .left
                .resolve(cb_width)
                .unwrap_or_else(|| -style.inset.right.resolve(cb_width).unwrap_or(0.0));
            y += style
                .inset
                .top
                .resolve(cb_height)
                .unwrap_or_else(|| -style.inset.bottom.resolve(cb_height).unwrap_or(0.0));
        }
        layout.bounds.x = x;
        layout.bounds.y = y;
        layout.margins = margins;
        layout
    }

    // ───────────────────────────── intrinsic sizing (IntrinsicSizing.cs) ─────────────────────────────

    /// Intrinsic contributions are kept apart from normal layout: indefinite percentages must not become definite
    /// because a max-content measurement happened to produce a number.
    fn intrinsic(
        &mut self,
        node: usize,
        row: bool,
        minimum: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<f64, FlexError> {
        let cache_key = (node, row, minimum, key(cb_width), key(cb_height));
        if let Some(&cached) = self.intrinsic_cache.get(&cache_key) {
            return Ok(cached);
        }
        let style = self.style(node);
        if style.display == Display::None {
            return Ok(0.0);
        }
        let extra = extra_of(&style, row, cb_width);
        let reference = if row { cb_width } else { cb_height };
        let specified = dimension(
            if row { style.width } else { style.height },
            reference,
            extra,
            &style,
        );
        let mut result = self.intrinsic_content(node, row, minimum, cb_width, cb_height)? + extra;
        if let Some(specified) = specified {
            result = specified;
        } else if let Some(ratio) = style.aspect_ratio {
            let other_extra = extra_of(&style, !row, cb_width);
            let other = dimension(
                if row { style.height } else { style.width },
                if row { cb_height } else { cb_width },
                other_extra,
                &style,
            );
            if let Some(other) = other {
                result = transfer(other, other_extra, extra, ratio, !row, style.box_sizing);
            }
        }
        result = clamp_dimension(result, &style, row, reference, extra);
        self.intrinsic_cache.insert(cache_key, result);
        Ok(result)
    }

    fn intrinsic_content(
        &mut self,
        node: usize,
        row: bool,
        minimum: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<f64, FlexError> {
        let style = self.style(node);
        if self.is_measured(node) {
            let along = MeasureAxis::new(
                if minimum {
                    MeasureMode::MinContent
                } else {
                    MeasureMode::Undefined
                },
                0.0,
            );
            let extra_other = extra_of(&style, !row, cb_width);
            let other = dimension(
                if row { style.height } else { style.width },
                if row { cb_height } else { cb_width },
                extra_other,
                &style,
            );
            let across = axis(other, None, extra_other);
            let request = if row {
                MeasureRequest {
                    width: along,
                    height: across,
                }
            } else {
                MeasureRequest {
                    width: across,
                    height: along,
                }
            };
            let size = self.measure(node, request)?;
            return Ok(if row { size.width } else { size.height });
        }
        let extra_width = extra_of(&style, true, cb_width);
        let extra_height = extra_of(&style, false, cb_width);
        let inner_width =
            dimension(style.width, cb_width, extra_width, &style).map(|width| width - extra_width);
        let inner_height = dimension(style.height, cb_height, extra_height, &style)
            .map(|height| height - extra_height);
        let children: Vec<usize> = self
            .children(node)
            .iter()
            .copied()
            .filter(|&child| self.in_flow(child))
            .collect();
        let mut sum_up = if style.display == Display::Block {
            !row
        } else {
            is_row(&style) == row
        };
        if minimum
            && style.display == Display::Flex
            && style.wrap != FlexWrap::NoWrap
            && is_row(&style) == row
        {
            sum_up = false;
        }
        let mut value = 0.0;
        for &child in &children {
            let contribution = self.intrinsic(child, row, minimum, inner_width, inner_height)?
                + sum(self.nodes[child].style.margin.resolve(inner_width), row);
            value = if sum_up {
                value + contribution
            } else {
                f64::max(value, contribution)
            };
        }
        if sum_up && children.len() > 1 && style.display == Display::Flex {
            let gap = if row { style.column_gap } else { style.row_gap };
            value += (children.len() - 1) as f64
                * gap
                    .resolve(if row { inner_width } else { inner_height })
                    .unwrap_or(0.0);
        }
        Ok(value.max(0.0))
    }

    fn minimum_main(
        &mut self,
        child: usize,
        row: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<f64, FlexError> {
        let style = self.style(child);
        let extra = extra_of(&style, row, cb_width);
        let reference = if row { cb_width } else { cb_height };
        let minimum = if row {
            style.min_width
        } else {
            style.min_height
        };
        if let Some(explicit) = dimension(minimum, reference, extra, &style) {
            return Ok(explicit);
        }
        // Hidden/auto/scroll are scrollable computed overflow values; visible and clip keep the content-based
        // automatic minimum. This is intentionally not the same as every overflow other than visible.
        if !minimum.is_auto()
            || matches!(
                style.overflow,
                Overflow::Hidden | Overflow::Scroll | Overflow::Auto
            )
        {
            return Ok(extra);
        }
        let mut content = self.intrinsic_content(child, row, true, cb_width, cb_height)? + extra;
        let specified = dimension(
            if row { style.width } else { style.height },
            reference,
            extra,
            &style,
        );
        let maximum = dimension(
            if row {
                style.max_width
            } else {
                style.max_height
            },
            reference,
            extra,
            &style,
        )
        .unwrap_or(INFINITY);
        let other_extra = extra_of(&style, !row, cb_width);
        let other_reference = if row { cb_height } else { cb_width };
        let other = dimension(
            if row { style.height } else { style.width },
            other_reference,
            other_extra,
            &style,
        );
        if let (Some(ratio), Some(other)) = (style.aspect_ratio, other) {
            // Non-replaced flex items: the transferred size suggestion can increase the content suggestion.
            let clamped_other = clamp_dimension(other, &style, !row, other_reference, other_extra);
            content = f64::max(
                content,
                transfer(
                    clamped_other,
                    other_extra,
                    extra,
                    ratio,
                    !row,
                    style.box_sizing,
                ),
            );
        }
        Ok(f64::max(
            extra,
            f64::min(f64::min(content, specified.unwrap_or(INFINITY)), maximum),
        ))
    }

    fn in_flow(&self, node: usize) -> bool {
        let style = &self.nodes[node].style;
        style.position != Position::Absolute && style.display != Display::None
    }

    // ───────────────────────────── flex layout (FlexLayout.cs) ─────────────────────────────

    /// C# `BasisNode`: the item without its main-axis min/max (flex base size, §9.2) and, for a definite
    /// non-auto basis that did not resolve, without its preferred size. The same node when nothing changes.
    fn basis_node(&mut self, node: usize, row: bool, ignore_preferred: bool) -> usize {
        if let Some(&cached) = self.basis_nodes.get(&(node, row, ignore_preferred)) {
            return cached;
        }
        let original = self.style(node);
        let mut style = (*original).clone();
        if row {
            style.min_width = Length::Auto;
            style.max_width = Length::Auto;
            if ignore_preferred {
                style.width = Length::Auto;
            }
        } else {
            style.min_height = Length::Auto;
            style.max_height = Length::Auto;
            if ignore_preferred {
                style.height = Length::Auto;
            }
        }
        let result = if style == *original {
            node
        } else {
            self.nodes.push(PassNode {
                style: Rc::new(style),
                source: self.nodes[node].source,
            });
            self.nodes.len() - 1
        };
        self.basis_nodes
            .insert((node, row, ignore_preferred), result);
        result
    }

    fn flex(
        &mut self,
        node: usize,
        sizes: Sizing,
        limit_width: Option<f64>,
    ) -> Result<LayoutBox, FlexError> {
        let Sizing {
            cb_width,
            cb_height,
            width,
            height,
            padding,
            margin,
            extra_width,
            extra_height,
        } = sizes;
        let style = self.style(node);
        let row = is_row(&style);
        let reverse = is_reverse(&style);
        let cross_reverse = style.wrap == FlexWrap::WrapReverse;
        let inner_width = width.map(|width| (width - extra_width).max(0.0));
        let inner_height = height.map(|height| (height - extra_height).max(0.0));
        let definite_main = if row { inner_width } else { inner_height };
        let definite_cross = if row { inner_height } else { inner_width };
        let main_gap = (if row { style.column_gap } else { style.row_gap })
            .resolve(definite_main)
            .unwrap_or(0.0);
        let cross_gap = (if row { style.row_gap } else { style.column_gap })
            .resolve(definite_cross)
            .unwrap_or(0.0);

        let children = self.children(node);
        let mut flow: Vec<(usize, usize)> = children
            .iter()
            .enumerate()
            .filter(|&(_, &child)| self.in_flow(child))
            .map(|(index, &child)| (child, index))
            .collect();
        flow.sort_by_key(|&(child, _)| self.nodes[child].style.order); // Stable, as LINQ's OrderBy.

        let mut items: Vec<FlexItem> = Vec::with_capacity(flow.len());
        for (child, index) in flow {
            let child_style = self.style(child);
            let child_margins = child_style.margin.resolve(inner_width);
            let child_extra = extra_of(&child_style, row, inner_width);
            let mut basis = dimension(child_style.basis, definite_main, child_extra, &child_style);
            if child_style.basis.is_auto() {
                let preferred = if row {
                    child_style.width
                } else {
                    child_style.height
                };
                basis = dimension(preferred, definite_main, child_extra, &child_style);
            }
            let cross_force =
                initial_cross(&style, &child_style, definite_cross, child_margins, row);
            // Flex base size ignores the item's main-axis min/max (§9.2). Using an already-clamped natural layout
            // here changes scaled shrink weights and produces incorrect redistribution.
            let mut layout = self.new_box(
                child,
                Size::default(),
                Edges::default(),
                Edges::default(),
                Vec::new(),
            );
            let basis = match basis {
                Some(basis) => basis,
                None => {
                    let base = self.basis_node(child, row, !child_style.basis.is_auto());
                    layout = if row {
                        self.compute(
                            base,
                            inner_width,
                            inner_height,
                            None,
                            cross_force,
                            None,
                            None,
                        )?
                    } else {
                        self.compute(
                            base,
                            inner_width,
                            inner_height,
                            cross_force,
                            None,
                            definite_cross,
                            None,
                        )?
                    };
                    main(&layout, row)
                }
            };
            let minimum = self.minimum_main(child, row, inner_width, inner_height)?;
            let maximum = dimension(
                if row {
                    child_style.max_width
                } else {
                    child_style.max_height
                },
                definite_main,
                child_extra,
                &child_style,
            )
            .unwrap_or(INFINITY);
            items.push(FlexItem {
                node: child,
                index,
                basis,
                minimum,
                maximum,
                target: basis,
                frozen: false,
                violation: 0.0,
                layout,
                margins: child_margins,
            });
        }

        let main_extra = if row { extra_width } else { extra_height };
        let main_reference = if row { cb_width } else { cb_height };
        let mut main_cap = definite_main;
        if main_cap.is_none() {
            let maximum = dimension(
                if row {
                    style.max_width
                } else {
                    style.max_height
                },
                main_reference,
                main_extra,
                &style,
            );
            main_cap = maximum.map(|maximum| (maximum - main_extra).max(0.0));
            if let (true, Some(limit)) = (row, limit_width) {
                main_cap = Some(f64::min(
                    main_cap.unwrap_or(INFINITY),
                    (limit - main_extra).max(0.0),
                ));
            }
        }
        let lines = collect_lines(&items, style.wrap, main_cap, main_gap, row);
        let natural_main = lines
            .iter()
            .map(|line| line.outer_hypothetical(&items, row, main_gap))
            .fold(None, |best: Option<f64>, value| {
                Some(best.map_or(value, |best| f64::max(best, value)))
            })
            .unwrap_or(0.0);
        let mut main_size = match definite_main {
            Some(main) => main,
            None => (clamp_dimension(
                natural_main + main_extra,
                &style,
                row,
                main_reference,
                main_extra,
            ) - main_extra)
                .max(0.0),
        };
        if let (None, Some(cap)) = (definite_main, main_cap) {
            // Min constraints win over a max/available cap.
            main_size = (clamp_dimension(
                f64::min(main_size, cap) + main_extra,
                &style,
                row,
                main_reference,
                main_extra,
            ) - main_extra)
                .max(0.0);
        }
        let mut lines = collect_lines(&items, style.wrap, Some(main_size), main_gap, row);
        for line in &mut lines {
            self.resolve_flexible_lengths(&mut items, line, main_size, main_gap, row, inner_width)?;
            for &item_index in &line.items {
                let item = &items[item_index];
                let item_style = self.style(item.node);
                let cross_force =
                    initial_cross(&style, &item_style, definite_cross, item.margins, row);
                let (item_node, target, margins) = (item.node, item.target, item.margins);
                let layout = if row {
                    self.compute(
                        item_node,
                        inner_width,
                        inner_height,
                        Some(target),
                        cross_force,
                        None,
                        None,
                    )?
                } else {
                    self.compute(
                        item_node,
                        inner_width,
                        inner_height,
                        cross_force,
                        Some(target),
                        definite_cross,
                        None,
                    )?
                };
                line.cross_size =
                    f64::max(line.cross_size, cross(&layout, row) + sum(margins, !row));
                items[item_index].layout = layout;
            }
        }

        let cross_extra = if row { extra_height } else { extra_width };
        let cross_reference = if row { cb_height } else { cb_width };
        let line_gaps = lines.len().saturating_sub(1) as f64 * cross_gap;
        let natural_cross = total(lines.iter().map(|line| line.cross_size)) + line_gaps;
        let cross_size = match definite_cross {
            Some(cross) => cross,
            None => (clamp_dimension(
                natural_cross + cross_extra,
                &style,
                !row,
                cross_reference,
                cross_extra,
            ) - cross_extra)
                .max(0.0),
        };
        if style.wrap == FlexWrap::NoWrap && !lines.is_empty() {
            lines[0].cross_size = cross_size;
        }
        let mut cross_free =
            cross_size - total(lines.iter().map(|line| line.cross_size)) - line_gaps;
        if style.wrap != FlexWrap::NoWrap
            && style.align_content == AlignContent::Stretch
            && cross_free > 0.0
            && !lines.is_empty()
        {
            let count = lines.len() as f64;
            for line in &mut lines {
                line.cross_size += cross_free / count;
            }
            cross_free = 0.0;
        }
        let (line_start, line_between) = if style.wrap == FlexWrap::NoWrap {
            (0.0, 0.0)
        } else {
            distribution(
                Distribute::from_content(style.align_content),
                cross_free,
                lines.len(),
            )
        };
        let mut results: Vec<Option<LayoutBox>> = vec![None; children.len()];
        let mut line_cursor = line_start;
        let frame = LineFrame {
            row,
            reverse,
            cross_reverse,
            main_size,
            cross_size,
            gap: main_gap,
            origin_x: style.border.left + padding.left,
            origin_y: style.border.top + padding.top,
            cb_width: inner_width,
            cb_height: inner_height,
        };
        for line in &lines {
            self.place_line(&mut items, line, &style, &frame, line_cursor, &mut results)?;
            line_cursor += line.cross_size + cross_gap + line_between;
        }
        let final_width = if row {
            main_size + extra_width
        } else {
            cross_size + extra_width
        };
        let final_height = if row {
            cross_size + extra_height
        } else {
            main_size + extra_height
        };
        self.position_absolute(node, &mut results, final_width, final_height, padding)?;
        let children = self.finish(node, results);
        Ok(self.new_box(
            node,
            Size {
                width: final_width,
                height: final_height,
            },
            padding,
            margin,
            children,
        ))
    }

    /// CSS Flexbox §9.7. Base sizes are never overwritten by clamping. Each round freezes at least one item, so
    /// this terminates even with contradictory min/max constraints.
    fn resolve_flexible_lengths(
        &self,
        items: &mut [FlexItem],
        line: &FlexLine,
        available: f64,
        gap: f64,
        row: bool,
        cb_width: Option<f64>,
    ) -> Result<(), FlexError> {
        let grow = line.outer_hypothetical(items, row, gap) < available;
        let fixed_space = line.items.len().saturating_sub(1) as f64 * gap
            + total(
                line.items
                    .iter()
                    .map(|&index| sum(items[index].margins, row)),
            );
        let factor = |item: &FlexItem| {
            let style = &self.nodes[item.node].style;
            if grow { style.grow } else { style.shrink }
        };
        for &index in &line.items {
            let item_factor = factor(&items[index]);
            let item = &mut items[index];
            let hypothetical = item.hypothetical();
            item.frozen = item_factor == 0.0
                || if grow {
                    item.basis > hypothetical
                } else {
                    item.basis < hypothetical
                };
            item.target = if item.frozen {
                hypothetical
            } else {
                item.basis
            };
        }
        let occupied = |items: &[FlexItem]| {
            total(line.items.iter().map(|&index| {
                let item = &items[index];
                if item.frozen { item.target } else { item.basis }
            }))
        };
        let initial_free = available - fixed_space - occupied(items);
        for _ in 0..=line.items.len() {
            let unfrozen: Vec<usize> = line
                .items
                .iter()
                .copied()
                .filter(|&index| !items[index].frozen)
                .collect();
            if unfrozen.is_empty() {
                return Ok(());
            }
            let mut free = available - fixed_space - occupied(items);
            let factor_sum = total(unfrozen.iter().map(|&index| factor(&items[index])));
            if factor_sum < 1.0 && (initial_free * factor_sum).abs() < free.abs() {
                free = initial_free * factor_sum;
            }
            let weight = |item: &FlexItem| {
                let style = &self.nodes[item.node].style;
                if grow {
                    style.grow
                } else {
                    style.shrink * (item.basis - extra_of(style, row, cb_width)).max(0.0)
                }
            };
            let weight_sum = total(unfrozen.iter().map(|&index| weight(&items[index])));
            let mut total_violation = 0.0;
            for &index in &unfrozen {
                let item_weight = weight(&items[index]);
                let item = &mut items[index];
                let proposed = item.basis
                    + if weight_sum > 0.0 {
                        free * item_weight / weight_sum
                    } else {
                        0.0
                    };
                item.target = item.clamp(proposed);
                item.violation = item.target - proposed;
                total_violation += item.violation;
            }
            for &index in &unfrozen {
                let item = &mut items[index];
                if total_violation.abs() < EPSILON
                    || if total_violation > 0.0 {
                        item.violation > 0.0
                    } else {
                        item.violation < 0.0
                    }
                {
                    item.frozen = true;
                }
            }
        }
        Err(FlexError::NotConverged)
    }

    fn place_line(
        &mut self,
        items: &mut [FlexItem],
        line: &FlexLine,
        parent: &Style,
        frame: &LineFrame,
        line_offset: f64,
        results: &mut [Option<LayoutBox>],
    ) -> Result<(), FlexError> {
        let LineFrame {
            row,
            reverse,
            cross_reverse,
            main_size,
            cross_size,
            gap,
            ..
        } = *frame;
        let mut free = main_size
            - total(
                line.items
                    .iter()
                    .map(|&index| items[index].target + sum(items[index].margins, row)),
            )
            - line.items.len().saturating_sub(1) as f64 * gap;
        let auto_total: usize = line
            .items
            .iter()
            .map(|&index| auto_count(&self.nodes[items[index].node].style.margin, row))
            .sum();
        if auto_total > 0 && free > 0.0 {
            for &index in &line.items {
                let specified = self.nodes[items[index].node].style.margin;
                items[index].margins = auto_margins(
                    items[index].margins,
                    &specified,
                    row,
                    free / auto_total as f64,
                );
            }
            free = 0.0;
        }
        let (start, between) = distribution(
            Distribute::from_justify(parent.justify_content),
            free,
            line.items.len(),
        );
        let mut cursor = start;
        for &index in &line.items {
            let style = self.style(items[index].node);
            let align = alignment(parent, &style);
            let mut layout = items[index].layout.clone();
            let mut item_cross = cross(&layout, row);
            let mut cross_free = line.cross_size - item_cross - sum(items[index].margins, !row);
            let auto_cross = has_auto_margins(&style.margin, !row);
            if align == Align::Stretch
                && !auto_cross
                && (if row { style.height } else { style.width }).is_auto()
            {
                let stretched = (line.cross_size - sum(items[index].margins, !row)).max(0.0);
                let (node, target) = (items[index].node, items[index].target);
                layout = if row {
                    self.compute(
                        node,
                        frame.cb_width,
                        frame.cb_height,
                        Some(target),
                        Some(stretched),
                        None,
                        None,
                    )?
                } else {
                    self.compute(
                        node,
                        frame.cb_width,
                        frame.cb_height,
                        Some(stretched),
                        Some(target),
                        None,
                        None,
                    )?
                };
                item_cross = cross(&layout, row);
                cross_free = line.cross_size - item_cross - sum(items[index].margins, !row);
            }
            let mut cross_offset = 0.0;
            if auto_cross {
                if cross_free >= 0.0 {
                    let share = cross_free / auto_count(&style.margin, !row) as f64;
                    items[index].margins =
                        auto_margins(items[index].margins, &style.margin, !row, share);
                } else {
                    // Oversized auto-margin items overflow at cross-end, not equally on both sides.
                    let used = items[index].margins;
                    items[index].margins = set_end(
                        used,
                        !row,
                        cross_reverse,
                        end_edge(used, !row, cross_reverse) + cross_free,
                    );
                }
            } else {
                cross_offset = match align {
                    Align::FlexEnd | Align::Baseline => cross_free,
                    Align::Center => cross_free / 2.0,
                    _ => 0.0,
                };
            }
            let margins = items[index].margins;
            let target = items[index].target;
            cursor += start_edge(margins, row, reverse);
            let logical_cross =
                line_offset + cross_offset + start_edge(margins, !row, cross_reverse);
            let physical_main = if reverse {
                main_size - cursor - target
            } else {
                cursor
            };
            let physical_cross = if cross_reverse {
                cross_size - logical_cross - item_cross
            } else {
                logical_cross
            };
            let x = frame.origin_x + if row { physical_main } else { physical_cross };
            let y = frame.origin_y + if row { physical_cross } else { physical_main };
            results[items[index].index] = Some(self.place(
                layout.clone(),
                x,
                y,
                margins,
                frame.cb_width,
                frame.cb_height,
            ));
            items[index].layout = layout;
            cursor += target + end_edge(margins, row, reverse) + gap + between;
        }
        Ok(())
    }

    // ───────────────────────────── block and absolute (Positioning.cs) ─────────────────────────────

    fn block(
        &mut self,
        node: usize,
        sizes: Sizing,
        limit_width: Option<f64>,
    ) -> Result<LayoutBox, FlexError> {
        let Sizing {
            cb_width,
            cb_height,
            width,
            height,
            padding,
            margin,
            extra_width,
            extra_height,
        } = sizes;
        let style = self.style(node);
        let width = match width {
            Some(width) => width,
            None => {
                let natural =
                    self.intrinsic_content(node, true, false, cb_width, cb_height)? + extra_width;
                clamp_dimension(
                    f64::min(natural, limit_width.unwrap_or(INFINITY)),
                    &style,
                    true,
                    cb_width,
                    extra_width,
                )
            }
        };
        let inner_width = (width - extra_width).max(0.0);
        let inner_height = height.map(|height| (height - extra_height).max(0.0));
        let children = self.children(node);
        let mut results: Vec<Option<LayoutBox>> = vec![None; children.len()];
        let mut cursor = style.border.top + padding.top;
        for (index, &child) in children.iter().enumerate() {
            if !self.in_flow(child) {
                continue;
            }
            let child_style = self.style(child);
            let mut child_margin = child_style.margin.resolve(Some(inner_width));
            let fill_width = if child_style.width.is_auto() {
                Some((inner_width - child_margin.horizontal()).max(0.0))
            } else {
                None
            };
            let layout = self.compute(
                child,
                Some(inner_width),
                inner_height,
                fill_width,
                None,
                Some(inner_width),
                None,
            )?;
            let free = inner_width - layout.bounds.width - child_margin.horizontal();
            let auto = auto_count(&child_style.margin, true);
            if auto > 0 && free > 0.0 {
                child_margin =
                    auto_margins(child_margin, &child_style.margin, true, free / auto as f64);
            }
            cursor += child_margin.top;
            let child_height = layout.bounds.height;
            let x = style.border.left + padding.left + child_margin.left;
            results[index] = Some(self.place(
                layout,
                x,
                cursor,
                child_margin,
                Some(inner_width),
                inner_height,
            ));
            cursor += child_height + child_margin.bottom;
        }
        let height = match height {
            Some(height) => height,
            None => clamp_dimension(
                cursor + padding.bottom + style.border.bottom,
                &style,
                false,
                cb_height,
                extra_height,
            ),
        };
        self.position_absolute(node, &mut results, width, height, padding)?;
        let children = self.finish(node, results);
        Ok(self.new_box(node, Size { width, height }, padding, margin, children))
    }

    /// Every layout node establishes a containing block. Absolute percentages and insets refer to its padding box;
    /// normal-flow children use the content box. There is no viewport or global containing block.
    fn position_absolute(
        &mut self,
        parent: usize,
        results: &mut [Option<LayoutBox>],
        width: f64,
        height: f64,
        padding: Edges,
    ) -> Result<(), FlexError> {
        let parent_style = self.style(parent);
        let cb_width = (width - parent_style.border.horizontal()).max(0.0);
        let cb_height = (height - parent_style.border.vertical()).max(0.0);
        for (index, &child) in self.children(parent).iter().enumerate() {
            let style = self.style(child);
            if style.position != Position::Absolute || style.display == Display::None {
                continue;
            }
            let mut margins = style.margin.resolve(Some(cb_width));
            let left = style.inset.left.resolve(Some(cb_width));
            let right = style.inset.right.resolve(Some(cb_width));
            let top = style.inset.top.resolve(Some(cb_height));
            let bottom = style.inset.bottom.resolve(Some(cb_height));
            let mut forced_width = None;
            let mut forced_height = None;
            if let (true, Some(left), Some(right)) = (style.width.is_auto(), left, right) {
                forced_width = Some((cb_width - left - right - margins.horizontal()).max(0.0));
            }
            if let (true, Some(top), Some(bottom)) = (style.height.is_auto(), top, bottom) {
                forced_height = Some((cb_height - top - bottom - margins.vertical()).max(0.0));
            }
            if style.width.is_auto()
                && forced_width.is_none()
                && !(style.aspect_ratio.is_some()
                    && (forced_height.is_some() || !style.height.is_auto()))
            {
                let available =
                    (cb_width - left.unwrap_or(0.0) - right.unwrap_or(0.0) - margins.horizontal())
                        .max(0.0);
                let minimum = self.intrinsic(child, true, true, Some(cb_width), Some(cb_height))?;
                let maximum =
                    self.intrinsic(child, true, false, Some(cb_width), Some(cb_height))?;
                forced_width = Some(f64::min(maximum, f64::max(minimum, available)));
            }
            let mut layout = self.compute(
                child,
                Some(cb_width),
                Some(cb_height),
                forced_width,
                forced_height,
                None,
                None,
            )?;
            if let (Some(left), Some(right)) = (left, right) {
                let free = cb_width - left - right - layout.bounds.width - margins.horizontal();
                margins = absolute_margins(margins, &style.margin, true, free);
            }
            if let (Some(top), Some(bottom)) = (top, bottom) {
                let free = cb_height - top - bottom - layout.bounds.height - margins.vertical();
                margins = absolute_margins(margins, &style.margin, false, free);
            }
            let x = match (left, right) {
                (Some(left), _) => left + margins.left,
                (None, Some(right)) => cb_width - right - layout.bounds.width - margins.right,
                (None, None) => {
                    let available = cb_width - padding.horizontal();
                    static_position(
                        &parent_style,
                        &style,
                        true,
                        available,
                        layout.bounds.width,
                        margins,
                    ) + padding.left
                }
            };
            let y = match (top, bottom) {
                (Some(top), _) => top + margins.top,
                (None, Some(bottom)) => cb_height - bottom - layout.bounds.height - margins.bottom,
                (None, None) => {
                    let available = cb_height - padding.vertical();
                    static_position(
                        &parent_style,
                        &style,
                        false,
                        available,
                        layout.bounds.height,
                        margins,
                    ) + padding.top
                }
            };
            layout.bounds.x = x + parent_style.border.left;
            layout.bounds.y = y + parent_style.border.top;
            layout.margins = margins;
            results[index] = Some(layout);
        }
        Ok(())
    }
}

/// The sizes `compute_core` hands to `flex` and `block`.
#[derive(Clone, Copy)]
struct Sizing {
    cb_width: Option<f64>,
    cb_height: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
    padding: Edges,
    margin: Edges,
    extra_width: f64,
    extra_height: f64,
}

/// What every line of a flex container shares when it is placed.
struct LineFrame {
    row: bool,
    reverse: bool,
    cross_reverse: bool,
    main_size: f64,
    cross_size: f64,
    gap: f64,
    origin_x: f64,
    origin_y: f64,
    cb_width: Option<f64>,
    cb_height: Option<f64>,
}

struct FlexItem {
    node: usize,
    /// The item's position among its parent's children (its result slot).
    index: usize,
    basis: f64,
    minimum: f64,
    maximum: f64,
    target: f64,
    frozen: bool,
    violation: f64,
    layout: LayoutBox,
    margins: Edges,
}

impl FlexItem {
    fn clamp(&self, value: f64) -> f64 {
        f64::max(self.minimum, f64::min(value, self.maximum))
    }

    fn hypothetical(&self) -> f64 {
        self.clamp(self.basis)
    }
}

#[derive(Default)]
struct FlexLine {
    items: Vec<usize>,
    cross_size: f64,
}

impl FlexLine {
    fn outer_hypothetical(&self, items: &[FlexItem], row: bool, gap: f64) -> f64 {
        total(
            self.items
                .iter()
                .map(|&index| items[index].hypothetical() + sum(items[index].margins, row)),
        ) + self.items.len().saturating_sub(1) as f64 * gap
    }
}

fn collect_lines(
    items: &[FlexItem],
    wrap: FlexWrap,
    available: Option<f64>,
    gap: f64,
    row: bool,
) -> Vec<FlexLine> {
    let mut lines: Vec<FlexLine> = Vec::new();
    let mut occupied = 0.0;
    for (index, item) in items.iter().enumerate() {
        let size = item.hypothetical() + sum(item.margins, row);
        let breaks = match lines.last() {
            None => true,
            Some(current) => {
                wrap != FlexWrap::NoWrap
                    && !current.items.is_empty()
                    && available
                        .is_some_and(|available| occupied + gap + size > available + EPSILON)
            }
        };
        if breaks {
            lines.push(FlexLine::default());
            occupied = 0.0;
        }
        let last = lines.len() - 1;
        let current = &mut lines[last];
        if !current.items.is_empty() {
            occupied += gap;
        }
        current.items.push(index);
        occupied += size;
    }
    lines
}

#[derive(Clone, Copy)]
enum Distribute {
    Start,
    End,
    Center,
    Between,
    Around,
    Evenly,
}

impl Distribute {
    fn from_justify(justify: JustifyContent) -> Distribute {
        match justify {
            JustifyContent::FlexStart => Distribute::Start,
            JustifyContent::FlexEnd => Distribute::End,
            JustifyContent::Center => Distribute::Center,
            JustifyContent::SpaceBetween => Distribute::Between,
            JustifyContent::SpaceAround => Distribute::Around,
            JustifyContent::SpaceEvenly => Distribute::Evenly,
        }
    }

    fn from_content(content: AlignContent) -> Distribute {
        match content {
            AlignContent::FlexStart | AlignContent::Stretch => Distribute::Start,
            AlignContent::FlexEnd => Distribute::End,
            AlignContent::Center => Distribute::Center,
            AlignContent::SpaceBetween => Distribute::Between,
            AlignContent::SpaceAround => Distribute::Around,
            AlignContent::SpaceEvenly => Distribute::Evenly,
        }
    }
}

/// Where the first item or line starts and the extra space between neighbours. Negative free space falls back as
/// CSS says: space-between to start, space-around and space-evenly to center.
fn distribution(alignment: Distribute, free: f64, count: usize) -> (f64, f64) {
    match alignment {
        Distribute::End => (free, 0.0),
        Distribute::Center => (free / 2.0, 0.0),
        Distribute::Between if free > 0.0 && count > 1 => (0.0, free / (count - 1) as f64),
        Distribute::Around if free > 0.0 && count > 0 => {
            (free / count as f64 / 2.0, free / count as f64)
        }
        Distribute::Evenly if free > 0.0 && count > 0 => {
            (free / (count + 1) as f64, free / (count + 1) as f64)
        }
        Distribute::Around | Distribute::Evenly => (free / 2.0, 0.0),
        _ => (0.0, 0.0),
    }
}

fn initial_cross(
    parent: &Style,
    child: &Style,
    cross_size: Option<f64>,
    margins: Edges,
    row: bool,
) -> Option<f64> {
    match cross_size {
        Some(cross_size)
            if parent.wrap == FlexWrap::NoWrap
                && alignment(parent, child) == Align::Stretch
                && (if row { child.height } else { child.width }).is_auto()
                && !has_auto_margins(&child.margin, !row) =>
        {
            Some((cross_size - sum(margins, !row)).max(0.0))
        }
        _ => None,
    }
}

fn absolute_margins(used: Edges, specified: &EdgeLengths, row: bool, free: f64) -> Edges {
    let count = auto_count(specified, row);
    if count == 0 {
        return used;
    }
    if free >= 0.0 || !row {
        return auto_margins(used, specified, row, free / count as f64);
    }
    // In horizontal LTR, negative free space goes to the right auto margin.
    let zeroed = auto_margins(used, specified, row, 0.0);
    if specified.right.is_auto() {
        Edges {
            right: free,
            ..zeroed
        }
    } else {
        Edges {
            left: free,
            ..zeroed
        }
    }
}

fn static_position(
    parent: &Style,
    child: &Style,
    horizontal: bool,
    available: f64,
    size: f64,
    margins: Edges,
) -> f64 {
    let free = available - size - sum(margins, horizontal);
    let main_axis = is_row(parent) == horizontal;
    if parent.display == Display::Block {
        return start_edge(margins, horizontal, false);
    }
    let (mut start, reverse) = if main_axis {
        (
            distribution(Distribute::from_justify(parent.justify_content), free, 1).0,
            is_reverse(parent),
        )
    } else {
        let start = match alignment(parent, child) {
            Align::FlexEnd | Align::Baseline => free,
            Align::Center => free / 2.0,
            _ => 0.0,
        };
        (start, parent.wrap == FlexWrap::WrapReverse)
    };
    start += start_edge(margins, horizontal, reverse);
    if reverse {
        available - start - size
    } else {
        start
    }
}

fn axis(exact: Option<f64>, limit: Option<f64>, extra: f64) -> MeasureAxis {
    match (exact, limit) {
        (Some(exact), _) => MeasureAxis::new(MeasureMode::Exactly, (exact - extra).max(0.0)),
        (None, Some(limit)) => MeasureAxis::new(MeasureMode::AtMost, (limit - extra).max(0.0)),
        (None, None) => MeasureAxis::new(MeasureMode::Undefined, 0.0),
    }
}

fn constrain(value: f64, axis: MeasureAxis) -> f64 {
    match axis.mode {
        MeasureMode::Exactly => axis.size,
        MeasureMode::AtMost => f64::min(value, axis.size),
        MeasureMode::Undefined | MeasureMode::MinContent => value,
    }
}

fn dimension(length: Length, reference: Option<f64>, extra: f64, style: &Style) -> Option<f64> {
    let value = length.resolve(reference)?;
    let content_box = if style.box_sizing == BoxSizing::ContentBox {
        extra
    } else {
        0.0
    };
    Some(f64::max(extra, value + content_box))
}

fn clamp_dimension(
    value: f64,
    style: &Style,
    row: bool,
    reference: Option<f64>,
    extra: f64,
) -> f64 {
    let minimum = dimension(
        if row {
            style.min_width
        } else {
            style.min_height
        },
        reference,
        extra,
        style,
    )
    .unwrap_or(extra);
    let maximum = dimension(
        if row {
            style.max_width
        } else {
            style.max_height
        },
        reference,
        extra,
        style,
    )
    .unwrap_or(INFINITY);
    f64::max(minimum, f64::min(value, maximum))
}

fn transfer(
    size: f64,
    from_extra: f64,
    to_extra: f64,
    ratio: f64,
    from_width: bool,
    sizing: BoxSizing,
) -> f64 {
    let content_box = sizing == BoxSizing::ContentBox;
    let input = if content_box {
        (size - from_extra).max(0.0)
    } else {
        size
    };
    let output = if from_width {
        input / ratio
    } else {
        input * ratio
    };
    f64::max(to_extra, output + if content_box { to_extra } else { 0.0 })
}

fn is_row(style: &Style) -> bool {
    matches!(
        style.direction,
        FlexDirection::Row | FlexDirection::RowReverse
    )
}

fn is_reverse(style: &Style) -> bool {
    matches!(
        style.direction,
        FlexDirection::RowReverse | FlexDirection::ColumnReverse
    )
}

fn main(layout: &LayoutBox, row: bool) -> f64 {
    if row {
        layout.bounds.width
    } else {
        layout.bounds.height
    }
}

fn cross(layout: &LayoutBox, row: bool) -> f64 {
    if row {
        layout.bounds.height
    } else {
        layout.bounds.width
    }
}

fn sum(edges: Edges, row: bool) -> f64 {
    if row {
        edges.horizontal()
    } else {
        edges.vertical()
    }
}

fn extra_of(style: &Style, row: bool, cb_width: Option<f64>) -> f64 {
    sum(style.padding.resolve(cb_width), row) + sum(style.border, row)
}

fn alignment(parent: &Style, child: &Style) -> Align {
    if child.align_self == Align::Auto {
        parent.align_items
    } else {
        child.align_self
    }
}

fn start_edge(edges: Edges, row: bool, reverse: bool) -> f64 {
    match (row, reverse) {
        (true, false) => edges.left,
        (true, true) => edges.right,
        (false, false) => edges.top,
        (false, true) => edges.bottom,
    }
}

fn end_edge(edges: Edges, row: bool, reverse: bool) -> f64 {
    start_edge(edges, row, !reverse)
}

fn set_end(edges: Edges, row: bool, reverse: bool, value: f64) -> Edges {
    match (row, reverse) {
        (true, false) => Edges {
            right: value,
            ..edges
        },
        (true, true) => Edges {
            left: value,
            ..edges
        },
        (false, false) => Edges {
            bottom: value,
            ..edges
        },
        (false, true) => Edges {
            top: value,
            ..edges
        },
    }
}

fn auto_count(edges: &EdgeLengths, row: bool) -> usize {
    let (start, end) = if row {
        (edges.left, edges.right)
    } else {
        (edges.top, edges.bottom)
    };
    usize::from(start.is_auto()) + usize::from(end.is_auto())
}

fn has_auto_margins(edges: &EdgeLengths, row: bool) -> bool {
    auto_count(edges, row) > 0
}

fn auto_margins(used: Edges, specified: &EdgeLengths, row: bool, value: f64) -> Edges {
    if row {
        Edges {
            left: if specified.left.is_auto() {
                value
            } else {
                used.left
            },
            right: if specified.right.is_auto() {
                value
            } else {
                used.right
            },
            ..used
        }
    } else {
        Edges {
            top: if specified.top.is_auto() {
                value
            } else {
                used.top
            },
            bottom: if specified.bottom.is_auto() {
                value
            } else {
                used.bottom
            },
            ..used
        }
    }
}
