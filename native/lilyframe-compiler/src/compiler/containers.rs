//! Query containers as laid out (CSS Conditional 5 §2). A page is styled before any layout, what a container holds for
//! the size its styles alone give it (`Compilation::query_box`). Its host then says the sizes they were laid out at:
//! what one of another size holds is styled again, and laid out again, until each has the size it was styled for.

use super::{Compilation, CompiledPage};
use crate::cascade::ContainerBox;
use crate::html::ElementId;
use crate::node::NodeId;
use crate::ui::UiContain;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// How many times what containers hold may be styled again in one layout: past them, the last styles stay.
pub const CONTAINER_ROUNDS: u8 = 8;

/// A container as the layouts before found it.
#[derive(Debug, Default)]
pub(crate) struct Measured {
    /// The content box it was laid out at, what it holds is styled for; None while its styles give it (`query_box`).
    size: Option<(f64, f64)>,
    /// No layout before this one measured it: what it holds was in no layout to move from.
    first: bool,
    /// The sizes it went through in one layout.
    tried: Vec<(f64, f64)>,
    /// It took every round of a layout: none of the sizes it went through styles again what it holds.
    unsettled: bool,
}

/// Sizes a layout's rounding makes of one another.
fn alike(a: (f64, f64), b: (f64, f64), both: bool) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1.0 / 64.0 || a.is_nan() && b.is_nan();
    near(a.0, b.0) && (!both || near(a.1, b.1))
}

impl Compilation {
    /// An element computed, a container of this size or none: in a pass, what it holds is built again when it asks it
    /// something that is otherwise now.
    pub(super) fn container_computed(&mut self, element: ElementId, now: Option<ContainerBox>) {
        let (before, now) = match now {
            Some(now) => (self.cascade.containers.insert(element, now.clone()), Some(now)),
            None => (self.cascade.containers.remove(&element), None),
        };
        if now.is_none() {
            self.measured.remove(&element);
        }
        let Some((units_restyled, mut read)) = self.pass.as_ref().map(|p| (p.units_restyled, p.queries_read)) else { return };
        let otherwise = match (&before, &now) {
            (None, None) => false,
            (Some(b), Some(n)) if (b.kind, &b.names) == (n.kind, &n.names) => {
                let resized = !alike((b.width, b.height), (n.width, n.height), n.kind == 2);
                let restyled = match (&b.custom, &n.custom) {
                    (Some(b), Some(n)) => !Rc::ptr_eq(b, n),
                    _ => b.custom.is_some() != n.custom.is_some(),
                };
                resized && !units_restyled || (resized || restyled || b.font_size != n.font_size) && self.cascade.container_flips(b, n, &mut read)
            }
            _ => true,
        };
        let pass = self.pass.as_mut().unwrap();
        pass.queries_read = read;
        if otherwise {
            pass.contained.insert(element);
        }
    }

    /// A container's content box: as it was laid out, or as its styles give it (`by_styles`) while no layout said another.
    pub(super) fn container_size(&self, element: ElementId, by_styles: (f64, f64)) -> (f64, f64) {
        match self.measured.get(&element).and_then(|m| m.size) {
            Some((width, height)) => (width, if height.is_nan() { by_styles.1 } else { height }),
            None => by_styles,
        }
    }

    /// The sizes containers were laid out at (`sizes`: the node, its content box's width and height), at the `round`th
    /// layout from 0 that `CONTAINER_ROUNDS` bounds. Whether some of another size than what they hold is styled for are
    /// measured for the first time, and whether others are (`restyle_contained`).
    fn measure_containers(&mut self, sizes: &[(NodeId, f64, f64)], round: u8) -> [bool; 2] {
        self.moved_containers = Default::default();
        // (Cards alike go from one size to another together: their conditions are asked once.)
        type Asked = (Option<Rc<[String]>>, [u64; 5]);
        let (mut asked, mut read): (HashMap<Asked, bool>, usize) = Default::default();
        for &(node, width, height) in sizes {
            let Some(element) = self.element_of.get(&node) else { continue };
            let Some(styled) = self.cascade.containers.get(&element).filter(|b| b.kind != 0) else { continue };
            let both = styled.kind == 2;
            let size = (width, if both { height } else { f64::NAN });
            let known = self.measured.contains_key(&element);
            let measured = self.measured.entry(element).or_default();
            if round == 0 || !known {
                measured.first = !known;
            }
            let settled = alike(size, (styled.width, styled.height), both);
            if !settled && measured.unsettled && measured.tried.iter().any(|&t| alike(t, size, both)) {
                continue;
            }
            if round == 0 || measured.unsettled {
                measured.tried.clear();
                measured.unsettled = false;
            }
            if settled {
                continue;
            }
            measured.tried.push(size);
            if round >= CONTAINER_ROUNDS {
                measured.unsettled = true;
                continue;
            }
            let after = ContainerBox { width: size.0, height: size.1, ..styled.clone() };
            let key = (styled.names.clone(), [styled.width, styled.height, after.width, after.height, styled.font_size].map(f64::to_bits));
            let flips = *asked.entry(key).or_insert_with(|| self.cascade.container_flips(styled, &after, &mut read));
            measured.size = Some(size);
            self.moved_containers[usize::from(!measured.first)].insert(element, flips);
            self.cascade.containers.insert(element, after);
        }
        [0, 1].map(|i| !self.moved_containers[i].is_empty())
    }

    /// What the containers `measure_containers` found of another size hold, styled again for it: what is sized in their
    /// units and, where an @container condition answers otherwise, what may be under one. Returns how many nodes changed.
    fn restyle_contained(&mut self, first: bool, patched: &mut HashSet<NodeId>) -> usize {
        let moved = std::mem::take(&mut self.moved_containers[usize::from(!first)]);
        if moved.is_empty() {
            return 0;
        }
        let (dom, by_units, own) = (&self.dom, &self.container_units, self.cascade.asks_own_container());
        let contained = |&&element: &&ElementId| {
            let by_units = by_units.contains(&element);
            // (Its pseudo-elements ask it itself.)
            if moved.get(&element).is_some_and(|&flips| flips && own || by_units) {
                return true;
            }
            let mut at = dom[element].parent;
            while let Some(e) = at {
                if moved.get(&e).is_some_and(|&flips| flips || by_units) {
                    return true;
                }
                at = dom[e].parent;
            }
            false
        };
        let restyled: HashSet<ElementId> = self.viewport_elements.iter().filter(contained).copied().collect();
        for &element in &restyled {
            self.cascade.forget_matched(element);
        }
        if restyled.is_empty() { 0 } else { self.rebuild(restyled, patched) }
    }
}

impl CompiledPage {
    /// Whether the page has containers whose size something asks: its host then measures them after each layout.
    pub fn holds_containers(&self) -> bool {
        self.compilation
            .as_ref()
            .is_some_and(|c| !c.cascade.containers.is_empty() && (c.cascade.has_container_queries() || !c.container_units.is_empty()))
    }

    /// The nodes of its containers, those size containment applies to: another is sized by what it holds.
    pub fn containers(&self) -> Vec<NodeId> {
        let Some(c) = self.compilation.as_ref() else { return Vec::new() };
        let nodes = c.cascade.containers.iter().filter(|(_, b)| b.kind != 0).filter_map(|(e, _)| c.node_of.get(e));
        nodes.filter(|&n| self.tree[n].style.contain.has(UiContain::InlineSize)).collect()
    }

    /// The sizes the containers were laid out at (`Compilation::measure_containers`).
    pub fn measure_containers(&mut self, sizes: &[(NodeId, f64, f64)], round: u8) -> [bool; 2] {
        self.with_compilation("containers", |c| c.measure_containers(sizes, round)).unwrap_or_default()
    }

    /// What is styled again for them: that of the containers measured for the first time (`first`), or of the others. How
    /// many nodes changed, and which.
    pub fn restyle_contained(&mut self, first: bool) -> (usize, HashSet<NodeId>) {
        let mut patched = HashSet::new();
        let count = self.with_compilation("containers", |c| c.restyle_contained(first, &mut patched)).unwrap_or(0);
        (count, patched)
    }
}
