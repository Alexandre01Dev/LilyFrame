//! A compiled page's DOM changed by its scripts (nodes inserted, removed or moved, texts, attributes, style sheets),
//! compiled into its tree as a browser restyles: what a change can reach is built again in the page's states, and the
//! fresh nodes reconciled with the page's own, element by element. A node that corresponds keeps its id and takes the
//! fresh content; a new one is adopted with what is under it; one that no longer corresponds is taken out. What the
//! host is told: the nodes whose content changed, and the tree as it is now (its new and removed nodes are those whose
//! ids appear or disappear). The records are those of the same DOM compiled from scratch (`tests/incremental.rs`).

use super::states::{set_states, RestylePass};
use super::{CompiledPage, Compilation};
use crate::cascade::Cascade;
use crate::html::{ElementId, DOCUMENT};
use crate::node::{Node, NodeId};
use std::collections::{HashMap, HashSet};

/// What scripts changed in a page's DOM since its tree was last compiled (elements by their ids in its DOM).
#[derive(Default, Debug, Clone)]
pub struct DomChanges {
    /// Elements whose children changed: a node inserted, removed or moved in or out, a text child's text.
    pub parents: HashSet<ElementId>,
    /// Elements whose attributes changed (a class, an inline style, a field's value or checkedness…).
    pub attributes: HashSet<ElementId>,
    /// A style sheet changed: a `<style>`'s text, a `<style>` or `<link rel=stylesheet>` added, removed or changed.
    pub sheets: bool,
}

impl DomChanges {
    pub fn is_empty(&self) -> bool {
        self.parents.is_empty() && self.attributes.is_empty() && !self.sheets
    }
}

/// What compiling a change into the tree did.
#[derive(Debug, Default)]
pub struct Restructured {
    /// The nodes (kept, by their ids after any compaction) whose content changed.
    pub patched: HashSet<NodeId>,
    /// When the tree was compacted: each old id's new one (None: taken out).
    pub remap: Option<Vec<Option<NodeId>>>,
    /// Nodes patched and adopted.
    pub count: usize,
}

/// One reconciliation's bookkeeping.
#[derive(Default)]
struct Reconcile {
    /// Each fresh node's node in the tree once reconciled (the old one it corresponds to, or itself when adopted).
    final_of: HashMap<NodeId, NodeId>,
    /// The old nodes given fresh content, with their content before.
    matched: Vec<(NodeId, Node)>,
    /// The roots of the fresh subtrees kept in the tree.
    adopted: Vec<NodeId>,
    /// The roots of the old subtrees taken out.
    removed: Vec<NodeId>,
    failed: Option<&'static str>,
}

/// Two nodes' content alike (their places in the tree aside).
fn same_content(a: &Node, b: &Node) -> bool {
    let (mut a, mut b) = (a.clone(), b.clone());
    (a.parent, a.children, b.parent, b.children) = (None, Vec::new(), None, Vec::new());
    a == b
}

impl Compilation {
    fn in_document(&self, mut e: ElementId) -> bool {
        loop {
            if e == DOCUMENT {
                return true;
            }
            match self.dom[e].parent {
                Some(p) => e = p,
                None => return false,
            }
        }
    }

    /// The nearest element at or above `e` that has a node; None when nothing of it is drawn (the head's elements).
    fn with_node(&self, e: ElementId) -> Option<ElementId> {
        let mut at = Some(e);
        while let Some(x) = at {
            if x == DOCUMENT {
                return None;
            }
            if self.node_of.contains_key(&x) {
                return Some(x);
            }
            at = self.dom[x].parent;
        }
        None
    }

    /// The cascade made again from the DOM's style sheets as they are now (the seed parses only what changed).
    fn reload_sheets(&mut self) {
        let mut cascade = Cascade::new(self.cascade.media(), self.options.load_stylesheet.clone());
        let (inputs, unsupported) = super::sheet_inputs(&self.options, &self.dom);
        cascade.add_all(inputs, self.options.cascade_seed.as_deref());
        super::add_site_faces(&mut self.options, &cascade);
        self.unsupported.extend(unsupported);
        self.cascade = cascade;
        self.state_rules.clear();
        self.conditions_of.clear();
    }

    /// Compiles the DOM's changes into the tree (the DOM changed already). Err (why) when it cannot: the page must then
    /// be compiled again, and its tree may be half changed.
    pub(super) fn restructure(&mut self, changes: &DomChanges) -> Result<Restructured, &'static str> {
        let root = self.root_element.ok_or("no root element")?;
        if !self.in_document(root) || !self.node_of.contains_key(&root) {
            return Err("the root element replaced");
        }
        if changes.sheets {
            self.reload_sheets();
        }
        // The elements to build again from: each changed one's nearest element with a node (none: nothing of it is drawn).
        let mut tops: HashSet<ElementId> = HashSet::new();
        if changes.sheets {
            tops.insert(root);
        } else {
            for &e in changes.parents.iter().chain(&changes.attributes) {
                if e >= self.dom.nodes.len() {
                    return Err("an element the page does not have");
                }
                if !self.in_document(e) {
                    continue;
                }
                if let Some(t) = self.with_node(e) {
                    tops.insert(t);
                }
            }
        }
        // What a rule can reach from them: themselves, their subtrees (descendant and child combinators, inheritance,
        // :nth-child and the like for children), their next siblings' (+ and ~). :has() never matches here.
        let mut region: HashSet<ElementId> = HashSet::new();
        for &t in &tops {
            region.extend(self.dom.descendants_and_self(t));
            for sibling in self.dom.next_elements(t) {
                region.extend(self.dom.descendants_and_self(sibling));
            }
        }
        self.elements_by_id = None;
        for &e in &region {
            self.state_rules.remove(&e);
            self.conditions_of.remove(&e);
            self.cascade.forget(e);
        }
        let restyled: HashSet<ElementId> = region.into_iter().filter(|e| self.node_of.contains_key(e)).collect();
        if restyled.is_empty() {
            return Ok(Restructured::default());
        }
        self.rebuild_reconciling(restyled)
    }

    /// Each element built again from the outermost, its fresh nodes reconciled with the tree's.
    fn rebuild_reconciling(&mut self, restyled: HashSet<ElementId>) -> Result<Restructured, &'static str> {
        set_states(self.page_state);
        let mut ordered: Vec<(Vec<usize>, ElementId)> = restyled.iter().map(|&e| (self.document_path(e), e)).collect();
        ordered.sort();
        self.pass = Some(RestylePass { restyled, ..Default::default() });
        let arena = self.tree.nodes.len();
        let mut st = Reconcile::default();
        for (_, element) in ordered {
            if self.pass.as_ref().unwrap().visited.contains(&element) || !self.node_of.contains_key(&element) {
                continue;
            }
            let is_root = Some(element) == self.root_element;
            let parent = if is_root {
                self.root_parent.clone()
            } else if let Some(p) = self.dom[element].parent.and_then(|p| self.computed.get(&p)) {
                p.clone()
            } else {
                st.failed = Some("an element whose parent's values are not kept");
                break;
            };
            let hidden = self.hidden_elements.contains(&element);
            let fresh = self.build(element, &parent, is_root, hidden, &mut Vec::new());
            let old = self.node_of[&element];
            self.reconcile(old, fresh, &mut st);
            if st.failed.is_some() {
                break;
            }
        }
        let pass = self.pass.take().unwrap();
        set_states((None, None, None, false));
        if let Some(why) = st.failed {
            return Err(why);
        }
        // What is taken out is no element's node any more; what is adopted is its elements' nodes.
        for &o in &st.removed {
            for n in self.tree.descendants_and_self(o) {
                if let Some(e) = self.element_of.remove(&n)
                    && self.node_of.get(&e) == Some(&n)
                {
                    self.node_of.remove(&e);
                    self.computed.remove(&e);
                    self.hidden_elements.remove(&e);
                    self.viewport_elements.remove(&e);
                }
                self.moved_to_viewport.remove(&n);
                self.viewport_inputs.remove(&n);
            }
            self.tree[o].parent = None;
        }
        let mut adopted_count = 0;
        for &f in &st.adopted {
            for n in self.tree.descendants_and_self(f) {
                adopted_count += 1;
                if let Some(&e) = pass.fresh.get(&n) {
                    self.node_of.insert(e, n);
                    self.element_of.insert(n, e);
                }
            }
        }
        // A field's text leaf and a counter's label named fresh nodes: they name the nodes those became.
        let mut touched: Vec<NodeId> = st.matched.iter().map(|(o, _)| *o).collect();
        for &f in &st.adopted {
            touched.extend(self.tree.descendants_and_self(f));
        }
        for n in touched {
            let node = &mut self.tree[n];
            if let Some(field) = node.field.as_deref_mut()
                && let Some(leaf) = field.leaf
                && let Some(&now) = st.final_of.get(&leaf)
            {
                field.leaf = Some(now);
            }
            if let Some(counter) = node.counter.as_deref_mut()
                && let Some(&now) = st.final_of.get(&counter.label)
            {
                counter.label = now;
            }
        }
        let mut patched = HashSet::new();
        for (o, before) in &st.matched {
            if !same_content(before, &self.tree[*o]) {
                patched.insert(*o);
            }
        }
        // The pass's nodes: none adopted, all dropped; otherwise the tree compacted once it carries too many unused.
        let count = patched.len() + adopted_count;
        self.trim();
        let mut remap = None;
        if st.adopted.is_empty() {
            self.tree.nodes.truncate(arena);
        }
        let top = self.top_node();
        let live = self.tree.descendants_and_self(top).len();
        if self.tree.nodes.len() > live + live / 4 + 64 {
            let map = self.compact(top);
            patched = patched.into_iter().filter_map(|n| map[n]).collect();
            remap = Some(map);
        }
        Ok(Restructured { patched, remap, count })
    }

    /// The tree's top node (the viewport's, above the root element's).
    fn top_node(&self) -> NodeId {
        let mut n = self.node_of[&self.root_element.unwrap()];
        while let Some(p) = self.tree[n].parent {
            n = p;
        }
        n
    }

    /// Gives `old` (and what is under it) what `fresh` has: its content, and children reconciled with its own.
    fn reconcile(&mut self, old: NodeId, fresh: NodeId, st: &mut Reconcile) {
        if let Some(&kept) = self.pass.as_ref().unwrap().stand_ins.get(&fresh) {
            if kept != old {
                st.failed = Some("a kept node in another place");
            }
            st.final_of.insert(fresh, old);
            return;
        }
        st.final_of.insert(fresh, old);
        let mut content = self.tree[fresh].clone();
        // The viewport took the html element's or the body's overflow and background: it keeps them, unless they changed
        // (the page is then compiled again, its viewport made again).
        if let Some(&(overflow, rgba)) = self.viewport_inputs.get(&old) {
            if content.style.overflow != overflow || content.style.rgba != rgba {
                st.failed = Some("the html element's or the body's overflow or background (the viewport's)");
                return;
            }
            if let Some(&(overflow_moved, canvas_moved)) = self.moved_to_viewport.get(&old) {
                let mut style = *content.style;
                if overflow_moved {
                    style.overflow = self.tree[old].style.overflow;
                }
                if canvas_moved {
                    style.rgba = self.tree[old].style.rgba;
                }
                content.style = style.into();
            }
        }
        let old_children = self.tree[old].children.clone();
        let fresh_children = self.tree[fresh].children.clone();
        let children = self.match_children(&old_children, &fresh_children, st);
        if st.failed.is_some() {
            return;
        }
        let before = self.tree[old].clone();
        content.parent = before.parent;
        content.children = children.clone();
        self.tree[old] = content;
        for &c in &children {
            self.tree[c].parent = Some(old);
        }
        st.matched.push((old, before));
    }

    fn key_of_old(&self, o: NodeId) -> Option<ElementId> {
        self.element_of.get(&o).copied()
    }

    fn key_of_fresh(&self, f: NodeId) -> Option<ElementId> {
        let pass = self.pass.as_ref().unwrap();
        match pass.stand_ins.get(&f) {
            Some(o) => self.element_of.get(o).copied(),
            None => pass.fresh.get(&f).copied(),
        }
    }

    /// The children a node keeps: the old ones the fresh ones correspond to (an element's node by its element; text,
    /// generated and anonymous boxes by their place between elements), and the fresh ones that are new.
    fn match_children(&mut self, old: &[NodeId], fresh: &[NodeId], st: &mut Reconcile) -> Vec<NodeId> {
        let mut out = Vec::with_capacity(fresh.len());
        let place: HashMap<ElementId, usize> = old.iter().enumerate().filter_map(|(j, &o)| self.key_of_old(o).map(|e| (e, j))).collect();
        let mut i = 0;
        let mut between: Vec<NodeId> = Vec::new();
        for &f in fresh {
            match self.key_of_fresh(f).and_then(|e| place.get(&e).copied()).filter(|&j| j >= i) {
                Some(j) => {
                    self.match_between(&old[i..j], &between, &mut out, st);
                    between.clear();
                    self.reconcile(old[j], f, st);
                    out.push(old[j]);
                    i = j + 1;
                }
                // A new element, one moved here from before, or what is not an element's.
                None => between.push(f),
            }
            if st.failed.is_some() {
                return out;
            }
        }
        self.match_between(&old[i..], &between, &mut out, st);
        out
    }

    /// Between two elements that correspond: old elements taken out, fresh ones adopted, the rest paired by place when
    /// alike (a text with a text, a box with a box of the same name).
    fn match_between(&mut self, old: &[NodeId], fresh: &[NodeId], out: &mut Vec<NodeId>, st: &mut Reconcile) {
        let rest: Vec<NodeId> = old.iter().copied().filter(|&o| self.key_of_old(o).is_none()).collect();
        for &o in old {
            if self.key_of_old(o).is_some() {
                st.removed.push(o);
            }
        }
        let mut k = 0;
        for &f in fresh {
            let alike = |c: &Compilation, o: NodeId| c.tree[o].text.is_some() == c.tree[f].text.is_some() && c.tree[o].name == c.tree[f].name;
            if self.key_of_fresh(f).is_none() && k < rest.len() && alike(self, rest[k]) {
                let o = rest[k];
                k += 1;
                self.reconcile(o, f, st);
                out.push(o);
            } else {
                self.adopt(f, st);
                out.push(f);
            }
            if st.failed.is_some() {
                return;
            }
        }
        st.removed.extend_from_slice(&rest[k..]);
    }

    /// A fresh node kept in the tree with what is under it.
    fn adopt(&mut self, f: NodeId, st: &mut Reconcile) {
        let pass = self.pass.as_ref().unwrap();
        for n in self.tree.descendants_and_self(f) {
            if pass.stand_ins.contains_key(&n) {
                st.failed = Some("a kept node under a new one (an element moved into a new one)");
                return;
            }
            st.final_of.insert(n, n);
        }
        self.tree[f].parent = None;
        st.adopted.push(f);
    }

    /// The tree rebuilt with only the nodes under `top`, in pre-order; each old id's new one.
    fn compact(&mut self, top: NodeId) -> Vec<Option<NodeId>> {
        let order = self.tree.descendants_and_self(top);
        let mut map: Vec<Option<NodeId>> = vec![None; self.tree.nodes.len()];
        for (i, &n) in order.iter().enumerate() {
            map[n] = Some(i);
        }
        let old = std::mem::take(&mut self.tree.nodes);
        let mut nodes = Vec::with_capacity(order.len() + 1);
        for &n in &order {
            let mut node = old[n].clone();
            node.parent = node.parent.and_then(|p| map[p]);
            node.children = node.children.iter().filter_map(|&c| map[c]).collect();
            if let Some(field) = node.field.as_deref_mut() {
                field.leaf = field.leaf.and_then(|l| map[l]);
            }
            if let Some(counter) = node.counter.as_deref_mut()
                && let Some(label) = map[counter.label]
            {
                counter.label = label;
            }
            nodes.push(node);
        }
        drop(old);
        self.tree.nodes = nodes;
        self.node_of = self.node_of.iter().filter_map(|(&e, &n)| map[n].map(|m| (e, m))).collect();
        self.element_of = self.element_of.iter().filter_map(|(&n, &e)| map[n].map(|m| (m, e))).collect();
        self.moved_to_viewport = self.moved_to_viewport.iter().filter_map(|(&n, &v)| map[n].map(|m| (m, v))).collect();
        self.viewport_inputs = self.viewport_inputs.iter().filter_map(|(&n, &v)| map[n].map(|m| (m, v))).collect();
        map
    }
}

impl CompiledPage {
    /// Compiles the changes scripts made to the page's DOM (`self.dom`, changed already) into its tree, in place: the
    /// nodes whose content changed, and each old node's new id when the tree was compacted. Err (why) when it cannot
    /// (no compilation kept, the root element replaced, the viewport's overflow or background changed…): the page must
    /// then be compiled again, and its tree may be half changed.
    pub fn restructure(&mut self, changes: &DomChanges) -> Result<Restructured, &'static str> {
        let c = self.compilation.as_mut().ok_or("no compilation kept (a page without states)")?;
        std::mem::swap(&mut c.dom, &mut self.dom);
        std::mem::swap(&mut c.tree, &mut self.tree);
        let out = c.restructure(changes);
        std::mem::swap(&mut c.dom, &mut self.dom);
        std::mem::swap(&mut c.tree, &mut self.tree);
        if let Ok(r) = &out
            && let Some(map) = &r.remap
        {
            self.root = self.root.and_then(|n| map[n]);
            self.built = self.built.iter().filter_map(|(&e, &n)| map[n].map(|m| (e, m))).collect();
        }
        out
    }

    /// Each element's node now (a page kept for its states: the compilation's map, kept current by `restructure`).
    pub fn element_nodes(&self) -> Option<&HashMap<ElementId, NodeId>> {
        self.compilation.as_ref().map(|c| &c.node_of)
    }
}
