//! Selectors Level 4 as Chromium reads them, for a page at rest and in the pointer's and the focus's states, ported
//! from the C# `Css/CssSelector.cs` (`CssSelectors`): parsing, specificity and matching against the reader's tree.

use crate::casing::InvariantCase;
use crate::html::{class_words, Dom, ElementId};
use lilyframe_html::fields;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use crate::fast::HashSet;
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};

mod prepared;

/// A name in a selector (a type, an id, a class, a pseudo-element), interned: a page's style sheets repeat the same
/// names thousands of times (VS Code's `.monaco-workbench`), each kept once.
pub type Name = Arc<str>;

/// Those of the process, in parts that the threads reading a page's sheets (`sheets_ahead`) take in turn.
static NAMES: [Mutex<Option<HashSet<Name>>>; 32] = [const { Mutex::new(None) }; 32];

/// The interned name equal to `s`.
pub fn intern(s: &str) -> Name {
    let part = s.bytes().fold(s.len(), |h, b| h.wrapping_mul(31).wrapping_add(b as usize)) % NAMES.len();
    let mut names = NAMES[part].lock().unwrap_or_else(|e| e.into_inner());
    let names = names.get_or_insert_default();
    if let Some(n) = names.get(s) {
        return n.clone();
    }
    let n: Name = Arc::from(s);
    names.insert(n.clone());
    n
}

/// Selector specificity (ids, classes and the like, types), compared in that order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Specificity {
    pub ids: i32,
    pub classes: i32,
    pub types: i32,
}

impl Specificity {
    pub const fn new(ids: i32, classes: i32, types: i32) -> Self {
        Specificity { ids, classes, types }
    }
    pub fn max(a: Specificity, b: Specificity) -> Specificity {
        if a.cmp(&b) != Ordering::Less { a } else { b }
    }
}

impl Ord for Specificity {
    fn cmp(&self, o: &Self) -> Ordering {
        self.ids.cmp(&o.ids).then(self.classes.cmp(&o.classes)).then(self.types.cmp(&o.types))
    }
}

impl PartialOrd for Specificity {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl std::ops::Add for Specificity {
    type Output = Specificity;
    fn add(self, b: Specificity) -> Specificity {
        Specificity::new(self.ids + b.ids, self.classes + b.classes, self.types + b.types)
    }
}

/// Whether a selector matches; `Unknown` when it depends on what the compiler cannot evaluate yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    No,
    Yes,
    Unknown,
}

/// One simple selector; the rare kinds boxed so that the common ones (a type, an id, a class) take 24 bytes.
#[derive(Clone, Debug, PartialEq)]
pub enum Simple {
    Type(Name),
    Id(Name),
    Class(Name),
    Attribute(Box<AttributeSelector>),
    /// (Shared: the names of an @scope rule are in the selector of each rule in it.)
    Pseudo(Arc<PseudoClass>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AttributeSelector {
    pub name: String,
    pub op: Option<String>,
    pub value: String,
    pub ignore_case: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PseudoClass {
    pub name: String,
    pub selectors: Option<SelectorList>,
    pub nth: Option<(i32, i32)>,
    pub argument: String,
    known: Known,
}

impl PseudoClass {
    fn new(name: String, selectors: Option<SelectorList>, nth: Option<(i32, i32)>, argument: String) -> PseudoClass {
        let known = match name.as_str() {
            n if is_state(n) => Known::State,
            n if AT_REST.contains(&n) => Known::AtRest,
            "not" => Known::Not,
            "is" | "where" | "matches" => Known::Any,
            "root" | "scope" => Known::Root,
            _ => Known::Other,
        };
        PseudoClass { name, selectors, nth, argument, known }
    }

    /// `:is()` with each of its selectors as `ease` has it, which matches what it does; None for another, or when one of
    /// them cannot be eased.
    pub fn easing(&self, ease: impl Fn(&Complex) -> Option<Complex>) -> Option<PseudoClass> {
        let selectors = self.any_of()?.selectors.iter().map(ease).collect::<Option<Vec<_>>>()?;
        Some(PseudoClass { selectors: Some(SelectorList { selectors, ..self.selectors.clone()? }), ..self.clone() })
    }

    /// The selectors one of which it wants the element to match: those of `:is()` and its other names.
    pub fn any_of(&self) -> Option<&SelectorList> {
        self.selectors.as_ref().filter(|_| self.known == Known::Any)
    }
}

/// Which one a pseudo-class is, for those style sheets use the most, told once as it is read: its name was compared with
/// some thirty others at each element it was tried on, a fourteenth of compiling GitHub's page.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Known {
    /// The pointer's or the focus's (`is_state`).
    State,
    /// Another of `AT_REST`: matches nothing.
    AtRest,
    Not,
    /// `:is()` and its other names.
    Any,
    Root,
    /// Told by its name.
    Other,
}

/// Simple selectors that all apply to one element, and the pseudo-element the compound targets, if any.
#[derive(Clone, Debug, PartialEq)]
pub struct Compound {
    pub parts: Box<[Simple]>,
    pub pseudo_element: Option<Name>,
}

/// What joins the compound of `::slotted()`'s argument to the slot's (`slot::slotted(p)`: `slot`, then `p`, the element
/// assigned to it), and `::part()`'s element to its host's (`x-card::part(title)`): not combinators an author writes.
pub const SLOTTED: u8 = b'S';
pub const PART: u8 = b'P';

/// Whether what is left of the combinator is an ancestor, in the flat tree, of what is right of it.
pub fn reaches_down(combinator: u8) -> bool {
    matches!(combinator, b' ' | b'>' | SLOTTED | PART)
}

/// Compounds joined by combinators (`' '`, `'>'`, `'+'`, `'~'`, and `SLOTTED` and `PART`), left to right.
#[derive(Clone, Debug, PartialEq)]
pub struct Complex {
    pub compounds: Box<[Compound]>,
    pub combinators: Box<[u8]>,
    pub specificity: Specificity,
}

impl Complex {
    pub fn pseudo_element(&self) -> Option<&str> {
        self.compounds.last().and_then(|c| c.pseudo_element.as_deref())
    }

    /// Which tree the element it matches is in, seen from the one its style sheet is in (CSS Scoping 1 §3).
    pub fn subject_in(&self) -> SubjectIn {
        match self.combinators.last() {
            Some(&SLOTTED) => SubjectIn::Slotted,
            Some(&PART) => SubjectIn::Part,
            _ if self.compounds.last().is_some_and(names_host) => SubjectIn::Host,
            _ => SubjectIn::Tree,
        }
    }
}

/// Where the element a rule matches is: in the style sheet's own tree; the host of its shadow tree (`:host`); among the
/// host's children, in one of its slots (`::slotted()`); in the shadow tree of an element of its own (`::part()`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubjectIn {
    Tree,
    Host,
    Slotted,
    Part,
}

/// Whether a compound names the shadow host (`:host`, `:host()`, `:host-context()`, in a list of its own too).
fn names_host(compound: &Compound) -> bool {
    compound.parts.iter().any(|part| match part {
        Simple::Pseudo(p) if matches!(p.name.as_str(), "host" | "host-context") => true,
        Simple::Pseudo(p) if matches!(p.name.as_str(), "is" | "where" | "matches" | "not") => {
            p.selectors.iter().flat_map(|l| &l.selectors).any(|c| c.compounds.iter().any(names_host))
        }
        _ => false,
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectorList {
    pub selectors: Vec<Complex>,
}

/// The classes and ids a selector names, in the lists of its pseudo-classes too, made lower case: what a page's cascade
/// has where they match in any case (`Dom::any_case`). An attribute's value (`[class=Foo]`) stays as written.
pub fn lower_names(selector: &mut Complex) {
    fn has_capital(selector: &Complex) -> bool {
        selector.compounds.iter().flat_map(|c| &c.parts).any(|part| match part {
            Simple::Id(n) | Simple::Class(n) => n.bytes().any(|b| b.is_ascii_uppercase()),
            Simple::Pseudo(p) => p.selectors.iter().flat_map(|l| &l.selectors).any(has_capital),
            _ => false,
        })
    }
    if !has_capital(selector) {
        return;
    }
    for part in selector.compounds.iter_mut().flat_map(|c| c.parts.iter_mut()) {
        match part {
            Simple::Id(n) | Simple::Class(n) => *n = intern(&n.to_ascii_lowercase()),
            Simple::Pseudo(p) if p.selectors.is_some() => {
                Arc::make_mut(p).selectors.iter_mut().flat_map(|l| &mut l.selectors).for_each(lower_names);
            }
            _ => {}
        }
    }
}

const AT_REST: &[&str] = &[
    "hover", "active", "focus", "focus-visible", "focus-within", "visited", "current",
    "past", "future", "playing", "paused", "seeking", "buffering", "stalled", "muted", "volume-locked", "picture-in-picture", "autofill",
    "-webkit-autofill", "host", "host-context", "drag", "-webkit-drag", "window-inactive",
    "-internal-autofill-selected",
];

const STRUCTURAL: &[&str] = &[
    "root", "empty", "first-child", "last-child", "only-child", "first-of-type", "last-of-type", "only-of-type",
    "link", "any-link", "-webkit-any-link", "defined", "scope", "checked", "disabled", "enabled", "required",
    "optional", "read-only", "read-write", "placeholder-shown", "default", "indeterminate", "valid", "invalid",
    "in-range", "out-of-range", "open", "closed", "blank", "popover-open", "modal", "fullscreen",
    "-webkit-full-screen", "active-view-transition",
];

/// The attribute the root element has while a view transition of the page runs: its types.
pub const VIEW_TRANSITION: &str = "-lilyframe-view-transition";

/// The attribute an element has while it is in states that only its page's scripts know of, one word each: `target`, `user` (a
/// field its user has changed, or whose form was to be sent) and a custom element's own, `state(x)`. (No attribute of a page has
/// its name: `lilyframe-jsbridge` tells it to the host as a property.)
pub const STATES: &str = "-lilyframe-states";

/// The selectors a pseudo-class of these states is read as, together as specific as it: of that attribute, which styles are kept
/// and made again by as by another.
fn of_scripts(pname: &str, argument: Option<&str>) -> Result<Option<Vec<Simple>>, ParseError> {
    let word = |word: String| Simple::Attribute(Box::new(AttributeSelector { name: STATES.to_string(), op: Some("~=".to_string()), value: word, ignore_case: false }));
    Ok(match (pname, argument) {
        ("target", None) => Some(vec![word("target".to_string())]),
        ("user-valid" | "user-invalid", None) => {
            let user = Complex { compounds: Box::new([Compound { parts: Box::new([word("user".to_string())]), pseudo_element: None }]), combinators: Box::new([]), specificity: Specificity::default() };
            let list = SelectorList { selectors: vec![user] };
            let known = PseudoClass::new(pname["user-".len()..].to_string(), None, None, String::new());
            Some(vec![Simple::Pseudo(Arc::new(known)), Simple::Pseudo(Arc::new(PseudoClass::new("where".to_string(), Some(list), None, String::new())))])
        }
        ("state", Some(own)) => {
            let (own, mut i) = (own.trim(), 0);
            let read = if is_ident_start(own, i) { name(own, &mut i) } else { String::new() };
            if read.is_empty() || i < own.len() {
                return invalid(format!(":state({own})"));
            }
            // (A name with spaces is one word: `setStated` in the bridge.)
            Some(vec![word(format!("state({})", read.replace([' ', '\t', '\n', '\r', '\u{c}'], "\u{1}")))])
        }
        ("state", None) => return invalid(":state without its argument".to_string()),
        _ => None,
    })
}

const WITH_ARGUMENTS: &[&str] =
    &["not", "is", "where", "matches", "has", "nth-child", "nth-last-child", "nth-of-type", "nth-last-of-type", "lang", "dir", "active-view-transition-type"];

const PSEUDO_ELEMENTS: &[&str] = &[
    "before", "after", "first-line", "first-letter", "marker", "placeholder", "selection", "backdrop",
    "file-selector-button", "cue", "grammar-error", "spelling-error", "target-text", "highlight", "part",
    "slotted", "details-content", "column", "scroll-marker", "scroll-marker-group", "scroll-button",
    "checkmark", "picker-icon", "picker",
];

const FORM_CONTROLS: &[&str] = &["input", "button", "select", "textarea", "option", "optgroup", "fieldset"];

/// What HTML lets a label label.
pub const LABELABLE: &[&str] = &["button", "input", "meter", "output", "progress", "select", "textarea"];

/// The pointer's and the focus's state the selectors match against (the C# thread-static fields).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatchState {
    /// The element with the focus.
    pub focused: Option<ElementId>,
    /// The focus came from the keyboard (or a script): the focused element matches `:focus-visible`.
    pub focus_visible: bool,
    /// The deepest element under the pointer.
    pub hovered: Option<ElementId>,
    /// The element a press is on.
    pub active: Option<ElementId>,
    /// Every state at once, unknown.
    pub any_state: bool,
}

thread_local! {
    static STATE: Cell<MatchState> = const { Cell::new(MatchState { focused: None, focus_visible: false, hovered: None, active: None, any_state: false }) };
}

pub fn state() -> MatchState {
    STATE.with(|s| s.get())
}

pub fn set_state(state: MatchState) {
    STATE.with(|s| s.set(state));
}

/// Runs `f` with `state`, then puts the state back.
pub fn with_state<T>(state: MatchState, f: impl FnOnce() -> T) -> T {
    let before = self::state();
    set_state(state);
    let out = f();
    set_state(before);
    out
}

/// The namespaces a style sheet declares (`@namespace`, CSS Namespaces 3 §3): each prefix, the default one's empty, and its
/// name.
pub type Namespaces = Vec<(String, String)>;

thread_local! {
    /// Those of the style sheet whose selectors are read (`with_namespaces`), and whether it has any.
    static NAMESPACES: std::cell::RefCell<Namespaces> = const { std::cell::RefCell::new(Vec::new()) };
    static NAMESPACED: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f`, the selectors it reads those of a style sheet that declares `spaces`; then puts back the ones before.
pub fn with_namespaces<T>(spaces: Namespaces, f: impl FnOnce() -> T) -> T {
    struct Before(Namespaces);
    impl Drop for Before {
        fn drop(&mut self) {
            NAMESPACED.set(!self.0.is_empty());
            NAMESPACES.replace(std::mem::take(&mut self.0));
        }
    }
    NAMESPACED.set(!spaces.is_empty());
    let _before = Before(NAMESPACES.replace(spaces));
    f()
}

/// The namespace declared with `prefix` (empty: the default one).
fn declared(prefix: &str) -> Option<String> {
    NAMESPACED.get().then(|| NAMESPACES.with_borrow(|spaces| spaces.iter().rev().find(|(name, _)| name == prefix).map(|(_, space)| space.clone()))).flatten()
}

/// The pseudo-class, no page's, of the elements in the namespace its argument names (`svg|a`).
pub(crate) const IN_NAMESPACE: &str = "-lily-namespace";

fn in_namespace(space: String) -> Simple {
    Simple::Pseudo(Arc::new(PseudoClass::new(IN_NAMESPACE.to_string(), None, None, space)))
}

/// An element's namespace: an XML page's foreign one has its own; an SVG or a MathML one is in its `<svg>` or `<math>`, and
/// not in an HTML part of it.
fn namespace_of(dom: &Dom, element: ElementId) -> &str {
    use crate::xhtml::{MATHML_NAMESPACE, SVG_NAMESPACE, XHTML_NAMESPACE};
    if let Some(space) = &dom[element].namespace {
        return space;
    }
    let mut at = Some(element);
    while let Some(e) = at {
        match dom[e].tag.as_str() {
            "svg" => return SVG_NAMESPACE,
            "math" => return MATHML_NAMESPACE,
            "foreignobject" | "foreignObject" | "desc" | "title" | "annotation-xml" if e != element => return XHTML_NAMESPACE,
            _ => at = dom[e].parent,
        }
    }
    XHTML_NAMESPACE
}

/// Nothing is matched on this thread, whatever a panic stopped (`crate::after_panic`). (A pass puts its own back.)
pub(crate) fn start_afresh() {
    set_state(MatchState::default());
    TREE.set(ANY_TREE);
    SCOPE.set(None);
    HAS_ANCHOR.set(None);
    IN_SUBJECT.set(true);
}

/// Parses a selector list. `Err(Invalid)` when the browser would drop the rule; `Err(Unsupported)` when it is valid
/// but the compiler cannot represent it (namespaces, nesting).
#[derive(Clone, Debug, PartialEq)]
pub enum ParseError {
    Invalid(String),
    Unsupported(String),
}

/// How deep selectors nest in :is(), :not(), :where(), :has() and An+B of S: as deep as rules (`css_parser::MAX_NESTING`).
/// A selector nested deeper is invalid (700 nested :is( overflowed the compiler's stack; the C# CssSelector's).
pub const MAX_NESTING: usize = crate::css_parser::MAX_NESTING;

thread_local! {
    /// How many `parse` calls are open on this thread (a selector in a selector's argument).
    static NESTING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Leaves one level of `NESTING` when a `parse` returns.
struct Nested;

impl Drop for Nested {
    fn drop(&mut self) {
        NESTING.with(|n| n.set(n.get() - 1));
    }
}

pub fn parse(text: &str, forgiving: bool) -> Result<SelectorList, ParseError> {
    let depth = NESTING.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    let _nested = Nested;
    if depth > MAX_NESTING {
        return Err(ParseError::Invalid(format!("selectors nested deeper than {MAX_NESTING}")));
    }
    // The outer selector already contains all its functional arguments. A
    // nested or forgiving parse can give a different result for the same text.
    if depth == 1 && !forgiving && !NAMESPACED.get() {
        return crate::prepared::selectors(text, || parse_list(text, false), prepared::decode, prepared::encode);
    }
    parse_list(text, forgiving)
}

fn parse_list(text: &str, forgiving: bool) -> Result<SelectorList, ParseError> {
    if !text.as_bytes().contains(&b',') && !forgiving {
        return parse_complex(text.trim()).map(|one| SelectorList { selectors: vec![one] });
    }
    let parts = split_top_level(text, b',');
    let mut selectors = Vec::with_capacity(parts.len());
    for part in parts {
        match parse_complex(part.trim()) {
            Ok(selector) => selectors.push(selector),
            Err(ParseError::Unsupported(u)) => return Err(ParseError::Unsupported(u)),
            Err(ParseError::Invalid(i)) => {
                if !forgiving {
                    return Err(ParseError::Invalid(i));
                }
            }
        }
    }
    if selectors.is_empty() && !forgiving {
        return Err(ParseError::Invalid("empty selector".into()));
    }
    Ok(SelectorList { selectors })
}

/// Whether `selector` matches `element`; the reason when it cannot tell goes to `unknown`.
/// What a selector requires of its subject's ancestors: the types, ids and classes of its compounds reached from the
/// subject through descendant and child combinators only (left of a sibling combinator they are a sibling's ancestors:
/// not collected), each hashed as `AncestorFilter` holds them (`ancestor_key`). Kinds: 0 a type, 1 an id, 2 a class.
/// Each once (`div div … div` of 300 compounds asked for `div` 299 times of every element it was tried on).
pub fn ancestor_keys(selector: &Complex) -> Box<[u64]> {
    let mut keys: Vec<u64> = Vec::new();
    add_ancestor_keys(selector, false, &mut keys);
    keys.into_boxed_slice()
}

/// `above`: the selector's own subject is an ancestor too. What `:is()` asks with one selector alone is asked of the
/// element it is on (Tailwind's `:is(.dark .dark\:text-white)`, hundreds of rules none of which a light page's match).
fn add_ancestor_keys(selector: &Complex, above: bool, keys: &mut Vec<u64>) {
    for i in (0..selector.compounds.len()).rev() {
        // A compound joined by a descendant or child combinator is an ancestor of the subject, however many sibling
        // combinators come after it (A > B ~ C: A is C's parent too); one joined by a sibling combinator is not.
        let above = above || i + 1 < selector.compounds.len();
        if selector.combinators.get(i).is_some_and(|&c| !reaches_down(c)) {
            continue;
        }
        for part in selector.compounds[i].parts.iter() {
            let key = match part {
                Simple::Type(n) if above && &**n != "*" => ancestor_key(0, n),
                Simple::Id(n) if above => ancestor_key(1, n),
                Simple::Class(n) if above => ancestor_key(2, n),
                Simple::Pseudo(p) => {
                    if let Some([alone]) = p.any_of().map(|list| &list.selectors[..]) {
                        add_ancestor_keys(alone, above, keys);
                    }
                    continue;
                }
                _ => continue,
            };
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
}

/// A type's, an id's or a class's key in the ancestor filter (kind 0, 1, 2): FNV-1a of the kind and the name.
pub fn ancestor_key(kind: u8, name: &str) -> u64 {
    use std::hash::Hasher;
    let mut h = Fnv::default();
    h.write(&[kind]);
    h.write(name.as_bytes());
    h.finish()
}

/// The keys of an element's ancestors (its parent up to the document: their types, ids and classes, as
/// `ancestor_keys` hashes them) in a Bloom filter of 2048 bits, two a key, as Blink's SelectorFilter
/// (core/css/selector_filter.h @158.0.8127.100; read, not copied): a rule whose keys are not all in it cannot match;
/// one whose keys are may still not, and its selector is matched. A false positive costs a match, never a style.
#[derive(Clone)]
pub struct AncestorFilter([u64; 32]);

impl AncestorFilter {
    fn add(&mut self, key: u64) {
        for bits in [key, key >> 32] {
            let bit = (bits & 2047) as usize;
            self.0[bit >> 6] |= 1 << (bit & 63);
        }
    }

    /// The keys of an element: its type, its id and its classes.
    fn add_element(&mut self, e: &crate::html::Element) {
        self.add(ancestor_key(0, e.local_name()));
        if let Some(id) = e.id_name() {
            self.add(ancestor_key(1, id));
        }
        if let Some(classes) = e.class_names() {
            for c in class_words(classes) {
                self.add(ancestor_key(2, c));
            }
        }
    }

    /// Whether `key` may be one of the ancestors' (false: it is surely not).
    pub fn may_contain(&self, key: u64) -> bool {
        [key, key >> 32].iter().all(|&bits| {
            let bit = (bits & 2047) as usize;
            self.0[bit >> 6] & (1 << (bit & 63)) != 0
        })
    }
}

/// The ancestor filter of an element: its parent's own keys added to its parent's filter. One per parent in a pass
/// (`ANCESTORS`, as `PLACES`: the DOM does not change during a pass), its siblings and its parent's sharing theirs: built
/// from the parent up to the document for each element, with a set of strings, it took a third of the cascade of the
/// elements VS Code adds at each key.
pub fn ancestors_of(dom: &Dom, element: ElementId) -> std::rc::Rc<AncestorFilter> {
    let Some(parent) = dom[element].parent else { return std::rc::Rc::new(AncestorFilter([0; 32])) };
    in_pass(|| children_filter(dom, parent))
}

/// The filter of `parent`'s children (`parent` and the elements above it), from the nearest one the pass has, each
/// one made on the way kept for the pass.
fn children_filter(dom: &Dom, parent: ElementId) -> std::rc::Rc<AncestorFilter> {
    if let Some(known) = ANCESTORS.with(|a| a.borrow().get(&parent).cloned()) {
        return known;
    }
    // The elements above `parent` the pass has no filter for, from the nearest down.
    let mut missing = vec![parent];
    let mut base = std::rc::Rc::new(AncestorFilter([0; 32]));
    let mut at = dom[parent].parent;
    while let Some(a) = at {
        if let Some(known) = ANCESTORS.with(|f| f.borrow().get(&a).cloned()) {
            base = known;
            break;
        }
        missing.push(a);
        at = dom[a].parent;
    }
    for &e in missing.iter().rev() {
        let mut filter = (*base).clone();
        filter.add_element(&dom[e]);
        base = std::rc::Rc::new(filter);
        ANCESTORS.with(|f| f.borrow_mut().insert(e, base.clone()));
    }
    base
}

/// FNV-1a, for the ancestor filter's small sets of short names (SipHash's strength is not needed there).
#[derive(Default)]
pub struct Fnv(u64);

impl std::hash::Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 { 0xcbf29ce484222325 } else { self.0 };
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        self.0 = h;
    }
}

/// How matching a selector from one of its compounds went, as Blink's `SelectorChecker::MatchStatus`
/// (selector_checker.cc @158.0.8127.100; read, not copied): a failure says how far the elements it stands for may go.
/// `FailsLocally`: another candidate may match; `FailsAllSiblings`: no earlier sibling of this element can;
/// `FailsCompletely`: no ancestor either. Unknown compounds count as failing, `maybe` keeping whether a path through
/// them could match: the pruning holds for those paths too (what a later candidate would try, the failure already tried).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Matches,
    FailsLocally,
    FailsAllSiblings,
    FailsCompletely,
}

/// One compound being matched, waiting for what its combinator's candidates give (`matches`).
struct Walk {
    /// The compound's index in the selector.
    index: usize,
    /// How the compound matched its element (Yes or Unknown).
    here: Match,
    /// The combinator before it.
    combinator: u8,
    /// The candidate being tried: an ancestor, or a sibling by its index in its parent's children.
    at: ElementId,
    sibling: usize,
    /// Whether a candidate tried so far might match (an unknown compound on its path).
    maybe: bool,
}

/// The element sibling before `children[from]` (text skipped), with its index.
fn previous_element_at(dom: &Dom, children: &[ElementId], from: usize) -> Option<(ElementId, usize)> {
    (0..from).rev().map(|i| (children[i], i)).find(|&(c, _)| !dom[c].is_text())
}

/// Whether `selector` matches `element`: its compounds from the last, each combinator's candidates tried in turn, as
/// Blink's `SelectorChecker::MatchSelector` with its statuses (a failure that no later candidate can undo stops the
/// candidates of every combinator it reaches), from a stack rather than one call per compound (the audit of
/// 2026-11-25, P-1 and P-2: `i + i + … + i` overflowed a 1 MiB stack, `i ~ … ~ i` and `div div … div` took minutes).
/// The same answer as before, Yes, Unknown or No; the C# `CssSelector.Matches`. Each compound matched is a step of the
/// pass's budget (`MAX_MATCH_STEPS`), in the lists of `:is()`, `:not()`, `:has()` too: Unknown past it.
pub fn matches(dom: &Dom, selector: &Complex, element: ElementId, unknown: &mut Option<String>) -> Match {
    in_pass(|| match_steps(dom, selector, element, unknown))
}

/// The tree of a rule matched without one: the browser's own, which styles every tree's elements by the flat tree.
pub const ANY_TREE: i32 = i32::MIN;

thread_local! {
    /// The tree the rule being matched is of (`Element::tree`: 0 the document's), or `ANY_TREE`.
    static TREE: Cell<i32> = const { Cell::new(ANY_TREE) };
    /// The scoping root `:scope` is while a rule of an @scope is matched (CSS Cascade 6 §2.5.3); None: the document's root.
    static SCOPE: Cell<Option<ElementId>> = const { Cell::new(None) };
}

/// `matches` in the tree `tree` (`ANY_TREE`: in any) with `:scope` as the element `root` (None: the document's root).
pub fn matches_scoped(tree: i32, root: Option<ElementId>, dom: &Dom, selector: &Complex, element: ElementId, unknown: &mut Option<String>) -> Match {
    let outer = SCOPE.with(|s| s.replace(root));
    let m = in_tree(tree, || matches(dom, selector, element, unknown));
    SCOPE.with(|s| s.set(outer));
    m
}

/// `element` when it is in the tree `tree` or its host, and the elements above it that are, the nearest first: those an
/// @scope rule of the tree's style sheets may have as its scoping roots for `element`.
pub fn inclusive_ancestors(dom: &Dom, element: ElementId, tree: i32) -> impl Iterator<Item = ElementId> + '_ {
    std::iter::successors(Some(element), |&e| parent_element(dom, e)).filter(move |&e| tree == ANY_TREE || dom[e].tree == tree || is_host(dom, e, tree))
}

/// The names in these lists' selectors, for what is told from the names of a rule's selector (its reach, its states): one
/// compound that names them all, those of a selector whose siblings count with it whole. None when they name nothing.
pub fn naming(lists: &[&SelectorList]) -> Option<Compound> {
    let is_scope = |p: &Simple| matches!(p, Simple::Pseudo(p) if p.name == "scope");
    let mut selectors = Vec::new();
    for complex in lists.iter().flat_map(|l| &l.selectors) {
        if complex.combinators.iter().all(|&c| reaches_down(c)) {
            for compound in &complex.compounds {
                let parts: Box<[Simple]> = compound.parts.iter().filter(|p| !is_scope(p) && !matches!(p, Simple::Type(_))).cloned().collect();
                if !parts.is_empty() {
                    let compounds = Box::new([Compound { parts, pseudo_element: None }]);
                    selectors.push(Complex { compounds, combinators: Box::new([]), specificity: Specificity::default() });
                }
            }
        } else {
            selectors.push(complex.clone());
        }
    }
    let named = !selectors.is_empty();
    let of = PseudoClass::new("is".into(), Some(SelectorList { selectors }), None, String::new());
    named.then(|| Compound { parts: Box::new([Simple::Pseudo(Arc::new(of))]), pseudo_element: None })
}

/// Whether what the selector matches is the scoping root itself (`:scope`).
pub fn is_of_scope(selector: &Complex) -> bool {
    selector.compounds.last().is_some_and(|c| {
        c.parts.iter().any(|part| match part {
            Simple::Pseudo(p) => p.name == "scope" || matches!(p.name.as_str(), "is" | "where") && p.selectors.iter().flat_map(|l| &l.selectors).any(is_of_scope),
            _ => false,
        })
    })
}

/// Whether the compound is on the scoping root by naming it (`:scope`): the host has that feature too.
fn names_scope(compound: &Compound, element: ElementId) -> bool {
    SCOPE.with(Cell::get) == Some(element)
        && compound.parts.iter().any(|part| match part {
            Simple::Pseudo(p) if p.name == "scope" => true,
            Simple::Pseudo(p) if matches!(p.name.as_str(), "is" | "where" | "matches") => {
                p.selectors.iter().flat_map(|l| &l.selectors).any(|c| c.compounds.last().is_some_and(|c| names_scope(c, element)))
            }
            _ => false,
        })
}

/// `f` run with `tree` as the tree matched in.
fn in_tree<T>(tree: i32, f: impl FnOnce() -> T) -> T {
    let outer = TREE.with(|t| t.replace(tree));
    let out = f();
    TREE.with(|t| t.set(outer));
    out
}

/// `matches` for a rule of one tree's style sheets: its compounds match that tree's elements only (CSS Scoping 1 §3),
/// the ancestors of a slotted element those it has there, not the slot and what holds it; and the tree's host, by
/// `:host` alone.
pub fn matches_in(tree: i32, dom: &Dom, selector: &Complex, element: ElementId, unknown: &mut Option<String>) -> Match {
    in_tree(tree, || matches(dom, selector, element, unknown))
}

/// `f`, what it matches being none of the rule's subject (an @scope's roots and limits): a `:has()` asked there is wide.
pub fn around_subject<T>(f: impl FnOnce() -> T) -> T {
    let subject = IN_SUBJECT.with(|s| s.replace(false));
    let out = f();
    IN_SUBJECT.with(|s| s.set(subject));
    out
}

/// Whether `element` is the host of the tree matched in: it has no feature there but being that (`match_host`).
fn is_host(dom: &Dom, element: ElementId, tree: i32) -> bool {
    tree != 0 && tree != ANY_TREE && dom[element].shadow == tree
}

/// The element above `element` in the tree matched in, its host above the topmost: the flat tree's ancestors, those of
/// other trees passed over.
fn parent_in_tree(dom: &Dom, element: ElementId) -> Option<ElementId> {
    let tree = TREE.with(Cell::get);
    let mut at = parent_element(dom, element);
    if tree == ANY_TREE {
        return at;
    }
    if is_host(dom, element, tree) {
        return None;
    }
    while let Some(p) = at {
        if dom[p].tree == tree || is_host(dom, p, tree) {
            return Some(p);
        }
        at = parent_element(dom, p);
    }
    None
}

/// The slot of the tree matched in that `element` is assigned to, itself or through the slots of the trees between
/// (a slot assigned to another tree's slot).
fn slot_in_tree(dom: &Dom, element: ElementId) -> Option<ElementId> {
    let tree = TREE.with(Cell::get);
    let mut at = parent_element(dom, element);
    while let Some(p) = at.filter(|&p| dom[p].tag == "slot" && dom[p].tree != dom[element].tree) {
        if dom[p].tree == tree {
            return Some(p);
        }
        at = parent_element(dom, p);
    }
    None
}

/// The host of the shadow tree `element` is in.
pub fn host_of(dom: &Dom, element: ElementId) -> Option<ElementId> {
    let tree = dom[element].tree;
    if tree == 0 {
        return None;
    }
    if tree == crate::html::VIEW_TRANSITION_TREE {
        // (The root element hosts no shadow tree: its children are the page's.)
        return std::iter::successors(Some(element), |&e| parent_element(dom, e)).last();
    }
    let mut at = parent_element(dom, element);
    while let Some(p) = at {
        if dom[p].shadow == tree {
            return Some(p);
        }
        at = parent_element(dom, p);
    }
    None
}

/// The element of the tree matched in whose `::part(names)` `element` is: its host, or the one that host is exported
/// by (`exportparts`, CSS Shadow Parts 1 §3.2), tree after tree. (`:host::part()`: the host itself, of the tree.)
fn part_host(dom: &Dom, element: ElementId, names: &str) -> Option<ElementId> {
    let tree = TREE.with(Cell::get);
    let mut own: Vec<String> = dom[element].attr("part")?.split_ascii_whitespace().map(str::to_string).collect();
    let mut host = host_of(dom, element)?;
    loop {
        if names.split_ascii_whitespace().any(|n| !own.iter().any(|o| o == n)) {
            // (An outer name may be another: only the exported ones go on.)
            if dom[host].tree == tree {
                return None;
            }
        } else if dom[host].tree == tree || is_host(dom, host, tree) {
            return Some(host);
        }
        let exported = dom[host].attr("exportparts")?;
        own = exported
            .split(',')
            .filter_map(|e| {
                let (inner, outer) = e.split_once(':').unwrap_or((e, e));
                own.iter().any(|o| o == inner.trim()).then(|| outer.trim().to_string())
            })
            .collect();
        if own.is_empty() {
            return None;
        }
        host = host_of(dom, host)?;
    }
}

/// A compound on the host of the tree matched in, which has no feature there (CSS Scoping 1 §3.2.1): `:host`, the
/// arguments of `:host()` and `:host-context()` matched as the host's own tree sees it, and the lists naming them.
fn match_host(dom: &Dom, compound: &Compound, element: ElementId, unknown: &mut Option<String>) -> Match {
    if !names_host(compound) && !names_scope(compound, element) {
        return Match::No;
    }
    let mut result = Match::Yes;
    for part in &compound.parts {
        let m = match part {
            Simple::Type(name) => of(&**name == "*"),
            Simple::Pseudo(p) => match (p.name.as_str(), &p.selectors) {
                ("host", None) => Match::Yes,
                ("scope", None) => of(SCOPE.with(Cell::get) == Some(element)),
                ("host", Some(list)) => in_tree(dom[element].tree, || match_list_steps(dom, list, element, unknown)),
                ("host-context", Some(list)) => {
                    let (mut found, mut at) = (Match::No, Some(element));
                    while let Some(e) = at.filter(|_| found != Match::Yes) {
                        let m = in_tree(dom[e].tree, || match_list_steps(dom, list, e, unknown));
                        found = if m == Match::No { found } else { m };
                        at = parent_element(dom, e);
                    }
                    found
                }
                ("is" | "where" | "matches" | "not" | "has", Some(_)) => match_pseudo(dom, p, element, unknown),
                _ => Match::No,
            },
            _ => Match::No,
        };
        result = and(result, m);
        if result == Match::No {
            return result;
        }
    }
    result
}

fn match_steps(dom: &Dom, selector: &Complex, element: ElementId, unknown: &mut Option<String>) -> Match {
    // (A compound alone, as most of a list's are: its match is the selector's.)
    if let [compound] = &*selector.compounds {
        return if spend(1, unknown) { match_compound(dom, compound, element, unknown) } else { Match::Unknown };
    }
    // Whether the selector is matched as its rule's subject (the rule's own, or a list's in its subject compound): its
    // last compound then is, the others are not.
    let subject = IN_SUBJECT.with(Cell::get);
    let mut walks: Vec<Walk> = Vec::new();
    // The compound to match next, its element, and that element's index among its siblings when known.
    let mut enter = Some((selector.compounds.len() - 1, element, None::<usize>));
    loop {
        // Match a compound on its element, then try its combinator's first candidate.
        let (mut status, mut maybe) = (Status::FailsLocally, false);
        if let Some((index, element, known)) = enter.take() {
            if !spend(1, unknown) {
                return Match::Unknown;
            }
            let above = subject && index + 1 < selector.compounds.len();
            if above {
                IN_SUBJECT.with(|s| s.set(false));
            }
            let here = match_compound(dom, &selector.compounds[index], element, unknown);
            if above {
                IN_SUBJECT.with(|s| s.set(true));
            }
            if here == Match::No {
                (status, maybe) = (Status::FailsLocally, false);
            } else if index == 0 {
                (status, maybe) = if here == Match::Yes { (Status::Matches, false) } else { (Status::FailsLocally, true) };
            } else {
                let combinator = selector.combinators[index - 1];
                let first = match combinator {
                    SLOTTED => slot_in_tree(dom, element).map(|slot| (slot, 0)),
                    PART => part_names(&selector.compounds[index]).and_then(|names| part_host(dom, element, names)).map(|host| (host, 0)),
                    _ => match first_candidate(dom, element, combinator, known, unknown) {
                        Some(first) => first,
                        None => return Match::Unknown,
                    },
                };
                match first {
                    Some((at, sibling)) => {
                        walks.push(Walk { index, here, combinator, at, sibling, maybe: false });
                        let known = (!reaches_down(combinator)).then_some(sibling);
                        enter = Some((index - 1, at, known));
                        continue;
                    }
                    None => {
                        status = if reaches_down(combinator) { Status::FailsCompletely } else { Status::FailsAllSiblings };
                    }
                }
                // No candidate: the failure is this compound's result, whatever its own match.
            }
        }
        // Give the result to the compounds waiting for it, the latest first.
        loop {
            let Some(walk) = walks.last_mut() else {
                return match (status, maybe) {
                    (Status::Matches, _) => Match::Yes,
                    (_, true) => Match::Unknown,
                    _ => Match::No,
                };
            };
            walk.maybe |= maybe;
            let decided = match walk.combinator {
                // An ancestor: the next one unless it matched or no ancestor can.
                b' ' => matches!(status, Status::Matches | Status::FailsCompletely),
                // A sibling: the previous one unless it matched or no sibling can.
                b'~' => matches!(status, Status::Matches | Status::FailsAllSiblings | Status::FailsCompletely),
                // The parent or the sibling just before: the one candidate.
                _ => true,
            };
            if !decided {
                if let Some((at, sibling)) = next_candidate(dom, walk) {
                    (walk.at, walk.sibling) = (at, sibling);
                    let known = (walk.combinator == b'~').then_some(sibling);
                    enter = Some((walk.index - 1, at, known));
                    break;
                }
                status = if walk.combinator == b' ' { Status::FailsCompletely } else { Status::FailsAllSiblings };
            }
            // The candidates' result through this compound's own match.
            let walk = walks.pop().unwrap();
            (status, maybe) = match status {
                Status::Matches if walk.here == Match::Yes => (Status::Matches, false),
                // Matched beyond an unknown compound: might match; another candidate may still.
                Status::Matches => (Status::FailsLocally, true),
                // Failed: might still match if a candidate tried might have.
                failed => (failed, walk.maybe),
            };
        }
    }
}

/// The first candidate for the compound before `element`'s across `combinator`: its parent, or the element sibling
/// before it (`known`, its index among its siblings when known), with its index; Some(None) when there is none, None
/// when the step budget is spent finding its place.
fn first_candidate(dom: &Dom, element: ElementId, combinator: u8, known: Option<usize>, unknown: &mut Option<String>) -> Option<Option<(ElementId, usize)>> {
    if matches!(combinator, b' ' | b'>') {
        return Some(parent_in_tree(dom, element).map(|p| (p, 0)));
    }
    let Some(p) = dom[element].parent else { return Some(None) };
    let children = &dom[p].children;
    // Its place, found once (a step for each sibling looked at) and carried along the walk after.
    let at = match known {
        Some(at) => at,
        None => place(dom, element, unknown)?.map_or(0, |p| p.index),
    };
    Some(previous_element_at(dom, children, at))
}

/// The walk's next candidate: the ancestor above the one tried, or the element sibling before it.
fn next_candidate(dom: &Dom, walk: &Walk) -> Option<(ElementId, usize)> {
    if walk.combinator == b' ' {
        parent_in_tree(dom, walk.at).map(|p| (p, 0))
    } else {
        let children = &dom[dom[walk.at].parent.unwrap()].children;
        previous_element_at(dom, children, walk.sibling)
    }
}

fn and(a: Match, b: Match) -> Match {
    if a == Match::No || b == Match::No {
        Match::No
    } else if a == Match::Unknown || b == Match::Unknown {
        Match::Unknown
    } else {
        Match::Yes
    }
}

fn of(value: bool) -> Match {
    if value { Match::Yes } else { Match::No }
}

/// Whether `element` is `inner` or one of its ancestors.
fn within(dom: &Dom, element: ElementId, inner: ElementId) -> bool {
    let mut e = Some(inner);
    while let Some(x) = e {
        if x == element {
            return true;
        }
        e = dom[x].parent;
    }
    false
}

pub fn parent_element(dom: &Dom, element: ElementId) -> Option<ElementId> {
    dom[element].parent.filter(|&p| dom[p].tag != "#document")
}

/// The names in the `::part()` a compound is of (`parse_complex`).
fn part_names(compound: &Compound) -> Option<&str> {
    compound.parts.iter().find_map(|p| match p {
        Simple::Pseudo(p) if p.name == "part" => Some(p.argument.as_str()),
        _ => None,
    })
}

fn match_compound(dom: &Dom, compound: &Compound, element: ElementId, unknown: &mut Option<String>) -> Match {
    if is_host(dom, element, TREE.with(Cell::get)) {
        return match_host(dom, compound, element, unknown);
    }
    let mut result = Match::Yes;
    for part in &compound.parts {
        result = and(result, match_simple(dom, part, element, unknown));
        if result == Match::No {
            return result;
        }
    }
    result
}

pub fn match_list(dom: &Dom, list: &SelectorList, element: ElementId, unknown: &mut Option<String>) -> Match {
    in_pass(|| match_list_steps(dom, list, element, unknown))
}

fn match_list_steps(dom: &Dom, list: &SelectorList, element: ElementId, unknown: &mut Option<String>) -> Match {
    let mut result = Match::No;
    for selector in &list.selectors {
        let m = match_steps(dom, selector, element, unknown);
        if m == Match::Yes {
            return m;
        }
        if m == Match::Unknown {
            result = Match::Unknown;
        }
    }
    result
}

fn match_simple(dom: &Dom, part: &Simple, element: ElementId, unknown: &mut Option<String>) -> Match {
    match part {
        Simple::Type(name) => of(&**name == "*" || dom[element].local_name() == &**name),
        Simple::Id(name) => of(dom[element].id_name() == Some(&**name)),
        Simple::Class(name) => of(dom[element].has_class(name)),
        Simple::Attribute(a) => of(match_attribute(dom, element, &a.name, a.op.as_deref(), &a.value, a.ignore_case)),
        Simple::Pseudo(pseudo) => match_pseudo(dom, pseudo, element, unknown),
    }
}

fn upper1(c: char) -> char {
    crate::casing::upper(c)
}

/// .NET's `StringComparison.OrdinalIgnoreCase` equality (simple case mapping, char by char).
pub fn eq_ci(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(b);
    }
    a.chars().map(upper1).eq(b.chars().map(upper1))
}

pub fn starts_with_ci(a: &str, prefix: &str) -> bool {
    let a: Vec<char> = a.chars().map(upper1).collect();
    let p: Vec<char> = prefix.chars().map(upper1).collect();
    a.starts_with(&p)
}

fn ends_with_ci(a: &str, suffix: &str) -> bool {
    let a: Vec<char> = a.chars().map(upper1).collect();
    let p: Vec<char> = suffix.chars().map(upper1).collect();
    a.ends_with(&p)
}

fn contains_ci(a: &str, part: &str) -> bool {
    let a: Vec<char> = a.chars().map(upper1).collect();
    let p: Vec<char> = part.chars().map(upper1).collect();
    p.is_empty() || a.windows(p.len()).any(|w| w == p.as_slice())
}

pub(crate) fn match_attribute(dom: &Dom, element: ElementId, name: &str, op: Option<&str>, value: &str, ignore_case: bool) -> bool {
    dom[element].attr(name).is_some_and(|actual| attribute_is(actual, op, value, ignore_case))
}

/// Whether an attribute whose value is `actual` is what an attribute selector says (`op`: None for `[name]`).
pub(crate) fn attribute_is(actual: &str, op: Option<&str>, value: &str, ignore_case: bool) -> bool {
    let Some(op) = op else { return true };
    let eq = |a: &str, b: &str| if ignore_case { eq_ci(a, b) } else { a == b };
    match op {
        "=" => eq(actual, value),
        "~=" => !value.is_empty() && !value.chars().any(char::is_whitespace) && class_words(actual).any(|w| eq(w, value)),
        "|=" => {
            eq(actual, value)
                || if ignore_case { starts_with_ci(actual, &format!("{value}-")) } else { actual.starts_with(&format!("{value}-")) }
        }
        "^=" => !value.is_empty() && if ignore_case { starts_with_ci(actual, value) } else { actual.starts_with(value) },
        "$=" => !value.is_empty() && if ignore_case { ends_with_ci(actual, value) } else { actual.ends_with(value) },
        "*=" => !value.is_empty() && if ignore_case { contains_ci(actual, value) } else { actual.contains(value) },
        _ => false,
    }
}

/// The pseudo-classes the pointer and the focus change.
pub fn is_state(name: &str) -> bool {
    matches!(name, "hover" | "active" | "focus" | "focus-visible" | "focus-within")
}

/// The pseudo-class a relative selector of `:has()` starts with, matching only the element `:has()` is on (`HAS_ANCHOR`);
/// no author's selector can name it.
const HAS_ANCHOR_NAME: &str = "-lily-has-anchor";

/// The work one compilation, or one restyling pass, may give the selectors' matching, in steps:
/// - each rule tried on an element, and each name its ancestor filter asks for (`Cascade::cascade`);
/// - each compound matched, in the lists of `:is()`, `:not()`, `:where()`, `:nth-child(… of S)` and `:has()` too;
/// - each node `:has()` walks, each sibling `:nth-child(… of S)` walks, each child `:empty` looks at (text too);
/// - each child of a parent the first time the place of one of them is asked in the pass (`place`).
///
/// The audit of 2026-11-25: only `:has()`'s work was counted (N-3: 10,000 rules of 300 compounds took 83.6 s, `x ~ i` on
/// 100,000 siblings over 100 s), and of it not the lists inside it (N-2: `body:has(:is(:is(… .none *) *))` on 100 nested
/// divs, 37.6 s). Past it the page is refused (N-4, `MatchPass::refused`): nothing drawn, the reason instead; those
/// pages are refused after 0.6 to 1.5 s of matching. Measured with `LILYFRAME_MATCH_STATS` on 2026-11-26: VsCompiled's
/// largest pass, its start and a minute of use, 1,362,324 steps (a fifteenth of this); the largest of the corpus's 180
/// sites, 4,898,418 (big-wikipedia-earth's compilation: a quarter). The C# `CssSelectors.MaxMatchSteps`.
pub const MAX_MATCH_STEPS: u64 = 20_000_000;

/// The steps a page's passes may take in one second, all together: a script changing a class at each frame does not buy
/// a new budget each time. VsCompiled's busiest second: 4,045,708 steps (a twelfth of this). The C#
/// `CssSelectors.MaxMatchStepsPerSecond`.
pub const MAX_MATCH_STEPS_PER_SECOND: u64 = 50_000_000;

/// The steps a page's passes may take in one minute, all together: a page that stays just under the two caps above,
/// pass after pass, does not keep a core busy for as long as it is open. VsCompiled's start and first minute of use:
/// 79,701,453 steps (a tenth of this). The C# `CssSelectors.MaxMatchStepsPerMinute`.
pub const MAX_MATCH_STEPS_PER_MINUTE: u64 = 800_000_000;

/// The steps a bundle's state sections may take in all (`MatchWindow::together`): its passes are the compiler's own, one
/// for each state and each width, as many a second as the machine runs, so they are counted together and not by the
/// second (the corpus's busiest second there: 11,443,735 steps, tw2-nordic-store, and a faster machine does more).
/// About ten seconds of matching at the worst (20 million steps took 0.65 to 2.1 s on the audit's hostile pages). Two
/// sites of the corpus take more, big-mdn-grid 815,807,366 steps (28,558 passes) and big-bootstrap-docs-navbar
/// 628,200,710; the others at most 113,220,043 (pico-html). Only an offline tool's explicit option gives more
/// (`states::state_sections_offline`, `compile_site --state-budget`): never a host, the C ABI, the page or a file of
/// its site (the audit's decision of 2026-11-26). The C# `CssSelectors.MaxMatchStepsABundle`.
pub const MAX_MATCH_STEPS_A_BUNDLE: u64 = 250_000_000;

/// Why a page whose state sections went past their budget has none (the C# `CssSelectors.PastBundleBudget`).
pub fn past_bundle_budget(budget: u64) -> String {
    format!("the selectors' matching past a bundle's budget for its state sections ({budget} steps; an offline tool raises it with --state-budget)")
}

/// Why a page whose matching went past its budget is refused (the C# `CssSelectors.PastBudget`).
pub fn past_budget() -> String {
    format!("the selectors' matching past its budget ({MAX_MATCH_STEPS} steps a pass, {MAX_MATCH_STEPS_PER_SECOND} a second, {MAX_MATCH_STEPS_PER_MINUTE} a minute)")
}

/// A page's matching over its passes, its compilations (the host compiling it again after its scripts changed it) and
/// its restyles alike: the second and the minute it counts from, the steps its passes took in each, and why it is
/// refused once one went past its budget. Shared by a page's compilations through `CompileOptions::match_window` (the C# `MatchWindow`).
#[derive(Clone, Debug, Default)]
pub struct MatchWindow {
    pub since: Option<std::time::Instant>,
    pub used: u64,
    pub minute_since: Option<std::time::Instant>,
    pub minute_used: u64,
    pub refused: Option<String>,
    /// Its passes counted together from here, whenever they come, not by the second nor the minute: the steps they may
    /// take in all (`MAX_MATCH_STEPS_A_BUNDLE`, or what an offline tool was told).
    pub together: Option<u64>,
}

/// A page's `MatchWindow`, held by its compilation and by the host that compiles it again.
pub type PageWindow = std::rc::Rc<RefCell<MatchWindow>>;

/// The matching of the pass being run on this thread.
#[derive(Clone, Copy)]
struct PassState {
    active: bool,
    steps: u64,
    limit: u64,
    exhausted: bool,
}

const NO_PASS: PassState = PassState { active: false, steps: 0, limit: MAX_MATCH_STEPS, exhausted: false };

/// What `:has()` was asked of an element in a pass (`MatchPass::take_has_asked`): of what is under it (`HAS_BELOW`, a
/// relative selector starting with a descendant or child combinator), of its later siblings and what is under them
/// (`HAS_AFTER`), and from another compound than its rule's subject (`HAS_WIDE`: the rule's subject is then under it
/// or after it). A change of the DOM builds again the elements whose `:has()` looks at it (`Compilation::has_reach`),
/// as Blink marks them (AffectedBySubjectHas, AffectedByNonSubjectHas and AncestorsOrAncestorSiblingsAffectedByHas,
/// core/dom/element.h and core/css/style_engine.cc @158.0.8127.100; read, not copied).
pub const HAS_BELOW: u8 = 1;
pub const HAS_AFTER: u8 = 2;
pub const HAS_WIDE: u8 = 4;
/// Asked of its rule's subject too.
pub const HAS_OWN: u8 = 8;

/// What a `:has()` asked of an element from another compound than its rule's subject (`HAS_WIDE`) was answered: as long as
/// it still is (`still_so`), what is under the element matches as it did, whatever changed there. (`body:has(dialog[open])
/// .menu` built the whole page again at each element a script put in it: animejs.com's start, 208 times, 10 s.)
#[derive(Clone, Debug)]
pub struct HasAnswer {
    text: std::rc::Rc<str>,
    list: std::rc::Rc<SelectorList>,
    tree: i32,
    /// None: not one to be asked again as it was (in an @scope, or with no answer).
    answer: Option<bool>,
}

impl HasAnswer {
    pub fn same_question(&self, other: &HasAnswer) -> bool {
        self.tree == other.tree && self.text == other.text
    }

    /// Whether it is answered on `element` as it was, asked now (in a pass, `start_match_pass`).
    pub fn still_so(&self, dom: &Dom, element: ElementId) -> bool {
        let Some(answer) = self.answer else { return false };
        let (tree, scope) = (TREE.replace(self.tree), SCOPE.replace(None));
        let now = has_matches(dom, &self.list, element, &mut None);
        TREE.set(tree);
        SCOPE.set(scope);
        now == if answer { Match::Yes } else { Match::No }
    }
}

type HasLists = crate::fast::HashMap<std::rc::Rc<str>, std::rc::Rc<SelectorList>>;
type HasAnswers = crate::fast::HashMap<ElementId, Vec<HasAnswer>>;

thread_local! {
    /// The element the `:has()` being matched is on.
    static HAS_ANCHOR: std::cell::Cell<Option<ElementId>> = const { std::cell::Cell::new(None) };
    /// The elements `:has()` was asked of in the pass, and how (`HAS_BELOW`, `HAS_AFTER`, `HAS_WIDE`).
    static HAS_ASKED: RefCell<crate::fast::HashMap<ElementId, u8>> = RefCell::new(crate::fast::HashMap::default());
    /// What those asked from another compound than the subject were answered.
    static HAS_ANSWERS: RefCell<HasAnswers> = RefCell::new(HasAnswers::default());
    /// The lists of `:has()` asked so, by their text: one of each kept, not one an answer.
    static HAS_LISTS: RefCell<HasLists> = RefCell::new(HasLists::default());
    /// Whether the compound being matched is its rule's subject (through the lists it is in).
    static IN_SUBJECT: Cell<bool> = const { Cell::new(true) };
    static PASS: Cell<PassState> = const { Cell::new(NO_PASS) };
    /// How many passes started on this thread (`pass_number`).
    static PASSES: Cell<u64> = const { Cell::new(0) };
    /// The pass's `Places`, by parent: the DOM does not change during a pass.
    static PLACES: RefCell<crate::fast::HashMap<ElementId, std::rc::Rc<Places>>> = RefCell::new(crate::fast::HashMap::default());
    /// The pass's ancestor filters, by parent: the filter of its children (`ancestors_of`).
    static ANCESTORS: RefCell<crate::fast::HashMap<ElementId, std::rc::Rc<AncestorFilter>>> = RefCell::new(crate::fast::HashMap::default());
    static STATS: bool = std::env::var_os("LILYFRAME_MATCH_STATS").is_some();
}

/// A pass's matching budget, from `start_match_pass` to its drop (a panic too): its steps are then counted in its page's
/// second, the page refused if it went past its budget, and the thread's state of the pass it was inside put back (the
/// audit's N-1: a restyle after a script's change was not framed, and the thread's count went on from page to page).
pub struct MatchPass {
    window: PageWindow,
    outer: PassState,
    outer_places: crate::fast::HashMap<ElementId, std::rc::Rc<Places>>,
    outer_ancestors: crate::fast::HashMap<ElementId, std::rc::Rc<AncestorFilter>>,
    outer_asked: crate::fast::HashMap<ElementId, u8>,
    outer_answers: HasAnswers,
    outer_lists: HasLists,
    kind: &'static str,
    started: std::time::Instant,
}

/// The pass the thread is in, or was last in: a number each pass's start changes. What is read of the DOM may be kept
/// for as long as it stays the same, the DOM changing between passes, not during one.
pub fn pass_number() -> u64 {
    PASSES.with(Cell::get)
}

/// Whether the thread is in a pass now: outside any, the DOM may change between two matchings.
pub(crate) fn passing() -> bool {
    PASS.with(Cell::get).active
}

/// A compilation's or a restyling pass's matching budget: `MAX_MATCH_STEPS`, or what is left of
/// `MAX_MATCH_STEPS_PER_SECOND` in the page's current second or of `MAX_MATCH_STEPS_PER_MINUTE` in its current minute
/// (of `MAX_MATCH_STEPS_A_BUNDLE`, for a window whose passes are counted together); none when the page is refused
/// already. `kind` names the
/// pass in `LILYFRAME_MATCH_STATS`'s lines.
pub fn start_match_pass(window: &PageWindow, kind: &'static str) -> MatchPass {
    let started = std::time::Instant::now();
    let (limit, refused) = {
        let mut w = window.borrow_mut();
        let over = |since: Option<std::time::Instant>, seconds: u64| since.is_none_or(|since| started.duration_since(since) >= std::time::Duration::from_secs(seconds));
        let left = if let Some(budget) = w.together {
            budget.saturating_sub(w.used)
        } else {
            if over(w.since, 1) {
                (w.since, w.used) = (Some(started), 0);
            }
            if over(w.minute_since, 60) {
                (w.minute_since, w.minute_used) = (Some(started), 0);
            }
            MAX_MATCH_STEPS_PER_SECOND.saturating_sub(w.used).min(MAX_MATCH_STEPS_PER_MINUTE.saturating_sub(w.minute_used))
        };
        (MAX_MATCH_STEPS.min(left), w.refused.is_some())
    };
    let pass = PassState { active: true, steps: 0, limit: if refused { 0 } else { limit }, exhausted: refused };
    PASSES.with(|n| n.set(n.get() + 1));
    let outer = PASS.with(|p| p.replace(pass));
    IN_SUBJECT.with(|s| s.set(true));
    MatchPass {
        window: window.clone(),
        outer,
        outer_places: PLACES.with(|p| p.take()),
        outer_ancestors: ANCESTORS.with(|a| a.take()),
        outer_asked: HAS_ASKED.with(|a| a.take()),
        outer_answers: HAS_ANSWERS.with(|a| a.take()),
        outer_lists: HAS_LISTS.with(|l| l.take()),
        kind,
        started,
    }
}

impl MatchPass {
    /// The steps the pass took so far.
    pub fn steps(&self) -> u64 {
        PASS.with(Cell::get).steps
    }

    /// The elements `:has()` was asked of in the pass so far, and how (`HAS_BELOW`, `HAS_AFTER`, `HAS_WIDE`); the
    /// pass goes on with none.
    pub fn take_has_asked(&self) -> crate::fast::HashMap<ElementId, u8> {
        HAS_ASKED.with(|a| a.take())
    }

    /// What was answered of those asked from another compound than their rule's subject (`HasAnswer`); the pass goes on
    /// with none.
    pub fn take_has_answers(&self) -> crate::fast::HashMap<ElementId, Vec<HasAnswer>> {
        HAS_ANSWERS.with(|a| a.take())
    }

    /// Why the page is refused: this pass went past its budget, or an earlier one did.
    pub fn refused(&self) -> Option<String> {
        if PASS.with(Cell::get).exhausted {
            return Some(self.window.borrow().refused.clone().unwrap_or_else(past_budget));
        }
        None
    }
}

impl Drop for MatchPass {
    fn drop(&mut self) {
        let pass = PASS.with(|p| p.replace(self.outer));
        PLACES.with(|p| p.replace(std::mem::take(&mut self.outer_places)));
        ANCESTORS.with(|a| a.replace(std::mem::take(&mut self.outer_ancestors)));
        HAS_ASKED.with(|a| a.replace(std::mem::take(&mut self.outer_asked)));
        HAS_ANSWERS.with(|a| a.replace(std::mem::take(&mut self.outer_answers)));
        HAS_LISTS.with(|l| l.replace(std::mem::take(&mut self.outer_lists)));
        let used = {
            let mut w = self.window.borrow_mut();
            w.used = w.used.saturating_add(pass.steps);
            w.minute_used = w.minute_used.saturating_add(pass.steps);
            if pass.exhausted && w.refused.is_none() {
                w.refused = Some(match w.together {
                    Some(budget) if w.used > budget => past_bundle_budget(budget),
                    _ => past_budget(),
                });
            }
            w.used
        };
        if STATS.with(|s| *s) {
            let ms = self.started.elapsed().as_secs_f64() * 1000.0;
            eprintln!("lilyframe-match: {} {} steps in {ms:.1} ms, {used} in the page's second{}", self.kind, pass.steps, if pass.exhausted { ", past its budget" } else { "" });
        }
        // A pass inside another (a page compiled while another is): its steps are the outer one's too.
        if self.outer.active {
            let mut outer = self.outer;
            outer.steps = outer.steps.saturating_add(pass.steps);
            outer.exhausted |= outer.steps > outer.limit;
            PASS.with(|p| p.set(outer));
        }
    }
}

/// Puts the thread's pass back (a matching outside any pass, which has one of its own, and its own `Places`).
struct PutBack(PassState);

impl Drop for PutBack {
    fn drop(&mut self) {
        PASS.with(|p| p.set(self.0));
        PLACES.with(|p| p.borrow_mut().clear());
        ANCESTORS.with(|a| a.borrow_mut().clear());
        HAS_ASKED.with(|a| a.borrow_mut().clear());
    }
}

/// `f` in the current pass, or outside any (a test, a tool) in a pass of its own: no matching is unbounded.
fn in_pass<T>(f: impl FnOnce() -> T) -> T {
    let state = PASS.with(Cell::get);
    if state.active {
        return f();
    }
    let _back = PutBack(PASS.with(|p| p.replace(PassState { active: true, ..NO_PASS })));
    f()
}

/// `n` steps of the pass's matching; false past its budget (the reason noted): the page is then refused, and every
/// matching after it fails at once.
pub(crate) fn spend(n: u64, unknown: &mut Option<String>) -> bool {
    let mut pass = PASS.with(Cell::get);
    // Outside any pass (a cascade asked directly), counted only in `matches`'s pass of its own.
    if !pass.active {
        return true;
    }
    if !pass.exhausted {
        pass.steps = pass.steps.saturating_add(n);
        pass.exhausted = pass.steps > pass.limit;
        PASS.with(|p| p.set(pass));
        if !pass.exhausted {
            return true;
        }
    }
    if unknown.is_none() {
        *unknown = Some(past_budget());
    }
    false
}

/// Where a parent's element children are among their siblings, listed once a pass for all of them (as Blink's
/// `NthIndexCache`, core/dom/nth_index_cache.h @158.0.8127.100; read, not copied): looked up child by child, a row of
/// 20,000 siblings asking `:nth-child(odd)` or the place a sibling combinator starts from was walked 20,000 times.
#[derive(Default)]
struct Places {
    /// Each element child: its index among the children (text too), the element siblings before it, and those of its type.
    of: crate::fast::HashMap<ElementId, [u32; 3]>,
    elements: u32,
    types: crate::fast::HashMap<String, u32>,
}

/// An element's place among its siblings: its index among its parent's children (text too), the element siblings
/// before it and how many there are with it, and the same of its type.
#[derive(Clone, Copy)]
struct Place {
    index: usize,
    before: u32,
    elements: u32,
    before_of_type: u32,
    of_type: u32,
}

/// `element`'s place among its siblings: Some(None) without a parent. The first asked of a parent in a pass lists its
/// children, a step for each (text too); None past the budget. The C# `CssSelectors.PlaceOf`.
fn place(dom: &Dom, element: ElementId, unknown: &mut Option<String>) -> Option<Option<Place>> {
    let Some(parent) = dom[element].parent else { return Some(None) };
    let known = PLACES.with(|p| p.borrow().get(&parent).cloned());
    let places = match known {
        Some(places) => places,
        None => {
            let children = &dom[parent].children;
            if !spend(children.len() as u64, unknown) {
                return None;
            }
            // (A view transition's box is beside the page's elements, in a tree of its own: none of them.)
            let apart = (dom[parent].tag == "html").then_some(dom[parent].tree);
            let mut places = Places::default();
            for (i, &c) in children.iter().enumerate() {
                if dom[c].is_text() || apart.is_some_and(|tree| dom[c].tree != tree) {
                    continue;
                }
                let of_type = places.types.entry(dom[c].tag.clone()).or_insert(0);
                places.of.insert(c, [i as u32, places.elements, *of_type]);
                *of_type += 1;
                places.elements += 1;
            }
            let places = std::rc::Rc::new(places);
            PLACES.with(|p| p.borrow_mut().insert(parent, places.clone()));
            places
        }
    };
    Some(places.of.get(&element).map(|&[index, before, before_of_type]| Place {
        index: index as usize,
        before,
        elements: places.elements,
        before_of_type,
        of_type: places.types.get(&dom[element].tag).copied().unwrap_or(0),
    }))
}

/// What `sibling-index()` and `sibling-count()` are on `element` (CSS Values 5 §9), text not counted; None past the budget.
pub(crate) fn among_siblings(dom: &Dom, element: ElementId) -> Option<[u32; 2]> {
    let place = in_pass(|| place(dom, element, &mut None))?;
    Some(place.map_or([1, 1], |place| [place.before + 1, place.elements]))
}

/// Walks `element`'s siblings on one side, nearest first: those before it, or with `after` those after it. Each node
/// walked is a step (text too); `each` is given each element and says whether to go on. False past the budget. The C#
/// `CssSelectors.WalkSiblings`.
fn walk_siblings(dom: &Dom, element: ElementId, after: bool, unknown: &mut Option<String>, mut each: impl FnMut(ElementId, &mut Option<String>) -> bool) -> bool {
    let Some(here) = place(dom, element, unknown) else { return false };
    let (Some(here), Some(parent)) = (here, dom[element].parent) else { return true };
    let children = &dom[parent].children;
    let mut at = here.index;
    loop {
        let next = if after { (at + 1 < children.len()).then(|| at + 1) } else { at.checked_sub(1) };
        let Some(i) = next else { return true };
        at = i;
        if !spend(1, unknown) {
            return false;
        }
        if !dom[children[i]].is_text() && !each(children[i], unknown) {
            return true;
        }
    }
}

/// What a relative selector of `:has()` on `element` can reach, in document order (text nodes too), walked as they
/// are tried, not listed first (H-1: each `:has(~ …)` of 20,000 siblings listed the siblings after it and their
/// subtrees): with a leading descendant or child combinator, its descendants; with a leading sibling one, the siblings
/// after it and theirs. Only as far as the selector goes: without a descendant combinator, as many levels down as it has
/// child combinators; without `~`, as many siblings along as it has `+` (`:has(+ i)` tries one sibling). The C#
/// `CssSelectors.HasCandidates`.
struct HasCandidates<'a> {
    dom: &'a Dom,
    depth_reach: usize,
    /// The subtrees being walked: a node, the index of its next child, and that child's depth (its children taken one
    /// at a time, none listed before it is tried).
    stack: Vec<(ElementId, usize, usize)>,
    /// The siblings still to walk: their parent, the next index, and how many more may be taken.
    siblings: Option<(ElementId, usize, usize)>,
}

impl<'a> HasCandidates<'a> {
    /// None past the budget (`place`: its parent's children listed once a pass).
    fn new(dom: &'a Dom, element: ElementId, relative: &Complex, unknown: &mut Option<String>) -> Option<Self> {
        let combinators = &relative.combinators;
        let depth_reach = if combinators.contains(&b' ') { usize::MAX } else { combinators.iter().filter(|&&c| c == b'>').count() };
        let mut walk = HasCandidates { dom, depth_reach, stack: Vec::new(), siblings: None };
        if matches!(combinators[0], b' ' | b'>') {
            walk.stack.push((element, 0, 1));
        } else if let Some(parent) = dom[element].parent {
            let reach = if combinators.contains(&b'~') { usize::MAX } else { combinators.iter().filter(|&&c| c == b'+').count() };
            let at = place(dom, element, unknown)?.map_or(usize::MAX, |p| p.index + 1);
            walk.siblings = Some((parent, at, reach));
        }
        Some(walk)
    }
}

impl Iterator for HasCandidates<'_> {
    type Item = ElementId;
    fn next(&mut self) -> Option<ElementId> {
        loop {
            if let Some((node, next, depth)) = self.stack.last_mut() {
                let (node, depth) = (*node, *depth);
                let Some(&child) = self.dom[node].children.get(*next) else {
                    self.stack.pop();
                    continue;
                };
                *next += 1;
                if depth < self.depth_reach {
                    self.stack.push((child, 0, depth + 1));
                }
                return Some(child);
            }
            let (parent, at, reach) = self.siblings.as_mut()?;
            let children = &self.dom[*parent].children;
            if *at >= children.len() || *reach == 0 {
                return None;
            }
            let sibling = children[*at];
            *at += 1;
            if !self.dom[sibling].is_text() {
                *reach -= 1;
            }
            if self.depth_reach > 0 {
                self.stack.push((sibling, 0, 1));
            }
            return Some(sibling);
        }
    }
}

/// `:has(list)` on `element` (Selectors 4 §4.5): some element its relative selectors reach from it matches; each tried
/// as the selector anchored to `element`, among its descendants, or with a leading sibling combinator the siblings after
/// it and theirs (`HasCandidates`). Unknown past the matching's budget, or for a list naming a state (kept empty).
fn match_has(dom: &Dom, list: &SelectorList, text: &str, element: ElementId, unknown: &mut Option<String>) -> Match {
    if list.selectors.is_empty() {
        if unknown.is_none() {
            *unknown = Some(":has()".into());
        }
        return Match::Unknown;
    }
    // What it looks at, and from where in its rule: a change there asks it again (`HAS_ASKED`).
    let own = IN_SUBJECT.with(Cell::get);
    let mut asked = if own { HAS_OWN } else { HAS_WIDE };
    for complex in &list.selectors {
        asked |= if matches!(complex.combinators[0], b' ' | b'>') { HAS_BELOW } else { HAS_AFTER };
    }
    HAS_ASKED.with(|a| *a.borrow_mut().entry(element).or_insert(0) |= asked);
    if own {
        return has_matches(dom, list, element, unknown);
    }
    // (Asked for each element its rule may be the subject of: once in the pass, the DOM the same all along.)
    let tree = TREE.with(Cell::get);
    let scoped = SCOPE.with(Cell::get).is_some();
    let known = HAS_ANSWERS.with(|a| a.borrow().get(&element).and_then(|all| all.iter().find(|x| x.tree == tree && *x.text == *text).map(|x| x.answer)));
    if let Some(Some(answer)) = known
        && !scoped
        && passing()
    {
        return if answer { Match::Yes } else { Match::No };
    }
    let result = has_matches(dom, list, element, unknown);
    let answer = match result {
        Match::Yes if !scoped => Some(true),
        Match::No if !scoped => Some(false),
        _ => None,
    };
    if known.is_none() {
        let (text, list) = HAS_LISTS.with(|l| {
            let mut l = l.borrow_mut();
            if let Some((text, list)) = l.get_key_value(text) {
                return (text.clone(), list.clone());
            }
            let (text, list): (std::rc::Rc<str>, std::rc::Rc<SelectorList>) = (text.into(), list.clone().into());
            l.insert(text.clone(), list.clone());
            (text, list)
        });
        HAS_ANSWERS.with(|a| a.borrow_mut().entry(element).or_default().push(HasAnswer { text, list, tree, answer }));
    } else if answer.is_none() {
        // (The same text asked in an @scope and out of one.)
        HAS_ANSWERS.with(|a| {
            if let Some(all) = a.borrow_mut().get_mut(&element) {
                all.iter_mut().filter(|x| x.tree == tree && *x.text == *text).for_each(|x| x.answer = None);
            }
        });
    }
    result
}

/// `match_has`'s answer.
fn has_matches(dom: &Dom, list: &SelectorList, element: ElementId, unknown: &mut Option<String>) -> Match {
    let outer = HAS_ANCHOR.with(|a| a.replace(Some(element)));
    let mut result = Match::No;
    for complex in &list.selectors {
        match match_relative(dom, complex, element, unknown) {
            ControlFlow::Break(decided) => {
                result = decided;
                break;
            }
            ControlFlow::Continue(Match::Unknown) => result = Match::Unknown,
            ControlFlow::Continue(_) => {}
        }
    }
    HAS_ANCHOR.with(|a| a.set(outer));
    result
}

/// One relative selector of :has() on its candidates from `element`: Break with the list's result when it is decided
/// (a candidate matches, or the step budget is spent), else Continue with No or Unknown (a candidate might match).
fn match_relative(dom: &Dom, complex: &Complex, element: ElementId, unknown: &mut Option<String>) -> ControlFlow<Match, Match> {
    let Some(candidates) = HasCandidates::new(dom, element, complex, unknown) else { return ControlFlow::Break(Match::Unknown) };
    let mut result = Match::No;
    for candidate in candidates {
        // Every node walked is a step, text too, as each compound matched.
        if !spend(1, unknown) {
            return ControlFlow::Break(Match::Unknown);
        }
        let tree = TREE.with(Cell::get);
        if dom[candidate].is_text() || tree != ANY_TREE && dom[candidate].tree != tree {
            continue;
        }
        match match_steps(dom, complex, candidate, unknown) {
            Match::Yes => return ControlFlow::Break(Match::Yes),
            Match::Unknown => result = Match::Unknown,
            Match::No => {}
        }
    }
    ControlFlow::Continue(result)
}

/// Whether `selector` has a `:has()` anywhere (none may be in another).
pub fn uses_has(selector: &Complex) -> bool {
    selector.compounds.iter().any(|compound| {
        compound.parts.iter().any(|part| match part {
            Simple::Pseudo(p) => p.name == "has" || p.selectors.as_ref().is_some_and(|l| l.selectors.iter().any(uses_has)),
            _ => false,
        })
    })
}

/// Whether `selector` names a state of the pointer or the focus anywhere, in `:is()` and `:not()` too.
pub fn uses_state(selector: &Complex) -> bool {
    selector.compounds.iter().any(|compound| {
        compound.parts.iter().any(|part| match part {
            Simple::Pseudo(p) => is_state(&p.name) || p.selectors.as_ref().is_some_and(|l| l.selectors.iter().any(uses_state)),
            _ => false,
        })
    })
}

/// Whether `element` is `inner` or one of its ancestors, or the control of a label that is.
pub fn in_chain(dom: &Dom, element: ElementId, inner: Option<ElementId>) -> bool {
    let mut e = inner;
    while let Some(x) = e {
        if x == element {
            return true;
        }
        if dom[x].tag == "label" && LABELABLE.contains(&dom[element].tag.as_str()) && labelled_control(dom, x) == Some(element) {
            return true;
        }
        e = dom[x].parent;
    }
    false
}

/// The control a `<label>` labels: the element its `for` names, or else its first labelable descendant.
pub fn labelled_control(dom: &Dom, label: ElementId) -> Option<ElementId> {
    if let Some(id) = dom[label].attr("for") {
        let mut top = label;
        while let Some(p) = dom[top].parent {
            top = p;
        }
        let named = dom.find_by_id(top, id)?;
        return (LABELABLE.contains(&dom[named].tag.as_str()) && !is_hidden_input(dom, named)).then_some(named);
    }
    dom.descendants_and_self(label)
        .into_iter()
        .skip(1)
        .find(|&e| LABELABLE.contains(&dom[e].tag.as_str()) && !is_hidden_input(dom, e))
}

fn is_hidden_input(dom: &Dom, e: ElementId) -> bool {
    dom[e].tag == "input" && dom[e].attr("type").is_some_and(|t| eq_ci(t.trim(), "hidden"))
}

/// Whether an element is the outermost of an editable part of the page (`contenteditable`).
pub(crate) fn editing_host(dom: &Dom, element: ElementId) -> bool {
    let said = |e: ElementId| dom[e].attr("contenteditable").map(|v| ["", "true", "plaintext-only"].iter().any(|on| eq_ci(v, on)));
    said(element) == Some(true) && std::iter::successors(dom[element].parent, |&e| dom[e].parent).find_map(said) != Some(true)
}

/// An element that takes text: a text field, a text area, an editable element.
fn takes_text(dom: &Dom, element: ElementId) -> bool {
    let e = &dom[element];
    e.tag == "textarea"
        || e.tag == "input"
            && matches!(
                e.attr("type").unwrap_or("").trim().lower_invariant().as_str(),
                "" | "text" | "password" | "email" | "search" | "url" | "tel" | "number" | "date" | "time"
                    | "datetime-local" | "month" | "week"
            )
        || e.attr("contenteditable").is_some_and(|v| !eq_ci(v.trim(), "false"))
}

fn match_pseudo(dom: &Dom, pseudo: &PseudoClass, element: ElementId, unknown: &mut Option<String>) -> Match {
    let name = pseudo.name.as_str();
    match pseudo.known {
        Known::State => return match_state(dom, name, element),
        Known::AtRest => return Match::No,
        Known::Not => {
            return match match_list_steps(dom, pseudo.selectors.as_ref().unwrap(), element, unknown) {
                Match::Yes => Match::No,
                Match::No => Match::Yes,
                Match::Unknown => Match::Unknown,
            };
        }
        Known::Any => return match_list_steps(dom, pseudo.selectors.as_ref().unwrap(), element, unknown),
        Known::Root => {
            let scope = if name == "scope" { SCOPE.with(Cell::get) } else { None };
            return of(scope.map_or_else(|| parent_element(dom, element).is_none(), |root| root == element));
        }
        Known::Other => {}
    }
    let e = &dom[element];
    let control = || FORM_CONTROLS.contains(&e.tag.as_str());
    let tag = e.tag.as_str();
    // Its place among its siblings (`place`, its parent's children listed once a pass): alone without a parent.
    macro_rules! placed {
        () => {
            match place(dom, element, unknown) {
                Some(p) => p.unwrap_or(Place { index: 0, before: 0, elements: 1, before_of_type: 0, of_type: 1 }),
                None => return Match::Unknown,
            }
        };
    }
    match name {
        "part" => of(e.has_attr("part")),
        "empty" => match_empty(dom, element, unknown),
        "first-child" => of(placed!().before == 0),
        "last-child" => {
            let p = placed!();
            of(p.before + 1 == p.elements)
        }
        "only-child" => of(placed!().elements == 1),
        "first-of-type" => of(placed!().before_of_type == 0),
        "last-of-type" => {
            let p = placed!();
            of(p.before_of_type + 1 == p.of_type)
        }
        "only-of-type" => of(placed!().of_type == 1),
        "nth-child" | "nth-last-child" => {
            let after = name == "nth-last-child";
            let nth = pseudo.nth.unwrap_or_default();
            if let Some(list) = &pseudo.selectors {
                return match_nth_child_of(dom, list, nth, after, element, unknown);
            }
            let p = placed!();
            of(nth_matches(nth, if after { p.elements - p.before } else { p.before + 1 } as i32))
        }
        "nth-of-type" => of(nth_matches(pseudo.nth.unwrap_or_default(), placed!().before_of_type as i32 + 1)),
        "nth-last-of-type" => {
            let p = placed!();
            of(nth_matches(pseudo.nth.unwrap_or_default(), (p.of_type - p.before_of_type) as i32))
        }
        "has" => match_has(dom, pseudo.selectors.as_ref().unwrap(), &pseudo.argument, element, unknown),
        IN_NAMESPACE => of(namespace_of(dom, element) == pseudo.argument),
        HAS_ANCHOR_NAME => of(HAS_ANCHOR.with(|a| a.get()) == Some(element)),
        "link" | "any-link" | "-webkit-any-link" => of((tag == "a" || tag == "area") && e.has_attr("href")),
        "defined" => of(e.is_defined()),
        "checked" => of((tag == "input" && e.has_attr("checked")) || (tag == "option" && option_chosen(dom, element))),
        "popover-open" => of(e.popover_open && e.has_attr("popover")),
        "modal" => of(e.modal),
        "fullscreen" | "-webkit-full-screen" => of(e.fullscreen),
        "active-view-transition" => of(e.has_attr(VIEW_TRANSITION)),
        "active-view-transition-type" => of(e.attr(VIEW_TRANSITION).is_some_and(|types| {
            pseudo.argument.split(',').any(|asked| types.split_ascii_whitespace().any(|t| t == asked.trim()))
        })),
        "indeterminate" => of(match tag {
            "input" if e.indeterminate => eq_ci(e.attr("type").unwrap_or(""), "checkbox"),
            // (A radio button none of whose group is chosen.)
            "input" => input_kind(e) == "radio" && !e.has_attr("checked") && !radio_group(dom, element).any(|r| dom[r].has_attr("checked")),
            _ => tag == "progress" && !e.has_attr("value"),
        }),
        "default" => of(match tag {
            "option" => e.has_attr("selected"),
            "input" if matches!(input_kind(e).as_str(), "checkbox" | "radio") => e.has_attr("checked"),
            "input" | "button" => submits(e) && form_of(dom, element).is_some_and(|form| below(dom, form).find(|&d| submits(&dom[d])) == Some(element)),
            _ => false,
        }),
        "in-range" | "out-of-range" => of(tag == "input" && with_field(dom, element, |field| fields::refused(field) & fields::BARRED == 0 && fields::in_range(field) == Some(name == "in-range"))),
        "required" | "optional" => {
            let accepts = matches!(tag, "select" | "textarea") || tag == "input" &&
                !matches!(input_kind(e).as_str(), "hidden" | "button" | "image" | "reset" | "submit" | "range" | "color");
            of(accepts && e.has_attr("required") == (name == "required"))
        }
        "placeholder-shown" => of(e.has_attr("placeholder") && match tag {
            "textarea" => empty_field(dom, element),
            "input" => matches!(input_kind(e).as_str(), "text" | "search" | "tel" | "url" | "email" | "password" | "number")
                && empty_field(dom, element),
            _ => false,
        }),
        // (A form, or a fieldset, is what every control of it is.)
        "valid" | "invalid" if matches!(tag, "form" | "fieldset") => {
            let any = below(dom, element).any(|d| matches!(dom[d].tag.as_str(), "input" | "textarea" | "select" | "button") && field_refused(dom, d) == Some(true));
            of(any == (name == "invalid"))
        }
        "valid" | "invalid" if matches!(tag, "input" | "textarea" | "select" | "button") => {
            of(field_refused(dom, element) == Some(name == "invalid"))
        }
        "disabled" => of(control() && disabled(dom, element)),
        "enabled" => of(control() && !disabled(dom, element)),
        "read-write" => of(read_write(dom, element)),
        "read-only" => of(!read_write(dom, element)),
        "open" => of((tag == "details" || tag == "dialog") && e.has_attr("open") || e.picker.is_some()),
        "closed" => of((tag == "details" || tag == "dialog") && !e.has_attr("open") || tag == "select" && e.picker.is_none()),
        "lang" => of(language(dom, element).is_some_and(|language| {
            let range = pseudo.argument.trim();
            eq_ci(language, range) || starts_with_ci(language, &format!("{range}-"))
        })),
        "dir" => of(direction(dom, element) == pseudo.argument.trim()),
        _ => {
            // Keep unsupported form states unknown on controls.
            if control() {
                if unknown.is_none() {
                    *unknown = Some(format!(":{name}"));
                }
                return Match::Unknown;
            }
            Match::No
        }
    }
}

/// A pseudo-class of the pointer or the focus: unknown while any state is on, as at rest otherwise.
fn match_state(dom: &Dom, name: &str, element: ElementId) -> Match {
    let s = state();
    if s.any_state {
        return Match::Unknown;
    }
    of(match name {
        "hover" => in_chain(dom, element, s.hovered),
        "active" => in_chain(dom, element, s.active),
        "focus" => s.focused == Some(element),
        "focus-visible" => s.focused == Some(element) && (s.focus_visible || takes_text(dom, element)),
        _ => s.focused.is_some_and(|f| within(dom, element, f)),
    })
}

/// :empty, each child looked at a step.
fn match_empty(dom: &Dom, element: ElementId, unknown: &mut Option<String>) -> Match {
    for &c in &dom[element].children {
        if !spend(1, unknown) {
            return Match::Unknown;
        }
        if !empty_child(dom, c) {
            return Match::No;
        }
    }
    Match::Yes
}

/// :nth-child(An+B of S) (`after`, :nth-last-child): the element must match S, and only siblings matching S count (each
/// walked and matched in the budget).
fn match_nth_child_of(dom: &Dom, list: &SelectorList, nth: (i32, i32), after: bool, element: ElementId, unknown: &mut Option<String>) -> Match {
    let own = match_list_steps(dom, list, element, unknown);
    if own != Match::Yes {
        return own;
    }
    let (mut n, mut unsure) = (0, false);
    // (The siblings matched against S are not the rule's subject: a :has() in S asked of them is wide.)
    let was_subject = IN_SUBJECT.with(|s| s.replace(false));
    let walked = walk_siblings(dom, element, after, unknown, |s, why| match match_list_steps(dom, list, s, why) {
        Match::Unknown => {
            unsure = true;
            false
        }
        Match::Yes => {
            n += 1;
            true
        }
        Match::No => true,
    });
    IN_SUBJECT.with(|s| s.set(was_subject));
    if !walked || unsure {
        return Match::Unknown;
    }
    of(nth_matches(nth, n + 1))
}

/// Whether a child leaves its parent `:empty`: a text without characters (white space is not empty).
fn empty_child(dom: &Dom, child: ElementId) -> bool {
    dom[child].is_text() && dom[child].text.as_deref().is_none_or(str::is_empty)
}

/// Whether `:empty` matches `element` (what `matches` says, outside any pass's budget).
pub fn is_empty(dom: &Dom, element: ElementId) -> bool {
    dom[element].children.iter().all(|&c| empty_child(dom, c))
}

/// Mirror the bridge's :disabled match for the rendered state and keyboard navigation.
pub(crate) fn disabled(dom: &Dom, element: ElementId) -> bool {
    let e = &dom[element];
    if e.has_attr("disabled") {
        return true;
    }
    if e.tag == "option" {
        return parent_element(dom, element).is_some_and(|p| dom[p].tag == "optgroup" && dom[p].has_attr("disabled"));
    }
    if !FORM_CONTROLS.contains(&e.tag.as_str()) {
        return false;
    }
    let mut child = element;
    while let Some(parent) = parent_element(dom, child) {
        if dom[parent].tag == "fieldset" && dom[parent].has_attr("disabled")
            && dom.elements(parent).find(|&n| dom[n].tag == "legend") != Some(child)
        {
            return true;
        }
        child = parent;
    }
    false
}

pub(crate) fn input_kind(e: &crate::html::Element) -> String {
    e.attr("type").unwrap_or("text").trim().to_ascii_lowercase()
}

fn empty_field(dom: &Dom, element: ElementId) -> bool {
    let e = &dom[element];
    if e.tag == "textarea" {
        e.children.iter().all(|&child| dom[child].text.as_deref().unwrap_or("").is_empty())
    } else {
        e.attr("value").unwrap_or("").is_empty()
    }
}

/// Whether a control submits its form.
fn submits(e: &crate::html::Element) -> bool {
    match e.tag.as_str() {
        "input" => matches!(input_kind(e).as_str(), "submit" | "image"),
        "button" => !e.attr("type").is_some_and(|t| eq_ci(t, "button") || eq_ci(t, "reset")),
        _ => false,
    }
}

/// Whether an option is chosen: it says so, and is the last to in a list of one choice (HTML §4.10.7).
pub(crate) fn option_chosen(dom: &Dom, option: ElementId) -> bool {
    let said = dom[option].has_attr("selected");
    let Some(select) = std::iter::successors(dom[option].parent, |&p| dom[p].parent).take(4).find(|&p| dom[p].tag == "select") else { return said };
    if !said {
        // (The first that can be, of a drop-down list that says none.)
        let before = |e: ElementId| dom.elements(dom[e].parent.expect("in a list")).take_while(|&o| o != e).any(|o| dom[o].tag != "option" || !disabled(dom, o));
        let list = dom[select].has_attr("multiple") || crate::compiler::is_list_box(dom, select);
        return !list && !disabled(dom, option) && !before(option) && {
            let at = crate::compiler::selected_option(dom, select);
            below(dom, select).filter(|&o| dom[o].tag == "option").nth(at.max(0) as usize) == Some(option)
        };
    }
    dom[select].has_attr("multiple") || below(dom, select).filter(|&o| dom[o].tag == "option" && dom[o].has_attr("selected")).last() == Some(option)
}

/// What is in an element, in order.
fn below(dom: &Dom, element: ElementId) -> impl Iterator<Item = ElementId> {
    dom.descendants_and_self(element).into_iter().skip(1)
}

fn form_of(dom: &Dom, element: ElementId) -> Option<ElementId> {
    std::iter::successors(dom[element].parent, |&p| dom[p].parent).find(|&p| dom[p].tag == "form")
}

/// The other radio buttons of one's group: those of its name in its form, or out of any.
pub(crate) fn radio_group(dom: &Dom, element: ElementId) -> impl Iterator<Item = ElementId> + '_ {
    let name = dom[element].attr("name").filter(|n| !n.is_empty());
    let form = form_of(dom, element);
    let top = form.or_else(|| std::iter::successors(Some(element), |&e| dom[e].parent).last()).filter(|_| name.is_some());
    top.into_iter().flat_map(|top| below(dom, top)).filter(move |&other| {
        let e = &dom[other];
        other != element && e.tag == "input" && e.attr("name") == name && input_kind(e) == "radio" && form_of(dom, other) == form
    })
}

/// The types of an input that has none of them are a `text`'s.
const INPUT_TYPES: &[&str] = &[
    "hidden", "text", "search", "tel", "url", "email", "password", "date", "month", "week", "time", "datetime-local", "number", "range", "color", "checkbox",
    "radio", "file", "submit", "image", "reset", "button",
];

/// A field as its page has it now, for `lilyframe_html::fields` to judge, as scripts have it judged (`validityOf` in the bridge).
fn with_field<T>(dom: &Dom, element: ElementId, read: impl FnOnce(&fields::Field) -> T) -> T {
    let e = &dom[element];
    let states = e.attr(STATES).unwrap_or("");
    let is = |word: &str| states.split(' ').any(|state| state == word);
    let kind = match e.tag.as_str() {
        "input" => Some(input_kind(e)).filter(|kind| INPUT_TYPES.contains(&kind.as_str())).unwrap_or_else(|| "text".to_string()),
        "button" if submits(e) => "submit".to_string(),
        "button" => "button".to_string(),
        _ => String::new(),
    };
    let text: String = if e.tag == "textarea" { e.children.iter().filter_map(|&child| dom[child].text.as_deref()).collect() } else { String::new() };
    let (required, multiple) = (e.has_attr("required"), e.has_attr("multiple"));
    let chosen = match (e.tag.as_str(), kind.as_str()) {
        ("select", _) => !required || {
            let options: Vec<ElementId> = below(dom, element).filter(|&o| dom[o].tag == "option").collect();
            let size = e.attr("size").and_then(|size| size.trim().parse().ok()).unwrap_or(0);
            options.iter().enumerate().any(|(at, &o)| {
                let text = || dom[o].children.iter().filter_map(|&child| dom[child].text.as_deref()).collect::<String>();
                let value = dom[o].attr("value").map_or_else(|| text().trim().to_string(), str::to_string);
                option_chosen(dom, o) && !fields::placeholder(at == 0, dom[o].parent == Some(element), &value, multiple, size)
            })
        },
        (_, "file") => is("chosen"),
        _ => e.has_attr("checked"),
    };
    let named = e.attr("name").is_some_and(|name| !name.is_empty());
    let group = if kind == "radio" && named {
        [true, radio_group(dom, element).any(|r| dom[r].has_attr("required")), radio_group(dom, element).any(|r| dom[r].has_attr("checked"))]
    } else {
        [false; 3]
    };
    let length = |name: &str| e.attr(name).and_then(|length| length.trim().parse().ok());
    read(&fields::Field {
        tag: &e.tag,
        kind: &kind,
        // (A number half written, which its field shows, is no value.)
        value: if e.tag == "textarea" { &text } else { e.attr("value").filter(|_| !is("bad")).unwrap_or("") },
        first: e.attr("value"),
        min: e.attr("min"),
        max: e.attr("max"),
        step: e.attr("step"),
        pattern: e.attr("pattern"),
        min_length: length("minlength"),
        max_length: length("maxlength"),
        required,
        multiple,
        chosen,
        group,
        disabled: disabled(dom, element),
        read_only: e.has_attr("readonly"),
        listed: std::iter::successors(e.parent, |&p| dom[p].parent).any(|p| dom[p].tag == "datalist"),
        typed: is("typed"),
        bad: is("bad"),
        custom: is("custom"),
    })
}

/// Whether something is wrong with a field; None for one that is not judged.
fn field_refused(dom: &Dom, element: ElementId) -> Option<bool> {
    let flags = with_field(dom, element, fields::refused);
    (flags & fields::BARRED == 0).then_some(flags != 0)
}

fn read_write(dom: &Dom, element: ElementId) -> bool {
    let e = &dom[element];
    ((e.tag == "input" || e.tag == "textarea") && !e.has_attr("readonly"))
        || e.attr("contenteditable").is_some_and(|v| v.is_empty() || v == "true")
}

fn nth_matches(nth: (i32, i32), index: i32) -> bool {
    let (a, b) = nth;
    if a == 0 {
        return index == b;
    }
    // Both the parsed and the stored An+B coefficients cover all of i32.
    let offset = i64::from(index) - i64::from(b);
    let a = i64::from(a);
    offset % a == 0 && offset / a >= 0
}

fn language(dom: &Dom, element: ElementId) -> Option<&str> {
    let mut e = Some(element);
    while let Some(x) = e {
        if let Some(lang) = dom[x].attr("lang") {
            return Some(lang);
        }
        e = dom[x].parent;
    }
    None
}

fn direction(dom: &Dom, element: ElementId) -> String {
    let mut e = Some(element);
    while let Some(x) = e {
        let written = dom[x].attr("dir").map(str::lower_invariant);
        match written.as_deref() {
            Some(d @ ("ltr" | "rtl")) => return d.into(),
            // (Of what it says; a `<bdi>` without one too.)
            Some("auto") => return of_text(dom, x),
            None if dom[x].tag == "bdi" => return of_text(dom, x),
            _ => {}
        }
        e = dom[x].parent;
    }
    "ltr".into()
}

/// The direction of the first letter in an element that has one (HTML §3.2.6.4).
fn of_text(dom: &Dom, element: ElementId) -> String {
    let first = |text: &str| {
        text.chars().find_map(|c| match c as u32 {
            0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF => (!c.is_numeric()).then_some("rtl"),
            _ => c.is_alphabetic().then_some("ltr"),
        })
    };
    if dom[element].tag == "input" {
        return first(dom[element].attr("value").unwrap_or("")).unwrap_or("ltr").into();
    }
    let mut stack: Vec<ElementId> = dom[element].children.iter().rev().copied().collect();
    while let Some(x) = stack.pop() {
        let e = &dom[x];
        if let Some(d) = e.text.as_deref().and_then(first) {
            return d.into();
        }
        if !matches!(e.tag.as_str(), "bdi" | "script" | "style" | "textarea" | "input") && !e.has_attr("dir") {
            stack.extend(e.children.iter().rev());
        }
    }
    "ltr".into()
}

// Parsing.

fn invalid<T>(s: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError::Invalid(s.into()))
}

fn unsupported<T>(s: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError::Unsupported(s.into()))
}

fn char_at(s: &str, i: usize) -> Option<char> {
    s.get(i..).and_then(|r| r.chars().next())
}

fn parse_complex(s: &str) -> Result<Complex, ParseError> {
    let b = s.as_bytes();
    let mut compounds = Vec::new();
    let mut combinators = Vec::new();
    let mut i = 0;
    skip_whitespace(s, &mut i);
    if i < b.len() && matches!(b[i], b'>' | b'+' | b'~') {
        return invalid("a selector starting with a combinator");
    }
    loop {
        let compound = parse_compound(s, &mut i)?;
        compounds.push(compound);
        if let Some((combinator, inner)) = parse_through_shadow(s, &mut i)? {
            combinators.push(combinator);
            compounds.push(inner);
            skip_whitespace(s, &mut i);
            if i < b.len() {
                return invalid("a selector going on after ::slotted() or ::part()");
            }
        }
        let space = skip_whitespace(s, &mut i);
        if i >= b.len() {
            break;
        }
        let c = b[i];
        if c == b'|' && i + 1 < b.len() && b[i + 1] == b'|' {
            return unsupported("the column combinator ||");
        }
        if matches!(c, b'>' | b'+' | b'~') {
            i += 1;
            skip_whitespace(s, &mut i);
            combinators.push(c);
        } else if space {
            combinators.push(b' ');
        } else {
            return invalid(format!("unexpected '{}' in a selector", char_at(s, i).unwrap_or('?')));
        }
        if i >= b.len() {
            return invalid("a selector ending with a combinator");
        }
    }
    if NAMESPACED.get()
        && let Some(space) = declared("")
    {
        in_default_namespace(&mut compounds, &combinators, &space);
    }
    let mut specificity = joined_specificity(&combinators);
    for compound in &compounds {
        specificity = specificity + compound_specificity(compound);
    }
    Ok(Complex { compounds: compounds.into_boxed_slice(), combinators: combinators.into_boxed_slice(), specificity })
}

/// A compound with no type selector is in the default namespace too, but the last one of a selector in `:is()`, `:not()` and
/// their like (Selectors 4 §4.2; Chromium 152, probed: with SVG's the default one, `*|p:is(.b)` is an HTML `<p class=b>`,
/// `*|p:is(.a .b)` none in an HTML `.a`), a host, a slotted element and a part.
fn in_default_namespace(compounds: &mut [Compound], combinators: &[u8], space: &str) {
    let count = compounds.len() - usize::from(NESTING.with(Cell::get) > 1);
    for (index, compound) in compounds[..count].iter_mut().enumerate() {
        let named = |part: &Simple| match part {
            Simple::Type(_) => true,
            Simple::Pseudo(p) => matches!(p.name.as_str(), "host" | "host-context"),
            _ => false,
        };
        if !compound.parts.iter().any(named) && (index == 0 || !matches!(combinators[index - 1], SLOTTED | PART)) {
            let mut parts = std::mem::take(&mut compound.parts).into_vec();
            parts.push(in_namespace(space.to_string()));
            compound.parts = parts.into_boxed_slice();
        }
    }
}

/// `::slotted(…)` or `::part(…)` at `i`, after the compound of the slot or the host: how it is joined to that one, and
/// the compound of the element it stands for, what follows it (a state, a pseudo-element of its own) taken in.
fn parse_through_shadow(s: &str, i: &mut usize) -> Result<Option<(u8, Compound)>, ParseError> {
    if !through_shadow(s, *i) {
        return Ok(None);
    }
    let (_, name, argument) = read_pseudo(s, i)?;
    if name.starts_with("view-transition") {
        return view_transition_part(&name, argument.as_deref(), s, i).map(Some);
    }
    let Some(argument) = argument else { return invalid(format!("::{name} without its argument")) };
    let argument = argument.trim();
    let (combinator, mut parts) = if name == "slotted" {
        let mut end = 0;
        let compound = parse_compound(argument, &mut end)?;
        if end < argument.len() || compound.pseudo_element.is_some() || through_shadow(argument, end) {
            return invalid(format!("::slotted({argument})"));
        }
        (SLOTTED, compound.parts.into_vec())
    } else {
        if argument.is_empty() || !argument.split_ascii_whitespace().all(|n| n.chars().all(is_name_char)) {
            return invalid(format!("::part({argument})"));
        }
        let part = PseudoClass::new(name, None, None, argument.to_string());
        (PART, vec![Simple::Pseudo(Arc::new(part))])
    };
    let mut pseudo_element = None;
    if s.as_bytes().get(*i) == Some(&b':') && !through_shadow(s, *i) {
        let rest = parse_compound(s, i)?;
        let element = rest.pseudo_element.as_deref();
        let read = if combinator == SLOTTED {
            rest.parts.is_empty() && element.is_some_and(|name| AFTER_SLOTTED.contains(&name))
        } else {
            element != Some("first-line") && rest.parts.iter().all(after_part)
        };
        if !read {
            return invalid("what may not follow ::slotted() or ::part()");
        }
        parts.extend(rest.parts);
        pseudo_element = rest.pseudo_element;
    }
    Ok(Some((combinator, Compound { parts: parts.into_boxed_slice(), pseudo_element })))
}

/// An identifier alone, its escapes read; None for anything else.
fn whole_name(s: &str) -> Option<String> {
    let mut end = 0;
    let read = is_ident_start(s, 0).then(|| name(s, &mut end))?;
    (end == s.len()).then_some(read)
}

/// A view transition's boxes (`::view-transition-old(hero)`, CSS View Transitions 1 §4), which the host puts beside the
/// page's elements in a tree of the root element's own (`LiveSite::show_view_transition`): a part of it, by the name of the
/// pseudo-element, that of what it shows (`=hero`, `*` any) and its classes (`.card`). `:only-child` may follow.
fn view_transition_part(name: &str, argument: Option<&str>, s: &str, i: &mut usize) -> Result<(u8, Compound), ParseError> {
    let wrong = || ParseError::Invalid(format!("::{name}({})", argument.unwrap_or("")));
    let mut named = format!("::{name}");
    match (name, argument.map(str::trim)) {
        ("view-transition", None) => {}
        ("view-transition-group" | "view-transition-group-children" | "view-transition-image-pair" | "view-transition-old" | "view-transition-new", Some(of)) => {
            let mut pieces = split_top_level(of, b'.').into_iter();
            match pieces.next().unwrap_or("") {
                "*" => named.push_str(" *"),
                "" if of.starts_with('.') => {}
                one => named = format!("{named} ={}", whole_name(one).ok_or_else(wrong)?),
            }
            for class in pieces {
                named = format!("{named} .{}", whole_name(class).ok_or_else(wrong)?);
            }
        }
        _ => return Err(wrong()),
    }
    let mut parts = vec![Simple::Pseudo(Arc::new(PseudoClass::new("part".to_string(), None, None, named)))];
    if s.as_bytes().get(*i) == Some(&b':') {
        let rest = parse_compound(s, i)?;
        if rest.pseudo_element.is_some() || !rest.parts.iter().all(|p| matches!(p, Simple::Pseudo(p) if p.name == "only-child")) {
            return Err(wrong());
        }
        parts.extend(rest.parts);
    }
    Ok((PART, Compound { parts: parts.into_boxed_slice(), pseudo_element: None }))
}

/// The pseudo-elements of a slotted element a shadow tree may style: those that are boxes of the tree (CSS Pseudo 4,
/// "tree-abiding"), in no state of the element or of theirs (Chromium 152, probed).
const AFTER_SLOTTED: &[&str] = &[
    "before", "after", "marker", "before::marker", "after::marker", "placeholder", "-webkit-input-placeholder", "backdrop", "details-content",
    "file-selector-button", "-webkit-file-upload-button",
];

/// Whether a simple selector may follow `::part()`: a state of the part's, not its place among others, which its tree
/// keeps to itself (CSS Shadow Parts §3; Chromium 152, probed).
fn after_part(simple: &Simple) -> bool {
    let Simple::Pseudo(pseudo) = simple else { return false };
    let name = pseudo.name.as_str();
    if name == "not" {
        return pseudo.selectors.iter().flat_map(|list| &list.selectors).flat_map(|complex| &complex.compounds).flat_map(|compound| &compound.parts).all(after_part);
    }
    !(name.ends_with("-child") || name.ends_with("-of-type") || matches!(name, "empty" | "has" | "root" | "scope" | "host" | "host-context"))
}

/// Whether `::slotted(` or `::part(` is at `i`, or a view transition's box.
fn through_shadow(s: &str, i: usize) -> bool {
    let at = |name: &str| s.as_bytes().get(i..i + name.len()).is_some_and(|b| b.eq_ignore_ascii_case(name.as_bytes()));
    at("::slotted(") || at("::part(") || at("::view-transition")
}

/// What `::slotted()` weighs besides its argument: a pseudo-element's. (`::part()`'s compound has its own.)
fn joined_specificity(combinators: &[u8]) -> Specificity {
    Specificity::new(0, 0, combinators.iter().filter(|&&c| c == SLOTTED).count() as i32)
}

fn compound_specificity(compound: &Compound) -> Specificity {
    let mut total = if compound.pseudo_element.is_none() { Specificity::default() } else { Specificity::new(0, 0, 1) };
    for part in &compound.parts {
        total = total
            + match part {
                Simple::Type(n) if &**n == "*" => Specificity::default(),
                Simple::Type(_) => Specificity::new(0, 0, 1),
                Simple::Id(_) => Specificity::new(1, 0, 0),
                Simple::Pseudo(p) if p.name == "where" || p.name == HAS_ANCHOR_NAME || p.name == IN_NAMESPACE => Specificity::default(),
                Simple::Pseudo(p) if matches!(p.name.as_str(), "not" | "is" | "matches" | "has") => {
                    max_of(p.selectors.as_ref().unwrap())
                }
                // (`::view-transition-old(*)`: any, which weighs nothing.)
                Simple::Pseudo(p) if p.name == "part" => Specificity::new(0, 0, i32::from(!p.argument.ends_with(" *"))),
                Simple::Pseudo(p) if p.selectors.is_some() && matches!(p.name.as_str(), "nth-child" | "nth-last-child" | "host" | "host-context") => {
                    Specificity::new(0, 1, 0) + max_of(p.selectors.as_ref().unwrap())
                }
                _ => Specificity::new(0, 1, 0),
            };
    }
    total
}

fn max_of(list: &SelectorList) -> Specificity {
    list.selectors.iter().fold(Specificity::default(), |max, s| Specificity::max(max, s.specificity))
}

fn parse_compound(s: &str, i: &mut usize) -> Result<Compound, ParseError> {
    thread_local! {
        // The room a compound's parts are gathered in, each compound's then of its exact size.
        static ROOM: std::cell::Cell<Vec<Simple>> = const { std::cell::Cell::new(Vec::new()) };
    }
    let mut parts = ROOM.take();
    let read = parse_compound_in(s, i, &mut parts);
    parts.clear();
    ROOM.set(parts);
    read
}

fn parse_compound_in(s: &str, i: &mut usize, parts: &mut Vec<Simple>) -> Result<Compound, ParseError> {
    let b = s.as_bytes();
    let mut pseudo_element: Option<String> = None;
    while *i < b.len() {
        let c = b[*i];
        if pseudo_element.is_some() && c != b':' {
            break;
        }
        if c == b'*' || c == b'|' || is_ident_start(s, *i) {
            type_selector(s, i, parts)?;
        } else if c == b'#' {
            parts.push(parse_id(s, i)?);
        } else if c == b'.' {
            *i += 1;
            if !is_ident_start(s, *i) {
                return invalid("an empty class selector");
            }
            parts.push(Simple::Class(intern(&name(s, i))));
        } else if c == b'[' {
            parts.push(parse_attribute(s, i)?);
        } else if c == b':' {
            if through_shadow(s, *i) {
                if pseudo_element.is_some() {
                    return invalid("two pseudo-elements in one compound");
                }
                // (Alone: any slot, any host.)
                return Ok(Compound { parts: parts.drain(..).collect(), pseudo_element: None });
            }
            let (element, pname, argument) = read_pseudo(s, i)?;
            if element || matches!(pname.as_str(), "before" | "after" | "first-line" | "first-letter") {
                pseudo_element = Some(checked_pseudo_element(pname, argument.as_deref(), pseudo_element.as_deref())?);
                continue;
            }
            if let Some(pe) = pseudo_element.as_mut() {
                // A state of the pseudo-element stays in its name, read only by what asks for that state.
                if pseudo_element_state(&pname) || pe.starts_with("scroll-") && scroll_part_state(&pname) || pe == "picker" && pname == "popover-open" {
                    pe.push(':');
                    pe.push_str(&pname);
                }
                continue;
            }
            match of_scripts(&pname, argument.as_deref())? {
                Some(of_it) => parts.extend(of_it),
                None => parts.push(Simple::Pseudo(Arc::new(parse_pseudo_class(&pname, argument)?))),
            }
        } else if c == b'&' {
            return unsupported("a nesting selector &");
        } else {
            break;
        }
    }
    if parts.is_empty() && pseudo_element.is_none() {
        return if *i < b.len() {
            invalid(format!("unexpected '{}' in a selector", char_at(s, *i).unwrap_or('?')))
        } else {
            invalid("an empty selector")
        };
    }
    Ok(Compound { parts: parts.drain(..).collect(), pseudo_element: pseudo_element.map(|p| intern(&p)) })
}

/// A universal (`*`) or type selector at `i`, first in its compound or invalid; with the namespace its prefix names (`svg|a`,
/// `|a` in none, `*|a` in any), else the default one if the style sheet declares it.
fn type_selector(s: &str, i: &mut usize, parts: &mut Vec<Simple>) -> Result<(), ParseError> {
    let b = s.as_bytes();
    let any_or_name = |i: &mut usize| {
        if b[*i] == b'*' {
            *i += 1;
            return None;
        }
        Some(name(s, i))
    };
    let mut named = if b[*i] == b'|' { Some(String::new()) } else { any_or_name(i) };
    let mut space = None;
    if b.get(*i) == Some(&b'|') && b.get(*i + 1) != Some(&b'|') {
        *i += 1;
        if *i >= b.len() || b[*i] != b'*' && !is_ident_start(s, *i) {
            return invalid("a namespace with no type after it");
        }
        space = match named {
            None => None,
            Some(prefix) if prefix.is_empty() => Some(prefix),
            Some(prefix) => match declared(&prefix) {
                None => return invalid(format!("an undeclared namespace {prefix}|")),
                space => space,
            },
        };
        named = any_or_name(i);
    } else if NAMESPACED.get() {
        space = declared("");
    }
    if !parts.is_empty() {
        return invalid(if named.is_none() { "a universal selector after another selector" } else { "a type selector after another selector" });
    }
    parts.push(Simple::Type(match named {
        None => intern("*"),
        Some(name) => intern(&name.lower_invariant()),
    }));
    parts.extend(space.map(in_namespace));
    Ok(())
}

/// An id selector from its `#` at `i`.
fn parse_id(s: &str, i: &mut usize) -> Result<Simple, ParseError> {
    let b = s.as_bytes();
    *i += 1;
    if *i >= b.len() || !is_name_char(char_at(s, *i).unwrap()) && b[*i] != b'\\' {
        return invalid("an empty id selector");
    }
    // (As it is written: `#\31 x` is the id `1x`.)
    if b[*i].is_ascii_digit() {
        return invalid("an id selector starting with a digit");
    }
    Ok(Simple::Id(intern(&name(s, i))))
}

/// A pseudo-class or pseudo-element from its `:` at `i`: whether it was written with `::`, its name in lower case, its
/// argument in parentheses.
fn read_pseudo(s: &str, i: &mut usize) -> Result<(bool, String, Option<String>), ParseError> {
    let b = s.as_bytes();
    let element = *i + 1 < b.len() && b[*i + 1] == b':';
    *i += if element { 2 } else { 1 };
    if !is_ident_start(s, *i) {
        return invalid("an empty pseudo-class");
    }
    let pname = name(s, i).lower_invariant();
    let mut argument = None;
    if *i < b.len() && b[*i] == b'(' {
        let Some(close) = close(s, *i) else { return invalid("an unclosed parenthesis in a selector") };
        argument = Some(s[*i + 1..close].to_string());
        *i = close + 1;
    }
    Ok((element, pname, argument))
}

fn pseudo_element_state(name: &str) -> bool {
    is_state(name) || matches!(name, "window-inactive" | "disabled")
}

/// What `::scroll-button()` and `::scroll-marker` match by besides (CSS Overflow 5 §2.1.2 and §3.3).
fn scroll_part_state(name: &str) -> bool {
    matches!(name, "enabled" | "target-current" | "target-before" | "target-after")
}

fn pseudo_element_name(name: &str) -> bool {
    PSEUDO_ELEMENTS.contains(&name) || name.starts_with("-webkit-") || name.starts_with("-internal-")
}

/// A compound's pseudo-element: one at most, a known one or a vendor's; or the marker of the box `::before` or `::after`
/// makes (CSS Pseudo-Elements 4 §4.1). `::scroll-button()` keeps the way it scrolls in its name.
fn checked_pseudo_element(pname: String, argument: Option<&str>, already: Option<&str>) -> Result<String, ParseError> {
    if let Some(of) = already {
        return if pname == "marker" && matches!(of, "before" | "after") { Ok(format!("{of}::marker")) } else { invalid("two pseudo-elements in one compound") };
    }
    if !pseudo_element_name(&pname) {
        return invalid(format!("unknown pseudo-element ::{pname}"));
    }
    if pname == "scroll-button" {
        const WAYS: [&str; 9] = ["*", "up", "down", "left", "right", "block-start", "block-end", "inline-start", "inline-end"];
        let way = argument.map(|a| a.trim().lower_invariant()).unwrap_or_default();
        return if WAYS.contains(&way.as_str()) { Ok(format!("{pname}({way})")) } else { invalid(format!("::{pname}({way})")) };
    }
    Ok(pname)
}

fn parse_pseudo_class(name: &str, argument: Option<String>) -> Result<PseudoClass, ParseError> {
    let pc = |selectors, nth, argument: String| PseudoClass::new(name.to_string(), selectors, nth, argument);
    let Some(argument) = argument else {
        if STRUCTURAL.contains(&name) || AT_REST.contains(&name) {
            return Ok(pc(None, None, String::new()));
        }
        return invalid(if WITH_ARGUMENTS.contains(&name) {
            format!(":{name} without its argument")
        } else {
            format!("unknown pseudo-class :{name}")
        });
    };
    if !WITH_ARGUMENTS.contains(&name) {
        // :host()'s and :host-context()'s one compound (CSS Scoping 1 §3.2.2).
        if name == "host" || name == "host-context" {
            let list = parse(&argument, false)?;
            if list.selectors.len() != 1 || list.selectors[0].compounds.len() != 1 || list.selectors[0].pseudo_element().is_some() {
                return invalid(format!(":{name}({argument})"));
            }
            return Ok(pc(Some(list), None, argument));
        }
        if AT_REST.contains(&name) {
            return Ok(pc(None, None, argument));
        }
        return invalid(format!("unknown pseudo-class :{name}()"));
    }
    match name {
        // Relative selectors (Selectors 4 §4.5), see `relative_selectors`.
        "has" => Ok(pc(Some(relative_selectors(&argument)?), None, argument)),
        "not" | "is" | "where" | "matches" => {
            let forgiving = name != "not";
            let list = match parse(&argument, forgiving) {
                Ok(list) => list,
                Err(ParseError::Invalid(inner)) => return invalid(format!(":{name}({argument}): {inner}")),
                Err(u) => return Err(u),
            };
            if list.selectors.iter().any(|s| s.subject_in() == SubjectIn::Slotted || s.subject_in() == SubjectIn::Part || s.compounds.iter().any(|c| c.pseudo_element.is_some())) {
                return invalid(format!("a pseudo-element inside :{name}()"));
            }
            Ok(pc(Some(list), None, argument))
        }
        "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
            let mut formula = argument.as_str();
            let mut list = None;
            if let Some((at, len)) = of_selector(&argument) {
                if name == "nth-child" || name == "nth-last-child" {
                    formula = &argument[..at];
                    list = Some(parse(&argument[at + len..], false)?);
                }
            }
            let Some(nth) = an_plus_b(formula) else {
                return invalid(format!("an invalid An+B in :{name}({argument})"));
            };
            Ok(pc(list, Some(nth), argument.clone()))
        }
        // (One name alone: Chromium takes no list, nor strings.)
        "lang" => {
            let mut end = 0;
            let range = argument.trim();
            if !is_ident_start(range, 0) || name_ends(range, &mut end) != range.len() {
                return invalid(format!(":lang({argument})"));
            }
            Ok(pc(None, None, range.to_string()))
        }
        "active-view-transition-type" => {
            if !split_top_level(&argument, b',').iter().all(|t| whole_name(t.trim()).is_some()) {
                return invalid(format!(":{name}({argument})"));
            }
            Ok(pc(None, None, argument))
        }
        "dir" => {
            let d = argument.trim().lower_invariant();
            if d != "ltr" && d != "rtl" {
                return invalid(format!(":dir({argument})"));
            }
            Ok(pc(None, None, d))
        }
        _ => Ok(pc(None, None, argument)),
    }
}

/// :has()'s argument (Selectors 4 §4.5): each relative selector its leading combinator (a descendant's when none) and
/// the rest, anchored to the element :has() is on (HAS_ANCHOR_NAME). Unforgiving; no :has() in another and no
/// pseudo-element in it (invalid in Blink). One naming a state of the pointer or the focus makes the list empty
/// (unknown), as all were: a state's restyle does not look above the element it changes.
fn relative_selectors(argument: &str) -> Result<SelectorList, ParseError> {
    let mut list = SelectorList::default();
    let mut states = false;
    for part in split_top_level(argument, b',') {
        let part = part.trim();
        let (lead, rest) = match part.as_bytes().first() {
            Some(&c @ (b'>' | b'+' | b'~')) => (c, part[1..].trim_start()),
            _ => (b' ', part),
        };
        let inner = match parse(rest, false) {
            Ok(inner) => inner,
            Err(ParseError::Invalid(why)) => return invalid(format!(":has({argument}): {why}")),
            Err(other) => return Err(other),
        };
        for complex in inner.selectors {
            if uses_has(&complex) || complex.pseudo_element().is_some() {
                return invalid(format!(":has({argument}): a :has() or a pseudo-element in it"));
            }
            states |= uses_state(&complex);
            list.selectors.push(anchored(lead, &complex));
        }
    }
    if list.selectors.is_empty() {
        return invalid(":has() without a selector");
    }
    Ok(if states { SelectorList::default() } else { list })
}

fn has_anchor() -> Compound {
    Compound {
        parts: vec![Simple::Pseudo(Arc::new(PseudoClass::new(HAS_ANCHOR_NAME.to_string(), None, None, String::new())))].into_boxed_slice(),
        pseudo_element: None,
    }
}

/// A relative selector of :has(): `complex` after `lead`, from the anchor (the element :has() is on).
fn anchored(lead: u8, complex: &Complex) -> Complex {
    Complex {
        compounds: std::iter::once(has_anchor()).chain(complex.compounds.iter().cloned()).collect(),
        combinators: std::iter::once(lead).chain(complex.combinators.iter().copied()).collect(),
        specificity: complex.specificity,
    }
}

/// The regex `\s+of\s+` (ignoring case): where the first match starts and how long it is.
fn of_selector(text: &str) -> Option<(usize, usize)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut k = 0;
    while k < chars.len() {
        if !chars[k].1.is_whitespace() {
            k += 1;
            continue;
        }
        let start = k;
        while k < chars.len() && chars[k].1.is_whitespace() {
            k += 1;
        }
        if k + 2 < chars.len()
            && chars[k].1.eq_ignore_ascii_case(&'o')
            && chars[k + 1].1.eq_ignore_ascii_case(&'f')
            && chars[k + 2].1.is_whitespace()
        {
            let mut e = k + 2;
            while e < chars.len() && chars[e].1.is_whitespace() {
                e += 1;
            }
            let end = if e < chars.len() { chars[e].0 } else { text.len() };
            return Some((chars[start].0, end - chars[start].0));
        }
    }
    None
}

fn parse_signed(s: &str) -> Option<i32> {
    s.parse::<i32>().ok()
}

/// CSS's An+B microsyntax: `odd`, `even`, `3`, `2n+1`, `-n+3`… (the C# regex
/// `^(?:(?<only>[+-]?\d+)|(?<a>[+-]?\d*)n(?:\s*(?<b>[+-]\s*\d+))?)$`).
fn an_plus_b(text: &str) -> Option<(i32, i32)> {
    let s = text.trim().lower_invariant();
    if s == "odd" {
        return Some((2, 1));
    }
    if s == "even" {
        return Some((2, 0));
    }
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let digits_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == b.len() {
        if i == digits_start {
            return None;
        }
        return Some((0, parse_signed(&s)?));
    }
    if b[i] != b'n' {
        return None;
    }
    let a = &s[..i];
    let a_value = match a {
        "" | "+" => 1,
        "-" => -1,
        _ => parse_signed(a)?,
    };
    i += 1;
    if i == b.len() {
        return Some((a_value, 0));
    }
    // \s*[+-]\s*\d+ to the end.
    let rest = &s[i..];
    let rest = rest.trim_start();
    let rb = rest.as_bytes();
    if rb.is_empty() || (rb[0] != b'+' && rb[0] != b'-') {
        return None;
    }
    let after_sign = rest[1..].trim_start();
    if after_sign.is_empty() || !after_sign.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let b_text = format!("{}{}", &rest[..1], after_sign);
    Some((a_value, parse_signed(&b_text)?))
}

/// The attributes of HTML whose values a selector matches in any case (HTML §4.16.2).
fn matches_in_any_case(attribute: &str) -> bool {
    matches!(
        attribute,
        "accept" | "accept-charset" | "align" | "alink" | "axis" | "bgcolor" | "charset" | "checked" | "clear" | "codetype" | "color" | "compact"
            | "declare" | "defer" | "dir" | "direction" | "disabled" | "enctype" | "face" | "frame" | "hreflang" | "http-equiv" | "lang" | "language"
            | "link" | "media" | "method" | "multiple" | "nohref" | "noresize" | "noshade" | "nowrap" | "readonly" | "rel" | "rev" | "rules" | "scope"
            | "scrolling" | "selected" | "shape" | "target" | "text" | "type" | "valign" | "valuetype" | "vlink"
    )
}

fn parse_attribute(s: &str, i: &mut usize) -> Result<Simple, ParseError> {
    let Some(close) = close(s, *i) else { return invalid("an unclosed attribute selector") };
    let inner = &s[*i + 1..close];
    *i = close + 1;
    let ib = inner.as_bytes();
    let mut j = 0;
    skip_whitespace(inner, &mut j);
    if ib[j..].starts_with(b"*|") {
        // In any namespace: those that attributes of a page have are XLink's and XML's, kept in their names.
        let rest = &inner[j + 2..];
        if !is_ident_start(rest, 0) {
            return invalid(format!("an invalid attribute selector [{inner}]"));
        }
        let list = parse_list(&format!("[{rest}],[xlink\\:{rest}],[xml\\:{rest}]"), false)?;
        return Ok(Simple::Pseudo(Arc::new(PseudoClass::new("is".to_string(), Some(list), None, String::new()))));
    }
    let in_none = ib[j..].starts_with(b"|");
    j += usize::from(in_none);
    if !is_ident_start(inner, j) {
        return invalid(format!("an invalid attribute selector [{inner}]"));
    }
    let written = name(inner, &mut j);
    let mut attr_name = written.lower_invariant();
    if j < ib.len() && ib[j] == b'|' && (j + 1 >= ib.len() || ib[j + 1] != b'=') {
        let Some(space) = declared(&written).filter(|_| !in_none) else { return invalid(format!("an undeclared namespace {written}|")) };
        j += 1;
        if !is_ident_start(inner, j) {
            return invalid(format!("an invalid attribute selector [{inner}]"));
        }
        let local = name(inner, &mut j).lower_invariant();
        attr_name = match space.as_str() {
            "" => local,
            "http://www.w3.org/1999/xlink" => format!("xlink:{local}"),
            "http://www.w3.org/XML/1998/namespace" => format!("xml:{local}"),
            _ => format!("{{{space}}}{local}"),
        };
    }
    skip_whitespace(inner, &mut j);
    if j >= ib.len() {
        return Ok(Simple::Attribute(Box::new(AttributeSelector { name: attr_name, op: None, value: String::new(), ignore_case: false })));
    }
    let op;
    if ib[j] == b'=' {
        op = "=".to_string();
        j += 1;
    } else if j + 1 < ib.len() && ib[j + 1] == b'=' && matches!(ib[j], b'~' | b'|' | b'^' | b'$' | b'*') {
        op = inner[j..j + 2].to_string();
        j += 2;
    } else {
        return invalid(format!("an invalid attribute selector [{inner}]"));
    }
    skip_whitespace(inner, &mut j);
    let value;
    if j < ib.len() && (ib[j] == b'"' || ib[j] == b'\'') {
        (value, j) = quoted_value(inner, j)?;
    } else if is_ident_start(inner, j) {
        value = name(inner, &mut j);
    } else {
        return invalid(format!("an invalid attribute value in [{inner}]"));
    }
    skip_whitespace(inner, &mut j);
    let mut ignore_case = matches_in_any_case(&attr_name);
    if j < ib.len() {
        let flag = inner[j..].trim().lower_invariant();
        if flag != "i" && flag != "s" {
            return invalid(format!("an invalid attribute selector [{inner}]"));
        }
        ignore_case = flag == "i";
    }
    Ok(Simple::Attribute(Box::new(AttributeSelector { name: attr_name, op: Some(op), value, ignore_case })))
}

/// An attribute selector's quoted value from its quote at `j` in `inner` (the text between the brackets), escapes
/// read: the value and the index past its closing quote.
fn quoted_value(inner: &str, j: usize) -> Result<(String, usize), ParseError> {
    let ib = inner.as_bytes();
    let quote = ib[j];
    let mut end = j + 1;
    let mut text: Vec<u8> = Vec::new();
    while end < ib.len() && ib[end] != quote {
        if ib[end] == b'\\' && end + 1 < ib.len() {
            end += 1;
        }
        // One whole character.
        let len = char_at(inner, end).map_or(1, char::len_utf8);
        text.extend_from_slice(&ib[end..end + len]);
        end += len;
    }
    if end >= ib.len() {
        return invalid(format!("an unclosed string in [{inner}]"));
    }
    Ok((String::from_utf8(text).unwrap_or_default(), end + 1))
}

/// An escape's character, `i` just past its backslash (CSS Syntax 3 §4.3.7): up to six hex digits and one white space
/// after them (the replacement character for 0, a surrogate or past Unicode), or the character itself.
fn escaped(s: &str, i: &mut usize) -> char {
    let b = s.as_bytes();
    let start = *i;
    while *i < b.len() && *i - start < 6 && b[*i].is_ascii_hexdigit() {
        *i += 1;
    }
    if *i == start {
        let n = char_at(s, *i).unwrap();
        *i += n.len_utf8();
        return n;
    }
    let code = u32::from_str_radix(&s[start..*i], 16).unwrap_or(0);
    let c = if code == 0 || code > 0x10FFFF || (0xD800..=0xDFFF).contains(&code) {
        '\u{FFFD}'
    } else {
        char::from_u32(code).unwrap_or('\u{FFFD}')
    };
    if let Some(w) = char_at(s, *i).filter(|w| w.is_whitespace()) {
        *i += w.len_utf8();
    }
    c
}

fn close(s: &str, open: usize) -> Option<usize> {
    let b = s.as_bytes();
    let opening = b[open];
    let closing = if opening == b'(' { b')' } else { b']' };
    let mut depth = 0;
    let mut i = open;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let end = b[i + 1..].iter().position(|&x| x == c)?;
            i = i + 1 + end;
        } else if c == b'\\' {
            i += 1;
        } else if c == opening {
            depth += 1;
        } else if c == closing {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn skip_whitespace(s: &str, i: &mut usize) -> bool {
    let start = *i;
    while let Some(c) = char_at(s, *i) {
        if !c.is_whitespace() {
            break;
        }
        *i += c.len_utf8();
    }
    *i > start
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_' || c as u32 > 0x7F
}

fn is_ident_start(s: &str, i: usize) -> bool {
    let Some(c) = char_at(s, i) else { return false };
    if c.is_ascii_alphabetic() || c == '_' || c == '\\' || c as u32 > 0x7F {
        return true;
    }
    if c == '-' {
        if let Some(n) = char_at(s, i + 1) {
            return n.is_ascii_alphabetic() || n == '-' || n == '_' || n == '\\' || n as u32 > 0x7F;
        }
    }
    false
}

/// Where a name ends.
fn name_ends(s: &str, i: &mut usize) -> usize {
    name(s, i);
    *i
}

/// A name with CSS escapes resolved (`\31 0` is "10", `\:` is ":").
pub fn name(s: &str, i: &mut usize) -> String {
    let b = s.as_bytes();
    let mut out = String::new();
    loop {
        // (Plain letters, nearly always the whole name, taken at once.)
        let plain = b[(*i).min(b.len())..].iter().take_while(|&&c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_').count();
        if plain > 0 {
            out.push_str(&s[*i..*i + plain]);
            *i += plain;
        }
        let Some(c) = char_at(s, *i) else { break };
        if c == '\\' && *i + 1 < b.len() {
            *i += 1;
            out.push(escaped(s, i));
        } else if is_name_char(c) {
            out.push(c);
            *i += c.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// The parts of `text` between top-level `separator`s.
pub fn split_top_level(text: &str, separator: u8) -> Vec<&str> {
    let b = text.as_bytes();
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            i = match b[i + 1..].iter().position(|&x| x == c) {
                Some(end) => i + 1 + end,
                None => b.len() - 1,
            };
        } else if c == b'\\' {
            i += 1;
        } else if c == b'(' || c == b'[' {
            depth += 1;
        } else if c == b')' || c == b']' {
            depth = (depth - 1).max(0);
        } else if c == separator && depth == 0 {
            parts.push(&text[start..i]);
            start = i + 1;
        }
        i += 1;
    }
    parts.push(&text[start.min(b.len())..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panic in the middle of a match leaves nothing of it to the next page's (`crate::after_panic`).
    #[test]
    fn a_match_a_panic_stopped_leaves_nothing_behind() {
        let kept = || (state(), TREE.get(), SCOPE.get(), HAS_ANCHOR.get(), IN_SUBJECT.get());
        let before = kept();
        let hovered = MatchState { any_state: true, ..MatchState::default() };
        SCOPE.set(Some(1));
        let stopped = std::panic::catch_unwind(|| with_state(hovered, || in_tree(3, || around_subject(|| panic!("stopped")))));
        assert!(stopped.is_err() && kept() != before);
        crate::after_panic();
        assert_eq!(kept(), before);
    }
    use crate::html::{parse as parse_html, DOCUMENT};

    /// Each of these fields is what Edge 159 says of it: what is wrong with it, whether it is judged, `:valid` or `:invalid`, and what
    /// its user is told.
    #[test]
    fn a_field_is_as_edge_judges_it() {
        const FLAGS: [&str; 10] = ["valueMissing", "typeMismatch", "patternMismatch", "tooLong", "tooShort", "rangeUnderflow", "rangeOverflow", "stepMismatch", "badInput", "customError"];
        let (mut asked, mut wrong) = (0, Vec::new());
        // (The same fields to an English user, those there is something to tell of.)
        let mut english = include_str!("../tests/data/fields_in_english.txt").lines().map(|line| line.split_once('\t').unwrap()).peekable();
        for line in include_str!("../tests/data/fields.txt").lines().filter(|line| line.contains('\t')) {
            let parts: Vec<&str> = line.split('\t').collect();
            let [html, flags, judged, matched, told] = parts[..] else { panic!("{line}") };
            let dom = parse_html(&format!("<!doctype html><body>{}</body>", html.replace("\\n", "\n")), false);
            let body = (0..dom.nodes.len()).find(|&e| dom[e].tag == "body").unwrap();
            let e = below(&dom, body).find(|&e| dom[e].attr("class") == Some("e")).unwrap_or_else(|| dom.elements(body).next().unwrap());
            let (found, message, in_english) = with_field(&dom, e, |field| {
                let found = fields::refused(field);
                (found, fields::message(field, found, "fr"), fields::message(field, found, "en-US"))
            });
            if let Some((_, wanted)) = english.next_if(|(of, _)| *of == html)
                && in_english != wanted
            {
                wrong.push(format!("{html}\n  here {in_english}\n  Edge {wanted}"));
            }
            let names = FLAGS.iter().enumerate().filter(|(bit, _)| found & 1 << bit != 0).map(|(_, name)| *name).collect::<Vec<_>>().join(" ");
            let names = if names.is_empty() { "valid" } else { &names };
            let is = ["valid", "invalid"].into_iter().find(|name| match_list(&dom, &parse(&format!(":{name}"), false).unwrap(), e, &mut None) == Match::Yes).unwrap_or("neither");
            let here = [names, if found & fields::BARRED != 0 { "barred" } else { "judged" }, is, &message];
            asked += 1;
            if here != [flags, judged, matched, told] {
                wrong.push(format!("{html}\n  here {here:?}\n  Edge {:?}", [flags, judged, matched, told]));
            }
        }
        assert!(english.next().is_none(), "a field of the English list is not in the other, or not at its place");
        assert!(wrong.is_empty() && asked == 277, "{} of {asked} otherwise:\n{}", wrong.len(), wrong.join("\n"));
    }

    /// `:target`, `:state()` and a field its user has changed: read as an attribute scripts alone give, as strong as a pseudo-class.
    #[test]
    fn the_states_scripts_alone_know_are_words_of_one_attribute() {
        let mut dom = parse_html("<p id=a>x</p><input id=b required><input id=c required value=v><x-y id=d></x-y>", false);
        let at = |dom: &Dom, id: &str| dom.find_by_id(DOCUMENT, id).unwrap();
        let ids = ["a", "b", "c", "d"].map(|id| at(&dom, id));
        let matched = |dom: &Dom, selector: &str| {
            let list = parse(selector, false).unwrap();
            assert_eq!(list.selectors[0].specificity, parse(".x", false).unwrap().selectors[0].specificity, "{selector}");
            ids.iter().zip("abcd".chars()).filter(|(e, _)| match_list(dom, &list, **e, &mut None) == Match::Yes).map(|(_, id)| id).collect::<String>()
        };
        let all = [":target", ":user-valid", ":user-invalid", ":state(on)", ":state(a\\ b)", ":not(:target)"];
        assert_eq!(all.map(|s| matched(&dom, s)), ["", "", "", "", "", "abcd"]);
        for (e, words) in ids.iter().zip(["target", "user", "other user", "state(on) state(a\u{1}b)"]) {
            dom[*e].set_attr(STATES, words.to_string());
        }
        assert_eq!(all.map(|s| matched(&dom, s)), ["a", "c", "b", "d", "d", "bcd"]);
        for wrong in [":state()", ":state", ":state(a b)", ":state(\"a\")", ":state(1)", ":target-within"] {
            assert!(parse(wrong, false).is_err(), "{wrong}");
        }
    }

    /// The ancestor filter has every key of every ancestor (no false negative: a rule it passes over cannot match),
    /// in a pass as from scratch; siblings share their parent's; a pass after a change of the DOM sees the change.
    #[test]
    fn the_ancestor_filter_holds_every_ancestors_keys_and_is_made_again_for_each_pass() {
        let mut dom = parse_html(
            "<div id=w class='monaco-workbench mac'><section class='part editor'><div class=lines><span id=s1 class=mtk1>a</span>\
             <span id=s2 class=mtk4>b</span></div></section><svg><g id=g><rect id='r'/></g></svg></div>",
            false,
        );
        let keys_above = |dom: &Dom, e: ElementId| {
            let mut keys = Vec::new();
            let mut at = dom[e].parent;
            while let Some(a) = at {
                let x = &dom[a];
                keys.push(ancestor_key(0, x.local_name()));
                keys.extend(x.id().map(|i| ancestor_key(1, i)));
                keys.extend(x.attr("class").into_iter().flat_map(class_words).map(|c| ancestor_key(2, c)));
                at = x.parent;
            }
            keys
        };
        let window = PageWindow::default();
        let ids = ["s1", "s2", "r", "g", "w"];
        {
            let _pass = start_match_pass(&window, "test");
            for name in ids {
                let e = dom.find_by_id(DOCUMENT, name).unwrap();
                let filter = ancestors_of(&dom, e);
                assert!(keys_above(&dom, e).iter().all(|&k| filter.may_contain(k)), "#{name}");
                // (The same filter from scratch, outside any pass.)
                assert_eq!(filter.0, std::thread::scope(|t| t.spawn(|| ancestors_of(&dom, e).0).join().unwrap()));
            }
            let (s1, s2) = (dom.find_by_id(DOCUMENT, "s1").unwrap(), dom.find_by_id(DOCUMENT, "s2").unwrap());
            assert!(std::rc::Rc::ptr_eq(&ancestors_of(&dom, s1), &ancestors_of(&dom, s2)), "siblings share their parent's");
            // Keys no ancestor has: some at least are surely not there.
            let absent = (0..64).filter(|i| !ancestors_of(&dom, s1).may_contain(ancestor_key(2, &format!("absent-{i}")))).count();
            assert!(absent > 56, "{absent} of 64 keys no ancestor has are said absent");
        }
        // The DOM changed between two passes: the next one's filter has the new class.
        let lines = dom.find_by_id(DOCUMENT, "s1").and_then(|s| dom[s].parent).unwrap();
        dom[lines].set_attr("class", "lines focused".to_string());
        let _pass = start_match_pass(&window, "test");
        let s1 = dom.find_by_id(DOCUMENT, "s1").unwrap();
        assert!(ancestors_of(&dom, s1).may_contain(ancestor_key(2, "focused")));
    }

    fn matches_on(html: &str, selector: &str, id: &str) -> Match {
        let dom = parse_html(html, false);
        let e = dom.find_by_id(DOCUMENT, id).unwrap();
        let list = parse(selector, false).unwrap();
        let mut unknown = None;
        match_list(&dom, &list, e, &mut unknown)
    }

    #[test]
    fn specificity() {
        let l = parse("#a .b:hover > p::before, :where(#x) a, :is(#y, .z) b:nth-child(2n+1 of .c)", false).unwrap();
        assert_eq!(l.selectors[0].specificity, Specificity::new(1, 2, 2));
        assert_eq!(l.selectors[1].specificity, Specificity::new(0, 0, 1));
        assert_eq!(l.selectors[2].specificity, Specificity::new(1, 2, 1));
    }

    #[test]
    fn matching() {
        let html = "<ul><li id=a class='x y'>1</li><li id=b lang=fr-CA>2</li><li id=c data-k='Va'>3</li></ul>";
        assert_eq!(matches_on(html, "ul > li.x.y:first-child", "a"), Match::Yes);
        assert_eq!(matches_on(html, "li + li:nth-child(2)", "b"), Match::Yes);
        assert_eq!(matches_on(html, ":lang(fr)", "b"), Match::Yes);
        assert_eq!(matches_on(html, "[data-k=va i]:last-child", "c"), Match::Yes);
        assert_eq!(matches_on(html, "li:not(.x) ~ li", "c"), Match::Yes);
        // :has() is evaluated (the audit's diagnosis of VsCompiled's edges): none under #c, a later sibling of #a.
        assert_eq!(matches_on(html, "li:has(b)", "c"), Match::No);
        assert_eq!(matches_on(html, "li:has(~ [lang])", "a"), Match::Yes);
        assert_eq!(matches_on(html, "li:has(:hover)", "a"), Match::Unknown);
        assert_eq!(matches_on(html, "li:nth-last-child(-n+2)", "a"), Match::No);
        assert_eq!(an_plus_b(" -2n + 3 "), Some((-2, 3)));
        assert_eq!(an_plus_b("n- 1"), Some((1, -1)));
        assert!(parse("a > ", false).is_err());
        assert!(matches!(parse("col || td", false), Err(ParseError::Unsupported(_))));
        // (A prefix no `@namespace` declares: no selector at all, CSS Namespaces 3 §4.)
        assert!(matches!(parse("svg|a", false), Err(ParseError::Invalid(_))));
    }

    /// The matcher before the audit's P-1, one call per compound and every candidate tried: what `matches` must answer.
    fn recursive(dom: &Dom, selector: &Complex, index: usize, element: ElementId, unknown: &mut Option<String>) -> Match {
        let here = match_compound(dom, &selector.compounds[index], element, unknown);
        if here == Match::No || index == 0 {
            return here;
        }
        let candidates: Vec<ElementId> = match selector.combinators[index - 1] {
            b' ' => {
                let mut out = Vec::new();
                let mut p = parent_element(dom, element);
                while let Some(x) = p {
                    out.push(x);
                    p = parent_element(dom, x);
                }
                out
            }
            b'>' => parent_element(dom, element).into_iter().collect(),
            b'+' => dom.previous_elements(element).into_iter().take(1).collect(),
            _ => dom.previous_elements(element),
        };
        let mut rest = Match::No;
        for candidate in candidates {
            match recursive(dom, selector, index - 1, candidate, unknown) {
                Match::Yes => {
                    rest = Match::Yes;
                    break;
                }
                Match::Unknown => rest = Match::Unknown,
                Match::No => {}
            }
        }
        and(here, rest)
    }

    /// The iterative matcher with Blink's statuses answers as the recursive one, Yes, Unknown (a state at rest) or No, on
    /// random pages and selectors of every combinator.
    #[test]
    fn the_iterative_matcher_answers_as_the_recursive_one() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % n
        };
        let tags = ["q-a", "q-b", "q-c"];
        let compounds = ["q-a", "q-b", "q-c", "*", ".x", "q-a.x", ":hover", "q-b:hover", ":not(.x)", "q-c:first-child", ":is(q-a, :hover)"];
        let combinators = [" ", " > ", " + ", " ~ "];
        let mut seen = [0usize; 3];
        for _ in 0..80 {
            let mut html = String::from("<body>");
            let mut open: Vec<&str> = Vec::new();
            for _ in 0..48 {
                let tag = tags[next(3) as usize];
                let class = if next(3) == 0 { " class=x" } else { "" };
                match next(4) {
                    0 | 1 if open.len() < 7 => {
                        html += &format!("<{tag}{class}>");
                        open.push(tag);
                    }
                    2 if !open.is_empty() => html += &format!("</{}>", open.pop().unwrap()),
                    _ => html += &format!("<{tag}{class}></{tag}>"),
                }
            }
            let dom = parse_html(&html, false);
            let elements: Vec<ElementId> = dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| tags.contains(&dom[e].tag.as_str())).collect();
            // States unknown (a page kept for its states: Unknown), or one element hovered.
            let hovered = elements.get(next(elements.len().max(1) as u64) as usize).copied();
            set_state(MatchState { focused: None, focus_visible: false, hovered, active: None, any_state: next(2) == 0 });
            for _ in 0..40 {
                let mut text = String::from(compounds[next(compounds.len() as u64) as usize]);
                for _ in 0..next(6) {
                    text += combinators[next(4) as usize];
                    text += compounds[next(compounds.len() as u64) as usize];
                }
                let list = parse(&text, false).unwrap();
                let selector = &list.selectors[0];
                for &e in &elements {
                    let (mut a, mut b) = (None, None);
                    let expected = recursive(&dom, selector, selector.compounds.len() - 1, e, &mut a);
                    assert_eq!(matches(&dom, selector, e, &mut b), expected, "{text} on {html}");
                    seen[expected as usize] += 1;
                }
            }
        }
        set_state(MatchState { focused: None, focus_visible: false, hovered: None, active: None, any_state: false });
        // Every answer among them, often.
        assert!(seen.iter().all(|&n| n > 1000), "{seen:?}");
    }
}
