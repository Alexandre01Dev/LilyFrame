//! The bridge's tree of a parse (`lilyframe_html`, the one HTML parser of the page compiler and of its scripts): whole
//! documents, fragments (`innerHTML`…) and the streams that write into a live tree (`document.write`, the streaming HTML
//! methods), in the nodes of `Dom`.

use super::*;
use lilyframe_html::{Context, Doctype, Mode, Namespace, Sink, Stream, Streamed, Tag, foreign};
use std::collections::HashSet;

pub const NO_QUIRKS: u8 = Mode::NoQuirks as u8;
pub const QUIRKS: u8 = Mode::Quirks as u8;
pub const LIMITED_QUIRKS: u8 = Mode::LimitedQuirks as u8;

/// The parser's sink: the nodes it makes, in `doc`.
struct Builder<'a> {
    dom: &'a mut Dom,
    doc: Id,
    /// The namespace URI's atom of a context in none of HTML's, SVG's and MathML's: what the parser takes for MathML
    /// there is of the context's namespace (Chromium 152, `createElementNS("urn:x", "y").innerHTML = "<g/>"`).
    other: Option<u32>,
    steps: u32,
    /// Streaming into a live tree: where the nodes go, and what was done for the script side to account for (its mutation
    /// records, steps and ranges).
    stream: Option<&'a mut StreamSink>,
}

/// A streaming parse's link to the live tree. The stack's root element stands for the context: what goes into it goes
/// into `parent` before `reference` (NONE: at the end). Every change to the live tree is logged, as
/// [1, node, parent, previous, next, moved] for an insertion (moved: it was elsewhere or has children),
/// [2, node, parent, previous, next] for a removal and [3, text node, its UTF-16 length before] for text added to a
/// Text node that was there before this chunk; [4, element] for a text element (a style, a title…) the parser has
/// finished; [5, host, shadow root, template] for a declarative shadow root.
struct StreamSink {
    doc: Id,
    other: Option<u32>,
    parent: Id,
    reference: Id,
    root: Id,
    log: Vec<u32>,
    fresh: HashSet<Id>,
    touched: HashSet<Id>,
    /// A script element whose end tag was just parsed (run scripts): the parse stops for it to run.
    script: Id,
    /// The reference node is no longer a child of the parent: nothing more goes in.
    broken: bool,
    run_scripts: bool,
    /// Declarative shadow roots attach (the sanitizer, if any, keeps shadowrootmode).
    shadow_roots: bool,
    /// Elements the sanitizer replaces with their children: no shadow root for them.
    no_shadow_hosts: Vec<String>,
}

/// A parse that goes on across calls.
pub struct StreamParser {
    stream: Stream<Id, Option<Box<[Attr]>>>,
    sink: StreamSink,
    /// Stopped at the scripts' budget: it parses no more, each write answers so (status 4).
    stopped: bool,
}

/// The elements a streaming parse gives no declarative shadow root (space-separated local names).
pub fn stream_no_shadow_hosts(p: &mut StreamParser, names: &str) {
    p.sink.no_shadow_hosts = names.split_ascii_whitespace().map(str::to_string).collect();
}

/// Parses with the context `context` stands for in the parser: the namespace (another's is given as MathML's, its URI's
/// atom beside), and the nearest form.
fn in_context<T>(dom: &mut Dom, context: Id, parse: impl FnOnce(&mut Dom, &Context<Id>, Option<u32>) -> T) -> T {
    let (namespace, other) = match dom.node(context).ns {
        NS_HTML => (Namespace::Html, None),
        NS_SVG => (Namespace::Svg, None),
        NS_MATHML => (Namespace::MathMl, None),
        _ => (Namespace::MathMl, Some(dom.ns_uris.get(&context).copied().unwrap_or(0))),
    };
    let html_encoding =
        dom.get_attr(context, "encoding").is_some_and(|e| e.eq_ignore_ascii_case("text/html") || e.eq_ignore_ascii_case("application/xhtml+xml"));
    let mut form = context;
    while form != NONE && !dom.is_html(form, "form") {
        form = dom.node(form).parent;
    }
    let name = dom.local_name(context).to_string();
    parse(dom, &Context { node: context, namespace, name: &name, html_encoding, form: (form != NONE).then_some(form) }, other)
}

fn mode_of(dom: &Dom, document: Id) -> Mode {
    match dom.quirks.get(&document) {
        Some(&QUIRKS) => Mode::Quirks,
        Some(&LIMITED_QUIRKS) => Mode::LimitedQuirks,
        _ => Mode::NoQuirks,
    }
}

/// Parses a whole document into `doc` (an empty document of `dom`); its quirks mode back. `scripting`: off for a document
/// with no browsing context (DOMParser's, a template's), where noscript is parsed as ordinary markup.
pub fn parse_document(dom: &mut Dom, doc: Id, html: &str, scripting: bool) -> u8 {
    let (sink, parsed) = lilyframe_html::parse_document(Builder { dom, doc, other: None, steps: 0, stream: None }, html, scripting);
    sink.dom.quirks.insert(doc, parsed.mode as u8);
    parsed.mode as u8
}

/// The fragment parsing algorithm: `html` parsed in the context of `context` (an element); the nodes it made, in a
/// fragment owned by `owner`.
pub fn parse_fragment(dom: &mut Dom, context: Id, owner: Id, html: &str, scripting: bool) -> Id {
    let scratch = dom.create_document();
    let mode = mode_of(dom, owner);
    let root = dom.create_element(scratch, NS_HTML, "", "html");
    dom.insert(scratch, root, NONE);
    in_context(dom, context, |dom, context, other| {
        lilyframe_html::parse_fragment(Builder { dom, doc: scratch, other, steps: 0, stream: None }, root, context, html, mode, scripting);
    });
    let fragment = dom.create_fragment(owner);
    while dom.node(root).first != NONE {
        dom.insert(fragment, dom.node(root).first, NONE);
    }
    dom.adopt(fragment, owner);
    // The scratch document and its root, empty now: freed with the next `reclaim`. The fragment too, once emptied
    // into the page: script moves its children one by one (01-core.js, insertNode) and never hands it to `insert`.
    // While script holds it (a wrapper) or anything in it, it stays.
    dom.note_detached(scratch);
    dom.note_detached(fragment);
    fragment
}

/// A streaming parse into `parent` (a child of which `reference` is, or NONE), in the context of `context` (an element),
/// as the fragment parsing algorithm sets one up.
pub fn stream_open(dom: &mut Dom, context: Id, parent: Id, reference: Id, scripting: bool, run_scripts: bool, shadow_roots: bool) -> StreamParser {
    let doc = if dom.kind(parent) == DOCUMENT { parent } else { dom.node(parent).owner };
    let mode = mode_of(dom, doc);
    let root = dom.create_element(doc, NS_HTML, "", "html");
    let (stream, other) = in_context(dom, context, |_, context, other| (Stream::open(root, context, mode, scripting), other));
    let sink = StreamSink {
        doc, other, parent, reference, root, log: Vec::new(), fresh: Default::default(), touched: Default::default(), script: NONE, broken: false,
        run_scripts, shadow_roots, no_shadow_hosts: Vec::new(),
    };
    StreamParser { stream, sink, stopped: false }
}

/// Parses `chunk` (and, when `last`, to the end): the log, then the status (0 more input wanted, 1 stopped after a
/// script, 2 the reference node left, 3 done, 4 stopped at the scripts' budget) and the script. A parse the budget
/// stopped is not taken up again: each write after answers 4. It answered 0, more input wanted, and with `last` the rest
/// of the input was dropped as if parsed (the audit's counter-check of 2026-11-26, a weak point).
pub fn stream_write(dom: &mut Dom, p: &mut StreamParser, chunk: &str, last: bool) -> Vec<u32> {
    if p.stopped {
        return vec![4, NONE];
    }
    let s = &mut p.sink;
    s.log.clear();
    s.fresh.clear();
    s.touched.clear();
    s.script = NONE;
    if !s.broken && !p.stream.is_done() {
        let (_, streamed) = p.stream.write(Builder { dom, doc: s.doc, other: s.other, steps: 0, stream: Some(s) }, chunk, last);
        p.stopped = streamed == Streamed::Stopped;
    }
    let s = &mut p.sink;
    let mut out = std::mem::take(&mut s.log);
    let status = if s.broken {
        2
    } else if p.stopped {
        4
    } else if s.script != NONE {
        1
    } else if p.stream.is_done() {
        3
    } else {
        0
    };
    out.push(status);
    out.push(s.script);
    out
}

impl Builder<'_> {
    /// The place in the tree of the page: what goes into the stream's root goes into its parent, before its reference.
    fn redirect(&self, parent: Id, before: Option<Id>) -> (Id, Id) {
        match &self.stream {
            Some(s) if parent == s.root => (s.parent, before.unwrap_or(s.reference)),
            _ => (parent, before.unwrap_or(NONE)),
        }
    }

    /// Streaming, at the insertion point, with the reference node gone from the parent: nothing more goes in.
    fn blocked(&mut self, parent: Id) -> bool {
        let Some(s) = self.stream.as_mut() else { return false };
        if !s.broken && parent == s.parent && s.reference != NONE && self.dom.node(s.reference).parent != s.parent {
            s.broken = true;
        }
        s.broken
    }

    /// Inserts `node` into `parent` before `before`, logged when streaming.
    fn put(&mut self, parent: Id, node: Id, before: Id) {
        if self.blocked(parent) {
            return;
        }
        let Some(s) = self.stream.as_mut() else { return self.dom.insert(parent, node, before) };
        let old = *self.dom.node(node);
        if old.parent != NONE {
            s.log.extend_from_slice(&[2, node, old.parent, old.prev, old.next]);
        }
        let prev = if before == NONE { self.dom.node(parent).last } else { self.dom.node(before).prev };
        let moved = (old.parent != NONE || old.first != NONE) as u32;
        self.dom.insert(parent, node, before);
        s.log.extend_from_slice(&[1, node, parent, prev, before, moved]);
        if old.parent == NONE {
            s.fresh.insert(node);
        }
    }

    fn attribute(&mut self, namespace: Namespace, name: &str, value: &str) -> Attr {
        let (ns, prefix, local) = foreign::attribute(namespace, name);
        let ns = match ns {
            foreign::AttributeNamespace::None => NS_NONE,
            foreign::AttributeNamespace::XLink => NS_XLINK,
            foreign::AttributeNamespace::Xml => NS_XML,
            foreign::AttributeNamespace::Xmlns => NS_XMLNS,
        };
        Attr { ns, uri: 0, prefix: self.dom.atoms.intern(prefix), local: self.dom.atoms.intern(local), value: value.into() }
    }
}

impl Sink for Builder<'_> {
    type Node = Id;
    /// A formatting element's attributes when its tag was read: in a live tree, a script may change them. None where none
    /// can: the element's own.
    type Saved = Option<Box<[Attr]>>;

    fn document(&self) -> Id {
        self.doc
    }

    fn doctype(&mut self, d: &Doctype) {
        let doctype = self.dom.create_doctype(
            self.doc,
            d.name.as_deref().unwrap_or(""),
            d.public.as_deref().unwrap_or(""),
            d.system.as_deref().unwrap_or(""),
        );
        self.dom.insert(self.doc, doctype, NONE);
    }

    fn create_element(&mut self, namespace: Namespace, tag: &Tag) -> Id {
        let ns = match namespace {
            Namespace::Html => NS_HTML,
            Namespace::Svg => NS_SVG,
            Namespace::MathMl if self.other.is_some() => NS_OTHER,
            Namespace::MathMl => NS_MATHML,
        };
        let name = if ns == NS_SVG { foreign::svg_tag_name(tag.name()) } else { tag.name() };
        let id = self.dom.create_element(self.doc, ns, "", name);
        if let Some(uri) = self.other.filter(|_| ns == NS_OTHER) {
            self.dom.ns_uris.insert(id, uri);
        }
        if tag.attributes().len() > 0 {
            // (No two have the same name: the tokenizer drops the second.)
            let attrs: Vec<Attr> = tag.attributes().map(|(name, value)| self.attribute(namespace, name, value)).collect();
            *self.dom.attrs_mut(id) = attrs;
            self.dom.note_field(id);
        }
        id
    }

    fn create_comment(&mut self, text: &str) -> Option<Id> {
        Some(self.dom.create_text_like(self.doc, COMMENT, text))
    }

    fn create_instruction(&mut self, target: &str, data: &str) -> Option<Id> {
        Some(self.dom.create_processing_instruction(self.doc, target, data))
    }

    fn save(&mut self, tag: &Tag) -> Self::Saved {
        self.stream.is_some().then(|| tag.attributes().map(|(name, value)| self.attribute(Namespace::Html, name, value)).collect())
    }

    fn create_again(&mut self, node: Id, saved: &Self::Saved) -> Id {
        let name = self.dom.local_name(node).to_string();
        let attrs = saved.as_deref().unwrap_or_else(|| self.dom.attrs(node)).to_vec();
        let again = self.dom.create_element(self.doc, NS_HTML, "", &name);
        *self.dom.attrs_mut(again) = attrs;
        self.dom.note_field(again);
        again
    }

    fn insert(&mut self, node: Id, parent: Id, before: Option<Id>) {
        let (parent, before) = self.redirect(parent, before);
        self.put(parent, node, before);
    }

    fn insert_text(&mut self, text: &str, parent: Id, before: Option<Id>) {
        let (parent, before) = self.redirect(parent, before);
        if self.dom.kind(parent) == DOCUMENT || self.blocked(parent) {
            return;
        }
        let prev = if before == NONE { self.dom.node(parent).last } else { self.dom.node(before).prev };
        if prev != NONE && self.dom.kind(prev) == TEXT {
            if let Some(s) = self.stream.as_mut()
                && !s.fresh.contains(&prev)
                && s.touched.insert(prev)
            {
                let old = self.dom.data(prev).encode_utf16().count() as u32;
                s.log.extend_from_slice(&[3, prev, old]);
            }
            self.dom.push_data(prev, text);
        } else {
            let node = self.dom.create_text_like(self.doc, TEXT, text);
            self.put(parent, node, before);
        }
    }

    fn parent(&self, node: Id) -> Option<Id> {
        match (self.dom.node(node).parent, &self.stream) {
            (NONE, _) => None,
            // (The root, so that what goes there goes before the reference.)
            (parent, Some(s)) if parent == s.parent => Some(s.root),
            (parent, _) => Some(parent),
        }
    }

    fn remove(&mut self, node: Id) {
        let old = *self.dom.node(node);
        if let Some(s) = self.stream.as_mut().filter(|_| old.parent != NONE) {
            s.log.extend_from_slice(&[2, node, old.parent, old.prev, old.next]);
        }
        self.dom.remove(node);
    }

    fn move_children(&mut self, from: Id, to: Id) {
        let children: Vec<Id> = self.dom.children(from).collect();
        for child in children {
            self.put(to, child, NONE);
        }
    }

    fn add_missing_attributes(&mut self, node: Id, tag: &Tag) {
        let had: HashSet<u32> = self.dom.attrs(node).iter().filter(|a| a.ns == NS_NONE).map(|a| a.local).collect();
        let missing: Vec<Attr> = tag.attributes().map(|(name, value)| self.attribute(Namespace::Html, name, value)).filter(|a| !had.contains(&a.local)).collect();
        for attr in missing {
            // (Its id is in the document's index; the others are only added, no list walked for each.)
            if attr.local == self.dom.id_atom {
                self.dom.push_attr(node, attr);
            } else {
                push_one(self.dom.attrs_mut(node), attr);
            }
        }
    }

    fn template_contents(&mut self, template: Id) -> Id {
        *self.dom.templates.get(&template).unwrap_or(&template)
    }

    /// Streaming: a template start tag with a valid shadowrootmode, in an element that can host a shadow root and has
    /// none, makes it one (HTML's declarative shadow roots): the template is only on the stack, its contents are the
    /// shadow root, logged for the script side to give it its mode and flags.
    fn declarative_shadow(&mut self, host: Id, tag: &Tag) -> Option<Id> {
        let s = self.stream.as_ref().filter(|s| s.shadow_roots)?;
        let mode = tag.attribute("shadowrootmode")?;
        if !mode.eq_ignore_ascii_case("open") && !mode.eq_ignore_ascii_case("closed") || self.dom.shadows.contains_key(&host) {
            return None;
        }
        let name = self.dom.local_name(host);
        let custom = name.contains('-') && name.starts_with(|c: char| c.is_ascii_lowercase());
        if s.no_shadow_hosts.iter().any(|n| n == name)
            || !custom
                && !matches!(
                    name,
                    "article" | "aside" | "blockquote" | "body" | "div" | "footer" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "main"
                        | "nav" | "p" | "section" | "span"
                )
        {
            return None;
        }
        let template = self.create_element(Namespace::Html, tag);
        let root = self.dom.create_fragment(self.dom.node(host).owner);
        self.dom.shadows.insert(host, root);
        self.dom.outer.insert(root, host);
        self.dom.templates.insert(template, root);
        if let Some(s) = self.stream.as_mut() {
            s.log.extend_from_slice(&[5, host, root, template]);
        }
        Some(template)
    }

    fn text_ended(&mut self, node: Id) {
        if let Some(s) = self.stream.as_mut() {
            s.log.extend_from_slice(&[4, node]);
        }
    }

    fn script_ended(&mut self, script: Id) {
        if let Some(s) = self.stream.as_mut().filter(|s| s.run_scripts) {
            s.script = script;
        }
    }

    fn stopped(&mut self) -> bool {
        out_of_budget(&mut self.steps)
    }

    fn waits(&mut self) -> bool {
        self.stream.as_ref().is_some_and(|s| s.script != NONE || s.broken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A document with one long text (a page's inline script of 600 KB, a Cloudflare challenge frame's) parsed in
    /// linear time: each character was added by copying the text node's whole data anew, so 400 KB took about ten
    /// seconds and 640 KB thirty, the window's thread held all along.
    #[test]
    fn a_long_text_is_parsed_in_linear_time() {
        let body = "x".repeat(400_000);
        let html = format!("<!doctype html><html><head><script>var s = '{body}';</script></head><body><p>{body}</p></body></html>");
        let mut dom = Dom::new();
        let doc = dom.create_document();
        let started = std::time::Instant::now();
        parse_document(&mut dom, doc, &html, true);
        let took = started.elapsed();
        let texts: Vec<usize> = dom.descendants(doc).filter(|&d| dom.kind(d) == TEXT).map(|d| dom.data(d).len()).collect();
        assert!(texts.contains(&(body.len() + 11)), "the script's text whole: {texts:?}");
        assert!(texts.contains(&body.len()), "the paragraph's text whole: {texts:?}");
        assert!(took.as_secs_f64() < 2.0, "800 KB of text parsed in {took:?}");
    }

    /// An element of another namespace than the parser's three: what is no HTML of its markup is of its namespace, its
    /// names as the source has them in lower case (Chromium 152.0.7977.30).
    #[test]
    fn markup_in_an_element_of_another_namespace_is_of_that_namespace() {
        let mut dom = Dom::new();
        let doc = dom.create_document();
        let context = dom.create_element(doc, NS_OTHER, "", "y");
        dom.set_ns_uri(context, "urn:x");
        let fragment = parse_fragment(&mut dom, context, doc, "a<b>x</b><foreignObject/>y", true);
        let nodes: Vec<(u8, String, Option<&str>)> = dom
            .children(fragment)
            .map(|n| (dom.node(n).ns, if dom.kind(n) == TEXT { dom.data(n).to_string() } else { dom.local_name(n).to_string() }, dom.ns_uris.get(&n).map(|&u| dom.atoms.get(u))))
            .collect();
        let text = |t: &str| (0, t.to_string(), None);
        assert_eq!(nodes, [text("a"), (NS_HTML, "b".into(), None), (NS_OTHER, "foreignobject".into(), Some("urn:x")), text("y")]);
    }
}
