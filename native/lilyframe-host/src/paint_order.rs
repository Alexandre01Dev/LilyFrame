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
    pub(crate) fn draw(command: usize) -> Step {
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
        || page.is_own_side(n)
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
        || page.is_own_side(n)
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

/// No node, in `Place`.
const NONE: u32 = u32::MAX;

fn node_at(n: u32) -> Option<usize> {
    (n != NONE).then_some(n as usize)
}

fn at_node(n: Option<usize>) -> u32 {
    n.map_or(NONE, |n| n as u32)
}

/// What `plan_into` finds of one node: its run, and its place among the contexts it is in.
#[derive(Debug, Clone, Copy)]
struct Place {
    span: Option<Span>,
    /// Its place in a walk of the tree, and that of the last box in it: whether a box is in another is two comparisons.
    tin: u32,
    tout: u32,
    /// The nearest positioned or hoisted box, itself included, and above it.
    interesting_self_or_parent: u32,
    interesting_parent: u32,
    /// The nearest stacking context, itself included, and above it.
    real_self_or_parent: u32,
    real_parent: u32,
    /// The context a hoisted fixed box is painted from (`hoist_host_of`); `NONE` for the root.
    hoist_host: u32,
    /// Whether a fixed box is painted from it.
    hosts: bool,
    seen: u32,
    /// How many transformations it pushes in the commands planned: more than one for a box the columns cut, drawn part
    /// after part (`parts`).
    turns: u32,
    pos: bool,
    real: bool,
    hoisted: bool,
}

const NO_PLACE: Place = Place {
    span: None,
    tin: 0,
    tout: 0,
    interesting_self_or_parent: NONE,
    interesting_parent: NONE,
    real_self_or_parent: NONE,
    real_parent: NONE,
    hoist_host: NONE,
    hosts: false,
    seen: 0,
    turns: 0,
    pos: false,
    real: false,
    hoisted: false,
};

/// The places of the nodes that draw something, or hold one that does (`touched`), kept from a plan to the next: a page
/// draws a few hundred boxes of its ten thousand, and a list that scrolls is planned again at each frame.
#[derive(Default)]
struct Tables {
    places: Vec<Place>,
    touched: Vec<usize>,
    hoisted_list: Vec<usize>,
    stamp: u32,
}

thread_local! {
    static TABLES: std::cell::RefCell<Tables> = std::cell::RefCell::default();
}

impl Tables {
    /// Ready for a page of `node_count` nodes; what the last plan left is gone (`give_back`).
    fn take(node_count: usize) -> Tables {
        let mut tables = TABLES.with(|kept| kept.try_borrow_mut().map(|mut kept| std::mem::take(&mut *kept)).unwrap_or_default());
        tables.places.resize(node_count, NO_PLACE);
        tables
    }

    fn give_back(mut self) {
        for &n in &self.touched {
            self.places[n] = NO_PLACE;
        }
        self.touched.clear();
        self.hoisted_list.clear();
        self.stamp = 0;
        if self.places.capacity() > 4096 && self.places.capacity() > 4 * self.places.len() {
            self.places.shrink_to_fit();
        }
        TABLES.with(|kept| {
            if let Ok(mut kept) = kept.try_borrow_mut() {
                *kept = self;
            }
        });
    }

    fn span(&self, node: usize) -> Option<Span> {
        self.places[node].span
    }

    #[inline]
    fn inside(&self, node: usize, ctx: usize) -> bool {
        let (node, ctx) = (&self.places[node], &self.places[ctx]);
        node.tin >= ctx.tin && node.tin <= ctx.tout
    }

    /// The outermost stacking context below `ctx` that `owner` is in (itself included), when it is in `ctx`.
    #[inline]
    fn outer_real(&self, owner: Option<usize>, ctx: usize) -> Option<usize> {
        let o = owner?;
        if !self.inside(o, ctx) {
            return None;
        }
        let ctx_tin = self.places[ctx].tin;
        let mut outer = None;
        let mut cur = node_at(self.places[o].real_self_or_parent);
        while let Some(n) = cur {
            let place = &self.places[n];
            if place.tin <= ctx_tin {
                break;
            }
            outer = Some(n);
            cur = node_at(place.real_parent);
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
    let Some(Span { first, last, .. }) = tables.span(p) else { return };
    let mut open: Vec<usize> = Vec::new();
    let mut j = first;
    while j <= last {
        if let Some(r) = tables.outer_real(owners[j], ctx)
            && r != p
            && belongs_outside(page, p, r)
            && !tables.places[r].hoisted
            && let Some(span) = tables.span(r)
        {
            if tables.places[r].seen != stamp {
                tables.places[r].seen = stamp;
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
    let mut tables = Tables::take(node_count);
    spans(page, owners, kinds, (0, owners.len() - 1), None, &mut tables);
    let root = page.root();
    if let Some(Span { first, last, .. }) = tables.span(root) {
        place_nodes(page, core_transformed, &mut tables);
        steps.reserve(owners.len().saturating_add(16).saturating_sub(steps.len()));
        context(page, root, first, last, owners, kinds, &mut tables, steps);
    }
    tables.give_back();
}

/// The runs of the commands from `first` to `last`, of the boxes they are of and all those around them (`within`: up to that
/// box, of those in it alone, all of them known already).
fn spans(page: &Page, owners: &[Option<usize>], kinds: &[u32], (first, last): (usize, usize), within: Option<usize>, tables: &mut Tables) {
    // Coalesce consecutive commands of the same owner to avoid walking the same ancestor chain repeatedly.
    let mut idx = first;
    while idx <= last {
        let owner = owners[idx];
        let mut end = idx + 1;
        while end <= last && owners[end] == owner {
            end += 1;
        }
        if let Some(start_node) = owner.filter(|&o| within.is_none_or(|within| tables.inside(o, within))) {
            tables.places[start_node].turns += kinds[idx..end].iter().filter(|&&kind| kind == core::PAINT_PUSH_TRANSFORM).count() as u32;
            let last_idx = end - 1;
            let count = end - idx;
            let mut at = Some(start_node);
            while let Some(n) = at {
                match &mut tables.places[n].span {
                    Some(s) => {
                        s.first = s.first.min(idx);
                        s.last = s.last.max(last_idx);
                        s.own += count;
                    }
                    slot @ None => {
                        *slot = Some(Span { first: idx, last: last_idx, own: count });
                        if within.is_none() {
                            tables.touched.push(n);
                        }
                    }
                }
                at = page.nodes[n].parent.filter(|_| within != Some(n));
            }
        }
        idx = end;
    }
}

/// The runs of a transformed box's parts, from each push of its transformation to its pop: more than one for a box the
/// columns cut, which the core draws whole for each of its fragments, through the transformation about that one. All its own
/// commands are in them; none are given otherwise.
fn parts(ctx: usize, (first, last): (usize, usize), owners: &[Option<usize>], kinds: &[u32], tables: &Tables) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    if tables.places[ctx].turns < 2 {
        return parts;
    }
    let mut from = None;
    for at in (first..=last).filter(|&at| owners[at] == Some(ctx)) {
        match (kinds[at], from) {
            (core::PAINT_PUSH_TRANSFORM, None) => from = Some(at),
            (core::PAINT_POP_TRANSFORM, Some(push)) => {
                parts.push((push, at));
                from = None;
            }
            (core::PAINT_PUSH_TRANSFORM, Some(_)) | (_, None) => return Vec::new(),
            _ => {}
        }
    }
    if from.is_some() { Vec::new() } else { parts }
}

/// A box drawn part after part: each planned by itself, its layers with it, between its push and its pop.
#[allow(clippy::too_many_arguments)]
fn context_in_parts(
    page: &Page,
    ctx: usize,
    parts: &[(usize, usize)],
    owners: &[Option<usize>],
    kinds: &[u32],
    tables: &mut Tables,
    steps: &mut Vec<Step>,
) {
    let Some(whole) = tables.places[ctx].span else { return };
    let mut before = (whole.first, whole.last);
    for &part in parts {
        forget(page, owners, before, ctx, tables);
        spans(page, owners, kinds, part, Some(ctx), tables);
        context(page, ctx, part.0, part.1, owners, kinds, tables, steps);
        before = part;
    }
    tables.places[ctx].span = Some(whole);
}

/// Takes back the runs that the commands from `first` to `last` gave to `ctx` and to what is in it (`spans`).
fn forget(page: &Page, owners: &[Option<usize>], (first, last): (usize, usize), ctx: usize, tables: &mut Tables) {
    for &owner in owners[first..=last].iter().flatten() {
        if !tables.inside(owner, ctx) {
            continue;
        }
        let mut at = Some(owner);
        // (Those around one with none have none either.)
        while let Some(n) = at.filter(|&n| tables.places[n].span.is_some()) {
            (tables.places[n].span, tables.places[n].turns) = (None, 0);
            at = page.nodes[n].parent.filter(|_| n != ctx);
        }
    }
}

/// The places of the nodes that have a run, among the contexts they are in: an iterative walk of the tree (`tin`, `tout`)
/// and the jumps over the ancestors that are no context.
fn place_nodes(page: &Page, core_transformed: &HashMap<usize, bool>, tables: &mut Tables) {
    let root = page.root();
    let places = &mut tables.places;
    for &n in &tables.touched {
        places[n].pos = positioned_as(page, n, core_transformed);
        places[n].real = real_context(page, n, core_transformed);
    }
    let mut timer = 0u32;
    let mut stack: Vec<(usize, bool, bool)> = Vec::new();
    // Visit `root` first, then any disconnected roots if present.
    for start in std::iter::once(root).chain(tables.touched.iter().copied().filter(|&n| n != root && page.nodes[n].parent.is_none())) {
        if places[start].tin != 0 {
            continue;
        }
        stack.push((start, false, false));
        while let Some((n, exiting, has_trans_anc)) = stack.pop() {
            if exiting {
                places[n].tout = timer;
                continue;
            }
            timer += 1;
            let above = page.nodes[n].parent.map(|p| places[p]);
            let ip = above.and_then(|p| node_at(p.interesting_self_or_parent));
            let rp = above.and_then(|p| node_at(p.real_self_or_parent));
            let place = &mut places[n];
            place.tin = timer;
            if n != root && page.nodes[n].fixed && !has_trans_anc {
                place.hoisted = true;
                let host = hoist_host_of(page, n, ip, rp);
                place.hoist_host = at_node(host);
                tables.hoisted_list.push(n);
                if let Some(host) = host {
                    places[host].hosts = true;
                }
            }
            let place = &mut places[n];
            place.interesting_parent = at_node(ip);
            place.interesting_self_or_parent = if place.pos || place.hoisted { n as u32 } else { at_node(ip) };
            place.real_parent = at_node(rp);
            place.real_self_or_parent = if place.pos && place.real { n as u32 } else { at_node(rp) };

            stack.push((n, true, has_trans_anc));
            let next_trans =
                has_trans_anc || core_transformed.get(&n).copied().unwrap_or_else(|| page.nodes[n].style.transformed());
            for &child in page.nodes[n].children.iter().rev() {
                if places[child].span.is_some() && places[child].tin == 0 {
                    stack.push((child, false, next_trans));
                }
            }
        }
    }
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
    let parts = parts(ctx, (first, last), owners, kinds, tables);
    if parts.len() > 1 {
        return context_in_parts(page, ctx, &parts, owners, kinds, tables, steps);
    }
    tables.stamp = tables.stamp.wrapping_add(1);
    if tables.stamp == 0 {
        for &n in &tables.touched {
            tables.places[n].seen = 0;
        }
        tables.stamp = 1;
    }
    let stamp = tables.stamp;
    let mut deferred: Vec<(usize, Vec<usize>)> = Vec::new();
    // The fixed boxes hoisted to this context (`hoist_host`), with no clip around them: the root's, and those of a
    // positioned box they are in, among its positioned boxes in tree order.
    // (Each fixed box is a context too: thousands of them each looked at all of them.)
    if ctx == page.root() || tables.places[ctx].hosts {
        let host = if ctx == page.root() { None } else { Some(ctx) };
        for idx in 0..tables.hoisted_list.len() {
            let h = tables.hoisted_list[idx];
            if node_at(tables.places[h].hoist_host) != host || (host.is_some() && !tables.inside(h, ctx)) {
                continue;
            }
            if tables.span(h).is_some_and(|s| s.first >= first && s.last <= last || host.is_some()) && tables.places[h].seen != stamp {
                tables.places[h].seen = stamp;
                deferred.push((h, Vec::new()));
            }
        }
    }
    let mut in_flow = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    // A positioned box with z-index auto: the contexts in it that the context it is in paints (`belongs_outside`,
    // `lift_from`) are not painted here.
    let pseudo = ctx != page.root() && !tables.places[ctx].real;
    let ctx_tin = tables.places[ctx].tin;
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
                let mut cur = node_at(tables.places[o].interesting_self_or_parent);
                while let Some(n) = cur {
                    if tables.places[n].tin <= ctx_tin {
                        break;
                    }
                    if tables.places[n].pos {
                        layer = Some(n);
                    }
                    if tables.places[n].hoisted {
                        lifted = Some(n);
                    }
                    cur = node_at(tables.places[n].interesting_parent);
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
            && !node_at(tables.places[h].hoist_host).is_some_and(|host| host != ctx && tables.inside(host, ctx))
            && let Some(span) = tables.span(h)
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
            && let Some(span) = tables.span(r)
            && span.last >= i
        {
            i = if span.whole() { span.last + 1 } else { i + 1 };
            continue;
        }
        if let Some(l) = layer
            && let Some(span) = tables.span(l)
            && span.last >= i
        {
            // The clips open around it here (its own are pushed and popped inside its run).
            if tables.places[l].seen != stamp {
                tables.places[l].seen = stamp;
                deferred.push((l, open.clone()));
                // Positioned with z-index auto: the contexts in it that are this context's, deferred here too.
                if !tables.places[l].real && !pseudo {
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
    deferred.sort_by_key(|d| tables.span(d.0).map_or(usize::MAX, |s| s.first));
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
    let Span { first, last, .. } = tables.span(node).unwrap();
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

/// For each step, what a frame needs to know of its clip without walking the steps again (they change with the plan
/// only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClipStep {
    /// Of a step that opens a clip: the step that closes it, when the two are in the same layer and transformation (all
    /// between them can then be passed over at once). `NONE` for any other step.
    pub closed_at: u32,
    /// Of a step that closes a clip: whether its box's clip closes there for the last time (`last_clip_closes`).
    pub last: bool,
}

impl ClipStep {
    pub(crate) const NONE: u32 = u32::MAX;
}

pub(crate) fn clip_steps(steps: &[Step], kinds: &[u32], owners: &[Option<usize>]) -> Vec<ClipStep> {
    let mut out = vec![ClipStep { closed_at: ClipStep::NONE, last: false }; steps.len()];
    let (mut stack, mut closes) = (Vec::new(), HashMap::new());
    last_clip_closes(steps, kinds, owners, |_| true, &mut stack, &mut closes);
    for &k in closes.values() {
        out[k].last = true;
    }
    // Each clip open: its step, and how many layers and transformations were.
    let mut open: Vec<(usize, i32, i32)> = Vec::new();
    let (mut layers, mut matrices) = (0i32, 0i32);
    for (k, step) in steps.iter().enumerate() {
        if step.layer.is_some() {
            layers += if step.layer_end { -1 } else { 1 };
            continue;
        }
        let kind = if step.pop { core::PAINT_POP_CLIP } else if step.clip { core::PAINT_PUSH_CLIP } else { kinds[step.command] };
        match kind {
            core::PAINT_PUSH_CLIP => open.push((k, layers, matrices)),
            core::PAINT_POP_CLIP => {
                if let Some((from, l, m)) = open.pop()
                    && (l, m) == (layers, matrices)
                {
                    out[from].closed_at = u32::try_from(k).unwrap_or(ClipStep::NONE);
                }
            }
            core::PAINT_PUSH_TRANSFORM => matrices += 1,
            core::PAINT_POP_TRANSFORM => matrices -= 1,
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_knows_the_step_that_closes_it() {
        use crate::core::{PAINT_FILL, PAINT_POP_CLIP, PAINT_POP_TRANSFORM, PAINT_PUSH_CLIP, PAINT_PUSH_TRANSFORM};
        // Box 0's clip holds box 1's, which holds a turned box with a clip of its own; box 1's clip is pushed again
        // after, with a layer opened in it and closed out of it.
        let kinds = [
            PAINT_PUSH_CLIP, PAINT_PUSH_CLIP, PAINT_PUSH_TRANSFORM, PAINT_PUSH_CLIP, PAINT_FILL, PAINT_POP_CLIP,
            PAINT_POP_TRANSFORM, PAINT_POP_CLIP, PAINT_POP_CLIP,
        ];
        let owners = [0, 1, 2, 2, 3, 2, 2, 1, 0].map(Some);
        let mut steps: Vec<Step> = (0..8).map(Step::draw).collect();
        steps.extend([clip_again(1), Step::layer(4, false), pop(), Step::layer(4, true), Step::draw(8)]);
        let found = clip_steps(&steps, &kinds, &owners);
        let closed: Vec<Option<u32>> = found.iter().map(|c| (c.closed_at != ClipStep::NONE).then_some(c.closed_at)).collect();
        assert_eq!(closed[..8], [Some(12), Some(7), None, Some(5), None, None, None, None]);
        assert_eq!(closed[8..], [None; 5], "a layer open across the end of a clip: walked, not passed over");
        let last: Vec<usize> = found.iter().enumerate().filter(|(_, c)| c.last).map(|(k, _)| k).collect();
        assert_eq!(last, [5, 10, 12], "box 1's clip closes for the last time where it was pushed again");
    }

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
