//! The order a page is painted in, CSS 2 Appendix E's, from the core's display list (the C# host's LilyPaintOrder):
//! in each stacking context its own background and border, then positioned boxes of negative z-index, then in-flow
//! content in tree order, then positioned boxes of z-index auto or 0, then positive z-index; a positioned box is drawn
//! with everything in it, the clips around it applied again.

use std::collections::HashMap;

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
    let mut steps = Vec::with_capacity(owners.len() + 16);
    if let Some(&(first, last)) = spans.get(&page.root()) {
        context(page, page.root(), first, last, owners, kinds, &spans, &mut steps);
    }
    steps
}

#[allow(clippy::too_many_arguments)]
fn context(
    page: &Page,
    ctx: usize,
    first: usize,
    last: usize,
    owners: &[Option<usize>],
    kinds: &[u32],
    spans: &HashMap<usize, (usize, usize)>,
    steps: &mut Vec<Step>,
) {
    let mut deferred: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut in_flow = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut i = first;
    while i <= last {
        // A command in the context's run whose node is not inside it (the list is not always in tree order there) is
        // drawn in flow: deferring it to a box outside the context would paint that box again, around it, forever.
        let mut layer = None;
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
            at = page.nodes[n].parent;
        }
        if !inside {
            layer = None;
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
    for &c in &in_flow[..own] {
        steps.push(Step { command: c, clip: false, pop: false });
    }
    let mut negative: Vec<&(usize, Vec<usize>)> = deferred.iter().filter(|d| z(page, d.0) < 0).collect();
    negative.sort_by_key(|d| z(page, d.0));
    for d in negative {
        layer(page, d.0, &d.1, owners, kinds, spans, steps);
    }
    for &c in &in_flow[own..] {
        steps.push(Step { command: c, clip: false, pop: false });
    }
    for d in deferred.iter().filter(|d| z(page, d.0) == 0) {
        layer(page, d.0, &d.1, owners, kinds, spans, steps);
    }
    let mut positive: Vec<&(usize, Vec<usize>)> = deferred.iter().filter(|d| z(page, d.0) > 0).collect();
    positive.sort_by_key(|d| z(page, d.0));
    for d in positive {
        layer(page, d.0, &d.1, owners, kinds, spans, steps);
    }
}

fn layer(
    page: &Page,
    node: usize,
    clips: &[usize],
    owners: &[Option<usize>],
    kinds: &[u32],
    spans: &HashMap<usize, (usize, usize)>,
    steps: &mut Vec<Step>,
) {
    for &c in clips {
        steps.push(Step { command: c, clip: true, pop: false });
    }
    let (first, last) = spans[&node];
    context(page, node, first, last, owners, kinds, spans, steps);
    for _ in clips {
        steps.push(Step { command: usize::MAX, clip: false, pop: true });
    }
}
