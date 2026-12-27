//! A custom property an element changes that nothing under it reads. Every element under it inherits the value, and was
//! built again for it: a gradient of the page's own background moved by a variable (`body { --from: 12% }`, a script's or a
//! transition's) built the 280 elements of a page again, 7 ms each time. They keep their boxes; the value goes to those
//! whose computed values are kept, where a script may ask for it.

use super::Compilation;
use crate::computed::{Computed, CustomProperties};
use crate::html::ElementId;
use std::collections::HashMap;
use std::rc::Rc;

/// The layers past which a chain is folded (`CustomProperties::base`), its values copied where they are not found again.
const FOLDED: u16 = 15;

impl Compilation {
    /// Whether what an element's custom properties were (`was`) and are now (`is`) makes no difference to what is under it:
    /// those that differ are read by no rule that may be for an element there, by no keyframe or function, and by no style
    /// or attribute written there. What is under it is then given them.
    pub(super) fn custom_unread(&mut self, element: ElementId, was: &Rc<CustomProperties>, is: &Rc<CustomProperties>) -> bool {
        let Some(names) = is.changed_since(was) else { return false };
        // (A shadow tree's elements inherit across it; a `style()` query asks without naming in a declaration; a transition
        // of a registered property starts where its value comes.)
        if self.cascade.asks_styles() || !self.cascade.trees.hosts.is_empty() || self.registered_was.keys().any(|(e, _)| *e != element) {
            return false;
        }
        let readers: Vec<_> = names.iter().map(|name| self.cascade.readers_of(name)).collect();
        if readers.iter().any(|r| r.all) {
            return false;
        }
        let under = self.dom.descendants_and_self(element);
        for &e in under.iter().skip(1) {
            let x = &self.dom[e];
            if x.is_text() {
                continue;
            }
            // (In a drawing, any attribute may hold a `var()`.)
            let written = |value: &str| value.contains("--") && names.iter().any(|name| value.contains(&**name));
            let own = if self.node_of.contains_key(&e) && x.tag != "svg" { x.attr("style").is_some_and(written) } else { x.attributes.iter().any(|(_, v)| written(v)) };
            if own || readers.iter().any(|r| r.may_match(x)) || self.computed.get(&e).is_some_and(|c| c.custom.is_deep(FOLDED)) {
                return false;
            }
        }
        // (Elements alike share their values: so do they still.)
        let mut layers = HashMap::from([(Rc::as_ptr(was), is.clone())]);
        let mut made: HashMap<*const Computed, Rc<Computed>> = HashMap::new();
        let mut held = Vec::new();
        for &e in under.iter().skip(1) {
            let Some(kept) = self.computed.get_mut(&e) else { continue };
            let now = made.entry(Rc::as_ptr(kept)).or_insert_with(|| {
                let custom = kept.custom.over_another(&mut layers);
                if Rc::ptr_eq(&custom, &kept.custom) { kept.clone() } else { Rc::new(Computed { custom, ..Computed::clone(kept) }) }
            });
            if !Rc::ptr_eq(now, kept) {
                // (The one it was stays until all are made: another at its address would be taken for it.)
                held.push(std::mem::replace(kept, now.clone()));
            }
        }
        true
    }
}
