//! The HTML reader, ported from the C# `Html/HtmlDocument.cs` (`HtmlReader`, `HtmlElement`): elements, attributes,
//! text with character references, comments, raw text for `script` and `style`, the table parts and the implied
//! `html`, `head` and `body` the HTML parser makes. The tree is an arena: an element is its index, the document 0.

use crate::casing::InvariantCase;
use crate::node::{Apart, OrNone};
pub(crate) mod prepared;
use crate::entities::{ENTITIES, LONGEST};

pub type ElementId = usize;

/// The document's element (its index in the arena).
pub const DOCUMENT: ElementId = 0;

/// An element, or a text node (tag `#text`), of a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    /// The tag in lower case; `#text` for text, `#document` for the document. A foreign element's (see `namespace`) is
    /// `{namespace}local`: none of HTML's tags, so nothing of HTML's meaning applies to it.
    pub tag: String,
    /// IDL state. Setting this property must not create a matching HTML attribute.
    pub indeterminate: bool,
    pub popover_open: bool,
    /// Attributes in their first order (names lower case; looked up ignoring ASCII case, as the C# dictionary does).
    pub attributes: Vec<(String, String)>,
    /// Elements and text nodes, in document order.
    pub children: Vec<ElementId>,
    pub parent: Option<ElementId>,
    /// A text node's text, or the raw text of a `style` or `script` element.
    pub text: Option<String>,
    /// The tree the element is in: 0 for the document's own, a number of its host's for a shadow tree's. (The page's
    /// elements are the flat tree: a host's children are its shadow tree's, a slot's the elements assigned to it.)
    pub tree: i32,
    /// The shadow tree the element is the host of; 0 without one.
    pub shadow: i32,
    /// What few elements have (`RareElement`; read as the element's own members).
    pub rare: Apart<RareElement>,
}

/// The members of `Element` few elements have, apart: a page of 20,000 nodes held 1.4 MB of them, all empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RareElement {
    /// A foreign element's local name (what type selectors match); None for the others, whose tag it is.
    pub local: Option<String>,
    /// The namespace of an element of an XML page outside XHTML, SVG and MathML (an XHTML page's `<x xmlns="urn:x">`),
    /// None for those: such a foreign element takes none of the browser's stylesheet, as Edge styles only HTML elements
    /// with it (the C# `HtmlElement.Namespace`).
    pub namespace: Option<String>,
    /// The constructed style sheets that shadow tree adopted, in order; on the document's node, the document's.
    pub adopted: Vec<std::sync::Arc<str>>,
    /// A dialog `showModal` opened (`:modal`).
    pub modal: bool,
    /// An element in full screen (`:fullscreen`).
    pub fullscreen: bool,
    /// An element of the top layer (a modal dialog, an open popover, one in full screen): the order it was opened in, from 1; 0 out of it.
    pub top_layer: u32,
}

impl OrNone for RareElement {
    fn none() -> &'static RareElement {
        static NONE: RareElement = RareElement { local: None, namespace: None, adopted: Vec::new(), modal: false, fullscreen: false, top_layer: 0 };
        &NONE
    }
}

impl std::ops::Deref for Element {
    type Target = RareElement;
    fn deref(&self) -> &RareElement {
        self.rare.get()
    }
}

impl std::ops::DerefMut for Element {
    fn deref_mut(&mut self) -> &mut RareElement {
        self.rare.get_mut()
    }
}

impl Element {
    pub fn new(tag: &str) -> Element {
        Element { tag: tag.to_string(), ..Default::default() }
    }

    pub fn is_text(&self) -> bool {
        self.tag == "#text"
    }

    /// The name type selectors match: the tag, or a foreign element's local name.
    pub fn local_name(&self) -> &str {
        self.local.as_deref().unwrap_or(&self.tag)
    }

    pub fn is_foreign(&self) -> bool {
        self.namespace.is_some()
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn has_attr(&self, name: &str) -> bool {
        self.attributes.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
    }

    /// Adds the attribute unless it is there (the first occurrence wins, as in HTML).
    pub fn try_add_attr(&mut self, name: &str, value: String) {
        if !self.has_attr(name) {
            self.attributes.push((name.to_string(), value));
        }
    }

    /// Sets the attribute, in its place when it is there.
    pub fn set_attr(&mut self, name: &str, value: String) {
        match self.attributes.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
            Some(slot) => slot.1 = value,
            None => self.attributes.push((name.to_string(), value)),
        }
    }

    pub fn remove_attr(&mut self, name: &str) -> bool {
        let before = self.attributes.len();
        self.attributes.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
        before != self.attributes.len()
    }

    pub fn id(&self) -> Option<&str> {
        self.attr("id")
    }

    pub fn has_class(&self, name: &str) -> bool {
        self.attr("class").is_some_and(|classes| has_word(classes.as_bytes(), name.as_bytes()))
    }
}

/// Whether a word is one of `class_words`: read by bytes, each once (the first thing asked of an element, thousands of
/// times a page, whose attribute may have forty of them).
fn has_word(classes: &[u8], word: &[u8]) -> bool {
    const SPACES: u64 = 1 << b' ' | 1 << b'\t' | 1 << b'\n' | 1 << b'\r' | 1 << 0xc;
    if word.is_empty() || classes.len() < word.len() {
        return false;
    }
    let mut start = 0;
    for (i, &b) in classes.iter().enumerate() {
        if b <= b' ' && SPACES >> b & 1 != 0 {
            if i - start == word.len() && classes[start..i] == *word {
                return true;
            }
            start = i + 1;
        }
    }
    classes[start..] == *word
}

/// The words of a `class` attribute (split on space, tab, line feed, carriage return and form feed).
pub fn class_words(classes: &str) -> impl Iterator<Item = &str> {
    classes.split([' ', '\t', '\n', '\r', '\u{c}']).filter(|w| !w.is_empty())
}

/// A page's elements: the document at 0, then every element and text node.
#[derive(Clone, Debug)]
pub struct Dom {
    pub nodes: Nodes,
    /// The page's comments, beside the tree: no style, no box and no selector reads them, but the page's scripts do
    /// (React finds the bounds of a streamed Suspense boundary by its `<!--$-->` and `<!--/$-->`, and draws the whole
    /// page again when they are missing).
    pub comments: std::sync::Arc<Vec<Comment>>,
}

/// A comment of the source and its place: before the node `before`, or after `parent`'s last child.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub parent: ElementId,
    pub before: Option<ElementId>,
    pub text: String,
}

impl Default for Dom {
    fn default() -> Self {
        Dom { nodes: Nodes(vec![std::sync::Arc::new(Element::new("#document"))]), comments: Default::default() }
    }
}

/// A DOM's arena of elements, each shared with the copies of the DOM made since and changed in one copy alone
/// (copied on write): a copy of a DOM (`Dom::clone`, a live page's states following its site's DOM) holds a pointer by
/// element, not the elements again. Indexing reads an element; indexing to change it (`IndexMut`, `get_mut`) gives the
/// copy one of its own first if another copy shares it.
#[derive(Clone, Debug, Default)]
pub struct Nodes(Vec<std::sync::Arc<Element>>);

impl Nodes {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push(&mut self, element: Element) {
        self.0.push(std::sync::Arc::new(element));
    }

    pub fn get(&self, id: ElementId) -> Option<&Element> {
        self.0.get(id).map(|e| &**e)
    }

    /// The element, to change it (one of this copy's own).
    pub fn get_mut(&mut self, id: ElementId) -> Option<&mut Element> {
        self.0.get_mut(id).map(std::sync::Arc::make_mut)
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Element> + ExactSizeIterator + '_ {
        self.0.iter().map(|e| &**e)
    }

    pub fn first(&self) -> Option<&Element> {
        self.0.first().map(|e| &**e)
    }

    pub fn last(&self) -> Option<&Element> {
        self.0.last().map(|e| &**e)
    }

    pub fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }

    pub fn reserve(&mut self, additional: usize) {
        self.0.reserve(additional);
    }

    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }

    pub fn shrink_to_fit(&mut self) {
        self.0.shrink_to_fit();
    }

    /// Element `id` replaced by `element` (whoever shares the one it was keeps it).
    pub fn set(&mut self, id: ElementId, element: Element) {
        self.0[id] = std::sync::Arc::new(element);
    }

    /// Element `id` made an empty one (no tag: a freed place), the same for all such places.
    pub fn set_empty(&mut self, id: ElementId) {
        static EMPTY: std::sync::LazyLock<std::sync::Arc<Element>> = std::sync::LazyLock::new(|| std::sync::Arc::new(Element::default()));
        self.0[id] = EMPTY.clone();
    }

    /// Element `id` made `other`'s (shared, not copied).
    pub fn share(&mut self, id: ElementId, other: &Nodes) {
        self.0[id] = other.0[id].clone();
    }

    /// `other`'s elements from `from` on added at the end (shared, not copied).
    pub fn share_from(&mut self, other: &Nodes, from: usize) {
        self.0.extend_from_slice(&other.0[from..]);
    }

    /// Element `id` taken out of the arena (`attach` puts it back): an empty element with no parent left in its place,
    /// the same for all such places, and none of those `set_empty` leaves. Nothing walks up from what was under it,
    /// and the element itself is neither copied nor changed (it may be shared with another arena).
    pub fn detach(&mut self, id: ElementId) -> std::sync::Arc<Element> {
        std::mem::replace(&mut self.0[id], DETACHED.clone())
    }

    /// Element `id` put back as `detach` took it out, unless its place holds another one since (whether it did).
    pub fn attach(&mut self, id: ElementId, element: std::sync::Arc<Element>) -> bool {
        match self.0.get_mut(id) {
            Some(at) if std::sync::Arc::ptr_eq(at, &DETACHED) => {
                *at = element;
                true
            }
            _ => false,
        }
    }

    /// Whether element `id` is one `detach` took out (and nothing put in its place since).
    pub fn is_detached(&self, id: ElementId) -> bool {
        self.0.get(id).is_some_and(|at| std::sync::Arc::ptr_eq(at, &DETACHED))
    }

    /// Element `id` as held, shared (None past the end).
    pub fn shared(&self, id: ElementId) -> Option<std::sync::Arc<Element>> {
        self.0.get(id).cloned()
    }

    /// Whether element `id` is the very one `other` holds there (shared, neither copy having changed it since).
    pub fn same(&self, id: ElementId, other: &Nodes) -> bool {
        match (self.0.get(id), other.0.get(id)) {
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// What `Nodes::detach` leaves in an element's place.
static DETACHED: std::sync::LazyLock<std::sync::Arc<Element>> = std::sync::LazyLock::new(|| std::sync::Arc::new(Element::default()));

impl std::ops::Index<ElementId> for Nodes {
    type Output = Element;
    fn index(&self, id: ElementId) -> &Element {
        &self.0[id]
    }
}

impl std::ops::IndexMut<ElementId> for Nodes {
    fn index_mut(&mut self, id: ElementId) -> &mut Element {
        std::sync::Arc::make_mut(&mut self.0[id])
    }
}

impl<'a> IntoIterator for &'a Nodes {
    type Item = &'a Element;
    type IntoIter = std::iter::Map<std::slice::Iter<'a, std::sync::Arc<Element>>, fn(&'a std::sync::Arc<Element>) -> &'a Element>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|e| &**e)
    }
}

impl FromIterator<Element> for Nodes {
    fn from_iter<I: IntoIterator<Item = Element>>(items: I) -> Nodes {
        Nodes(items.into_iter().map(std::sync::Arc::new).collect())
    }
}

impl std::ops::Index<ElementId> for Dom {
    type Output = Element;
    fn index(&self, id: ElementId) -> &Element {
        &self.nodes[id]
    }
}

impl std::ops::IndexMut<ElementId> for Dom {
    fn index_mut(&mut self, id: ElementId) -> &mut Element {
        &mut self.nodes[id]
    }
}

impl Dom {
    /// A new element, not yet in the tree.
    pub fn create(&mut self, element: Element) -> ElementId {
        self.nodes.push(element);
        self.nodes.len() - 1
    }

    /// Appends `child` to `parent`'s children.
    pub fn add(&mut self, parent: ElementId, child: ElementId) {
        self.nodes[child].parent = Some(parent);
        self.nodes[parent].children.push(child);
    }

    /// Inserts `child` before `before` (appends it with `None`), taking it out of where it was.
    pub fn insert_before(&mut self, parent: ElementId, child: ElementId, before: Option<ElementId>) {
        self.detach(child);
        self.nodes[child].parent = Some(parent);
        let at = before.and_then(|b| self.nodes[parent].children.iter().position(|&c| c == b));
        match at {
            Some(at) => self.nodes[parent].children.insert(at, child),
            None => self.nodes[parent].children.push(child),
        }
    }

    /// Takes the element out of its parent's children (it stays in the arena).
    pub fn detach(&mut self, child: ElementId) {
        if let Some(parent) = self.nodes[child].parent.take() {
            self.nodes[parent].children.retain(|&c| c != child);
        }
    }

    /// The element children, in document order (what CSS's sibling selectors count).
    pub fn elements(&self, id: ElementId) -> impl Iterator<Item = ElementId> + '_ {
        self.nodes[id].children.iter().copied().filter(|&c| !self.nodes[c].is_text())
    }

    /// The element siblings before this one, nearest first.
    pub fn previous_elements(&self, id: ElementId) -> Vec<ElementId> {
        let Some(parent) = self.nodes[id].parent else { return Vec::new() };
        let siblings = &self.nodes[parent].children;
        let index = siblings.iter().position(|&c| c == id).unwrap_or(0);
        siblings[..index].iter().rev().copied().filter(|&c| !self.nodes[c].is_text()).collect()
    }

    /// The element siblings after this one, nearest first.
    pub fn next_elements(&self, id: ElementId) -> Vec<ElementId> {
        let Some(parent) = self.nodes[id].parent else { return Vec::new() };
        let siblings = &self.nodes[parent].children;
        let index = siblings.iter().position(|&c| c == id).map_or(siblings.len(), |i| i + 1);
        siblings[index..].iter().copied().filter(|&c| !self.nodes[c].is_text()).collect()
    }

    /// This element and every element under it, in document order.
    pub fn descendants_and_self(&self, id: ElementId) -> Vec<ElementId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(e) = stack.pop() {
            out.push(e);
            for &c in self.nodes[e].children.iter().rev() {
                if !self.nodes[c].is_text() {
                    stack.push(c);
                }
            }
        }
        out
    }

    pub fn find_by_id(&self, root: ElementId, id: &str) -> Option<ElementId> {
        self.first_of(root, |e| e.id() == Some(id))
    }

    pub fn find(&self, root: ElementId, tag: &str) -> Option<ElementId> {
        self.first_of(root, |e| e.tag == tag)
    }

    /// The first element of `root`'s, itself included, in document order, that is `wanted`: no further than it is
    /// walked, and no list of them is made (a label's control is asked at each change of a page of 20 000 elements).
    fn first_of(&self, root: ElementId, wanted: impl Fn(&Element) -> bool) -> Option<ElementId> {
        let mut stack = vec![root];
        while let Some(e) = stack.pop() {
            let element = &self.nodes[e];
            if wanted(element) {
                return Some(e);
            }
            stack.extend(element.children.iter().rev().copied().filter(|&c| !self.nodes[c].is_text()));
        }
        None
    }

    fn text_node(&mut self, text: String) -> ElementId {
        self.create(Element { tag: "#text".into(), text: Some(text), ..Default::default() })
    }
}

/// Whether the page has a `<template shadowrootmode>`: one that may declare a shadow root (`flat_tree`).
pub fn has_declarative_shadows(dom: &Dom) -> bool {
    dom.nodes.iter().any(|e| e.tag == "template" && e.has_attr("shadowrootmode"))
}

/// The templates that declare their parents' shadow roots (HTML §13.2.6.4.7, `<template shadowrootmode>`), each after its
/// host, in the order the page's scripts attach them (lilyframe-jsbridge's `attachDeclarativeShadows`): a template's own
/// content first, then the template. A parent that cannot host one (an HTML element of HTML's list, or a custom element)
/// or hosts one already keeps the template as a template. In a browser the template is no element of the page: its
/// parser attaches the shadow root in its place. (The XML parser attaches none: an HTML page's only.)
pub fn declarative_shadow_templates(dom: &Dom) -> Vec<(ElementId, ElementId)> {
    fn declared(dom: &Dom, at: ElementId, hosts: &mut std::collections::HashSet<ElementId>, found: &mut Vec<(ElementId, ElementId)>) {
        for &c in &dom[at].children {
            let e = &dom[c];
            if e.is_text() {
                continue;
            }
            declared(dom, c, hosts, found);
            let mode = e.attr("shadowrootmode").map(str::to_ascii_lowercase);
            if e.tag == "template" && matches!(mode.as_deref(), Some("open" | "closed")) && at != DOCUMENT && can_host(&dom[at]) && hosts.insert(at) {
                found.push((at, c));
            }
        }
    }
    let mut found = Vec::new();
    if has_declarative_shadows(dom) {
        declared(dom, DOCUMENT, &mut std::collections::HashSet::new(), &mut found);
    }
    found
}

/// Whether an element can host a shadow root (DOM §4.2.14, `attachShadow`): an HTML element of these, or a custom one.
fn can_host(e: &Element) -> bool {
    !e.is_foreign()
        && (matches!(
            e.tag.as_str(),
            "article" | "aside" | "blockquote" | "body" | "div" | "footer" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "main"
                | "nav" | "p" | "section" | "span"
        ) || custom_element_name(&e.tag))
}

/// A valid custom element name (HTML §4.13.3): a lower-case ASCII letter first, then name characters (no upper-case
/// ASCII letter) with a hyphen, none of the names SVG and MathML have.
fn custom_element_name(name: &str) -> bool {
    let character = |c: char| {
        matches!(c, '-' | '.' | '0'..='9' | '_' | 'a'..='z' | '\u{B7}' | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{37D}'
            | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}' | '\u{203F}'..='\u{2040}' | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}'
            | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}')
    };
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.contains('-')
        && name.chars().all(character)
        && !matches!(
            name,
            "annotation-xml" | "color-profile" | "font-face" | "font-face-src" | "font-face-uri" | "font-face-format" | "font-face-name"
                | "missing-glyph"
        )
}

/// The page's flat tree once its declarative shadow roots are attached (`declarative_shadow_templates`), as a host gives
/// the compiler the shadow roots its scripts attach (lilyframe-jsbridge's dom/mod.rs): a host's children are its
/// template's content, in the tree of the host's number (`Element::tree`, `Element::shadow`); a `<slot>`'s the host's
/// children assigned to it (an element by its `slot` attribute, text to the slot of no name: the first slot of that
/// name in the tree), its own when none is. The template, the host's children no slot takes and the own children of a
/// slot that shows others are out of it. None when no template declares one.
pub fn flat_tree(dom: &Dom) -> Option<Dom> {
    let attached = declarative_shadow_templates(dom);
    if attached.is_empty() {
        return None;
    }
    let mut flat = dom.clone();
    // (Numbers past the shadow trees the scripts made, if any.)
    let mut tree = dom.nodes.iter().map(|e| e.tree.max(e.shadow)).max().unwrap_or(0).max(0);
    let mut lists: Vec<(ElementId, Vec<ElementId>)> = Vec::new();
    let mut out: Vec<ElementId> = Vec::new();
    for &(host, template) in &attached {
        tree += 1;
        // Its tree (not a template's content in it, its own or a shadow root's) and its slots, in tree order.
        let mut slots = Vec::new();
        let mut stack: Vec<ElementId> = dom[template].children.iter().rev().copied().collect();
        while let Some(n) = stack.pop() {
            flat[n].tree = tree;
            if dom[n].tag == "slot" {
                slots.push(n);
            }
            if dom[n].tag != "template" {
                stack.extend(dom[n].children.iter().rev().copied());
            }
        }
        let mut assigned: Vec<Vec<ElementId>> = vec![Vec::new(); slots.len()];
        for &c in dom[host].children.iter().filter(|&&c| c != template) {
            let name = if dom[c].is_text() { "" } else { dom[c].attr("slot").unwrap_or("") };
            match slots.iter().position(|&s| dom[s].attr("name").unwrap_or("") == name) {
                Some(i) => assigned[i].push(c),
                None => out.push(c),
            }
        }
        for (slot, nodes) in slots.into_iter().zip(assigned) {
            if !nodes.is_empty() {
                out.extend(dom[slot].children.iter().copied());
                lists.push((slot, nodes));
            }
        }
        out.push(template);
        lists.push((host, dom[template].children.clone()));
        flat[host].shadow = tree;
    }
    for n in out {
        flat[n].parent = None;
    }
    for (parent, children) in lists {
        for &c in &children {
            flat[c].parent = Some(parent);
        }
        flat[parent].children = children;
    }
    Some(flat)
}

pub(crate) const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];
const HEAD_ELEMENTS: &[&str] = &["title", "meta", "link", "style", "script", "base", "noscript", "template"];

/// How deep the parser builds the tree, as Chromium's (html_construction_site.h `kMaximumHTMLParserDOMTreeDepth`,
/// 158.0.8127.100): an element parsed where the current node is deeper (html at 1) is added beside it, to its parent
/// (HTMLConstructionSite::Attach); the elements after it go on nesting there. No page nests deeper, so that nothing
/// that walks the tree by recursion (the compiler, the core, the hosts) can be overflowed by a page.
pub const MAX_DEPTH: usize = 512;

/// Where the parser adds an element whose current node is `top` (`MAX_DEPTH`): `top`, or its parent past the depth. The
/// depth counts an <html> and a <body> the page leaves implied, as Chromium's tree always has them. The C# HtmlReader's
/// ParentFor.
pub(crate) fn parent_for(dom: &Dom, top: ElementId) -> ElementId {
    let (mut depth, mut html, mut body) = (0usize, false, false);
    let mut at = Some(top);
    while let Some(e) = at {
        if e == DOCUMENT || depth > MAX_DEPTH + 2 {
            break;
        }
        depth += 1;
        html |= dom[e].tag == "html";
        body |= dom[e].tag == "body";
        at = dom[e].parent;
    }
    let depth = depth + usize::from(!html) + usize::from(!body);
    match dom[top].parent {
        Some(parent) if depth > MAX_DEPTH + 1 => parent,
        _ => top,
    }
}

/// How deep `e` is as the parser counts it (`parent_for`): html at 1, an <html> and a <body> left implied counted.
fn depth_of(dom: &Dom, e: ElementId) -> usize {
    let (mut depth, mut html, mut body) = (0usize, false, false);
    let mut at = Some(e);
    while let Some(x) = at {
        if x == DOCUMENT {
            break;
        }
        depth += 1;
        html |= dom[x].tag == "html";
        body |= dom[x].tag == "body";
        at = dom[x].parent;
    }
    depth + usize::from(!html) + usize::from(!body)
}

/// Where a script inserts `child` under `parent` before `before`, the parser's depth kept (`MAX_DEPTH`): there, or past
/// it beside `parent` (after it, under its parent), as the parser adds an element (audit of 2026-11-25, N4: the DOM's
/// methods are not bounded by the parser, a script nested thousands deep). Then `cap_depth` on what it holds.
pub fn insert_capped(dom: &mut Dom, parent: ElementId, child: ElementId, before: Option<ElementId>) {
    match dom[parent].parent {
        Some(grand) if depth_of(dom, parent) >= MAX_DEPTH + 2 => {
            let next = dom[grand].children.iter().position(|&c| c == parent).and_then(|i| dom[grand].children.get(i + 1).copied());
            dom.insert_before(grand, child, next);
        }
        _ => dom.insert_before(parent, child, before),
    }
    cap_depth(dom, child);
}

/// What `top` holds past the parser's depth (`MAX_DEPTH`: an element at `MAX_DEPTH` + 2 holds nothing) moved beside
/// the deepest, as the parser puts it: the nodes under one at that depth go after it, under its parent, in document
/// order. The C# HtmlReader.CapDepth.
pub fn cap_depth(dom: &mut Dom, top: ElementId) {
    let deepest = MAX_DEPTH + 2;
    let mut at_limit = Vec::new();
    let mut stack = vec![(top, depth_of(dom, top))];
    while let Some((e, depth)) = stack.pop() {
        if depth >= deepest {
            if !dom[e].children.is_empty() {
                at_limit.push(e);
            }
            continue;
        }
        stack.extend(dom[e].children.iter().rev().map(|&c| (c, depth + 1)));
    }
    for p in at_limit {
        let Some(parent) = dom[p].parent else { continue };
        let mut moved = Vec::new();
        let mut stack: Vec<ElementId> = dom[p].children.iter().rev().copied().collect();
        while let Some(e) = stack.pop() {
            moved.push(e);
            stack.extend(dom[e].children.iter().rev());
        }
        for &e in moved.iter().rev() {
            dom.detach(e);
        }
        let next = dom[parent].children.iter().position(|&c| c == p).and_then(|i| dom[parent].children.get(i + 1).copied());
        for e in moved {
            dom.insert_before(parent, e, next);
        }
    }
}

thread_local! {
    /// How many elements of a page are read (`top_of`), and whether one had more.
    static TOP: std::cell::Cell<(usize, bool)> = const { std::cell::Cell::new((usize::MAX, false)) };
}

/// Runs `open` with the pages read on this thread ended after `most` elements, as if the rest had not come yet; and
/// whether one was: the top of a long page, shown while the whole of it is compiled, as a browser shows a page that is
/// still arriving.
pub fn top_of<T>(most: usize, open: impl FnOnce() -> T) -> (T, bool) {
    struct Back((usize, bool));
    impl Drop for Back {
        fn drop(&mut self) {
            TOP.set(self.0);
        }
    }
    let _back = Back(TOP.replace((most, false)));
    let opened = open();
    (opened, TOP.get().1)
}

/// Reads a page. `xml`: an XHTML page served as XML, read as XML (`crate::xhtml`).
pub fn parse(html: &str, xml: bool) -> Dom {
    parse_with(html, xml, false)
}

/// `scripting`: parsed as a browser running scripts parses it (Edge): a noscript's content is raw text.
pub fn parse_with(html: &str, xml: bool, scripting: bool) -> Dom {
    if xml {
        return crate::xhtml::parse(html);
    }
    let mut dom = Dom::default();
    let mut open: Vec<ElementId> = vec![DOCUMENT];
    let b = html.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    let mut text: Vec<u8> = Vec::new();
    // The comments read: their parent, how many children it had then, and their text.
    let mut comments: Vec<(ElementId, usize, String)> = Vec::new();
    let most = TOP.get().0;
    while i < n {
        if b[i] != b'<' || i + 1 >= n || !(b[i + 1].is_ascii_alphabetic() || matches!(b[i + 1], b'/' | b'!' | b'?')) {
            text.push(b[i]);
            i += 1;
            continue;
        }
        flush_text(&mut dom, &mut open, &mut text);
        if b[i..].starts_with(b"<!--") {
            // (`<!-->` and `<!--->` are empty comments; `--!>` ends one too, HTML's comment end bang state: WPT css-shadow
            // `interaction-with-placeholder`.)
            let start = i + 4;
            // (A `--!>` looked for only before the `-->`: no page is read twice.)
            let closed = find(b, b"-->", i + 2);
            let banged = find(&b[..closed.map_or(n, |end| end + 3)], b"--!>", start);
            let (end, next) = match (closed, banged) {
                (_, Some(end)) => (end, end + 4),
                (Some(end), None) => (end.max(start), end + 3),
                (None, None) => (n, n),
            };
            let top = *open.last().unwrap();
            comments.push((top, dom[top].children.len(), html[start.min(end)..end].to_string()));
            i = next;
            continue;
        }
        if dom.nodes.len() > most {
            TOP.set((most, true));
            break;
        }
        let Some(close) = tag_end(b, i) else { break };
        let tag = &html[i + 1..close];
        i = close + 1;
        if tag.len() >= 8 && tag.as_bytes()[..8].eq_ignore_ascii_case(b"!doctype") {
            dom[DOCUMENT].try_add_attr("#doctype", tag[8..].trim().to_string());
            continue;
        }
        if tag.starts_with('!') || tag.starts_with('?') {
            continue;
        }
        if let Some(rest) = tag.strip_prefix('/') {
            let name = rest.trim().lower_invariant();
            // A `</p>` with no paragraph open in button scope makes an empty one (HTML's "in body" end tag "p": a list
            // or a block closed the paragraph before it, WPT css-text `anonymous-flex-item-001`).
            if name == "p" && !in_button_scope(&dom, &open, "p") {
                let empty = dom.create(Element::new("p"));
                let top = *open.last().unwrap();
                dom.add(parent_for(&dom, top), empty);
                continue;
            }
            end_tag(&dom, &mut open, &name);
            continue;
        }
        let (element, name) = parse_tag(tag, false);
        // (The slash of `<div/>` closes nothing in HTML; that of `<a href=/>` is its address.)
        let self_closing = tag.ends_with('/') && (matches!(name.as_str(), "svg" | "math") || in_foreign_content(&dom, &open));
        // A column group ends at any start tag but a <col> or a <template> (and an <html>, which only adds its
        // attributes): the tag is then read as in the table, a row getting its implied <tbody> there.
        if !matches!(name.as_str(), "col" | "template" | "html") && in_column_group(&dom, &open) {
            open.pop();
        }
        // A second <html> or <body> start tag adds its attributes to the one already there (those it does not have), a
        // second <head> is ignored: no element of its own (HTML's "in body" rules).
        if matches!(name.as_str(), "html" | "body" | "head") && merged_into_existing(&mut dom, &open, &name, &element) {
            continue;
        }
        if name == "script" || name == "style" || (scripting && name == "noscript") {
            // Raw text up to the closing tag: not markup.
            let (raw, next) = raw_text(html, i, &name);
            i = next;
            let mut with_text = Element::new(&name);
            with_text.text = Some(raw);
            with_text.attributes = element.attributes;
            let id = dom.create(with_text);
            let top = *open.last().unwrap();
            dom.add(parent_for(&dom, top), id);
            continue;
        }
        // A paragraph ends where a block starts, as HTML's parser closes it.
        if dom[*open.last().unwrap()].tag == "p" && closes_paragraph(&name) {
            open.pop();
        }
        end_implied(&dom, &mut open, &name);
        // A table's implied parts, as HTML's parser adds them.
        if matches!(name.as_str(), "td" | "th" | "tr" | "tbody" | "thead" | "tfoot" | "caption" | "colgroup" | "col") {
            table_parts(&mut dom, &mut open, &name);
        }
        let id = dom.create(element);
        let top = *open.last().unwrap();
        dom.add(parent_for(&dom, top), id);
        // Raw text up to its end tag, its one child: no markup in it (HTML's "in body" <xmp>, <noembed> and
        // <noframes>, read by the generic raw text algorithm, a self-closing flag ignored; WPT css-tables
        // `table-minmax`).
        if matches!(name.as_str(), "xmp" | "noembed" | "noframes") {
            let (raw, next) = raw_text(html, i, &name);
            i = next;
            if !raw.is_empty() {
                let raw = dom.text_node(raw);
                dom.add(id, raw);
            }
            continue;
        }
        if !self_closing && !VOID.contains(&name.as_str()) {
            open.push(id);
        }
    }
    flush_text(&mut dom, &mut open, &mut text);
    // Placed by the node that follows them, before the implied elements move any.
    let placed = comments
        .into_iter()
        .map(|(parent, at, text)| Comment { parent, before: dom[parent].children.get(at).copied(), text })
        .collect();
    dom.comments = std::sync::Arc::new(placed);
    imply_html_head_and_body(&mut dom);
    dom
}

/// Whether the current node is one of SVG's or MathML's, whose elements a slash closes (HTML's "in foreign content"): not
/// where they hold HTML again.
fn in_foreign_content(dom: &Dom, open: &[ElementId]) -> bool {
    let html = ["foreignobject", "desc", "annotation-xml", "mi", "mo", "mn", "ms", "mtext"];
    let last = open.iter().rev().map(|&e| dom[e].tag.as_str()).find(|&tag| matches!(tag, "svg" | "math") || html.contains(&tag));
    last.is_some_and(|tag| matches!(tag, "svg" | "math"))
}

/// The text read since the last tag, decoded, added to the current node. In a column group only white space stays:
/// other text ends the group, the white space before it staying, and is the table's.
fn flush_text(dom: &mut Dom, open: &mut Vec<ElementId>, text: &mut Vec<u8>) {
    if text.is_empty() {
        return;
    }
    let s = String::from_utf8(std::mem::take(text)).unwrap_or_default();
    let mut s = decode(&s);
    if in_column_group(dom, open) {
        let lead = s.len() - s.trim_start_matches(is_html_space).len();
        if lead < s.len() {
            if lead > 0 {
                let space = dom.text_node(s[..lead].to_string());
                let top = *open.last().unwrap();
                dom.add(top, space);
            }
            open.pop();
            s = s[lead..].to_string();
        }
    }
    let t = dom.text_node(s);
    let top = *open.last().unwrap();
    dom.add(top, t);
}

/// An end tag (its name in lower case): the open elements closed up to the one it names, if one is open.
fn end_tag(dom: &Dom, open: &mut Vec<ElementId>, name: &str) {
    // A column group ends at any end tag but a </col> (ignored) or a </template>; its own closes it below.
    if !matches!(name, "colgroup" | "col" | "template") && in_column_group(dom, open) {
        open.pop();
    }
    // What follows </body> or </html> still belongs to the body (HTML's "after body" insertion modes).
    if name == "body" || name == "html" {
        return;
    }
    if open.iter().any(|&e| dom[e].tag == name) {
        while open.len() > 1 && dom[*open.last().unwrap()].tag != name {
            open.pop();
        }
        if open.len() > 1 {
            open.pop();
        }
    }
}

/// A second `<html>` or `<body>` start tag adds its attributes to the one already there (those it does not have), a
/// second `<head>` is ignored (HTML's "in body" rules): true when there was one already, the tag then making no element.
fn merged_into_existing(dom: &mut Dom, open: &[ElementId], name: &str, element: &Element) -> bool {
    let already = if name == "html" {
        dom.elements(DOCUMENT).find(|&e| dom[e].tag == "html")
    } else if let Some(&in_stack) = open.iter().rev().find(|&&e| dom[e].tag == name) {
        Some(in_stack)
    } else if name == "head" {
        dom.elements(DOCUMENT).find(|&e| dom[e].tag == "html").and_then(|h| dom.elements(h).find(|&e| dom[e].tag == "head"))
    } else {
        None
    };
    let Some(already) = already else { return false };
    if name != "head" {
        for (key, value) in element.attributes.iter() {
            dom[already].try_add_attr(key, value.clone());
        }
    }
    true
}

/// Raw text (a script's, a style's) from `i` up to the closing tag of `name`: not markup. The text, and where reading
/// goes on (past the closing tag's `>`, or the end).
fn raw_text(html: &str, i: usize, name: &str) -> (String, usize) {
    let b = html.as_bytes();
    let n = b.len();
    let pattern = format!("</{name}");
    let end = find_ignore_case(b, pattern.as_bytes(), i);
    let raw = match end {
        Some(end) => html[i..end].to_string(),
        None => html[i..].to_string(),
    };
    let next = match end {
        Some(end) => match b[end..].iter().position(|&c| c == b'>') {
            Some(gt) => end + gt + 1,
            None => n,
        },
        None => n,
    };
    (raw, next)
}

/// What a start tag ends without its end tag being written: an `<li>` the one before it in the same list, a `<dt>` or a
/// `<dd>` the ones before it, an `<option>` an option, an `<optgroup>` an option and a group, ruby's parts one another
/// (HTML's "in body" and "in select" rules). The search for an item stops at an element that holds others (the list, a
/// table cell): HTML's special elements but address, div and p.
fn end_implied(dom: &Dom, open: &mut Vec<ElementId>, name: &str) {
    let ends: &[&str] = match name {
        "li" => &["li"],
        "dt" | "dd" => &["dt", "dd"],
        "option" => &["option"],
        "optgroup" => &["option", "optgroup"],
        "rt" | "rp" => &["rb", "rt", "rp"],
        "rb" | "rtc" => &["rb", "rt", "rp", "rtc"],
        _ => return,
    };
    if !matches!(name, "li" | "dt" | "dd") {
        while open.len() > 1 && ends.contains(&dom[*open.last().unwrap()].tag.as_str()) {
            open.pop();
        }
        return;
    }
    for at in (1..open.len()).rev() {
        let tag = dom[open[at]].tag.as_str();
        if ends.contains(&tag) {
            open.truncate(at);
            return;
        }
        if holds_items(tag) {
            return;
        }
    }
}

/// HTML's special elements but `address`, `div` and `p`: where the search for an open item ends.
fn holds_items(tag: &str) -> bool {
    matches!(
        tag,
        "applet" | "article" | "aside" | "blockquote" | "body" | "button" | "caption" | "center" | "col" | "colgroup" | "dd" | "details"
            | "dir" | "dl" | "dt" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "frameset" | "h1" | "h2" | "h3" | "h4"
            | "h5" | "h6" | "head" | "header" | "hgroup" | "html" | "iframe" | "li" | "listing" | "main" | "marquee" | "menu" | "nav"
            | "object" | "ol" | "pre" | "search" | "section" | "select" | "summary" | "table" | "tbody" | "td" | "template"
            | "textarea" | "tfoot" | "th" | "thead" | "tr" | "ul" | "svg" | "math"
    )
}

/// HTML's "has an element in button scope": an open `name` above the scope's markers (a table, a cell, a caption, an
/// applet, a marquee, an object, a template, a button, the html element, an svg or a math root).
fn in_button_scope(dom: &Dom, open: &[ElementId], name: &str) -> bool {
    for &e in open.iter().rev() {
        let tag = dom[e].tag.as_str();
        if tag == name {
            return true;
        }
        if matches!(tag, "applet" | "caption" | "html" | "table" | "td" | "th" | "marquee" | "object" | "template" | "button" | "svg" | "math") {
            return false;
        }
    }
    false
}

/// A block's start tag: it ends an open paragraph, as HTML's parser closes it.
fn closes_paragraph(name: &str) -> bool {
    matches!(
        name,
        "div" | "p" | "section" | "ul" | "ol" | "table" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "footer"
            | "article" | "aside" | "nav" | "main" | "blockquote" | "pre" | "form" | "hr" | "figure" | "dl" | "address" | "center"
            | "details" | "dialog" | "dir" | "fieldset" | "figcaption" | "hgroup" | "menu" | "search" | "summary" | "li" | "dt" | "dd"
            | "listing" | "plaintext" | "xmp"
    )
}

/// HTML's "in column group" insertion mode: the current node is a table's `<colgroup>`, written or implied around a
/// `<col>`. Only `<col>`s, `<template>`s, white space and comments stay in it: any other start tag, end tag or text ends
/// it first and is then read as in the table (https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-incolgroup;
/// as Blink: third_party/blink/renderer/core/html/parser/html_tree_builder.cc, kInColumnGroupMode in ProcessStartTag,
/// ProcessEndTag and ProcessCharacterBuffer, and ProcessColgroupEndTagForInColumnGroup, @158.0.8127.100). The C#
/// HtmlReader's InColumnGroup.
fn in_column_group(dom: &Dom, open: &[ElementId]) -> bool {
    dom[*open.last().unwrap()].tag == "colgroup" && open.iter().any(|&e| dom[e].tag == "table")
}

/// HTML's white space (tab, line feed, form feed, carriage return, space): what stays in a column group.
fn is_html_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0c' | '\r' | ' ')
}

/// A table's parts as HTML's parser places them (see the C# `TableParts`). An open column group has ended before a row,
/// a cell or a group comes here (`in_column_group`).
fn table_parts(dom: &mut Dom, open: &mut Vec<ElementId>, name: &str) {
    if !open.iter().rev().any(|&e| dom[e].tag == "table") {
        return;
    }
    // (A column group that is the current node has ended already, `in_column_group`: what it still is on the stack is
    // under a <template>, whose content is its own and is not closed from outside: the walk stops at a template as at
    // the table. Two fixes of the same defect met at the merge, 6c72151 adding "colgroup" here and 70f56e3 the
    // insertion mode; the second is HTML's rule, and `<colgroup><template><tbody>` closed the template with the first.)
    let closes: &[&str] = match name {
        "td" | "th" => &["td", "th"],
        "tr" => &["td", "th", "tr"],
        "col" => &["td", "th", "tr", "tbody", "thead", "tfoot", "caption"],
        _ => &["td", "th", "tr", "tbody", "thead", "tfoot", "caption", "colgroup"],
    };
    while let Some(closing) = open_table_part(dom, open, closes) {
        while *open.last().unwrap() != closing {
            open.pop();
        }
        open.pop();
    }
    let imply = |dom: &mut Dom, open: &mut Vec<ElementId>, tag: &str| {
        let implied = dom.create(Element::new(tag));
        let top = *open.last().unwrap();
        dom.add(parent_for(dom, top), implied);
        open.push(implied);
    };
    if matches!(name, "tr" | "td" | "th") && dom[*open.last().unwrap()].tag == "table" {
        imply(dom, open, "tbody");
    }
    if matches!(name, "td" | "th") && matches!(dom[*open.last().unwrap()].tag.as_str(), "tbody" | "thead" | "tfoot") {
        imply(dom, open, "tr");
    }
    if name == "col" && dom[*open.last().unwrap()].tag == "table" {
        imply(dom, open, "colgroup");
    }
}

/// The innermost open element of the table (or of a template in it) that is one of `closes`.
fn open_table_part(dom: &Dom, open: &[ElementId], closes: &[&str]) -> Option<ElementId> {
    for &e in open.iter().rev() {
        if dom[e].tag == "table" || dom[e].tag == "template" {
            return None;
        }
        if closes.contains(&dom[e].tag.as_str()) {
            return Some(e);
        }
    }
    None
}

fn is_blank_text(dom: &Dom, e: ElementId) -> bool {
    dom[e].is_text() && dom[e].text.as_deref().is_none_or(|t| t.chars().all(char::is_whitespace))
}

/// HTML's implied elements: a page without `html`, `head` or `body` tags gets them where the HTML parser puts them.
fn imply_html_head_and_body(dom: &mut Dom) {
    let html = html_element(dom);
    let head = dom.elements(html).find(|&e| dom[e].tag == "head");
    if let Some(head) = head {
        move_stray_head_content(dom, html, head);
    }
    if dom.elements(html).any(|e| dom[e].tag == "body") {
        move_content_before_body(dom, html);
        // A body of its own: the metadata before it still goes into a head, which the parser always makes.
        if head.is_none() {
            imply_head_before_body(dom, html);
        }
        return;
    }
    let body = dom.create(Element::new("body"));
    let children = std::mem::take(&mut dom[html].children);
    let mut in_body = false;
    let implicit_head = head.unwrap_or_else(|| dom.create(Element::new("head")));
    for child in children {
        if Some(child) == head {
            continue;
        }
        if !in_body && (is_blank_text(dom, child) || HEAD_ELEMENTS.contains(&dom[child].tag.as_str())) {
            if !dom[child].is_text() {
                dom.add(implicit_head, child);
            }
            continue;
        }
        in_body = true;
        dom.add(body, child);
    }
    dom.add(html, implicit_head);
    dom.add(html, body);
}

/// The document's `<html>`, made around all its children when the page has none.
fn html_element(dom: &mut Dom) -> ElementId {
    if let Some(found) = dom.elements(DOCUMENT).find(|&e| dom[e].tag == "html") {
        return found;
    }
    let html = dom.create(Element::new("html"));
    let top = std::mem::take(&mut dom[DOCUMENT].children);
    for child in top {
        dom.add(html, child);
    }
    dom.add(DOCUMENT, html);
    html
}

/// Text that is not white space, or an element that is not metadata, ends the head (HTML's "in head" anything else):
/// it and what follows it in the head go to the start of the body, an explicit <body> tag only adding its attributes.
fn move_stray_head_content(dom: &mut Dom, html: ElementId, head: ElementId) {
    let children = dom[head].children.clone();
    let stray = children.iter().position(|&c| {
        if dom[c].is_text() {
            !dom[c].text.as_deref().unwrap_or("").chars().all(is_white)
        } else {
            !HEAD_ELEMENTS.contains(&dom[c].tag.as_str())
        }
    });
    let Some(stray) = stray else { return };
    let moved: Vec<ElementId> = children[stray..].to_vec();
    // The white space before the text stays in the head.
    if dom[moved[0]].is_text()
        && let Some(first) = dom[moved[0]].text.clone()
    {
        let trimmed = first.trim_start_matches(is_white);
        if trimmed.len() < first.len() {
            dom[moved[0]].text = Some(trimmed.to_string());
        }
    }
    let body = dom.elements(html).find(|&e| dom[e].tag == "body");
    let (parent, before) = match body {
        Some(existing) => (existing, dom[existing].children.first().copied()),
        None => {
            // Right after the head, where the implied body takes them.
            let at = dom[html].children.iter().position(|&c| c == head).unwrap();
            (html, dom[html].children.get(at + 1).copied())
        }
    };
    for child in moved {
        dom.insert_before(parent, child, before);
    }
}

/// Content before an explicit `<body>` tag that is not metadata (text that is not white space, an element that does
/// not go into a head) began the body there: HTML's "after head" implies the body at it, and the `<body>` tag then only
/// adds its attributes ("in body"). It and all that follows it up to the tag, metadata included, go to the start of the
/// body (WPT css-sizing `flex-aspect-ratio-027`: its `<p>` and `<style>` before `</head><body>`).
fn move_content_before_body(dom: &mut Dom, html: ElementId) {
    let children = dom[html].children.clone();
    let Some(at_body) = children.iter().position(|&c| dom[c].tag == "body") else { return };
    let stray = children[..at_body].iter().position(|&c| {
        if dom[c].is_text() {
            !is_blank_text(dom, c)
        } else {
            dom[c].tag != "head" && !HEAD_ELEMENTS.contains(&dom[c].tag.as_str())
        }
    });
    let Some(stray) = stray else { return };
    let body = children[at_body];
    let first = dom[body].children.first().copied();
    for &child in &children[stray..at_body] {
        dom.insert_before(body, child, first);
    }
}

/// A page with a `<body>` and no `<head>`: the metadata before the body goes into an implied head, the blank text
/// before the body dropped.
fn imply_head_before_body(dom: &mut Dom, html: ElementId) {
    let implied = dom.create(Element::new("head"));
    let before = std::mem::take(&mut dom[html].children);
    let mut reached_body = false;
    let mut rest = Vec::new();
    for child in before {
        reached_body |= dom[child].tag == "body";
        if !reached_body && HEAD_ELEMENTS.contains(&dom[child].tag.as_str()) {
            dom.add(implied, child);
        } else if !is_blank_text(dom, child) || reached_body {
            rest.push(child);
        }
    }
    dom.add(html, implied);
    for child in rest {
        dom.add(html, child);
    }
}

/// The end of the tag starting at `start`, skipping a `>` inside a quoted value (a quote right after `=`).
fn tag_end(b: &[u8], start: usize) -> Option<usize> {
    let mut quote = 0u8;
    for i in start + 1..b.len() {
        let c = b[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if (c == b'"' || c == b'\'') && i > 0 && b[i - 1] == b'=' {
            quote = c;
        } else if c == b'>' {
            return Some(i);
        }
    }
    None
}

/// .NET's `char.IsWhiteSpace`.
pub fn is_white(c: char) -> bool {
    c.is_whitespace()
}

/// A start tag's name, in lower case, and its attributes (the first of a name wins); `xml`, their values normalized as
/// XML does (a tab or a line break is a space; a character reference stays what it names).
pub(crate) fn parse_tag(tag: &str, xml: bool) -> (Element, String) {
    let b = tag.as_bytes();
    // (A slash ends a name, the tag's or an attribute's; it is part of a value without quotes.)
    let mut i = past(tag, 0, |i| b[i] != b'/' && white_at(tag, i) == 0);
    let name = tag[..i].lower_invariant();
    let mut element = Element::new(&name);
    while i < b.len() {
        i = past_white(tag, i, b'/');
        let name_start = i;
        i = past(tag, i, |i| !matches!(b[i], b'=' | b'/') && white_at(tag, i) == 0);
        let attribute = tag[name_start..i].lower_invariant();
        if attribute.is_empty() {
            break;
        }
        i = past_white(tag, i, b' ');
        let mut value = "";
        if i < b.len() && b[i] == b'=' {
            (value, i) = attribute_value(tag, i + 1);
        }
        if xml {
            element.try_add_attr(&attribute, decode_with(&value.replace(['\t', '\n', '\r'], " "), true));
        } else {
            element.try_add_attr(&attribute, decode_with(value, true));
        }
    }
    // (No room for more: a list grows by four, 192 bytes, and most elements have one or two.)
    element.attributes.shrink_to_fit();
    (element, name)
}

/// How many bytes the white space at `i` of a tag has; 0 when what is there is none (or is within a character).
fn white_at(tag: &str, i: usize) -> usize {
    match tag.as_bytes()[i] {
        c if c.is_ascii() => usize::from(is_white(c as char)),
        _ if tag.is_char_boundary(i) => tag[i..].chars().next().filter(|&c| is_white(c)).map_or(0, char::len_utf8),
        _ => 0,
    }
}

/// The first place from `i` of a tag where `more` does not hold, or its end.
fn past(tag: &str, i: usize, more: impl Fn(usize) -> bool) -> usize {
    (i..tag.len()).find(|&i| !more(i)).unwrap_or(tag.len())
}

/// The first place from `i` of a tag that holds neither white space nor `also`, or its end.
fn past_white(tag: &str, mut i: usize, also: u8) -> usize {
    while i < tag.len() {
        i += match white_at(tag, i) {
            0 if tag.as_bytes()[i] != also => break,
            0 => 1,
            length => length,
        };
    }
    i
}

/// An attribute's value in a start tag, from `i` (past its `=`): quoted, or up to the next white space. The value, and
/// the place past it.
fn attribute_value(tag: &str, i: usize) -> (&str, usize) {
    let b = tag.as_bytes();
    let i = past_white(tag, i, b' ');
    if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
        let end = past(tag, i + 1, |k| b[k] != b[i]);
        return (&tag[i + 1..end], (end + 1).min(b.len()));
    }
    let end = past(tag, i, |k| white_at(tag, k) == 0);
    (&tag[i..end], end)
}

/// Whether an HTML page is in the HTML Standard's limited-quirks mode, or in quirks mode: its lines are as high as what
/// they hold (Quirks Mode §3.1, the line height calculation quirk). An XML document is in neither (Chromium 152, an XHTML
/// 1.0 Transitional page read as XML).
pub fn has_line_quirk(dom: &Dom) -> bool {
    if is_quirks_mode(dom) {
        return true;
    }
    let Some(doctype) = dom[DOCUMENT].attr("#doctype") else { return true };
    let text = doctype.lower_invariant();
    let Some(public_at) = text.find("public") else { return false };
    let public_id = text[public_at + 6..].trim_start().trim_start_matches(['"', '\'']);
    // (An HTML 4.01 one without a system identifier is in quirks mode.)
    ["-//w3c//dtd xhtml 1.0 frameset//", "-//w3c//dtd xhtml 1.0 transitional//", "-//w3c//dtd html 4.01 frameset//", "-//w3c//dtd html 4.01 transitional//"]
        .iter()
        .any(|prefix| public_id.starts_with(prefix))
}

/// Whether a page is laid out in quirks mode, as the HTML Standard decides it from the doctype (see the C#).
pub fn is_quirks_mode(dom: &Dom) -> bool {
    let Some(doctype) = dom[DOCUMENT].attr("#doctype") else { return true };
    let text = doctype.lower_invariant();
    let name = text.split([' ', '\t', '\n', '\r']).find(|w| !w.is_empty()).unwrap_or("");
    if name != "html" {
        return true;
    }
    let has_system = text.contains("http://")
        || text.chars().filter(|&c| c == '"').count() >= 4
        || text.chars().filter(|&c| c == '\'').count() >= 4;
    let Some(public_at) = text.find("public") else {
        return text.contains("system")
            && !text.contains("about:legacy-compat")
            && text.contains("http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd");
    };
    let public_id = text[public_at + 6..].trim().trim_matches(['"', '\'']);
    const QUIRKS: &[&str] = &["-//w3o//dtd w3 html strict 3.0//en//", "-/w3c/dtd html 4.0 transitional/en", "html"];
    if QUIRKS.contains(&public_id) {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "+//silmaril//dtd html pro v0r11 19970101//", "-//as//dtd html 3.0 aswedit + extensions//",
        "-//advasoft ltd//dtd html 3.0 aswedit + extensions//", "-//ietf//dtd html 2.0", "-//ietf//dtd html 3",
        "-//ietf//dtd html level", "-//ietf//dtd html strict", "-//ietf//dtd html//", "-//metrius//dtd metrius presentational//",
        "-//microsoft//dtd internet explorer", "-//netscape comm. corp.//dtd", "-//o'reilly and associates//dtd html",
        "-//softquad", "-//spyglass//dtd html 2.0 extended//", "-//sq//dtd html 2.0 hotmetal + extensions//",
        "-//sun microsystems corp.//dtd hotjava", "-//w3c//dtd html 3 1995-03-24//", "-//w3c//dtd html 3.2",
        "-//w3c//dtd html 4.0 frameset//", "-//w3c//dtd html 4.0 transitional//", "-//w3c//dtd html experimental",
        "-//w3c//dtd w3 html//", "-//w3o//dtd w3 html 3.0//", "-//webtechs//dtd mozilla html",
    ];
    if PREFIXES.iter().any(|p| public_id.starts_with(p)) {
        return true;
    }
    !has_system
        && (public_id.starts_with("-//w3c//dtd html 4.01 frameset//")
            || public_id.starts_with("-//w3c//dtd html 4.01 transitional//"))
}

/// HTML character references as the HTML Standard reads them (§13.2.5.72-80; the C# `HtmlReader.Decode`, 500e0526): every
/// name of its table (2 231, not .NET's 253 of HTML 4: `&lcub;`, `&check;`…), the longest that matches; the legacy names
/// without their semicolon (`&copy 2020`); decimal and hex numbers, their semicolon optional, with Windows-1252's
/// characters for 0x80-0x9F and U+FFFD for 0, surrogates and past U+10FFFF.
pub fn decode(text: &str) -> String {
    decode_with(text, false)
}

/// As `decode`, `attribute`: in an attribute's value, where a legacy name that a letter, a digit or `=` follows stays as
/// it is (`?a=1&copy=2`).
pub fn decode_with(text: &str, attribute: bool) -> String {
    let Some(first) = text.find('&') else { return text.to_string() };
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..first]);
    let mut i = first;
    while i < b.len() {
        if b[i] != b'&' {
            let next = text[i..].find('&').map_or(b.len(), |p| p + i);
            out.push_str(&text[i..next]);
            i = next;
            continue;
        }
        let end = if i + 1 < b.len() && b[i + 1] == b'#' { numeric(text, i + 2, &mut out) } else { named(text, i + 1, attribute, &mut out) };
        if end > 0 {
            i = end;
        } else {
            out.push('&');
            i += 1;
        }
    }
    out
}

/// A name of the table, as written (with its semicolon when it has one).
fn entity(name: &str) -> Option<&'static str> {
    ENTITIES.binary_search_by(|(k, _)| k.as_bytes().cmp(name.as_bytes())).ok().map(|at| ENTITIES[at].1)
}

// A named reference at `at` (after the ampersand): the longest name of the table there, appended; where it ends, or 0
// (nothing matched, or a legacy name in an attribute that a letter, a digit or = follows: the text stays as it is).
fn named(text: &str, at: usize, attribute: bool, out: &mut String) -> usize {
    let b = text.as_bytes();
    if at >= b.len() || !b[at].is_ascii_alphanumeric() {
        return 0;
    }
    // A name of the table is letters and digits, then its semicolon if it has one: none is longer than this run (each of
    // the thirty lengths was looked up for every `&amp;` of the page).
    let run = b[at..].iter().take(LONGEST).take_while(|c| c.is_ascii_alphanumeric()).count();
    let longest = if b.get(at + run) == Some(&b';') { run + 1 } else { run };
    for length in (1..=longest).rev() {
        let after = at + length;
        // Names are ASCII: a run that cuts a character in two is no name.
        let Some(name) = text.get(at..after) else { continue };
        let Some(value) = entity(name) else { continue };
        if attribute && b[after - 1] != b';' && after < b.len() && (b[after] == b'=' || b[after].is_ascii_alphanumeric()) {
            return 0;
        }
        out.push_str(value);
        return after;
    }
    0
}

// Windows-1252's characters where a numeric reference names 0x80-0x9F (the HTML Standard's table; 0 where it keeps the
// number).
const WINDOWS_1252: [u32; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017D, 0, 0,
    0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

// A numeric reference at `at` (after "&#"): decimal, or hex after x or X, its semicolon optional; where it ends, or 0
// when no digit follows (the text stays as it is).
fn numeric(text: &str, at: usize, out: &mut String) -> usize {
    let b = text.as_bytes();
    let hex = at < b.len() && (b[at] == b'x' || b[at] == b'X');
    let radix: u32 = if hex { 16 } else { 10 };
    let mut i = if hex { at + 1 } else { at };
    let start = i;
    let mut value: u64 = 0;
    while i < b.len() && (if hex { b[i].is_ascii_hexdigit() } else { b[i].is_ascii_digit() }) {
        value = (value * radix as u64 + (b[i] as char).to_digit(radix).unwrap_or(0) as u64).min(0x110000);
        i += 1;
    }
    if i == start {
        return 0;
    }
    if i < b.len() && b[i] == b';' {
        i += 1;
    }
    out.push(char::from_u32(referenced_code(value as u32)).unwrap_or('\u{FFFD}'));
    i
}

/// The character a numeric reference's number stands for: a C1 control as Windows-1252 reads it, the replacement
/// character for 0, a surrogate or past Unicode.
fn referenced_code(code: u32) -> u32 {
    if (0x80..=0x9F).contains(&code) && WINDOWS_1252[(code - 0x80) as usize] != 0 {
        WINDOWS_1252[(code - 0x80) as usize]
    } else if code == 0 || code > 0x10FFFF || (0xD800..=0xDFFF).contains(&code) {
        0xFFFD
    } else {
        code
    }
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() {
        return None;
    }
    hay[from..].windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

fn find_ignore_case(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() {
        return None;
    }
    hay[from..].windows(needle.len()).position(|w| w.eq_ignore_ascii_case(needle)).map(|p| p + from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_is_one_of_the_words() {
        for classes in ["", " ", "a", "ab", "a b", " a\tb\nab\r\u{c}dark:a ", "a-b a_b", "é aé a", "a\u{b}b", "b\u{a0}a"] {
            for word in ["", "a", "b", "ab", "dark:a", "a-b", "é", "aé", "a b", " "] {
                assert_eq!(has_word(classes.as_bytes(), word.as_bytes()), class_words(classes).any(|c| c == word), "{word:?} in {classes:?}");
            }
        }
    }

    /// The tags read a character at a time before, kept as they were read: white space of any script, quotes, slashes.
    #[test]
    fn a_tag_is_read_whatever_its_white_space_and_characters() {
        let read = |tag: &str| {
            let (element, name) = parse_tag(tag, false);
            (name, element.attributes.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("|"))
        };
        let is = |name: &str, attributes: &str| (name.to_string(), attributes.to_string());
        assert_eq!(read("a"), is("a", ""));
        assert_eq!(read("A HREF = \"x y\"  b='c\"d'/e"), is("a", "href=x y|b=c\"d|e="));
        assert_eq!(read("img alt=été\u{a0}src=\u{3000}à\u{2003}c"), is("img", "alt=été|src=à|c="));
        assert_eq!(read("p title=\"日本\u{3000}語"), is("p", "title=日本\u{3000}語"));
        assert_eq!(read("p É='&eacute;' é=2 =x y=3"), is("p", "é=é"));
        assert_eq!(read("p a=1 a=2 ="), is("p", "a=1"));
        assert_eq!(read("p a="), is("p", "a="));
        assert_eq!(read("p a=\""), is("p", "a="));
        assert_eq!(read("p a=b/ c"), is("p", "a=b/|c="));
    }

    /// A slash at the end of a tag (Edge 159): part of a value without quotes, nothing after an element of HTML, the end of
    /// one of SVG's or MathML's. (A page made small says `<a href=/>`: its links had no address nor text.)
    #[test]
    fn a_slash_ends_a_tag_in_svg_alone() {
        fn write(dom: &Dom, e: ElementId, out: &mut String) {
            for &c in &dom[e].children {
                if dom[c].is_text() {
                    out.push_str(dom[c].text.as_deref().unwrap_or(""));
                } else {
                    let attributes: String = dom[c].attributes.iter().map(|(k, v)| format!(" {k}={v}")).collect();
                    out.push_str(&format!("<{}{attributes}>", dom[c].tag));
                    write(dom, c, out);
                    out.push_str("</>");
                }
            }
        }
        let read = |html: &str| {
            let dom = parse(&format!("<!doctype html><html><head></head><body>{html}</body></html>"), false);
            let body = dom.nodes.iter().position(|n| n.tag == "body").map(|i| i as ElementId).unwrap();
            let mut out = String::new();
            write(&dom, body, &mut out);
            out
        };
        for (html, tree) in [
            ("<a href=/>x</a>y", "<a href=/>x</>y"),
            ("<a href=/a/>x</a>", "<a href=/a/>x</>"),
            ("<a href='/' />x</a>", "<a href=/>x</>"),
            ("<u/>x</u>y", "<u>x</>y"),
            ("<b a/>x</b>", "<b a=>x</>"),
            ("<br/>x<img src=a/>y", "<br></>x<img src=a/></>y"),
            ("<svg><g/><path d=x /><a><g/></a></svg>y", "<svg><g></><path d=x></><a><g></></></>y"),
            ("<svg/>x", "<svg></>x"),
            ("<svg><foreignObject><b/>x</b><svg><g/></svg></foreignObject><g/></svg>", "<svg><foreignobject><b>x</><svg><g></></></><g></></>"),
            ("<math><mi/><mrow/></math>x", "<math><mi></><mrow></></>x"),
        ] {
            assert_eq!(read(html), tree, "{html}");
        }
    }

    #[test]
    fn the_top_of_a_page_ends_after_so_many_elements() {
        let page = format!("<!DOCTYPE html><body><ul>{}</ul><p>after", "<li><b>x</b></li>".repeat(100));
        let count = |dom: &Dom| dom.nodes.len();
        let (whole, cut) = top_of(1000, || parse(&page, false));
        assert!(!cut, "a page of fewer is whole");
        assert_eq!(count(&whole), count(&parse(&page, false)));
        let (top, cut) = top_of(50, || parse(&page, false));
        assert!(cut);
        assert!((50..60).contains(&count(&top)), "{}", count(&top));
        assert_eq!(count(&parse(&page, false)), count(&whole), "read whole again after it");
    }

    #[test]
    fn entities_are_sorted() {
        assert!(ENTITIES.windows(2).all(|w| w[0].0.as_bytes() < w[1].0.as_bytes()));
        assert_eq!(ENTITIES.len(), 2231);
        assert_eq!(ENTITIES.iter().map(|e| e.0.len()).max(), Some(LONGEST));
        // What `named` reads them by.
        assert!(ENTITIES.iter().all(|e| !e.0.is_empty() && e.0.strip_suffix(';').unwrap_or(e.0).bytes().all(|c| c.is_ascii_alphanumeric())));
    }

    // The C# HtmlCharacterReferenceTests (500e0526), case for case.
    #[test]
    fn text_takes_the_standards_references() {
        for (html, text) in [
            ("&lcub;x&rcub;", "{x}"),
            ("&check; &hellip; &rarr;", "\u{2713} \u{2026} \u{2192}"),
            ("&copy 2020", "\u{a9} 2020"),
            ("AT&T and &unknown; stay", "AT&T and &unknown; stay"),
            ("I'm &notit; I tell you", "I'm \u{ac}it; I tell you"),
            ("I'm &notin; I tell you", "I'm \u{2209} I tell you"),
            ("&#123;&#x7D;&#X7b", "{}{"),
            ("&#x80;&#150;&#x81;", "\u{20ac}\u{2013}\u{81}"),
            ("&#0;&#xD800;&#x110000;", "\u{fffd}\u{fffd}\u{fffd}"),
            ("&#;&#x;", "&#;&#x;"),
            ("&ZeroWidthSpace;&NoBreak;", "\u{200b}\u{2060}"),
            ("&Afr;", "\u{1d504}"),
        ] {
            assert_eq!(decode(html), text, "{html}");
        }
    }

    #[test]
    fn an_attribute_keeps_a_legacy_name_before_a_letter_a_digit_or_equals() {
        for (value, decoded) in [
            ("?a=1&copy=2", "?a=1&copy=2"),
            ("?a=1&copyx", "?a=1&copyx"),
            ("?a=1&copy;=2", "?a=1\u{a9}=2"),
            ("&copy 2020", "\u{a9} 2020"),
            ("x&amp;y", "x&y"),
        ] {
            assert_eq!(decode_with(value, true), decoded, "{value}");
        }
    }

    #[test]
    fn the_parser_decodes_text_and_attributes() {
        let dom = parse("<p title=\"a&copy=b &lcub;\">&lcub;&nbsp;&rcub;</p>", false);
        let p = dom.find(DOCUMENT, "p").unwrap();
        assert_eq!(dom[p].attr("title"), Some("a&copy=b {"));
        let text = dom[p].children[0];
        assert_eq!(dom[text].text.as_deref(), Some("{\u{a0}}"));
    }

    #[test]
    fn implies_head_and_body() {
        let dom = parse("<!doctype html><title>t</title><p>a<div>b</div>", false);
        let html = dom.elements(DOCUMENT).next().unwrap();
        let tags: Vec<&str> = dom.elements(html).map(|e| dom[e].tag.as_str()).collect();
        assert_eq!(tags, ["head", "body"]);
        let body = dom.find(DOCUMENT, "body").unwrap();
        let tags: Vec<&str> = dom.elements(body).map(|e| dom[e].tag.as_str()).collect();
        assert_eq!(tags, ["p", "div"]);
        assert!(!is_quirks_mode(&dom));
    }

    #[test]
    fn content_before_a_body_tag_begins_the_body() {
        // HTML's "after head": a <p> implies the body, and the <body> tag after it only adds its attributes; the
        // metadata after the <p> is the body's too (WPT css-sizing `flex-aspect-ratio-027`).
        let tags = |dom: &Dom, of: ElementId| -> Vec<String> {
            dom.elements(of).filter(|&e| !dom[e].is_text()).map(|e| dom[e].tag.clone()).collect()
        };
        for page in [
            "<!doctype html><title>t</title><p>a</p>\n<style>p {}</style>\n</head>\n<body class=\"b\"><div>b</div>",
            "<!doctype html><head><title>t</title></head><p>a</p>\n<style>p {}</style>\n<body class=\"b\"><div>b</div>",
        ] {
            let dom = parse(page, false);
            let html = dom.elements(DOCUMENT).next().unwrap();
            assert_eq!(tags(&dom, html), ["head", "body"], "{page}");
            let head = dom.find(DOCUMENT, "head").unwrap();
            assert_eq!(tags(&dom, head), ["title"], "{page}");
            let body = dom.find(DOCUMENT, "body").unwrap();
            assert_eq!(tags(&dom, body), ["p", "style", "div"], "{page}");
            assert_eq!(dom[body].attr("class"), Some("b"));
        }
    }

    #[test]
    fn an_end_tag_p_with_no_paragraph_open_makes_an_empty_one() {
        // HTML's "in body" end tag "p": the <ul> closed the paragraph, the </p> after it makes another.
        let dom = parse("<body><p>a<ul><li>b</ul></p><button></p></button>", false);
        let body = dom.find(DOCUMENT, "body").unwrap();
        assert_eq!(shape(&dom, body), "body(p('a') ul(li('b')) p button(p))");
    }

    #[test]
    fn a_comment_ends_at_a_bang_too() {
        let dom = parse("<body><!-- a --!><p>b</p><!-- c --></body>", false);
        let body = dom.find(DOCUMENT, "body").unwrap();
        assert_eq!(shape(&dom, body), "body(p('b'))");
    }

    #[test]
    fn xmp_holds_raw_text() {
        let dom = parse("<body><p>a<xmp><table><td>&amp;</td></xmp><div>b</div>", false);
        let body = dom.find(DOCUMENT, "body").unwrap();
        assert_eq!(shape(&dom, body), "body(p('a') xmp('<table><td>&amp;</td>') div('b'))");
    }

    /// An element as compared: its tag and its children, a text quoted.
    fn shape(dom: &Dom, e: ElementId) -> String {
        if dom[e].is_text() {
            return format!("'{}'", dom[e].text.as_deref().unwrap_or(""));
        }
        let kids: Vec<String> = dom[e].children.iter().map(|&c| shape(dom, c)).collect();
        if kids.is_empty() { dom[e].tag.clone() } else { format!("{}({})", dom[e].tag, kids.join(" ")) }
    }

    #[test]
    fn a_row_or_a_cell_after_a_column_leaves_its_column_group() {
        // HTML's "in column group" insertion mode: a row or a cell pops the column group a column opened (implied or
        // not) and is taken again "in table": a row in an implied tbody, a cell in an implied tbody and tr (Edge 158
        // builds these trees; WPT's fixed-layout-calc-width-001 and auto-layout-calc-width-001 had their row in the
        // colgroup). The C# TablePartsTests, case for case.
        for (html, want) in [
            ("<table><col><tr><td>a</table>", "table(colgroup(col) tbody(tr(td('a'))))"),
            ("<table><colgroup><col><col><tr><td>a<td>b</table>", "table(colgroup(col col) tbody(tr(td('a') td('b'))))"),
            ("<table><col><td>a</table>", "table(colgroup(col) tbody(tr(td('a'))))"),
            ("<table><col><th>a</table>", "table(colgroup(col) tbody(tr(th('a'))))"),
            ("<table><col><tbody><tr><td>a</table>", "table(colgroup(col) tbody(tr(td('a'))))"),
            ("<table><col><caption>c</caption><tr><td>a</table>", "table(colgroup(col) caption('c') tbody(tr(td('a'))))"),
            ("<table><tr><td>a<table><col><tr><td>b</table></table>", "table(tbody(tr(td('a' table(colgroup(col) tbody(tr(td('b'))))))))"),
        ] {
            let dom = parse(html, false);
            assert_eq!(shape(&dom, dom.find(DOCUMENT, "table").unwrap()), want, "{html}");
        }
    }

    #[test]
    fn tables_get_their_parts() {
        let dom = parse("<table><tr><td>a<td>b</table>", false);
        let table = dom.find(DOCUMENT, "table").unwrap();
        let tbody = dom.elements(table).next().unwrap();
        assert_eq!(dom[tbody].tag, "tbody");
        let tr = dom.elements(tbody).next().unwrap();
        assert_eq!(dom.elements(tr).count(), 2);
    }
}
