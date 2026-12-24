//! The page compiler's tree of a parse (`lilyframe_html`): the elements as they are made, linked by numbers while the
//! parser moves them, then the `Dom` in the same arena, each list of children as long as it needs.

use super::{Comment, DOCUMENT, Dom, Element, MAX_DEPTH, Nodes, TOP, TopEnd, cap_depth};
use lilyframe_html::{Doctype, Namespace, Sink, Tag};
use std::sync::{Arc, LazyLock};

const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Element,
    /// A script, a style, a noscript of a page with scripts: its text is the element's own (`Element::text`), no child.
    Raw,
    Text,
    /// An HTML template with something in it, which is its contents (`Building::templates`).
    Template,
    /// No node of the `Dom`: its text is in `Building::comments`, by its number there (`Link::first`).
    Comment,
}

#[derive(Clone, Copy)]
struct Link {
    parent: u32,
    prev: u32,
    next: u32,
    first: u32,
    last: u32,
}

/// The sink of a page's parse.
pub(super) struct Building {
    /// (A comment's is `NO_ELEMENT`.)
    elements: Vec<Arc<Element>>,
    links: Vec<Link>,
    kinds: Vec<Kind>,
    comments: Vec<String>,
    templates: Vec<u32>,
    scripting: bool,
    /// Where it ends (`top_of`), the bytes of text it has so far, and the nodes it had at the first text of a paragraph.
    top: Option<TopEnd>,
    text: usize,
    paragraph: Option<usize>,
}

static NO_ELEMENT: LazyLock<Arc<Element>> = LazyLock::new(|| Arc::new(Element::default()));

impl Building {
    pub fn new(source: &str, scripting: bool) -> Building {
        // (A page has a node for each 25 to 100 of its bytes. A list that grows is a list copied; one that is not filled
        // holds no memory where it was not written.)
        let some = source.len() / 24 + 8;
        let (elements, links, kinds) = (Vec::with_capacity(some), Vec::with_capacity(some), Vec::with_capacity(some));
        let mut building = Building { elements, links, kinds, comments: Vec::new(), templates: Vec::new(), scripting, top: TOP.get().0, text: 0, paragraph: None };
        building.add(Arc::new(Element::new("#document")), Kind::Element);
        building
    }

    #[inline]
    fn add(&mut self, element: Arc<Element>, kind: Kind) -> u32 {
        let id = self.links.len() as u32;
        self.elements.push(element);
        self.links.push(Link { parent: NONE, prev: NONE, next: NONE, first: NONE, last: NONE });
        self.kinds.push(kind);
        id
    }

    #[inline]
    fn link(&mut self, id: u32) -> &mut Link {
        &mut self.links[id as usize]
    }

    /// The element, to change it: nothing else holds it yet.
    fn element(&mut self, id: u32) -> Option<&mut Element> {
        Arc::get_mut(&mut self.elements[id as usize])
    }

    /// What a top has of a text put in `parent`, counted.
    fn text_of_top<'t>(&mut self, top: TopEnd, text: &'t str, parent: u32) -> &'t str {
        let mut end = text.len().min(top.most_text.saturating_sub(self.text));
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if end < text.len() {
            self.text = top.most_text;
        } else {
            self.text += end;
        }
        if self.paragraph.is_none() && !text.trim().is_empty() {
            // (A paragraph's text is in it, or in a few elements in it.)
            let mut above = std::iter::successors(Some(parent), |&n| Some(self.links[n as usize].parent).filter(|&p| p != NONE)).take(8);
            if above.any(|n| self.elements[n as usize].tag == "p") {
                self.paragraph = Some(self.links.len());
            }
        }
        &text[..end]
    }

    fn append_text(&mut self, id: u32, text: &str) {
        if let Some(e) = self.element(id) {
            match &mut e.text {
                Some(so_far) if !so_far.is_empty() => so_far.push_str(text),
                other => *other = Some(text.to_string()),
            }
        }
    }

    /// The parse's end: the `Dom`. Its nodes are numbered as they were made, without the comments and what the parser took
    /// out of the tree (a `<frameset>`'s body).
    pub fn finish(mut self) -> Dom {
        let deepest = self.count_children();
        let mut nodes = 0;
        for (link, kind) in self.links.iter_mut().zip(&self.kinds) {
            // (`last` is how many children it has, of those in the tree: see `count_children`.)
            if *kind != Kind::Comment && link.last != NONE {
                link.prev = nodes;
                nodes += 1;
            }
        }
        let mut comments = Vec::new();
        let mut elements = std::mem::take(&mut self.elements);
        for old in 0..elements.len() {
            let Link { parent, first, last: count, prev: number, .. } = self.links[old];
            if self.kinds[old] == Kind::Comment || count == NONE {
                continue;
            }
            if let Some(e) = Arc::get_mut(&mut elements[old]) {
                e.parent = (parent != NONE).then(|| self.links[parent as usize].prev as usize);
                e.children = Vec::with_capacity(count as usize);
                let mut child = first;
                // The comments since the last child that is a node: they are before the next.
                let mut waiting = comments.len();
                while child != NONE {
                    let link = self.links[child as usize];
                    if self.kinds[child as usize] == Kind::Comment {
                        let text = std::mem::take(&mut self.comments[link.first as usize]);
                        comments.push(Comment { parent: number as usize, before: None, text });
                    } else {
                        e.children.push(link.prev as usize);
                        for comment in &mut comments[waiting..] {
                            comment.before = Some(link.prev as usize);
                        }
                        waiting = comments.len();
                    }
                    child = link.next;
                }
            }
            elements.swap(number as usize, old);
        }
        elements.truncate(nodes as usize);
        elements.shrink_to_fit();
        let mut dom = Dom { nodes: Nodes(elements), comments: Arc::new(comments), any_case: false };
        // (Html is at 1. A formatting element made again can be deeper than the parser's own bound.)
        if deepest > MAX_DEPTH + 2 {
            let tops: Vec<_> = dom.nodes[DOCUMENT].children.iter().flat_map(|&html| dom.nodes[html].children.iter().copied()).collect();
            for top in tops {
                cap_depth(&mut dom, top);
            }
        }
        let in_tree = self.templates.iter().map(|&t| self.links[t as usize]).filter(|link| link.last != NONE);
        dom.part(in_tree.map(|link| link.prev as usize));
        dom
    }

    /// Walks the tree by its links alone. Then `last` is how many children a node in it has, comments not counted, and
    /// NONE for a node out of it. How deep it is, the document at 0; a text may be a level under the deepest element.
    fn count_children(&mut self) -> usize {
        for link in &mut self.links {
            link.last = NONE;
        }
        let (mut at, mut depth, mut deepest) = (DOCUMENT as u32, 0usize, 0);
        loop {
            let Link { parent, first, .. } = self.links[at as usize];
            let kind = self.kinds[at as usize];
            if kind != Kind::Comment {
                self.link(at).last = 0;
                if parent != NONE {
                    self.link(parent).last += 1;
                }
                if first != NONE {
                    (at, depth) = (first, depth + 1);
                    continue;
                }
                deepest = deepest.max(depth - usize::from(kind == Kind::Text));
            }
            while self.links[at as usize].next == NONE {
                (at, depth) = (self.links[at as usize].parent, depth.saturating_sub(1));
                if at == NONE || at == DOCUMENT as u32 {
                    return deepest;
                }
            }
            at = self.links[at as usize].next;
        }
    }
}

impl Sink for Building {
    type Node = u32;
    type Saved = ();

    fn document(&self) -> u32 {
        DOCUMENT as u32
    }

    /// (A child like another while the parser moves nodes; `finish` parts them.)
    fn template_contents(&mut self, template: u32) -> u32 {
        if self.kinds[template as usize] != Kind::Template {
            self.kinds[template as usize] = Kind::Template;
            self.templates.push(template);
        }
        template
    }

    fn doctype(&mut self, doctype: &Doctype) {
        // (One that the page's end cuts is in quirks mode whatever it says: it says nothing here, `html::is_quirks_mode`.)
        let whole = Doctype::read(&doctype.source, true).mode() == doctype.mode();
        if let Some(document) = self.element(DOCUMENT as u32) {
            document.attributes = vec![("#doctype".to_string(), if whole { doctype.source.clone() } else { String::new() })];
        }
    }

    #[inline]
    fn create_element(&mut self, namespace: Namespace, tag: &Tag) -> u32 {
        let name = tag.name();
        let raw = matches!(name, "script" | "style") || self.scripting && name == "noscript" && namespace == Namespace::Html;
        let attributes = tag.attributes().map(|(name, value)| (name.to_string(), value.to_string())).collect();
        let element = Element { tag: name.to_string(), attributes, text: raw.then(String::new), ..Default::default() };
        self.add(Arc::new(element), if raw { Kind::Raw } else { Kind::Element })
    }

    fn create_comment(&mut self, text: &str) -> Option<u32> {
        self.comments.push(text.to_string());
        let id = self.add(NO_ELEMENT.clone(), Kind::Comment);
        self.link(id).first = self.comments.len() as u32 - 1;
        Some(id)
    }

    fn create_instruction(&mut self, _: &str, _: &str) -> Option<u32> {
        None
    }

    fn save(&mut self, _: &Tag) {}

    fn create_again(&mut self, node: u32, _: &()) -> u32 {
        let e = &self.elements[node as usize];
        let again = Element { tag: e.tag.clone(), attributes: e.attributes.clone(), ..Default::default() };
        self.add(Arc::new(again), Kind::Element)
    }

    #[inline]
    fn insert(&mut self, node: u32, parent: u32, before: Option<u32>) {
        if self.links[node as usize].parent != NONE {
            self.remove(node);
        }
        let next = before.unwrap_or(NONE);
        let prev = if next == NONE { self.link(parent).last } else { self.link(next).prev };
        let link = self.link(node);
        (link.parent, link.prev, link.next) = (parent, prev, next);
        if prev == NONE {
            self.link(parent).first = node;
        } else {
            self.link(prev).next = node;
        }
        if next == NONE {
            self.link(parent).last = node;
        } else {
            self.link(next).prev = node;
        }
    }

    #[inline]
    fn insert_text(&mut self, text: &str, parent: u32, before: Option<u32>) {
        if self.kinds[parent as usize] == Kind::Raw {
            return self.append_text(parent, text);
        }
        let text = self.top.map_or(text, |top| self.text_of_top(top, text, parent));
        let prev = before.map_or(self.links[parent as usize].last, |b| self.links[b as usize].prev);
        if prev != NONE && self.kinds[prev as usize] == Kind::Text {
            return self.append_text(prev, text);
        }
        let node = self.add(Arc::new(Element { tag: "#text".to_string(), text: Some(text.to_string()), ..Default::default() }), Kind::Text);
        self.insert(node, parent, before);
    }

    fn parent(&self, node: u32) -> Option<u32> {
        Some(self.links[node as usize].parent).filter(|&p| p != NONE)
    }

    fn remove(&mut self, node: u32) {
        let Link { parent, prev, next, .. } = self.links[node as usize];
        if parent == NONE {
            return;
        }
        if prev == NONE {
            self.link(parent).first = next;
        } else {
            self.link(prev).next = next;
        }
        if next == NONE {
            self.link(parent).last = prev;
        } else {
            self.link(next).prev = prev;
        }
        let link = self.link(node);
        (link.parent, link.prev, link.next) = (NONE, NONE, NONE);
    }

    fn move_children(&mut self, from: u32, to: u32) {
        let Link { first, last, .. } = self.links[from as usize];
        if first == NONE {
            return;
        }
        let mut child = first;
        while child != NONE {
            let link = self.link(child);
            link.parent = to;
            child = link.next;
        }
        let end = self.link(to).last;
        self.link(first).prev = end;
        if end == NONE {
            self.link(to).first = first;
        } else {
            self.link(end).next = first;
        }
        self.link(to).last = last;
        (self.link(from).first, self.link(from).last) = (NONE, NONE);
    }

    fn add_missing_attributes(&mut self, node: u32, tag: &Tag) {
        let Some(e) = self.element(node) else { return };
        // (A set once there are many: a page can have a hundred thousand of them, twice.)
        let had: std::collections::HashSet<&str> =
            if e.attributes.len() * tag.attributes().len() > 256 { e.attributes.iter().map(|(name, _)| name.as_str()).collect() } else { Default::default() };
        let missing: Vec<(String, String)> = tag
            .attributes()
            .filter(|(name, _)| if had.is_empty() { !e.attributes.iter().any(|(n, _)| n == name) } else { !had.contains(name) })
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        e.attributes.extend(missing);
    }

    #[inline]
    fn enough(&mut self) -> bool {
        let Some(top) = self.top else { return false };
        let nodes = self.links.len();
        let enough = nodes > top.most_nodes
            || self.text >= top.most_text
            || nodes > top.nodes && self.paragraph.is_some_and(|at| nodes >= at + top.after);
        if enough {
            TOP.set((self.top, true));
        }
        enough
    }
}
