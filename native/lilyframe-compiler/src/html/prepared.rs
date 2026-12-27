//! The initial DOM in arena order. The enclosing cache checks the source, parser options and checksum.
//! All lengths and IDs are little-endian u32. A parent is its ID plus one, or zero when absent.

use super::{Comment, DOCUMENT, Dom, Element, MAX_DEPTH, Nodes};

/// (3: the tree of the shared parser, `lilyframe_html`; 4: templates' contents. An older one is read again from its
/// source.)
const MAGIC: &[u8] = b"LFDOM\x04";
const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_NODES: usize = 262_144;
const MAX_ATTRIBUTES: usize = 524_288;

/// Preserves the IDs, the order the parser made the nodes in.
/// An empty result means that this page is outside the cache limits.
pub fn encode(dom: &Dom) -> Vec<u8> {
    let count = dom.nodes.len();
    if !(1..=MAX_NODES).contains(&count) {
        return Vec::new();
    }
    let mut out = MAGIC.to_vec();
    let mut attrs = MAX_ATTRIBUTES;
    let mut edges = count - 1;
    out.extend_from_slice(&(count as u32).to_le_bytes());
    for node in &dom.nodes {
        // (No parsed page has a shadow tree nor a top layer: scripts make them.)
        if node.tree != 0 || node.shadow != 0 || !node.adopted.is_empty() || node.modal || node.top_layer != 0 {
            return Vec::new();
        }
        // (Nor has a template children, only its contents: script may give it some.)
        let parted = !node.contents.is_empty();
        if parted && !node.children.is_empty() {
            return Vec::new();
        }
        let children = if parted { &node.contents } else { &node.children };
        if node.attributes.len() > attrs || children.len() > edges || node.parent.is_some_and(|id| id >= count) {
            return Vec::new();
        }
        attrs -= node.attributes.len();
        edges -= children.len();
        let flags = (node.indeterminate as u8)
            | ((node.popover_open as u8) << 1)
            | ((node.local.is_some() as u8) << 2)
            | ((node.namespace.is_some() as u8) << 3)
            | ((node.text.is_some() as u8) << 4)
            | ((parted as u8) << 5)
            | ((node.defined as u8) << 6);
        out.push(flags);
        out.extend_from_slice(&node.parent.map_or(0, |id| id as u32 + 1).to_le_bytes());
        out.extend_from_slice(&(node.attributes.len() as u32).to_le_bytes());
        out.extend_from_slice(&(children.len() as u32).to_le_bytes());
        let fields = [Some(&node.tag), node.local.as_ref(), node.namespace.as_ref(), node.text.as_ref()];
        for value in fields
            .into_iter()
            .flatten()
            .chain(node.attributes.iter().flat_map(|(name, value)| [name, value]))
        {
            if value.len() > MAX_BYTES.saturating_sub(out.len() + 4) {
                return Vec::new();
            }
            out.extend_from_slice(&(value.len() as u32).to_le_bytes());
            out.extend_from_slice(value.as_bytes());
        }
        for &child in children {
            if child >= count {
                return Vec::new();
            }
            out.extend_from_slice(&(child as u32).to_le_bytes());
        }
        if out.len() > MAX_BYTES {
            return Vec::new();
        }
    }
    out.extend_from_slice(&(dom.comments.len() as u32).to_le_bytes());
    for comment in dom.comments.iter() {
        if comment.text.len() > MAX_BYTES.saturating_sub(out.len() + 12) {
            return Vec::new();
        }
        out.extend_from_slice(&(comment.parent as u32).to_le_bytes());
        out.extend_from_slice(&comment.before.map_or(0, |id| id as u32 + 1).to_le_bytes());
        out.extend_from_slice(&(comment.text.len() as u32).to_le_bytes());
        out.extend_from_slice(comment.text.as_bytes());
    }
    out
}

fn number(input: &mut &[u8]) -> Option<usize> {
    let (bytes, rest) = input.split_at_checked(4)?;
    *input = rest;
    Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
}

fn string(input: &mut &[u8]) -> Option<String> {
    let n = number(input)?;
    let (bytes, rest) = input.split_at_checked(n)?;
    *input = rest;
    Some(std::str::from_utf8(bytes).ok()?.to_owned())
}

/// Reject a bad entry as a cache miss. Check counts against the remaining bytes before allocating.
pub fn decode(data: &[u8]) -> Option<Dom> {
    if data.len() > MAX_BYTES {
        return None;
    }
    let mut input = data.strip_prefix(MAGIC)?;
    let count = number(&mut input)?;
    // At least the flags, three integers and the tag's length per node.
    if !(1..=MAX_NODES).contains(&count) || count > input.len() / 17 {
        return None;
    }
    let mut nodes = Nodes::default();
    nodes.reserve(count);
    let mut attrs = MAX_ATTRIBUTES;
    let mut edges = count - 1;
    for id in 0..count {
        let (&flags, rest) = input.split_first()?;
        input = rest;
        let parent = number(&mut input)?.checked_sub(1);
        let a = number(&mut input)?;
        let c = number(&mut input)?;
        attrs = attrs.checked_sub(a)?;
        edges = edges.checked_sub(c)?;
        if flags & !63 != 0 || parent.is_some_and(|p| p >= count) || (id == DOCUMENT) != parent.is_none() {
            return None;
        }
        let tag = string(&mut input)?;
        if tag.is_empty() || (id == DOCUMENT) != (tag == "#document") || (tag == "#text" && c != 0) {
            return None;
        }
        let local = if flags & 4 != 0 { Some(string(&mut input)?) } else { None };
        let namespace = if flags & 8 != 0 { Some(string(&mut input)?) } else { None };
        let text = if flags & 16 != 0 { Some(string(&mut input)?) } else { None };
        if 8 * a + 4 * c > input.len() {
            return None;
        }
        let mut attributes = Vec::with_capacity(a);
        for _ in 0..a {
            attributes.push((string(&mut input)?, string(&mut input)?));
        }
        let mut children = Vec::with_capacity(c);
        for _ in 0..c {
            let child = number(&mut input)?;
            if child >= count {
                return None;
            }
            children.push(child);
        }
        let mut element = Element {
            tag,
            indeterminate: flags & 1 != 0,
            popover_open: flags & 2 != 0,
            defined: flags & 64 != 0,
            attributes,
            children,
            parent,
            text,
            tree: 0,
            shadow: 0,
            rare: Default::default(),
        };
        if local.is_some() || namespace.is_some() {
            (element.local, element.namespace) = (local, namespace);
        }
        if flags & 32 != 0 {
            if element.tag != "template" || element.is_foreign() || c == 0 {
                return None;
            }
            element.contents = std::mem::take(&mut element.children);
        }
        nodes.push(element);
    }
    let held = number(&mut input)?;
    if held > input.len() / 12 {
        return None;
    }
    let mut comments = Vec::with_capacity(held);
    for _ in 0..held {
        let parent = number(&mut input)?;
        let before = number(&mut input)?.checked_sub(1);
        if parent >= count || before.is_some_and(|id| id >= count) {
            return None;
        }
        comments.push(Comment { parent, before, text: string(&mut input)? });
    }
    if !input.is_empty() || !valid_tree(&nodes) {
        return None;
    }
    let mut dom = Dom { nodes, comments: std::sync::Arc::new(comments), any_case: false };
    dom.match_in_any_case(super::is_quirks_mode(&dom));
    Some(dom)
}

fn valid_tree(nodes: &Nodes) -> bool {
    let mut seen = vec![false; nodes.len()];
    let mut stack = vec![(DOCUMENT, 0)];
    while let Some((id, depth)) = stack.pop() {
        // The parser caps elements at MAX_DEPTH + 2. A text leaf can be one level deeper.
        if seen[id] || depth > MAX_DEPTH + 2 + usize::from(nodes[id].is_text()) {
            return false;
        }
        seen[id] = true;
        for child in nodes[id].held() {
            if nodes[child].parent != Some(id) {
                return false;
            }
            stack.push((child, depth + 1));
        }
    }
    // (The parser leaves no node out of the tree.)
    seen.into_iter().all(|seen| seen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse_with;

    #[test]
    fn prepared_dom_preserves_arena_order_and_values() {
        for (markup, xml) in [
            (
                "<!doctype html>\n<title>Test</title>\n<noscript><b>raw</b></noscript><p id='p' lang='fr'>été<!--$--> &amp; ☀<!-- fin --></p>",
                false,
            ),
            (
                "<html xmlns='http://www.w3.org/1999/xhtml' xmlns:f='urn:demo'><f:entry x=''/><script></script></html>",
                true,
            ),
            ("<template>a<b>c</b><template><i>d</i><!--e--></template></template><template></template>", false),
        ] {
            let mut dom = parse_with(markup, xml, true);
            dom[1].indeterminate = true;
            dom[2].popover_open = true;
            let restored = decode(&encode(&dom)).unwrap();
            assert!(dom.nodes.iter().eq(restored.nodes.iter()));
            assert_eq!(dom.comments, restored.comments);
        }
    }

    /// The names a quirks-mode page's cascade matches are not kept: they are made again (`Dom::match_in_any_case`).
    #[test]
    fn a_page_read_back_has_the_names_of_its_mode() {
        for (doctype, wanted) in [("", ["up", "foo bar"]), ("<!doctype html>", ["Up", "Foo BAR"])] {
            let dom = decode(&encode(&parse_with(&format!("{doctype}<p id=Up class='Foo BAR'>x"), false, true))).unwrap();
            let p = dom.nodes.iter().find(|e| e.tag == "p").unwrap();
            assert_eq!([p.id_name().unwrap(), p.class_names().unwrap()], wanted, "{doctype}");
            assert_eq!([p.id().unwrap(), p.attr("class").unwrap()], ["Up", "Foo BAR"], "{doctype}");
            assert_eq!(dom.matches_in_any_case(), doctype.is_empty());
        }
    }

    #[test]
    fn prepared_dom_rejects_bad_lengths_and_trailing_data() {
        let mut bytes = encode(&parse_with("<p>Hello</p>", false, false));
        for n in 0..bytes.len() {
            assert!(decode(&bytes[..n]).is_none());
        }
        bytes.push(0);
        assert!(decode(&bytes).is_none());
        bytes.pop();
        bytes[MAGIC.len()..][..4].fill(0xff);
        assert!(decode(&bytes).is_none());
    }

    #[test]
    fn prepared_dom_rejects_invalid_edges_cycles_and_excess_depth() {
        let mut dom = Dom::default();
        let a = dom.create(Element::new("a"));
        let b = dom.create(Element::new("b"));
        dom.add(DOCUMENT, a);
        dom.add(a, b);
        dom[b].parent = Some(DOCUMENT);
        assert!(decode(&encode(&dom)).is_none());
        dom[b].parent = Some(a);
        dom.detach(a);
        dom.add(b, a);
        assert!(decode(&encode(&dom)).is_none());
        let mut deep = Dom::default();
        for parent in 0..MAX_DEPTH + 3 {
            let child = deep.create(Element::new("div"));
            deep.add(parent, child);
        }
        assert!(decode(&encode(&deep)).is_none());
    }
}
