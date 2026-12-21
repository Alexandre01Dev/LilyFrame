//! The order a page is painted in, CSS 2 Appendix E's, from the core's display list (the C# host's LilyPaintOrder):
//! in each stacking context its own background and border, then positioned boxes of negative z-index, then in-flow
//! content in tree order, then positioned boxes of z-index auto or 0, then positive z-index; a positioned box is drawn
//! with everything in it, the clips around it applied again. A box faded as a whole (its group opacity) is a stacking
//! context too, everything of it between a layer's push and pop.

use std::collections::HashMap;

use crate::core;
use crate::page::Page;
use crate::style::{POSITION_ABSOLUTE, POSITION_RELATIVE, POSITION_STICKY};

mod prepared;

/// Only used for a view's first plan. Layout, glyphs and textures remain live. A different
/// command stream or stacking tree (including changes made by scripts) builds a fresh plan.
pub(crate) fn first_plan(
    store: &crate::prepared::Cache,
    page: &Page,
    owners: &[Option<usize>],
    kinds: &[u32],
    transformed: &HashMap<usize, bool>,
    steps: &mut Vec<Step>,
) {
    use crate::prepared::Part::Render;
    let Some(input) = prepared::key(page, owners, kinds, transformed) else {
        store.skipped(Render);
        return plan_into(page, owners, kinds, transformed, steps);
    };
    if let Some(bytes) = store.load(Render, &input)
        && let Some(cached) = prepared::decode(&bytes, page.nodes.len(), owners.len())
        && cached.iter().all(|s| !s.clip || kinds[s.command] == core::PAINT_PUSH_CLIP)
    {
        *steps = cached;
        return;
    }
    plan_into(page, owners, kinds, transformed, steps);
    store.save(Render, &input, &prepared::encode(steps));
}

/// Draw command `command`; or with `clip`, push that command's clip again; or with `pop`, pop one; or with `layer`,
/// open the layer of that node faded as a whole (its group opacity), or close it with `layer_end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub command: usize,
    pub clip: bool,
    pub pop: bool,
    pub layer: Option<usize>,
    pub layer_end: bool,
}

impl Step {
    fn draw(command: usize) -> Step {
        Step { command, clip: false, pop: false, layer: None, layer_end: false }
    }

    fn layer(node: usize, end: bool) -> Step {
        Step { command: usize::MAX, clip: false, pop: false, layer: Some(node), layer_end: end }
    }
}

/// Whether a node is painted as a positioned box (a stacking context of its own). `core_transformed`: for a node whose
/// transformation the core does not have yet, whether the core has it transformed.
pub(crate) fn positioned_as(page: &Page, n: usize, core_transformed: &HashMap<usize, bool>) -> bool {
    let node = &page.nodes[n];
    let transformed = core_transformed.get(&n).copied().unwrap_or_else(|| node.style.transformed());
    // A box faded as a whole is painted as if positioned with z-index 0 (CSS Color 4 §4); so is one its compiler marks
    // as a stacking context (document ABI 45).
    node.fixed
        || matches!(node.style.position(), POSITION_ABSOLUTE | POSITION_RELATIVE | POSITION_STICKY)
        || transformed
        || node.is_layer()
        || node.style.stacking_context()
}

fn z(page: &Page, n: usize) -> i32 {
    page.nodes[n].z_index.unwrap_or(0)
}

/// Whether a box painted as positioned is a stacking context of its own (CSS 2 §9.9.1): fixed, sticky (CSS Positioned
/// Layout 3 §3.4, as Chromium), transformed, faded as a whole, marked as one by its compiler (document ABI 45:
/// `isolation`, `contain: paint`, `will-change`...), or positioned with an integer z-index. A positioned box with
/// z-index auto is painted as if it were one, but the contexts inside it belong to the context it is in (Appendix E,
/// step 8): one of z-index 1 in it goes above a later sibling of z-index 0 (the diagnosis of VsCompiled's borders,
/// cause 4a: the line under the active editor tab drawn over the tab's fill).
pub(crate) fn real_context(page: &Page, n: usize, core_transformed: &HashMap<usize, bool>) -> bool {
    let node = &page.nodes[n];
    let transformed = core_transformed.get(&n).copied().unwrap_or_else(|| node.style.transformed());
    node.fixed
        || transformed
        || node.is_layer()
        || node.z_index.is_some()
        || node.style.stacking_context()
        || node.style.position() == POSITION_STICKY
}

/// Whether the context `r` in a positioned box with z-index auto `p` (none of its own) goes to the context `p` is in:
/// one of a positive z-index always; one of a negative z-index (under `p`'s own background) when `p`'s compiler marks
/// the stacking contexts the core does not see (document ABI 45), so that `p` without the marker is sure to be none.
/// Older pages do not say which positioned boxes `isolation: isolate` (or `contain: paint`, `will-change`) makes
/// contexts, and a negative one lifted out of such a box went under its background (fx-filters-shadows and
/// fx-transforms: a hero's darkening layer, `z-index: -1` in an isolated hero, drawn under the hero's photo).
fn belongs_outside(page: &Page, p: usize, r: usize) -> bool {
    let z = z(page, r);
    z > 0 || (z < 0 && page.nodes[p].contexts_marked)
}

/// The context a fixed box `n` not under a transformation is painted from: its nearest positioned ancestor `positioned`
/// (CSS 2 Appendix E: a positioned box of z-index auto or 0 is painted in tree order among the positioned boxes of the
/// context it is in), or, when it has a z-index of its own, its nearest stacking context `real` (`None`: the root). It is
/// painted there with no clip around it: the clips of the boxes between (a scrolling box it is in) do not hold it.
/// Painted from the root always, a fixed background (Discord's login artwork, in a scrolling positioned box) went over
/// the boxes positioned after it in that box, the login form among them.
fn hoist_host_of(page: &Page, n: usize, positioned: Option<usize>, real: Option<usize>) -> Option<usize> {
    let root = page.root();
    let host = if z(page, n) == 0 { positioned } else { real };
    host.filter(|&h| h != root)
}

/// Precomputed flat node tables for `plan_into`: O(1) subtree checks and jump pointers over positioned / real contexts,
/// with zero per-context hash tables.
struct Tables {
    spans: Vec<Option<Span>>,
    is_pos: Vec<bool>,
    is_real: Vec<bool>,
    is_hoisted: Vec<bool>,
    hoisted_list: Vec<usize>,
    /// The context each hoisted fixed box is painted from (`hoist_host`), by box; `None` for the root.
    hoist_host: Vec<Option<usize>>,
    tin: Vec<u32>,
    tout: Vec<u32>,
    interesting_self_or_parent: Vec<Option<usize>>,
    interesting_parent: Vec<Option<usize>>,
    real_self_or_parent: Vec<Option<usize>>,
    real_parent: Vec<Option<usize>>,
    seen: Vec<u32>,
    stamp: u32,
}

impl Tables {
    #[inline]
    fn inside(&self, node: usize, ctx: usize) -> bool {
        self.tin[node] >= self.tin[ctx] && self.tin[node] <= self.tout[ctx]
    }

    /// The outermost stacking context below `ctx` that `owner` is in (itself included), when it is in `ctx`.
    #[inline]
    fn outer_real(&self, owner: Option<usize>, ctx: usize) -> Option<usize> {
        let o = owner?;
        if !self.inside(o, ctx) {
            return None;
        }
        let ctx_tin = self.tin[ctx];
        let mut outer = None;
        let mut cur = self.real_self_or_parent[o];
        while let Some(n) = cur {
            if self.tin[n] <= ctx_tin {
                break;
            }
            outer = Some(n);
            cur = self.real_parent[n];
        }
        outer
    }
}

/// The contexts in `p`, a positioned box with z-index auto in `ctx`'s context, that are `ctx`'s (`real_context`,
/// `belongs_outside`), through such boxes only: deferred there with the clips open around them, `ctx`'s at `p`
/// (`outer`) and those of `p`'s run before them.
#[allow(clippy::too_many_arguments)]
fn lift_from(
    page: &Page,
    ctx: usize,
    p: usize,
    outer: &[usize],
    owners: &[Option<usize>],
    kinds: &[u32],
    tables: &mut Tables,
    stamp: u32,
    deferred: &mut Vec<(usize, Vec<usize>)>,
) {
    let Some(Span { first, last, .. }) = tables.spans[p] else { return };
    let mut open: Vec<usize> = Vec::new();
    let mut j = first;
    while j <= last {
        if let Some(r) = tables.outer_real(owners[j], ctx)
            && r != p
            && belongs_outside(page, p, r)
            && !tables.is_hoisted[r]
            && let Some(span) = tables.spans[r]
        {
            if tables.seen[r] != stamp {
                tables.seen[r] = stamp;
                let mut clips = outer.to_vec();
                clips.extend_from_slice(&open);
                deferred.push((r, clips));
            }
            j = if span.whole() { span.last + 1 } else { j + 1 };
            continue;
        }
        if kinds[j] == core::PAINT_PUSH_CLIP {
            open.push(j);
        } else if kinds[j] == core::PAINT_POP_CLIP {
            open.pop();
        }
        j += 1;
    }
}

/// The steps that paint the commands under the page's root in CSS's order.
/// A box's run: its first and last commands, and how many of those between are its own (the core's list is not always
/// in tree order: a fixed bar's commands early and late; a run holding others' commands is walked command by command
/// instead of skipped).
#[derive(Debug, Clone, Copy)]
struct Span {
    first: usize,
    last: usize,
    own: usize,
}

impl Span {
    fn whole(&self) -> bool {
        self.own == self.last - self.first + 1
    }
}

pub fn plan(page: &Page, owners: &[Option<usize>], kinds: &[u32], core_transformed: &HashMap<usize, bool>) -> Vec<Step> {
    let mut steps = Vec::with_capacity(owners.len() + 16);
    plan_into(page, owners, kinds, core_transformed, &mut steps);
    steps
}

pub fn plan_into(
    page: &Page,
    owners: &[Option<usize>],
    kinds: &[u32],
    core_transformed: &HashMap<usize, bool>,
    steps: &mut Vec<Step>,
) {
    steps.clear();
    let node_count = page.nodes.len();
    if node_count == 0 || owners.is_empty() {
        return;
    }
    let mut spans: Vec<Option<Span>> = vec![None; node_count];
    // Coalesce consecutive commands of the same owner to avoid walking the same ancestor chain repeatedly.
    let mut idx = 0;
    while idx < owners.len() {
        let owner = owners[idx];
        let mut end = idx + 1;
        while end < owners.len() && owners[end] == owner {
            end += 1;
        }
        if let Some(start_node) = owner {
            let last_idx = end - 1;
            let count = end - idx;
            let mut at = Some(start_node);
            while let Some(n) = at {
                match &mut spans[n] {
                    Some(s) => {
                        s.first = s.first.min(idx);
                        s.last = s.last.max(last_idx);
                        s.own += count;
                    }
                     slot @ None => *slot = Some(Span { first: idx, last: last_idx, own: count }),
                }
                at = page.nodes[n].parent;
            }
        }
        idx = end;
    }
    let Some(Span { first, last, .. }) = spans[page.root()] else { return };

    let mut is_pos = vec![false; node_count];
    let mut is_real = vec![false; node_count];
    let mut is_trans = vec![false; node_count];
    for n in 0..node_count {
        is_pos[n] = positioned_as(page, n, core_transformed);
        is_real[n] = real_context(page, n, core_transformed);
        is_trans[n] = core_transformed.get(&n).copied().unwrap_or_else(|| page.nodes[n].style.transformed());
    }

    // Iterative Euler tour (`tin`, `tout`) and jump pointers over `is_pos` / `is_hoisted` / `is_real` ancestors.
    let mut tin = vec![0u32; node_count];
    let mut tout = vec![0u32; node_count];
    let mut interesting_self_or_parent = vec![None; node_count];
    let mut interesting_parent = vec![None; node_count];
    let mut real_self_or_parent = vec![None; node_count];
    let mut real_parent = vec![None; node_count];
    let mut is_hoisted = vec![false; node_count];
    let mut hoisted_list = Vec::new();
    let mut hoist_host = vec![None; node_count];
    let mut timer = 0u32;
    let mut stack: Vec<(usize, bool, bool)> = Vec::new();
    let root = page.root();
    // Visit `root` first, then any disconnected roots if present.
    for start in std::iter::once(root).chain((0..node_count).filter(|&n| n != root && page.nodes[n].parent.is_none())) {
        if tin[start] != 0 {
            continue;
        }
        stack.push((start, false, false));
        while let Some((n, exiting, has_trans_anc)) = stack.pop() {
            if exiting {
                tout[n] = timer;
                continue;
            }
            timer += 1;
            tin[n] = timer;
            let p = page.nodes[n].parent;
            let ip = p.and_then(|par| interesting_self_or_parent[par]);
            if spans[n].is_some() && n != root && page.nodes[n].fixed && !has_trans_anc {
                is_hoisted[n] = true;
                hoisted_list.push(n);
                hoist_host[n] = hoist_host_of(page, n, ip, p.and_then(|par| real_self_or_parent[par]));
            }
            interesting_parent[n] = ip;
            interesting_self_or_parent[n] = if is_pos[n] || is_hoisted[n] { Some(n) } else { ip };

            let rp = p.and_then(|par| real_self_or_parent[par]);
            real_parent[n] = rp;
            real_self_or_parent[n] = if is_pos[n] && is_real[n] { Some(n) } else { rp };

            stack.push((n, true, has_trans_anc));
            let next_trans = has_trans_anc || is_trans[n];
            for &child in page.nodes[n].children.iter().rev() {
                if tin[child] == 0 {
                    stack.push((child, false, next_trans));
                }
            }
        }
    }

    let mut tables = Tables {
        spans,
        is_pos,
        is_real,
        is_hoisted,
        hoisted_list,
        hoist_host,
        tin,
        tout,
        interesting_self_or_parent,
        interesting_parent,
        real_self_or_parent,
        real_parent,
        seen: vec![0u32; node_count],
        stamp: 0,
    };
    steps.reserve(owners.len().saturating_add(16).saturating_sub(steps.len()));
    context(page, root, first, last, owners, kinds, &mut tables, steps);
}

#[allow(clippy::too_many_arguments)]
fn context(
    page: &Page,
    ctx: usize,
    first: usize,
    last: usize,
    owners: &[Option<usize>],
    kinds: &[u32],
    tables: &mut Tables,
    steps: &mut Vec<Step>,
) {
    tables.stamp = tables.stamp.wrapping_add(1);
    if tables.stamp == 0 {
        tables.seen.fill(0);
        tables.stamp = 1;
    }
    let stamp = tables.stamp;
    let mut deferred: Vec<(usize, Vec<usize>)> = Vec::new();
    // The fixed boxes hoisted to this context (`hoist_host`), with no clip around them: the root's, and those of a
    // positioned box they are in, among its positioned boxes in tree order.
    {
        let host = if ctx == page.root() { None } else { Some(ctx) };
        for idx in 0..tables.hoisted_list.len() {
            let h = tables.hoisted_list[idx];
            if tables.hoist_host[h] != host || (host.is_some() && !tables.inside(h, ctx)) {
                continue;
            }
            if tables.spans[h].is_some_and(|s| s.first >= first && s.last <= last || host.is_some()) && tables.seen[h] != stamp {
                tables.seen[h] = stamp;
                deferred.push((h, Vec::new()));
            }
        }
    }
    let mut in_flow = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    // A positioned box with z-index auto: the contexts in it that the context it is in paints (`belongs_outside`,
    // `lift_from`) are not painted here.
    let pseudo = ctx != page.root() && !tables.is_real[ctx];
    let ctx_tin = tables.tin[ctx];
    let mut i = first;
    while i <= last {
        // A command in the context's run whose node is not inside it (the list is not always in tree order there) is
        // drawn in flow: deferring it to a box outside the context would paint that box again, around it, forever.
        let mut layer = None;
        let mut lifted = None;
        let mut inside = false;
        if let Some(o) = owners[i]
            && tables.inside(o, ctx)
        {
            inside = true;
            if o != ctx {
                let mut cur = tables.interesting_self_or_parent[o];
                while let Some(n) = cur {
                    if tables.tin[n] <= ctx_tin {
                        break;
                    }
                    if tables.is_pos[n] {
                        layer = Some(n);
                    }
                    if tables.is_hoisted[n] {
                        lifted = Some(n);
                    }
                    cur = tables.interesting_parent[n];
                }
            }
        }
        if !inside {
            // Another box's command in this run (the list is not always in tree order): drawn by that box's context, which
            // walks its own run command by command; the page draws what has no node.
            if page.nodes[ctx].parent.is_some() {
                i += 1;
                continue;
            }
            layer = None;
            lifted = None;
        }
        // In a fixed box painted from the context it is hoisted to (the root, or a positioned box it is in): not here. That
        // box inside this context may draw nothing itself (empty, transparent): deferred below all the same, or nothing
        // would paint what is hoisted to it.
        if let Some(h) = lifted
            && !tables.hoist_host[h].is_some_and(|host| host != ctx && tables.inside(host, ctx))
            && let Some(span) = tables.spans[h]
            && span.last >= i
        {
            i = if span.whole() { span.last + 1 } else { i + 1 };
            continue;
        }
        // In a context lifted out of this positioned box with z-index auto: painted by the context it is in.
        if pseudo
            && inside
            && let Some(r) = tables.outer_real(owners[i], ctx)
            && belongs_outside(page, ctx, r)
            && let Some(span) = tables.spans[r]
            && span.last >= i
        {
            i = if span.whole() { span.last + 1 } else { i + 1 };
            continue;
        }
        if let Some(l) = layer
            && let Some(span) = tables.spans[l]
            && span.last >= i
        {
            // The clips open around it here (its own are pushed and popped inside its run).
            if tables.seen[l] != stamp {
                tables.seen[l] = stamp;
                deferred.push((l, open.clone()));
                // Positioned with z-index auto: the contexts in it that are this context's, deferred here too.
                if !tables.is_real[l] && !pseudo {
                    lift_from(page, ctx, l, &open, owners, kinds, tables, stamp, &mut deferred);
                }
            }
            // Its run skipped at once when it holds only its own commands; walked on otherwise, the others' drawn here.
            i = if span.whole() { span.last + 1 } else { i + 1 };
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
    // Layers of the same z-index in tree order (a hoisted fixed box among them).
    deferred.sort_by_key(|d| tables.spans[d.0].map_or(usize::MAX, |s| s.first));
    // A transformed context's transformation (document ABI 37): pushed before everything of it, its own box included, and
    // popped after its layers.
    let mut pop_transform = None;
    if !in_flow.is_empty() && kinds[in_flow[0]] == core::PAINT_PUSH_TRANSFORM && owners[in_flow[0]] == Some(ctx) {
        steps.push(Step::draw(in_flow[0]));
        in_flow.remove(0);
        if let Some(closing) = in_flow.iter().rposition(|&k| kinds[k] == core::PAINT_POP_TRANSFORM && owners[k] == Some(ctx)) {
            pop_transform = Some(in_flow.remove(closing));
        }
    }
    // A context faded as a whole: everything of it (its own box, its layers) one picture, inside its transformation.
    // (A filtered one too: its layer through its colour matrix.)
    let faded = page.nodes[ctx].is_layer();
    if faded {
        steps.push(Step::layer(ctx, false));
    }
    let mut own = 0;
    while own < in_flow.len()
        && owners[in_flow[own]] == Some(ctx)
        && matches!(kinds[in_flow[own]], core::PAINT_FILL | core::PAINT_BORDER)
    {
        own += 1;
    }
    for &c in &in_flow[..own] {
        steps.push(Step::draw(c));
    }
    let mut negative: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut zero: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut positive: Vec<(usize, Vec<usize>)> = Vec::new();
    for d in deferred {
        let dz = z(page, d.0);
        if dz < 0 {
            negative.push(d);
        } else if dz == 0 {
            zero.push(d);
        } else {
            positive.push(d);
        }
    }
    negative.sort_by_key(|d| z(page, d.0));
    for d in &negative {
        layer(page, d.0, &d.1, owners, kinds, tables, steps);
    }
    for &c in &in_flow[own..] {
        steps.push(Step::draw(c));
    }
    for d in &zero {
        layer(page, d.0, &d.1, owners, kinds, tables, steps);
    }
    positive.sort_by_key(|d| z(page, d.0));
    for d in &positive {
        layer(page, d.0, &d.1, owners, kinds, tables, steps);
    }
    if faded {
        steps.push(Step::layer(ctx, true));
    }
    if let Some(pop) = pop_transform {
        steps.push(Step::draw(pop));
    }
}

#[allow(clippy::too_many_arguments)]
fn layer(
    page: &Page,
    node: usize,
    clips: &[usize],
    owners: &[Option<usize>],
    kinds: &[u32],
    tables: &mut Tables,
    steps: &mut Vec<Step>,
) {
    for &c in clips {
        steps.push(Step { command: c, clip: true, pop: false, layer: None, layer_end: false });
    }
    let Span { first, last, .. } = tables.spans[node].unwrap();
    context(page, node, first, last, owners, kinds, tables, steps);
    for _ in clips {
        steps.push(Step { command: usize::MAX, clip: false, pop: true, layer: None, layer_end: false });
    }
}

/// Where each scrolling box's clip closes for the last time in `steps` (the step's index, by box): its bars are drawn
/// there, over everything it clips. The positioned boxes in it are painted after its in-flow content, its clip pushed
/// again around them (`layer`), so its own pop is not the last: drawn there, its bars went under them (a list's
/// positioned rows over its thumb). Chromium paints overlay bars after the descendants their scroller contains
/// (`PaintLayerScrollableArea`'s reordered overflow controls). Walks the clips as the view's paint loop does; `stack`
/// and `out` are buffers kept from frame to frame.
pub(crate) fn last_clip_closes(
    steps: &[Step],
    kinds: &[u32],
    owners: &[Option<usize>],
    scrolls: impl Fn(usize) -> bool,
    stack: &mut Vec<usize>,
    out: &mut HashMap<usize, usize>,
) {
    stack.clear();
    out.clear();
    for (k, step) in steps.iter().enumerate() {
        if step.layer.is_some() {
            continue;
        }
        let closed = if step.pop {
            stack.pop()
        } else if step.clip || kinds[step.command] == core::PAINT_PUSH_CLIP {
            stack.push(step.command);
            None
        } else if kinds[step.command] == core::PAINT_POP_CLIP {
            stack.pop()
        } else {
            None
        };
        if let Some(n) = closed.and_then(|c| owners[c]).filter(|&n| scrolls(n)) {
            out.insert(n, k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip_again(command: usize) -> Step {
        Step { command, clip: true, pop: false, layer: None, layer_end: false }
    }

    fn pop() -> Step {
        Step { command: usize::MAX, clip: false, pop: true, layer: None, layer_end: false }
    }

    #[test]
    fn a_scrolling_box_closes_last_after_the_positioned_boxes_it_clips() {
        // Box 1 scrolls: its clip (command 1), its in-flow row (2), its pop (3); a positioned row in it (4) painted
        // after, its clip pushed again around it (box 0's, 5, holds everything).
        let kinds = [core::PAINT_FILL, core::PAINT_PUSH_CLIP, core::PAINT_FILL, core::PAINT_POP_CLIP, core::PAINT_FILL, core::PAINT_PUSH_CLIP, core::PAINT_POP_CLIP];
        let owners = [Some(0), Some(1), Some(2), Some(1), Some(3), Some(0), Some(0)];
        let steps = [
            Step::draw(0),
            Step::draw(5),
            Step::draw(1),
            Step::draw(2),
            Step::draw(3),
            clip_again(1),
            Step::draw(4),
            pop(),
            Step::draw(6),
        ];
        let (mut stack, mut out) = (Vec::new(), HashMap::new());
        last_clip_closes(&steps, &kinds, &owners, |n| n == 1, &mut stack, &mut out);
        assert_eq!(out.get(&1), Some(&7), "after the positioned row, where its clip pushed again closes");
        assert_eq!(out.len(), 1, "only the boxes that scroll");
        // Without the positioned row: its own pop.
        let steps = [Step::draw(0), Step::draw(5), Step::draw(1), Step::draw(2), Step::draw(3), Step::draw(6)];
        last_clip_closes(&steps, &kinds, &owners, |n| n == 1, &mut stack, &mut out);
        assert_eq!(out.get(&1), Some(&4));
    }

    #[test]
    fn layers_and_unmatched_pops_do_not_move_the_clips() {
        let kinds = [core::PAINT_PUSH_CLIP, core::PAINT_FILL, core::PAINT_POP_CLIP, core::PAINT_POP_CLIP];
        let owners = [Some(1), Some(2), Some(1), Some(1)];
        let steps = [
            Step::layer(2, false),
            Step::draw(0),
            Step::draw(1),
            Step::layer(2, true),
            Step::draw(2),
            // A pop with nothing open: nothing closes (the view's loop skips it too).
            Step::draw(3),
            pop(),
        ];
        let (mut stack, mut out) = (Vec::new(), HashMap::new());
        last_clip_closes(&steps, &kinds, &owners, |_| true, &mut stack, &mut out);
        assert_eq!(out.get(&1), Some(&4));
        assert!(stack.is_empty());
    }
}
