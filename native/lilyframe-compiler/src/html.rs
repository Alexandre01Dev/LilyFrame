//! The HTML reader, ported from the C# `Html/HtmlDocument.cs` (`HtmlReader`, `HtmlElement`): elements, attributes,
//! text with character references, comments, raw text for `script` and `style`, the table parts and the implied
//! `html`, `head` and `body` the HTML parser makes. The tree is an arena: an element is its index, the document 0.

use crate::casing::InvariantCase;
use crate::entities::ENTITIES;

pub type ElementId = usize;

/// The document's element (its index in the arena).
pub const DOCUMENT: ElementId = 0;

/// An element, or a text node (tag `#text`), of a page.
#[derive(Clone, Debug, Default)]
pub struct Element {
    /// The tag in lower case; `#text` for text, `#document` for the document. A foreign element's (see `namespace`) is
    /// `{namespace}local`: none of HTML's tags, so nothing of HTML's meaning applies to it.
    pub tag: String,
    /// A foreign element's local name (what type selectors match); None for the others, whose tag it is.
    pub local: Option<String>,
    /// The namespace of an element of an XML page outside XHTML, SVG and MathML (an XHTML page's `<x xmlns="urn:x">`),
    /// None for those: such a foreign element takes none of the browser's stylesheet, as Edge styles only HTML elements
    /// with it (the C# `HtmlElement.Namespace`).
    pub namespace: Option<String>,
    /// Attributes in their first order (names lower case; looked up ignoring ASCII case, as the C# dictionary does).
    pub attributes: Vec<(String, String)>,
    /// Elements and text nodes, in document order.
    pub children: Vec<ElementId>,
    pub parent: Option<ElementId>,
    /// A text node's text, or the raw text of a `style` or `script` element.
    pub text: Option<String>,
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
        self.attr("class").is_some_and(|classes| class_words(classes).any(|c| c == name))
    }
}

/// The words of a `class` attribute (split on space, tab, line feed, carriage return and form feed).
pub fn class_words(classes: &str) -> impl Iterator<Item = &str> {
    classes.split([' ', '\t', '\n', '\r', '\u{c}']).filter(|w| !w.is_empty())
}

/// A page's elements: the document at 0, then every element and text node.
#[derive(Clone, Debug)]
pub struct Dom {
    pub nodes: Vec<Element>,
}

impl Default for Dom {
    fn default() -> Self {
        Dom { nodes: vec![Element::new("#document")] }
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
        self.descendants_and_self(root).into_iter().find(|&e| self.nodes[e].id() == Some(id))
    }

    pub fn find(&self, root: ElementId, tag: &str) -> Option<ElementId> {
        self.descendants_and_self(root).into_iter().find(|&e| self.nodes[e].tag == tag)
    }

    fn text_node(&mut self, text: String) -> ElementId {
        self.create(Element { tag: "#text".into(), text: Some(text), ..Default::default() })
    }
}

pub(crate) const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"];
const HEAD_ELEMENTS: &[&str] = &["title", "meta", "link", "style", "script", "base", "noscript", "template"];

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
    macro_rules! flush_text {
        () => {
            if !text.is_empty() {
                let s = String::from_utf8(std::mem::take(&mut text)).unwrap_or_default();
                let t = dom.text_node(decode(&s));
                let top = *open.last().unwrap();
                dom.add(top, t);
            }
        };
    }
    while i < n {
        if b[i] != b'<' || i + 1 >= n || !(b[i + 1].is_ascii_alphabetic() || matches!(b[i + 1], b'/' | b'!' | b'?')) {
            text.push(b[i]);
            i += 1;
            continue;
        }
        flush_text!();
        if b[i..].starts_with(b"<!--") {
            i = match find(b, b"-->", i + 4) {
                Some(end) => end + 3,
                None => n,
            };
            continue;
        }
        let Some(close) = tag_end(b, i) else { break };
        let mut tag = &html[i + 1..close];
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
            // What follows </body> or </html> still belongs to the body (HTML's "after body" insertion modes).
            if name == "body" || name == "html" {
                continue;
            }
            if open.iter().any(|&e| dom[e].tag == name) {
                while open.len() > 1 && dom[*open.last().unwrap()].tag != name {
                    open.pop();
                }
                if open.len() > 1 {
                    open.pop();
                }
            }
            continue;
        }
        let self_closing = tag.ends_with('/');
        if self_closing {
            tag = &tag[..tag.len() - 1];
        }
        let (element, name) = parse_tag(tag, false);
        // A second <html> or <body> start tag adds its attributes to the one already there (those it does not have), a
        // second <head> is ignored: no element of its own (HTML's "in body" rules).
        if matches!(name.as_str(), "html" | "body" | "head") {
            let already = if name == "html" {
                dom.elements(DOCUMENT).find(|&e| dom[e].tag == "html")
            } else if let Some(&in_stack) = open.iter().rev().find(|&&e| dom[e].tag == name) {
                Some(in_stack)
            } else if name == "head" {
                dom.elements(DOCUMENT).find(|&e| dom[e].tag == "html").and_then(|h| dom.elements(h).find(|&e| dom[e].tag == "head"))
            } else {
                None
            };
            if let Some(already) = already {
                if name != "head" {
                    for (key, value) in element.attributes.iter() {
                        dom[already].try_add_attr(key, value.clone());
                    }
                }
                continue;
            }
        }
        if name == "script" || name == "style" || (scripting && name == "noscript") {
            // Raw text up to the closing tag: not markup.
            let pattern = format!("</{name}");
            let end = find_ignore_case(b, pattern.as_bytes(), i);
            let raw = match end {
                Some(end) => html[i..end].to_string(),
                None => html[i..].to_string(),
            };
            i = match end {
                Some(end) => match b[end..].iter().position(|&c| c == b'>') {
                    Some(gt) => end + gt + 1,
                    None => n,
                },
                None => n,
            };
            let mut with_text = Element::new(&name);
            with_text.text = Some(raw);
            with_text.attributes = element.attributes;
            let id = dom.create(with_text);
            let top = *open.last().unwrap();
            dom.add(top, id);
            continue;
        }
        // A paragraph ends where a block starts, as HTML's parser closes it.
        if dom[*open.last().unwrap()].tag == "p"
            && matches!(
                name.as_str(),
                "div" | "p" | "section" | "ul" | "ol" | "table" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header"
                    | "footer" | "article" | "aside" | "nav" | "main" | "blockquote" | "pre" | "form" | "hr" | "figure"
                    | "dl"
            )
        {
            open.pop();
        }
        // A table's implied parts, as HTML's parser adds them.
        if matches!(name.as_str(), "td" | "th" | "tr" | "tbody" | "thead" | "tfoot" | "caption" | "colgroup" | "col") {
            table_parts(&mut dom, &mut open, &name);
        }
        let id = dom.create(element);
        let top = *open.last().unwrap();
        dom.add(top, id);
        if !self_closing && !VOID.contains(&name.as_str()) {
            open.push(id);
        }
    }
    flush_text!();
    imply_html_head_and_body(&mut dom);
    dom
}

/// A table's parts as HTML's parser places them (see the C# `TableParts`).
fn table_parts(dom: &mut Dom, open: &mut Vec<ElementId>, name: &str) {
    if !open.iter().any(|&e| dom[e].tag == "table") {
        return;
    }
    let closes: &[&str] = match name {
        "td" | "th" => &["td", "th"],
        "tr" => &["td", "th", "tr"],
        "col" => &["td", "th", "tr", "tbody", "thead", "tfoot", "caption"],
        _ => &["td", "th", "tr", "tbody", "thead", "tfoot", "caption", "colgroup"],
    };
    loop {
        let mut closing = None;
        for &e in open.iter().rev() {
            if dom[e].tag == "table" {
                break;
            }
            if closes.contains(&dom[e].tag.as_str()) {
                closing = Some(e);
                break;
            }
        }
        let Some(closing) = closing else { break };
        while *open.last().unwrap() != closing {
            open.pop();
        }
        open.pop();
    }
    let imply = |dom: &mut Dom, open: &mut Vec<ElementId>, tag: &str| {
        let implied = dom.create(Element::new(tag));
        let top = *open.last().unwrap();
        dom.add(top, implied);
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

fn is_blank_text(dom: &Dom, e: ElementId) -> bool {
    dom[e].is_text() && dom[e].text.as_deref().is_none_or(|t| t.chars().all(char::is_whitespace))
}

/// HTML's implied elements: a page without `html`, `head` or `body` tags gets them where the HTML parser puts them.
fn imply_html_head_and_body(dom: &mut Dom) {
    let found = dom.elements(DOCUMENT).find(|&e| dom[e].tag == "html");
    let html = match found {
        Some(h) => h,
        None => {
            let html = dom.create(Element::new("html"));
            let top = std::mem::take(&mut dom[DOCUMENT].children);
            for child in top {
                dom.add(html, child);
            }
            dom.add(DOCUMENT, html);
            html
        }
    };
    let head = dom.elements(html).find(|&e| dom[e].tag == "head");
    // Text that is not white space, or an element that is not metadata, ends the head (HTML's "in head" anything else):
    // it and what follows it in the head go to the start of the body, an explicit <body> tag only adding its attributes.
    if let Some(head) = head {
        let children = dom[head].children.clone();
        let stray = children.iter().position(|&c| {
            if dom[c].is_text() {
                !dom[c].text.as_deref().unwrap_or("").chars().all(is_white)
            } else {
                !HEAD_ELEMENTS.contains(&dom[c].tag.as_str())
            }
        });
        if let Some(stray) = stray {
            let moved: Vec<ElementId> = children[stray..].to_vec();
            // The white space before the text stays in the head.
            if dom[moved[0]].is_text() {
                if let Some(first) = dom[moved[0]].text.clone() {
                    let trimmed = first.trim_start_matches(is_white);
                    if trimmed.len() < first.len() {
                        dom[moved[0]].text = Some(trimmed.to_string());
                    }
                }
            }
            let body = dom.elements(html).find(|&e| dom[e].tag == "body");
            match body {
                Some(existing) => {
                    let before = dom[existing].children.first().copied();
                    for child in moved {
                        dom.insert_before(existing, child, before);
                    }
                }
                None => {
                    // Right after the head, where the implied body below takes them.
                    let at = dom[html].children.iter().position(|&c| c == head).unwrap();
                    let next = dom[html].children.get(at + 1).copied();
                    for child in moved {
                        dom.insert_before(html, child, next);
                    }
                }
            }
        }
    }
    if dom.elements(html).any(|e| dom[e].tag == "body") {
        // A body of its own: the metadata before it still goes into a head, which the parser always makes.
        if head.is_some() {
            return;
        }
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
    let t: Vec<(usize, char)> = tag.char_indices().collect();
    let at = |k: usize| if k < t.len() { t[k].0 } else { tag.len() };
    let mut i = 0;
    while i < t.len() && !is_white(t[i].1) {
        i += 1;
    }
    let name = tag[..at(i)].lower_invariant();
    let mut element = Element::new(&name);
    while i < t.len() {
        while i < t.len() && (is_white(t[i].1) || t[i].1 == '/') {
            i += 1;
        }
        let name_start = i;
        while i < t.len() && !is_white(t[i].1) && t[i].1 != '=' {
            i += 1;
        }
        let attribute = tag[at(name_start)..at(i)].lower_invariant();
        if attribute.is_empty() {
            break;
        }
        while i < t.len() && is_white(t[i].1) {
            i += 1;
        }
        let mut value = "";
        if i < t.len() && t[i].1 == '=' {
            i += 1;
            while i < t.len() && is_white(t[i].1) {
                i += 1;
            }
            if i < t.len() && (t[i].1 == '"' || t[i].1 == '\'') {
                let quote = t[i].1;
                i += 1;
                let end = (i..t.len()).find(|&k| t[k].1 == quote).unwrap_or(t.len());
                value = &tag[at(i)..at(end)];
                i = end + 1;
            } else {
                let start = i;
                while i < t.len() && !is_white(t[i].1) {
                    i += 1;
                }
                value = &tag[at(start)..at(i)];
            }
        }
        if xml {
            element.try_add_attr(&attribute, decode(&value.replace(['\t', '\n', '\r'], " ")));
        } else {
            element.try_add_attr(&attribute, decode(value));
        }
    }
    (element, name)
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

/// HTML character references as .NET's `WebUtility.HtmlDecode` reads them (HTML 4's names, decimal and hex numbers,
/// each ended by `;`), with HTML5's zero-width space and word joiner that .NET's table lacks.
pub fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let replaced = text.replace("&ZeroWidthSpace;", "\u{200B}").replace("&NoBreak;", "\u{2060}");
    html_decode(&replaced)
}

fn html_decode(input: &str) -> String {
    let b = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut copied = 0;
    while i < b.len() {
        if b[i] == b'&' {
            let slice = &b[i + 1..];
            if let Some(stop) = slice.iter().position(|&c| c == b';' || c == b'&') {
                if slice[stop] == b';' {
                    let entity = &input[i + 1..i + 1 + stop];
                    let end = i + 1 + stop + 1;
                    if entity.len() > 1 && entity.as_bytes()[0] == b'#' {
                        let e = entity.as_bytes();
                        let parsed = if e[1] == b'x' || e[1] == b'X' {
                            parse_hex(&entity[2..])
                        } else {
                            parse_dotnet_uint(&entity[1..])
                        };
                        let parsed = parsed.filter(|&v| v < 0xD800 || (0xDFFF < v && v <= 0x10FFFF));
                        if let Some(v) = parsed {
                            out.push_str(&input[copied..i]);
                            out.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
                            i = end;
                            copied = i;
                            continue;
                        }
                    } else {
                        out.push_str(&input[copied..i]);
                        match lookup(entity) {
                            Some(c) => out.push(c),
                            None => {
                                out.push('&');
                                out.push_str(entity);
                                out.push(';');
                            }
                        }
                        i = end;
                        copied = i;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    out.push_str(&input[copied..]);
    out
}

fn lookup(name: &str) -> Option<char> {
    if name.len() > 8 {
        return None;
    }
    ENTITIES.binary_search_by(|(k, _)| k.as_bytes().cmp(name.as_bytes())).ok().and_then(|at| char::from_u32(ENTITIES[at].1 as u32))
}

fn parse_hex(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

/// `uint.TryParse(s, NumberStyles.Integer)`: optional white space around, an optional sign, decimal digits.
fn parse_dotnet_uint(s: &str) -> Option<u32> {
    let t = s.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r'));
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'+') => (false, &t[1..]),
        Some(b'-') => (true, &t[1..]),
        _ => (false, t),
    };
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let v: u64 = digits.parse().ok()?;
    if negative {
        return if v == 0 { Some(0) } else { None };
    }
    u32::try_from(v).ok()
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
    fn entities_are_sorted() {
        assert!(ENTITIES.windows(2).all(|w| w[0].0.as_bytes() < w[1].0.as_bytes()));
        assert_eq!(decode("a &amp; b &lt;&#x41;&#66;&nbsp;&bogus; &amp"), "a & b <AB\u{a0}&bogus; &amp");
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
    fn tables_get_their_parts() {
        let dom = parse("<table><tr><td>a<td>b</table>", false);
        let table = dom.find(DOCUMENT, "table").unwrap();
        let tbody = dom.elements(table).next().unwrap();
        assert_eq!(dom[tbody].tag, "tbody");
        let tr = dom.elements(tbody).next().unwrap();
        assert_eq!(dom.elements(tr).count(), 2);
    }
}
