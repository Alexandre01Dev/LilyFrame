//! HTML tree construction (HTML §13.2.6): every insertion mode, the adoption agency algorithm, foster parenting,
//! templates, foreign content, over the nodes of a sink (`Sink`). Where Chromium 152 does otherwise than the standard,
//! it is Chromium's way, said so there and checked by `tests/data/chromium.dat`, whose trees are Chromium's.

use crate::doctype::Mode as DocumentMode;
use crate::names::*;
use crate::stack::{Formatting, NONE, Open, Stack, alike};
use crate::tokenizer::{State, Tag, Token, is_space};
use crate::{Context, Sink};

/// The open elements past which an element or a comment is put beside the current one, under its parent, and text still
/// in it: Blink's `kMaximumHTMLParserDOMTreeDepth` (html_construction_site.cc). Nothing that walks the tree by recursion
/// can be overflowed by a page. (Chromium lets a tree go deeper in one way that is not done here: a `<tr>` whose
/// `<tbody>` is implied goes into it, not yet in the tree, so that tables in tables gain a level each without end.)
const MAX_DEPTH: usize = 512;

/// The work a page is given for what it does not write: the formatting elements opened again in a block
/// (`<p><b><i><u>…</p><p>` makes them all anew at each `<p>`), and the open elements placed again when one is taken
/// from their midst (a misnested `</b>`, up to eight times each). In the standard both are as many as the page has tags
/// times its depth: 10 MB would make billions of elements. A page has `FREE_WORK`, and `WORK_A_BYTE` for each byte of
/// its source; an element made again costs `MADE_AGAIN`, one placed again 1.
///
/// Past it the page is still read whole, but its misnesting is no longer mended: a formatting element closed by its
/// block is not opened again in the next, and a formatting end tag closes all that is open in its element. No page of
/// `tests/data`, of html5lib's suite or of the random fragments comes near it (`tests/bounds.rs`).
const FREE_WORK: u64 = 1 << 16;
const WORK_A_BYTE: u64 = 4;
const MADE_AGAIN: u64 = 16;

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
    InTemplate,
    AfterBody,
    InFrameset,
    AfterFrameset,
    AfterAfterBody,
    AfterAfterFrameset,
}

/// Where a parse is, but for its sink: what a parse that goes on across calls keeps between them.
pub(crate) struct Progress<N, V> {
    mode: Mode,
    original: Mode,
    templates: Vec<Mode>,
    open: Stack<N>,
    active: Formatting<N, V>,
    head: Option<N>,
    form: Option<N>,
    /// A fragment's context: its node, its name and what is known of it.
    context: Option<(N, Name, u32)>,
    frameset_ok: bool,
    foster: bool,
    table_text: String,
    skip_line_feed: bool,
    pub document_mode: DocumentMode,
    pub done: bool,
    /// Off for a document that runs no scripts, whose noscript is ordinary markup.
    scripting: bool,
    work: u64,
    /// The state the tokenizer goes on in after this token, when the tree says it.
    pub switch: Option<State>,
}

impl<N: Copy + Eq, V> Progress<N, V> {
    pub fn new(scripting: bool) -> Progress<N, V> {
        Progress {
            mode: Mode::Initial,
            original: Mode::Initial,
            templates: Vec::new(),
            open: Stack::new(),
            active: Formatting::new(),
            head: None,
            form: None,
            context: None,
            frameset_ok: true,
            foster: false,
            table_text: String::new(),
            skip_line_feed: false,
            document_mode: DocumentMode::NoQuirks,
            done: false,
            scripting,
            work: FREE_WORK,
            switch: None,
        }
    }

    /// More of the page's source is there: more work it may ask for.
    pub fn given(&mut self, bytes: usize) {
        self.work = self.work.saturating_add(bytes as u64 * WORK_A_BYTE);
    }

    /// The work left, for the tests to see that a page came nowhere near the end of it.
    pub fn work_left(&self) -> u64 {
        self.work
    }

    fn spend(&mut self, work: u64) -> bool {
        let enough = self.work >= work;
        self.work = self.work.saturating_sub(work);
        enough
    }

    /// What is known of the adjusted current node: a fragment's context while its root alone is open.
    #[inline]
    fn facts(&self) -> u32 {
        match self.context {
            Some((_, _, facts)) if self.open.len() == 1 => facts,
            _ => self.open.facts(),
        }
    }

    /// Whether a character is foreign content's, by the current node: what the tokenizer asks (Chromium 152 tells it
    /// after each token, so that a fragment's first token is never foreign, and an integration point is not).
    #[inline]
    pub fn in_foreign(&self) -> bool {
        let facts = self.facts();
        facts & FOREIGN != 0 && facts & (HTML_POINT | MATHML_TEXT_POINT) == 0
    }

    #[inline]
    pub fn in_text(&self) -> bool {
        self.mode == Mode::Text
    }

    fn pop(&mut self) -> Option<Open<N>> {
        let o = self.open.pop()?;
        if o.entry != NONE {
            self.active.closed(o.entry);
        }
        Some(o)
    }

    /// The elements from `at` (a place from 0) up closed.
    fn truncate(&mut self, at: usize) {
        while self.open.len() > at {
            self.pop();
        }
    }

    /// The HTML elements closed up to the last `name`, it too.
    fn pop_until(&mut self, name: Name) {
        let at = self.open.last(name);
        if at > 0 {
            self.truncate(at - 1);
        }
    }

    fn has(&self, name: Name, kind: usize) -> bool {
        self.open.has(name, kind)
    }

    fn implied_end_tags(&mut self, but: Option<Name>) {
        while self.open.facts() & IMPLIED != 0 && self.open.top().map(|o| o.name) != but {
            self.pop();
        }
    }

    fn close_p(&mut self) {
        if self.has(P, IN_BUTTON) {
            self.implied_end_tags(Some(P));
            self.pop_until(P);
        }
    }

    /// The elements closed down to the nearest of a table's, a template or the html element.
    fn clear_to(&mut self, names: &[Name]) {
        while let Some(o) = self.open.top() {
            if o.facts & IS_HTML != 0 && (names.contains(&o.name) || matches!(o.name, TEMPLATE | HTML)) {
                break;
            }
            self.pop();
        }
    }

    fn push(&mut self, node: N, name: Name, facts: u32, entry: u32) {
        if entry != NONE
            && let Some(e) = self.active.entry_mut(entry)
        {
            e.at = self.open.len() as u32;
        }
        self.open.push(node, name, facts, entry);
    }

    /// Takes the element at `at` out of the stack, those above it staying. False past the page's work: nothing is done.
    fn take(&mut self, at: usize) -> bool {
        if at + 1 == self.open.len() {
            self.pop();
            return true;
        }
        if !self.spend((self.open.len() - at) as u64) {
            return false;
        }
        for (i, o) in self.open.split_off(at).into_iter().enumerate() {
            if i == 0 {
                if o.entry != NONE {
                    self.active.closed(o.entry);
                }
            } else {
                self.push(o.node, o.name, o.facts, o.entry);
            }
        }
        true
    }

    fn clear_to_marker(&mut self) {
        let open = &mut self.open;
        self.active.clear_to_marker(|at| open.entry_of(at as usize, NONE));
    }

    fn give_up_entry(&mut self, place: usize) {
        if let Some(e) = self.active.remove(place) {
            self.open.entry_of(e.at as usize, NONE);
        }
    }

    /// "Reset the insertion mode appropriately".
    fn reset_mode(&mut self) {
        let at = self.open.limit(IN_MODE);
        let last = at == 0;
        let (name, facts) = match (self.context, self.open.get(at)) {
            (Some((_, name, facts)), _) if last => (name, facts),
            (_, Some(o)) => (o.name, o.facts),
            _ => (HTML, IS_HTML),
        };
        self.mode = match name {
            _ if facts & IS_HTML == 0 => Mode::InBody,
            TD | TH if !last => Mode::InCell,
            TR => Mode::InRow,
            TBODY | THEAD | TFOOT => Mode::InTableBody,
            CAPTION => Mode::InCaption,
            COLGROUP => Mode::InColumnGroup,
            TABLE => Mode::InTable,
            TEMPLATE => self.templates.last().copied().unwrap_or(Mode::InTemplate),
            HEAD if !last => Mode::InHead,
            FRAMESET => Mode::InFrameset,
            HTML => match self.head {
                None => Mode::BeforeHead,
                Some(_) => Mode::AfterHead,
            },
            _ => Mode::InBody,
        };
    }

    /// The fragment parsing algorithm's start: the root the context stands for, the mode, the form around it.
    pub fn enter(&mut self, root: N, context: &Context<N>, name: Name) {
        let facts = match context.namespace {
            Namespace::Html => html_facts(name),
            namespace => {
                // (An element made with another case than the parser's, by script, is no integration point.)
                let exact = match namespace {
                    Namespace::Svg => crate::foreign::svg_tag_name(KNOWN.get(name.0 as usize).copied().unwrap_or("")) == context.name,
                    _ => KNOWN.get(name.0 as usize).copied() == Some(context.name),
                };
                foreign_facts(namespace, if exact { name } else { G }, context.html_encoding)
            }
        };
        self.context = Some((context.node, name, facts));
        self.form = context.form;
        self.push(root, HTML, html_facts(HTML), NONE);
        if name == TEMPLATE && facts & IS_HTML != 0 {
            self.templates.push(Mode::InTemplate);
        }
        self.reset_mode();
    }
}

pub(crate) struct Builder<S: Sink> {
    pub p: Progress<S::Node, S::Saved>,
    pub sink: S,
}

/// Where a node goes: its parent, and the node it goes before (None: at the end).
type Place<S> = (<S as Sink>::Node, Option<<S as Sink>::Node>);

fn blank(text: &str) -> bool {
    text.bytes().all(is_space)
}

/// The white space a text starts with, and the rest.
fn split_space(text: &str) -> (&str, &str) {
    text.split_at(text.bytes().position(|b| !is_space(b)).unwrap_or(text.len()))
}

/// The white space of a text, wherever it is in it: all a frameset takes.
fn spaces(text: &str) -> std::borrow::Cow<'_, str> {
    if blank(text) { text.into() } else { text.chars().filter(|&c| c.is_ascii() && is_space(c as u8)).collect::<String>().into() }
}

fn hidden(tag: &Tag) -> bool {
    tag.attribute("type").is_some_and(|t| t.eq_ignore_ascii_case("hidden"))
}

impl<S: Sink> Builder<S> {
    pub fn token(&mut self, token: Token) {
        let mut token = token;
        if self.p.skip_line_feed {
            self.p.skip_line_feed = false;
            if let Token::Text(text) = token
                && let Some(rest) = text.strip_prefix('\n')
            {
                if rest.is_empty() {
                    return;
                }
                token = Token::Text(rest);
            }
        }
        let facts = self.p.facts();
        if facts & FOREIGN != 0 && Self::is_foreign(facts, &token) {
            self.foreign(token, facts);
        } else {
            self.process(token);
        }
    }

    /// Whether a token in a foreign element is read by foreign content's rules (the "tree construction dispatcher").
    fn is_foreign(facts: u32, token: &Token) -> bool {
        match token {
            Token::Eof => false,
            Token::Text(_) => facts & (HTML_POINT | MATHML_TEXT_POINT) == 0,
            Token::Start(t) => {
                facts & HTML_POINT == 0
                    && (facts & MATHML_TEXT_POINT == 0 || matches!(t.name, MGLYPH | MALIGNMARK))
                    // (An annotation-xml, whatever its encoding, is the one MathML element that stops a scope and is no text point.)
                    && !(t.name == SVG && facts & IS_MATHML != 0 && facts & (1 << IN_SCOPE) != 0)
            }
            _ => true,
        }
    }

    // ---- Inserting. ----

    /// "The appropriate place for inserting a node", in `target` or the current node.
    fn place(&mut self, target: Option<&Open<S::Node>>) -> Option<Place<S>> {
        let target = *target.or(self.p.open.top())?;
        let mut parent = target.node;
        let mut before = None;
        let mut template = target.name == TEMPLATE && target.facts & IS_HTML != 0;
        if self.p.foster && target.facts & FOSTERS != 0 {
            let (last_template, last_table) = (self.p.open.last(TEMPLATE), self.p.open.last(TABLE));
            if last_template > last_table {
                parent = self.p.open.get(last_template - 1)?.node;
                template = true;
            } else if last_table == 0 {
                parent = self.p.open.get(0)?.node;
            } else {
                let table = self.p.open.get(last_table - 1)?.node;
                match self.sink.parent(table) {
                    Some(p) => (parent, before) = (p, Some(table)),
                    None => {
                        let under = self.p.open.get(last_table.checked_sub(2)?)?;
                        (parent, template) = (under.node, under.name == TEMPLATE && under.facts & IS_HTML != 0);
                    }
                }
            }
        }
        if template {
            parent = self.sink.template_contents(parent);
        }
        Some((parent, before))
    }

    /// The place of a new element (or of a comment, whose name HTML stands for), past the depth beside the current one.
    #[inline]
    fn new_place(&mut self, name: Name) -> Option<Place<S>> {
        // (Chromium 152 opens a template before it is put in the tree: it counts itself.)
        if self.p.open.len() >= MAX_DEPTH && self.p.open.len() + usize::from(name == TEMPLATE) > MAX_DEPTH {
            let top = *self.p.open.top()?;
            if !(self.p.foster && top.facts & FOSTERS != 0)
                && let Some(parent) = self.sink.parent(top.node)
            {
                return Some((parent, None));
            }
        }
        self.place(None)
    }

    /// A new element for a tag, in its place, not opened.
    #[inline]
    fn add(&mut self, tag: &Tag, namespace: Namespace) -> Option<S::Node> {
        let (parent, before) = self.new_place(tag.name)?;
        let node = self.sink.create_element(namespace, tag);
        self.sink.insert(node, parent, before);
        Some(node)
    }

    fn insert(&mut self, tag: &Tag) -> Option<S::Node> {
        self.insert_noted(tag, html_facts(tag.name), NONE)
    }

    #[inline]
    fn insert_noted(&mut self, tag: &Tag, facts: u32, entry: u32) -> Option<S::Node> {
        let node = self.add(tag, Namespace::Html)?;
        self.p.push(node, tag.name, facts, entry);
        Some(node)
    }

    fn insert_implied(&mut self, name: Name) -> Option<S::Node> {
        self.insert(&Tag::implied(name))
    }

    fn insert_foreign(&mut self, tag: &Tag, namespace: Namespace) -> Option<S::Node> {
        let node = self.add(tag, namespace)?;
        if !tag.self_closing {
            let encoded = tag.name == ANNOTATION_XML
                && tag.attribute("encoding").is_some_and(|e| e.eq_ignore_ascii_case("text/html") || e.eq_ignore_ascii_case("application/xhtml+xml"));
            self.p.push(node, tag.name, foreign_facts(namespace, tag.name, encoded), NONE);
        }
        Some(node)
    }

    fn insert_text(&mut self, text: &str) {
        if !text.is_empty()
            && let Some((parent, before)) = self.place(None)
        {
            self.sink.insert_text(text, parent, before);
        }
    }

    /// A comment or a processing instruction, at the end of `parent` or in the current place.
    fn insert_note(&mut self, token: Token, parent: Option<S::Node>) {
        let Some((parent, before)) = parent.map(|p| (p, None)).or_else(|| self.new_place(HTML)) else { return };
        let node = match token {
            Token::Comment(text) => self.sink.create_comment(text),
            Token::Instruction(target, data) => self.sink.create_instruction(target, data),
            _ => None,
        };
        if let Some(node) = node {
            self.sink.insert(node, parent, before);
        }
    }

    // ---- Active formatting elements. ----

    fn insert_formatting(&mut self, tag: &Tag) {
        let Some(node) = self.insert(tag) else { return };
        let at = self.p.open.len() - 1;
        let alike = (tag.name != A).then(|| alike(tag));
        let made_of = self.sink.save(tag);
        let (entry, out) = self.p.active.push(node, tag.name, at, alike, made_of);
        self.p.open.entry_of(at, entry);
        if let Some(out) = out {
            self.p.open.entry_of(out as usize, NONE);
        }
    }

    #[inline]
    fn reconstruct(&mut self) {
        if self.p.active.has_closed() {
            self.reconstruct_closed();
        }
    }

    #[cold]
    fn reconstruct_closed(&mut self) {
        let mut at = self.p.active.first_closed();
        while let Some(entry) = self.p.active.at(at) {
            if !self.p.spend(MADE_AGAIN) {
                self.p.active.give_up(at);
                return;
            }
            let Some((parent, before)) = self.new_place(HTML) else { return };
            let Some(e) = self.p.active.entry_mut(entry) else { return };
            let (node, name) = (self.sink.create_again(e.node, &e.made_of), e.name);
            e.node = node;
            self.sink.insert(node, parent, before);
            self.p.push(node, name, html_facts(name), entry);
            at += 1;
        }
    }

    /// The adoption agency algorithm; false when the "any other end tag" steps must run instead.
    fn adoption_agency(&mut self, subject: Name) -> bool {
        if self.p.open.is_top(subject) && self.p.open.top().is_some_and(|o| o.entry == NONE) {
            self.p.pop();
            return true;
        }
        for _ in 0..8 {
            let Some((place, entry)) = self.p.active.last_of(subject) else { return false };
            let Some(at) = self.p.active.entry(entry).map(|e| e.at) else { return true };
            if at == NONE {
                self.p.give_up_entry(place);
                return true;
            }
            let at = at as usize;
            if at < self.p.open.limit(IN_SCOPE) {
                return true;
            }
            // No special element above it: there is no furthest block. (Past the page's work, taken as if there was none.)
            if self.p.open.limit(IN_SPECIAL) <= at || !self.p.spend((self.p.open.len() - at) as u64) {
                self.p.give_up_entry(place);
                self.p.truncate(at);
                return true;
            }
            // Past the depth, the blocks opened in it are beside it: it closes, they stay open. (Chromium 152 goes on as above
            // and makes a tree as deep as the page is long: 1,202 levels for 600 `<b><i><div></b>`.)
            if at >= MAX_DEPTH {
                self.p.give_up_entry(place);
                self.p.take(at);
                return true;
            }
            if self.adopt(at, place, entry).is_none() {
                return true;
            }
        }
        true
    }

    /// The formatting element at `at` of the stack, `place` of the list, with a special element above it (its furthest
    /// block, the lowest of them): the steps of the algorithm from "let common ancestor be…".
    fn adopt(&mut self, at: usize, place: usize, entry: u32) -> Option<()> {
        // (No table, no template is above it: they end its scope. Foster parenting sees the same without them.)
        let mut above = self.p.open.split_off(at);
        let furthest = above.iter().position(|o| o.facts >> IN_SPECIAL & 1 != 0)?;
        let block = above[furthest].node;
        let mut bookmark = place;
        let mut last = block;
        let mut kept = Vec::with_capacity(above.len());
        for inner in 1..furthest {
            let mut o = above[furthest - inner];
            if o.entry != NONE && inner > 3 {
                if let Some(gone) = self.p.active.place_of(o.entry) {
                    self.p.active.remove(gone);
                    bookmark -= usize::from(gone < bookmark);
                }
                o.entry = NONE;
            }
            if o.entry == NONE {
                continue;
            }
            let Some(after) = self.p.active.place_of(o.entry).map(|p| p + 1) else { continue };
            let Some(e) = self.p.active.entry_mut(o.entry) else { continue };
            let again = self.sink.create_again(e.node, &e.made_of);
            e.node = again;
            o.node = again;
            if last == block {
                bookmark = after;
            }
            self.sink.insert(last, again, None);
            last = again;
            kept.push(o);
        }
        let ancestor = *self.p.open.top()?;
        let (parent, before) = self.place(Some(&ancestor))?;
        self.sink.insert(last, parent, before);
        let e = self.p.active.entry_mut(entry)?;
        let again = self.sink.create_again(e.node, &e.made_of);
        e.node = again;
        self.sink.move_children(block, again);
        self.sink.insert(again, block, None);
        // Its entry moved to the bookmark, once out of its place; it is open right above the furthest block.
        let from = self.p.active.place_of(entry)?;
        self.p.active.reorder(from, bookmark - usize::from(bookmark > from));
        let subject = above[0];
        for o in kept.into_iter().rev() {
            self.p.push(o.node, o.name, o.facts, o.entry);
        }
        for (i, o) in above.drain(furthest..).enumerate() {
            self.p.push(o.node, o.name, o.facts, o.entry);
            if i == 0 {
                self.p.push(again, subject.name, subject.facts, entry);
            }
        }
        Some(())
    }

    fn formatting_end_tag(&mut self, name: Name) {
        if !self.adoption_agency(name) {
            self.any_other_end_tag(name);
        }
    }

    fn any_other_end_tag(&mut self, name: Name) {
        let at = self.p.open.last(name);
        // (Itself special, it is its own limit.)
        if at > self.p.open.limit(IN_SPECIAL) {
            self.p.implied_end_tags(Some(name));
            self.p.truncate(at - 1);
        }
    }

    // ---- The insertion modes. ----

    fn process(&mut self, token: Token) {
        match self.p.mode {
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
            Mode::InTemplate => self.in_template(token),
            Mode::AfterBody => self.after_body(token),
            Mode::InFrameset => self.in_frameset(token),
            Mode::AfterFrameset => self.after_frameset(token),
            Mode::AfterAfterBody => self.after_after_body(token),
            Mode::AfterAfterFrameset => self.after_after_frameset(token),
        }
    }

    fn reprocess(&mut self, mode: Mode, token: Token) {
        self.p.mode = mode;
        self.process(token);
    }

    fn initial(&mut self, token: Token) {
        match token {
            Token::Text(text) => {
                let (_, rest) = split_space(text);
                if !rest.is_empty() {
                    self.p.document_mode = DocumentMode::Quirks;
                    self.reprocess(Mode::BeforeHtml, Token::Text(rest));
                }
            }
            Token::Comment(_) | Token::Instruction(..) => {
                let document = self.sink.document();
                self.insert_note(token, Some(document));
            }
            Token::Doctype(doctype) => {
                self.p.document_mode = doctype.mode();
                self.sink.doctype(doctype);
                self.p.mode = Mode::BeforeHtml;
            }
            _ => {
                self.p.document_mode = DocumentMode::Quirks;
                self.reprocess(Mode::BeforeHtml, token);
            }
        }
    }

    fn open_html(&mut self, tag: &Tag) {
        let document = self.sink.document();
        let node = self.sink.create_element(Namespace::Html, tag);
        self.sink.insert(node, document, None);
        self.p.push(node, HTML, html_facts(HTML), NONE);
        self.p.mode = Mode::BeforeHead;
    }

    fn before_html(&mut self, token: Token) {
        match token {
            Token::Doctype(_) => {}
            Token::Comment(_) | Token::Instruction(..) => {
                let document = self.sink.document();
                self.insert_note(token, Some(document));
            }
            Token::Start(t) if t.name == HTML => self.open_html(t),
            Token::End(t) if !matches!(t.name, HEAD | BODY | HTML | BR) => {}
            Token::Text(text) => {
                let (_, rest) = split_space(text);
                if !rest.is_empty() {
                    self.open_html(&Tag::implied(HTML));
                    self.process(Token::Text(rest));
                }
            }
            _ => {
                self.open_html(&Tag::implied(HTML));
                self.process(token);
            }
        }
    }

    fn before_head(&mut self, token: Token) {
        match token {
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token, None),
            Token::Doctype(_) => {}
            Token::Start(t) if t.name == HTML => self.in_body(token),
            Token::Start(t) if t.name == HEAD => {
                self.p.head = self.insert(t);
                self.p.mode = Mode::InHead;
            }
            Token::End(t) if !matches!(t.name, HEAD | BODY | HTML | BR) => {}
            _ => {
                let token = match token {
                    Token::Text(text) => {
                        let (_, rest) = split_space(text);
                        if rest.is_empty() {
                            return;
                        }
                        Token::Text(rest)
                    }
                    other => other,
                };
                self.p.head = self.insert_implied(HEAD);
                self.reprocess(Mode::InHead, token);
            }
        }
    }

    fn in_head(&mut self, token: Token) {
        match token {
            Token::Text(text) => {
                let (space, rest) = split_space(text);
                self.insert_text(space);
                if !rest.is_empty() {
                    self.p.pop();
                    self.reprocess(Mode::AfterHead, Token::Text(rest));
                }
            }
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token, None),
            Token::Doctype(_) => {}
            Token::Start(t) => match t.name {
                HTML => self.in_body(token),
                BASE | BASEFONT | BGSOUND | LINK | META => {
                    self.add(t, Namespace::Html);
                }
                TITLE => self.text_element(t, State::Rcdata),
                NOSCRIPT if !self.p.scripting => {
                    self.insert(t);
                    self.p.mode = Mode::InHeadNoscript;
                }
                NOSCRIPT | NOFRAMES | STYLE => self.text_element(t, State::Rawtext),
                SCRIPT => self.text_element(t, State::Script),
                TEMPLATE => {
                    let host = if self.p.open.len() >= 2 { self.p.open.top().filter(|o| o.facts & IS_HTML != 0) } else { None };
                    let declared = match host.map(|o| o.node) {
                        Some(host) => self.sink.declarative_shadow(host, t),
                        None => None,
                    };
                    match declared {
                        Some(template) => self.p.push(template, TEMPLATE, html_facts(TEMPLATE), NONE),
                        None => {
                            self.insert(t);
                        }
                    }
                    self.p.active.mark();
                    self.p.frameset_ok = false;
                    self.p.mode = Mode::InTemplate;
                    self.p.templates.push(Mode::InTemplate);
                }
                HEAD => {}
                _ => {
                    self.p.pop();
                    self.reprocess(Mode::AfterHead, token);
                }
            },
            Token::End(t) => match t.name {
                HEAD => {
                    self.p.pop();
                    self.p.mode = Mode::AfterHead;
                }
                TEMPLATE => {
                    if self.p.open.last(TEMPLATE) > 0 {
                        self.close_template();
                    }
                }
                BODY | HTML | BR => {
                    self.p.pop();
                    self.reprocess(Mode::AfterHead, token);
                }
                _ => {}
            },
            Token::Eof => {
                self.p.pop();
                self.reprocess(Mode::AfterHead, token);
            }
        }
    }

    fn close_template(&mut self) {
        // ("Generate all implied end tags thoroughly", then pop up to it: it closes all that is in it either way.)
        self.p.pop_until(TEMPLATE);
        self.p.clear_to_marker();
        self.p.templates.pop();
        self.p.reset_mode();
    }

    fn in_head_noscript(&mut self, token: Token) {
        match token {
            Token::Doctype(_) => {}
            Token::Comment(_) | Token::Instruction(..) => self.in_head(token),
            Token::Start(t) => match t.name {
                HTML => self.in_body(token),
                BASEFONT | BGSOUND | LINK | META | NOFRAMES | STYLE => self.in_head(token),
                NOSCRIPT => {}
                // (A <head> too, which the standard ignores here: Chromium 152 leaves the noscript at it.)
                _ => self.leave_noscript(token),
            },
            Token::End(t) => match t.name {
                NOSCRIPT => {
                    self.p.pop();
                    self.p.mode = Mode::InHead;
                }
                BR => self.leave_noscript(token),
                _ => {}
            },
            Token::Text(text) => {
                let (space, rest) = split_space(text);
                self.insert_text(space);
                if !rest.is_empty() {
                    self.leave_noscript(Token::Text(rest));
                }
            }
            Token::Eof => self.leave_noscript(token),
        }
    }

    fn leave_noscript(&mut self, token: Token) {
        self.p.pop();
        self.reprocess(Mode::InHead, token);
    }

    fn after_head(&mut self, token: Token) {
        match token {
            Token::Text(text) => {
                let (space, rest) = split_space(text);
                self.insert_text(space);
                if !rest.is_empty() {
                    self.implied_body(Token::Text(rest));
                }
            }
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token, None),
            Token::Doctype(_) => {}
            Token::Start(t) => match t.name {
                HTML => self.in_body(token),
                BODY => {
                    self.insert(t);
                    self.p.frameset_ok = false;
                    self.p.mode = Mode::InBody;
                }
                FRAMESET => {
                    self.insert(t);
                    self.p.mode = Mode::InFrameset;
                }
                BASE | BASEFONT | BGSOUND | LINK | META | NOFRAMES | SCRIPT | STYLE | TEMPLATE | TITLE => {
                    let Some(head) = self.p.head else { return };
                    let at = self.p.open.len();
                    self.p.push(head, HEAD, html_facts(HEAD), NONE);
                    self.in_head(token);
                    self.p.take(at);
                }
                HEAD => {}
                _ => {
                    self.implied_body(token);
                }
            },
            Token::End(t) => match t.name {
                TEMPLATE => self.in_head(token),
                BODY | HTML | BR => {
                    self.implied_body(token);
                }
                _ => {}
            },
            Token::Eof => {
                self.implied_body(token);
            }
        }
    }

    fn implied_body(&mut self, token: Token) {
        self.insert_implied(BODY);
        // (Chromium 152: a template in the head no longer forbids a frameset.)
        self.p.frameset_ok = true;
        self.reprocess(Mode::InBody, token);
    }

    /// An element whose content is text up to its end tag.
    fn text_element(&mut self, tag: &Tag, state: State) {
        self.insert(tag);
        self.p.switch = Some(state);
        self.p.original = self.p.mode;
        self.p.mode = Mode::Text;
    }

    fn text(&mut self, token: Token) {
        match token {
            Token::Text(text) => self.insert_text(text),
            Token::Eof => {
                self.close_text();
                self.reprocess(self.p.original, token);
            }
            Token::End(t) => {
                let closed = self.close_text();
                self.p.mode = self.p.original;
                if t.name == SCRIPT
                    && let Some(script) = closed
                {
                    self.sink.script_ended(script);
                }
            }
            _ => {}
        }
    }

    fn close_text(&mut self) -> Option<S::Node> {
        let node = self.p.pop()?.node;
        self.sink.text_ended(node);
        Some(node)
    }

    fn in_body(&mut self, token: Token) {
        match token {
            Token::Text(text) => {
                self.reconstruct();
                self.insert_text(text);
                self.note_text(text);
            }
            Token::Start(t) => self.in_body_start(t),
            Token::End(t) => self.in_body_end(t),
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token, None),
            Token::Doctype(_) => {}
            Token::Eof => {
                if self.p.templates.is_empty() {
                    self.p.done = true;
                } else {
                    self.in_template(token);
                }
            }
        }
    }

    fn in_body_start(&mut self, t: &Tag) {
        match t.name {
            // The most of a page's first: what has no rule of its own.
            SPAN | SUP | SUB | IMG | BR | AREA | EMBED | KEYGEN | WBR => {
                self.reconstruct();
                if matches!(t.name, SPAN | SUP | SUB) {
                    self.insert(t);
                } else {
                    self.add(t, Namespace::Html);
                    self.p.frameset_ok = false;
                }
            }
            HTML => {
                if self.p.open.last(TEMPLATE) == 0
                    && let Some(html) = self.p.open.get(0)
                {
                    self.sink.add_missing_attributes(html.node, t);
                }
            }
            BASE | BASEFONT | BGSOUND | LINK | META | NOFRAMES | SCRIPT | STYLE | TEMPLATE | TITLE => self.in_head(Token::Start(t)),
            BODY => {
                if let Some(body) = self.body()
                    && self.p.open.last(TEMPLATE) == 0
                {
                    self.p.frameset_ok = false;
                    self.sink.add_missing_attributes(body, t);
                }
            }
            FRAMESET => {
                if self.p.frameset_ok
                    && let Some(body) = self.body()
                {
                    self.sink.remove(body);
                    self.p.truncate(1);
                    self.insert(t);
                    self.p.mode = Mode::InFrameset;
                }
            }
            ADDRESS | ARTICLE | ASIDE | BLOCKQUOTE | CENTER | DETAILS | DIALOG | DIR | DIV | DL | FIELDSET | FIGCAPTION | FIGURE | FOOTER
            | HEADER | HGROUP | MAIN | MENU | NAV | OL | P | SEARCH | SECTION | SUMMARY | UL => {
                self.p.close_p();
                self.insert(t);
            }
            H1 | H2 | H3 | H4 | H5 | H6 => {
                self.p.close_p();
                if self.p.open.facts() & HEADING != 0 {
                    self.p.pop();
                }
                self.insert(t);
            }
            PRE | LISTING => {
                self.p.close_p();
                self.insert(t);
                self.p.skip_line_feed = true;
                self.p.frameset_ok = false;
            }
            FORM => {
                let in_template = self.p.open.last(TEMPLATE) > 0;
                if self.p.form.is_some() && !in_template {
                    return;
                }
                self.p.close_p();
                let form = self.insert(t);
                if !in_template {
                    self.p.form = form;
                }
            }
            LI | DD | DT => {
                self.p.frameset_ok = false;
                let open = if t.name == LI { self.p.open.last(LI) } else { self.p.open.last(DD).max(self.p.open.last(DT)) };
                if open > self.p.open.limit(IN_ITEM)
                    && let Some(name) = self.p.open.get(open - 1).map(|o| o.name)
                {
                    self.p.implied_end_tags(Some(name));
                    self.p.truncate(open - 1);
                }
                self.p.close_p();
                self.insert(t);
            }
            PLAINTEXT => {
                self.p.close_p();
                self.insert(t);
                self.p.switch = Some(State::Plaintext);
            }
            BUTTON => {
                if self.p.has(BUTTON, IN_SCOPE) {
                    self.p.implied_end_tags(None);
                    self.p.pop_until(BUTTON);
                }
                self.reconstruct();
                self.insert(t);
                self.p.frameset_ok = false;
            }
            A => {
                if let Some((_, entry)) = self.p.active.last_of(A) {
                    let node = self.p.active.entry(entry).map(|e| e.node);
                    self.formatting_end_tag(A);
                    // The algorithm may leave it: out of the list and of the stack, then.
                    if let Some(place) = self.p.active.place_of(entry)
                        && self.p.active.entry(entry).map(|e| e.node) == node
                    {
                        self.p.give_up_entry(place);
                    }
                    if let Some(at) = node.and_then(|node| self.p.open.find(node, A)) {
                        self.p.take(at);
                    }
                }
                self.reconstruct();
                self.insert_formatting(t);
            }
            B | BIG | CODE | EM | FONT | I | S | SMALL | STRIKE | STRONG | TT | U => {
                self.reconstruct();
                self.insert_formatting(t);
            }
            NOBR => {
                self.reconstruct();
                if self.p.has(NOBR, IN_SCOPE) {
                    self.formatting_end_tag(NOBR);
                    self.reconstruct();
                }
                self.insert_formatting(t);
            }
            APPLET | MARQUEE | OBJECT => {
                self.reconstruct();
                self.insert(t);
                self.p.active.mark();
                self.p.frameset_ok = false;
            }
            TABLE => {
                if self.p.document_mode != DocumentMode::Quirks {
                    self.p.close_p();
                }
                self.insert(t);
                self.p.frameset_ok = false;
                self.p.mode = Mode::InTable;
            }
            INPUT => {
                // (A fragment's context is no open element: in a select's, the input stays, Chromium 152.)
                if self.p.has(SELECT, IN_SCOPE) {
                    self.p.pop_until(SELECT);
                }
                self.reconstruct();
                self.add(t, Namespace::Html);
                if !hidden(t) {
                    self.p.frameset_ok = false;
                }
            }
            PARAM | SOURCE | TRACK => {
                self.add(t, Namespace::Html);
            }
            HR => {
                self.p.close_p();
                if self.p.has(SELECT, IN_SCOPE) {
                    self.p.implied_end_tags(None);
                }
                self.add(t, Namespace::Html);
                self.p.frameset_ok = false;
            }
            IMAGE => self.in_body_start(&t.renamed(IMG)),
            // (Chromium 152 leaves it in a select, which the standard closes.)
            TEXTAREA => {
                self.text_element(t, State::Rcdata);
                self.p.skip_line_feed = true;
                self.p.frameset_ok = false;
            }
            XMP => {
                self.p.close_p();
                self.reconstruct();
                self.p.frameset_ok = false;
                self.text_element(t, State::Rawtext);
            }
            IFRAME => {
                self.p.frameset_ok = false;
                self.text_element(t, State::Rawtext);
            }
            NOSCRIPT if !self.p.scripting => {
                self.reconstruct();
                self.insert(t);
            }
            NOEMBED | NOSCRIPT => self.text_element(t, State::Rawtext),
            SELECT => {
                // The customizable select: its content is parsed "in body", and a select in a select closes it.
                if self.p.context.is_some_and(|(_, name, facts)| name == SELECT && facts & IS_HTML != 0) {
                    return;
                }
                if self.p.has(SELECT, IN_SCOPE) {
                    self.p.pop_until(SELECT);
                    return;
                }
                self.reconstruct();
                self.insert(t);
                self.p.frameset_ok = false;
            }
            OPTION | OPTGROUP => {
                if self.p.has(SELECT, IN_SCOPE) {
                    self.p.implied_end_tags((t.name == OPTION).then_some(OPTGROUP));
                } else if self.p.open.is_top(OPTION) {
                    self.p.pop();
                }
                self.reconstruct();
                self.insert(t);
            }
            RB | RTC | RP | RT => {
                if self.p.has(RUBY, IN_SCOPE) {
                    self.p.implied_end_tags(matches!(t.name, RP | RT).then_some(RTC));
                }
                self.insert(t);
            }
            MATH | SVG => {
                self.reconstruct();
                self.insert_foreign(t, if t.name == MATH { Namespace::MathMl } else { Namespace::Svg });
            }
            CAPTION | COL | COLGROUP | FRAME | HEAD | TBODY | TD | TFOOT | TH | THEAD | TR => {}
            _ => {
                self.reconstruct();
                self.insert(t);
            }
        }
    }

    /// Text a page shows: it has a body from then on. (U+FFFD, what a NUL was, is none in Chromium 152.)
    #[inline]
    fn note_text(&mut self, text: &str) {
        if self.p.frameset_ok && !text.chars().all(|c| c == '\u{fffd}' || c.is_ascii() && is_space(c as u8)) {
            self.p.frameset_ok = false;
        }
    }

    /// The body, when it is the second open element.
    fn body(&self) -> Option<S::Node> {
        self.p.open.get(1).filter(|o| o.name == BODY && o.facts & IS_HTML != 0).map(|o| o.node)
    }

    fn in_body_end(&mut self, t: &Tag) {
        let name = t.name;
        match name {
            TEMPLATE => self.in_head(Token::End(t)),
            BODY | HTML => {
                if self.p.has(BODY, IN_SCOPE) {
                    self.p.mode = Mode::AfterBody;
                    if name == HTML {
                        self.after_body(Token::End(t));
                    }
                }
            }
            ADDRESS | ARTICLE | ASIDE | BLOCKQUOTE | BUTTON | CENTER | DETAILS | DIALOG | DIR | DIV | DL | FIELDSET | FIGCAPTION | FIGURE
            | FOOTER | HEADER | HGROUP | LISTING | MAIN | MENU | NAV | OL | PRE | SEARCH | SECTION | SUMMARY | UL => {
                if self.p.has(name, IN_SCOPE) {
                    self.p.pop_until(name);
                }
            }
            FORM => {
                if self.p.open.last(TEMPLATE) == 0 {
                    let Some(at) = self.p.form.take().and_then(|form| self.p.open.find(form, FORM)) else { return };
                    if at < self.p.open.limit(IN_SCOPE) {
                        return;
                    }
                    self.p.implied_end_tags(None);
                    if !self.p.take(at) {
                        self.p.truncate(at);
                    }
                }
                // (Chromium 152: the tag is then read as any other's, in a template that alone. So a form left open around
                // this one, its own end tag ignored inside an <object>, is closed with it.)
                self.any_other_end_tag(FORM);
            }
            P => {
                if !self.p.has(P, IN_BUTTON) {
                    self.insert_implied(P);
                }
                self.p.close_p();
            }
            LI => {
                if self.p.has(LI, IN_LIST) {
                    self.p.pop_until(LI);
                }
            }
            DD | DT => {
                if self.p.has(name, IN_SCOPE) {
                    self.p.pop_until(name);
                }
            }
            H1 | H2 | H3 | H4 | H5 | H6 => {
                let last = [H1, H2, H3, H4, H5, H6].into_iter().map(|h| self.p.open.last(h)).max().unwrap_or(0);
                if last > self.p.open.limit(IN_SCOPE) {
                    self.p.truncate(last - 1);
                }
            }
            A | B | BIG | CODE | EM | FONT | I | NOBR | S | SMALL | STRIKE | STRONG | TT | U => self.formatting_end_tag(name),
            APPLET | MARQUEE | OBJECT => {
                if self.p.has(name, IN_SCOPE) {
                    self.p.pop_until(name);
                    self.p.clear_to_marker();
                }
            }
            BR => self.in_body_start(&Tag::implied(BR)),
            SELECT => {
                if self.p.has(SELECT, IN_SCOPE) {
                    self.p.pop_until(SELECT);
                }
            }
            _ => self.any_other_end_tag(name),
        }
    }

    fn in_table(&mut self, token: Token) {
        match token {
            Token::Text(_) if self.p.open.facts() & FOSTERS != 0 => {
                self.p.table_text.clear();
                self.p.original = self.p.mode;
                self.reprocess(Mode::InTableText, token);
            }
            // (In a template too, whose white space opens the formatting elements again: Chromium 152.)
            Token::Text(_) => self.in_body(token),
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token, None),
            Token::Doctype(_) => {}
            Token::Start(t) => match t.name {
                CAPTION => {
                    self.p.clear_to(&[TABLE]);
                    self.p.active.mark();
                    self.insert(t);
                    self.p.mode = Mode::InCaption;
                }
                COLGROUP => {
                    self.p.clear_to(&[TABLE]);
                    self.insert(t);
                    self.p.mode = Mode::InColumnGroup;
                }
                COL => {
                    self.p.clear_to(&[TABLE]);
                    self.insert_implied(COLGROUP);
                    self.reprocess(Mode::InColumnGroup, token);
                }
                TBODY | TFOOT | THEAD => {
                    self.p.clear_to(&[TABLE]);
                    self.insert(t);
                    self.p.mode = Mode::InTableBody;
                }
                TD | TH | TR => {
                    self.p.clear_to(&[TABLE]);
                    self.insert_implied(TBODY);
                    self.reprocess(Mode::InTableBody, token);
                }
                TABLE => {
                    if self.p.has(TABLE, IN_TABLE) {
                        self.p.pop_until(TABLE);
                        self.p.reset_mode();
                        self.process(token);
                    }
                }
                STYLE | SCRIPT | TEMPLATE => self.in_head(token),
                INPUT if hidden(t) => {
                    self.add(t, Namespace::Html);
                }
                // (In a template the standard ignores it; Chromium 152 makes one, open or not.)
                FORM if self.p.open.last(TEMPLATE) > 0 => {
                    self.add(t, Namespace::Html);
                }
                FORM => {
                    if self.p.form.is_none() {
                        self.p.form = self.add(t, Namespace::Html);
                    }
                }
                _ => self.foster(token),
            },
            Token::End(t) => match t.name {
                TABLE => {
                    if self.p.has(TABLE, IN_TABLE) {
                        self.p.pop_until(TABLE);
                        self.p.reset_mode();
                    }
                }
                BODY | CAPTION | COL | COLGROUP | HTML | TBODY | TD | TFOOT | TH | THEAD | TR => {}
                TEMPLATE => self.in_head(token),
                _ => self.foster(token),
            },
            Token::Eof => self.in_body(token),
        }
    }

    /// What a table does not take: read as in the body, its nodes put before the table.
    fn foster(&mut self, token: Token) {
        self.p.foster = true;
        self.in_body(token);
        self.p.foster = false;
    }

    fn in_table_text(&mut self, token: Token) {
        if let Token::Text(text) = token {
            self.p.table_text.push_str(text);
            return;
        }
        let mut text = std::mem::take(&mut self.p.table_text);
        if blank(&text) {
            self.insert_text(&text);
        } else {
            self.foster(Token::Text(&text));
        }
        text.clear();
        self.p.table_text = text;
        self.reprocess(self.p.original, token);
    }

    fn in_caption(&mut self, token: Token) {
        match token {
            Token::End(t) if t.name == CAPTION => {
                self.close_caption();
            }
            Token::Start(t) if matches!(t.name, CAPTION | COL | COLGROUP | TBODY | TD | TFOOT | TH | THEAD | TR) => {
                if self.close_caption() {
                    self.process(token);
                }
            }
            Token::End(t) if t.name == TABLE => {
                if self.close_caption() {
                    self.process(token);
                }
            }
            Token::End(t) if matches!(t.name, BODY | COL | COLGROUP | HTML | TBODY | TD | TFOOT | TH | THEAD | TR) => {}
            _ => self.in_body(token),
        }
    }

    fn close_caption(&mut self) -> bool {
        if !self.p.has(CAPTION, IN_TABLE) {
            return false;
        }
        self.p.pop_until(CAPTION);
        self.p.clear_to_marker();
        self.p.mode = Mode::InTable;
        true
    }

    fn in_column_group(&mut self, token: Token) {
        let mut token = token;
        match token {
            // (A fragment whose context is the column group: it cannot be left, and what it does not take is dropped.)
            Token::Text(text) if !self.p.open.is_top(COLGROUP) => return self.insert_text(&spaces(text)),
            Token::Text(text) => {
                let (space, rest) = split_space(text);
                self.insert_text(space);
                if rest.is_empty() {
                    return;
                }
                token = Token::Text(rest);
            }
            Token::Comment(_) | Token::Instruction(..) => return self.insert_note(token, None),
            Token::Doctype(_) => return,
            Token::Start(t) => match t.name {
                HTML => return self.in_body(token),
                COL => {
                    self.add(t, Namespace::Html);
                    return;
                }
                TEMPLATE => return self.in_head(token),
                _ => {}
            },
            Token::End(t) => match t.name {
                COLGROUP => {
                    if self.p.open.is_top(COLGROUP) {
                        self.p.pop();
                        self.p.mode = Mode::InTable;
                    }
                    return;
                }
                COL => return,
                TEMPLATE => return self.in_head(token),
                _ => {}
            },
            Token::Eof => return self.in_body(token),
        }
        if self.p.open.is_top(COLGROUP) {
            self.p.pop();
            self.reprocess(Mode::InTable, token);
        }
    }

    fn in_table_body(&mut self, token: Token) {
        const BODIES: &[Name] = &[TBODY, TFOOT, THEAD];
        match token {
            Token::Start(t) => match t.name {
                TR => {
                    self.p.clear_to(BODIES);
                    self.insert(t);
                    self.p.mode = Mode::InRow;
                    return;
                }
                TH | TD => {
                    self.p.clear_to(BODIES);
                    self.insert_implied(TR);
                    return self.reprocess(Mode::InRow, token);
                }
                CAPTION | COL | COLGROUP | TBODY | TFOOT | THEAD => {}
                _ => return self.in_table(token),
            },
            Token::End(t) => match t.name {
                TBODY | TFOOT | THEAD => {
                    if self.p.has(t.name, IN_TABLE) {
                        self.p.clear_to(BODIES);
                        self.p.pop();
                        self.p.mode = Mode::InTable;
                    }
                    return;
                }
                TABLE => {}
                BODY | CAPTION | COL | COLGROUP | HTML | TD | TH | TR => return,
                _ => return self.in_table(token),
            },
            _ => return self.in_table(token),
        }
        if BODIES.iter().any(|&b| self.p.has(b, IN_TABLE)) {
            self.p.clear_to(BODIES);
            self.p.pop();
            self.reprocess(Mode::InTable, token);
        }
    }

    fn in_row(&mut self, token: Token) {
        let closes = match token {
            Token::Start(t) => match t.name {
                TH | TD => {
                    self.p.clear_to(&[TR]);
                    self.insert(t);
                    self.p.mode = Mode::InCell;
                    self.p.active.mark();
                    return;
                }
                CAPTION | COL | COLGROUP | TBODY | TFOOT | THEAD | TR => true,
                _ => false,
            },
            Token::End(t) => match t.name {
                TR => {
                    self.close_row();
                    return;
                }
                TABLE => true,
                TBODY | TFOOT | THEAD => {
                    if !self.p.has(t.name, IN_TABLE) {
                        return;
                    }
                    true
                }
                BODY | CAPTION | COL | COLGROUP | HTML | TD | TH => return,
                _ => false,
            },
            _ => false,
        };
        if !closes {
            self.in_table(token);
        } else if self.close_row() {
            self.process(token);
        }
    }

    fn close_row(&mut self) -> bool {
        if !self.p.has(TR, IN_TABLE) {
            return false;
        }
        self.p.clear_to(&[TR]);
        self.p.pop();
        self.p.mode = Mode::InTableBody;
        true
    }

    fn close_cell(&mut self, at: usize) {
        self.p.truncate(at - 1);
        self.p.clear_to_marker();
        self.p.mode = Mode::InRow;
    }

    fn in_cell(&mut self, token: Token) {
        let cell = |b: &Self| {
            let at = b.p.open.last(TD).max(b.p.open.last(TH));
            if at > b.p.open.limit(IN_TABLE) { at } else { 0 }
        };
        match token {
            Token::End(t) => match t.name {
                TD | TH => {
                    if self.p.has(t.name, IN_TABLE) {
                        self.close_cell(self.p.open.last(t.name));
                    }
                }
                BODY | CAPTION | COL | COLGROUP | HTML => {}
                TABLE | TBODY | TFOOT | THEAD | TR => {
                    let at = cell(self);
                    if at > 0 && self.p.has(t.name, IN_TABLE) {
                        self.close_cell(at);
                        self.process(token);
                    }
                }
                _ => self.in_body(token),
            },
            Token::Start(t) if matches!(t.name, CAPTION | COL | COLGROUP | TBODY | TD | TFOOT | TH | THEAD | TR) => {
                let at = cell(self);
                if at > 0 {
                    self.close_cell(at);
                    self.process(token);
                }
            }
            _ => self.in_body(token),
        }
    }

    fn in_template(&mut self, token: Token) {
        match token {
            Token::Text(_) | Token::Comment(_) | Token::Instruction(..) | Token::Doctype(_) => self.in_body(token),
            Token::Start(t) => {
                let mode = match t.name {
                    // (The head's others, a title or a base, are the body's in Chromium 152, and what follows them too.)
                    LINK | META | SCRIPT | STYLE | TEMPLATE => return self.in_head(token),
                    CAPTION | COLGROUP | TBODY | TFOOT | THEAD => Mode::InTable,
                    COL => Mode::InColumnGroup,
                    TR => Mode::InTableBody,
                    TD | TH => Mode::InRow,
                    _ => Mode::InBody,
                };
                self.p.templates.pop();
                self.p.templates.push(mode);
                self.reprocess(mode, token);
            }
            Token::End(t) => {
                if t.name == TEMPLATE {
                    self.in_head(token);
                }
            }
            // (Given again until it ends the parse: a million open templates are closed one a time, with no recursion.)
            Token::Eof => {
                if self.p.open.last(TEMPLATE) == 0 {
                    self.p.done = true;
                } else {
                    self.close_template();
                }
            }
        }
    }

    fn after_body(&mut self, token: Token) {
        match token {
            Token::Text(text) => self.text_after_body(text),
            Token::Comment(_) | Token::Instruction(..) => {
                let html = self.p.open.get(0).map(|o| o.node);
                self.insert_note(token, html);
            }
            Token::Doctype(_) => {}
            Token::Start(t) if t.name == HTML => self.in_body(token),
            Token::End(t) if t.name == HTML => {
                if self.p.context.is_none() {
                    self.p.mode = Mode::AfterAfterBody;
                }
            }
            Token::Eof => self.p.done = true,
            _ => self.reprocess(Mode::InBody, token),
        }
    }

    fn in_frameset(&mut self, token: Token) {
        match token {
            Token::Text(text) => self.insert_text(&spaces(text)),
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token, None),
            Token::Start(t) => match t.name {
                HTML => self.in_body(token),
                FRAMESET => {
                    self.insert(t);
                }
                FRAME => {
                    self.add(t, Namespace::Html);
                }
                NOFRAMES => self.in_head(token),
                _ => {}
            },
            Token::End(t) if t.name == FRAMESET => {
                if self.p.open.len() == 1 {
                    return;
                }
                self.p.pop();
                if self.p.context.is_none() && !self.p.open.is_top(FRAMESET) {
                    self.p.mode = Mode::AfterFrameset;
                }
            }
            Token::Eof => self.p.done = true,
            _ => {}
        }
    }

    fn after_frameset(&mut self, token: Token) {
        match token {
            Token::Text(text) => self.insert_text(&spaces(text)),
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token, None),
            Token::Start(t) if t.name == HTML => self.in_body(token),
            Token::End(t) if t.name == HTML => self.p.mode = Mode::AfterAfterFrameset,
            Token::Start(t) if t.name == NOFRAMES => self.in_head(token),
            Token::Eof => self.p.done = true,
            _ => {}
        }
    }

    fn after_after_body(&mut self, token: Token) {
        match token {
            Token::Comment(_) | Token::Instruction(..) => {
                let document = self.sink.document();
                self.insert_note(token, Some(document));
            }
            Token::Doctype(_) => {}
            Token::Text(text) => self.text_after_body(text),
            Token::Start(t) if t.name == HTML => self.in_body(token),
            Token::Eof => self.p.done = true,
            _ => self.reprocess(Mode::InBody, token),
        }
    }

    /// Text past `</body>` or `</html>`. (Its white space opens no formatting element again, Chromium 152.)
    fn text_after_body(&mut self, text: &str) {
        let (space, rest) = split_space(text);
        self.insert_text(space);
        if !rest.is_empty() {
            self.reprocess(Mode::InBody, Token::Text(rest));
        }
    }

    fn after_after_frameset(&mut self, token: Token) {
        match token {
            Token::Comment(_) | Token::Instruction(..) => {
                let document = self.sink.document();
                self.insert_note(token, Some(document));
            }
            Token::Text(text) => {
                let text = spaces(text);
                if !text.is_empty() {
                    self.in_body(Token::Text(&text));
                }
            }
            Token::Start(t) if t.name == HTML => self.in_body(token),
            Token::Start(t) if t.name == NOFRAMES => self.in_head(token),
            Token::Eof => self.p.done = true,
            _ => {}
        }
    }

    // ---- Foreign content (HTML §13.2.6.5). ----

    fn foreign(&mut self, token: Token, facts: u32) {
        match token {
            Token::Text(text) => {
                self.note_text(text);
                self.insert_text(text);
            }
            Token::Comment(_) | Token::Instruction(..) => self.insert_note(token, None),
            Token::Doctype(_) => {}
            Token::Start(t) => {
                if breaks_out(t) {
                    return self.break_out(token);
                }
                let namespace = if facts & IS_SVG != 0 { Namespace::Svg } else { Namespace::MathMl };
                let node = self.insert_foreign(t, namespace);
                if t.self_closing
                    && namespace == Namespace::Svg
                    && t.name == SCRIPT
                    && let Some(script) = node
                {
                    self.sink.script_ended(script);
                }
            }
            Token::End(t) if matches!(t.name, BR | P) => self.break_out(token),
            Token::End(t) => {
                let Some(top) = self.p.open.top().copied() else { return };
                if t.name == SCRIPT && top.name == SCRIPT && top.facts & IS_SVG != 0 {
                    self.p.pop();
                    self.sink.script_ended(top.node);
                    return;
                }
                // The element of its name above the nearest HTML element, or the rules of the mode from there (in a
                // fragment with its root alone open too, where the standard ignores the tag: Chromium 152).
                let html = self.p.open.limit(IN_HTML);
                let at = self.p.open.last_foreign(t.name);
                if at > html + 1 {
                    self.p.truncate(at - 1);
                } else if facts & IS_SVG == 0 || crate::foreign::svg_tag_name(t.name()) == t.name() {
                    // (In SVG, Chromium 152 gives the tag SVG's name first: a </foreignObject> is no HTML element's.)
                    self.process(token);
                }
            }
            Token::Eof => self.process(token),
        }
    }

    /// An HTML tag foreign content does not hold: the foreign elements closed up to an integration point.
    fn break_out(&mut self, token: Token) {
        while self.p.open.facts() & (IS_HTML | HTML_POINT | MATHML_TEXT_POINT) == 0 && self.p.pop().is_some() {}
        self.process(token);
    }
}

fn breaks_out(t: &Tag) -> bool {
    match t.name {
        B | BIG | BLOCKQUOTE | BODY | BR | CENTER | CODE | DD | DIV | DL | DT | EM | EMBED | H1 | H2 | H3 | H4 | H5 | H6 | HEAD | HR | I | IMG
        | LI | LISTING | MENU | META | NOBR | OL | P | PRE | RUBY | S | SMALL | SPAN | STRONG | STRIKE | SUB | SUP | TABLE | TT | U | UL | VAR => true,
        FONT => t.attributes().any(|(name, _)| matches!(name, "color" | "face" | "size")),
        _ => false,
    }
}
