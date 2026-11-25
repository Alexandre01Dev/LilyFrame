//! The bundle's state sections (the C# `LilyBundle.Write`): what hovering, pressing and focusing each node patches
//! (`STAT`), and what the page is at each range of window widths it is styled differently at (`MDIA`), each from the
//! page at rest, as records of the nodes that differ.

use crate::compiler::CompiledPage;
use crate::node::NodeId;
use crate::record::{record, Writer};
use std::collections::{HashMap, HashSet};

/// The window widths a bundle's media ranges cover (`LilyBundleOptions.NarrowestViewport`, `WidestViewport`).
pub const NARROWEST_VIEWPORT: f64 = 200.0;
pub const WIDEST_VIEWPORT: f64 = 3840.0;

/// A page's states as a bundle carries them.
#[derive(Default)]
pub struct StateSections {
    /// Each distinct delta: its count, then each node's place and record.
    pub deltas: Vec<Vec<u8>>,
    /// For each node: the delta hovering it, pressing it, focusing it from the keyboard, focusing it otherwise (-1 none).
    pub hover: Vec<i32>,
    pub active: Vec<i32>,
    pub focus_visible: Vec<i32>,
    pub focus_hidden: Vec<i32>,
    /// Each range of window widths the page differs at (from, to excluded), and its delta.
    pub media: Vec<(f64, f64, Vec<u8>)>,
    pub notes: Vec<String>,
    /// Why the page cannot be shown with its states: one gives an element past the core's depth what flattening would
    /// lose (`record::with_flattened`; the C# LilyBundle throws then).
    pub refusal: Option<String>,
}

impl StateSections {
    /// The `STAT` section's body.
    pub fn stat(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.i32(self.deltas.len() as i32);
        for delta in &self.deltas {
            w.raw(delta);
        }
        for map in [&self.hover, &self.active, &self.focus_visible, &self.focus_hidden] {
            w.i32(map.len() as i32);
            for &d in map {
                w.i32(d);
            }
        }
        w.bytes
    }

    /// The `MDIA` section's body: each range's delta packed apart (zlib), as `pack` packs it.
    pub fn mdia_with(&self, pack: impl Fn(&[u8]) -> Vec<u8>) -> Vec<u8> {
        let mut w = Writer::default();
        w.i32(self.media.len() as i32);
        for (from, to, delta) in &self.media {
            w.f64(*from);
            w.f64(*to);
            let packed = pack(delta);
            w.i32(packed.len() as i32);
            w.raw(&packed);
        }
        w.bytes
    }

    /// The `MDIA` section's body, each delta in stored zlib blocks.
    pub fn mdia(&self) -> Vec<u8> {
        self.mdia_with(crate::zlib::pack_stored)
    }
}

fn delta_bytes(entries: &[(i32, Vec<u8>)]) -> Vec<u8> {
    let mut w = Writer::default();
    w.i32(entries.len() as i32);
    for (node, record) in entries {
        w.i32(*node);
        w.raw(record);
    }
    w.bytes
}

/// The records of the patched nodes of the page that differ from rest, in the page's order; with what flattening puts
/// beside a patched node past the core's depth, and why a patch there cannot be shown (`record::with_flattened`).
fn entries(page: &CompiledPage, patched: &HashSet<NodeId>, index: &HashMap<NodeId, i32>, rest: &[Vec<u8>], refusal: &mut Option<String>) -> Vec<(i32, Vec<u8>)> {
    let (all, why) = crate::record::with_flattened(&page.tree, patched);
    if refusal.is_none() {
        *refusal = why;
    }
    let mut entries: Vec<(i32, Vec<u8>)> = all
        .iter()
        .filter_map(|n| index.get(n).map(|&i| (i, record(&page.tree, *n, index))))
        .filter(|(i, r)| *r != rest[*i as usize])
        .collect();
    entries.sort_by_key(|e| e.0);
    entries
}

/// The state sections of the page under `root` (its viewport node), compiled for a window of `width` by `height`.
pub fn state_sections(page: &mut CompiledPage, root: NodeId, width: f64, height: f64) -> StateSections {
    let nodes = page.tree.descendants_and_self(root);
    let index: HashMap<NodeId, i32> = nodes.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    let rest: Vec<Vec<u8>> = nodes.iter().map(|&n| record(&page.tree, n, &index)).collect();
    let mut s = StateSections {
        hover: vec![-1; nodes.len()],
        active: vec![-1; nodes.len()],
        focus_visible: vec![-1; nodes.len()],
        focus_hidden: vec![-1; nodes.len()],
        ..Default::default()
    };
    if !page.has_states() {
        return s;
    }
    let mut known: HashMap<Vec<u8>, i32> = HashMap::new();
    // By the nodes patched: a state that only gives a node animations (or takes them away) restyles nothing, but FrogLight
    // starts or stops them from its delta (the C# LilyBundle).
    let mut delta = |page: &mut CompiledPage, s: &mut StateSections, (_, patched): (usize, HashSet<NodeId>)| -> i32 {
        if patched.is_empty() {
            page.apply_states(None, None, None, false);
            return -1;
        }
        let entries = entries(page, &patched, &index, &rest, &mut s.refusal);
        page.apply_states(None, None, None, false);
        if entries.is_empty() {
            return -1;
        }
        let bytes = delta_bytes(&entries);
        if let Some(&number) = known.get(&bytes) {
            return number;
        }
        let number = s.deltas.len() as i32;
        s.deltas.push(bytes.clone());
        known.insert(bytes, number);
        number
    };
    for (i, &n) in nodes.iter().enumerate() {
        if page.tree[n].text.is_some() {
            continue;
        }
        let r = page.apply_states(Some(n), None, None, false);
        let d = delta(page, &mut s, r);
        s.hover[i] = d;
        let r = page.apply_states(None, Some(n), None, false);
        let d = delta(page, &mut s, r);
        s.active[i] = d;
        if page.tree[n].is_focusable() || page.tree[n].field.is_some() {
            let r = page.apply_states(None, None, Some(n), true);
            let d = delta(page, &mut s, r);
            s.focus_visible[i] = d;
            let r = page.apply_states(None, None, Some(n), false);
            let d = delta(page, &mut s, r);
            s.focus_hidden[i] = d;
        }
    }
    // The page at each range of window widths it is styled differently at, at the compiled height: what a resize to
    // that width patches, from rest.
    let (w0, h0) = (width, height);
    let mut variants: HashMap<u64, Option<Vec<u8>>> = HashMap::new();
    let mut media_refusal = None;
    let mut key = |page: &mut CompiledPage, width: f64| -> Option<Vec<u8>> {
        if let Some(known) = variants.get(&width.to_bits()) {
            return known.clone();
        }
        let mut bytes = None;
        let (_, patched) = page.resize(width, h0);
        if !patched.is_empty() {
            let entries = entries(page, &patched, &index, &rest, &mut media_refusal);
            if !entries.is_empty() {
                bytes = Some(delta_bytes(&entries));
            }
        }
        page.resize(w0, h0);
        variants.insert(width.to_bits(), bytes.clone());
        bytes
    };
    // Exact where a media condition flips; a page sized in viewport units is sampled besides.
    let mut boundaries = page.media_breaks(h0, NARROWEST_VIEWPORT, WIDEST_VIEWPORT);
    let viewport_units = page.uses_viewport_units();
    if viewport_units {
        let mut sample = NARROWEST_VIEWPORT;
        while sample <= WIDEST_VIEWPORT {
            boundaries.push(sample);
            sample += if (320.0..2560.0).contains(&sample) { 10.0 } else { 40.0 };
        }
    }
    let mut inner: Vec<f64> = Vec::new();
    for b in boundaries.into_iter().filter(|&b| b > NARROWEST_VIEWPORT) {
        if !inner.contains(&b) {
            inner.push(b);
        }
    }
    inner.sort_by(f64::total_cmp);
    let mut edges = vec![NARROWEST_VIEWPORT];
    edges.extend(inner);
    edges.push(WIDEST_VIEWPORT + 1.0);
    for r in 0..edges.len() - 1 {
        let (from, to) = (edges[r], edges[r + 1]);
        if w0 >= from && w0 < to {
            continue; // the page as compiled
        }
        let Some(bytes) = key(page, from) else { continue };
        if let Some(last) = s.media.last_mut() {
            if last.1 == from && key(page, last.0).as_ref() == Some(&bytes) {
                last.1 = to;
                continue;
            }
        }
        s.media.push((from, to, bytes));
    }
    drop(key);
    if s.refusal.is_none() {
        s.refusal = media_refusal;
    }
    if viewport_units {
        s.notes.push(format!("the page sizes boxes in viewport units: {} width ranges (sampled), at the compiled height ({h0} px)", s.media.len()));
    }
    page.apply_states(None, None, None, false);
    s
}
