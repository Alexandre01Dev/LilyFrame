//! The whole tree of the committed document, as an inspector shows it.
//!
//! Unlike the accessibility tree, nothing is left out: every live node comes, in tree (pre)order, each naming its
//! parent's entry, `display: none` and `display: contents` nodes among them (their styles say what they are). A node
//! gives its role, whether it is a text leaf, and its strings: a text leaf's text and a node's label, as the host sent
//! them, appended to one buffer.
#![forbid(unsafe_code)]

use super::{NodeId, UiDocument};
use crate::layout::MAX_DEPTH;

/// What a [`TreeNode`] is, beyond its role.
pub mod tree_flags {
    /// A text leaf: `text_start` and `text_length` name its string.
    pub const TEXT: u32 = 1 << 0;
    /// It has a label: `label_start` and `label_length` name it.
    pub const LABEL: u32 = 1 << 1;
}

/// One node of the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeNode {
    pub node: NodeId,
    /// The parent's entry, `None` for the root.
    pub parent: Option<u32>,
    /// The root is 0.
    pub depth: u32,
    /// Its role (`Role as u32`), [`super::Role::None`] for none.
    pub role: u32,
    /// [`tree_flags`].
    pub flags: u32,
    /// A text leaf's string, in bytes of the strings written so far (0, 0 for none).
    pub text_start: u32,
    pub text_length: u32,
    /// Its label, likewise.
    pub label_start: u32,
    pub label_length: u32,
}

/// Receives the tree: the strings, then the node that names them.
pub trait TreeSink {
    fn text(&mut self, piece: &str);
    fn node(&mut self, node: TreeNode);
}

/// What the tree holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreeCounts {
    pub nodes: usize,
    pub text_bytes: usize,
}

/// The tree in vectors ([`UiDocument::tree`] into one).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentTree {
    pub nodes: Vec<TreeNode>,
    pub text: String,
}

impl DocumentTree {
    /// A node's text leaf string (empty for none).
    pub fn text_of(&self, node: &TreeNode) -> &str {
        self.text
            .get(node.text_start as usize..(node.text_start + node.text_length) as usize)
            .unwrap_or("")
    }

    /// A node's label (empty for none).
    pub fn label_of(&self, node: &TreeNode) -> &str {
        self.text
            .get(node.label_start as usize..(node.label_start + node.label_length) as usize)
            .unwrap_or("")
    }
}

impl TreeSink for DocumentTree {
    fn text(&mut self, piece: &str) {
        self.text.push_str(piece);
    }

    fn node(&mut self, node: TreeNode) {
        self.nodes.push(node);
    }
}

/// Lengths and offsets as the ABI carries them: a document's strings are far below 4 GiB, but never wrap.
fn saturate(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl UiDocument {
    /// Write the committed document's whole tree into `sink`, allocating nothing, and count it.
    pub fn tree(&self, sink: &mut impl TreeSink) -> TreeCounts {
        let mut counts = TreeCounts::default();
        let Some(root) = self.root else {
            return counts;
        };
        // The entry of the node at each depth of the path being walked.
        let mut entries = [0u32; MAX_DEPTH as usize + 1];
        let mut depth = 0usize;
        let mut current = root;
        // A document's links are its own, but the walk never runs longer than it has nodes.
        let mut budget = self.live_count;
        while let Some(node) = self.slots.get(current as usize).and_then(|slot| slot.node) {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let style = &self.styles[current as usize];
            let mut flags = 0;
            let (mut text_start, mut text_length) = (0, 0);
            if style.text.is_some() {
                let text = &self.texts[current as usize];
                flags |= tree_flags::TEXT;
                text_start = saturate(counts.text_bytes);
                text_length = saturate(text.len());
                sink.text(text);
                counts.text_bytes += text.len();
            }
            let (mut label_start, mut label_length) = (0, 0);
            if style.label.is_some() {
                let label = &self.labels[current as usize];
                flags |= tree_flags::LABEL;
                label_start = saturate(counts.text_bytes);
                label_length = saturate(label.len());
                sink.text(label);
                counts.text_bytes += label.len();
            }
            let entry = saturate(counts.nodes);
            sink.node(TreeNode {
                node: NodeId {
                    epoch: self.epoch,
                    slot: current,
                    generation: self.slots[current as usize].generation,
                },
                parent: (depth > 0).then(|| entries[depth - 1]),
                depth: depth as u32,
                role: style.role as u32,
                flags,
                text_start,
                text_length,
                label_start,
                label_length,
            });
            counts.nodes += 1;
            entries[depth] = entry;
            if let Some(child) = node.first_child
                && depth + 1 < entries.len()
            {
                depth += 1;
                current = child;
                continue;
            }
            let Some(next) = self.after_subtree(current, &mut depth) else {
                return counts;
            };
            current = next;
        }
        counts
    }

    /// The node after `current`'s subtree in the walk (at `depth`, updated): leaving it and every ancestor without a
    /// next sibling, the next sibling of the first that has one; none past the root.
    pub(super) fn after_subtree(&self, mut current: u32, depth: &mut usize) -> Option<u32> {
        loop {
            if *depth == 0 {
                return None;
            }
            let left = self.slots[current as usize].node;
            if let Some(sibling) = left.and_then(|node| node.next_sibling) {
                return Some(sibling);
            }
            *depth -= 1;
            current = left.and_then(|node| node.parent)?;
        }
    }

    /// The whole tree in vectors: [`Self::tree`] into a [`DocumentTree`].
    pub fn document_tree(&self) -> DocumentTree {
        let mut tree = DocumentTree::default();
        self.tree(&mut tree);
        tree
    }
}

#[cfg(test)]
mod tests;
