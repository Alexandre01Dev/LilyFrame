//! What the tests of the bundle's records share: a node found by its name in a compiled page, and one property of a
//! node's record. Included by `#[path]`.
#![allow(dead_code)]

use lilyframe_compiler::compiler::CompiledPage;
use lilyframe_compiler::node::{Node, NodeId};

/// The node named `name` (its element's id), or a panic.
pub fn named(p: &CompiledPage, name: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

pub fn node<'a>(p: &'a CompiledPage, name: &str) -> &'a Node {
    &p.tree[named(p, name)]
}

/// The payload of the property `tag` in a node's record (its count, then tag, length and payload each), if it has one.
pub fn prop_of(record: &[u8], tag: u16) -> Option<Vec<u8>> {
    let count = u16::from_le_bytes([record[0], record[1]]) as usize;
    let mut at = 2;
    for _ in 0..count {
        let t = u16::from_le_bytes([record[at], record[at + 1]]);
        let length = i32::from_le_bytes(record[at + 2..at + 6].try_into().unwrap()) as usize;
        if t == tag {
            return Some(record[at + 6..at + 6 + length].to_vec());
        }
        at += 6 + length;
    }
    None
}
