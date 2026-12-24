//! The anonymous items of a flex or a grid container's texts (CSS Flexbox 1 §4, CSS Grid 2 §6): the texts next to each
//! other are one item, past what makes no box between them (a `display: none` element, a script) and through
//! `display: contents`. A text alone needs no box of ours but for an indent: the core lays it out as an item.
use super::build::{anonymous_style, text_align_of};
use super::Compilation;
use crate::computed::Computed;
use crate::html::ElementId;
use crate::node::{Node, NodeId, shared_name};
use crate::ui::*;
use crate::values::is_collapsible;

/// The name of an anonymous item.
const TEXT_ITEM: &str = "#text-item";

/// The texts of a run of children, or of what a `display: contents` element holds.
#[derive(Clone, Copy, Default)]
struct Texts {
    /// How many texts and line breaks.
    count: usize,
    /// White space the texts were built without, before the first and after the last.
    starts: bool,
    ends: bool,
}

/// A child of a run: its place, whether white space the texts were built without is before it, and whether it is more
/// than a text.
#[derive(Clone, Copy)]
struct Piece {
    at: usize,
    spaced: bool,
    several: bool,
}

impl Compilation {
    /// The children of a flex or grid container with each run of texts that is more than one text in an anonymous block,
    /// the white space between two texts a space of its lines; in a `display: contents` element of such a container, that
    /// space alone. (A `display: contents` element that holds boxes beside its texts ends a run: its texts stay its own.)
    pub(super) fn text_items(&mut self, node: NodeId, c: &Computed, ids: &[ElementId], preserves: bool, children: &mut Vec<NodeId>) {
        let contents = self.tree[node].style.display == UiDisplay::Contents;
        let (mut texts, mut passed) = (0, false);
        for &n in children.iter() {
            let node = &self.tree[n];
            texts += (is_text(node) || node.line_break || node.style.display == UiDisplay::Contents) as usize;
            passed |= node.line_break || matches!(node.style.display, UiDisplay::None | UiDisplay::Contents);
        }
        // A text alone is an item in a box of ours when its lines have an indent, which is its container's: the core has
        // none for a text (Edge 159, probed; WPT css-grid `subgrid/orthogonal-writing-mode-001`).
        let indented = !contents && !matches!(self.tree[node].style.text_indent, UiLength::Auto | UiLength::Zero);
        if !(passed || indented) || texts == 0 {
            return;
        }
        let Some(runs) = self.text_runs(ids, children, preserves, indented) else { return };
        // From the last, so that the places before stay what they are.
        for run in runs.into_iter().rev() {
            let (first, last) = (run[0].at, run[run.len() - 1].at);
            let mut held: Vec<NodeId> = Vec::with_capacity(last + 1 - first);
            let mut from = first;
            for &Piece { at, .. } in run.iter().filter(|piece| piece.spaced) {
                held.extend(&children[from..at]);
                held.push(self.text_leaf(" ", c));
                from = at;
            }
            held.extend(&children[from..=last]);
            if contents {
                children.splice(first..=last, held);
                continue;
            }
            let s = &self.tree[node].style;
            let mut item = Node::new(UiStyle {
                display: UiDisplay::Block,
                writing_mode: s.writing_mode,
                text_direction: s.text_direction,
                text_align: text_align_of(c),
                text_indent: s.text_indent,
                word_spacing: s.word_spacing,
                white_space: s.white_space,
                text_flags: super::finish::anonymous_text_flags(s),
                ..anonymous_style()
            });
            item.name = Some(shared_name(TEXT_ITEM));
            self.own_line(&mut item, c);
            let item = self.tree.add_node(item);
            self.tree.add(item, &held);
            children.splice(first..=last, [item]);
        }
    }

    /// The runs of more than one text among an element's children (of one line break too, of one text with `alone`), each
    /// child by its place in `nodes`. None when a child's node is not found.
    fn text_runs(&self, ids: &[ElementId], nodes: &[NodeId], preserves: bool, alone: bool) -> Option<Vec<Vec<Piece>>> {
        let mut runs = Vec::new();
        let mut run: Vec<Piece> = Vec::new();
        let (mut space, mut at, mut k) = (false, 0, 0);
        while k < ids.len() {
            let texts = match self.text_among(ids, &mut k, nodes, &mut at, preserves)? {
                Some(t) => t,
                None => {
                    end_run(&mut run, &mut runs, alone);
                    space = false;
                    continue;
                }
            };
            if texts.count == 0 {
                space |= texts.starts;
                continue;
            }
            let several = alone || texts.count > 1 || self.tree[nodes[at - 1]].line_break;
            run.push(Piece { at: at - 1, spaced: !run.is_empty() && (space || texts.starts), several });
            space = texts.ends;
        }
        end_run(&mut run, &mut runs, alone);
        Some(runs)
    }

    /// The texts of the child at `k` (with the texts right after a text, which are one), and the place after its node in
    /// `at`: Some(None) for one that makes a box, None when its node is not found.
    fn text_among(&self, ids: &[ElementId], k: &mut usize, nodes: &[NodeId], at: &mut usize, preserves: bool) -> Option<Option<Texts>> {
        let e = ids[*k];
        *k += 1;
        if self.dom[e].is_text() {
            let mut text = self.dom[e].text.clone().unwrap_or_default();
            while let Some(&next) = ids.get(*k).filter(|&&next| self.dom[next].is_text()) {
                text.push_str(self.dom[next].text.as_deref().unwrap_or(""));
                *k += 1;
            }
            let blank = is_collapsible(&text);
            if text.is_empty() || blank && !preserves {
                return Some(Some(Texts { count: 0, starts: blank && !text.is_empty(), ends: false }));
            }
            *at += nodes.get(*at..)?.iter().position(|&n| is_text(&self.tree[n]))? + 1;
            let space = |c: Option<char>| !preserves && c.is_some_and(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}'));
            return Some(Some(Texts { count: 1, starts: space(text.chars().next()), ends: space(text.chars().next_back()) }));
        }
        *at += nodes.get(*at..)?.iter().position(|&n| self.is_node_of(n, e))? + 1;
        let n = self.built_node(nodes[*at - 1]);
        let node = &self.tree[n];
        if node.line_break {
            return Some(Some(Texts { count: 1, ..Texts::default() }));
        }
        Some(match node.style.display {
            UiDisplay::None => Some(Texts::default()),
            UiDisplay::Contents => self.texts_held(e, n),
            _ => None,
        })
    }

    /// The texts of a `display: contents` element that holds nothing else (None of another).
    fn texts_held(&self, element: ElementId, node: NodeId) -> Option<Texts> {
        let nodes = &self.tree[node].children;
        // (What ::before and ::after make are items.)
        if nodes.iter().any(|&n| self.tree[n].name.as_deref().is_some_and(|name| name.starts_with("::"))) {
            return None;
        }
        let ids = &self.dom[element].children;
        let preserves = false;
        let (mut all, mut at, mut k) = (Texts::default(), 0, 0);
        while k < ids.len() {
            let texts = self.text_among(ids, &mut k, nodes, &mut at, preserves)??;
            if texts.count == 0 {
                all.ends |= texts.starts;
                continue;
            }
            if all.count == 0 {
                all.starts = all.ends || texts.starts;
            }
            (all.count, all.ends) = (all.count + texts.count, texts.ends);
        }
        if all.count == 0 {
            all.starts = std::mem::take(&mut all.ends);
        }
        Some(all)
    }

    /// What a box is to its parent's build (`outer_kind`), a `display: contents` element told apart by what it holds where
    /// it is in a flex or a grid container: boxes, texts alone or nothing. `placed` is its node in the page.
    pub(super) fn kind_in(&self, n: NodeId, placed: NodeId) -> u32 {
        const CONTENTS: u32 = 4;
        let kind = super::states::outer_kind(&self.tree[n]);
        if kind != CONTENTS || !self.is_in_items(placed) {
            return kind;
        }
        let (mut walk, mut texts) = (vec![n], false);
        while let Some(n) = walk.pop() {
            for &child in &self.tree[n].children {
                let child = self.built_node(child);
                let node = &self.tree[child];
                match node.style.display {
                    _ if node.line_break || is_text(node) => texts = true,
                    UiDisplay::None => {}
                    UiDisplay::Contents => walk.push(child),
                    _ => return kind,
                }
            }
        }
        if texts { 40 } else { 41 }
    }

    /// Whether what a `display: contents` element holds are items of a flex or a grid container.
    fn is_in_items(&self, n: NodeId) -> bool {
        let mut at = self.tree[n].parent;
        while let Some(n) = at {
            match self.tree[n].style.display {
                UiDisplay::Contents => at = self.tree[n].parent,
                UiDisplay::Flex | UiDisplay::InlineFlex | UiDisplay::Grid | UiDisplay::InlineGrid => return true,
                _ => return self.tree[n].name.as_deref() == Some(TEXT_ITEM),
            }
        }
        false
    }

    /// Whether a node, of this build or kept from the last, is an element's.
    fn is_node_of(&self, n: NodeId, e: ElementId) -> bool {
        match &self.pass {
            None => self.built.get(&e) == Some(n),
            Some(pass) => pass.fresh.get(&n) == Some(&e) || self.element_of.get(&self.built_node(n)) == Some(e),
        }
    }
}

/// Whether a node is a text's: a leaf, or the inline box of one drawn in several faces.
fn is_text(n: &Node) -> bool {
    n.text.is_some() || n.name.as_deref() == Some("#text-runs")
}

fn end_run(run: &mut Vec<Piece>, runs: &mut Vec<Vec<Piece>>, alone: bool) {
    let run = std::mem::take(run);
    if run.len() > 1 || run.first().is_some_and(|piece| alone || piece.several) {
        runs.push(run);
    }
}
