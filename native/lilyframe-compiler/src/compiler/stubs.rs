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




pub fn toggle_kind(ty: &str) -> Option<Control> {
    match ty {
        "checkbox" => Some(Control::Checkbox),
        "radio" => Some(Control::Radio),
        _ => None,
    }
}



impl Compilation {
    pub(super) fn kept(&mut self, element: ElementId) -> Option<NodeId> {
        None
    }
    pub(super) fn recomputed(&mut self, element: ElementId, now: &Computed) {

    }
}
