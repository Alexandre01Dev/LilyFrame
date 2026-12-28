//! A page's tree (the C# `HtmlElement`), as `lilyframe_html`, the one HTML parser of the compiler and of the page's
//! scripts, builds it (`tree`), or `crate::xhtml` for an XML page. The tree is an arena: an element is its index, the
//! document 0.

use crate::casing::InvariantCase;
use crate::node::{Apart, OrNone};
use lilyframe_html::{Doctype, Mode};
pub(crate) mod prepared;
mod tree;

pub type ElementId = usize;

/// The document's element (its index in the arena).
pub const DOCUMENT: ElementId = 0;

/// The tree of a view transition's boxes (`Element::tree`), under the root element beside the page's: no shadow tree's.
pub const VIEW_TRANSITION_TREE: i32 = i32::MIN;

/// An element, or a text node (tag `#text`), of a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    /// The tag in lower case; `#text` for text, `#document` for the document. A foreign element's (see `namespace`) is
    /// `{namespace}local`: none of HTML's tags, so nothing of HTML's meaning applies to it.
    pub tag: String,
    /// IDL state. Setting this property must not create a matching HTML attribute.
    pub indeterminate: bool,
    pub popover_open: bool,
    /// A custom element its page's scripts defined (`Element::is_defined`).
    pub defined: bool,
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

/// Where an open `::picker(select)` is: its place in the top layer, and the offsets and the limits its scripts found for it,
/// in CSS pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picker {
    pub order: u32,
    pub place: Vec<(&'static str, f64)>,
}

impl Picker {
    /// `left`, then `top` or (after a `^`) `bottom`, the least width and the most height, separated by spaces.
    pub fn parse(order: u32, text: &str) -> Option<Picker> {
        let words: Vec<&str> = text.split(' ').collect();
        let [left, edge, width, height] = words[..] else { return None };
        let (side, edge) = edge.strip_prefix('^').map_or(("top", edge), |bottom| ("bottom", bottom));
        let of = |name: &'static str, value: &str| Some((name, value.parse::<f64>().ok().filter(|v| v.is_finite())?));
        Some(Picker { order, place: vec![of("left", left)?, of(side, edge)?, of("min-width", width)?, of("max-height", height)?] })
    }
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
    /// What a file input says of the files chosen in it; None while there is none.
    pub chosen: Option<Box<str>>,
    /// An element in full screen (`:fullscreen`).
    pub fullscreen: bool,
    /// An element of the top layer (a modal dialog, an open popover, one in full screen): the order it was opened in, from 1; 0 out of it.
    pub top_layer: u32,
    /// The box of options its page's scripts opened for a drop-down list the page draws (`appearance: base-select`).
    pub picker: Option<Box<Picker>>,
    /// What a `<template>` was written with: the children of its contents, a document fragment of a document of its own
    /// (HTML §4.12.3), and none of its `children`, so that no style, selector, sheet, script nor picture in there is the
    /// page's. Their `parent` is the template all the same, which holds them (`Element::held`, `Dom::detach`).
    pub contents: Vec<ElementId>,
    /// Its id and its `class` in lower case, in a page where they match in any case (`Dom::any_case`): those of them
    /// that have a capital.
    lower: Option<Box<[Option<String>; 2]>>,
}

impl OrNone for RareElement {
    fn none() -> &'static RareElement {
        static NONE: RareElement = RareElement { local: None, namespace: None, adopted: Vec::new(), modal: false, chosen: None, fullscreen: false, top_layer: 0, picker: None, contents: Vec::new(), lower: None };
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

    /// `:defined`: an element of a name of its own, or `is` one, once its page's scripts defined it; any other.
    pub fn is_defined(&self) -> bool {
        const TAKEN: [&str; 8] =
            ["annotation-xml", "color-profile", "font-face", "font-face-src", "font-face-uri", "font-face-format", "font-face-name", "missing-glyph"];
        self.defined || self.is_foreign() || !(self.tag.contains('-') && !TAKEN.contains(&self.tag.as_str()) || self.attr("is").is_some_and(|is| is.contains('-')))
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

    /// The id as the cascade matches it: in lower case in a page where ids match in any case, as its selectors have it
    /// there (`Dom::any_case`).
    pub fn id_name(&self) -> Option<&str> {
        self.lower.as_ref().and_then(|l| l[0].as_deref()).or_else(|| self.id())
    }

    /// The `class` as the cascade matches it (`id_name`).
    pub fn class_names(&self) -> Option<&str> {
        self.lower.as_ref().and_then(|l| l[1].as_deref()).or_else(|| self.attr("class"))
    }

    /// All it holds, in order: a template's contents, then its children. For what goes over the whole source, as the
    /// page's scripts are given it; what styles, draws or searches the page goes over `children`.
    pub fn held(&self) -> impl DoubleEndedIterator<Item = ElementId> + '_ {
        self.contents.iter().chain(&self.children).copied()
    }

    /// Whether it has the class `name`, as the cascade matches it (`id_name`).
    pub fn has_class(&self, name: &str) -> bool {
        self.class_names().is_some_and(|classes| has_word(classes.as_bytes(), name.as_bytes()))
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
    /// Whether classes and ids match whatever their case, as in quirks mode (Selectors 4 §4.1, ASCII letters only):
    /// each element then has the names the cascade matches in lower case (`Element::id_name`), and the cascade its
    /// selectors' (`selector::lower_names`), so that its indexes hash one form of each. Said by `match_in_any_case`.
    any_case: bool,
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
        Dom { nodes: Nodes(vec![std::sync::Arc::new(Element::new("#document"))]), comments: Default::default(), any_case: false }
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
        let id = self.nodes.len() - 1;
        self.name(id);
        id
    }

    /// Whether classes and ids match in any case (`any_case`).
    pub fn matches_in_any_case(&self) -> bool {
        self.any_case
    }

    /// Makes classes and ids match in any case, or as written: every element's names made what that wants.
    pub fn match_in_any_case(&mut self, any_case: bool) {
        if self.any_case != any_case {
            self.any_case = any_case;
            for id in 0..self.nodes.len() {
                self.name(id);
            }
        }
    }

    /// To be called once `id`'s attributes changed: the names the cascade matches made again (`Element::id_name`).
    pub fn name(&mut self, id: ElementId) {
        let e = &self.nodes.0[id];
        if !self.any_case && e.lower.is_none() {
            return;
        }
        let lower = |v: Option<&str>| v.filter(|v| self.any_case && v.bytes().any(|b| b.is_ascii_uppercase())).map(str::to_ascii_lowercase);
        let names = [lower(e.id()), lower(e.attr("class"))];
        let names = names.iter().any(Option::is_some).then(|| Box::new(names));
        if e.lower != names {
            self.nodes[id].lower = names;
        }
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
            if !self.nodes[parent].contents.is_empty() {
                self.nodes[parent].contents.retain(|&c| c != child);
            }
        }
    }

    /// What a parser put in a page's HTML `templates` made their contents (`RareElement::contents`), once the page is
    /// read: Chromium's two put it there (HTMLConstructionSite::InsertionLocation, XMLDocumentParser::StartElementNs).
    pub(crate) fn part(&mut self, templates: impl IntoIterator<Item = ElementId>) {
        for id in templates {
            let template = &mut self.nodes[id];
            template.contents = std::mem::take(&mut template.children);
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
        for c in dom[at].held() {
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
        // Its tree (what a template in it holds is not) and its slots, in tree order.
        let mut slots = Vec::new();
        let mut stack: Vec<ElementId> = dom[template].contents.iter().rev().copied().collect();
        while let Some(n) = stack.pop() {
            flat[n].tree = tree;
            if dom[n].tag == "slot" {
                slots.push(n);
            }
            stack.extend(dom[n].children.iter().rev().copied());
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
        lists.push((host, dom[template].contents.clone()));
        flat[template].contents = Vec::new();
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

/// Where a page read for its top ends (`top_of`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TopEnd {
    /// The least nodes it has, the texts among them, and how many of them follow the first text of a paragraph.
    pub nodes: usize,
    pub after: usize,
    /// The most nodes it has, wherever its paragraphs are, and the most bytes of text.
    pub most_nodes: usize,
    pub most_text: usize,
}

impl TopEnd {
    /// Whether a page ends here: of so many `nodes`, so many bytes of `text`, and so many nodes at the first text of a
    /// paragraph.
    pub(crate) fn reached(&self, nodes: usize, text: usize, paragraph: Option<usize>) -> bool {
        nodes > self.most_nodes || text >= self.most_text || nodes > self.nodes && paragraph.is_some_and(|at| nodes >= at + self.after)
    }
}

/// Whether a script of a page's head runs before a browser shows anything of it: neither deferred, asynchronous, a module nor
/// data. `kind`: its `type`, in lower case.
pub fn script_runs_first(src: bool, asynchronous: bool, deferred: bool, kind: Option<&str>) -> bool {
    !asynchronous && !(deferred && src) && !kind.is_some_and(|k| k == "module" || k.ends_with("json") || k == "importmap" || k == "speculationrules")
}

thread_local! {
    /// Where the pages read end (`top_of`), and whether one had more.
    static TOP: std::cell::Cell<(Option<TopEnd>, bool)> = const { std::cell::Cell::new((None, false)) };
}

/// Runs `open` with the pages read on this thread ended at `end`, as if the rest had not come yet; and whether one was:
/// the top of a long page, shown while the whole of it is compiled, as a browser shows a page that is still arriving.
pub fn top_of<T>(end: TopEnd, open: impl FnOnce() -> T) -> (T, bool) {
    struct Back((Option<TopEnd>, bool));
    impl Drop for Back {
        fn drop(&mut self) {
            TOP.set(self.0);
        }
    }
    let _back = Back(TOP.replace((Some(end), false)));
    let opened = open();
    (opened, TOP.get().1)
}

pub use prepared::Shape;

/// A stored document (`prepared::encode`), ended where `top_of` says when it is asked for on this thread.
pub(crate) fn stored(data: &[u8]) -> Option<Dom> {
    let Some(top) = TOP.get().0 else { return prepared::decode(data) };
    let (dom, cut) = prepared::decode_top(data, top)?;
    if cut {
        TOP.set((Some(top), true));
    }
    Some(dom)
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
    let (building, _) = lilyframe_html::parse_document(tree::Building::new(html, scripting), html, scripting);
    let mut dom = building.finish();
    dom.match_in_any_case(is_quirks_mode(&dom));
    dom
}

/// .NET's `char.IsWhiteSpace`.
pub fn is_white(c: char) -> bool {
    c.is_whitespace()
}

/// An XML start tag's name, in lower case, and its attributes (the first of a name wins), their values normalized as XML
/// does (a tab or a line break is a space; a character reference stays what it names).
pub(crate) fn parse_tag(tag: &str) -> (Element, String) {
    let b = tag.as_bytes();
    let mut i = past(tag, 0, |i| white_at(tag, i) == 0);
    let name = tag[..i].lower_invariant();
    let mut element = Element::new(&name);
    while i < b.len() {
        i = past_white(tag, i, b'/');
        let name_start = i;
        i = past(tag, i, |i| b[i] != b'=' && white_at(tag, i) == 0);
        let attribute = tag[name_start..i].lower_invariant();
        if attribute.is_empty() {
            break;
        }
        i = past_white(tag, i, b' ');
        let mut value = "";
        if i < b.len() && b[i] == b'=' {
            (value, i) = attribute_value(tag, i + 1);
        }
        element.try_add_attr(&attribute, decode_with(&value.replace(['\t', '\n', '\r'], " "), true));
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
    mode(dom) != Mode::NoQuirks
}

/// Whether a page is laid out in quirks mode, as the HTML Standard decides it from the doctype (see the C#).
pub fn is_quirks_mode(dom: &Dom) -> bool {
    mode(dom) == Mode::Quirks
}

/// The doctype's name, public and system identifiers, as `document.doctype` has them; None for a page without one. (Of
/// one that the page's end cuts, the name is lost: `tree::Building::doctype`.)
pub fn doctype(dom: &Dom) -> Option<[String; 3]> {
    let doctype = Doctype::read(dom[DOCUMENT].attr("#doctype")?, true);
    Some([doctype.name, doctype.public, doctype.system].map(Option::unwrap_or_default))
}

/// The mode the parser gives a page of that doctype.
fn mode(dom: &Dom) -> Mode {
    match dom[DOCUMENT].attr("#doctype") {
        None => Mode::Quirks,
        Some(doctype) if doctype.eq_ignore_ascii_case("html") => Mode::NoQuirks,
        Some(doctype) => Doctype::read(doctype, true).mode(),
    }
}

/// The character references of a text as the HTML Standard reads them (§13.2.5.72-80).
pub fn decode(text: &str) -> String {
    decode_with(text, false)
}

/// As `decode`, `attribute`: in an attribute's value, where a legacy name that a letter, a digit or `=` follows stays as
/// it is (`?a=1&copy=2`).
pub fn decode_with(text: &str, attribute: bool) -> String {
    lilyframe_html::decode(text, attribute)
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

    /// An XML page's tags, as they were read a character at a time: white space of any script, quotes, slashes.
    #[test]
    fn a_tag_is_read_whatever_its_white_space_and_characters() {
        let read = |tag: &str| {
            let (element, name) = parse_tag(tag);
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
    fn the_top_of_a_page_ends_after_so_many_nodes() {
        let top_of = |nodes, open: &dyn Fn() -> Dom| super::top_of(TopEnd { nodes, after: 0, most_nodes: nodes, most_text: usize::MAX }, open);
        let page = format!("<!DOCTYPE html><body><ul>{}</ul><p>after", "<li><b>x</b></li>".repeat(100));
        let count = |dom: &Dom| dom.nodes.len();
        let (whole, cut) = top_of(1000, &|| parse(&page, false));
        assert!(!cut, "a page of fewer is whole");
        assert_eq!(count(&whole), count(&parse(&page, false)));
        let (top, cut) = top_of(50, &|| parse(&page, false));
        assert!(cut);
        assert!((50..60).contains(&count(&top)), "{}", count(&top));
        assert_eq!(count(&parse(&page, false)), count(&whole), "read whole again after it");
    }

    #[test]
    fn the_top_of_a_page_goes_on_to_its_paragraphs() {
        let end = TopEnd { nodes: 100, after: 50, most_nodes: 2000, most_text: 100_000 };
        let read = |end, body: &str| {
            let (dom, cut) = top_of(end, || parse(&format!("<!DOCTYPE html><body>{body}"), false));
            assert!(cut);
            let text: usize = dom.nodes.iter().filter(|e| e.tag == "#text").map(|e| e.text.as_deref().unwrap_or_default().len()).sum();
            (dom.nodes.len(), text)
        };
        // (Three nodes each: 600 before the first paragraph that has a text.)
        let menu = "<li><a href=x>an entry of the menu</a></li>".repeat(200);
        let page = format!("<p> </p><ul>{menu}</ul>{}", "<p><i>Ten</i> <b>words</b> of text.</p>".repeat(2000));
        assert!((650..665).contains(&read(end, &page).0), "{:?}", read(end, &page));
        // Paragraphs there before its least nodes, too far, or nowhere.
        assert!((100..110).contains(&read(end, &"<p>x</p>".repeat(5000)).0));
        assert!((2000..2010).contains(&read(end, &format!("{}<p>x", "<b>x</b>".repeat(5000))).0));
        assert!((2000..2010).contains(&read(end, &"<b>x</b>".repeat(5000)).0));
        // One box of text is not read whole.
        for open in ["<div>", "<p>"] {
            let (_, text) = read(TopEnd { most_text: 3001, ..end }, &format!("{open}{}", "é ".repeat(100_000)));
            assert!((2990..=3001).contains(&text), "{open} {text}");
        }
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
