//! The rules each element of a page matched, kept from one load of it to the next (a browser's "keep the pages'
//! compiled form"): a page whose HTML and style sheets are the same matches nothing again, and one of which something
//! changed matches only what that may change.
//!
//! An element is kept by its signature: a hash of all that the page's selectors read of it, of its ancestors and of the
//! siblings before it (`Reads`), and nothing else: neither its place in the page, nor the names no selector has. Two
//! elements with one signature match the same rules, in one load or in two. A text changed, or an element added at the
//! top of the page, leaves the signatures of the others as they were, unless a selector counts them or looks past them.
//!
//! A rule is kept by its key: its selector and its conditions, not its declarations nor its place. A rule whose colour
//! changed is not matched again; one added is tried alone on the elements kept; one taken out is left out of their
//! lists. Which rule wins is always worked out again, from the sheets as they are.
//!
//! Matched on every load, never kept: `:has()` and `:nth-child(… of S)`, which look under and after the element; what is
//! in `@container`, which depends on the layout; and selectors the compiler cannot decide.

use super::*;
use crate::html::DOCUMENT;
use std::hash::{BuildHasherDefault, DefaultHasher, Hasher};

/// Changes with what is written, or with what a signature reads.
const FORMAT: u32 = 1;

/// What a load found and did (`Taken::done`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    /// The elements whose rules were asked for.
    pub elements: u32,
    /// Those of them that have the rules they had at the load before, with the same declarations.
    pub reused: u32,
    /// Whether the style sheets' rules are those of the load before.
    pub same_rules: bool,
    /// The page's compilation, from its document and its sheets to its nodes.
    pub took: std::time::Duration,
}

type Done = Box<dyn FnOnce(Report, Option<Vec<u8>>)>;

/// What a load is given: what the one before wrote, and who takes what it found, with what is to be written in its place
/// (None: what is kept is still right).
pub struct Keeper {
    pub kept: Option<Vec<u8>>,
    pub done: Done,
}

thread_local! {
    static KEEPER: RefCell<Option<Keeper>> = const { RefCell::new(None) };
}

/// `open` run with `keeper` for the first page it compiles: the page itself, its frames are compiled within it.
pub fn during<T>(keeper: Option<Keeper>, open: impl FnOnce() -> T) -> T {
    struct Back(Option<Keeper>);
    impl Drop for Back {
        fn drop(&mut self) {
            KEEPER.set(self.0.take());
        }
    }
    let _back = Back(KEEPER.replace(keeper));
    open()
}

/// The keeper given to this page, no longer there for another.
pub(crate) fn take() -> Option<Keeper> {
    KEEPER.take()
}

// Hashes.

#[derive(Default, Clone, Copy)]
pub(super) struct Same(u64);

impl Hasher for Same {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!("only hashes are looked up here")
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
}

/// Sets and maps of what is hashed already.
type Hashes = std::collections::HashSet<u64, BuildHasherDefault<Same>>;
pub(super) type ByHash<T> = std::collections::HashMap<u64, T, BuildHasherDefault<Same>>;

fn text(kind: u8, s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    h.write_u8(kind);
    h.write(s.as_bytes());
    h.finish()
}

pub(super) fn mixed(parts: &[u64]) -> u64 {
    let mut h = DefaultHasher::new();
    for &p in parts {
        h.write_u64(p);
    }
    h.finish()
}

// What the selectors read.

/// A place among siblings a selector asks for: which count (`PLACE_*`), and its `An+B`.
type Nth = (u8, i32, i32);
const FROM_START: u8 = 0;
const FROM_END: u8 = 1;
const TYPE_FROM_START: u8 = 2;
const TYPE_FROM_END: u8 = 3;
const ONLY: u8 = 4;
const ONLY_OF_TYPE: u8 = 5;

/// An attribute selector but its name: its operator, its value, and whether case counts not.
type Test = (String, String, bool);

/// Past this many tests of one attribute, its value is read whole.
const TESTS: usize = 12;

/// What some compounds read of an element.
#[derive(Default, Clone, PartialEq, Debug)]
struct Features {
    tags: Hashes,
    classes: Hashes,
    ids: Hashes,
    /// By name, in lower case; none: only whether it is there.
    attributes: std::collections::BTreeMap<String, Vec<Test>>,
    /// By a name the rest of the compound asks for (0: none), which an element without it need not be counted for.
    places: std::collections::BTreeMap<u64, std::collections::BTreeSet<Nth>>,
    /// The state of a form's controls, which many pseudo-classes read: all that they are.
    controls: bool,
    empty: bool,
    /// Whether it is open in the top layer (`:popover-open`, `:modal`), or defined (`:defined`).
    popover: bool,
}

/// What the kept rules read: of the element itself, of those above it, and of those before it among its siblings.
#[derive(Default, Clone, PartialEq, Debug)]
pub(super) struct Reads {
    own: Features,
    above: Features,
    beside: Features,
    /// Whether what is before the element, and before its ancestors, is read.
    own_beside: bool,
    above_beside: bool,
    /// How many siblings before are read one after the other (`a + b + c`: two).
    next: u32,
    /// Whether any sibling before is (`a ~ b`), wherever it is.
    any: bool,
    /// Whether they are all read in their order (`a ~ b + c`).
    ordered: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Of {
    Own,
    Above,
    Beside,
}

/// The tags whose elements the pseudo-classes of a form, a link or a disclosure may match.
const CONTROLS: &[&str] = &["input", "button", "select", "textarea", "option", "optgroup", "fieldset", "progress"];

impl Reads {
    /// Adds what the selector of a rule that reads neither siblings nor states does (`alike`); false for another's.
    pub(super) fn add_own(&mut self, selector: &Complex) -> bool {
        self.add(selector, Of::Own)
    }

    /// What such rules read of a class list, on their element and above it.
    pub(super) fn classes(&self, list: &str) -> [u64; 2] {
        let mut all: Vec<u64> = class_words(list).map(|w| text(2, w)).collect();
        all.sort_unstable();
        all.dedup();
        [&self.own, &self.above].map(|f| if all.iter().any(|c| f.classes.contains(c)) { f.read_classes(&all) } else { 0 })
    }

    /// What they read of an element, its class list read already: as theirs (`above` 0), or as one above theirs (1).
    pub(super) fn element(&self, dom: &Dom, element: ElementId, above: usize, classes: u64) -> u64 {
        let features = if above == 0 { &self.own } else { &self.above };
        mixed(&[features.signed(dom, element, &Place::default(), &[]), classes])
    }

    fn of(&mut self, of: Of) -> &mut Features {
        match of {
            Of::Own => &mut self.own,
            Of::Above => &mut self.above,
            Of::Beside => &mut self.beside,
        }
    }

    /// Adds what `selector` reads, its subject being the element, one above it or one before it; false when it reads
    /// something else, and is matched on every load.
    fn add(&mut self, selector: &Complex, of: Of) -> bool {
        let last = selector.compounds.len() - 1;
        for (i, compound) in selector.compounds.iter().enumerate() {
            let of = match selector.combinators.get(i) {
                None => of,
                Some(b' ' | b'>') => Of::Above,
                Some(b'+' | b'~') => {
                    let end = (i..last).find(|&j| !matches!(selector.combinators[j], b'+' | b'~')).unwrap_or(last);
                    match if end < last { Of::Above } else { of } {
                        Of::Own => self.own_beside = true,
                        Of::Above => self.above_beside = true,
                        Of::Beside => return false,
                    }
                    let chain = &selector.combinators[i..end];
                    if chain.iter().all(|&c| c == b'+') {
                        self.next = self.next.max(chain.len() as u32);
                    } else if chain.len() == 1 {
                        self.any = true;
                    } else {
                        self.ordered = true;
                    }
                    Of::Beside
                }
                Some(_) => return false,
            };
            let name = name_of(compound);
            if !compound.parts.iter().all(|part| self.add_part(part, of, name)) {
                return false;
            }
        }
        true
    }

    fn add_part(&mut self, part: &Simple, of: Of, name: u64) -> bool {
        let read = self.of(of);
        match part {
            Simple::Type(n) => {
                if &**n != "*" {
                    read.tags.insert(text(0, n));
                }
            }
            Simple::Id(n) => {
                read.ids.insert(text(1, n));
            }
            Simple::Class(n) => {
                read.classes.insert(text(2, n));
            }
            Simple::Attribute(a) => {
                let tests = read.attributes.entry(a.name.to_ascii_lowercase()).or_default();
                if let Some(op) = &a.op {
                    let test = (op.clone(), a.value.clone(), a.ignore_case);
                    if !tests.contains(&test) {
                        tests.push(test);
                    }
                }
            }
            Simple::Pseudo(p) => return self.add_pseudo(p, of, name),
        }
        true
    }

    fn add_pseudo(&mut self, p: &selector::PseudoClass, of: Of, name: u64) -> bool {
        let nth = p.nth.unwrap_or_default();
        let place = match p.name.as_str() {
            "not" | "is" | "where" | "matches" => {
                return p.selectors.as_ref().is_some_and(|l| l.selectors.iter().all(|s| self.add(s, of)));
            }
            "nth-child" | "nth-last-child" if p.selectors.is_some() => return false,
            "first-child" => (FROM_START, 0, 1),
            "last-child" => (FROM_END, 0, 1),
            "first-of-type" => (TYPE_FROM_START, 0, 1),
            "last-of-type" => (TYPE_FROM_END, 0, 1),
            "only-child" => (ONLY, 0, 0),
            "only-of-type" => (ONLY_OF_TYPE, 0, 0),
            "nth-child" => (FROM_START, nth.0, nth.1),
            "nth-last-child" => (FROM_END, nth.0, nth.1),
            "nth-of-type" => (TYPE_FROM_START, nth.0, nth.1),
            "nth-last-of-type" => (TYPE_FROM_END, nth.0, nth.1),
            "root" | "scope" => return true,
            name => return self.add_state(name, of),
        };
        self.of(of).places.entry(name).or_default().insert(place);
        true
    }

    fn add_state(&mut self, name: &str, of: Of) -> bool {
        let read = self.of(of);
        let mut there = |name: &str, tags: &[&str]| {
            read.attributes.entry(name.to_string()).or_default();
            read.tags.extend(tags.iter().map(|t| text(0, t)));
        };
        match name {
            // (No state is on while a page is opened: they match nothing.)
            "hover" | "active" | "focus" | "focus-visible" | "focus-within" | "visited" | "target" | "target-within" | "current" | "past" | "future"
            | "playing" | "paused" | "seeking" | "buffering" | "stalled" | "muted" | "volume-locked"
            | "picture-in-picture" | "user-invalid" | "user-valid" | "autofill" | "-webkit-autofill" | "state" | "drag" | "-webkit-drag"
            | "window-inactive" | "-internal-autofill-selected" => {}
            "link" | "any-link" | "-webkit-any-link" => there("href", &["a", "area"]),
            "open" | "closed" => {
                there("open", &["details", "dialog", "select"]);
                read.popover = true;
            }
            "part" => there("part", &[]),
            // (None while a page is opened.)
            "active-view-transition" | "active-view-transition-type" => {}
            "empty" => read.empty = true,
            "popover-open" | "modal" | "fullscreen" | "-webkit-full-screen" | "defined" => read.popover = true,
            "read-only" | "read-write" => {
                there("contenteditable", CONTROLS);
                whole(read, "contenteditable");
                read.controls = true;
            }
            // (What a form is, or the button that submits it, is of its other controls: matched each time.)
            "indeterminate" | "valid" | "invalid" | "default" => return false,
            "checked" | "disabled" | "enabled" | "required" | "optional" | "placeholder-shown" | "in-range" | "out-of-range" | "blank" => {
                read.tags.extend(CONTROLS.iter().map(|t| text(0, t)));
                read.controls = true;
            }
            // Read from the nearest ancestor that has it.
            "lang" | "dir" => {
                for features in [&mut self.own, &mut self.above, &mut self.beside] {
                    features.attributes.entry(name.to_string()).or_default();
                    whole(features, name);
                }
            }
            _ => return false,
        }
        true
    }
}

/// A name an element must have to match the compound: its id, a class or its type; 0 when it asks for none.
fn name_of(compound: &selector::Compound) -> u64 {
    let of = |kind: u8| {
        compound.parts.iter().find_map(|p| match p {
            Simple::Type(n) if kind == 0 && &**n != "*" => Some(text(0, n)),
            Simple::Id(n) if kind == 1 => Some(text(1, n)),
            Simple::Class(n) if kind == 2 => Some(text(2, n)),
            _ => None,
        })
    };
    of(1).or_else(|| of(2)).or_else(|| of(0)).unwrap_or(0)
}

/// An attribute read whole, past any number of tests.
fn whole(read: &mut Features, name: &str) {
    let tests = read.attributes.entry(name.to_string()).or_default();
    while tests.len() <= TESTS {
        tests.push((String::new(), tests.len().to_string(), false));
    }
}

// Signatures.

#[derive(Clone, Copy, Default)]
struct Place {
    before: i32,
    elements: i32,
    before_of_type: i32,
    of_type: i32,
}

impl Place {
    fn is(&self, &(count, a, b): &Nth) -> bool {
        let at = match count {
            FROM_START => self.before + 1,
            FROM_END => self.elements - self.before,
            TYPE_FROM_START => self.before_of_type + 1,
            TYPE_FROM_END => self.of_type - self.before_of_type,
            ONLY => return self.elements == 1,
            _ => return self.of_type == 1,
        };
        if a == 0 {
            return at == b;
        }
        let (a, offset) = (i64::from(a), i64::from(at) - i64::from(b));
        offset % a == 0 && offset / a >= 0
    }
}

/// A page's class lists, each read once: its classes, and what each of the three reads of them (`Reads::own`, `above`,
/// `beside`).
type ClassLists<'a> = HashMap<&'a str, (Rc<[u64]>, [u64; 3])>;

impl Features {
    /// What the compounds read of the element, but its classes.
    fn signed(&self, dom: &Dom, id: ElementId, place: &Place, classes: &[u64]) -> u64 {
        let e = &dom[id];
        let mut h = DefaultHasher::new();
        h.write_u8(e.is_foreign() as u8);
        let tag = text(0, e.local_name());
        if self.tags.contains(&tag) {
            h.write_u64(tag);
        }
        // In no order: what is read of each attribute, added up.
        let mut attributes = 0u64;
        let mut named = 0;
        for (name, value) in &e.attributes {
            if name.eq_ignore_ascii_case("id") {
                let id = text(1, e.id_name().unwrap_or(value));
                named = id;
                if self.ids.contains(&id) {
                    attributes = attributes.wrapping_add(id);
                }
            }
            let tests = if name.bytes().any(|b| b.is_ascii_uppercase()) {
                self.attributes.get(&name.to_ascii_lowercase())
            } else {
                self.attributes.get(name)
            };
            let Some(tests) = tests else { continue };
            let read = if tests.len() > TESTS {
                text(4, value)
            } else {
                let hold = |(i, (op, wanted, ignore_case)): (usize, &Test)| {
                    (selector::match_attribute(dom, id, name, Some(op), wanted, *ignore_case) as u64) << i
                };
                tests.iter().enumerate().map(hold).sum()
            };
            attributes = attributes.wrapping_add(mixed(&[text(3, name), read]));
        }
        h.write_u64(attributes);
        if !self.places.is_empty() {
            let mut places = 0u64;
            for name in [0, tag, named].iter().chain(classes) {
                for nth in self.places.get(name).into_iter().flatten().filter(|nth| place.is(nth)) {
                    places = places.wrapping_add(mixed(&[*name, nth.0 as u64, nth.1 as u64, nth.2 as u64]));
                }
            }
            h.write_u64(places);
        }
        if self.empty {
            h.write_u8(selector::is_empty(dom, id) as u8);
        }
        if self.popover {
            h.write_u8((e.popover_open && e.has_attr("popover")) as u8 | (e.modal as u8) << 1 | (e.fullscreen as u8) << 2 | (e.is_defined() as u8) << 3 | (e.picker.is_some() as u8) << 4);
        }
        if self.controls && CONTROLS.contains(&e.tag.as_str()) {
            h.write_u8(1 | (e.indeterminate as u8) << 1 | (selector::disabled(dom, id) as u8) << 2 | (e.refused as u8) << 3);
            let empty = e.children.iter().all(|&c| dom[c].text.as_deref().unwrap_or("").is_empty());
            h.write_u8(empty as u8);
            h.write_u64(text(4, e.chosen.as_deref().unwrap_or("")));
            // (The one a list shows may say nothing of it, and depends on the others.)
            if e.tag == "option" {
                h.write_u8(selector::option_chosen(dom, id) as u8);
            }
            for (name, value) in &e.attributes {
                h.write_u64(text(3, name));
                h.write_u64(text(4, value));
            }
        }
        h.finish()
    }

    fn read_classes(&self, classes: &[u64]) -> u64 {
        let seen: Vec<u64> = classes.iter().copied().filter(|h| self.classes.contains(h)).collect();
        mixed(&seen)
    }
}

/// Each element's signature, by its place in the page's elements; 0 for a text, and for what is not in the page.
fn signatures(dom: &Dom, reads: &Reads) -> Vec<u64> {
    let mut out = vec![0u64; dom.nodes.len()];
    let mut lists: ClassLists = HashMap::default();
    let none: Rc<[u64]> = Rc::from([]);
    let features = [&reads.own, &reads.above, &reads.beside];
    let of_type = features.iter().any(|f| f.places.values().flatten().any(|p| matches!(p.0, TYPE_FROM_START | TYPE_FROM_END | ONLY_OF_TYPE)));
    let beside = reads.own_beside || reads.above_beside;
    // Each parent whose children are to be read, and what was read above them.
    let mut parents = vec![(DOCUMENT, 0u64)];
    let mut before: Vec<u64> = Vec::new();
    let mut seen = Hashes::default();
    while let Some((parent, above)) = parents.pop() {
        let elements = || dom[parent].children.iter().copied().filter(|&c| !dom[c].is_text());
        let mut place = Place { elements: elements().count() as i32, ..Default::default() };
        let mut types: HashMap<&str, (i32, i32)> = HashMap::default();
        if of_type {
            elements().for_each(|c| types.entry(&dom[c].tag).or_default().1 += 1);
        }
        before.clear();
        seen.clear();
        let (mut any, mut ordered) = (0u64, 0u64);
        for c in elements() {
            if let Some(t) = types.get_mut(dom[c].tag.as_str()) {
                (place.before_of_type, place.of_type) = *t;
                t.0 += 1;
            }
            let (names, classes) = match dom[c].class_names() {
                None => (none.clone(), [0; 3]),
                Some(list) => lists
                    .entry(list)
                    .or_insert_with(|| {
                        let mut all: Vec<u64> = class_words(list).map(|w| text(2, w)).collect();
                        all.sort_unstable();
                        all.dedup();
                        let read = features.map(|f| f.read_classes(&all));
                        (all.into(), read)
                    })
                    .clone(),
            };
            let around = if beside {
                let from = before.len().saturating_sub(reads.next as usize);
                let mut near = mixed(&before[from..]);
                near = mixed(&[near, (before.len() - from) as u64, any, ordered]);
                near
            } else {
                0
            };
            let own = reads.own.signed(dom, c, &place, &names);
            out[c] = mixed(&[above, own, classes[0], if reads.own_beside { around } else { 0 }]).max(1);
            if dom[c].children.iter().any(|&x| !dom[x].is_text()) {
                let here = mixed(&[above, reads.above.signed(dom, c, &place, &names), classes[1], if reads.above_beside { around } else { 0 }]);
                parents.push((c, here.max(1)));
            }
            if beside {
                let this = mixed(&[reads.beside.signed(dom, c, &place, &names), classes[2]]);
                before.push(this);
                if reads.any && seen.insert(this) {
                    any = any.wrapping_add(this);
                }
                if reads.ordered {
                    ordered = mixed(&[ordered, this]);
                }
            }
            place.before += 1;
        }
    }
    out
}

// Rules.

/// What the kept rules of a cascade are: those that may be, and the others.
struct Rules {
    /// Each kept rule's key, by its place in the entries (0: matched on every load).
    keys: Vec<u64>,
    /// What each declares, by its key: every rule with that key, in order.
    declares: ByHash<u64>,
    /// The places of the kept rules by their key.
    places: ByHash<Vec<u32>>,
    /// Those matched on every load whose conditions hold.
    live: Vec<usize>,
    reads: Reads,
    /// All of the rules, in order.
    all: u64,
}

/// A hash of bytes, only told apart from another version's (what a rule declares, for the report): four times as fast.
fn quick(mut h: u64, bytes: &[u8]) -> u64 {
    const K: u64 = 0x9e37_79b9_7f4a_7c15;
    for part in bytes.chunks(8) {
        let mut word = [0u8; 8];
        word[..part.len()].copy_from_slice(part);
        h = (h.rotate_left(5) ^ u64::from_le_bytes(word)).wrapping_mul(K);
    }
    (h ^ bytes.len() as u64).wrapping_mul(K)
}

impl Rules {
    fn new(cascade: &mut Cascade) -> Rules {
        let entries = cascade.entries.clone();
        let mut out = Rules {
            keys: vec![0; entries.len()],
            declares: Default::default(),
            places: Default::default(),
            live: Vec::new(),
            reads: Reads::default(),
            all: 0,
        };
        let mut holding: HashMap<*const String, (bool, u64)> = HashMap::default();
        // The rule the last entry was of: its place in its rule's list, its rule's hashes.
        let (mut nth, mut of_rule, mut declared) = (0u64, 0u64, 0u64);
        for (i, e) in entries.iter().enumerate() {
            let same = i > 0 && Rc::ptr_eq(&e.rule, &entries[i - 1].rule);
            let (holds, conditions) = *holding.entry(e.conditions.as_ptr()).or_insert_with(|| {
                (cascade.holds(&e.conditions), e.conditions.iter().fold(e.conditions.len() as u64, |h, c| mixed(&[h, text(6, c)])))
            });
            if same {
                nth += 1;
            } else {
                nth = 0;
                of_rule = mixed(&[text(5, &e.selectors), conditions, e.origin as u64, e.sheets]);
                // (Its names in lower case, it is another rule than the one written the same in a page of another mode.)
                if cascade.any_case {
                    of_rule = mixed(&[of_rule, 1]);
                }
                declared = e.layer.iter().fold(1, |h, &l| quick(h, &l.to_le_bytes()));
                for d in e.declarations.iter() {
                    declared = quick(quick(declared, d.property.as_bytes()), d.value.as_bytes()).wrapping_add(d.important as u64);
                }
            }
            let key = mixed(&[of_rule, nth]).max(1);
            out.all = mixed(&[out.all, key, declared, holds as u64]);
            if !holds {
                continue;
            }
            let decided = e.unknown.is_none() && e.scoped.is_none() && (e.sheets == EVERY_TREE || e.sheets == DOCUMENT_SHEETS);
            let contained = e.conditions.iter().any(|c| c.starts_with(CONTAINER_MARK));
            // (Read into a copy: a selector that is not kept leaves nothing of itself.)
            if !decided || contained || !out.reads_too(&e.selector) {
                out.live.push(i);
                continue;
            }
            out.keys[i] = key;
            let d = out.declares.entry(key).or_insert(0);
            *d = mixed(&[*d, declared]);
            out.places.entry(key).or_default().push(i as u32);
        }
        out
    }

    fn reads_too(&mut self, selector: &Complex) -> bool {
        // What may not be kept is told first, on its own: few selectors, but one after another in some sheets.
        if !Reads::default().add(selector, Of::Own) {
            return false;
        }
        self.reads.add(selector, Of::Own)
    }
}

// What is kept.

/// What the load before kept.
struct Before {
    keys: Vec<u64>,
    declares: Vec<u64>,
    reads: Reads,
    lists: Vec<Box<[u32]>>,
    elements: ByHash<u32>,
    all: u64,
}

/// The rules the elements of one signature match, but those matched on every load.
struct Shared {
    rules: Box<[u32]>,
    found: Rc<Declared>,
    pseudo: OfPseudo,
    /// As it was at the load before, its rules' declarations too.
    reused: bool,
}

/// The page being compiled.
pub(super) struct Kept {
    rules: Rules,
    /// By element, as this load's rules read it, and as those of the load before did (none: the same).
    now: Vec<u64>,
    then: Option<Vec<u64>>,
    before: Option<Before>,
    /// By the place of a key in `Before::keys`: the rules that have it now, and whether they declare what they did.
    still: Vec<(Vec<u32>, bool)>,
    shared: ByHash<Rc<Shared>>,
    /// The rules matched on every load; those the load before had not; and all that are kept.
    live: Option<RuleIndex>,
    added: Option<RuleIndex>,
    every: Option<RuleIndex>,
    report: Report,
    /// Whether something was matched that the load before had not.
    anew: bool,
    done: Option<Done>,
    started: std::time::Instant,
}

impl Kept {
    /// None for a page with shadow trees, whose rules are matched tree by tree.
    fn new(cascade: &mut Cascade, dom: &Dom, keeper: Keeper) -> Option<Kept> {
        let started = std::time::Instant::now();
        if !cascade.trees.sheets.is_empty() || dom.nodes.iter().any(|e| e.tree != 0 || e.shadow != 0) {
            return None;
        }
        let rules = Rules::new(cascade);
        let before = keeper.kept.as_deref().and_then(Before::decode);
        let index = |of: Vec<usize>| (!of.is_empty()).then(|| RuleIndex::new(&cascade.entries, of));
        let live = index(rules.live.clone());
        let mut added = None;
        let mut then = None;
        let mut still = Vec::new();
        let now = signatures(dom, &rules.reads);
        if let Some(b) = &before {
            still = b
                .keys
                .iter()
                .zip(&b.declares)
                .map(|(k, d)| (rules.places.get(k).cloned().unwrap_or_default(), rules.declares.get(k) == Some(d)))
                .collect();
            let known: Hashes = b.keys.iter().copied().collect();
            let new = |(i, k): (usize, &u64)| (*k != 0 && !known.contains(k)).then_some(i);
            added = index(rules.keys.iter().enumerate().filter_map(new).collect());
            then = (b.reads != rules.reads).then(|| signatures(dom, &b.reads));
        }
        let same_rules = before.as_ref().is_some_and(|b| b.all == rules.all);
        Some(Kept {
            rules,
            now,
            then,
            before,
            still,
            shared: Default::default(),
            live,
            added,
            every: None,
            report: Report { same_rules, ..Default::default() },
            anew: false,
            done: Some(keeper.done),
            started,
        })
    }

    /// What to write for the next load; None when what is there is right.
    fn encode(&self) -> Option<Vec<u8>> {
        if self.report.same_rules && !self.anew {
            return None;
        }
        let mut out = Vec::new();
        FORMAT.write(&mut out);
        self.rules.all.write(&mut out);
        let mut keys: Vec<u64> = self.rules.places.keys().copied().collect();
        keys.sort_unstable();
        let place: ByHash<u32> = keys.iter().enumerate().map(|(i, &k)| (k, i as u32)).collect();
        keys.write(&mut out);
        keys.iter().map(|k| self.rules.declares[k]).collect::<Vec<u64>>().write(&mut out);
        self.rules.reads.write(&mut out);
        let mut lists: Vec<Vec<u32>> = Vec::new();
        let mut known: HashMap<Vec<u32>, u32> = HashMap::default();
        let mut elements: Vec<(u64, u32)> = Vec::with_capacity(self.shared.len());
        for (&signature, shared) in &self.shared {
            let mut list: Vec<u32> = shared.rules.iter().map(|&r| place[&self.rules.keys[r as usize]]).collect();
            list.sort_unstable();
            list.dedup();
            let at = *known.entry(list).or_insert_with_key(|list| {
                lists.push(list.clone());
                lists.len() as u32 - 1
            });
            elements.push((signature, at));
        }
        elements.sort_unstable();
        lists.write(&mut out);
        elements.iter().map(|e| e.0).collect::<Vec<u64>>().write(&mut out);
        elements.iter().map(|e| e.1).collect::<Vec<u32>>().write(&mut out);
        Some(out)
    }
}

impl Before {
    fn decode(mut data: &[u8]) -> Option<Before> {
        let input = &mut data;
        if u32::read(input)? != FORMAT {
            return None;
        }
        let all = u64::read(input)?;
        let (keys, declares) = (Vec::<u64>::read(input)?, Vec::<u64>::read(input)?);
        let reads = Reads::read(input)?;
        let lists = Vec::<Vec<u32>>::read(input)?;
        let (signatures, of) = (Vec::<u64>::read(input)?, Vec::<u32>::read(input)?);
        let right = input.is_empty()
            && keys.len() == declares.len()
            && signatures.len() == of.len()
            && lists.iter().flatten().all(|&k| (k as usize) < keys.len())
            && of.iter().all(|&l| (l as usize) < lists.len());
        right.then(|| Before {
            keys,
            declares,
            reads,
            lists: lists.into_iter().map(Vec::into_boxed_slice).collect(),
            elements: signatures.into_iter().zip(of).collect(),
            all,
        })
    }
}

impl Cascade {
    /// Takes up what `keeper` has of the page, until `end_kept`: at rest, before any of its elements is asked for.
    pub(crate) fn start_kept(&mut self, dom: &Dom, keeper: Option<Keeper>) {
        let Some(keeper) = keeper else { return };
        if selector::state() == MatchState::default() && inspect::edits().is_none() {
            self.kept = Kept::new(self, dom, keeper).map(Box::new);
        }
    }

    /// The page is compiled: what it found is given (`whole`: every element was matched), nothing stays.
    pub(crate) fn end_kept(&mut self, whole: bool) {
        let Some(mut kept) = self.kept.take() else { return };
        let done = kept.done.take();
        let took = kept.started.elapsed();
        let data = if whole { kept.encode() } else { None };
        let report = Report { took, ..kept.report };
        drop(kept);
        if let Some(done) = done {
            done(report, data);
        }
    }

    /// The rules of `of` that match the element, added to `out`; None past the budget or for one of an @scope, and `sure`
    /// false when one could not be decided.
    pub(super) fn match_these(
        &mut self,
        dom: &Dom,
        element: ElementId,
        of: &RuleIndex,
        out: &mut Vec<u32>,
        sure: &mut bool,
    ) -> Option<()> {
        let within = self.trees.around(dom, element);
        let mut ancestors = None;
        for candidate in of.candidates(dom, element) {
            let entry = self.entries[candidate].clone();
            if !entry.is_of(&within) {
                continue;
            }
            if !selector::spend(1 + entry.ancestor_keys.len() as u64, &mut None) {
                return None;
            }
            if !self.may_apply(dom, element, candidate, &mut ancestors) {
                continue;
            }
            let mut why = None;
            let m = entry.matches(dom, element, &within, &mut why);
            if m == Match::No {
                continue;
            }
            // (Among a scope's rules the nearest root wins: each element weighs them on its own.)
            if m == Match::Yes && entry.scoped.is_some() {
                return None;
            }
            if m == Match::Unknown || entry.unknown.is_some() {
                let reason = why.or_else(|| entry.unknown.as_deref().map(str::to_string)).unwrap_or_default();
                self.note_unsupported(format!("{reason} ({})", entry.source()));
                *sure = false;
                continue;
            }
            out.push(candidate as u32);
        }
        Some(())
    }

    /// Matches the element with what is kept, for `cascade` to take from `matched_rules`; without effect for an element
    /// that is not in the page, or past the budget.
    pub(super) fn match_kept(&mut self, dom: &Dom, element: ElementId) {
        if selector::state() != MatchState::default() {
            return;
        }
        let Some(mut kept) = self.kept.take() else { return };
        if let Some(matched) = self.match_with(&mut kept, dom, element) {
            self.matched_rules.insert(element, matched);
        }
        self.kept = Some(kept);
    }

    fn match_with(&mut self, kept: &mut Kept, dom: &Dom, element: ElementId) -> Option<(MatchState, Rc<Declared>, OfPseudo)> {
        let signature = kept.now.get(element).copied().filter(|&s| s != 0)?;
        let shared = match kept.shared.get(&signature) {
            Some(shared) => shared.clone(),
            None => {
                let (mut rules, mut sure, mut reused) = (Vec::new(), true, false);
                let then = kept.then.as_ref().map_or(signature, |t| t[element]);
                let list = kept.before.as_ref().and_then(|b| b.elements.get(&then).map(|&l| &b.lists[l as usize]));
                if let Some(list) = list {
                    reused = true;
                    for &k in list {
                        let (places, same) = &kept.still[k as usize];
                        rules.extend_from_slice(places);
                        reused &= same;
                    }
                    if let Some(added) = &kept.added {
                        let had = rules.len();
                        self.match_these(dom, element, added, &mut rules, &mut sure)?;
                        reused &= rules.len() == had;
                    }
                } else {
                    let every = kept.every.get_or_insert_with(|| {
                        let of = kept.rules.keys.iter().enumerate().filter(|k| *k.1 != 0).map(|k| k.0).collect();
                        RuleIndex::new(&self.entries, of)
                    });
                    self.match_these(dom, element, every, &mut rules, &mut sure)?;
                    kept.anew |= sure;
                }
                rules.sort_unstable();
                let (found, pseudo) = self.weighed(&rules);
                let shared = Rc::new(Shared { rules: rules.into(), found, pseudo, reused });
                // (One that could not be decided is matched again: what is said of it is said on every load.)
                if sure {
                    kept.shared.insert(signature, shared.clone());
                }
                shared
            }
        };
        let mut always = Vec::new();
        if let Some(live) = &kept.live {
            self.match_these(dom, element, live, &mut always, &mut true)?;
        }
        kept.report.elements += 1;
        kept.report.reused += shared.reused as u32;
        if always.is_empty() {
            return Some((MatchState::default(), shared.found.clone(), shared.pseudo.clone()));
        }
        always.extend_from_slice(&shared.rules);
        always.sort_unstable();
        let (found, pseudo) = self.weighed(&always);
        Some((MatchState::default(), found, pseudo))
    }
}

// As bytes: every length checked against what is left before room is made for it.

trait Bytes: Sized {
    fn write(&self, out: &mut Vec<u8>);
    fn read(input: &mut &[u8]) -> Option<Self>;
}

macro_rules! number {
    ($($t:ty),*) => {$(
        impl Bytes for $t {
            fn write(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
            fn read(input: &mut &[u8]) -> Option<$t> {
                let (head, rest) = input.split_first_chunk()?;
                *input = rest;
                Some(<$t>::from_le_bytes(*head))
            }
        }
    )*};
}
number!(u8, i32, u32, u64);

impl Bytes for bool {
    fn write(&self, out: &mut Vec<u8>) {
        (*self as u8).write(out);
    }
    fn read(input: &mut &[u8]) -> Option<bool> {
        match u8::read(input)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Bytes for String {
    fn write(&self, out: &mut Vec<u8>) {
        (self.len() as u32).write(out);
        out.extend_from_slice(self.as_bytes());
    }
    fn read(input: &mut &[u8]) -> Option<String> {
        let n = u32::read(input)? as usize;
        let (head, rest) = input.split_at_checked(n)?;
        *input = rest;
        String::from_utf8(head.to_vec()).ok()
    }
}

impl<T: Bytes> Bytes for Vec<T> {
    fn write(&self, out: &mut Vec<u8>) {
        (self.len() as u32).write(out);
        self.iter().for_each(|x| x.write(out));
    }
    fn read(input: &mut &[u8]) -> Option<Vec<T>> {
        let n = u32::read(input)? as usize;
        // (An item takes a byte at least.)
        let mut out = Vec::with_capacity(n.min(input.len() / size_of::<T>().max(1)));
        for _ in 0..n {
            out.push(T::read(input)?);
        }
        Some(out)
    }
}

impl<A: Bytes, B: Bytes, C: Bytes> Bytes for (A, B, C) {
    fn write(&self, out: &mut Vec<u8>) {
        self.0.write(out);
        self.1.write(out);
        self.2.write(out);
    }
    fn read(input: &mut &[u8]) -> Option<(A, B, C)> {
        Some((A::read(input)?, B::read(input)?, C::read(input)?))
    }
}

impl Bytes for Hashes {
    fn write(&self, out: &mut Vec<u8>) {
        let mut all: Vec<u64> = self.iter().copied().collect();
        all.sort_unstable();
        all.write(out);
    }
    fn read(input: &mut &[u8]) -> Option<Hashes> {
        Some(Vec::<u64>::read(input)?.into_iter().collect())
    }
}

impl Bytes for Features {
    fn write(&self, out: &mut Vec<u8>) {
        self.tags.write(out);
        self.classes.write(out);
        self.ids.write(out);
        (self.attributes.len() as u32).write(out);
        for (name, tests) in &self.attributes {
            name.write(out);
            tests.write(out);
        }
        (self.places.len() as u32).write(out);
        for (name, places) in &self.places {
            name.write(out);
            places.iter().copied().collect::<Vec<Nth>>().write(out);
        }
        [self.controls, self.empty, self.popover].iter().for_each(|b| b.write(out));
    }
    fn read(input: &mut &[u8]) -> Option<Features> {
        let (tags, classes, ids) = (Hashes::read(input)?, Hashes::read(input)?, Hashes::read(input)?);
        let mut attributes = std::collections::BTreeMap::new();
        for _ in 0..u32::read(input)? {
            attributes.insert(String::read(input)?, Vec::<Test>::read(input)?);
        }
        let mut places = std::collections::BTreeMap::new();
        for _ in 0..u32::read(input)? {
            places.insert(u64::read(input)?, Vec::<Nth>::read(input)?.into_iter().collect());
        }
        Some(Features { tags, classes, ids, attributes, places, controls: bool::read(input)?, empty: bool::read(input)?, popover: bool::read(input)? })
    }
}

impl Bytes for Reads {
    fn write(&self, out: &mut Vec<u8>) {
        self.own.write(out);
        self.above.write(out);
        self.beside.write(out);
        [self.own_beside, self.above_beside, self.any, self.ordered].iter().for_each(|b| b.write(out));
        self.next.write(out);
    }
    fn read(input: &mut &[u8]) -> Option<Reads> {
        let (own, above, beside) = (Features::read(input)?, Features::read(input)?, Features::read(input)?);
        let mut flag = || bool::read(input);
        let (own_beside, above_beside, any, ordered) = (flag()?, flag()?, flag()?, flag()?);
        Some(Reads { own, above, beside, own_beside, above_beside, any, ordered, next: u32::read(input)? })
    }
}

#[cfg(test)]
#[path = "cascade_kept_tests.rs"]
mod tests;
