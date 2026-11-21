#![forbid(unsafe_code)]

pub const ROOT: u32 = u32::MAX;
pub const ROW: u32 = 0;
pub const COLUMN: u32 = 1;
pub const MAX_NODES: usize = 10_000;
pub const MAX_DEPTH: u32 = 128;
pub const MAX_COORDINATE: f64 = 1_000_000_000.0;

/// The ABI input representation. Integer tags allow validating every bit pattern safely.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct UiNode {
    pub parent_index: u32,
    pub direction: u32,
    pub width: f64,
    pub height: f64,
    pub padding: f64,
    pub gap: f64,
    pub rgba: u32,
    pub reserved: u32,
}

/// A fixed border box in scene coordinates, in input/painter order.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rgba: u32,
    pub node_index: u32,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutError {
    InvalidCount = 2,
    InvalidTree = 3,
    InvalidNode = 4,
    DepthLimit = 5,
    GeometryLimit = 6,
    AllocationFailed = 9,
}

#[derive(Debug)]
struct Placement {
    rect: UiRect,
    depth: u32,
    // Absolute main-axis end of the last direct child; None means no gap yet.
    last_child_end: Option<f64>,
}

/// Owned result with one temporary allocation shared by the rects and placement scratch space.
#[derive(Debug)]
pub struct Scene(Vec<Placement>);

impl Scene {
    pub fn rects(&self) -> impl ExactSizeIterator<Item = &UiRect> {
        self.0.iter().map(|placement| &placement.rect)
    }
}

/// Layout a single parent-before-child tree in linear time and memory, without recursion.
/// Fixed child boxes must fit inside the parent's padded content box. No partial scene is returned.
pub fn layout(nodes: &[UiNode]) -> Result<Scene, LayoutError> {
    if !(1..=MAX_NODES).contains(&nodes.len()) {
        return Err(LayoutError::InvalidCount);
    }

    let mut placed: Vec<Placement> = Vec::with_capacity(nodes.len());
    layout_into(nodes, &mut placed)?;
    Ok(Scene(placed))
}

/// Private scratch, not a retained tree. No caller buffer is retained.
#[derive(Default)]
pub(crate) struct Workspace {
    placed: Vec<Placement>,
}

impl Workspace {
    pub(crate) fn reserve(&mut self, count: usize) -> Result<(), LayoutError> {
        if count > MAX_NODES {
            return Err(LayoutError::InvalidCount);
        }
        self.placed.clear();
        self.placed
            .try_reserve(count)
            .map_err(|_| LayoutError::AllocationFailed)
    }

    pub(crate) fn layout(&mut self, nodes: &[UiNode]) -> Result<(), LayoutError> {
        if !(1..=MAX_NODES).contains(&nodes.len()) {
            return Err(LayoutError::InvalidCount);
        }
        self.reserve(nodes.len())?;
        layout_into(nodes, &mut self.placed)
    }

    pub(crate) fn rects(&self) -> impl ExactSizeIterator<Item = &UiRect> {
        self.placed.iter().map(|placement| &placement.rect)
    }
}

fn layout_into(nodes: &[UiNode], placed: &mut Vec<Placement>) -> Result<(), LayoutError> {
    for (index, node) in nodes.iter().enumerate() {
        let parent = node.parent_index as usize;
        if (index == 0 && node.parent_index != ROOT) || (index != 0 && parent >= index) {
            return Err(LayoutError::InvalidTree);
        }
        validate_node(node)?;

        let (x, y, depth) = if index == 0 {
            (0.0, 0.0, 1)
        } else {
            let style = &nodes[parent];
            let state = &mut placed[parent];
            let depth = state.depth + 1;
            if depth > MAX_DEPTH {
                return Err(LayoutError::DepthLimit);
            }
            let (x, y, end) = place_child(
                &state.rect,
                style,
                state.last_child_end,
                node.width,
                node.height,
            )?;
            state.last_child_end = Some(end);
            (x, y, depth)
        };

        check_box(x, y, node.width, node.height)?;
        placed.push(Placement {
            rect: UiRect {
                x,
                y,
                width: node.width,
                height: node.height,
                rgba: node.rgba,
                node_index: index as u32,
            },
            depth,
            last_child_end: None,
        });
    }
    Ok(())
}

/// Place one fixed child box after its previous sibling (whose main-axis end is `previous_end`)
/// inside `parent`'s padded content box. Returns the child's origin and its own main-axis end.
///
/// This is the single placement rule: the stateless layout and the retained incremental layout
/// both call it, so they produce bit-identical boxes from identical inputs.
pub(crate) fn place_child(
    parent: &UiRect,
    style: &UiNode,
    previous_end: Option<f64>,
    width: f64,
    height: f64,
) -> Result<(f64, f64, f64), LayoutError> {
    let mut x = parent.x + style.padding;
    let mut y = parent.y + style.padding;
    let is_row = style.direction == ROW;
    if let Some(end) = previous_end {
        if is_row {
            x = end + style.gap;
        } else {
            y = end + style.gap;
        }
    }
    let right = x + width;
    let bottom = y + height;
    // Right/bottom are calculated from the same rounded scene coordinates returned to callers.
    if right > (parent.x + parent.width) - style.padding
        || bottom > (parent.y + parent.height) - style.padding
    {
        return Err(LayoutError::GeometryLimit);
    }
    Ok((x, y, if is_row { right } else { bottom }))
}

/// Reject boxes beyond the coordinate range or collapsed by rounding.
pub(crate) fn check_box(x: f64, y: f64, width: f64, height: f64) -> Result<(), LayoutError> {
    let right = x + width;
    let bottom = y + height;
    if right > MAX_COORDINATE || bottom > MAX_COORDINATE || right <= x || bottom <= y {
        return Err(LayoutError::GeometryLimit);
    }
    Ok(())
}

pub(crate) fn validate_node(node: &UiNode) -> Result<(), LayoutError> {
    // Range predicates also reject NaN/Inf; addition of accepted inputs cannot overflow f64.
    if !matches!(node.direction, ROW | COLUMN)
        || node.reserved != 0
        || !(node.width > 0.0 && node.width <= MAX_COORDINATE)
        || !(node.height > 0.0 && node.height <= MAX_COORDINATE)
        || !(0.0..=MAX_COORDINATE).contains(&node.padding)
        || !(0.0..=MAX_COORDINATE).contains(&node.gap)
    {
        return Err(LayoutError::InvalidNode);
    }
    if node.padding + node.padding > node.width.min(node.height) {
        return Err(LayoutError::GeometryLimit);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
