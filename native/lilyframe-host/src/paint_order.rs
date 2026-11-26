//! The order a page is painted in, CSS 2 Appendix E's, from the core's display list (the C# host's LilyPaintOrder):
//! in each stacking context its own background and border, then positioned boxes of negative z-index, then in-flow
//! content in tree order, then positioned boxes of z-index auto or 0, then positive z-index; a positioned box is drawn
//! with everything in it, the clips around it applied again. A box faded as a whole (its group opacity) is a stacking
//! context too, everything of it between a layer's push and pop.

use std::collections::{HashMap, HashSet};

use crate::core;
use crate::page::Page;
use crate::style::{POSITION_ABSOLUTE, POSITION_RELATIVE, POSITION_STICKY};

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

/// The outermost stacking context below `ctx` that command `owner`'s node is in (itself included), when it is in `ctx`.
fn outer_real(page: &Page, owner: Option<usize>, ctx: usize, core_transformed: &HashMap<usize, bool>) -> Option<usize> {
    let mut outer = None;
    let mut at = owner;
    while let Some(n) = at {
        if n == ctx {
            return outer;
        }
        if positioned_as(page, n, core_transformed) && real_context(page, n, core_transformed) {
            outer = Some(n);
        }
        at = page.nodes[n].parent;
    }
    None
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
    spans: &HashMap<usize, Span>,
    core_transformed: &HashMap<usize, bool>,
    hoisted: &HashSet<usize>,
    waiting: &mut HashSet<usize>,
    deferred: &mut Vec<(usize, Vec<usize>)>,
) {
    let Some(&Span { first, last, .. }) = spans.get(&p) else { return };
    let mut open: Vec<usize> = Vec::new();
    let mut j = first;
    while j <= last {
        if let Some(r) = outer_real(page, owners[j], ctx, core_transformed)
            && r != p
            && belongs_outside(page, p, r)
            && !hoisted.contains(&r)
            && let Some(span) = spans.get(&r)
        {
            if waiting.insert(r) {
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
    let mut spans: HashMap<usize, Span> = HashMap::new();
    for (i, owner) in owners.iter().enumerate() {
        let mut at = *owner;
        while let Some(n) = at {
            spans
                .entry(n)
                .and_modify(|s| *s = Span { first: s.first.min(i), last: s.last.max(i), own: s.own + 1 })
                .or_insert(Span { first: i, last: i, own: 1 });
            at = page.nodes[n].parent;
        }
    }
    // A fixed box whose containing block is the viewport (no transformed ancestor): painted from the root, none of its
    // ancestors' clips around it (overflow clips only what its containing block holds: a menu at the window's edge
    // left a narrow, clipped column).
    let hoisted: HashSet<usize> = spans
        .keys()
        .copied()
        .filter(|&n| n != page.root() && page.nodes[n].fixed && !transformed_ancestor(page, n, core_transformed))
        .collect();
    let mut steps = Vec::with_capacity(owners.len() + 16);
    if let Some(&Span { first, last, .. }) = spans.get(&page.root()) {
        context(page, page.root(), first, last, owners, kinds, &spans, core_transformed, &hoisted, &mut steps);
    }
    steps
}

/// Whether an ancestor of `n` is transformed (it is then the containing block of a fixed box in it).
fn transformed_ancestor(page: &Page, n: usize, core_transformed: &HashMap<usize, bool>) -> bool {
    let mut at = page.nodes[n].parent;
    while let Some(a) = at {
        if core_transformed.get(&a).copied().unwrap_or_else(|| page.nodes[a].style.transformed()) {
            return true;
        }
        at = page.nodes[a].parent;
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn context(
    page: &Page,
    ctx: usize,
    first: usize,
    last: usize,
    owners: &[Option<usize>],
    kinds: &[u32],
    spans: &HashMap<usize, Span>,
    core_transformed: &HashMap<usize, bool>,
    hoisted: &HashSet<usize>,
    steps: &mut Vec<Step>,
) {
    let mut deferred: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut waiting: HashSet<usize> = HashSet::new();
    // The root paints the fixed boxes hoisted to it, with no clip around them.
    if ctx == page.root() {
        for &h in hoisted {
            if spans.get(&h).is_some_and(|s| s.first >= first && s.last <= last) && waiting.insert(h) {
                deferred.push((h, Vec::new()));
            }
        }
    }
    let mut in_flow = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    // A positioned box with z-index auto: the contexts in it that the context it is in paints (`belongs_outside`,
    // `lift_from`) are not painted here.
    let pseudo = ctx != page.root() && !real_context(page, ctx, core_transformed);
    let mut i = first;
    while i <= last {
        // A command in the context's run whose node is not inside it (the list is not always in tree order there) is
        // drawn in flow: deferring it to a box outside the context would paint that box again, around it, forever.
        let mut layer = None;
        let mut lifted = None;
        let mut at = owners[i];
        let mut inside = false;
        while let Some(n) = at {
            if n == ctx {
                inside = true;
                break;
            }
            if positioned_as(page, n, core_transformed) {
                layer = Some(n);
            }
            if hoisted.contains(&n) {
                lifted = Some(n);
            }
            at = page.nodes[n].parent;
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
        // In a fixed box painted from the root: not here.
        if let Some(h) = lifted
            && let Some(span) = spans.get(&h)
            && span.last >= i
        {
            i = if span.whole() { span.last + 1 } else { i + 1 };
            continue;
        }
        // In a context lifted out of this positioned box with z-index auto: painted by the context it is in.
        if pseudo
            && inside
            && let Some(r) = outer_real(page, owners[i], ctx, core_transformed)
            && belongs_outside(page, ctx, r)
            && let Some(span) = spans.get(&r)
            && span.last >= i
        {
            i = if span.whole() { span.last + 1 } else { i + 1 };
            continue;
        }
        if let Some(l) = layer
            && let Some(span) = spans.get(&l)
            && span.last >= i
        {
            // The clips open around it here (its own are pushed and popped inside its run).
            if waiting.insert(l) {
                deferred.push((l, open.clone()));
                // Positioned with z-index auto: the contexts in it that are this context's, deferred here too.
                if !real_context(page, l, core_transformed) && !pseudo {
                    lift_from(
                        page,
                        ctx,
                        l,
                        &open,
                        owners,
                        kinds,
                        spans,
                        core_transformed,
                        hoisted,
                        &mut waiting,
                        &mut deferred,
                    );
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
    deferred.sort_by_key(|d| spans.get(&d.0).map_or(usize::MAX, |s| s.first));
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
    let mut negative: Vec<&(usize, Vec<usize>)> = deferred.iter().filter(|d| z(page, d.0) < 0).collect();
    negative.sort_by_key(|d| z(page, d.0));
    for d in negative {
        layer(page, d.0, &d.1, owners, kinds, spans, core_transformed, hoisted, steps);
    }
    for &c in &in_flow[own..] {
        steps.push(Step::draw(c));
    }
    for d in deferred.iter().filter(|d| z(page, d.0) == 0) {
        layer(page, d.0, &d.1, owners, kinds, spans, core_transformed, hoisted, steps);
    }
    let mut positive: Vec<&(usize, Vec<usize>)> = deferred.iter().filter(|d| z(page, d.0) > 0).collect();
    positive.sort_by_key(|d| z(page, d.0));
    for d in positive {
        layer(page, d.0, &d.1, owners, kinds, spans, core_transformed, hoisted, steps);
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
    spans: &HashMap<usize, Span>,
    core_transformed: &HashMap<usize, bool>,
    hoisted: &HashSet<usize>,
    steps: &mut Vec<Step>,
) {
    for &c in clips {
        steps.push(Step { command: c, clip: true, pop: false, layer: None, layer_end: false });
    }
    let Span { first, last, .. } = spans[&node];
    context(page, node, first, last, owners, kinds, spans, core_transformed, hoisted, steps);
    for _ in clips {
        steps.push(Step { command: usize::MAX, clip: false, pop: true, layer: None, layer_end: false });
    }
}
