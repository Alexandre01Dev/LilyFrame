//! The accessibility tree: what a host hands to the platform (UI Automation, NSAccessibility, AT-SPI) for the
//! committed document.
//!
//! The tree holds the nodes that mean something to assistive technologies: the root, every node with a role, every
//! node that takes focus, and every text leaf (as static text). Generic containers are left out and their children
//! attached to the nearest node that is in; `display: none` and `HIDDEN` subtrees are left out whole, and so are the
//! descendants of roles whose children are presentational in ARIA (button, check box, radio, switch, image, slider,
//! progress bar, tab): they only give their parent its name.
//!
//! A node's name is its label when it has one, a text leaf's string, or, for roles named from their content
//! (button, check box, radio, switch, link, heading, tab, menu item, list item, text), the names of its descendants
//! in tree order (a labelled descendant gives its label, a text leaf its string). White space is collapsed into
//! single spaces and trimmed. States are the node's accessibility states plus whether it takes focus and is focused.
//! Entries come in tree (pre)order, each naming its parent's entry; bounds are border boxes in scene coordinates,
//! where they are drawn (moved by the scroll offsets of the boxes they are in, document ABI 18).
#![forbid(unsafe_code)]

use super::paint::PaintRect;
use super::{NodeId, Role, Style, UiDocument, access};
use crate::flex::Display;
use crate::layout::MAX_DEPTH;

/// State bits of an exported node beyond [`access`]'s.
pub mod access_states {
    /// The node takes focus.
    pub const FOCUSABLE: u32 = 1 << 16;
    /// The node is focused.
    pub const FOCUSED: u32 = 1 << 17;
}

/// One node of the accessibility tree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccessNode {
    pub node: NodeId,
    /// The parent's entry, `None` for the root.
    pub parent: Option<u32>,
    /// Depth in the exported tree (the root is 0).
    pub depth: u32,
    /// The role; a text leaf without one is [`Role::Text`].
    pub role: Role,
    /// [`access`] bits and [`access_states`].
    pub states: u32,
    /// The name: `name_length` bytes of UTF-8 from `name_start` in the names.
    pub name_start: u32,
    pub name_length: u32,
    /// The border box.
    pub bounds: PaintRect,
}

/// Receives the tree: name bytes, then the node they name.
pub trait AccessSink {
    fn name(&mut self, piece: &str);
    fn node(&mut self, node: AccessNode);
}

/// What an accessibility tree holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccessCounts {
    pub nodes: usize,
    pub name_bytes: usize,
    /// The focused node's entry, when it is in the tree.
    pub focused: Option<usize>,
}

/// A whole tree, for Rust callers and tests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessTree {
    pub nodes: Vec<AccessNode>,
    pub names: String,
}

impl AccessTree {
    pub fn name_of(&self, node: &AccessNode) -> &str {
        &self.names[node.name_start as usize..(node.name_start + node.name_length) as usize]
    }
}

impl AccessSink for AccessTree {
    fn name(&mut self, piece: &str) {
        self.names.push_str(piece);
    }

    fn node(&mut self, node: AccessNode) {
        self.nodes.push(node);
    }
}

/// Roles whose children are presentational: not exported, they only name their parent.
fn presentational_children(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::Checkbox
            | Role::Radio
            | Role::Switch
            | Role::Image
            | Role::Slider
            | Role::ProgressBar
            | Role::Tab
    )
}

/// Roles named from their content when they have no label.
fn named_from_content(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::Checkbox
            | Role::Radio
            | Role::Switch
            | Role::Link
            | Role::Heading
            | Role::Tab
            | Role::MenuItem
            | Role::ListItem
            | Role::Text
    )
}

/// A subtree the tree leaves out whole.
fn excluded(style: &Style) -> bool {
    style.layout.display == Display::None || style.access & access::HIDDEN != 0
}

/// Writes a name, collapsing white space into single spaces and trimming it, and counts its bytes.
struct Name<'a, S: AccessSink> {
    sink: &'a mut S,
    bytes: usize,
    started: bool,
}

impl<S: AccessSink> Name<'_, S> {
    fn add(&mut self, source: &str) {
        for word in source
            .split(char::is_whitespace)
            .filter(|word| !word.is_empty())
        {
            if self.started {
                self.sink.name(" ");
                self.bytes += 1;
            }
            self.sink.name(word);
            self.bytes += word.len();
            self.started = true;
        }
    }
}

#[derive(Clone, Copy)]
struct Frame {
    /// The entry of this node, or of its nearest exported ancestor.
    entry: Option<u32>,
    /// The exported depth of that entry.
    depth: u32,
    /// Children are not exported (presentational).
    closed: bool,
}

const NO_FRAME: Frame = Frame {
    entry: None,
    depth: 0,
    closed: false,
};

impl UiDocument {
    /// Write the committed document's accessibility tree into `sink`, allocating nothing, and count it.
    pub fn accessibility(&self, sink: &mut impl AccessSink) -> AccessCounts {
        let mut counts = AccessCounts::default();
        let Some(root) = self.root else {
            return counts;
        };
        let focused = self.focused();
        let mut frames = [NO_FRAME; MAX_DEPTH as usize + 1];
        let mut depth = 0usize;
        let mut current = root;
        let mut budget = self.live_count;
        while let Some(node) = self.slots.get(current as usize).and_then(|slot| slot.node) {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let style = &self.styles[current as usize];
            let parent = if depth == 0 {
                NO_FRAME
            } else {
                frames[depth - 1]
            };
            let mut frame = Frame {
                closed: parent.closed,
                ..parent
            };
            let skipped = parent.closed || excluded(style);
            if !skipped {
                let leaf_text = style.text.is_some() && style.role == Role::None;
                let included = depth == 0
                    || style.role != Role::None
                    || style.focus.is_some()
                    || style.text.is_some();
                if included {
                    let id = self.id_of_slot_access(current);
                    let role = if leaf_text { Role::Text } else { style.role };
                    let name_start = counts.name_bytes;
                    let mut name = Name {
                        sink: &mut *sink,
                        bytes: 0,
                        started: false,
                    };
                    self.name_into(current, role, &mut name);
                    let name_length = name.bytes;
                    counts.name_bytes += name_length;
                    let mut states = style.access & access::ALL;
                    if self.takes_focus(id) {
                        states |= access_states::FOCUSABLE;
                    }
                    if focused == Some(id) {
                        states |= access_states::FOCUSED;
                        counts.focused = Some(counts.nodes);
                    }
                    let rect = node.rect.unwrap_or(super::Rect::EMPTY);
                    // Where it is drawn: its scrolling ancestors move it.
                    let (scrolled_x, scrolled_y) = self.scrolled_by(id.slot);
                    let entry = saturate(counts.nodes);
                    sink.node(AccessNode {
                        node: id,
                        parent: parent.entry,
                        depth: if parent.entry.is_some() {
                            parent.depth + 1
                        } else {
                            0
                        },
                        role,
                        states,
                        name_start: saturate(name_start),
                        name_length: saturate(name_length),
                        bounds: PaintRect {
                            x: rect.x - scrolled_x,
                            y: rect.y - scrolled_y,
                            width: rect.width,
                            height: rect.height,
                        },
                    });
                    counts.nodes += 1;
                    frame.entry = Some(entry);
                    frame.depth = if parent.entry.is_some() {
                        parent.depth + 1
                    } else {
                        0
                    };
                    frame.closed = presentational_children(role);
                }
            } else {
                frame.closed = true;
            }
            frames[depth] = frame;
            if let Some(child) = node.first_child
                && !frame.closed
                && depth + 1 < frames.len()
            {
                depth += 1;
                current = child;
                continue;
            }
            // Leave this node and every ancestor without a next sibling.
            loop {
                if depth == 0 {
                    return counts;
                }
                let left = self.slots[current as usize].node;
                if let Some(sibling) = left.and_then(|node| node.next_sibling) {
                    current = sibling;
                    break;
                }
                depth -= 1;
                match left.and_then(|node| node.parent) {
                    Some(parent) => current = parent,
                    None => return counts,
                }
            }
        }
        counts
    }

    /// The whole tree in vectors: [`Self::accessibility`] into an [`AccessTree`].
    pub fn accessibility_tree(&self) -> AccessTree {
        let mut tree = AccessTree::default();
        self.accessibility(&mut tree);
        tree
    }

    fn id_of_slot_access(&self, slot: u32) -> NodeId {
        NodeId {
            epoch: self.epoch,
            slot,
            generation: self.slots[slot as usize].generation,
        }
    }

    /// A node's name: its label, a text leaf's string, or its content for a role named from it.
    fn name_into<S: AccessSink>(&self, slot: u32, role: Role, name: &mut Name<'_, S>) {
        let style = &self.styles[slot as usize];
        if style.label.is_some_and(|label| label.length > 0) {
            name.add(&self.labels[slot as usize]);
            return;
        }
        if style.text.is_some() {
            name.add(&self.texts[slot as usize]);
            return;
        }
        if !named_from_content(role) {
            return;
        }
        // The descendants in tree order: a labelled one gives its label, a text leaf its string.
        let Some(first) = self.slots[slot as usize]
            .node
            .and_then(|node| node.first_child)
        else {
            return;
        };
        let mut current = first;
        let mut budget = self.live_count;
        loop {
            if budget == 0 {
                return;
            }
            budget -= 1;
            let Some(node) = self.slots[current as usize].node else {
                return;
            };
            let style = &self.styles[current as usize];
            let mut descend = false;
            if !excluded(style) {
                if style.label.is_some_and(|label| label.length > 0) {
                    name.add(&self.labels[current as usize]);
                } else if style.text.is_some() {
                    name.add(&self.texts[current as usize]);
                } else {
                    descend = true;
                }
            }
            if descend && let Some(child) = node.first_child {
                current = child;
                continue;
            }
            // Next in the subtree: a sibling, or a climb that stops at the named node.
            let mut cursor = current;
            loop {
                let Some(at) = self.slots[cursor as usize].node else {
                    return;
                };
                if let Some(sibling) = at.next_sibling {
                    current = sibling;
                    break;
                }
                match at.parent {
                    Some(parent) if parent != slot => cursor = parent,
                    _ => return,
                }
            }
        }
    }
}

fn saturate(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
