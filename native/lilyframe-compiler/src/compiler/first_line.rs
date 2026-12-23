//! `::first-line` (CSS Pseudo-Elements 4 §2.1). Where a block's first line ends is known once it is laid out: what may be
//! on it is compiled twice, as it is and as it is there, beside it in a node that makes no box (`UiContain::FirstLine`).
//! The layout takes the ones on the first line, the others on the next.

use super::{Compilation, Said};
use super::states::FirstLine;
use super::pseudo::{in_line_flow, keeps_breaks, no_box, on_line, plain_block, plain_inline, trim_line_start};
use crate::computed::Computed;
use crate::css_parser::Declaration;
use crate::html::ElementId;
use crate::node::{Node, NodeId};
use crate::ui::*;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// While blocks with `::first-line` rules are built (`Compilation::first_lines`).
#[derive(Default)]
pub(crate) struct FirstLines {
    /// How many are around what is being built, itself among them.
    pub(super) depth: usize,
    /// The texts of the leaves built in them, as their white space leaves them, before anything of their style.
    pub(super) texts: HashMap<NodeId, String>,
    /// The boxes of first letters made in them, each with its element and the text it was taken from.
    pub(super) letters: HashMap<NodeId, (ElementId, NodeId)>,
    /// Those texts.
    pub(super) cut: HashSet<NodeId>,
}

/// What styles a block's first line.
struct Line {
    declarations: Vec<Rc<Declaration>>,
    /// The elements of the nodes built with the block.
    elements: HashMap<NodeId, ElementId>,
    /// The values of the line's block on it.
    block: Rc<Computed>,
}

/// Whether a property applies to `::first-line` (CSS Pseudo-Elements 4 §2.1.1).
fn applies(property: &str) -> bool {
    ["--", "font", "background", "text-decoration", "text-underline", "text-emphasis", "-webkit-text-decoration", "-webkit-text-emphasis"]
        .iter()
        .any(|start| property.starts_with(start))
        || matches!(
            property,
            "color" | "line-height" | "letter-spacing" | "word-spacing" | "text-transform" | "text-shadow" | "vertical-align" | "baseline-shift"
                | "baseline-source" | "alignment-baseline" | "dominant-baseline" | "ruby-position" | "-webkit-font-smoothing" | "-webkit-background-clip"
        )
}

/// Whether a box is not where it is in its parent: on no line.
fn away(n: &Node) -> bool {
    matches!(n.style.position, UiPosition::Absolute | UiPosition::Fixed) || n.style.floats() || n.style.display == UiDisplay::None
}

/// Whether a node is for the first line only.
pub(super) fn is_first_line(n: &Node) -> bool {
    n.style.display == UiDisplay::None && n.style.contain.has(UiContain::FirstLine)
}

impl Compilation {
    /// Whether an element's first line has a style: a block container's, with rules for it.
    pub(super) fn styles_first_line(&mut self, element: ElementId, display: UiDisplay) -> bool {
        matches!(display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::InlineBlock | UiDisplay::TableCell | UiDisplay::TableCaption)
            && self.cascade.has_first_line()
            && self.has_first_line(element)
    }

    fn has_first_line(&self, element: ElementId) -> bool {
        self.pseudo_of.get(&element).is_some_and(|all| all.iter().any(|d| d.0 == "first-line" && applies(&d.1.declaration.property)))
    }

    /// The block `node` of `element` built, `styles_first_line`: what is on its first line, or on that of the block that
    /// begins it (Blink's `LayoutObject::FirstLineStyle`: the nearest block with rules has them), given what it is there.
    #[inline(never)]
    pub(super) fn first_line(&mut self, element: ElementId, node: NodeId, built: &[super::CompiledElement]) {
        if let Some(own) = self.values_of(element) {
            let given = self.pseudo_of.get(&element).into_iter().flat_map(|all| all.iter());
            let declarations: Vec<Rc<Declaration>> =
                given.filter(|d| d.0 == "first-line" && applies(&d.1.declaration.property)).map(|d| d.1.declaration.clone()).collect();
            let declarations = self.expand_shared(declarations, &mut HashSet::new());
            let elements = built.iter().map(|e| (e.node, e.element)).collect();
            let mut line = Line { declarations, elements, block: own };
            let said = std::mem::replace(&mut self.said, Said::Nothing);
            self.block_line(element, node, &mut line);
            self.said = said;
        }
        let lines = &mut self.first_lines;
        lines.depth -= 1;
        if lines.depth == 0 {
            (lines.texts, lines.letters, lines.cut) = Default::default();
        }
    }

    /// An element's values as what is in it inherits them.
    fn values_of(&self, element: ElementId) -> Option<Rc<Computed>> {
        let own = Computed::clone(self.computed.get(&element)?);
        Some(Rc::new(self.as_parent_computed(own)))
    }

    /// The block that has the line of `node`'s, itself or the first one in it, and what is on it.
    fn block_line(&mut self, element: ElementId, mut node: NodeId, line: &mut Line) {
        let mut inner = element;
        // (`line.block`: the block's own values, until it is found.)
        loop {
            let Some(first) = self.first_in_flow(node) else { return };
            if on_line(&self.tree[first]) {
                break;
            }
            if !plain_block(&self.tree[first]) {
                return;
            }
            node = first;
            // (An anonymous block has the values of the element it is in.)
            let Some(&of) = line.elements.get(&first) else { continue };
            if self.has_first_line(of) {
                return;
            }
            let Some(own) = self.values_of(of) else { return };
            (inner, line.block) = (of, own);
        }
        (self.current_element, self.of_pseudo) = (Some(inner), true);
        let around = line.block.clone();
        let (block, twin) = self.look(&around, line.declarations.clone());
        line.block = block.clone();
        self.dress(node, &block, line);
        self.put_first(node, twin);
    }

    /// The first box in the flow of `node`'s, what makes no box looked through.
    fn first_in_flow(&self, node: NodeId) -> Option<NodeId> {
        let marker = |n: &Node| n.name.as_deref() == Some("::marker");
        let mut walk: Vec<NodeId> = self.tree[node].children.iter().rev().copied().collect();
        while let Some(k) = walk.pop() {
            let n = &self.tree[k];
            if no_box(n) {
                walk.extend(n.children.iter().rev());
            } else if in_line_flow(n) && !marker(n) {
                return Some(k);
            }
        }
        None
    }

    /// The values `declarations` give over what is inherited from `around`, and the node of a box that has them on the
    /// first line.
    #[inline(never)]
    fn look(&mut self, around: &Computed, declarations: Vec<Rc<Declaration>>) -> (Rc<Computed>, NodeId) {
        let mut p = Computed::inherit(around);
        let mut ignored = HashSet::new();
        self.apply_declarations(&mut p, around, &declarations, &mut ignored, &mut HashSet::new(), false);
        self.looks(p, around)
    }

    /// The node of a box of the values `p` on the first line, and those values as what is in it inherits them.
    fn looks(&mut self, mut p: Computed, around: &Computed) -> (Rc<Computed>, NodeId) {
        let boxed = self.pseudo_box("first-line", &mut p, around, &mut HashSet::new(), &mut HashSet::new());
        let mut style = *boxed.style;
        (style.display, style.contain, style.position, style.float) = (UiDisplay::None, UiContain::FirstLine, UiPosition::Static, UiFloat::None);
        (style.transform, style.paint_flags) = (UiTransform::default(), UiPaintFlags::None);
        let mut node = Node::new(style);
        node.name = boxed.name.clone();
        node.strut = boxed.strut.clone();
        node.border_sides = boxed.border_sides.clone();
        node.border_image = boxed.border_image.clone();
        node.background = boxed.background.clone();
        node.background_clip = boxed.background_clip;
        node.shadows = boxed.shadows.clone();
        (node.radii_percent, node.radii_y_percent) = (boxed.radii_percent.clone(), boxed.radii_y_percent.clone());
        node.visibility = boxed.visibility;
        (node.selectable, node.no_pointer) = (false, true);
        (Rc::new(p), self.tree.add_node(node))
    }

    fn put_first(&mut self, node: NodeId, child: NodeId) {
        self.tree[child].parent = Some(node);
        self.tree[node].children.insert(0, child);
    }

    /// What is in `holder`, of the values `own` on the first line, given what it is there; whether the line ends in it.
    fn dress(&mut self, holder: NodeId, own: &Rc<Computed>, line: &Line) -> bool {
        let children = std::mem::take(&mut self.tree[holder].children);
        let mut kept = Vec::with_capacity(children.len() * 2);
        let mut ended = false;
        for child in children {
            if ended {
                kept.push(child);
                continue;
            }
            // (A letter in the box around its text's runs is put before it.)
            if self.tree[child].name.as_deref() == Some("#text-runs")
                && let Some(letter) = self.tree[child].children.first().copied().filter(|n| self.first_lines.letters.contains_key(n))
            {
                self.tree[child].children.remove(0);
                let letter = self.letter_there(letter, own, line);
                self.tree[letter].parent = Some(holder);
                kept.push(letter);
            }
            let child = if self.first_lines.letters.contains_key(&child) { self.letter_there(child, own, line) } else { child };
            self.tree[child].parent = Some(holder);
            kept.push(child);
            if let Some(there) = self.stand_in(child, own) {
                self.tree[there].parent = Some(holder);
                kept.push(there);
                ended = self.ends_line(child);
                continue;
            }
            let n = &self.tree[child];
            if away(n) || n.name.as_deref() == Some("::marker") || n.name.as_deref() == Some("::first-letter") {
                continue;
            }
            if n.line_break {
                let there = self.box_there(holder, child, own, line).map(|(_, twin)| twin);
                if let Some(there) = there {
                    self.tree[there].line_break = true;
                    self.tree[there].parent = Some(holder);
                    kept.push(there);
                }
                ended = true;
            } else if no_box(n) || plain_inline(n) {
                let boxed = !no_box(n);
                if let Some((values, twin)) = self.box_there(holder, child, own, line) {
                    ended = self.dress(child, &values, line);
                    if boxed {
                        self.put_first(child, twin);
                    }
                }
            } else {
                // (A block ends the line before it.)
                ended = !on_line(n);
                self.said = Said::Nothing;
            }
        }
        if self.arabic {
            self.join_texts(&kept, true);
        }
        self.tree[holder].children = kept;
        ended
    }

    /// Whether a text holds a line break that is kept.
    fn ends_line(&self, text: NodeId) -> bool {
        let breaks = |n: &Node| keeps_breaks(n) && n.text.as_deref().is_some_and(|t| t.contains('\n'));
        breaks(&self.tree[text]) || self.tree[text].children.iter().any(|&run| breaks(&self.tree[run]))
    }

    /// The values and the node of the inline box, or the break, `child` of `holder` on the first line, under `own` there:
    /// None for one that is no element's nor one it generates.
    #[inline(never)]
    fn box_there(&mut self, holder: NodeId, child: NodeId, own: &Rc<Computed>, line: &Line) -> Option<(Rc<Computed>, NodeId)> {
        if let Some(&element) = line.elements.get(&child) {
            let p = self.computed_there(element, own);
            return Some(self.looks(p, own));
        }
        let which = match self.tree[child].name.as_deref() {
            Some("::before") => "before",
            Some("::after") => "after",
            _ => return None,
        };
        let element = *line.elements.get(&holder)?;
        let declarations: Vec<Rc<Declaration>> =
            self.pseudo_of.get(&element)?.iter().filter(|d| d.0 == which).map(|d| d.1.declaration.clone()).collect();
        (self.current_element, self.of_pseudo) = (Some(element), true);
        let declarations = self.expand_shared(declarations, &mut HashSet::new());
        Some(self.look(own, declarations))
    }

    /// An element's values under `parent`, its own left as they are.
    fn computed_there(&mut self, element: ElementId, parent: &Computed) -> Computed {
        let own = self.computed.remove(&element);
        let there = self.compute(element, parent, &mut HashSet::new(), &mut HashSet::new());
        self.computed.remove(&element);
        if let Some(own) = own {
            self.computed.insert(element, own);
        }
        there
    }

    /// The box of a first letter, which is on the first line: over the values `own` there of the box its text is in.
    #[inline(never)]
    fn letter_there(&mut self, letter: NodeId, own: &Computed, line: &Line) -> NodeId {
        let Some(&(element, text)) = self.first_lines.letters.get(&letter) else { return letter };
        let declarations = self.first_letter_rules(element);
        let shown: String = self.tree[letter].children.iter().flat_map(|&n| self.leaves(n)).filter_map(|n| self.tree[n].text.clone()).collect();
        (self.current_element, self.of_pseudo) = (Some(element), true);
        let (there, _) = self.first_letter_box(own, &line.block, declarations, &shown, &mut HashSet::new(), &mut HashSet::new());
        self.tree[letter].parent = None;
        self.first_lines.letters.insert(there, (element, text));
        there
    }

    /// The text that stands on the first line for `text`, a leaf or the box around its runs, in the values `own`.
    #[inline(never)]
    fn stand_in(&mut self, text: NodeId, own: &Computed) -> Option<NodeId> {
        let n = &self.tree[text];
        let runs = n.name.as_deref() == Some("#text-runs");
        if n.text.is_none() && !runs || away(n) {
            return None;
        }
        let source = self.first_lines.texts.get(&text)?.clone();
        let first = if runs { *n.children.first()? } else { text };
        // (A `<wbr>`'s opportunity, `build_open`.)
        let breaks = source == "\u{200B}" && self.tree[first].style.white_space == UiWhiteSpace::Normal;
        let there = if breaks && own.white_space != "normal" {
            let mut opportunity = own.clone();
            opportunity.white_space = "normal".into();
            self.text_leaf(&source, &opportunity)
        } else {
            self.text_leaf(&source, own)
        };
        self.tree[there].style.display = UiDisplay::None;
        self.tree[there].style.contain = UiContain::FirstLine;
        let leaves = self.leaves(there);
        for &leaf in &leaves {
            (self.tree[leaf].selectable, self.tree[leaf].no_pointer) = (false, true);
        }
        // What was taken off the text's start: its first letter, the spaces after a marker.
        let space = |t: Option<&str>| t.is_some_and(|t| t.starts_with([' ', '\t', '\n', '\r', '\x0C']));
        if self.first_lines.cut.contains(&text) {
            self.cut_first_letter(&leaves);
        } else if !space(self.tree[first].text.as_deref()) && space(Some(&source)) {
            trim_line_start(&mut self.tree[leaves[0]]);
        }
        Some(there)
    }

    /// The leaves of a text: itself, or those of its runs.
    pub(super) fn leaves(&self, text: NodeId) -> Vec<NodeId> {
        if self.tree[text].text.is_some() { vec![text] } else { self.tree[text].children.clone() }
    }

    /// The leaves of what stands on the first line for the text `text`, among its siblings.
    pub(super) fn stood_in(&self, text: NodeId, siblings: &[NodeId]) -> Option<Vec<NodeId>> {
        let at = siblings.iter().position(|&n| n == text)?;
        siblings.get(at + 1).copied().filter(|&n| is_first_line(&self.tree[n])).map(|n| self.leaves(n))
    }

    /// Whether what follows `n` in its box is not on the first line: a break, or a block with a line.
    pub(super) fn ends_first_line(&self, n: NodeId) -> bool {
        let n = self.built_node(n);
        let node = &self.tree[n];
        node.line_break || !on_line(node) && !no_box(node) && self.has_line(n)
    }

    /// The outermost block above a node whose first line the node may be on: what it is there is put beside it once the
    /// block is built (`first_line`), and is no part of what the node's own element builds.
    pub(super) fn first_line_owner(&self, node: NodeId) -> Option<ElementId> {
        let mut owner = None;
        let mut at = node;
        while let Some(p) = self.tree[at].parent {
            let n = &self.tree[at];
            // (The node itself may come on the line, what is around it is where it is.)
            if at != node && away(n) {
                break;
            }
            let blocks = !on_line(n) && !no_box(n) && !away(n);
            if blocks && self.tree[p].children.iter().take_while(|&&k| k != at).any(|&k| self.has_line(k)) {
                break;
            }
            owner = self.element_of.get(&p).filter(|e| self.first_lined.contains(e)).or(owner);
            if !FirstLine::Line.goes_in(&self.tree[p]) {
                break;
            }
            at = p;
        }
        owner
    }
}
