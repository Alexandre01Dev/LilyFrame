//! The order a page is painted in, CSS 2 Appendix E's, from the core's display list (the C# host's LilyPaintOrder):
//! in each stacking context its own background and border, then positioned boxes of negative z-index, then in-flow
//! content in tree order, then positioned boxes of z-index auto or 0, then positive z-index; a positioned box is drawn
//! with everything in it, the clips around it applied again.

use std::collections::{HashMap, HashSet};

use crate::core;
use crate::page::Page;
use crate::style::{POSITION_ABSOLUTE, POSITION_RELATIVE, POSITION_STICKY};

/// Draw command `command`; or with `clip`, push that command's clip again; or with `pop`, pop one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub command: usize,
    pub clip: bool,
    pub pop: bool,
}

fn positioned(page: &Page, n: usize) -> bool {
    let node = &page.nodes[n];
    // A transformed box is a stacking context too (CSS Transforms 1 §3, document ABI 36).
    node.fixed || matches!(node.style.position(), POSITION_ABSOLUTE | POSITION_RELATIVE | POSITION_STICKY) || node.style.transformed()
}

fn z(page: &Page, n: usize) -> i32 {
    page.nodes[n].z_index.unwrap_or(0)
}

/// The steps that paint the commands under the page's root in CSS's order.
pub fn plan(page: &Page, owners: &[Option<usize>], kinds: &[u32]) -> Vec<Step> {
    let mut spans: HashMap<usize, (usize, usize)> = HashMap::new();
    for (i, owner) in owners.iter().enumerate() {
        let mut at = *owner;
        while let Some(n) = at {
            spans.entry(n).and_modify(|s| *s = (s.0.min(i), s.1.max(i))).or_insert((i, i));
            at = page.nodes[n].parent;
        }
    }
    // A fixed box whose containing block is the viewport (no transformed ancestor): painted from the root, none of its
    // ancestors' clips around it (overflow clips only what its containing block holds: a menu at the window's edge
    // left a narrow, clipped column).
    let hoisted: HashSet<usize> = spans
        .keys()
        .copied()
        .filter(|&n| n != page.root() && page.nodes[n].fixed && !transformed_ancestor(page, n))
        .collect();
    let plan = Plan { page, owners, kinds, spans: &spans, hoisted: &hoisted };
    let mut steps = Vec::with_capacity(owners.len() + 16);
    if let Some(&(first, last)) = spans.get(&page.root()) {
        plan.context(page.root(), first, last, &mut steps);
    }
    steps
}

fn transformed_ancestor(page: &Page, n: usize) -> bool {
    let mut at = page.nodes[n].parent;
    while let Some(a) = at {
        if page.nodes[a].style.transformed() {
            return true;
        }
        at = page.nodes[a].parent;
    }
    false
}

struct Plan<'a> {
    page: &'a Page,
    owners: &'a [Option<usize>],
    kinds: &'a [u32],
    spans: &'a HashMap<usize, (usize, usize)>,
    hoisted: &'a HashSet<usize>,
}

impl Plan<'_> {
    fn context(&self, ctx: usize, first: usize, last: usize, steps: &mut Vec<Step>) {
        context(self, ctx, first, last, steps)
    }
}

fn context(plan: &Plan, ctx: usize, first: usize, last: usize, steps: &mut Vec<Step>) {
    let (page, owners, kinds, spans) = (plan.page, plan.owners, plan.kinds, plan.spans);
    let mut deferred: Vec<(usize, Vec<usize>)> = Vec::new();
    // The root paints the fixed boxes hoisted to it, with no clip around them.
    if ctx == page.root() {
        for &h in plan.hoisted {
            if spans.get(&h).is_some_and(|s| s.0 >= first && s.1 <= last) {
                deferred.push((h, Vec::new()));
            }
        }
    }
    let mut in_flow = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut i = first;
    while i <= last {
        // A command in the context's run whose node is not inside it (the list is not always in tree order there) is
        // drawn in flow: deferring it to a box outside the context would paint that box again, around it, forever.
        let mut layer = None;
        let mut hoisted = None;
        let mut at = owners[i];
        let mut inside = false;
        while let Some(n) = at {
            if n == ctx {
                inside = true;
                break;
            }
            if positioned(page, n) {
                layer = Some(n);
            }
            if plan.hoisted.contains(&n) {
                hoisted = Some(n);
            }
            at = page.nodes[n].parent;
        }
        if !inside {
            layer = None;
            hoisted = None;
        }
        // In a fixed box painted from the root: not here.
        if let Some(h) = hoisted
            && let Some(&(_, span_last)) = spans.get(&h)
            && span_last >= i
        {
            i = span_last + 1;
            continue;
        }
        if let Some(l) = layer
            && let Some(&(_, span_last)) = spans.get(&l)
            && span_last >= i
        {
            deferred.push((l, open.clone()));
            i = span_last + 1;
            continue;
        }
        if kinds[i] == core::PAINT_PUSH_CLIP {
            open.push(i);
        } else if kinds[i] == core::PAINT_POP_CLIP && !open.is_empty() {
            open.pop();
        }
        in_flow.push(i);
        i += 1;
    }
    let mut own = 0;
    while own < in_flow.len()
        && owners[in_flow[own]] == Some(ctx)
        && matches!(kinds[in_flow[own]], core::PAINT_FILL | core::PAINT_BORDER)
    {
        own += 1;
    }
    // Layers of the same z-index in tree order (a hoisted fixed box among them).
    deferred.sort_by_key(|d| spans.get(&d.0).map_or(usize::MAX, |s| s.0));
    for &c in &in_flow[..own] {
        steps.push(Step { command: c, clip: false, pop: false });
    }
    let mut negative: Vec<&(usize, Vec<usize>)> = deferred.iter().filter(|d| z(page, d.0) < 0).collect();
    negative.sort_by_key(|d| z(page, d.0));
    for d in negative {
        layer(plan, d.0, &d.1, steps);
    }
    for &c in &in_flow[own..] {
        steps.push(Step { command: c, clip: false, pop: false });
    }
    for d in deferred.iter().filter(|d| z(page, d.0) == 0) {
        layer(plan, d.0, &d.1, steps);
    }
    let mut positive: Vec<&(usize, Vec<usize>)> = deferred.iter().filter(|d| z(page, d.0) > 0).collect();
    positive.sort_by_key(|d| z(page, d.0));
    for d in positive {
        layer(plan, d.0, &d.1, steps);
    }
}

fn layer(plan: &Plan, node: usize, clips: &[usize], steps: &mut Vec<Step>) {
    for &c in clips {
        steps.push(Step { command: c, clip: true, pop: false });
    }
    let (first, last) = plan.spans[&node];
    context(plan, node, first, last, steps);
    for _ in clips {
        steps.push(Step { command: usize::MAX, clip: false, pop: true });
    }
}
