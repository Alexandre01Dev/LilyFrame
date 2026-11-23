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

pub fn line_of(style: &str) -> BorderLine {
    todo!("LineOf")
}

pub fn side_of(style: &str, side: char, color: u32) -> BorderSide {
    todo!("SideOf")
}

pub fn toggle_kind(ty: &str) -> Option<Control> {
    todo!("IsToggle")
}

pub fn fade(rgba: u32, opacity: f64) -> u32 {
    todo!("Fade")
}

impl Compilation {
    pub(super) fn kept(&mut self, element: ElementId) -> Option<NodeId> {
        todo!("Kept")
    }
    pub(super) fn recomputed(&mut self, element: ElementId, now: &Computed) {
        todo!("Recomputed")
    }
    pub(crate) fn compute(&mut self, element: ElementId, parent: &Computed, own: &mut HashSet<String>, paint: &mut HashSet<String>) -> Computed {
        todo!("Compute")
    }
    pub(crate) fn finish(&mut self, c: &mut Computed, parent: &Computed, is_root: bool, tag: &str, sink: &mut HashSet<String>, best_effort: bool) -> UiStyle {
        todo!("Finish")
    }
    pub(crate) fn backdrop(&mut self, c: &Computed, paint: &mut HashSet<String>) -> Option<Image> {
        todo!("Backdrop")
    }
    pub(crate) fn finish_paint(&mut self, style: &mut UiStyle, c: &Computed, paint: &mut HashSet<String>, backdrop: bool) {
        todo!("FinishPaint")
    }
    pub(crate) fn natural_size(&self, element: ElementId) -> Option<(f64, f64)> {
        todo!("NaturalSize")
    }
    pub(crate) fn face_of(&self, c: &Computed) -> String {
        todo!("FaceOf")
    }
    pub(crate) fn replaced(&mut self, element: ElementId, style: &mut UiStyle, c: &Computed, paint: &mut HashSet<String>) -> Option<Image> {
        todo!("Replaced")
    }
    pub(crate) fn sides_of(&mut self, c: &Computed, style: &UiStyle, paint: &mut HashSet<String>) -> Option<BorderSides> {
        todo!("SidesOf")
    }
    pub(crate) fn check_text(&mut self, c: &Computed, sink: &mut HashSet<String>) {
        todo!("CheckText")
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
    pub(crate) fn field_text(&mut self, node: NodeId, c: &Computed) -> NodeId {
        todo!("FieldText")
    }
    pub(crate) fn substitute(&self, value: &str, custom: &BTreeMap<String, String>, depth: i32) -> Option<String> {
        todo!("Substitute")
    }
    /// Some(None): currentcolor.
    pub(crate) fn try_color(&self, value: &str) -> Option<Option<u32>> {
        todo!("TryColor")
    }
    pub(crate) fn pixels(&self, value: Option<&str>) -> Option<f64> {
        todo!("Pixels")
    }
}
