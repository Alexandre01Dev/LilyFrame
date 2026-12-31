//! The emulated DOM's data, native (DOM.md): an arena of compact nodes, names interned, texts and attributes stored
//! apart, the tree primitives the JavaScript surface builds on, the HTML serialization, and the record of what changed
//! for the host. Ids are `u32`; 0 is no node.

mod host_ids;
pub mod ffi;
mod html5lib;
#[cfg(test)]
mod id_index_tests;
#[cfg(test)]
mod reclaim_tests;
pub mod selectors;

/// How many elements deep one insert record nests (two levels of JSON an element): a subtree a script made deeper comes
/// in several records, each within what both hosts read. Rust's JSON reads 512 levels (lilyframe-host json::MAX_DEPTH),
/// some 254 elements, the C# host's 2,048: a subtree of 300 to 1,000 levels inserted at once was capped at 514 by the C#
/// host and refused whole by FrogLight (the audit's counter-check of 2026-11-25, M-4). Both now cap it alike.
pub const RECORD_DEPTH: usize = 200;

thread_local! {
    /// When the script being run on this thread runs out of its budget (`lfdom_set_native_budget`), None for never.
    static NATIVE_DEADLINE: std::cell::Cell<Option<std::time::Duration>> = const { std::cell::Cell::new(None) };
    /// The selector matcher's steps, all its nested calls together (`:is()`, `:not()`, `:has()`, `:nth-child(… of
    /// S)`), and the deadline it found spent: it stops while that deadline holds (`match_step`), and not past another
    /// one (a world set its own budget, or none).
    static MATCH_STEPS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static MATCH_STOPPED: std::cell::Cell<Option<std::time::Duration>> = const { std::cell::Cell::new(None) };
    /// The time this thread has had of a processor while its scripts waited for the user (`put_off`), none of it theirs.
    static PUT_OFF: std::cell::Cell<std::time::Duration> = const { std::cell::Cell::new(std::time::Duration::ZERO) };
}

/// One step of the selector matcher; true once the scripts' budget is spent. Every call counts in one tally per thread,
/// the nested ones too, looked at every 4,096 steps, and the stop holds until the budget is set again: each nested
/// match counted its steps from zero and never reached a check, `div:has(div:has(div:has(div:has(span))))` on 200 levels
/// ran past 270 s against a budget of 5 (the audit of 2026-11-25, E-3).
pub(crate) fn match_step() -> bool {
    let deadline = NATIVE_DEADLINE.with(|d| d.get());
    if let Some(stopped) = MATCH_STOPPED.with(|s| s.get()) {
        if deadline == Some(stopped) {
            return true;
        }
        MATCH_STOPPED.with(|s| s.set(None));
    }
    let n = MATCH_STEPS.with(|s| {
        let n = s.get().wrapping_add(1);
        s.set(n);
        n
    });
    if n % 4096 == 0 && past_budget() {
        MATCH_STOPPED.with(|s| s.set(deadline));
        return true;
    }
    false
}

/// Whether the script being run on this thread is past its budget: a long native operation stops (the script is
/// stopped as it goes on). The audit's counter-check of 2026-11-25, C-2-bis.
pub(crate) fn past_budget() -> bool {
    NATIVE_DEADLINE.with(|d| d.get().is_some_and(|at| scripts_now() > at))
}

/// Every 4,096 steps of a long native walk (a serialisation, a deep copy, a parse, a tree's text or its elements),
/// whether the scripts' budget has run out: the walk then stops, and dombind.c throws instead of answering (the audit's
/// counter-check of 2026-11-25: only the selector queries looked at the budget).
pub(crate) fn out_of_budget(steps: &mut u32) -> bool {
    *steps = steps.wrapping_add(1);
    *steps % 4096 == 0 && past_budget()
}

/// The scripts' budget from now, in milliseconds (0: none), as the engine set it at its entry point.
pub fn set_native_budget(ms: u64) {
    set_native_deadline((ms > 0).then(|| scripts_now() + std::time::Duration::from_millis(ms)));
}

/// The clock the scripts' deadlines are told on: what this thread has had of a processor since it began (`cputime`: a script that
/// is given none, on a machine at work, does nothing wrong). It stands still while a script waits for the user, whichever worlds
/// are entered around it on this thread.
pub(crate) fn scripts_now() -> std::time::Duration {
    crate::cputime::now().saturating_sub(put_off())
}

pub(crate) fn put_off() -> std::time::Duration {
    PUT_OFF.with(|p| p.get())
}

pub(crate) fn put_off_by(waited: std::time::Duration) {
    PUT_OFF.with(|p| p.set(p.get() + waited));
}

/// The deadline the native operations stop at on this thread (None: never), on the scripts' clock.
pub fn native_deadline() -> Option<std::time::Duration> {
    NATIVE_DEADLINE.with(|d| d.get())
}

/// The deadline the native operations stop at on this thread, as an engine sets it when its world is entered and puts
/// the one before back when it is left (v8world.rs, Watchdog).
pub fn set_native_deadline(at: Option<std::time::Duration>) {
    NATIVE_DEADLINE.with(|d| d.set(at));
    MATCH_STEPS.with(|s| s.set(0));
    MATCH_STOPPED.with(|s| s.set(None));
}

/// The earlier of two deadlines, None being never: a world entered from inside another one's host call runs no longer
/// than the one around it may (the audit's counter-check of 2026-11-26, a weak point: the innermost world's budget
/// replaced the outer one's, an outer world of 3 s waited 60 s for an inner one, and without an inner budget a query
/// went to its end).
pub fn earliest(a: Option<std::time::Duration>, b: Option<std::time::Duration>) -> Option<std::time::Duration> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}
pub mod serialize;
pub mod treebuilder;
pub mod wtf8;

use std::collections::{HashMap, HashSet};

pub type Id = u32;
pub const NONE: Id = 0;

pub const ELEMENT: u8 = 1;
pub const TEXT: u8 = 3;
pub const CDATA: u8 = 4;
pub const PROCESSING_INSTRUCTION: u8 = 7;
pub const COMMENT: u8 = 8;
pub const DOCUMENT: u8 = 9;
pub const DOCTYPE: u8 = 10;
pub const FRAGMENT: u8 = 11;

/// Namespaces, as small numbers.
pub const NS_NONE: u8 = 0;
pub const NS_HTML: u8 = 1;
pub const NS_SVG: u8 = 2;
pub const NS_MATHML: u8 = 3;
pub const NS_XLINK: u8 = 4;
pub const NS_XML: u8 = 5;
pub const NS_XMLNS: u8 = 6;
/// Any other namespace: its URI is the node's `ns_uri` atom.
pub const NS_OTHER: u8 = 7;

pub const NAMESPACES: [&str; 7] = [
    "",
    "http://www.w3.org/1999/xhtml",
    "http://www.w3.org/2000/svg",
    "http://www.w3.org/1998/Math/MathML",
    "http://www.w3.org/1999/xlink",
    "http://www.w3.org/XML/1998/namespace",
    "http://www.w3.org/2000/xmlns/",
];

/// A node: its links in the tree, what it is, and where its data is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    pub parent: Id,
    pub first: Id,
    pub last: Id,
    pub prev: Id,
    pub next: Id,
    pub kind: u8,
    pub ns: u8,
    pub flags: u16,
    /// An element's local name, a processing instruction's target, a doctype's name (an atom).
    pub name: u32,
    /// An element's prefix (an atom, 0 for none).
    pub prefix: u32,
    /// A text-like node's text, an element's attribute list, a doctype's ids: an index in their store.
    pub data: u32,
    /// The document it belongs to.
    pub owner: Id,
}

/// The node is free (in the arena's free list).
pub const FREE: u16 = 1;
/// A template element: its contents fragment is in `Dom::templates`.
pub const TEMPLATE: u16 = 2;
/// Script reached the node (a wrapper was made for it, `lfdom_hold`): its subtree is kept whole while the wrapper lives.
/// Cleared by `unhold` once the script side found the wrapper collected.
pub const HELD: u16 = 1 << 11;
/// The node's subtree is out of every document and the script side holds its wrappers weakly (`reclaim` reported it,
/// `held_report`): any change of its tree makes them strong again first (`promoted`).
pub const WEAK: u16 = 1 << 12;

/// What a subtree has that script sees to when it comes from another document (01-core.js names the same): an img; a
/// style naming an address, or an svg `image`; an element with a shadow tree; a node script has a wrapper of.
pub const BRINGS_IMG: u32 = 1;
pub const BRINGS_PICTURE: u32 = 2;
pub const BRINGS_SHADOW: u32 = 4;
pub const BRINGS_WRAPPER: u32 = 8;
pub const BRINGS_MEDIA: u32 = 16;
/// How long a node `Dom::reclaim` freed stays out of use before its id is given to another node: a task the page queued
/// with a node's raw id finds it free (refused by `ffi::valid`), not another node in its place.
pub const QUARANTINE: std::time::Duration = std::time::Duration::from_secs(5);
/// How many detached roots are noted before those put back in a tree are dropped from the list (`Dom::note_detached`).
const DETACHED_CAP: usize = 4096;
/// Nodes made WEAK since the script side's last collection past which it asks its engine for another (half the live
/// nodes when that is more): `take_collect_advice`.
const COLLECT_AFTER: usize = 2048;

/// What `reclaim` does with a subtree out of its tree.
enum Subtree {
    /// Nothing reaches it: freed.
    Free,
    /// Script reached some of its nodes: it stays while their wrappers live, which the script side then holds weakly
    /// (reported in `held_report`).
    Held,
    /// The script side keeps one of its nodes by raw id for now: it stays this time, and is looked at again next time.
    Kept,
    /// A document with nodes script reached, a shadow root, a template's contents, or a subtree hosting a shadow tree:
    /// it stays, its wrappers strong.
    Pinned,
}

/// How `held_report` tells the script side what to do with a subtree's wrappers.
pub const HOLD_WEAKLY: u32 = 0;
pub const HOLD_STRONGLY: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Attr {
    pub ns: u8,
    /// The namespace URI's atom when `ns` is NS_OTHER (0 otherwise).
    pub uri: u32,
    pub prefix: u32,
    pub local: u32,
    pub value: Box<str>,
}

/// How many names of fields are kept (`Dom::field_names`), 8 bytes each: a page that makes one for each element it ever makes
/// does not fill the memory with them.
const FIELD_NAMES: usize = 1 << 16;

fn name_hash(name: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    name.hash(&mut hasher);
    hasher.finish()
}

/// Room for one more in a node's list and no more: most have one or two attributes, a list grown by doubling starts
/// at four, and a parser's or a script's additions are few.
fn push_one(list: &mut Vec<Attr>, attr: Attr) {
    if list.len() == list.capacity() && list.len() < 8 {
        list.reserve_exact(1);
    }
    list.push(attr);
}

/// A list's unused room given back at rest, past an eighth of what it holds.
pub(crate) fn shrink<T>(list: &mut Vec<T>) {
    if list.capacity() - list.len() > list.len() / 8 + 16 {
        list.shrink_to(list.len() + list.len() / 32);
    }
}

/// Node ids hashed by a multiplication: asked for each name a script reads, and no page picks them.
#[derive(Default)]
pub struct IdHasher(u64);

impl std::hash::Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u32(b as u32);
        }
    }
    fn write_u32(&mut self, id: u32) {
        self.0 = (self.0.rotate_left(5) ^ id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

/// Names and common strings, interned once per world.
#[derive(Default)]
pub struct Atoms {
    names: Vec<Box<str>>,
    index: HashMap<Box<str>, u32>,
}

impl Atoms {
    pub fn new() -> Atoms {
        let mut atoms = Atoms::default();
        atoms.intern("");
        atoms
    }

    pub fn intern(&mut self, name: &str) -> u32 {
        if let Some(&atom) = self.index.get(name) {
            return atom;
        }
        let atom = self.names.len() as u32;
        self.names.push(name.into());
        self.index.insert(name.into(), atom);
        atom
    }

    pub fn find(&self, name: &str) -> Option<u32> {
        self.index.get(name).copied()
    }

    pub fn get(&self, atom: u32) -> &str {
        &self.names[atom as usize]
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }
}

/// A document the host shows: the world's page (`Dom::main`), and the pages of its origin's iframes that live in the same
/// world (`Dom::add_page`), each with the ids its own host page knows its nodes by and the changes to tell it.
struct Page {
    /// Its document.
    root: Id,
    /// The host's ids: the page's own nodes keep theirs; nodes script made get negative ones when the host first sees them.
    host_ids: host_ids::HostIds,
    next_host_id: i64,
    /// What changed in the host's document since it last asked (`__lily_mutations`), as JSON records.
    records: Vec<String>,
    /// A script or style element whose text changed by a removal, recorded with the next records.
    pending_raw: Option<Id>,
    /// The constructed style sheets the host was sent as they are now, by their numbers.
    sheets_sent: HashSet<u32>,
}

impl Page {
    fn of(root: Id) -> Page {
        Page { root, host_ids: Default::default(), next_host_id: -1, records: Vec::new(), pending_raw: None, sheets_sent: HashSet::new() }
    }
}

/// The whole emulated DOM of one world.
pub struct Dom {
    pub nodes: Vec<Node>,
    free: Vec<Id>,
    pub atoms: Atoms,
    texts: Vec<String>,
    free_texts: Vec<u32>,
    attrs: Vec<Vec<Attr>>,
    free_attrs: Vec<u32>,
    pub templates: HashMap<Id, Id>,
    pub shadows: HashMap<Id, Id>,
    /// The document that the contents of a document's templates belong to, by it.
    pub inert: HashMap<Id, Id>,
    /// The other way: by an inert document, the one it is of (NONE once that one is freed).
    pub inert_of: HashMap<Id, Id>,
    /// The constructed style sheets each shadow root, or the main document, adopted, in order, by their numbers.
    adopted: HashMap<Id, Vec<u32>>,
    /// Those sheets' texts.
    sheet_texts: HashMap<u32, String>,
    /// Other namespaces' URIs, by node (NS_OTHER).
    pub ns_uris: HashMap<Id, u32>,
    /// The states an element is in that nothing else says, in words (`:state()`, a field its user has changed), as scripts say
    /// them (03-html.js's `setStated`, which forgets those of a node freed).
    pub stated: HashMap<Id, String>,
    pub doctype_ids: HashMap<Id, (String, String)>,
    /// Parsed selectors, by their text.
    pub selectors: HashMap<String, std::rc::Rc<selectors::Selector>>,
    /// The HTML documents (the others are XML documents: names keep their case).
    pub html_documents: std::collections::HashSet<Id, std::hash::BuildHasherDefault<IdHasher>>,
    /// A document's mode (treebuilder::NO_QUIRKS, QUIRKS, LIMITED_QUIRKS).
    pub quirks: HashMap<Id, u8>,
    /// The document the host shows, whose changes are recorded: the first of `pages`.
    pub main: Id,
    /// The documents hosts show, and the one the change being recorded is in (`shown`). Never empty.
    pages: Vec<Page>,
    on: usize,
    /// Bumped on every change of any tree: what depends on more than its shape is read again when it moved.
    pub version: u64,
    /// Bumped when a node, and when an element, is put in or taken out of a tree: the live collections of those alone are
    /// listed again only when it moved, not at each attribute or text a page's loop sets on what it goes through.
    pub nodes_moved: u64,
    pub elements_moved: u64,
    /// Inside a change made of smaller ones (textContent): those are not recorded one by one.
    record_pause: u32,
    /// Recording turned off by the JavaScript side (while it puts in the nodes the host already has).
    muted: bool,
    /// The nodes taken out of their parent since the last `reclaim`, the fragments emptied into a tree and the parsers'
    /// scratch documents: the roots of the subtrees that may be no one's any more.
    detached: Vec<Id>,
    /// The length of `detached` at which the roots put back in a tree are dropped from it.
    detached_cap: usize,
    /// The nodes `reclaim` freed, with when: their ids are given again once `QUARANTINE` passed.
    quarantine: std::collections::VecDeque<(Id, std::time::Instant)>,
    /// A template's contents and a shadow root, by the element they hang from (`templates` and `shadows` the other
    /// way): where `outer_root` climbs out of them.
    outer: HashMap<Id, Id>,
    /// The script side holds the wrappers of subtrees out of every document weakly (it has WeakRef and
    /// FinalizationRegistry): `reclaim` reports them in `held_report`, `hold` notes the subtrees it reaches.
    pub weak_wrappers: bool,
    /// What the last `reclaim` found of the subtrees kept by their held nodes, for the script side: `[root, how,
    /// count, ids...]` each, `how` HOLD_WEAKLY (the held `ids` follow: their wrappers are held weakly from now on, the
    /// subtree is WEAK) or HOLD_STRONGLY (a WEAK subtree kept for another reason: its wrappers strong again).
    pub held_report: Vec<u32>,
    /// The roots of the WEAK subtrees a change of tree made strong again since the script side last asked
    /// (`take_promoted`): their wrappers are to be held strongly before any script runs.
    promoted: Vec<Id>,
    /// Nodes made WEAK since the script side last asked its engine for a collection (`take_collect_advice`).
    weak_owed: usize,
    /// getElementById's index: by document, the elements of its tree (connected, out of template contents and shadow
    /// trees, as `descendants` walks it) by their `id` value. Kept by `insert`, `remove`, the attribute setters and
    /// `push_attr`; a document's dropped when it is freed. An empty `id` is not indexed (it never matches).
    ids: HashMap<Id, HashMap<Box<str>, IdSlot>>,
    /// The atom of `id`.
    id_atom: u32,
    /// The `<base>` elements of each document that has one, kept with `ids` (`insert`, `remove`); see `base_with_href`.
    bases: HashMap<Id, Bases>,
    /// The atom of `base`.
    base_atom: u32,
    /// Every `id` and `name` (its hash) that an element a form gives by name ever had, kept once it has it no more: a name
    /// that is not among them is no field's of any form (`form.className`), and nothing is looked for. Past `FIELD_NAMES`,
    /// any may be one.
    field_names: HashSet<u64>,
    /// Bumped when the `id`, `name`, `form` or `type` of such an element changed, or a form's `id`.
    pub fields_changed: u64,
    /// The atoms of those elements' names, and of those attributes'.
    field_tags: [u32; 9],
    field_attrs: [u32; 4],
}

/// One document's `<base>` elements: in its tree, out of template contents and shadow trees.
#[derive(Debug, Default)]
struct Bases {
    count: usize,
    /// They in tree order, once looked for; None since one came or went.
    order: Option<Vec<Id>>,
}

/// The elements of one document holding one `id` value: one (the common case, answered at once) or several (the
/// first in tree order is looked for only then).
#[derive(Debug)]
enum IdSlot {
    One(Id),
    Many(Vec<Id>),
}

#[cfg(test)]
thread_local! {
    /// Each index answer checked against a walk of the tree (off for the measurement).
    pub(crate) static CHECK_ID_INDEX: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

impl Default for Dom {
    fn default() -> Self {
        Dom::new()
    }
}

/// The prefix by which the scripts' side writes an attribute as it is read back, the host having it as it was written
/// (a `style`: 03-html.js, `settleStyle`).
const AS_READ: &str = "\u{1}";
/// The prefix that says the states an element is in instead of an attribute (`Dom::stated`).
const AS_STATES: &str = "\u{2}";

impl Dom {
    pub fn new() -> Dom {
        let mut dom = Dom {
            nodes: vec![Node::default()],
            free: Vec::new(),
            atoms: Atoms::new(),
            texts: Vec::new(),
            free_texts: Vec::new(),
            attrs: Vec::new(),
            stated: HashMap::new(),
            free_attrs: Vec::new(),
            templates: HashMap::new(),
            shadows: HashMap::new(),
            adopted: HashMap::new(),
            sheet_texts: HashMap::new(),
            ns_uris: HashMap::new(),
            doctype_ids: HashMap::new(),
            quirks: HashMap::new(),
            selectors: HashMap::new(),
            html_documents: Default::default(),
            main: NONE,
            pages: Vec::new(),
            on: 0,
            version: 0,
            nodes_moved: 0,
            elements_moved: 0,
            record_pause: 0,
            muted: false,
            detached: Vec::new(),
            detached_cap: DETACHED_CAP,
            quarantine: std::collections::VecDeque::new(),
            outer: HashMap::new(),
            inert: HashMap::new(),
            inert_of: HashMap::new(),
            weak_wrappers: false,
            held_report: Vec::new(),
            promoted: Vec::new(),
            weak_owed: 0,
            ids: HashMap::new(),
            id_atom: 0,
            bases: HashMap::new(),
            base_atom: 0,
            field_names: HashSet::new(),
            fields_changed: 0,
            field_tags: [0; 9],
            field_attrs: [0; 4],
        };
        dom.field_tags = ["button", "fieldset", "form", "img", "input", "object", "output", "select", "textarea"].map(|t| dom.atoms.intern(t));
        dom.field_attrs = ["id", "name", "form", "type"].map(|a| dom.atoms.intern(a));
        dom.id_atom = dom.atoms.intern("id");
        dom.base_atom = dom.atoms.intern("base");
        dom.main = dom.create_document();
        dom.html_documents.insert(dom.main);
        dom.pages.push(Page::of(dom.main));
        dom
    }

    /// Document `root` is shown by a host page of its own from now on (an iframe's, in the world of the page around it):
    /// its changes are recorded, its nodes have that page's ids.
    pub fn add_page(&mut self, root: Id) {
        if root != NONE && self.kind(root) == DOCUMENT && !self.pages.iter().any(|p| p.root == root) {
            self.pages.push(Page::of(root));
        }
    }

    /// That page is gone: nobody shows its document any more, which goes once nothing holds it. (Never the world's own.)
    pub fn drop_page(&mut self, root: Id) {
        if root == self.main {
            return;
        }
        if let Some(at) = self.pages.iter().position(|p| p.root == root) {
            self.pages.remove(at);
            self.on = 0;
            self.note_detached(root);
        }
    }

    /// Where the page of document `root` is among `pages`: the world's own for NONE.
    fn page_at(&self, root: Id) -> Option<usize> {
        if root == NONE || root == self.main { Some(0) } else { self.pages.iter().position(|p| p.root == root) }
    }

    fn record(&mut self, json: String) {
        self.pages[self.on].records.push(json);
    }

    pub fn node(&self, id: Id) -> &Node {
        &self.nodes[id as usize]
    }

    fn alloc(&mut self, node: Node) -> Id {
        if let Some(id) = self.free.pop() {
            self.nodes[id as usize] = node;
            id
        } else {
            self.nodes.push(node);
            (self.nodes.len() - 1) as Id
        }
    }

    fn alloc_text(&mut self, text: String) -> u32 {
        if let Some(i) = self.free_texts.pop() {
            self.texts[i as usize] = text;
            i
        } else {
            self.texts.push(text);
            (self.texts.len() - 1) as u32
        }
    }

    // ---- Creating. ----

    pub fn create_document(&mut self) -> Id {
        let id = self.alloc(Node { kind: DOCUMENT, ..Node::default() });
        self.nodes[id as usize].owner = id;
        id
    }

    /// The document that the contents of `document`'s templates belong to (HTML's "appropriate template contents owner
    /// document"): one without a window, so what is in it asks for nothing and runs nothing until it is adopted. Made
    /// with its first template, kept as long as it; its own templates' contents are of it too.
    fn inert_document(&mut self, document: Id) -> Id {
        if self.inert_of.contains_key(&document) {
            return document;
        }
        if let Some(&inert) = self.inert.get(&document) {
            return inert;
        }
        let inert = self.create_document();
        if self.html_documents.contains(&document) {
            self.html_documents.insert(inert);
        }
        self.inert.insert(document, inert);
        self.inert_of.insert(inert, document);
        inert
    }

    pub fn create_element(&mut self, owner: Id, ns: u8, prefix: &str, local: &str) -> Id {
        let (name, prefix) = (self.atoms.intern(local), self.atoms.intern(prefix));
        let data = if let Some(i) = self.free_attrs.pop() {
            self.attrs[i as usize].clear();
            i
        } else {
            self.attrs.push(Vec::new());
            (self.attrs.len() - 1) as u32
        };
        let flags = if ns == NS_HTML && local == "template" { TEMPLATE } else { 0 };
        let id = self.alloc(Node { kind: ELEMENT, ns, name, prefix, data, owner, flags, ..Node::default() });
        if flags & TEMPLATE != 0 {
            // Its contents belong to a document of their own (the template contents owner document), as in a browser.
            let inert = self.inert_document(owner);
            let fragment = self.alloc(Node { kind: FRAGMENT, owner: inert, ..Node::default() });
            self.templates.insert(id, fragment);
            self.outer.insert(fragment, id);
        }
        id
    }

    pub fn set_ns_uri(&mut self, id: Id, uri: &str) {
        let atom = self.atoms.intern(uri);
        self.ns_uris.insert(id, atom);
    }

    pub fn create_text_like(&mut self, owner: Id, kind: u8, text: &str) -> Id {
        let data = self.alloc_text(text.to_string());
        self.alloc(Node { kind, data, owner, ..Node::default() })
    }

    pub fn create_processing_instruction(&mut self, owner: Id, target: &str, text: &str) -> Id {
        let id = self.create_text_like(owner, PROCESSING_INSTRUCTION, text);
        self.nodes[id as usize].name = self.atoms.intern(target);
        id
    }

    pub fn create_fragment(&mut self, owner: Id) -> Id {
        self.alloc(Node { kind: FRAGMENT, owner, ..Node::default() })
    }

    pub fn create_doctype(&mut self, owner: Id, name: &str, public: &str, system: &str) -> Id {
        let name = self.atoms.intern(name);
        let id = self.alloc(Node { kind: DOCTYPE, name, owner, ..Node::default() });
        self.doctype_ids.insert(id, (public.to_string(), system.to_string()));
        id
    }

    // ---- Reading. ----

    pub fn kind(&self, id: Id) -> u8 {
        self.nodes[id as usize].kind
    }

    pub fn local_name(&self, id: Id) -> &str {
        self.atoms.get(self.nodes[id as usize].name)
    }

    pub fn prefix(&self, id: Id) -> &str {
        self.atoms.get(self.nodes[id as usize].prefix)
    }

    pub fn namespace_uri(&self, id: Id) -> &str {
        let n = &self.nodes[id as usize];
        match n.ns {
            NS_OTHER => self.ns_uris.get(&id).map_or("", |&a| self.atoms.get(a)),
            ns => NAMESPACES[ns as usize],
        }
    }

    /// An HTML element of this local name.
    pub fn is_html(&self, id: Id, local: &str) -> bool {
        let n = &self.nodes[id as usize];
        n.kind == ELEMENT && n.ns == NS_HTML && self.atoms.get(n.name) == local
    }

    pub fn data(&self, id: Id) -> &str {
        let n = &self.nodes[id as usize];
        match n.kind {
            TEXT | CDATA | COMMENT | PROCESSING_INSTRUCTION => &self.texts[n.data as usize],
            _ => "",
        }
    }

    pub fn children(&self, id: Id) -> Children<'_> {
        Children { dom: self, next: self.nodes[id as usize].first }
    }

    /// The nodes under `root` in tree order (`root` itself not included).
    pub fn descendants(&self, root: Id) -> Descendants<'_> {
        Descendants { dom: self, root, next: self.nodes[root as usize].first }
    }

    pub fn following(&self, root: Id, id: Id) -> Id {
        let n = &self.nodes[id as usize];
        if n.first != NONE {
            return n.first;
        }
        let mut at = id;
        while at != root && at != NONE {
            let node = &self.nodes[at as usize];
            if node.next != NONE {
                return node.next;
            }
            at = node.parent;
        }
        NONE
    }

    pub fn root_of(&self, id: Id) -> Id {
        let mut at = id;
        while self.nodes[at as usize].parent != NONE {
            at = self.nodes[at as usize].parent;
        }
        at
    }

    /// The root of the whole tree `id` is in, out of the template contents and shadow trees on the way (a template's
    /// contents are in its tree, a shadow tree in its host's): a document, or the root of a subtree out of every one.
    pub fn outer_root(&self, id: Id) -> Id {
        let mut root = self.root_of(id);
        // Bounded: a template's contents holding the template itself would be a loop (the DOM refuses the insertion).
        for _ in 0..=self.outer.len() {
            match self.outer.get(&root) {
                Some(&up) => root = self.root_of(up),
                None => break,
            }
        }
        root
    }

    pub fn index_of(&self, id: Id) -> u32 {
        let mut i = 0;
        let mut at = self.nodes[id as usize].prev;
        while at != NONE {
            i += 1;
            at = self.nodes[at as usize].prev;
        }
        i
    }

    pub fn child_count(&self, id: Id) -> u32 {
        self.children(id).count() as u32
    }

    pub fn child_at(&self, id: Id, index: u32) -> Id {
        self.children(id).nth(index as usize).unwrap_or(NONE)
    }

    /// Whether `other` is `id` or under it.
    pub fn contains(&self, id: Id, other: Id) -> bool {
        let mut at = other;
        while at != NONE {
            if at == id {
                return true;
            }
            at = self.nodes[at as usize].parent;
        }
        false
    }

    /// `textContent`: the data of every descendant text node, in tree order.
    pub fn text_content(&self, id: Id) -> String {
        match self.kind(id) {
            TEXT | CDATA | COMMENT | PROCESSING_INSTRUCTION => self.data(id).to_string(),
            ELEMENT | FRAGMENT => {
                let mut text = String::new();
                let mut steps = 0;
                for d in self.descendants(id) {
                    if out_of_budget(&mut steps) {
                        break;
                    }
                    if matches!(self.kind(d), TEXT | CDATA) {
                        text.push_str(self.data(d));
                    }
                }
                text
            }
            _ => String::new(),
        }
    }

    /// The tree order position of `a` and `b` as `compareDocumentPosition` gives it (its bit flags).
    pub fn compare_position(&self, a: Id, b: Id) -> u32 {
        const DISCONNECTED: u32 = 1;
        const PRECEDING: u32 = 2;
        const FOLLOWING: u32 = 4;
        const CONTAINS: u32 = 8;
        const CONTAINED_BY: u32 = 16;
        const IMPLEMENTATION_SPECIFIC: u32 = 32;
        if a == b {
            return 0;
        }
        let path = |n: Id| {
            let mut p = vec![n];
            let mut at = n;
            while self.nodes[at as usize].parent != NONE {
                at = self.nodes[at as usize].parent;
                p.push(at);
            }
            p.reverse();
            p
        };
        let (pa, pb) = (path(a), path(b));
        if pa[0] != pb[0] {
            return DISCONNECTED | IMPLEMENTATION_SPECIFIC | if a < b { FOLLOWING } else { PRECEDING };
        }
        let mut i = 0;
        while i < pa.len() && i < pb.len() && pa[i] == pb[i] {
            i += 1;
        }
        if i == pa.len() {
            return CONTAINED_BY | FOLLOWING;
        }
        if i == pb.len() {
            return CONTAINS | PRECEDING;
        }
        // Siblings under the common ancestor: which comes first.
        let (sa, sb) = (pa[i], pb[i]);
        let mut at = self.nodes[sa as usize].next;
        while at != NONE {
            if at == sb {
                return FOLLOWING;
            }
            at = self.nodes[at as usize].next;
        }
        PRECEDING
    }

    // ---- Attributes. ----

    pub fn attrs(&self, id: Id) -> &[Attr] {
        let n = &self.nodes[id as usize];
        if n.kind == ELEMENT { &self.attrs[n.data as usize] } else { &[] }
    }

    fn attrs_mut(&mut self, id: Id) -> &mut Vec<Attr> {
        let data = self.nodes[id as usize].data;
        &mut self.attrs[data as usize]
    }

    /// An HTML element in an HTML document: its attribute names are matched in lower case.
    pub fn html_in_html(&self, id: Id) -> bool {
        let n = &self.nodes[id as usize];
        n.ns == NS_HTML && self.html_documents.contains(&n.owner)
    }

    /// The value of the attribute of this qualified name (`getAttribute`; an HTML element's names in lower case).
    pub fn get_attr(&self, id: Id, name: &str) -> Option<&str> {
        let lower;
        let name = if self.html_in_html(id) && name.bytes().any(|b| b.is_ascii_uppercase()) {
            lower = name.to_ascii_lowercase();
            lower.as_str()
        } else {
            name
        };
        self.attrs(id).iter().find(|a| self.qualified(a) == name).map(|a| &*a.value)
    }

    pub fn get_attr_ns(&self, id: Id, ns: u8, local: &str) -> Option<&str> {
        self.get_attr_uri(id, ns, 0, local)
    }

    /// The attribute of this namespace (its code, and its URI's atom for NS_OTHER) and local name.
    pub fn get_attr_uri(&self, id: Id, ns: u8, uri: u32, local: &str) -> Option<&str> {
        let local = self.atoms.find(local)?;
        self.attrs(id).iter().find(|a| a.ns == ns && a.uri == uri && a.local == local).map(|a| &*a.value)
    }

    /// The URI of an attribute's namespace.
    pub fn attr_namespace(&self, a: &Attr) -> &str {
        if a.ns == NS_OTHER { self.atoms.get(a.uri) } else { NAMESPACES[a.ns as usize] }
    }

    pub fn qualified(&self, a: &Attr) -> std::borrow::Cow<'_, str> {
        if a.prefix == 0 {
            self.atoms.get(a.local).into()
        } else {
            format!("{}:{}", self.atoms.get(a.prefix), self.atoms.get(a.local)).into()
        }
    }

    /// Sets an attribute by qualified name (`setAttribute`: lower-cased on an HTML element of an HTML document).
    pub fn set_attr(&mut self, id: Id, name: &str, value: &str) {
        let name = if self.html_in_html(id) { name.to_ascii_lowercase() } else { name.to_string() };
        let existing = self.attrs(id).iter().position(|a| self.qualified(a) == name);
        if existing.is_some_and(|i| *self.attrs(id)[i].value == *value) {
            return;
        }
        let before = self.id_before(id, name == "id");
        match existing {
            Some(i) => {
                self.attrs_mut(id)[i].value = value.into();
            }
            None => {
                let local = self.atoms.intern(&name);
                push_one(self.attrs_mut(id), Attr { ns: NS_NONE, uri: 0, prefix: 0, local, value: value.into() });
            }
        }
        self.id_after(id, before);
        self.field_after(id, &name);
        self.changed_attr(id, &name, Some(value));
    }

    pub fn set_attr_ns(&mut self, id: Id, ns: u8, prefix: &str, local: &str, value: &str) {
        self.set_attr_uri(id, ns, 0, prefix, local, value)
    }

    /// With `AS_READ` for a prefix, the attribute there only says otherwise what it said: nothing is told of it.
    pub fn set_attr_uri(&mut self, id: Id, ns: u8, uri: u32, prefix: &str, local: &str, value: &str) {
        if prefix == AS_READ {
            let place = self.attrs(id).iter().position(|a| a.ns == ns && self.atoms.get(a.local) == local);
            if let Some(i) = place {
                self.attrs_mut(id)[i].value = value.into();
            }
            return;
        }
        if prefix == AS_STATES {
            if value.is_empty() {
                self.stated.remove(&id);
            } else {
                self.stated.insert(id, value.into());
            }
            return;
        }
        let (local_atom, prefix_atom) = (self.atoms.intern(local), self.atoms.intern(prefix));
        let existing = self.attrs(id).iter().position(|a| a.ns == ns && a.uri == uri && a.local == local_atom);
        if existing.is_some_and(|i| self.attrs(id)[i].prefix == prefix_atom && *self.attrs(id)[i].value == *value) {
            return;
        }
        let before = self.id_before(id, ns == NS_NONE && local_atom == self.id_atom);
        match existing {
            Some(i) => {
                self.attrs_mut(id)[i].value = value.into();
            }
            None => push_one(self.attrs_mut(id), Attr { ns, uri, prefix: prefix_atom, local: local_atom, value: value.into() }),
        }
        self.id_after(id, before);
        if ns == NS_NONE {
            self.field_after(id, local);
        }
        let qualified = if prefix.is_empty() { local.to_string() } else { format!("{prefix}:{local}") };
        self.changed_attr(id, &qualified, Some(value));
    }

    /// Removes the attribute of this qualified name; whether there was one.
    pub fn remove_attr(&mut self, id: Id, name: &str) -> bool {
        let name = if self.html_in_html(id) { name.to_ascii_lowercase() } else { name.to_string() };
        let Some(i) = self.attrs(id).iter().position(|a| self.qualified(a) == name) else { return false };
        let before = self.id_before(id, name == "id");
        self.attrs_mut(id).remove(i);
        self.id_after(id, before);
        self.field_after(id, &name);
        self.changed_attr(id, &name, None);
        true
    }

    pub fn remove_attr_ns(&mut self, id: Id, ns: u8, local: &str) -> bool {
        self.remove_attr_uri(id, ns, 0, local)
    }

    pub fn remove_attr_uri(&mut self, id: Id, ns: u8, uri: u32, local: &str) -> bool {
        let Some(local_atom) = self.atoms.find(local) else { return false };
        let Some(i) = self.attrs(id).iter().position(|a| a.ns == ns && a.uri == uri && a.local == local_atom) else { return false };
        let before = self.id_before(id, ns == NS_NONE && local_atom == self.id_atom);
        let a = self.attrs_mut(id).remove(i);
        self.id_after(id, before);
        if ns == NS_NONE {
            self.field_after(id, local);
        }
        let qualified = self.qualified(&a).into_owned();
        self.changed_attr(id, &qualified, None);
        true
    }

    /// Puts attributes as a parser gives them (no record: the node is not in the host's document yet).
    pub fn push_attr(&mut self, id: Id, attr: Attr) {
        if !self.attrs(id).iter().any(|a| a.ns == attr.ns && a.local == attr.local) {
            // (An element already in its document's tree: the attributes a second <html> or <body> tag adds.)
            let before = self.id_before(id, attr.ns == NS_NONE && attr.local == self.id_atom);
            let named = attr.ns == NS_NONE && self.field_attrs.contains(&attr.local);
            push_one(self.attrs_mut(id), attr);
            self.id_after(id, before);
            if named {
                self.note_field(id);
            }
        }
    }

    // ---- What a form's fields are called (`form.name`). ----

    /// Whether a form may give `e` by its name: a field, an image, an element of the page's own; or whether it is a form.
    fn is_field(&self, e: Id) -> bool {
        let n = &self.nodes[e as usize];
        n.kind == ELEMENT && n.ns == NS_HTML && (self.field_tags.contains(&n.name) || self.atoms.get(n.name).contains('-'))
    }

    /// After a change of `e`'s attribute `name`.
    fn field_after(&mut self, e: Id, name: &str) {
        if matches!(name, "id" | "name" | "form" | "type") {
            self.note_field(e);
        }
    }

    /// `e` has its attributes, or others: its names are noted if a form may give it by them.
    pub fn note_field(&mut self, e: Id) {
        if !self.is_field(e) {
            return;
        }
        self.fields_changed += 1;
        let [id, name, ..] = self.field_attrs;
        let names: [Option<u64>; 2] = [id, name].map(|atom| {
            let found = self.attrs(e).iter().find(|a| a.ns == NS_NONE && a.local == atom);
            found.filter(|a| !a.value.is_empty()).map(|a| name_hash(&a.value))
        });
        for hash in names.into_iter().flatten() {
            if self.field_names.len() < FIELD_NAMES {
                self.field_names.insert(hash);
            }
        }
    }

    /// Whether an element a form may give by name ever had `name` as its `id` or its `name`, as far as is known.
    pub fn field_name(&self, name: &str) -> bool {
        self.field_names.len() >= FIELD_NAMES || self.field_names.contains(&name_hash(name))
    }

    // ---- getElementById's index. ----

    /// The document whose tree `node` is in (NONE out of every document, in a template's contents or a shadow tree).
    fn connected_document(&self, node: Id) -> Id {
        let root = self.root_of(node);
        if self.nodes[root as usize].kind == DOCUMENT { root } else { NONE }
    }

    /// An element's ID: its `id` attribute in no namespace.
    fn element_id(&self, e: Id) -> Option<&str> {
        self.attrs(e).iter().find(|a| a.ns == NS_NONE && a.local == self.id_atom).map(|a| &*a.value)
    }

    /// Before an attribute change that may touch `e`'s ID (`touches`): its document and ID, when it is in one.
    fn id_before(&self, e: Id, touches: bool) -> Option<(Id, Option<String>)> {
        if !touches || self.nodes[e as usize].kind != ELEMENT {
            return None;
        }
        let doc = self.connected_document(e);
        (doc != NONE).then(|| (doc, self.element_id(e).map(str::to_owned)))
    }

    /// After that change: `e` indexed under its new ID instead of the old.
    fn id_after(&mut self, e: Id, before: Option<(Id, Option<String>)>) {
        let Some((doc, old)) = before else { return };
        if old.as_deref() == self.element_id(e) {
            return;
        }
        let new = self.element_id(e).map(str::to_owned);
        if let Some(old) = old {
            self.index_remove(doc, &old, e);
        }
        if let Some(new) = new {
            self.index_add(doc, &new, e);
        }
    }

    /// `root` and its subtree (out of the template contents and shadow trees in it) put in `doc`'s index and `bases`, or
    /// taken out.
    fn index_subtree(&mut self, doc: Id, root: Id, add: bool) {
        let mut found: Vec<(Id, String)> = Vec::new();
        let mut bases = 0;
        for e in std::iter::once(root).chain(self.descendants(root)) {
            if self.nodes[e as usize].kind != ELEMENT {
                continue;
            }
            bases += usize::from(self.is_base(e));
            if let Some(v) = self.element_id(e) {
                found.push((e, v.to_owned()));
            }
        }
        if bases > 0 {
            let kept = self.bases.entry(doc).or_default();
            kept.count = if add { kept.count + bases } else { kept.count.saturating_sub(bases) };
            kept.order = None;
            if kept.count == 0 {
                self.bases.remove(&doc);
            }
        }
        for (e, v) in found {
            if add { self.index_add(doc, &v, e) } else { self.index_remove(doc, &v, e) }
        }
    }

    fn index_add(&mut self, doc: Id, value: &str, e: Id) {
        if value.is_empty() {
            return;
        }
        let map = self.ids.entry(doc).or_default();
        match map.get_mut(value) {
            None => {
                map.insert(value.into(), IdSlot::One(e));
            }
            Some(slot) => match slot {
                IdSlot::One(o) if *o == e => {}
                IdSlot::One(o) => *slot = IdSlot::Many(vec![*o, e]),
                IdSlot::Many(v) => {
                    if !v.contains(&e) {
                        v.push(e);
                    }
                }
            },
        }
    }

    fn index_remove(&mut self, doc: Id, value: &str, e: Id) {
        let Some(map) = self.ids.get_mut(&doc) else { return };
        let Some(slot) = map.get_mut(value) else { return };
        match slot {
            IdSlot::One(o) => {
                if *o == e {
                    map.remove(value);
                }
            }
            IdSlot::Many(v) => {
                v.retain(|&x| x != e);
                if v.len() == 1 {
                    *slot = IdSlot::One(v[0]);
                }
            }
        }
        if map.is_empty() {
            self.ids.remove(&doc);
        }
    }

    fn is_base(&self, e: Id) -> bool {
        self.nodes[e as usize].name == self.base_atom && self.nodes[e as usize].ns == NS_HTML
    }

    /// The first `<base>` with an `href` in `doc`'s tree, whose addresses are read against it: NONE when it has none. The
    /// tree is walked once each time a `<base>` came, went or moved (Blink's Document::ProcessBaseElement walks it then too),
    /// up to the last one, and not at all without any; an `href` is looked at each time. (Before, the tree was walked after
    /// every change of the document, to its end when no `<base>` had an `href`: `<base target=_blank>` made each image
    /// added to a page of 2,000 rows cost 714,000 instructions more.)
    pub fn base_with_href(&mut self, doc: Id) -> Id {
        let Some(count) = self.bases.get(&doc).filter(|b| b.order.is_none()).map(|b| b.count) else {
            return self.first_with_href(doc);
        };
        let (mut order, mut steps) = (Vec::new(), 0);
        for e in self.descendants(doc) {
            if out_of_budget(&mut steps) {
                return NONE;
            }
            if self.is_base(e) {
                order.push(e);
                if order.len() == count {
                    break;
                }
            }
        }
        if let Some(kept) = self.bases.get_mut(&doc) {
            kept.order = Some(order);
        }
        self.first_with_href(doc)
    }

    fn first_with_href(&self, doc: Id) -> Id {
        let known = self.bases.get(&doc).and_then(|b| b.order.as_ref());
        known.and_then(|order| order.iter().copied().find(|&e| self.get_attr_ns(e, NS_NONE, "href").is_some())).unwrap_or(NONE)
    }

    /// Whether `a` comes before `b` in their tree's order.
    fn precedes(&self, a: Id, b: Id) -> bool {
        self.compare_position(a, b) & 4 != 0
    }

    /// The elements of `value` under `root` (`root` itself excluded), in tree order, from the index: None when `root` is
    /// in no document's tree (a fragment, a template's contents, a shadow tree, a detached subtree: walk it), or for
    /// an empty `value`. `first`: the first one only.
    pub fn indexed_by_id(&self, root: Id, value: &str, first: bool) -> Option<Vec<Id>> {
        if value.is_empty() {
            return None;
        }
        let doc = self.connected_document(root);
        if doc == NONE {
            return None;
        }
        let whole = root == doc;
        let found = match self.ids.get(&doc).and_then(|m| m.get(value)) {
            None => Vec::new(),
            Some(IdSlot::One(e)) => {
                if whole || (*e != root && self.contains(root, *e)) { vec![*e] } else { Vec::new() }
            }
            Some(IdSlot::Many(v)) => {
                let mut under: Vec<Id> = v.iter().copied().filter(|&e| whole || (e != root && self.contains(root, e))).collect();
                if first {
                    let best = under.iter().copied().reduce(|a, b| if self.precedes(b, a) { b } else { a });
                    under = best.into_iter().collect();
                } else {
                    under.sort_by(|&a, &b| {
                        if a == b {
                            std::cmp::Ordering::Equal
                        } else if self.precedes(a, b) {
                            std::cmp::Ordering::Less
                        } else {
                            std::cmp::Ordering::Greater
                        }
                    });
                }
                under
            }
        };
        #[cfg(test)]
        if CHECK_ID_INDEX.with(|c| c.get()) {
            let walked: Vec<Id> =
                self.descendants(root).filter(|&e| self.kind(e) == ELEMENT && self.element_id(e) == Some(value)).collect();
            let walked = if first { walked.into_iter().take(1).collect() } else { walked };
            assert_eq!(found, walked, "the id index's elements of {value:?} under {root} are the walk's");
        }
        Some(found)
    }

    /// getElementById on a document (or `root` anywhere): the first element of that ID in tree order, NONE for none.
    pub fn element_by_id(&self, root: Id, value: &str) -> Id {
        match self.indexed_by_id(root, value, true) {
            Some(found) => found.first().copied().unwrap_or(NONE),
            None => self.descendants(root).find(|&e| self.kind(e) == ELEMENT && self.element_id(e) == Some(value)).unwrap_or(NONE),
        }
    }

    // ---- Changing. ----

    /// Puts `node` (taken out of where it was) into `parent` before `child` (NONE: last). No validity check: the
    /// JavaScript surface does the DOM's, with its exceptions.
    pub fn insert(&mut self, parent: Id, node: Id, child: Id) {
        if self.nodes[node as usize].kind == FRAGMENT {
            // A fragment's children, in order.
            while self.nodes[node as usize].first != NONE {
                let first = self.nodes[node as usize].first;
                self.insert(parent, first, child);
            }
            // Empty now: a parser's fragment nobody holds is freed with the next `reclaim`.
            self.note_detached(node);
            return;
        }
        self.strengthen(node);
        self.strengthen(parent);
        self.remove(node);
        let prev = if child == NONE { self.nodes[parent as usize].last } else { self.nodes[child as usize].prev };
        {
            let n = &mut self.nodes[node as usize];
            n.parent = parent;
            n.prev = prev;
            n.next = child;
        }
        if prev == NONE {
            self.nodes[parent as usize].first = node;
        } else {
            self.nodes[prev as usize].next = node;
        }
        if child == NONE {
            self.nodes[parent as usize].last = node;
        } else {
            self.nodes[child as usize].prev = node;
        }
        self.adopt(node, self.nodes[parent as usize].owner_of(parent));
        let doc = self.connected_document(parent);
        if doc != NONE {
            self.index_subtree(doc, node, true);
        }
        self.moved(node);
        self.changed_insert(parent, node);
    }

    /// Takes `node` out of its parent.
    pub fn remove(&mut self, node: Id) {
        if self.nodes[node as usize].parent == NONE {
            return;
        }
        self.strengthen(node);
        let n = self.nodes[node as usize];
        // Out of its document's tree: its ids and bases too (a subtree out of every document has none indexed).
        let doc = self.connected_document(n.parent);
        if doc != NONE && (self.ids.get(&doc).is_some_and(|m| !m.is_empty()) || self.bases.contains_key(&doc)) {
            self.index_subtree(doc, node, false);
        }
        self.changed_remove(n.parent, node);
        if n.prev == NONE {
            self.nodes[n.parent as usize].first = n.next;
        } else {
            self.nodes[n.prev as usize].next = n.next;
        }
        if n.next == NONE {
            self.nodes[n.parent as usize].last = n.prev;
        } else {
            self.nodes[n.next as usize].prev = n.prev;
        }
        let m = &mut self.nodes[node as usize];
        m.parent = NONE;
        m.prev = NONE;
        m.next = NONE;
        self.moved(node);
        self.note_detached(node);
    }

    /// `node` was put in a tree, or taken out of one.
    fn moved(&mut self, node: Id) {
        self.version += 1;
        self.nodes_moved += 1;
        self.elements_moved += (self.kind(node) == ELEMENT) as u64;
    }

    // ---- Freeing. ----

    /// `root` has no parent any more: its subtree is looked at by the next `reclaim`. The roots put back in a tree
    /// since are dropped from the list once it grows past its cap (a host that never reclaims keeps it bounded by the
    /// nodes really out of a tree).
    pub(crate) fn note_detached(&mut self, root: Id) {
        self.detached.push(root);
        if self.detached.len() > self.detached_cap {
            let noted = std::mem::take(&mut self.detached);
            self.detached = self.noted_roots(noted);
            self.detached_cap = (self.detached.len() * 2).max(DETACHED_CAP);
        }
    }

    /// The roots of the subtrees the `noted` nodes are in now, once each: a node put back in a document's tree since
    /// is no one's to free, a node put in another subtree out of every document has that subtree looked at.
    fn noted_roots(&self, mut noted: Vec<Id>) -> Vec<Id> {
        for id in noted.iter_mut() {
            if self.nodes[*id as usize].flags & FREE != 0 {
                *id = NONE;
                continue;
            }
            let root = self.outer_root(*id);
            // A document noted itself (a parser's scratch one) is looked at; one reached from a node noted is not.
            *id = if root != *id && self.nodes[root as usize].kind == DOCUMENT { NONE } else { root };
        }
        noted.retain(|&id| id != NONE);
        noted.sort_unstable();
        noted.dedup();
        noted
    }

    /// Script reached `id` (a wrapper was made for it): its subtree is kept whole while the wrapper lives. The root of
    /// its WEAK subtree when it is in one (the new wrapper is held weakly with the others), NONE otherwise; a subtree
    /// out of every document is noted, for `reclaim` to report it held (or free it, its wrappers collected).
    pub fn hold(&mut self, id: Id) -> Id {
        let Some(n) = self.nodes.get_mut(id as usize) else { return NONE };
        if id == NONE || n.flags & FREE != 0 {
            return NONE;
        }
        n.flags |= HELD;
        if n.flags & WEAK != 0 {
            return self.outer_root(id);
        }
        if self.weak_wrappers {
            let root = self.outer_root(id);
            if self.nodes[root as usize].kind != DOCUMENT {
                self.note_detached(root);
            }
        }
        NONE
    }

    /// The script side found `id`'s wrapper collected: nothing holds the node any more, and its subtree is looked at
    /// again by the next `reclaim`.
    pub fn unhold(&mut self, id: Id) {
        let Some(n) = self.nodes.get_mut(id as usize) else { return };
        if id == NONE || n.flags & FREE != 0 {
            return;
        }
        n.flags &= !HELD;
        let root = self.outer_root(id);
        if self.nodes[root as usize].kind != DOCUMENT {
            self.note_detached(root);
        }
    }

    /// `id`'s subtree made strong again when it is WEAK (its wrappers to be held strongly: something else than its own
    /// wrappers reaches it now): its root, NONE when it was not WEAK.
    pub fn promote(&mut self, id: Id) -> Id {
        if id == NONE || (id as usize) >= self.nodes.len() {
            return NONE;
        }
        self.strengthen(id)
    }

    /// When `id` is in a WEAK subtree, about to change or be reached otherwise: the subtree is strong again, its root
    /// noted for `reclaim` (which weakens it again while still out of every document) and given to the script side
    /// (`take_promoted`), which holds its wrappers strongly before any script runs. Its root, or NONE.
    fn strengthen(&mut self, id: Id) -> Id {
        if self.nodes[id as usize].flags & WEAK == 0 {
            return NONE;
        }
        let root = self.outer_root(id);
        self.mark_tree(root, false);
        self.promoted.push(root);
        self.note_detached(root);
        root
    }

    /// Sets or clears WEAK on `root`'s subtree, with the contents of the templates in it.
    fn mark_tree(&mut self, root: Id, weak: bool) {
        let mut tops = vec![root];
        while let Some(top) = tops.pop() {
            let mut at = top;
            while at != NONE {
                let n = &mut self.nodes[at as usize];
                if weak {
                    n.flags |= WEAK;
                } else {
                    n.flags &= !WEAK;
                }
                if n.flags & TEMPLATE != 0
                    && let Some(&contents) = self.templates.get(&at)
                {
                    tops.push(contents);
                }
                at = self.following(top, at);
            }
        }
    }

    /// Whether the script side should ask its engine for a collection now (and the count starts again): the subtrees made
    /// WEAK since it last did hold more than `COLLECT_AFTER` nodes, or half the live ones. Their wrappers go only when the
    /// engine collects, and an engine clears weak references in a full collection only, which a busy page's allocations
    /// may not bring for minutes (V8's): until then the subtrees stay in the arena.
    pub fn take_collect_advice(&mut self) -> bool {
        if self.weak_owed < COLLECT_AFTER.max(self.live_nodes() / 2) {
            return false;
        }
        self.weak_owed = 0;
        true
    }

    /// The roots of the WEAK subtrees a change made strong again since the last call.
    pub fn take_promoted(&mut self) -> Vec<Id> {
        std::mem::take(&mut self.promoted)
    }

    /// Frees the subtrees taken out of their trees that nothing can reach any more, and gives their ids back (the script
    /// side forgets what it kept by them). Called where no script runs (between the host's calls), so that no raw id
    /// is on a stack: a subtree is kept whole when one of its nodes is held (script may walk to any other from it), hosts
    /// a shadow tree, or is put back in a tree. Its nodes' texts and attributes are freed now and their slots given again
    /// at once; their ids are given again once `QUARANTINE` passed.
    ///
    /// `keep`: nodes the script side keeps by raw id for now (a range's boundary, the hovered or focused element): a
    /// subtree with one of them is kept for this pass only, and looked at again by the next.
    ///
    /// With `weak_wrappers`, a subtree kept only by its held nodes is reported in `held_report` and becomes WEAK: the
    /// script side holds its wrappers weakly, and unholds each node whose wrapper was collected, so that the subtree
    /// is freed by a later pass once script holds none of them.
    pub fn reclaim(&mut self, now: std::time::Instant, keep: &[Id]) -> Vec<Id> {
        while let Some(&(id, at)) = self.quarantine.front() {
            if now.saturating_duration_since(at) < QUARANTINE {
                break;
            }
            self.quarantine.pop_front();
            self.free.push(id);
        }
        let mut keep = keep.to_vec();
        keep.sort_unstable();
        let noted = std::mem::take(&mut self.detached);
        let roots = self.noted_roots(noted);
        self.held_report.clear();
        let mut freed = Vec::new();
        let mut held = Vec::new();
        let mut again = Vec::new();
        for root in roots {
            if self.nodes[root as usize].flags & FREE != 0 || self.pages.iter().any(|p| p.root == root) {
                continue;
            }
            let start = freed.len();
            held.clear();
            let (what, weak) = self.subtree_to_free(root, &keep, &mut freed, &mut held);
            match what {
                Subtree::Free => {
                    for i in start..freed.len() {
                        let id = freed[i];
                        self.release(id);
                        self.quarantine.push_back((id, now));
                    }
                    continue;
                }
                Subtree::Held if self.weak_wrappers => {
                    for i in start..freed.len() {
                        self.nodes[freed[i] as usize].flags |= WEAK;
                    }
                    self.weak_owed += freed.len() - start;
                    self.held_report.extend_from_slice(&[root, HOLD_WEAKLY, held.len() as u32]);
                    self.held_report.extend_from_slice(&held);
                    freed.truncate(start);
                    continue;
                }
                Subtree::Kept => again.push(root),
                Subtree::Held | Subtree::Pinned => {}
            }
            if weak {
                for i in start..freed.len() {
                    self.nodes[freed[i] as usize].flags &= !WEAK;
                }
                self.held_report.extend_from_slice(&[root, HOLD_STRONGLY, 0]);
            }
            freed.truncate(start);
        }
        self.detached.extend(again);
        freed
    }

    /// `root`'s nodes, with the contents of the templates among them, into `out`, and the held ones into `held`: what
    /// becomes of the subtree, and whether it is WEAK. `root` is a document or a subtree's root out of every one.
    fn subtree_to_free(&self, root: Id, keep: &[Id], out: &mut Vec<Id>, held: &mut Vec<Id>) -> (Subtree, bool) {
        // A shadow root or a template's contents is reached from its element (never noted itself: `outer_root`).
        let mut pinned = self.outer.contains_key(&root);
        let mut kept = false;
        let mut weak = false;
        let mut tops = vec![root];
        while let Some(top) = tops.pop() {
            for id in std::iter::once(top).chain(self.descendants(top)) {
                let n = &self.nodes[id as usize];
                if n.flags & HELD != 0 {
                    held.push(id);
                }
                weak |= n.flags & WEAK != 0;
                pinned |= self.shadows.contains_key(&id);
                kept |= keep.binary_search(&id).is_ok();
                if n.flags & TEMPLATE != 0
                    && let Some(&contents) = self.templates.get(&id)
                {
                    tops.push(contents);
                }
                out.push(id);
            }
        }
        let what = if pinned || (!held.is_empty() && self.nodes[root as usize].kind == DOCUMENT) {
            Subtree::Pinned
        } else if kept {
            Subtree::Kept
        } else if !held.is_empty() {
            Subtree::Held
        } else {
            Subtree::Free
        };
        (what, weak)
    }

    /// Frees one node: its text or attributes, what the maps keep by it, its host id; it is FREE, every link NONE.
    fn release(&mut self, id: Id) {
        let n = self.nodes[id as usize];
        match n.kind {
            TEXT | CDATA | COMMENT | PROCESSING_INSTRUCTION => {
                self.texts[n.data as usize] = String::new();
                self.free_texts.push(n.data);
            }
            ELEMENT => {
                self.attrs[n.data as usize] = Vec::new();
                self.free_attrs.push(n.data);
            }
            _ => {}
        }
        if n.flags & TEMPLATE != 0
            && let Some(contents) = self.templates.remove(&id)
            && self.outer.get(&contents) == Some(&id)
        {
            self.outer.remove(&contents);
        }
        self.outer.remove(&id);
        self.ns_uris.remove(&id);
        self.stated.remove(&id);
        if n.kind == DOCTYPE {
            self.doctype_ids.remove(&id);
        }
        if n.kind == DOCUMENT {
            self.quirks.remove(&id);
            self.html_documents.remove(&id);
            self.ids.remove(&id);
            self.bases.remove(&id);
            self.inert_of.remove(&id);
            if let Some(inert) = self.inert.remove(&id) {
                self.inert_of.insert(inert, NONE);
                self.note_detached(inert);
            }
        }
        for page in &mut self.pages {
            page.host_ids.remove(id);
            if page.pending_raw == Some(id) {
                page.pending_raw = None;
            }
        }
        self.nodes[id as usize] = Node { flags: FREE, ..Node::default() };
    }

    /// How many nodes are in use (not free, not in quarantine), the document's and the rest.
    pub fn live_nodes(&self) -> usize {
        self.nodes.len() - 1 - self.free.len() - self.quarantine.len()
    }

    /// Gives `node` and its subtree to `document` (`adoptNode`'s tree part), the contents of the templates in it to the
    /// document of `document`'s. From a stack: templates are nested as deep as a page likes. What the subtree has for
    /// script to see to (`brings`), so that the rows a page clones from a template by the thousand cost it no look at
    /// each of their nodes.
    pub fn adopt(&mut self, node: Id, document: Id) -> u32 {
        if self.nodes[node as usize].owner == document {
            return 0;
        }
        let brings = self.brings(node);
        let mut tops = vec![(node, document)];
        while let Some((top, document)) = tops.pop() {
            if self.nodes[top as usize].owner == document {
                continue;
            }
            let subtree: Vec<Id> = std::iter::once(top).chain(self.descendants(top)).collect();
            for id in subtree {
                self.nodes[id as usize].owner = document;
                if self.nodes[id as usize].flags & TEMPLATE != 0
                    && let Some(&contents) = self.templates.get(&id)
                {
                    let inert = self.inert_document(document);
                    tops.push((contents, inert));
                }
            }
        }
        brings
    }

    /// What script has to see to when `top`'s subtree (not the contents of its templates) comes from another document:
    /// `BRINGS_IMG` and those after it.
    pub fn brings(&self, top: Id) -> u32 {
        let (img, image) = (self.atoms.find("img"), self.atoms.find("image"));
        let (video, audio) = (self.atoms.find("video"), self.atoms.find("audio"));
        let mut brings = 0;
        for id in std::iter::once(top).chain(self.descendants(top)) {
            let node = &self.nodes[id as usize];
            if node.flags & HELD != 0 {
                brings |= BRINGS_WRAPPER;
            }
            if node.kind != ELEMENT {
                continue;
            }
            if node.ns == NS_HTML && Some(node.name) == img {
                brings |= BRINGS_IMG;
            }
            if node.ns == NS_HTML && (Some(node.name) == video || Some(node.name) == audio) {
                brings |= BRINGS_MEDIA;
            }
            if (node.ns == NS_SVG && Some(node.name) == image) || self.get_attr_ns(id, NS_NONE, "style").is_some_and(|style| style.contains("url(")) {
                brings |= BRINGS_PICTURE;
            }
            if !self.shadows.is_empty() && self.shadows.contains_key(&id) {
                brings |= BRINGS_SHADOW;
            }
        }
        brings
    }

    pub fn set_data(&mut self, id: Id, text: &str) {
        let n = self.nodes[id as usize];
        if !matches!(n.kind, TEXT | CDATA | COMMENT | PROCESSING_INSTRUCTION) {
            return;
        }
        self.texts[n.data as usize] = text.to_string();
        self.version += 1;
        self.changed_data(id);
    }

    /// `text` added at the end of a text-like node's data, in place: what the parser adds (a text node set anew for each
    /// character was copied whole each time, quadratic in its length: a page's 600 KB inline script took 30 s).
    pub fn push_data(&mut self, id: Id, text: &str) {
        let n = self.nodes[id as usize];
        if !matches!(n.kind, TEXT | CDATA | COMMENT | PROCESSING_INSTRUCTION) {
            return;
        }
        self.texts[n.data as usize].push_str(text);
        self.version += 1;
        self.changed_data(id);
    }

    /// `textContent = text` on an element or fragment: its children replaced by one text node (none for "").
    pub fn set_text_content(&mut self, id: Id, text: &str) -> Id {
        match self.kind(id) {
            ELEMENT | FRAGMENT => {
                self.record_pause += 1;
                while self.nodes[id as usize].first != NONE {
                    let first = self.nodes[id as usize].first;
                    self.remove(first);
                }
                #[cfg(test)]
                crate::panics::trip("set_text_content, its children gone");
                let owner = self.nodes[id as usize].owner;
                let created = if text.is_empty() {
                    NONE
                } else {
                    let t = self.create_text_like(owner, TEXT, text);
                    self.insert(id, t, NONE);
                    t
                };
                self.record_pause -= 1;
                self.version += 1;
                self.changed_text(id, created, text);
                created
            }
            _ => {
                self.set_data(id, text);
                NONE
            }
        }
    }

    /// A copy of `id` (and its subtree when `deep`), owned by `owner` (`cloneNode`, `importNode`). From a stack, each
    /// node made in the recursion's order (a template's content, then the children): `cloneNode(true)` of a subtree a
    /// script nested 3,000 deep overflowed a thread of 1 MiB (audit of 2026-11-25, N4).
    pub fn clone_node(&mut self, id: Id, deep: bool, owner: Id) -> Id {
        let copy = self.clone_one(id, owner);
        if !deep {
            return copy;
        }
        // What is left to copy: a node, the copy it goes in, the owner of its copy.
        let mut work: Vec<(Id, Id, Id)> = Vec::new();
        self.push_clone_children(id, copy, owner, &mut work);
        let mut steps = 0;
        while let Some((source, parent, doc)) = work.pop() {
            if out_of_budget(&mut steps) {
                break;
            }
            let c = self.clone_one(source, doc);
            self.insert(parent, c, NONE);
            self.push_clone_children(source, c, doc, &mut work);
        }
        copy
    }

    /// What a deep copy of `source` (made as `copy`) still copies, last first (a stack): its template's content into the
    /// copy's, then its children into the copy (a document's owned by its copy).
    fn push_clone_children(&self, source: Id, copy: Id, owner: Id, work: &mut Vec<(Id, Id, Id)>) {
        let kind = self.nodes[source as usize].kind;
        let mut items: Vec<(Id, Id, Id)> = Vec::new();
        if kind == ELEMENT {
            if let (Some(&from), Some(&to)) = (self.templates.get(&source), self.templates.get(&copy)) {
                let inert = self.nodes[to as usize].owner;
                items.extend(self.children(from).map(|k| (k, to, inert)));
            }
        }
        let doc = if kind == DOCUMENT { copy } else { owner };
        items.extend(self.children(source).map(|k| (k, copy, doc)));
        work.extend(items.into_iter().rev());
    }

    /// A copy of `id` alone, owned by `owner`.
    fn clone_one(&mut self, id: Id, owner: Id) -> Id {
        let n = self.nodes[id as usize];
        let copy = match n.kind {
            ELEMENT => {
                let (prefix, local) = (self.prefix(id).to_string(), self.local_name(id).to_string());
                let c = self.create_element(owner, n.ns, &prefix, &local);
                if n.ns == NS_OTHER {
                    let uri = self.namespace_uri(id).to_string();
                    self.set_ns_uri(c, &uri);
                }
                let attrs = self.attrs(id).to_vec();
                *self.attrs_mut(c) = attrs;
                self.note_field(c);
                c
            }
            TEXT | CDATA | COMMENT => {
                let text = self.data(id).to_string();
                self.create_text_like(owner, n.kind, &text)
            }
            PROCESSING_INSTRUCTION => {
                let (target, text) = (self.local_name(id).to_string(), self.data(id).to_string());
                self.create_processing_instruction(owner, &target, &text)
            }
            DOCTYPE => {
                let name = self.local_name(id).to_string();
                let (public, system) = self.doctype_ids.get(&id).cloned().unwrap_or_default();
                self.create_doctype(owner, &name, &public, &system)
            }
            FRAGMENT => self.create_fragment(owner),
            _ => self.create_document(),
        };
        copy
    }

    // ---- What changed, for the host (its document only). ----
    //
    // The host sees the flat tree: an element with a shadow root shows that root's children in place of its own (a
    // `<slot>` shows the host's children assigned to it, else its own); what is in a shadow root whose host the host
    // sees is the host's to see too. Each element says the tree it is in (`"s"`, its shadow host's id; none in the
    // document's), and a shadow host that it is one (`"h"`, the style sheets its root adopted): the page's style sheets
    // style one tree each. (Slots assigned by hand, `slot.assign()`, are not followed.)

    /// Whether a host sees this node: in a document one shows, or in a shadow tree whose host it sees. What is recorded
    /// next is that page's.
    fn shown(&mut self, id: Id) -> bool {
        let mut at = id;
        for _ in 0..64 {
            let root = self.root_of(at);
            if root == self.main {
                self.on = 0;
                return !self.pages.is_empty();
            }
            if self.pages.len() > 1
                && let Some(page) = self.pages.iter().position(|p| p.root == root)
            {
                self.on = page;
                return true;
            }
            match self.shadow_host(root) {
                Some(host) => at = host,
                None => return false,
            }
        }
        false
    }

    /// The element a shadow root is attached to.
    fn shadow_host(&self, root: Id) -> Option<Id> {
        self.outer.get(&root).copied().filter(|h| self.shadows.get(h) == Some(&root))
    }

    /// The tree a node is in, as the host knows it: its shadow host's id, 0 for one in no shadow tree.
    fn tree_of(&mut self, id: Id) -> i64 {
        if self.shadows.is_empty() {
            return 0;
        }
        let root = self.root_of(id);
        self.shadow_host(root).map_or(0, |host| self.host_id(host))
    }

    /// The slot of the shadow tree `root` that a child of its host is assigned to by name: the first of that name.
    fn slot_for(&self, root: Id, child: Id) -> Option<Id> {
        let name = if self.kind(child) == ELEMENT { self.attr_text(child, "slot") } else { String::new() };
        self.descendants(root).find(|&s| self.is_html(s, "slot") && self.attr_text(s, "name") == name)
    }

    /// An attribute's value, empty without it.
    fn attr_text(&self, id: Id, name: &str) -> String {
        self.attrs(id).iter().find(|a| self.qualified(a) == name).map(|a| a.value.to_string()).unwrap_or_default()
    }

    /// Whether a slot shows nodes assigned to it, not its own children.
    fn shows_assigned(&self, id: Id) -> bool {
        self.is_html(id, "slot") && self.shown_children(id).first().is_some_and(|&c| self.nodes[c as usize].parent != id)
    }

    /// The slots of the shadow tree `root` sent again as they are now: what is assigned to them changed.
    fn resend_slots(&mut self, root: Id) {
        let slots: Vec<Id> = self.descendants(root).filter(|&s| self.is_html(s, "slot")).collect();
        for slot in slots {
            if let Some((parent, before)) = self.shown_place(slot) {
                self.record_insert(parent, slot, before);
            }
        }
    }

    /// An element the host has, sent again whole as it is now where it is.
    pub fn resend(&mut self, id: Id) {
        self.version += 1;
        if self.record_pause > 0 || self.muted || !self.shown(id) {
            return;
        }
        if let Some((parent, before)) = self.shown_place(id) {
            self.record_insert(parent, id, before);
        }
    }

    /// Where the host sees a node: its parent there and the node after it.
    fn shown_place(&self, id: Id) -> Option<(Id, Option<Id>)> {
        let parent = self.nodes[id as usize].parent;
        match self.shadows.get(&parent) {
            Some(&root) => self.slot_for(root, id).map(|slot| (slot, self.assigned_after(slot, id))),
            None => self.shown_parent(parent).map(|p| (p, self.shown_after(id))),
        }
    }

    /// The next sibling the host knows of a node (it does not see comments and the like).
    fn shown_after(&self, node: Id) -> Option<Id> {
        let mut next = self.nodes[node as usize].next;
        while next != NONE && !matches!(self.kind(next), ELEMENT | TEXT | CDATA) {
            next = self.nodes[next as usize].next;
        }
        (next != NONE).then_some(next)
    }

    /// The node after `node` among those a slot shows.
    fn assigned_after(&self, slot: Id, node: Id) -> Option<Id> {
        let shown = self.shown_children(slot);
        let at = shown.iter().position(|&c| c == node)?;
        shown[at + 1..].iter().copied().find(|&c| matches!(self.kind(c), ELEMENT | TEXT | CDATA))
    }

    /// The style sheets the tree under `root` (a shadow root, or a document a host shows) adopted.
    pub fn adopt_sheets(&mut self, root: Id, sheets: Vec<u32>) {
        let host = self.shadow_host(root);
        if self.adopted.get(&root).map_or(sheets.is_empty(), |known| *known == sheets) || (host.is_none() && self.page_at(root).is_none()) {
            return;
        }
        self.version += 1;
        self.adopted.insert(root, sheets);
        if self.shown(host.unwrap_or(root)) {
            let list = self.adopted_list(root);
            let i = host.map(|h| format!("\"i\":{},", self.host_id(h))).unwrap_or_default();
            self.record(format!("{{\"o\":\"adopt\",{i}\"l\":{list}}}"));
        }
    }

    /// A constructed style sheet's text, `sheet` its number.
    pub fn set_sheet_text(&mut self, sheet: u32, text: &str) {
        self.version += 1;
        self.sheet_texts.insert(sheet, text.to_string());
        for page in 0..self.pages.len() {
            if self.pages[page].sheets_sent.remove(&sheet) {
                self.on = page;
                self.send_sheet(sheet);
            }
        }
    }

    fn send_sheet(&mut self, sheet: u32) {
        if let Some(text) = self.sheet_texts.get(&sheet)
            && self.pages[self.on].sheets_sent.insert(sheet)
        {
            let record = format!("{{\"o\":\"sheet\",\"i\":{sheet},\"x\":{}}}", json(text));
            self.record(record);
        }
    }

    /// The numbers of the sheets a tree adopted, as a JSON array; those the host does not have sent before.
    fn adopted_list(&mut self, root: Id) -> String {
        let sheets = self.adopted.get(&root).cloned().unwrap_or_default();
        for &sheet in &sheets {
            self.send_sheet(sheet);
        }
        format!("[{}]", sheets.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
    }

    /// `host` gets its shadow root: what the host saw of its own children is no longer shown (the root's are, as they
    /// come).
    pub fn attach_shadow(&mut self, host: Id, root: Id) {
        // A subtree hosting a shadow tree is never freed (`Subtree::Pinned`): its wrappers strong again.
        self.strengthen(host);
        self.version += 1;
        if self.shown(host) && self.record_pause == 0 && !self.muted && self.kind(host) == ELEMENT {
            let shown: Vec<Id> = self.children(host).filter(|&c| matches!(self.kind(c), ELEMENT | TEXT | CDATA)).collect();
            let p = self.host_id(host);
            for c in shown {
                let i = self.host_id(c);
                self.record(format!("{{\"o\":\"remove\",\"p\":{p},\"i\":{i}}}"));
            }
            self.record(format!("{{\"o\":\"shadow\",\"i\":{p}}}"));
        }
        self.shadows.insert(host, root);
        self.outer.insert(root, host);
    }

    /// Where the host sees a node's children: a shadow root's are its host's; None for an element whose own children
    /// the host does not see (it has a shadow root).
    fn shown_parent(&self, parent: Id) -> Option<Id> {
        if self.shadows.contains_key(&parent) {
            return None;
        }
        Some(self.shadow_host(parent).unwrap_or(parent))
    }

    /// The children the host sees of an element: its shadow root's when it has one, a slot's assigned nodes (else its
    /// own), its own otherwise.
    fn shown_children(&self, id: Id) -> Vec<Id> {
        if let Some(&root) = self.shadows.get(&id) {
            return self.children(root).collect();
        }
        if self.is_html(id, "slot") {
            let root = self.root_of(id);
            if let Some(host) = self.shadow_host(root) {
                let name = self.attr_text(id, "name");
                let assigned: Vec<Id> = self
                    .children(host)
                    .filter(|&c| match self.kind(c) {
                        ELEMENT => self.attr_text(c, "slot") == name,
                        TEXT | CDATA => name.is_empty(),
                        _ => false,
                    })
                    .collect();
                // (A slot after another of its name has none.)
                if assigned.first().is_some_and(|&c| self.slot_for(root, c) != Some(id)) {
                    return self.children(id).collect();
                }
                if !assigned.is_empty() {
                    return assigned;
                }
            }
        }
        self.children(id).collect()
    }

    fn host_id(&mut self, id: Id) -> i64 {
        let page = &mut self.pages[self.on];
        if let Some(h) = page.host_ids.host(id) {
            return h;
        }
        let h = page.next_host_id;
        page.next_host_id -= 1;
        page.host_ids.set(id, h);
        h
    }

    /// The host's view of a node: an element, a script or style with its raw text, a text node; false for what the host
    /// does not show (comments, processing instructions, doctypes). From a stack, in the recursion's order (each node's
    /// host id given in pre-order): a subtree a script nests thousands deep overflowed the stack (audit of 2026-11-25, N4).
    /// `id` as the hosts read a node (JSON), its elements no deeper than `RECORD_DEPTH`: one at that depth is written
    /// without what it holds, and put in `deferred` for that to come in records of its own.
    fn host_node(&mut self, id: Id, out: &mut String, deferred: &mut Vec<Id>) -> bool {
        use std::fmt::Write;
        /// A node to write, or the end of an element's children.
        enum Step {
            /// (With the tree it is in.)
            Node(Id, i64),
            Close,
        }
        let shown = |kind| matches!(kind, TEXT | CDATA | ELEMENT);
        if !shown(self.nodes[id as usize].kind) {
            return false;
        }
        let mut steps = vec![Step::Node(id, self.tree_of(id))];
        // Whether the next child of each open element is its first (no comma before it).
        let mut firsts: Vec<bool> = Vec::new();
        while let Some(step) = steps.pop() {
            let (id, tree) = match step {
                Step::Close => {
                    out.push_str("]}");
                    firsts.pop();
                    continue;
                }
                Step::Node(id, tree) => (id, tree),
            };
            let n = self.nodes[id as usize];
            if !shown(n.kind) {
                continue;
            }
            if let Some(first) = firsts.last_mut() {
                if !*first {
                    out.push(',');
                }
                *first = false;
            }
            let h = self.host_id(id);
            if n.kind != ELEMENT {
                let _ = write!(out, "{{\"i\":{h},\"x\":{}}}", json(self.data(id)));
                continue;
            }
            let tag = self.local_name(id).to_string();
            let _ = write!(out, "{{\"i\":{h},\"t\":{},\"a\":{{", json(&tag));
            let attrs: Vec<(String, String)> = self.attrs(id).iter().map(|a| (self.qualified(a).into_owned(), a.value.to_string())).collect();
            for (k, (name, value)) in attrs.iter().enumerate() {
                let _ = write!(out, "{}{}:{}", if k > 0 { "," } else { "" }, json(name), json(value));
            }
            out.push('}');
            if tree != 0 {
                let _ = write!(out, ",\"s\":{tree}");
            }
            let root = self.shadows.get(&id).copied();
            if let Some(root) = root {
                let _ = write!(out, ",\"h\":{}", self.adopted_list(root));
            }
            if n.ns == NS_HTML && (tag == "script" || tag == "style") {
                let _ = write!(out, ",\"r\":{}}}", json(&self.text_content(id)));
                continue;
            }
            out.push_str(",\"c\":[");
            if firsts.len() + 1 >= RECORD_DEPTH {
                out.push_str("]}");
                if !self.shown_children(id).is_empty() {
                    deferred.push(id);
                }
                continue;
            }
            firsts.push(true);
            steps.push(Step::Close);
            let shown = self.shown_children(id);
            let under = match shown.first() {
                _ if root.is_some() => h,
                Some(&c) if self.nodes[c as usize].parent != id => self.tree_of(c),
                _ => tree,
            };
            steps.extend(shown.into_iter().rev().map(|c| Step::Node(c, under)));
        }
        true
    }

    fn raw_parent(&self, id: Id) -> Option<Id> {
        let p = self.nodes[id as usize].parent;
        (p != NONE && (self.is_html(p, "script") || self.is_html(p, "style"))).then_some(p)
    }

    fn record_raw(&mut self, element: Id) {
        let h = self.host_id(element);
        let text = self.text_content(element);
        self.record(format!("{{\"o\":\"raw\",\"i\":{h},\"x\":{}}}", json(&text)));
    }

    fn changed_insert(&mut self, parent: Id, node: Id) {
        if self.record_pause > 0 || self.muted || !self.shown(parent) {
            return;
        }
        if self.is_html(parent, "script") || self.is_html(parent, "style") {
            return self.record_raw(parent);
        }
        if let Some(&root) = self.shadows.get(&parent) {
            return self.slotted_insert(root, node);
        }
        if self.shows_assigned(parent) {
            return;
        }
        let Some(shown) = self.shown_parent(parent) else { return };
        self.record_insert(shown, node, self.shown_after(node));
    }

    /// A shadow host's child came: put where the slot it is assigned to shows it (that slot's own children gone, if
    /// they were shown).
    fn slotted_insert(&mut self, root: Id, node: Id) {
        if !matches!(self.kind(node), ELEMENT | TEXT | CDATA) {
            return;
        }
        let Some(slot) = self.slot_for(root, node) else { return };
        let p = self.host_id(slot);
        if self.shown_children(slot).len() == 1 {
            let own: Vec<Id> = self.children(slot).filter(|&c| matches!(self.kind(c), ELEMENT | TEXT | CDATA)).collect();
            for c in own {
                let i = self.host_id(c);
                self.record(format!("{{\"o\":\"remove\",\"p\":{p},\"i\":{i}}}"));
            }
        }
        self.record_insert(slot, node, self.assigned_after(slot, node));
    }

    /// A shadow host's child leaves (it is still there): out of the slot that shows it, whose own children are shown
    /// again if it was the last one there.
    fn slotted_remove(&mut self, root: Id, node: Id) {
        let Some(slot) = self.slot_for(root, node) else { return };
        let (p, i) = (self.host_id(slot), self.host_id(node));
        let last = self.shown_children(slot).len() == 1;
        self.record(format!("{{\"o\":\"remove\",\"p\":{p},\"i\":{i}}}"));
        if last {
            for c in self.children(slot).collect::<Vec<_>>() {
                self.record_insert(slot, c, None);
            }
        }
    }

    /// `node` put under `shown` before `before`, as the host sees them.
    fn record_insert(&mut self, shown: Id, node: Id, before: Option<Id>) {
        let mut n = String::new();
        let mut deferred = Vec::new();
        if !self.host_node(node, &mut n, &mut deferred) {
            return;
        }
        let p = self.host_id(shown);
        let b = before.map_or("null".to_string(), |b| self.host_id(b).to_string());
        self.record(format!("{{\"o\":\"insert\",\"p\":{p},\"b\":{b},\"n\":{n}}}"));
        // What is under the elements at RECORD_DEPTH: each of their children appended in a record of its own, the
        // parents' before what is under them.
        let mut waiting = std::collections::VecDeque::from(deferred);
        while let Some(parent) = waiting.pop_front() {
            let p = self.host_id(parent);
            for child in self.shown_children(parent) {
                let (mut n, mut deeper) = (String::new(), Vec::new());
                if self.host_node(child, &mut n, &mut deeper) {
                    self.record(format!("{{\"o\":\"insert\",\"p\":{p},\"b\":null,\"n\":{n}}}"));
                    waiting.extend(deeper);
                }
            }
        }
    }

    fn changed_remove(&mut self, parent: Id, node: Id) {
        if self.record_pause > 0 || self.muted || !self.shown(parent) || !matches!(self.kind(node), ELEMENT | TEXT | CDATA) {
            return;
        }
        if self.is_html(parent, "script") || self.is_html(parent, "style") {
            // After the removal: the parent's new text.
            self.pages[self.on].pending_raw = Some(parent);
            return;
        }
        if let Some(&root) = self.shadows.get(&parent) {
            return self.slotted_remove(root, node);
        }
        if self.shows_assigned(parent) {
            return;
        }
        let Some(shown) = self.shown_parent(parent) else { return };
        let (p, i) = (self.host_id(shown), self.host_id(node));
        self.record(format!("{{\"o\":\"remove\",\"p\":{p},\"i\":{i}}}"));
    }

    fn changed_attr(&mut self, id: Id, name: &str, value: Option<&str>) {
        self.version += 1;
        if self.record_pause > 0 || self.muted || !self.shown(id) {
            return;
        }
        let h = self.host_id(id);
        let v = value.map_or("null".to_string(), json);
        self.record(format!("{{\"o\":\"attr\",\"i\":{h},\"n\":{},\"v\":{v}}}", json(name)));
        // What a slot shows, by its name and by the `slot` of its host's children.
        if self.shadows.is_empty() {
            return;
        }
        if name == "slot" {
            if let Some(&root) = self.shadows.get(&self.nodes[id as usize].parent) {
                self.resend_slots(root);
            }
        } else if name == "name" && self.is_html(id, "slot") {
            let root = self.root_of(id);
            if self.shadow_host(root).is_some() {
                self.resend_slots(root);
            }
        }
    }

    fn changed_data(&mut self, id: Id) {
        if self.record_pause > 0 || self.muted || !self.shown(id) {
            return;
        }
        if let Some(p) = self.raw_parent(id) {
            return self.record_raw(p);
        }
        if !matches!(self.kind(id), TEXT | CDATA) {
            return;
        }
        let h = self.host_id(id);
        let x = json(self.data(id));
        self.record(format!("{{\"o\":\"data\",\"i\":{h},\"x\":{x}}}"));
    }

    fn changed_text(&mut self, id: Id, created: Id, text: &str) {
        if self.record_pause > 0 || self.muted || !self.shown(id) {
            return;
        }
        if self.is_html(id, "script") || self.is_html(id, "style") {
            return self.record_raw(id);
        }
        if let Some(&root) = self.shadows.get(&id) {
            return self.resend_slots(root);
        }
        if self.shows_assigned(id) {
            return;
        }
        let Some(shown) = self.shown_parent(id) else { return };
        let h = self.host_id(shown);
        if created == NONE {
            self.record(format!("{{\"o\":\"text\",\"i\":{h},\"x\":\"\"}}"));
        } else {
            let t = self.host_id(created);
            self.record(format!("{{\"o\":\"text\",\"i\":{h},\"t\":{t},\"x\":{}}}", json(text)));
        }
    }

    /// The records of the page of document `root` since the last call, as a JSON array (NONE: the world's own page).
    pub fn take_records(&mut self, root: Id) -> String {
        let Some(page) = self.page_at(root) else { return "[]".into() };
        self.on = page;
        if let Some(p) = self.pages[page].pending_raw.take() {
            self.record_raw(p);
        }
        let out = format!("[{}]", self.pages[page].records.join(","));
        self.pages[page].records.clear();
        out
    }

    /// Whether the page of document `root` has records its host has not taken.
    pub fn records_wait(&self, root: Id) -> bool {
        self.page_at(root).is_some_and(|page| !self.pages[page].records.is_empty() || self.pages[page].pending_raw.is_some())
    }

    /// After a panic under a call (panics.rs): what it had counted up is put back, and nothing kept by the version is
    /// taken for the tree as it is now.
    pub(crate) fn settle(&mut self) {
        self.record_pause = 0;
        self.version += 1;
    }

    pub fn set_recording(&mut self, on: bool) {
        self.muted = !on;
    }

    /// A node of the host's page of document `root` gets the host's id.
    pub fn set_host_id(&mut self, root: Id, id: Id, host: i64) {
        if let Some(page) = self.page_at(root) {
            self.pages[page].host_ids.set(id, host);
        }
    }

    pub fn host_id_of(&self, root: Id, id: Id) -> Option<i64> {
        self.pages[self.page_at(root)?].host_ids.host(id)
    }

    pub fn node_of_host_id(&self, root: Id, host: i64) -> Id {
        self.page_at(root).map_or(NONE, |page| self.pages[page].host_ids.node(host))
    }

    /// The world at rest: what its lists grew past their contents given back.
    pub fn trim(&mut self) {
        shrink(&mut self.nodes);
        shrink(&mut self.free);
        shrink(&mut self.texts);
        shrink(&mut self.free_texts);
        shrink(&mut self.attrs);
        shrink(&mut self.free_attrs);
        shrink(&mut self.detached);
        shrink(&mut self.held_report);
        for text in &mut self.texts {
            if text.capacity() > text.len() + 32 {
                text.shrink_to_fit();
            }
        }
        for page in &mut self.pages {
            shrink(&mut page.records);
            page.host_ids.trim();
        }
        if self.quarantine.capacity() > 2 * self.quarantine.len() + 64 {
            self.quarantine.shrink_to_fit();
        }
    }
}

impl Node {
    fn owner_of(&self, id: Id) -> Id {
        if self.kind == DOCUMENT { id } else { self.owner }
    }
}

pub struct Children<'a> {
    dom: &'a Dom,
    next: Id,
}

impl Iterator for Children<'_> {
    type Item = Id;
    fn next(&mut self) -> Option<Id> {
        if self.next == NONE {
            return None;
        }
        let id = self.next;
        self.next = self.dom.nodes[id as usize].next;
        Some(id)
    }
}

pub struct Descendants<'a> {
    dom: &'a Dom,
    root: Id,
    next: Id,
}

impl Iterator for Descendants<'_> {
    type Item = Id;
    fn next(&mut self) -> Option<Id> {
        if self.next == NONE {
            return None;
        }
        let id = self.next;
        self.next = self.dom.following(self.root, id);
        Some(id)
    }
}

/// A JSON string literal.
pub fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
