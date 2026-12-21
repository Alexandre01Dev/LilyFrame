//! A first frame's paint order. Compare the full key before decoding the steps.
//! Bump the format when the inputs to `plan_into` or its ordering rules change.

use super::{HashMap, Page, Step};

const KEY: &[u8] = b"LFORDER\x02";
const PLAN: &[u8] = b"LFSTEPS\x01";
const MAX_NODES: usize = 262_144;
const MAX_COMMANDS: usize = 524_288;
const MAX_STEPS: usize = 1_048_576;

/// Node and child order matter, including disconnected roots. Only the presence of a layer or
/// transformation matters, not its opacity or matrix. Resolve the core's overrides in node order.
pub(super) fn key(page: &Page, owners: &[Option<usize>], kinds: &[u32], core_transformed: &HashMap<usize, bool>) -> Option<Vec<u8>> {
    let nodes = page.nodes.len();
    if nodes > MAX_NODES || owners.len() > MAX_COMMANDS || owners.len() != kinds.len() {
        return None;
    }
    let index = |id: Option<usize>| match id {
        None => Some(u32::MAX),
        Some(i) => (i < nodes).then_some(i as u32),
    };
    let mut out = Vec::with_capacity(KEY.len() + 12 + nodes * 21 + owners.len() * 8);
    out.extend_from_slice(KEY);
    out.extend_from_slice(&(nodes as u32).to_le_bytes());
    out.extend_from_slice(&(page.root() as u32).to_le_bytes());
    out.extend_from_slice(&(owners.len() as u32).to_le_bytes());
    let mut edges = nodes.saturating_sub(1);
    for (n, node) in page.nodes.iter().enumerate() {
        edges = edges.checked_sub(node.children.len())?;
        let transformed = core_transformed.get(&n).copied().unwrap_or_else(|| node.style.transformed());
        let flags = (node.fixed as u8)
            | ((node.contexts_marked as u8) << 1)
            | ((node.is_layer() as u8) << 2)
            | ((node.style.stacking_context() as u8) << 3)
            | ((node.z_index.is_some() as u8) << 4)
            | ((transformed as u8) << 5);
        out.push(flags);
        out.extend_from_slice(&node.style.position().to_le_bytes());
        out.extend_from_slice(&node.z_index.unwrap_or(0).to_le_bytes());
        out.extend_from_slice(&index(node.parent)?.to_le_bytes());
        out.extend_from_slice(&(node.children.len() as u32).to_le_bytes());
        for &child in &node.children {
            out.extend_from_slice(&index(Some(child))?.to_le_bytes());
        }
    }
    for (&owner, &kind) in owners.iter().zip(kinds) {
        out.extend_from_slice(&index(owner)?.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
    }
    Some(out)
}

// Each word holds a tag in the top three bits and a command or node index below it.
const SHIFT: u32 = 29;
const DRAW: u32 = 0;
const CLIP: u32 = 1;
const POP: u32 = 2;
const OPEN: u32 = 3;
const CLOSE: u32 = 4;

pub(super) fn encode(steps: &[Step]) -> Vec<u8> {
    if steps.len() > MAX_STEPS {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(PLAN.len() + 4 + 4 * steps.len());
    out.extend_from_slice(PLAN);
    out.extend_from_slice(&(steps.len() as u32).to_le_bytes());
    for &step in steps {
        let (tag, id) = match (step.layer, step.layer_end, step.command, step.clip, step.pop) {
            (None, false, c, clip, false) if c < MAX_COMMANDS => (if clip { CLIP } else { DRAW }, c),
            (None, false, usize::MAX, false, true) => (POP, 0),
            (Some(n), end, usize::MAX, false, false) if n < MAX_NODES => (if end { CLOSE } else { OPEN }, n),
            _ => return Vec::new(),
        };
        out.extend_from_slice(&((tag << SHIFT) | id as u32).to_le_bytes());
    }
    out
}

pub(super) fn decode(data: &[u8], nodes: usize, commands: usize) -> Option<Vec<Step>> {
    let (len, bytes) = data.strip_prefix(PLAN)?.split_at_checked(4)?;
    let count = u32::from_le_bytes(len.try_into().ok()?) as usize;
    if nodes > MAX_NODES || commands > MAX_COMMANDS || count > MAX_STEPS || bytes.len() != 4 * count {
        return None;
    }
    let mut steps = Vec::with_capacity(count);
    // Only the extra clips and layers introduced by the planner nest here.
    // The core's own clip and transform commands pass through as draws.
    let mut stack = Vec::new();
    for word in bytes.chunks_exact(4) {
        let code = u32::from_le_bytes(word.try_into().ok()?);
        let id = (code & ((1 << SHIFT) - 1)) as usize;
        steps.push(match code >> SHIFT {
            DRAW if id < commands => Step::draw(id),
            CLIP if id < commands => {
                stack.push(None);
                Step { clip: true, ..Step::draw(id) }
            }
            POP if id == 0 && stack.pop()?.is_none() => Step { pop: true, ..Step::draw(usize::MAX) },
            OPEN if id < nodes => {
                stack.push(Some(id));
                Step::layer(id, false)
            }
            CLOSE if id < nodes && stack.pop()? == Some(id) => Step::layer(id, true),
            _ => return None,
        });
    }
    stack.is_empty().then_some(steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{core, page::Node};

    fn page() -> Page {
        let mut page = Page::from_bundle(&crate::bundle::Bundle::default()).unwrap();
        page.nodes.push(Node { children: vec![1, 2], ..Default::default() });
        page.nodes.push(Node { parent: Some(0), ..Default::default() });
        page.nodes[1].group_opacity = Some(0.5);
        page.nodes.push(Node { parent: Some(0), ..Default::default() });
        page
    }

    #[test]
    fn order_key_tracks_tree_stacking_and_command_shape() {
        let mut p = page();
        let owners = [Some(0), Some(1)];
        let kinds = [core::PAINT_FILL, core::PAINT_TEXT];
        let empty = HashMap::new();
        let initial = key(&p, &owners, &kinds, &empty).unwrap();
        p.nodes[1].group_opacity = Some(0.9);
        assert_eq!(key(&p, &owners, &kinds, &empty).unwrap(), initial);
        assert_ne!(key(&p, &owners, &kinds, &HashMap::from([(0, true)])).unwrap(), initial);
        assert_ne!(key(&p, &[Some(0), None], &kinds, &empty).unwrap(), initial);
        assert_ne!(key(&p, &owners, &[core::PAINT_FILL; 2], &empty).unwrap(), initial);
        p.nodes[0].children.reverse();
        assert_ne!(key(&p, &owners, &kinds, &empty).unwrap(), initial);
        p.nodes[0].children.reverse();
        p.nodes[2].z_index = Some(0);
        assert_ne!(key(&p, &owners, &kinds, &empty).unwrap(), initial);
        assert!(key(&p, &[Some(3), None], &kinds, &empty).is_none());
    }

    #[test]
    fn prepared_order_preserves_repeated_clips_and_layers() {
        let p = page();
        let kinds = [core::PAINT_PUSH_CLIP, core::PAINT_TEXT, core::PAINT_POP_CLIP];
        let steps = super::super::plan(&p, &[Some(0), Some(1), Some(0)], &kinds, &HashMap::new());
        assert!(steps.iter().any(|s| s.clip) && steps.contains(&Step::layer(1, true)));
        let bytes = encode(&steps);
        assert_eq!(decode(&bytes, 3, 3).unwrap(), steps);
        assert!(decode(&bytes[..bytes.len() - 1], 3, 3).is_none());
        assert!(decode(&bytes, 1, 3).is_none());
        assert!(decode(&bytes, 3, 2).is_none());
    }

    #[test]
    fn prepared_order_rejects_unknown_tags_and_mismatched_closures() {
        let mut bad = encode(&[Step::draw(0)]);
        *bad.last_mut().unwrap() = 0xff;
        assert!(decode(&bad, 2, 1).is_none());
        let open = Step::layer(1, false);
        assert!(decode(&encode(&[open, Step::layer(0, true)]), 2, 1).is_none());
        assert!(decode(&encode(&[open]), 2, 1).is_none());
        assert!(decode(&encode(&[Step { pop: true, ..Step::draw(usize::MAX) }]), 2, 1).is_none());
    }
}
