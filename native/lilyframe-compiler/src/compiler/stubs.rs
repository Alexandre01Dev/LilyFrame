//! What is not ported yet, so the rest compiles: each moves to its module as it is ported.
#![allow(unused_variables, dead_code)]

use super::Compilation;
use crate::computed::Computed;
use crate::html::ElementId;
use crate::node::{BorderLine, BorderSide, BorderSides, Control, Image, NodeId};
use crate::ui::UiStyle;
use std::collections::{BTreeMap, HashSet};

#[derive(Default)]
pub struct RestylePass;

#[derive(Default)]
pub struct Counters;



pub fn toggle_kind(ty: &str) -> Option<Control> {
    todo!("IsToggle")
}



impl Compilation {
    pub(crate) fn hints(&mut self, element: ElementId) -> Vec<crate::css_parser::Declaration> {
        todo!("Hints")
    }
    pub(crate) fn dimension(&self, value: &str) -> Option<String> {
        todo!("Dimension")
    }
    pub(super) fn kept(&mut self, element: ElementId) -> Option<NodeId> {
        todo!("Kept")
    }
    pub(super) fn recomputed(&mut self, element: ElementId, now: &Computed) {
        todo!("Recomputed")
    }
    pub(crate) fn prune_counters(&mut self, element: ElementId) {
        todo!("PruneCounters")
    }
    pub(crate) fn apply_counters(&mut self, scope: ElementId, c: &Computed) {
        todo!("ApplyCounters")
    }
    pub(crate) fn generated(&mut self, element: ElementId, which: &str, c: &Computed, own: &mut HashSet<String>, paint: &mut HashSet<String>) -> Option<NodeId> {
        todo!("Generated")
    }
    pub(crate) fn content(&mut self, element: ElementId, value: &str, own: &mut HashSet<String>) -> Option<String> {
        todo!("Content")
    }
    pub(crate) fn add_generated_text(&mut self, node: NodeId, text: &str, c: &Computed, own: &mut HashSet<String>) {
        todo!("AddGeneratedText")
    }
    /// Some(None): currentcolor.
    pub(crate) fn pixels(&self, value: Option<&str>) -> Option<i32> {
        todo!("Pixels")
    }
}
