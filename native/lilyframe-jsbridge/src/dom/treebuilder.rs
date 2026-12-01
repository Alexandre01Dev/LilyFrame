//! HTML tree construction (HTML §13.2.6): every insertion mode, the adoption agency algorithm, foster parenting,
//! templates, foreign content (SVG, MathML), quirks from the doctype, and the fragment parsing algorithm. Scripting is
//! taken as enabled (noscript is raw text), as in a browser running the page's scripts.

use super::tokenizer::{Doctype, State, Tag, Token, Tokenizer};
use super::*;

/// The open elements past which the parser puts a node beside the current one (`capped`): Blink's 512.
const MAX_PARSER_DEPTH: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    InHeadNoscript,
    AfterHead,
    InBody,
    Text,
    InTable,
    InTableText,
    InCaption,
    InColumnGroup,
    InTableBody,
    InRow,
    InCell,
    InSelect,
    InSelectInTable,
    InTemplate,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

#[derive(Clone, Debug)]
enum Formatting {
    Marker,
    Element(Id, Tag),
}

pub const NO_QUIRKS: u8 = 0;
pub const QUIRKS: u8 = 1;
pub const LIMITED_QUIRKS: u8 = 2;

struct Builder<'a> {
    dom: &'a mut Dom,
    doc: Id,
    tok: Tokenizer,
    mode: Mode,
    original: Mode,
    templates: Vec<Mode>,
    open: Vec<Id>,
    active: Vec<Formatting>,
    head: Id,
    form: Id,
    frameset_ok: bool,
    foster: bool,
    context: Id,
    table_chars: Vec<char>,
    skip_lf: bool,
    quirks: u8,
    done: bool,
    /// A processing instruction goes through the tree builder as a comment would, and is inserted as one.
    pi_target: Option<String>,
    /// The scripting flag: off for a document with no browsing context (DOMParser's, a template's), where noscript is
    /// parsed as ordinary markup.
    scripting: bool,
    /// Streaming into a live tree (the streaming HTML methods): where the nodes go, and what was done for the script
    /// side to account for (its mutation records, steps and ranges).
    stream: Option<Box<StreamSink>>,
}

/// A streaming parse's link to the live tree. The stack's root element stands for the context: what goes into it goes
/// into `parent` before `reference` (NONE: at the end). Every change to the live tree is logged, as
/// [1, node, parent, previous, next, moved] for an insertion (moved: it was elsewhere or has children),
/// [2, node, parent, previous, next] for a removal and [3, text node, its UTF-16 length before] for text added to a
/// Text node that was there before this chunk.
pub struct StreamSink {
    pub parent: Id,
    pub reference: Id,
    root: Id,
    pub log: Vec<u32>,
    fresh: std::collections::HashSet<Id>,
    touched: std::collections::HashSet<Id>,
    /// A script element whose end tag was just parsed (run scripts): the parse stops for it to run.
    pub script: Id,
    /// The reference node is no longer a child of the parent: nothing more goes in.
    pub broken: bool,
    run_scripts: bool,
    /// Declarative shadow roots attach (the sanitizer, if any, keeps shadowrootmode).
    shadow_roots: bool,
    /// Elements the sanitizer replaces with their children: no shadow root for them.
    pub no_shadow_hosts: Vec<String>,
}

/// A parse that goes on across calls: the tree builder's state between chunks.
pub struct StreamParser {
    saved: Option<Saved>,
    /// Stopped at the scripts' budget: it parses no more, each write answers so (status 4).
    stopped: bool,
}

struct Saved {
    doc: Id,
    tok: Tokenizer,
    mode: Mode,
    original: Mode,
    templates: Vec<Mode>,
    open: Vec<Id>,
    active: Vec<Formatting>,
    head: Id,
    form: Id,
    frameset_ok: bool,
    foster: bool,
    context: Id,
    table_chars: Vec<char>,
    skip_lf: bool,
    quirks: u8,
    done: bool,
    pi_target: Option<String>,
    scripting: bool,
    stream: Option<Box<StreamSink>>,
}

/// The elements a streaming parse gives no declarative shadow root (space-separated local names).
pub fn stream_no_shadow_hosts(p: &mut StreamParser, names: &str) {
    if let Some(s) = p.saved.as_mut().and_then(|s| s.stream.as_mut()) {
        s.no_shadow_hosts = names.split_ascii_whitespace().map(str::to_string).collect();
    }
}

/// A streaming parse into `parent` (a child of which `reference` is, or NONE), in the context of `context` (an element),
/// as the fragment parsing algorithm sets one up.
pub fn stream_open(dom: &mut Dom, context: Id, parent: Id, reference: Id, scripting: bool, run_scripts: bool, shadow_roots: bool) -> StreamParser {
    let doc = if dom.kind(parent) == DOCUMENT { parent } else { dom.node(parent).owner };
    let quirks = dom.quirks.get(&doc).copied().unwrap_or(NO_QUIRKS);
    let mut b = Builder::new(dom, doc, "");
    b.tok = Tokenizer::streaming();
    b.quirks = quirks;
    b.scripting = scripting;
    b.context = context;
    let (cns, cname) = (b.dom.node(context).ns, b.dom.local_name(context).to_string());
    if cns == NS_HTML {
        b.tok.state = match cname.as_str() {
            "title" | "textarea" => State::Rcdata,
            "style" | "xmp" | "iframe" | "noembed" | "noframes" => State::Rawtext,
            "noscript" if scripting => State::Rawtext,
            "script" => State::ScriptData,
            "plaintext" => State::Plaintext,
            _ => State::Data,
        };
        b.tok.set_last_start_tag(&cname);
    }
    let root = b.dom.create_element(doc, NS_HTML, "", "html");
    b.open.push(root);
    if b.dom.is_html(context, "template") {
        b.templates.push(Mode::InTemplate);
    }
    b.reset_mode();
    let mut at = context;
    while at != NONE {
        if b.dom.is_html(at, "form") {
            b.form = at;
            break;
        }
        at = b.dom.node(at).parent;
    }
    b.stream = Some(Box::new(StreamSink {
        parent, reference, root, log: Vec::new(), fresh: Default::default(), touched: Default::default(), script: NONE,
        broken: false, run_scripts, shadow_roots, no_shadow_hosts: Vec::new(),
    }));
    StreamParser { saved: Some(b.save()), stopped: false }
}

/// Parses `chunk` (and, when `last`, to the end): the log, then the status (0 more input wanted, 1 stopped after a
/// script, 2 the reference node left, 3 done, 4 stopped at the scripts' budget) and the script. A parse the budget
/// stopped is not taken up again: each write after answers 4. It answered 0, more input wanted, and with `last` the rest
/// of the input was dropped as if parsed (the audit's counter-check of 2026-11-26, a weak point).
pub fn stream_write(dom: &mut Dom, p: &mut StreamParser, chunk: &str, last: bool) -> Vec<u32> {
    if p.stopped {
        return vec![4, NONE];
    }
    let Some(saved) = p.saved.take() else { return vec![3, NONE] };
    let mut b = Builder::restore(dom, saved);
    {
        let s = b.stream.as_mut().unwrap();
        s.log.clear();
        s.fresh.clear();
        s.touched.clear();
        s.script = NONE;
    }
    if !b.stream.as_ref().unwrap().broken && !b.done {
        b.tok.feed(chunk);
        if last {
            b.tok.finish();
        }
        b.run();
    }
    let s = b.stream.as_mut().unwrap();
    let mut out = std::mem::take(&mut s.log);
    p.stopped = !b.done && super::past_budget();
    let status = if s.broken { 2 } else if p.stopped { 4 } else if s.script != NONE { 1 } else if b.done { 3 } else { 0 };
    out.push(status);
    out.push(s.script);
    p.saved = Some(b.save());
    out
}

const SPECIAL: &[&str] = &[
    "address", "applet", "area", "article", "aside", "base", "basefont", "bgsound", "blockquote", "body", "br", "button",
    "caption", "center", "col", "colgroup", "dd", "details", "dir", "div", "dl", "dt", "embed", "fieldset", "figcaption",
    "figure", "footer", "form", "frame", "frameset", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header", "hgroup", "hr",
    "html", "iframe", "img", "input", "keygen", "li", "link", "listing", "main", "marquee", "menu", "meta", "nav",
    "noembed", "noframes", "noscript", "object", "ol", "p", "param", "plaintext", "pre", "script", "search", "section",
    "select", "source", "style", "summary", "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead",
    "title", "tr", "track", "ul", "wbr", "xmp",
];

const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];

fn ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0c' | '\r' | ' ')
}

/// Parses a whole document into `doc` (an empty document of `dom`); its quirks mode back.
pub fn parse_document(dom: &mut Dom, doc: Id, html: &str, scripting: bool) -> u8 {
    let mut b = Builder::new(dom, doc, html);
    b.scripting = scripting;
    b.run();
    b.quirks
}

/// The fragment parsing algorithm: `html` parsed in the context of `context` (an element); the nodes it made, in a
/// fragment owned by `owner`.
pub fn parse_fragment(dom: &mut Dom, context: Id, owner: Id, html: &str, scripting: bool) -> Id {
    let scratch = dom.create_document();
    let quirks = dom.quirks.get(&owner).copied().unwrap_or(NO_QUIRKS);
    let mut b = Builder::new(dom, scratch, html);
    b.quirks = quirks;
    b.scripting = scripting;
    b.context = context;
    let (cns, cname) = (b.dom.node(context).ns, b.dom.local_name(context).to_string());
    if cns == NS_HTML {
        b.tok.state = match cname.as_str() {
            "title" | "textarea" => State::Rcdata,
            "style" | "xmp" | "iframe" | "noembed" | "noframes" => State::Rawtext,
            "noscript" if scripting => State::Rawtext,
            "script" => State::ScriptData,
            "plaintext" => State::Plaintext,
            _ => State::Data,
        };
        b.tok.set_last_start_tag(&cname);
    }
    let root = b.dom.create_element(scratch, NS_HTML, "", "html");
    b.dom.insert(scratch, root, NONE);
    b.open.push(root);
    if b.dom.is_html(context, "template") {
        b.templates.push(Mode::InTemplate);
    }
    b.reset_mode();
    // The form element pointer: the nearest form ancestor of the context.
    let mut at = context;
    while at != NONE {
        if b.dom.is_html(at, "form") {
            b.form = at;
            break;
        }
        at = b.dom.node(at).parent;
    }
    b.run();
    let fragment = b.dom.create_fragment(owner);
    let kids: Vec<Id> = b.dom.children(root).collect();
    for k in kids {
        b.dom.insert(fragment, k, NONE);
    }
    b.dom.adopt(fragment, owner);
    // The scratch document and its root, empty now: freed with the next `reclaim`. The fragment too, once emptied
    // into the page: script moves its children one by one (01-core.js, insertNode) and never hands it to `insert`.
    // While script holds it (a wrapper) or anything in it, it stays.
    b.dom.note_detached(scratch);
    b.dom.note_detached(fragment);
    fragment
}

impl<'a> Builder<'a> {
    fn save(self) -> Saved {
        Saved {
            doc: self.doc, tok: self.tok, mode: self.mode, original: self.original, templates: self.templates, open: self.open,
            active: self.active, head: self.head, form: self.form, frameset_ok: self.frameset_ok, foster: self.foster,
            context: self.context, table_chars: self.table_chars, skip_lf: self.skip_lf, quirks: self.quirks, done: self.done,
            pi_target: self.pi_target, scripting: self.scripting, stream: self.stream,
        }
    }

    fn restore(dom: &'a mut Dom, s: Saved) -> Builder<'a> {
        Builder {
            dom, doc: s.doc, tok: s.tok, mode: s.mode, original: s.original, templates: s.templates, open: s.open,
            active: s.active, head: s.head, form: s.form, frameset_ok: s.frameset_ok, foster: s.foster, context: s.context,
            table_chars: s.table_chars, skip_lf: s.skip_lf, quirks: s.quirks, done: s.done, pi_target: s.pi_target,
            scripting: s.scripting, stream: s.stream,
        }
    }

    fn new(dom: &'a mut Dom, doc: Id, html: &str) -> Builder<'a> {
        Builder {
            dom,
            doc,
            tok: Tokenizer::new(html),
            mode: Mode::Initial,
            original: Mode::Initial,
            templates: Vec::new(),
            open: Vec::new(),
            active: Vec::new(),
            head: NONE,
            form: NONE,
            frameset_ok: true,
            foster: false,
            context: NONE,
            table_chars: Vec::new(),
            skip_lf: false,
            quirks: NO_QUIRKS,
            done: false,
            pi_target: None,
            scripting: true,
            stream: None,
        }
    }

    fn run(&mut self) {
        let mut steps = 0;
        while !self.done {
            if super::out_of_budget(&mut steps) {
                break;
            }
            self.tok.allow_cdata = self.adjusted_current().is_some_and(|n| self.dom.node(n).ns != NS_HTML);
            let mut token = self.tok.next_token();
            if token == Token::Pause {
                return;
            }
            if self.skip_lf {
                self.skip_lf = false;
                if token == Token::Character('\n') {
                    continue;
                }
            }
            if let Token::ProcessingInstruction(target, data) = token {
                self.pi_target = Some(target);
                token = Token::Comment(data);
            }
            self.dispatch(token);
            self.pi_target = None;
            if let Some(s) = &self.stream {
                if s.script != NONE || s.broken {
                    return;
                }
            }
        }
        if self.stream.is_none() {
            self.dom.quirks.insert(self.doc, self.quirks);
        }
    }

    // ---- The stack and the elements on it. ----

    fn current(&self) -> Id {
        *self.open.last().unwrap_or(&NONE)
    }

    fn adjusted_current(&self) -> Option<Id> {
        if self.context != NONE && self.open.len() == 1 {
            Some(self.context)
        } else {
            self.open.last().copied()
        }
    }

    fn name(&self, id: Id) -> &str {
        self.dom.local_name(id)
    }

    fn ns(&self, id: Id) -> u8 {
        self.dom.node(id).ns
    }

    fn html(&self, id: Id, name: &str) -> bool {
        self.dom.is_html(id, name)
    }

    fn html_any(&self, id: Id, names: &[&str]) -> bool {
        self.ns(id) == NS_HTML && names.contains(&self.name(id))
    }

    fn special(&self, id: Id) -> bool {
        match self.ns(id) {
            NS_HTML => SPECIAL.contains(&self.name(id)),
            NS_MATHML => matches!(self.name(id), "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"),
            NS_SVG => matches!(self.name(id), "foreignObject" | "desc" | "title"),
            _ => false,
        }
    }

    fn scope_boundary(&self, id: Id, kind: u8) -> bool {
        let n = self.name(id);
        match kind {
            // Table scope.
            1 => self.ns(id) == NS_HTML && matches!(n, "html" | "table" | "template"),
            // Select scope: everything but optgroup and option.
            2 => !(self.ns(id) == NS_HTML && matches!(n, "optgroup" | "option")),
            _ => {
                let default = match self.ns(id) {
                    NS_HTML => matches!(n, "applet" | "caption" | "html" | "table" | "td" | "th" | "marquee" | "object" | "template"),
                    NS_MATHML => matches!(n, "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml"),
                    NS_SVG => matches!(n, "foreignObject" | "desc" | "title"),
                    _ => false,
                };
                default
                    || (kind == 3 && self.ns(id) == NS_HTML && matches!(n, "ol" | "ul"))
                    || (kind == 4 && self.html(id, "button"))
            }
        }
    }

    /// Whether an HTML element of one of these names is in the given scope (0 default, 1 table, 2 select, 3 list item,
    /// 4 button).
    fn in_scope_kind(&self, names: &[&str], kind: u8) -> bool {
        for &id in self.open.iter().rev() {
            if self.html_any(id, names) {
                return true;
            }
            if self.scope_boundary(id, kind) {
                return false;
            }
        }
        false
    }

    fn in_scope(&self, name: &str) -> bool {
        self.in_scope_kind(&[name], 0)
    }

    fn element_in_scope(&self, element: Id) -> bool {
        for &id in self.open.iter().rev() {
            if id == element {
                return true;
            }
            if self.scope_boundary(id, 0) {
                return false;
            }
        }
        false
    }

    fn pop_until(&mut self, names: &[&str]) {
        while let Some(id) = self.open.pop() {
            if self.html_any(id, names) {
                break;
            }
        }
    }

    fn pop_until_element(&mut self, element: Id) {
        while let Some(id) = self.open.pop() {
            if id == element {
                break;
            }
        }
    }

    fn generate_implied_end_tags(&mut self, except: &str) {
        while let Some(&id) = self.open.last() {
            if self.html_any(id, &["dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc"]) && self.name(id) != except {
                self.open.pop();
            } else {
                break;
            }
        }
    }

    fn generate_all_implied_end_tags(&mut self) {
        while let Some(&id) = self.open.last() {
            if self.html_any(id, &["caption", "colgroup", "dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc",
                "tbody", "td", "tfoot", "th", "thead", "tr"])
            {
                self.open.pop();
            } else {
                break;
            }
        }
    }

    fn close_p(&mut self) {
        self.generate_implied_end_tags("p");
        self.pop_until(&["p"]);
    }

    fn close_p_in_button_scope(&mut self) {
        if self.in_scope_kind(&["p"], 4) {
            self.close_p();
        }
    }

    // ---- Inserting. ----

    /// Where a node goes now, as (parent, before), foster parenting included.
    fn insertion_place(&self, target: Option<Id>) -> (Id, Id) {
        let target = target.unwrap_or_else(|| self.current());
        let place = if self.foster && self.html_any(target, &["table", "tbody", "tfoot", "thead", "tr"]) {
            let last_template = self.open.iter().rposition(|&id| self.html(id, "template"));
            let last_table = self.open.iter().rposition(|&id| self.html(id, "table"));
            match (last_template, last_table) {
                (Some(t), lt) if lt.is_none_or(|l| t > l) => (self.template_contents(self.open[t]), NONE),
                (_, None) => (self.open[0], NONE),
                (_, Some(l)) => {
                    let table = self.open[l];
                    let parent = self.dom.node(table).parent;
                    if parent != NONE { (parent, table) } else { (self.open[l - 1], NONE) }
                }
            }
        } else {
            (target, NONE)
        };
        let place = if self.html(place.0, "template") { (self.template_contents(place.0), NONE) } else { place };
        self.redirect(place)
    }

    fn redirect(&self, place: (Id, Id)) -> (Id, Id) {
        match &self.stream {
            Some(s) if place.0 == s.root => (s.parent, if place.1 == NONE { s.reference } else { place.1 }),
            _ => place,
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
        let (parent, before) = self.redirect((parent, before));
        if self.blocked(parent) {
            return;
        }
        if let Some(s) = self.stream.as_mut() {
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
            return;
        }
        self.dom.insert(parent, node, before);
    }

    fn template_contents(&self, template: Id) -> Id {
        *self.dom.templates.get(&template).unwrap_or(&template)
    }

    fn create_element(&mut self, tag: &Tag, ns: u8) -> Id {
        let local = if ns == NS_SVG { svg_tag_name(&tag.name) } else { tag.name.clone() };
        let owner = self.doc;
        let id = self.dom.create_element(owner, ns, "", &local);
        for (name, value) in &tag.attrs {
            let (ans, prefix, local) = if ns == NS_HTML {
                (NS_NONE, "", name.clone())
            } else {
                adjust_foreign_attribute(ns, name)
            };
            let local_atom = self.dom.atoms.intern(&local);
            let prefix_atom = self.dom.atoms.intern(prefix);
            self.dom.push_attr(id, Attr { ns: ans, uri: 0, prefix: prefix_atom, local: local_atom, value: value.clone() });
        }
        id
    }

    fn insert_node_at(&mut self, node: Id, place: (Id, Id)) {
        self.put(place.0, node, place.1);
    }

    /// Past Blink's `kMaximumHTMLParserDOMTreeDepth` (512 open elements, html_construction_site.cc, BSD), beside the
    /// current node, under its parent, as the compilers' html::parent_for: innerHTML, DOMParser, a template or
    /// insertAdjacentHTML built 20,000 levels the hosts then capped otherwise (the audit's counter-check of 2026-11-25, M-4).
    fn capped(&self, place: (Id, Id)) -> (Id, Id) {
        if self.open.len() <= MAX_PARSER_DEPTH {
            return place;
        }
        let parent = self.dom.node(place.0).parent;
        if parent == NONE { place } else { (parent, NONE) }
    }

    fn insert_element(&mut self, tag: &Tag, ns: u8) -> Id {
        let place = self.capped(self.insertion_place(None));
        let id = self.create_element(tag, ns);
        self.insert_node_at(id, place);
        self.open.push(id);
        id
    }

    fn insert_html(&mut self, tag: &Tag) -> Id {
        self.insert_element(tag, NS_HTML)
    }

    fn insert_char(&mut self, c: char) {
        let (parent, before) = self.capped(self.insertion_place(None));
        if self.dom.kind(parent) == DOCUMENT {
            return;
        }
        if self.blocked(parent) {
            return;
        }
        let prev = if before == NONE { self.dom.node(parent).last } else { self.dom.node(before).prev };
        if prev != NONE && self.dom.kind(prev) == TEXT {
            if let Some(s) = self.stream.as_mut() {
                if !s.fresh.contains(&prev) && s.touched.insert(prev) {
                    let old = self.dom.data(prev).encode_utf16().count() as u32;
                    s.log.extend_from_slice(&[3, prev, old]);
                }
            }
            self.dom.push_data(prev, c);
        } else {
            let t = self.dom.create_text_like(self.doc, TEXT, &c.to_string());
            self.put(parent, t, before);
        }
    }

    fn insert_comment(&mut self, text: &str, place: Option<(Id, Id)>) {
        let place = place.unwrap_or_else(|| self.insertion_place(None));
        let c = match self.pi_target.take() {
            Some(target) => self.dom.create_processing_instruction(self.doc, &target, text),
            None => self.dom.create_text_like(self.doc, COMMENT, text),
        };
        self.put(place.0, c, place.1);
    }

    fn tag(name: &str) -> Tag {
        Tag { end: false, name: name.to_string(), attrs: Vec::new(), self_closing: false }
    }

    // ---- Active formatting elements. ----

    fn push_formatting(&mut self, id: Id, tag: &Tag) {
        // Noah's Ark: at most three identical entries after the last marker.
        let mut same = Vec::new();
        for (i, e) in self.active.iter().enumerate().rev() {
            match e {
                Formatting::Marker => break,
                Formatting::Element(other, t) => {
                    if t.name == tag.name && self.ns(*other) == self.ns(id) && same_attrs(&t.attrs, &tag.attrs) {
                        same.push(i);
                    }
                }
            }
        }
        if same.len() >= 3 {
            let earliest = *same.last().unwrap();
            self.active.remove(earliest);
        }
        self.active.push(Formatting::Element(id, tag.clone()));
    }

    fn reconstruct_formatting(&mut self) {
        let Some(last) = self.active.last() else { return };
        match last {
            Formatting::Marker => return,
            Formatting::Element(id, _) if self.open.contains(id) => return,
            _ => {}
        }
        let mut i = self.active.len() - 1;
        while i > 0 {
            match &self.active[i - 1] {
                Formatting::Marker => break,
                Formatting::Element(id, _) if self.open.contains(id) => break,
                _ => i -= 1,
            }
        }
        while i < self.active.len() {
            let Formatting::Element(_, tag) = self.active[i].clone() else { break };
            let id = self.insert_html(&tag);
            self.active[i] = Formatting::Element(id, tag);
            i += 1;
        }
    }

    fn clear_formatting_to_marker(&mut self) {
        while let Some(e) = self.active.pop() {
            if matches!(e, Formatting::Marker) {
                break;
            }
        }
    }

    fn formatting_index(&self, id: Id) -> Option<usize> {
        self.active.iter().position(|e| matches!(e, Formatting::Element(i, _) if *i == id))
    }

    /// The adoption agency algorithm; false when the "any other end tag" steps must run instead.
    fn adoption_agency(&mut self, subject: &str) -> bool {
        let current = self.current();
        if self.html(current, subject) && self.formatting_index(current).is_none() {
            self.open.pop();
            return true;
        }
        for _ in 0..8 {
            // The last formatting element of this name after the last marker.
            let mut found = None;
            for (i, e) in self.active.iter().enumerate().rev() {
                match e {
                    Formatting::Marker => break,
                    Formatting::Element(id, t) if t.name == subject => {
                        found = Some((i, *id));
                        break;
                    }
                    _ => {}
                }
            }
            let Some((fi, formatting)) = found else { return false };
            let Some(si) = self.open.iter().position(|&x| x == formatting) else {
                self.active.remove(fi);
                return true;
            };
            if !self.element_in_scope(formatting) {
                return true;
            }
            // The furthest block: the topmost special element below the formatting element.
            let furthest = self.open[si + 1..].iter().position(|&x| self.special(x)).map(|k| si + 1 + k);
            let Some(fb) = furthest else {
                self.open.truncate(si);
                self.active.remove(fi);
                return true;
            };
            let common = self.open[si - 1];
            let mut bookmark = fi;
            let furthest_block = self.open[fb];
            let mut node_index = fb;
            let mut last_node = furthest_block;
            let mut inner = 0;
            loop {
                inner += 1;
                node_index -= 1;
                let node = self.open[node_index];
                if node == formatting {
                    break;
                }
                let mut ai = self.formatting_index(node);
                if inner > 3 {
                    if let Some(a) = ai {
                        self.active.remove(a);
                        if a < bookmark {
                            bookmark -= 1;
                        }
                        ai = None;
                    }
                }
                let Some(a) = ai else {
                    self.open.remove(node_index);
                    continue;
                };
                let Formatting::Element(_, tag) = self.active[a].clone() else { unreachable!() };
                let replacement = self.create_element(&tag, NS_HTML);
                self.active[a] = Formatting::Element(replacement, tag);
                self.open[node_index] = replacement;
                if last_node == furthest_block {
                    bookmark = a + 1;
                }
                self.put(replacement, last_node, NONE);
                last_node = replacement;
            }
            let place = self.insertion_place(Some(common));
            self.put(place.0, last_node, place.1);
            let Formatting::Element(_, ftag) = self.active[fi].clone() else { unreachable!() };
            let new_element = self.create_element(&ftag, NS_HTML);
            let kids: Vec<Id> = self.dom.children(furthest_block).collect();
            for k in kids {
                self.put(new_element, k, NONE);
            }
            self.put(furthest_block, new_element, NONE);
            self.active.remove(fi);
            if bookmark > fi {
                bookmark -= 1;
            }
            self.active.insert(bookmark.min(self.active.len()), Formatting::Element(new_element, ftag));
            self.open.retain(|&x| x != formatting);
            let at = self.open.iter().position(|&x| x == furthest_block).unwrap();
            self.open.insert(at + 1, new_element);
        }
        true
    }

    // ---- The insertion mode. ----

    fn reset_mode(&mut self) {
        for i in (0..self.open.len()).rev() {
            let last = i == 0;
            let node = if last && self.context != NONE { self.context } else { self.open[i] };
            if self.ns(node) != NS_HTML {
                if last {
                    self.mode = Mode::InBody;
                    return;
                }
                continue;
            }
            let mode = match self.name(node) {
                "td" | "th" if !last => Some(Mode::InCell),
                "tr" => Some(Mode::InRow),
                "tbody" | "thead" | "tfoot" => Some(Mode::InTableBody),
                "caption" => Some(Mode::InCaption),
                "colgroup" => Some(Mode::InColumnGroup),
                "table" => Some(Mode::InTable),
                "template" => Some(*self.templates.last().unwrap_or(&Mode::InTemplate)),
                "head" if !last => Some(Mode::InHead),
                "body" => Some(Mode::InBody),
                "frameset" => Some(Mode::InFrameset),
                "html" => Some(if self.head == NONE { Mode::BeforeHead } else { Mode::AfterHead }),
                _ => None,
            };
            if let Some(m) = mode {
                self.mode = m;
                return;
            }
            if last {
                self.mode = Mode::InBody;
                return;
            }
        }
        self.mode = Mode::InBody;
    }

    fn dispatch(&mut self, token: Token) {
        let foreign = match self.adjusted_current() {
            None => false,
            Some(n) => {
                let ns = self.ns(n);
                if ns == NS_HTML || token == Token::Eof {
                    false
                } else {
                    let mathml_text = ns == NS_MATHML && matches!(self.name(n), "mi" | "mo" | "mn" | "ms" | "mtext");
                    let html_point = self.html_integration_point(n);
                    match &token {
                        Token::Tag(t) if !t.end && mathml_text && t.name != "mglyph" && t.name != "malignmark" => false,
                        Token::Character(_) if mathml_text || html_point => false,
                        Token::Tag(t) if !t.end && ns == NS_MATHML && self.name(n) == "annotation-xml" && t.name == "svg" => false,
                        Token::Tag(t) if !t.end && html_point => false,
                        _ => true,
                    }
                }
            }
        };
        if foreign { self.foreign(token) } else { self.process(token) }
    }

    fn html_integration_point(&self, n: Id) -> bool {
        match self.ns(n) {
            NS_SVG => matches!(self.name(n), "foreignObject" | "desc" | "title"),
            NS_MATHML if self.name(n) == "annotation-xml" => self
                .dom
                .get_attr(n, "encoding")
                .is_some_and(|e| e.eq_ignore_ascii_case("text/html") || e.eq_ignore_ascii_case("application/xhtml+xml")),
            _ => false,
        }
    }

    fn process(&mut self, token: Token) {
        match self.mode {
            Mode::Initial => self.initial(token),
            Mode::BeforeHtml => self.before_html(token),
            Mode::BeforeHead => self.before_head(token),
            Mode::InHead => self.in_head(token),
            Mode::InHeadNoscript => self.in_head_noscript(token),
            Mode::AfterHead => self.after_head(token),
            Mode::InBody => self.in_body(token),
            Mode::Text => self.text(token),
            Mode::InTable => self.in_table(token),
            Mode::InTableText => self.in_table_text(token),
            Mode::InCaption => self.in_caption(token),
            Mode::InColumnGroup => self.in_column_group(token),
            Mode::InTableBody => self.in_table_body(token),
            Mode::InRow => self.in_row(token),
            Mode::InCell => self.in_cell(token),
            Mode::InSelect => self.in_select(token),
            Mode::InSelectInTable => self.in_select_in_table(token),
            Mode::InTemplate => self.in_template(token),
            Mode::AfterBody => self.after_body(token),
            Mode::InFrameset => self.in_frameset(token),
            Mode::AfterFrameset => self.after_frameset(token),
            Mode::AfterAfterBody => self.after_after_body(token),
            Mode::AfterAfterFrameset => self.after_after_frameset(token),
        }
    }

    fn reprocess(&mut self, mode: Mode, token: Token) {
        self.mode = mode;
        self.process(token);
    }

    fn initial(&mut self, token: Token) {
        match token {
            Token::Character(c) if ws(c) => {}
            Token::Comment(text) => self.insert_comment(&text, Some((self.doc, NONE))),
            Token::Doctype(d) => {
                let doctype = self.dom.create_doctype(
                    self.doc,
                    d.name.as_deref().unwrap_or(""),
                    d.public.as_deref().unwrap_or(""),
                    d.system.as_deref().unwrap_or(""),
                );
                self.dom.insert(self.doc, doctype, NONE);
                self.quirks = quirks_of(&d);
                self.mode = Mode::BeforeHtml;
            }
            other => {
                self.quirks = QUIRKS;
                self.reprocess(Mode::BeforeHtml, other);
            }
        }
    }

    fn before_html(&mut self, token: Token) {
        match token {
            Token::Doctype(_) => {}
            Token::Comment(text) => self.insert_comment(&text, Some((self.doc, NONE))),
            Token::Character(c) if ws(c) => {}
            Token::Tag(t) if !t.end && t.name == "html" => {
                let id = self.create_element(&t, NS_HTML);
                self.dom.insert(self.doc, id, NONE);
                self.open.push(id);
                self.mode = Mode::BeforeHead;
            }
            Token::Tag(ref t) if t.end && !matches!(t.name.as_str(), "head" | "body" | "html" | "br") => {}
            other => {
                let id = self.create_element(&Self::tag("html"), NS_HTML);
                self.dom.insert(self.doc, id, NONE);
                self.open.push(id);
                self.reprocess(Mode::BeforeHead, other);
            }
        }
    }

    fn before_head(&mut self, token: Token) {
        match token {
            Token::Character(c) if ws(c) => {}
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Doctype(_) => {}
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(t) if !t.end && t.name == "head" => {
                self.head = self.insert_html(&t);
                self.mode = Mode::InHead;
            }
            Token::Tag(ref t) if t.end && !matches!(t.name.as_str(), "head" | "body" | "html" | "br") => {}
            other => {
                self.head = self.insert_html(&Self::tag("head"));
                self.reprocess(Mode::InHead, other);
            }
        }
    }

    fn in_head(&mut self, token: Token) {
        match token {
            Token::Character(c) if ws(c) => self.insert_char(c),
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Doctype(_) => {}
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(t) if !t.end && matches!(t.name.as_str(), "base" | "basefont" | "bgsound" | "link" | "meta") => {
                self.insert_html(&t);
                self.open.pop();
            }
            Token::Tag(t) if !t.end && t.name == "title" => self.generic_text(&t, State::Rcdata),
            Token::Tag(t) if !t.end && t.name == "noscript" && !self.scripting => {
                self.insert_html(&t);
                self.mode = Mode::InHeadNoscript;
            }
            Token::Tag(t) if !t.end && matches!(t.name.as_str(), "noscript" | "noframes" | "style") => self.generic_text(&t, State::Rawtext),
            Token::Tag(t) if !t.end && t.name == "script" => {
                let place = self.insertion_place(None);
                let id = self.create_element(&t, NS_HTML);
                self.insert_node_at(id, place);
                self.open.push(id);
                self.tok.state = State::ScriptData;
                self.original = self.mode;
                self.mode = Mode::Text;
            }
            Token::Tag(t) if t.end && t.name == "head" => {
                self.open.pop();
                self.mode = Mode::AfterHead;
            }
            Token::Tag(t) if !t.end && t.name == "template" => {
                if !self.declarative_shadow(&t) {
                    self.insert_html(&t);
                }
                self.active.push(Formatting::Marker);
                self.frameset_ok = false;
                self.mode = Mode::InTemplate;
                self.templates.push(Mode::InTemplate);
            }
            Token::Tag(t) if t.end && t.name == "template" => {
                if !self.open.iter().any(|&id| self.html(id, "template")) {
                    return;
                }
                self.generate_all_implied_end_tags();
                self.pop_until(&["template"]);
                self.clear_formatting_to_marker();
                self.templates.pop();
                self.reset_mode();
            }
            Token::Tag(ref t) if !t.end && t.name == "head" => {}
            Token::Tag(ref t) if t.end && !matches!(t.name.as_str(), "body" | "html" | "br") => {}
            other => {
                self.open.pop();
                self.reprocess(Mode::AfterHead, other);
            }
        }
    }

    fn in_head_noscript(&mut self, token: Token) {
        match token {
            Token::Doctype(_) => {}
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(t) if t.end && t.name == "noscript" => {
                self.open.pop();
                self.mode = Mode::InHead;
            }
            Token::Character(c) if ws(c) => self.in_head(Token::Character(c)),
            Token::Comment(_) => self.in_head(token),
            Token::Tag(ref t)
                if !t.end && matches!(t.name.as_str(), "basefont" | "bgsound" | "link" | "meta" | "noframes" | "style") =>
            {
                self.in_head(token)
            }
            Token::Tag(ref t) if !t.end && matches!(t.name.as_str(), "head" | "noscript") => {}
            Token::Tag(ref t) if t.end && t.name != "br" => {}
            other => {
                self.open.pop();
                self.reprocess(Mode::InHead, other);
            }
        }
    }

    fn after_head(&mut self, token: Token) {
        match token {
            Token::Character(c) if ws(c) => self.insert_char(c),
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Doctype(_) => {}
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(t) if !t.end && t.name == "body" => {
                self.insert_html(&t);
                self.frameset_ok = false;
                self.mode = Mode::InBody;
            }
            Token::Tag(t) if !t.end && t.name == "frameset" => {
                self.insert_html(&t);
                self.mode = Mode::InFrameset;
            }
            Token::Tag(ref t)
                if !t.end
                    && matches!(t.name.as_str(), "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title") =>
            {
                let head = self.head;
                self.open.push(head);
                self.in_head(token);
                self.open.retain(|&x| x != head);
            }
            Token::Tag(ref t) if t.end && t.name == "template" => self.in_head(token),
            Token::Tag(ref t) if !t.end && t.name == "head" => {}
            Token::Tag(ref t) if t.end && !matches!(t.name.as_str(), "body" | "html" | "br") => {}
            other => {
                self.insert_html(&Self::tag("body"));
                self.reprocess(Mode::InBody, other);
            }
        }
    }

    fn generic_text(&mut self, tag: &Tag, state: State) {
        self.insert_html(tag);
        self.tok.state = state;
        self.original = self.mode;
        self.mode = Mode::Text;
    }

    fn text(&mut self, token: Token) {
        match token {
            Token::Character(c) => self.insert_char(c),
            Token::Eof => {
                let popped = self.open.pop().unwrap_or(NONE);
                self.text_closed(popped);
                self.reprocess(self.original, Token::Eof);
            }
            Token::Tag(t) if t.end => {
                let popped = self.open.pop().unwrap_or(NONE);
                self.text_closed(popped);
                self.mode = self.original;
                if t.name == "script" && popped != NONE && self.dom.is_html(popped, "script") {
                    if let Some(s) = self.stream.as_mut() {
                        if s.run_scripts {
                            s.script = popped;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn in_body(&mut self, token: Token) {
        match token {
            // Turned into a comment before dispatch (run); the pause never gets here.
            Token::ProcessingInstruction(..) | Token::Pause => {}
            Token::Character('\0') => {}
            Token::Character(c) if ws(c) => {
                self.reconstruct_formatting();
                self.insert_char(c);
            }
            Token::Character(c) => {
                self.reconstruct_formatting();
                self.insert_char(c);
                self.frameset_ok = false;
            }
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Doctype(_) => {}
            Token::Eof => {
                if !self.templates.is_empty() {
                    self.in_template(Token::Eof);
                } else {
                    self.done = true;
                }
            }
            Token::Tag(t) if !t.end => self.in_body_start(t),
            Token::Tag(t) => self.in_body_end(t),
        }
    }

    fn in_body_start(&mut self, t: Tag) {
        let name = t.name.as_str();
        match name {
            "html" => {
                if self.open.iter().any(|&id| self.html(id, "template")) {
                    return;
                }
                let html = self.open[0];
                for (k, v) in &t.attrs {
                    if self.dom.get_attr(html, k).is_none() {
                        let local = self.dom.atoms.intern(k);
                        self.dom.push_attr(html, Attr { ns: NS_NONE, uri: 0, prefix: 0, local, value: v.clone() });
                    }
                }
            }
            "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => {
                self.in_head(Token::Tag(t))
            }
            "body" => {
                if self.open.len() < 2 || !self.html(self.open[1], "body") || self.open.iter().any(|&id| self.html(id, "template")) {
                    return;
                }
                self.frameset_ok = false;
                let body = self.open[1];
                for (k, v) in &t.attrs {
                    if self.dom.get_attr(body, k).is_none() {
                        let local = self.dom.atoms.intern(k);
                        self.dom.push_attr(body, Attr { ns: NS_NONE, uri: 0, prefix: 0, local, value: v.clone() });
                    }
                }
            }
            "frameset" => {
                if self.open.len() < 2 || !self.html(self.open[1], "body") || !self.frameset_ok {
                    return;
                }
                let body = self.open[1];
                self.dom.remove(body);
                self.open.truncate(1);
                self.insert_html(&t);
                self.mode = Mode::InFrameset;
            }
            "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog" | "dir" | "div" | "dl"
            | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "main" | "menu" | "nav" | "ol" | "p"
            | "search" | "section" | "summary" | "ul" => {
                self.close_p_in_button_scope();
                self.insert_html(&t);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.close_p_in_button_scope();
                if self.html_any(self.current(), HEADINGS) {
                    self.open.pop();
                }
                self.insert_html(&t);
            }
            "pre" | "listing" => {
                self.close_p_in_button_scope();
                self.insert_html(&t);
                self.skip_lf = true;
                self.frameset_ok = false;
            }
            "form" => {
                let in_template = self.open.iter().any(|&id| self.html(id, "template"));
                if self.form != NONE && !in_template {
                    return;
                }
                self.close_p_in_button_scope();
                let id = self.insert_html(&t);
                if !in_template {
                    self.form = id;
                }
            }
            "li" | "dd" | "dt" => {
                self.frameset_ok = false;
                let closers: &[&str] = if name == "li" { &["li"] } else { &["dd", "dt"] };
                for i in (0..self.open.len()).rev() {
                    let node = self.open[i];
                    if self.html_any(node, closers) {
                        let n = self.name(node).to_string();
                        self.generate_implied_end_tags(&n);
                        self.pop_until(&[&n]);
                        break;
                    }
                    if self.special(node) && !self.html_any(node, &["address", "div", "p"]) {
                        break;
                    }
                }
                self.close_p_in_button_scope();
                self.insert_html(&t);
            }
            "plaintext" => {
                self.close_p_in_button_scope();
                self.insert_html(&t);
                self.tok.state = State::Plaintext;
            }
            "button" => {
                if self.in_scope("button") {
                    self.generate_implied_end_tags("");
                    self.pop_until(&["button"]);
                }
                self.reconstruct_formatting();
                self.insert_html(&t);
                self.frameset_ok = false;
            }
            "a" => {
                let mut existing = None;
                for e in self.active.iter().rev() {
                    match e {
                        Formatting::Marker => break,
                        Formatting::Element(id, tag) if tag.name == "a" => {
                            existing = Some(*id);
                            break;
                        }
                        _ => {}
                    }
                }
                if let Some(a) = existing {
                    if !self.adoption_agency("a") {
                        self.any_other_end_tag("a");
                    }
                    if let Some(i) = self.formatting_index(a) {
                        self.active.remove(i);
                    }
                    self.open.retain(|&x| x != a);
                }
                self.reconstruct_formatting();
                let id = self.insert_html(&t);
                self.push_formatting(id, &t);
            }
            "b" | "big" | "code" | "em" | "font" | "i" | "s" | "small" | "strike" | "strong" | "tt" | "u" => {
                self.reconstruct_formatting();
                let id = self.insert_html(&t);
                self.push_formatting(id, &t);
            }
            "nobr" => {
                self.reconstruct_formatting();
                if self.in_scope("nobr") {
                    if !self.adoption_agency("nobr") {
                        self.any_other_end_tag("nobr");
                    }
                    self.reconstruct_formatting();
                }
                let id = self.insert_html(&t);
                self.push_formatting(id, &t);
            }
            "applet" | "marquee" | "object" => {
                self.reconstruct_formatting();
                self.insert_html(&t);
                self.active.push(Formatting::Marker);
                self.frameset_ok = false;
            }
            "table" => {
                if self.quirks != QUIRKS {
                    self.close_p_in_button_scope();
                }
                self.insert_html(&t);
                self.frameset_ok = false;
                self.mode = Mode::InTable;
            }
            "area" | "br" | "embed" | "img" | "keygen" | "wbr" => {
                self.reconstruct_formatting();
                self.insert_html(&t);
                self.open.pop();
                self.frameset_ok = false;
            }
            "input" => {
                if self.context != NONE && self.html(self.context, "select") {
                    return;
                }
                if self.in_scope("select") {
                    self.pop_until(&["select"]);
                }
                self.reconstruct_formatting();
                let hidden = t.attrs.iter().any(|(k, v)| k == "type" && v.eq_ignore_ascii_case("hidden"));
                self.insert_html(&t);
                self.open.pop();
                if !hidden {
                    self.frameset_ok = false;
                }
            }
            "param" | "source" | "track" => {
                self.insert_html(&t);
                self.open.pop();
            }
            "hr" => {
                if self.in_scope("select") {
                    self.generate_implied_end_tags("");
                } else {
                    self.close_p_in_button_scope();
                }
                self.insert_html(&t);
                self.open.pop();
                self.frameset_ok = false;
            }
            "image" => self.in_body_start(Tag { name: "img".into(), ..t }),
            "textarea" => {
                if self.context != NONE && self.html(self.context, "select") {
                    return;
                }
                if self.in_scope("select") {
                    self.pop_until(&["select"]);
                }
                self.insert_html(&t);
                self.skip_lf = true;
                self.tok.state = State::Rcdata;
                self.original = self.mode;
                self.frameset_ok = false;
                self.mode = Mode::Text;
            }
            "xmp" => {
                self.close_p_in_button_scope();
                self.reconstruct_formatting();
                self.frameset_ok = false;
                self.generic_text(&t, State::Rawtext);
            }
            "iframe" => {
                self.frameset_ok = false;
                self.generic_text(&t, State::Rawtext);
            }
            "noscript" if !self.scripting => {
                self.reconstruct_formatting();
                self.insert_html(&t);
            }
            "noembed" | "noscript" => self.generic_text(&t, State::Rawtext),
            "select" => {
                // The customizable select (HTML 2025): its content is parsed in body; a select in a select closes it.
                if self.context != NONE && self.html(self.context, "select") {
                    return;
                }
                if self.in_scope("select") {
                    self.pop_until(&["select"]);
                    return;
                }
                self.reconstruct_formatting();
                self.insert_html(&t);
                self.frameset_ok = false;
            }
            "option" => {
                if self.in_scope("select") {
                    self.generate_implied_end_tags("optgroup");
                } else if self.html(self.current(), "option") {
                    self.open.pop();
                }
                self.reconstruct_formatting();
                self.insert_html(&t);
            }
            "optgroup" => {
                if self.in_scope("select") {
                    self.generate_implied_end_tags("");
                } else if self.html(self.current(), "option") {
                    self.open.pop();
                }
                self.reconstruct_formatting();
                self.insert_html(&t);
            }
            "rb" | "rtc" => {
                if self.in_scope("ruby") {
                    self.generate_implied_end_tags("");
                }
                self.insert_html(&t);
            }
            "rp" | "rt" => {
                if self.in_scope("ruby") {
                    self.generate_implied_end_tags("rtc");
                }
                self.insert_html(&t);
            }
            "math" | "svg" => {
                self.reconstruct_formatting();
                let ns = if name == "math" { NS_MATHML } else { NS_SVG };
                self.insert_element(&t, ns);
                if t.self_closing {
                    self.open.pop();
                }
            }
            "caption" | "col" | "colgroup" | "frame" | "head" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => {}
            _ => {
                self.reconstruct_formatting();
                self.insert_html(&t);
            }
        }
    }

    fn in_body_end(&mut self, t: Tag) {
        let name = t.name.as_str();
        match name {
            "template" => self.in_head(Token::Tag(t)),
            "body" | "html" => {
                if !self.in_scope("body") {
                    return;
                }
                self.mode = Mode::AfterBody;
                if name == "html" {
                    self.after_body(Token::Tag(t));
                }
            }
            "address" | "article" | "aside" | "blockquote" | "button" | "center" | "details" | "dialog" | "dir" | "div"
            | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "listing" | "main" | "menu"
            | "nav" | "ol" | "pre" | "search" | "section" | "summary" | "ul" => {
                if !self.in_scope(name) {
                    return;
                }
                self.generate_implied_end_tags("");
                self.pop_until(&[name]);
            }
            "form" => {
                if !self.open.iter().any(|&id| self.html(id, "template")) {
                    let node = self.form;
                    self.form = NONE;
                    if node == NONE || !self.element_in_scope(node) {
                        return;
                    }
                    self.generate_implied_end_tags("");
                    self.open.retain(|&x| x != node);
                } else {
                    if !self.in_scope("form") {
                        return;
                    }
                    self.generate_implied_end_tags("");
                    self.pop_until(&["form"]);
                }
            }
            "p" => {
                if !self.in_scope_kind(&["p"], 4) {
                    self.insert_html(&Self::tag("p"));
                }
                self.close_p();
            }
            "li" => {
                if !self.in_scope_kind(&["li"], 3) {
                    return;
                }
                self.generate_implied_end_tags("li");
                self.pop_until(&["li"]);
            }
            "dd" | "dt" => {
                if !self.in_scope(name) {
                    return;
                }
                self.generate_implied_end_tags(name);
                self.pop_until(&[name]);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if !self.in_scope_kind(HEADINGS, 0) {
                    return;
                }
                self.generate_implied_end_tags("");
                self.pop_until(HEADINGS);
            }
            "a" | "b" | "big" | "code" | "em" | "font" | "i" | "nobr" | "s" | "small" | "strike" | "strong" | "tt" | "u" => {
                if !self.adoption_agency(name) {
                    self.any_other_end_tag(name);
                }
            }
            "applet" | "marquee" | "object" => {
                if !self.in_scope(name) {
                    return;
                }
                self.generate_implied_end_tags("");
                self.pop_until(&[name]);
                self.clear_formatting_to_marker();
            }
            "br" => self.in_body_start(Self::tag("br")),
            "select" => {
                if !self.in_scope("select") {
                    return;
                }
                self.pop_until(&["select"]);
            }
            _ => self.any_other_end_tag(name),
        }
    }

    fn any_other_end_tag(&mut self, name: &str) {
        for i in (0..self.open.len()).rev() {
            let node = self.open[i];
            if self.html(node, name) {
                self.generate_implied_end_tags(name);
                self.open.truncate(i);
                return;
            }
            if self.special(node) {
                return;
            }
        }
    }

    fn in_table(&mut self, token: Token) {
        match token {
            Token::Character(_) if self.html_any(self.current(), &["table", "tbody", "template", "tfoot", "thead", "tr"]) => {
                self.table_chars.clear();
                self.original = self.mode;
                self.reprocess(Mode::InTableText, token);
            }
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Doctype(_) => {}
            Token::Tag(t) if !t.end => match t.name.as_str() {
                "caption" => {
                    self.clear_to_table_context();
                    self.active.push(Formatting::Marker);
                    self.insert_html(&t);
                    self.mode = Mode::InCaption;
                }
                "colgroup" => {
                    self.clear_to_table_context();
                    self.insert_html(&t);
                    self.mode = Mode::InColumnGroup;
                }
                "col" => {
                    self.clear_to_table_context();
                    self.insert_html(&Self::tag("colgroup"));
                    self.reprocess(Mode::InColumnGroup, Token::Tag(t));
                }
                "tbody" | "tfoot" | "thead" => {
                    self.clear_to_table_context();
                    self.insert_html(&t);
                    self.mode = Mode::InTableBody;
                }
                "td" | "th" | "tr" => {
                    self.clear_to_table_context();
                    self.insert_html(&Self::tag("tbody"));
                    self.reprocess(Mode::InTableBody, Token::Tag(t));
                }
                "table" => {
                    if !self.in_scope_kind(&["table"], 1) {
                        return;
                    }
                    self.pop_until(&["table"]);
                    self.reset_mode();
                    self.process(Token::Tag(t));
                }
                "style" | "script" | "template" => self.in_head(Token::Tag(t)),
                "input" if t.attrs.iter().any(|(k, v)| k == "type" && v.eq_ignore_ascii_case("hidden")) => {
                    self.insert_html(&t);
                    self.open.pop();
                }
                "form" => {
                    if self.open.iter().any(|&id| self.html(id, "template")) || self.form != NONE {
                        return;
                    }
                    self.form = self.insert_html(&t);
                    self.open.pop();
                }
                _ => self.table_anything_else(Token::Tag(t)),
            },
            Token::Tag(t) => match t.name.as_str() {
                "table" => {
                    if !self.in_scope_kind(&["table"], 1) {
                        return;
                    }
                    self.pop_until(&["table"]);
                    self.reset_mode();
                }
                "body" | "caption" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => {}
                "template" => self.in_head(Token::Tag(t)),
                _ => self.table_anything_else(Token::Tag(t)),
            },
            Token::Eof => self.in_body(Token::Eof),
            other => self.table_anything_else(other),
        }
    }

    fn table_anything_else(&mut self, token: Token) {
        self.foster = true;
        self.in_body(token);
        self.foster = false;
    }

    fn clear_to_table_context(&mut self) {
        while !self.html_any(self.current(), &["table", "template", "html"]) {
            self.open.pop();
        }
    }

    fn clear_to_table_body_context(&mut self) {
        while !self.html_any(self.current(), &["tbody", "tfoot", "thead", "template", "html"]) {
            self.open.pop();
        }
    }

    fn clear_to_table_row_context(&mut self) {
        while !self.html_any(self.current(), &["tr", "template", "html"]) {
            self.open.pop();
        }
    }

    fn in_table_text(&mut self, token: Token) {
        match token {
            Token::Character('\0') => {}
            Token::Character(c) => self.table_chars.push(c),
            other => {
                let chars = std::mem::take(&mut self.table_chars);
                if chars.iter().any(|&c| !ws(c)) {
                    for c in chars {
                        self.table_anything_else(Token::Character(c));
                    }
                } else {
                    for c in chars {
                        self.insert_char(c);
                    }
                }
                self.reprocess(self.original, other);
            }
        }
    }

    fn in_caption(&mut self, token: Token) {
        match &token {
            Token::Tag(t) if t.end && t.name == "caption" => {
                self.close_caption();
            }
            Token::Tag(t)
                if (!t.end && matches!(t.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr"))
                    || (t.end && t.name == "table") =>
            {
                if self.close_caption() {
                    self.process(token);
                }
            }
            Token::Tag(t) if t.end && matches!(t.name.as_str(), "body" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") => {}
            _ => self.in_body(token),
        }
    }

    fn close_caption(&mut self) -> bool {
        if !self.in_scope_kind(&["caption"], 1) {
            return false;
        }
        self.generate_implied_end_tags("");
        self.pop_until(&["caption"]);
        self.clear_formatting_to_marker();
        self.mode = Mode::InTable;
        true
    }

    fn in_column_group(&mut self, token: Token) {
        match token {
            Token::Character(c) if ws(c) => self.insert_char(c),
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Doctype(_) => {}
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(t) if !t.end && t.name == "col" => {
                self.insert_html(&t);
                self.open.pop();
            }
            Token::Tag(t) if t.end && t.name == "colgroup" => {
                if self.html(self.current(), "colgroup") {
                    self.open.pop();
                    self.mode = Mode::InTable;
                }
            }
            Token::Tag(ref t) if t.end && t.name == "col" => {}
            Token::Tag(ref t) if t.name == "template" => self.in_head(token),
            Token::Eof => self.in_body(Token::Eof),
            other => {
                if !self.html(self.current(), "colgroup") {
                    return;
                }
                self.open.pop();
                self.reprocess(Mode::InTable, other);
            }
        }
    }

    fn in_table_body(&mut self, token: Token) {
        match token {
            Token::Tag(t) if !t.end && t.name == "tr" => {
                self.clear_to_table_body_context();
                self.insert_html(&t);
                self.mode = Mode::InRow;
            }
            Token::Tag(t) if !t.end && matches!(t.name.as_str(), "th" | "td") => {
                self.clear_to_table_body_context();
                self.insert_html(&Self::tag("tr"));
                self.reprocess(Mode::InRow, Token::Tag(t));
            }
            Token::Tag(t) if t.end && matches!(t.name.as_str(), "tbody" | "tfoot" | "thead") => {
                if !self.in_scope_kind(&[t.name.as_str()], 1) {
                    return;
                }
                self.clear_to_table_body_context();
                self.open.pop();
                self.mode = Mode::InTable;
            }
            Token::Tag(t)
                if (!t.end && matches!(t.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead"))
                    || (t.end && t.name == "table") =>
            {
                if !self.in_scope_kind(&["tbody", "thead", "tfoot"], 1) {
                    return;
                }
                self.clear_to_table_body_context();
                self.open.pop();
                self.reprocess(Mode::InTable, Token::Tag(t));
            }
            Token::Tag(ref t) if t.end && matches!(t.name.as_str(), "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th" | "tr") => {}
            other => self.in_table(other),
        }
    }

    fn in_row(&mut self, token: Token) {
        match token {
            Token::Tag(t) if !t.end && matches!(t.name.as_str(), "th" | "td") => {
                self.clear_to_table_row_context();
                self.insert_html(&t);
                self.mode = Mode::InCell;
                self.active.push(Formatting::Marker);
            }
            Token::Tag(t) if t.end && t.name == "tr" => {
                if !self.in_scope_kind(&["tr"], 1) {
                    return;
                }
                self.clear_to_table_row_context();
                self.open.pop();
                self.mode = Mode::InTableBody;
            }
            Token::Tag(t)
                if (!t.end && matches!(t.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" | "tr"))
                    || (t.end && t.name == "table") =>
            {
                if !self.in_scope_kind(&["tr"], 1) {
                    return;
                }
                self.clear_to_table_row_context();
                self.open.pop();
                self.reprocess(Mode::InTableBody, Token::Tag(t));
            }
            Token::Tag(t) if t.end && matches!(t.name.as_str(), "tbody" | "tfoot" | "thead") => {
                if !self.in_scope_kind(&[t.name.as_str()], 1) || !self.in_scope_kind(&["tr"], 1) {
                    return;
                }
                self.clear_to_table_row_context();
                self.open.pop();
                self.reprocess(Mode::InTableBody, Token::Tag(t));
            }
            Token::Tag(ref t) if t.end && matches!(t.name.as_str(), "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th") => {}
            other => self.in_table(other),
        }
    }

    fn close_cell(&mut self) {
        self.generate_implied_end_tags("");
        self.pop_until(&["td", "th"]);
        self.clear_formatting_to_marker();
        self.mode = Mode::InRow;
    }

    fn in_cell(&mut self, token: Token) {
        match token {
            Token::Tag(t) if t.end && matches!(t.name.as_str(), "td" | "th") => {
                if !self.in_scope_kind(&[t.name.as_str()], 1) {
                    return;
                }
                self.generate_implied_end_tags("");
                self.pop_until(&[t.name.as_str()]);
                self.clear_formatting_to_marker();
                self.mode = Mode::InRow;
            }
            Token::Tag(t) if !t.end && matches!(t.name.as_str(), "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") => {
                if !self.in_scope_kind(&["td", "th"], 1) {
                    return;
                }
                self.close_cell();
                self.process(Token::Tag(t));
            }
            Token::Tag(ref t) if t.end && matches!(t.name.as_str(), "body" | "caption" | "col" | "colgroup" | "html") => {}
            Token::Tag(t) if t.end && matches!(t.name.as_str(), "table" | "tbody" | "tfoot" | "thead" | "tr") => {
                if !self.in_scope_kind(&[t.name.as_str()], 1) {
                    return;
                }
                self.close_cell();
                self.process(Token::Tag(t));
            }
            other => self.in_body(other),
        }
    }

    fn in_select(&mut self, token: Token) {
        match token {
            Token::Character('\0') => {}
            Token::Character(c) => self.insert_char(c),
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Doctype(_) => {}
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(t) if !t.end && t.name == "option" => {
                if self.html(self.current(), "option") {
                    self.open.pop();
                }
                self.insert_html(&t);
            }
            Token::Tag(t) if !t.end && t.name == "optgroup" => {
                if self.html(self.current(), "option") {
                    self.open.pop();
                }
                if self.html(self.current(), "optgroup") {
                    self.open.pop();
                }
                self.insert_html(&t);
            }
            Token::Tag(t) if !t.end && t.name == "hr" => {
                if self.html(self.current(), "option") {
                    self.open.pop();
                }
                if self.html(self.current(), "optgroup") {
                    self.open.pop();
                }
                self.insert_html(&t);
                self.open.pop();
            }
            Token::Tag(t) if t.end && t.name == "optgroup" => {
                let n = self.open.len();
                if n >= 2 && self.html(self.open[n - 1], "option") && self.html(self.open[n - 2], "optgroup") {
                    self.open.pop();
                }
                if self.html(self.current(), "optgroup") {
                    self.open.pop();
                }
            }
            Token::Tag(t) if t.end && t.name == "option" => {
                if self.html(self.current(), "option") {
                    self.open.pop();
                }
            }
            Token::Tag(t) if t.end && t.name == "select" => {
                if !self.in_scope_kind(&["select"], 2) {
                    return;
                }
                self.pop_until(&["select"]);
                self.reset_mode();
            }
            Token::Tag(t) if !t.end && t.name == "select" => {
                if !self.in_scope_kind(&["select"], 2) {
                    return;
                }
                self.pop_until(&["select"]);
                self.reset_mode();
            }
            Token::Tag(t) if !t.end && matches!(t.name.as_str(), "input" | "keygen" | "textarea") => {
                if !self.in_scope_kind(&["select"], 2) {
                    return;
                }
                self.pop_until(&["select"]);
                self.reset_mode();
                self.process(Token::Tag(t));
            }
            Token::Tag(ref t) if matches!(t.name.as_str(), "script" | "template") && (!t.end || t.name == "template") => self.in_head(token),
            Token::Eof => self.in_body(Token::Eof),
            _ => {}
        }
    }

    fn in_select_in_table(&mut self, token: Token) {
        match &token {
            Token::Tag(t) if matches!(t.name.as_str(), "caption" | "table" | "tbody" | "tfoot" | "thead" | "tr" | "td" | "th") => {
                if t.end && !self.in_scope_kind(&[t.name.as_str()], 1) {
                    return;
                }
                self.pop_until(&["select"]);
                self.reset_mode();
                self.process(token);
            }
            _ => self.in_select(token),
        }
    }

    fn in_template(&mut self, token: Token) {
        match token {
            // Turned into a comment before dispatch (run); the pause never gets here.
            Token::ProcessingInstruction(..) | Token::Pause => {}
            Token::Character(_) | Token::Comment(_) | Token::Doctype(_) => self.in_body(token),
            Token::Tag(ref t)
                if (!t.end
                    && matches!(t.name.as_str(), "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title"))
                    || (t.end && t.name == "template") =>
            {
                self.in_head(token)
            }
            Token::Tag(t) if !t.end => {
                let mode = match t.name.as_str() {
                    "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => Mode::InTable,
                    "col" => Mode::InColumnGroup,
                    "tr" => Mode::InTableBody,
                    "td" | "th" => Mode::InRow,
                    _ => Mode::InBody,
                };
                self.templates.pop();
                self.templates.push(mode);
                self.reprocess(mode, Token::Tag(t));
            }
            Token::Tag(_) => {}
            Token::Eof => {
                if !self.open.iter().any(|&id| self.html(id, "template")) {
                    self.done = true;
                    return;
                }
                self.pop_until(&["template"]);
                self.clear_formatting_to_marker();
                self.templates.pop();
                self.reset_mode();
                self.process(Token::Eof);
            }
        }
    }

    fn after_body(&mut self, token: Token) {
        match token {
            Token::Character(c) if ws(c) => self.in_body(token),
            Token::Comment(text) => {
                let html = self.open[0];
                self.insert_comment(&text, Some((html, NONE)));
            }
            Token::Doctype(_) => {}
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(ref t) if t.end && t.name == "html" => {
                if self.context == NONE {
                    self.mode = Mode::AfterAfterBody;
                }
            }
            Token::Eof => self.done = true,
            other => self.reprocess(Mode::InBody, other),
        }
    }

    fn in_frameset(&mut self, token: Token) {
        match token {
            Token::Character(c) if ws(c) => self.insert_char(c),
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(t) if !t.end && t.name == "frameset" => {
                self.insert_html(&t);
            }
            Token::Tag(t) if t.end && t.name == "frameset" => {
                if self.html(self.current(), "html") && self.open.len() == 1 {
                    return;
                }
                self.open.pop();
                if self.context == NONE && !self.html(self.current(), "frameset") {
                    self.mode = Mode::AfterFrameset;
                }
            }
            Token::Tag(t) if !t.end && t.name == "frame" => {
                self.insert_html(&t);
                self.open.pop();
            }
            Token::Tag(ref t) if !t.end && t.name == "noframes" => self.in_head(token),
            Token::Eof => self.done = true,
            _ => {}
        }
    }

    fn after_frameset(&mut self, token: Token) {
        match token {
            Token::Character(c) if ws(c) => self.insert_char(c),
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(ref t) if t.end && t.name == "html" => self.mode = Mode::AfterAfterFrameset,
            Token::Tag(ref t) if !t.end && t.name == "noframes" => self.in_head(token),
            Token::Eof => self.done = true,
            _ => {}
        }
    }

    fn after_after_body(&mut self, token: Token) {
        match token {
            Token::Comment(text) => self.insert_comment(&text, Some((self.doc, NONE))),
            Token::Doctype(_) | Token::Character('\t' | '\n' | '\x0c' | '\r' | ' ') => self.in_body(token),
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Eof => self.done = true,
            other => self.reprocess(Mode::InBody, other),
        }
    }

    fn after_after_frameset(&mut self, token: Token) {
        match token {
            Token::Comment(text) => self.insert_comment(&text, Some((self.doc, NONE))),
            Token::Doctype(_) | Token::Character('\t' | '\n' | '\x0c' | '\r' | ' ') => self.in_body(token),
            Token::Tag(ref t) if !t.end && t.name == "html" => self.in_body(token),
            Token::Tag(ref t) if !t.end && t.name == "noframes" => self.in_head(token),
            Token::Eof => self.done = true,
            _ => {}
        }
    }

    // ---- Foreign content (HTML §13.2.6.5). ----

    fn foreign(&mut self, token: Token) {
        match token {
            // Turned into a comment before dispatch (run); the pause never gets here.
            Token::ProcessingInstruction(..) | Token::Pause => {}
            Token::Character('\0') => self.insert_char('\u{fffd}'),
            Token::Character(c) => {
                if !ws(c) {
                    self.frameset_ok = false;
                }
                self.insert_char(c);
            }
            Token::Comment(text) => self.insert_comment(&text, None),
            Token::Doctype(_) => {}
            Token::Tag(t) if (!t.end && breaks_out(&t)) || (t.end && (t.name == "br" || t.name == "p")) => {
                while let Some(&id) = self.open.last() {
                    if self.ns(id) == NS_HTML || self.html_integration_point(id) || (self.ns(id) == NS_MATHML && matches!(self.name(id), "mi" | "mo" | "mn" | "ms" | "mtext")) {
                        break;
                    }
                    self.open.pop();
                }
                self.process(Token::Tag(t));
            }
            Token::Tag(t) if !t.end => {
                let ns = self.ns(self.adjusted_current().unwrap());
                let id = self.insert_element(&t, ns);
                if t.self_closing {
                    self.open.pop();
                    if ns == NS_SVG && t.name == "script" {
                        self.svg_script_ended(id);
                    }
                }
            }
            Token::Tag(t) if t.name == "script" && self.open.last().is_some_and(|&n| self.ns(n) == NS_SVG && self.name(n) == "script") => {
                let id = self.open.pop().unwrap_or(NONE);
                self.svg_script_ended(id);
            }
            Token::Tag(t) => {
                // An end tag: the matching element of the stack, or HTML's rules from the first HTML element.
                let mut i = self.open.len() - 1;
                let mut node = self.open[i];
                if !self.name(node).eq_ignore_ascii_case(&t.name) {
                    // A parse error.
                }
                loop {
                    if i == 0 {
                        return;
                    }
                    if self.name(node).eq_ignore_ascii_case(&t.name) {
                        self.open.truncate(i);
                        return;
                    }
                    i -= 1;
                    node = self.open[i];
                    if self.ns(node) == NS_HTML {
                        self.process(Token::Tag(t));
                        return;
                    }
                }
            }
            Token::Eof => self.process(Token::Eof),
        }
    }
}

impl Builder<'_> {
    /// Streaming: a text element (style, title, textarea...) the parser has finished, logged as [4, element].
    fn text_closed(&mut self, id: Id) {
        if let Some(s) = self.stream.as_mut() {
            if id != NONE {
                s.log.extend_from_slice(&[4, id]);
            }
        }
    }

    /// Streaming: a template start tag with a valid shadowrootmode, in an element that can host a shadow root and has
    /// none, makes it one (HTML's declarative shadow roots): the template is only on the stack, its contents are the
    /// shadow root, logged as [5, host, shadow root, template] for the script side to give it its mode and flags.
    fn declarative_shadow(&mut self, t: &Tag) -> bool {
        if !self.stream.as_ref().is_some_and(|s| s.shadow_roots) || self.open.len() < 2 {
            return false;
        }
        let Some(mode) = t.attrs.iter().find(|(k, _)| k == "shadowrootmode").map(|(_, v)| v.to_ascii_lowercase()) else { return false };
        if mode != "open" && mode != "closed" {
            return false;
        }
        let host = self.adjusted_current().unwrap_or(NONE);
        if host == NONE || self.ns(host) != NS_HTML || self.dom.shadows.contains_key(&host) {
            return false;
        }
        let name = self.name(host).to_string();
        if self.stream.as_ref().is_some_and(|s| s.no_shadow_hosts.contains(&name)) {
            return false;
        }
        let custom = name.contains('-') && name.starts_with(|c: char| c.is_ascii_lowercase());
        if !custom && !matches!(name.as_str(), "article" | "aside" | "blockquote" | "body" | "div" | "footer" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "main" | "nav" | "p" | "section" | "span") {
            return false;
        }
        let template = self.create_element(t, NS_HTML);
        let owner = self.dom.node(host).owner;
        let root = self.dom.create_fragment(owner);
        self.dom.shadows.insert(host, root);
        self.dom.outer.insert(root, host);
        self.dom.templates.insert(template, root);
        self.open.push(template);
        if let Some(s) = self.stream.as_mut() {
            s.log.extend_from_slice(&[5, host, root, template]);
        }
        true
    }

    fn svg_script_ended(&mut self, id: Id) {
        if let Some(s) = self.stream.as_mut() {
            if s.run_scripts && id != NONE {
                s.script = id;
            }
        }
    }
}

fn breaks_out(t: &Tag) -> bool {
    matches!(
        t.name.as_str(),
        "b" | "big" | "blockquote" | "body" | "br" | "center" | "code" | "dd" | "div" | "dl" | "dt" | "em" | "embed" | "h1" | "h2"
            | "h3" | "h4" | "h5" | "h6" | "head" | "hr" | "i" | "img" | "li" | "listing" | "menu" | "meta" | "nobr" | "ol" | "p"
            | "pre" | "ruby" | "s" | "small" | "span" | "strong" | "strike" | "sub" | "sup" | "table" | "tt" | "u" | "ul" | "var"
    ) || (t.name == "font" && t.attrs.iter().any(|(k, _)| matches!(k.as_str(), "color" | "face" | "size")))
}

fn same_attrs(a: &[(String, String)], b: &[(String, String)]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

/// SVG's camel-cased element names.
fn svg_tag_name(name: &str) -> String {
    const NAMES: &[(&str, &str)] = &[
        ("altglyph", "altGlyph"), ("altglyphdef", "altGlyphDef"), ("altglyphitem", "altGlyphItem"), ("animatecolor", "animateColor"),
        ("animatemotion", "animateMotion"), ("animatetransform", "animateTransform"), ("clippath", "clipPath"), ("feblend", "feBlend"),
        ("fecolormatrix", "feColorMatrix"), ("fecomponenttransfer", "feComponentTransfer"), ("fecomposite", "feComposite"),
        ("feconvolvematrix", "feConvolveMatrix"), ("fediffuselighting", "feDiffuseLighting"), ("fedisplacementmap", "feDisplacementMap"),
        ("fedistantlight", "feDistantLight"), ("fedropshadow", "feDropShadow"), ("feflood", "feFlood"), ("fefunca", "feFuncA"),
        ("fefuncb", "feFuncB"), ("fefuncg", "feFuncG"), ("fefuncr", "feFuncR"), ("fegaussianblur", "feGaussianBlur"), ("feimage", "feImage"),
        ("femerge", "feMerge"), ("femergenode", "feMergeNode"), ("femorphology", "feMorphology"), ("feoffset", "feOffset"),
        ("fepointlight", "fePointLight"), ("fespecularlighting", "feSpecularLighting"), ("fespotlight", "feSpotLight"), ("fetile", "feTile"),
        ("feturbulence", "feTurbulence"), ("foreignobject", "foreignObject"), ("glyphref", "glyphRef"), ("lineargradient", "linearGradient"),
        ("radialgradient", "radialGradient"), ("textpath", "textPath"),
    ];
    NAMES.iter().find(|(l, _)| *l == name).map_or_else(|| name.to_string(), |(_, s)| s.to_string())
}

/// A foreign element's attribute: its namespace, prefix and local name (SVG's camel case, MathML's definitionURL, the
/// xlink, xml and xmlns attributes).
fn adjust_foreign_attribute(ns: u8, name: &str) -> (u8, &'static str, String) {
    const SVG: &[(&str, &str)] = &[
        ("attributename", "attributeName"), ("attributetype", "attributeType"), ("basefrequency", "baseFrequency"), ("baseprofile", "baseProfile"),
        ("calcmode", "calcMode"), ("clippathunits", "clipPathUnits"), ("diffuseconstant", "diffuseConstant"), ("edgemode", "edgeMode"),
        ("filterunits", "filterUnits"), ("glyphref", "glyphRef"), ("gradienttransform", "gradientTransform"), ("gradientunits", "gradientUnits"),
        ("kernelmatrix", "kernelMatrix"), ("kernelunitlength", "kernelUnitLength"), ("keypoints", "keyPoints"), ("keysplines", "keySplines"),
        ("keytimes", "keyTimes"), ("lengthadjust", "lengthAdjust"), ("limitingconeangle", "limitingConeAngle"), ("markerheight", "markerHeight"),
        ("markerunits", "markerUnits"), ("markerwidth", "markerWidth"), ("maskcontentunits", "maskContentUnits"), ("maskunits", "maskUnits"),
        ("numoctaves", "numOctaves"), ("pathlength", "pathLength"), ("patterncontentunits", "patternContentUnits"), ("patterntransform", "patternTransform"),
        ("patternunits", "patternUnits"), ("pointsatx", "pointsAtX"), ("pointsaty", "pointsAtY"), ("pointsatz", "pointsAtZ"), ("preservealpha", "preserveAlpha"),
        ("preserveaspectratio", "preserveAspectRatio"), ("primitiveunits", "primitiveUnits"), ("refx", "refX"), ("refy", "refY"),
        ("repeatcount", "repeatCount"), ("repeatdur", "repeatDur"), ("requiredextensions", "requiredExtensions"), ("requiredfeatures", "requiredFeatures"),
        ("specularconstant", "specularConstant"), ("specularexponent", "specularExponent"), ("spreadmethod", "spreadMethod"), ("startoffset", "startOffset"),
        ("stddeviation", "stdDeviation"), ("stitchtiles", "stitchTiles"), ("surfacescale", "surfaceScale"), ("systemlanguage", "systemLanguage"),
        ("tablevalues", "tableValues"), ("targetx", "targetX"), ("targety", "targetY"), ("textlength", "textLength"), ("viewbox", "viewBox"),
        ("viewtarget", "viewTarget"), ("xchannelselector", "xChannelSelector"), ("ychannelselector", "yChannelSelector"), ("zoomandpan", "zoomAndPan"),
    ];
    match name {
        "xlink:actuate" | "xlink:arcrole" | "xlink:href" | "xlink:role" | "xlink:show" | "xlink:title" | "xlink:type" => {
            return (NS_XLINK, "xlink", name[6..].to_string());
        }
        "xml:lang" | "xml:space" => return (NS_XML, "xml", name[4..].to_string()),
        "xmlns" => return (NS_XMLNS, "", "xmlns".to_string()),
        "xmlns:xlink" => return (NS_XMLNS, "xmlns", "xlink".to_string()),
        _ => {}
    }
    if ns == NS_MATHML && name == "definitionurl" {
        return (NS_NONE, "", "definitionURL".to_string());
    }
    if ns == NS_SVG {
        if let Some((_, s)) = SVG.iter().find(|(l, _)| *l == name) {
            return (NS_NONE, "", s.to_string());
        }
    }
    (NS_NONE, "", name.to_string())
}

/// The document's mode from its doctype (HTML §13.2.6.4.1).
fn quirks_of(d: &Doctype) -> u8 {
    const QUIRKS_PREFIXES: &[&str] = &[
        "+//silmaril//dtd html pro v0r11 19970101//", "-//as//dtd html 3.0 aswedit + extensions//",
        "-//advasoft ltd//dtd html 3.0 aswedit + extensions//", "-//ietf//dtd html 2.0 level 1//", "-//ietf//dtd html 2.0 level 2//",
        "-//ietf//dtd html 2.0 strict level 1//", "-//ietf//dtd html 2.0 strict level 2//", "-//ietf//dtd html 2.0 strict//", "-//ietf//dtd html 2.0//",
        "-//ietf//dtd html 2.1e//", "-//ietf//dtd html 3.0//", "-//ietf//dtd html 3.2 final//", "-//ietf//dtd html 3.2//", "-//ietf//dtd html 3//",
        "-//ietf//dtd html level 0//", "-//ietf//dtd html level 1//", "-//ietf//dtd html level 2//", "-//ietf//dtd html level 3//",
        "-//ietf//dtd html strict level 0//", "-//ietf//dtd html strict level 1//", "-//ietf//dtd html strict level 2//",
        "-//ietf//dtd html strict level 3//", "-//ietf//dtd html strict//", "-//ietf//dtd html//", "-//metrius//dtd metrius presentational//",
        "-//microsoft//dtd internet explorer 2.0 html strict//", "-//microsoft//dtd internet explorer 2.0 html//",
        "-//microsoft//dtd internet explorer 2.0 tables//", "-//microsoft//dtd internet explorer 3.0 html strict//",
        "-//microsoft//dtd internet explorer 3.0 html//", "-//microsoft//dtd internet explorer 3.0 tables//",
        "-//netscape comm. corp.//dtd html//", "-//netscape comm. corp.//dtd strict html//", "-//o'reilly and associates//dtd html 2.0//",
        "-//o'reilly and associates//dtd html extended 1.0//", "-//o'reilly and associates//dtd html extended relaxed 1.0//",
        "-//sq//dtd html 2.0 hotmetal + extensions//", "-//softquad software//dtd hotmetal pro 6.0::19990601::extensions to html 4.0//",
        "-//softquad//dtd hotmetal pro 4.0::19971010::extensions to html 4.0//", "-//spyglass//dtd html 2.0 extended//",
        "-//sun microsystems corp.//dtd hotjava html//", "-//sun microsystems corp.//dtd hotjava strict html//",
        "-//w3c//dtd html 3 1995-03-24//", "-//w3c//dtd html 3.2 draft//", "-//w3c//dtd html 3.2 final//", "-//w3c//dtd html 3.2//",
        "-//w3c//dtd html 3.2s draft//", "-//w3c//dtd html 4.0 frameset//", "-//w3c//dtd html 4.0 transitional//",
        "-//w3c//dtd html experimental 19960712//", "-//w3c//dtd html experimental 970421//", "-//w3c//dtd w3 html//",
        "-//w3o//dtd w3 html 3.0//", "-//webtechs//dtd mozilla html 2.0//", "-//webtechs//dtd mozilla html//",
    ];
    if d.force_quirks || d.name.as_deref() != Some("html") {
        return QUIRKS;
    }
    let public = d.public.as_deref().map(|p| p.to_ascii_lowercase());
    let system = d.system.as_deref().map(|s| s.to_ascii_lowercase());
    if let Some(p) = &public {
        if p == "-//w3o//dtd w3 html strict 3.0//en//" || p == "-/w3c/dtd html 4.0 transitional/en" || p == "html" {
            return QUIRKS;
        }
        if QUIRKS_PREFIXES.iter().any(|q| p.starts_with(q)) {
            return QUIRKS;
        }
        let frameset_or_transitional = p.starts_with("-//w3c//dtd html 4.01 frameset//") || p.starts_with("-//w3c//dtd html 4.01 transitional//");
        if frameset_or_transitional && system.is_none() {
            return QUIRKS;
        }
        if p.starts_with("-//w3c//dtd xhtml 1.0 frameset//") || p.starts_with("-//w3c//dtd xhtml 1.0 transitional//") {
            return LIMITED_QUIRKS;
        }
        if frameset_or_transitional && system.is_some() {
            return LIMITED_QUIRKS;
        }
    }
    if system.as_deref() == Some("http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd") {
        return QUIRKS;
    }
    NO_QUIRKS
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
}
