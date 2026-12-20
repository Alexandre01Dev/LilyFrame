//! CSS Cascading and Inheritance level 5 for one page, ported from the C# `Css/CssCascade.cs` and
//! `Css/CssCascade.States.cs`: rules from the user agent's and the author's stylesheets sorted for each element by
//! origin and importance, inline style, cascade layer, specificity and order of appearance; `@media` against the
//! viewport, `@supports` against what the browser parses, `@import` through the loader, `@layer`; the rules a state
//! of the pointer or the focus, or the viewport, can bring in.

use crate::casing::InvariantCase;
use crate::css_parser::{self, Declaration, Rule};
use crate::html::{class_words, Dom, ElementId};
use crate::number::parse_double;
use crate::selector::{self, Complex, Match, MatchState, Simple, Specificity};
use crate::validity;
use std::cmp::Ordering;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::rc::Rc;

#[path = "cascade_inspect.rs"]
mod inspect;

/// An @font-face rule as the cascade keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct FontFaceRule {
    /// Its face, as the platform's are named ("inter", "inter bold italic"), by its lowest weight.
    pub face: String,
    /// Its family, in lower case.
    pub family: String,
    pub italic: bool,
    /// Its `font-weight`: one weight (both the same) or a variable font's range (`100 900`).
    pub weight: (i32, i32),
    /// Its sources' addresses, in order.
    pub sources: Vec<String>,
    /// Its unicode-range, inclusive code point ranges (empty: every character).
    pub ranges: Vec<(u32, u32)>,
}

/// An @font-face rule's `unicode-range` (CSS Fonts 4 §4.5): `U+0-7F`, `U+0131`, `U+4??` (a wildcard), comma-separated,
/// as inclusive ranges. None for a value that does not read (the descriptor is then invalid and the rule keeps every
/// character, as a browser drops an invalid descriptor).
pub fn unicode_range(value: &str) -> Option<Vec<(u32, u32)>> {
    let mut out = Vec::new();
    for part in value.split(',') {
        let part = part.trim();
        let rest = part.strip_prefix("U+").or_else(|| part.strip_prefix("u+"))?;
        let (start, end) = if let Some((a, b)) = rest.split_once('-') {
            (u32::from_str_radix(a, 16).ok()?, u32::from_str_radix(b, 16).ok()?)
        } else if rest.contains('?') {
            let (low, high) = (rest.replace('?', "0"), rest.replace('?', "F"));
            (u32::from_str_radix(&low, 16).ok()?, u32::from_str_radix(&high, 16).ok()?)
        } else {
            let v = u32::from_str_radix(rest, 16).ok()?;
            (v, v)
        };
        if rest.is_empty() || rest.len() > 13 || start > end || start > 0x10FFFF {
            return None;
        }
        out.push((start, end.min(0x10FFFF)));
    }
    Some(out)
}

/// Whether a unicode-range (empty: every character) holds a character.
pub fn range_covers(ranges: &[(u32, u32)], c: u32) -> bool {
    ranges.is_empty() || ranges.iter().any(|&(a, b)| (a..=b).contains(&c))
}
pub use inspect::{set_edits, DeclarationEdit, EditKey, MatchedDeclaration, MatchedRule};

/// Where a stylesheet comes from, the first criterion of the cascade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    UserAgent,
    Author,
}

/// What media queries are evaluated against: the viewport, in CSS pixels, of a screen at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Media {
    pub width: f64,
    pub height: f64,
    /// prefers-color-scheme answers dark (the platform's, or the app's choice).
    pub dark: bool,
    pub scripting: bool,
}

/// A declaration that won its place in an element's cascade, with the style sheet it came from (`source`: the sheet's
/// name, "style attribute" for an element's own).
#[derive(Clone, Debug)]
pub struct Cascaded {
    pub declaration: Rc<Declaration>,
    pub source: Rc<str>,
}

struct Entry {
    selector: Complex,
    /// What the selector requires of the subject's ancestors (`selector::ancestor_keys`): the ancestor filter's keys.
    ancestor_keys: Box<[u64]>,
    declarations: Rc<Vec<Rc<Declaration>>>,
    origin: Origin,
    layer: Rc<[i32]>,
    order: i32,
    unknown: Option<Box<str>>,
    /// The stylesheet's name (shared by its rules) and the rule's selectors as written (shared by its entries): kept
    /// apart, the name was written again in every rule's text, about 120 bytes a rule of VS Code's workbench sheet,
    /// 1.3 MB.
    sheet: Rc<str>,
    selectors: Rc<str>,
    conditions: Rc<[String]>,
    /// `content_hash`, once asked: the state rules of a cascade made again for a style sheet change are found in it by
    /// their content (each of VS Code's pane toggles hashed every state rule's declarations, 1.7 ms a toggle).
    hashed: std::cell::Cell<Option<u64>>,
}

impl Entry {
    /// The rule as diagnostics name it: `<sheet>: <selectors>`.
    fn source(&self) -> RuleSource<'_> {
        RuleSource(self)
    }

    /// The rule's declarations (`edited`, the inspector's edits of them when set) as the cascade weighs them: in `found`,
    /// or in `generated` with its pseudo-element's name.
    fn push_found(&self, at: usize, edited: Option<&[(i32, Rc<Declaration>)]>, found: &mut Vec<Found>, generated: &mut Vec<(String, Found)>) {
        let count = edited.map_or(self.declarations.len(), <[_]>::len);
        for k in 0..count {
            let (i, declaration) = match edited {
                Some(list) => (list[k].0 as usize, &list[k].1),
                None => (k, &self.declarations[k]),
            };
            let item = self.found(at, i, declaration);
            if let Some(name) = self.selector.pseudo_element() {
                generated.push((name.to_string(), item));
                continue;
            }
            found.push(item);
        }
    }

    /// The rule's declaration `index` (`declaration`, the inspector's edit of it when there is one) as the cascade
    /// sorts it; `at` is the rule's place in `entries`.
    fn found(&self, at: usize, index: usize, declaration: &Rc<Declaration>) -> Found {
        let rank = if self.origin == Origin::UserAgent {
            if declaration.important { 5 } else { 0 }
        } else if declaration.important {
            3
        } else {
            1
        };
        Found {
            rank,
            layer: self.layer.clone(),
            reverse: declaration.important,
            specificity: self.selector.specificity,
            order: self.order,
            index: index as i32,
            entry: at as u32,
            value: Cascaded { declaration: declaration.clone(), source: self.sheet.clone() },
        }
    }
}

struct RuleSource<'a>(&'a Entry);

impl std::fmt::Display for RuleSource<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.0.sheet, self.0.selectors)
    }
}

pub type Loader = Rc<dyn Fn(&str) -> Option<String>>;

/// A stylesheet as a compilation adds it (`Cascade::add`'s arguments, without a layer).
#[derive(Clone, PartialEq)]
pub struct SheetInput {
    pub css: Rc<str>,
    pub origin: Origin,
    pub source: String,
    pub media: Option<String>,
}

/// What a cascade gathered stylesheet by stylesheet (warnings, unsupported features, the layers it registered): each
/// state holds what its own stylesheet added, and what came before it through `prev`, shared. Copied whole into each
/// state, the seed and its snapshots held a quadratic amount: 1,200 stylesheets with a warning each, 705 MB (the
/// second-pass audit of sheet-reload 9e5ca33, S5); 600 stylesheets of 200 layers each, 72 million layer entries (the
/// audit of main's merge 2, S5).
struct Gathered<T: Clone> {
    prev: Option<Rc<Gathered<T>>>,
    own: Vec<T>,
}

impl<T: Clone> Gathered<T> {
    /// A link holding `own` after `prev` (`prev` itself when there is nothing to add).
    fn after(prev: &Option<Rc<Gathered<T>>>, own: Vec<T>) -> Option<Rc<Gathered<T>>> {
        if own.is_empty() {
            return prev.clone();
        }
        Some(Rc::new(Gathered { prev: prev.clone(), own }))
    }

    /// Everything of the chain, from the first stylesheet's on.
    fn all(last: &Option<Rc<Gathered<T>>>) -> Vec<T> {
        let mut links = Vec::new();
        let mut at = last.as_deref();
        while let Some(link) = at {
            links.push(link);
            at = link.prev.as_deref();
        }
        links.iter().rev().flat_map(|link| link.own.iter().cloned()).collect()
    }
}

impl<T: Clone> Drop for Gathered<T> {
    /// (A long chain dropped link by link, not by recursion.)
    fn drop(&mut self) {
        let mut next = self.prev.take();
        while let Some(link) = next {
            match Rc::try_unwrap(link) {
                Ok(mut alone) => next = alone.prev.take(),
                Err(_) => break,
            }
        }
    }
}

/// A cascade's state once a stylesheet is added (shared by the seed and its snapshots: `Rc`).
struct SheetState {
    entries: usize,
    /// The layers registered so far, each by its parent's id and its own segment (`Cascade::register`): the tables are
    /// made again from them, in the same order.
    layers: Option<Rc<Gathered<(u32, String)>>>,
    anonymous: i32,
    order: i32,
    unsupported: Option<Rc<Gathered<String>>>,
    warnings: Option<Rc<Gathered<String>>>,
    /// The @keyframes rules added so far, each by its name and its keyframes (`Cascade::add_keyframes`): the map is made
    /// again from them, in the same order (the last of a name wins).
    keyframes: Option<Rc<Gathered<(String, Vec<(String, Vec<Declaration>)>)>>>,
    /// How many of the cascade's @font-face faces it had (they are only added to).
    font_faces: usize,
    /// The @property registrations, @starting-style rules and @counter-style rules so far, shared with the state before
    /// when the stylesheet added none (else a cascade made again from the seed lost them: its @property registrations
    /// seemed changed, and every element of the page was restyled).
    registered: Rc<HashMap<String, Rc<crate::registered::Registered>>>,
    starting: Rc<Vec<(Complex, Rc<Vec<Declaration>>, i32)>>,
    counter_styles: Rc<Vec<(String, Vec<Declaration>)>>,
    /// How many layers, warnings and unsupported features the states up to this one hold (`SEED_HELD_AT_MOST`).
    held: usize,
}

/// At most this many layers, warnings and unsupported features held by a seed's states: past it, the seed keeps
/// nothing of the page's stylesheets (each compilation parses them again, as without a seed), and says why
/// (`CascadeSeed::dropped`). The states hold each once since the audit of main's merge 2 (S5), so this is what the page
/// itself declares; a bound all the same.
const SEED_HELD_AT_MOST: usize = if cfg!(test) { 20_000 } else { 1 << 22 };

/// What a page's stylesheets made in its cascade, kept from one compilation of the page to the next (a page compiled
/// again after its scripts changed its DOM): the same stylesheets are not parsed again, nor their rules indexed. A
/// stylesheet an `@import` loads is part of the one importing it (read again only when that one changes).
#[derive(Default)]
pub struct CascadeSeed {
    inputs: Vec<SheetInput>,
    /// The cascade's state after each input.
    states: Vec<Rc<SheetState>>,
    entries: Vec<Rc<Entry>>,
    font_faces: Vec<FontFaceRule>,
    index: Option<Rc<RuleIndex>>,
    stateful: Option<Rc<RuleIndex>>,
    conditional: Option<Rc<RuleIndex>>,
    /// How many compilations started from it.
    pub reused: u32,
    /// Why it keeps nothing, when it was given more than it keeps (`SEED_HELD_AT_MOST`).
    pub dropped: Option<&'static str>,
}

/// What a seed says of the cascade last made from it (`CascadeSeed::snapshot`), kept with that cascade when a
/// compilation sets it aside for another (`Compilation::reload_sheets`): given back to the seed when the cascade is
/// taken again, so that the next one made from the seed shares its rules.
pub struct SeedSnapshot {
    inputs: Vec<SheetInput>,
    states: Vec<Rc<SheetState>>,
    entries: Vec<Rc<Entry>>,
    font_faces: Vec<FontFaceRule>,
}

impl SeedSnapshot {
    /// Whether the cascade was made from these very stylesheets.
    pub fn is_of(&self, inputs: &[SheetInput]) -> bool {
        self.inputs == inputs
    }
}

impl CascadeSeed {
    pub fn snapshot(&self) -> SeedSnapshot {
        SeedSnapshot { inputs: self.inputs.clone(), states: self.states.clone(), entries: self.entries.clone(), font_faces: self.font_faces.clone() }
    }

    /// The seed as it was when `cascade`, taken again, was last made from it; its rule indexes the cascade's own.
    pub fn restore(&mut self, snapshot: &SeedSnapshot, cascade: &Cascade) {
        self.inputs = snapshot.inputs.clone();
        self.states = snapshot.states.clone();
        self.entries = snapshot.entries.clone();
        self.font_faces = snapshot.font_faces.clone();
        (self.index, self.stateful, self.conditional) = (cascade.index.clone(), cascade.stateful.clone(), cascade.conditional.clone());
    }
}

/// A query container (CSS Conditional 5 §2) as the compilation registers it: its type (1 inline-size, 2 size), its
/// names, its content box's width and height (NaN: unknown) and its font size (a query's em).
#[derive(Clone, Debug)]
pub struct ContainerBox {
    pub kind: u8,
    pub names: Option<Rc<[String]>>,
    pub width: f64,
    pub height: f64,
    pub font_size: f64,
}

/// What an @container rule's condition is kept as among a rule's conditions: this mark, its container's name (empty
/// for any), this mark again, then its query.
const CONTAINER_MARK: char = '\u{1}';

pub struct Cascade {
    /// The query containers, by element, as their styles are computed (ancestors first): what an @container rule asks.
    pub containers: HashMap<ElementId, ContainerBox>,
    /// The container a query is being answered for (`container_holds`): its width and height stand for the viewport's.
    query_box: std::cell::Cell<Option<(f64, f64, f64)>>,
    /// Whether a rule is inside @container.
    container_rules: bool,
    conditions: Rc<[String]>,
    index: Option<Rc<RuleIndex>>,
    holds: HashMap<String, bool>,
    viewport: Media,
    load: Option<Loader>,
    entries: Vec<Rc<Entry>>,
    /// Each layer's id by its parent's (0: the top) and its own segment of the name: the names' prefixes kept whole as
    /// keys cost 50 to 70 times a name (audit of 2026-11-25, N1-bis).
    layer_ids: HashMap<(u32, String), u32>,
    /// Each layer's path and how many layers it holds, by its id (0: the top, an empty path).
    layer_paths: Vec<(Rc<[i32]>, i32)>,
    /// Each layer registered, in order (its parent's id and its segment): what a seed's states keep of the tables.
    layer_journal: Vec<(u32, String)>,
    /// Each unsupported feature, in the order it was first met: what a seed's states keep (no walk of the set).
    unsupported_journal: Vec<String>,
    /// Each @keyframes rule added, in order (its name and its keyframes): what a seed's states keep of `keyframes`.
    keyframes_journal: Vec<(String, Vec<(String, Vec<Declaration>)>)>,
    anonymous: i32,
    order: i32,
    stateful: Option<Rc<RuleIndex>>,
    conditional: Option<Rc<RuleIndex>>,
    all_conditions: Option<Vec<String>>,
    /// The compounds of the state rules that name a state before a combinator (`.nav:hover .item`, `tr:hover td`,
    /// `a:focus + span`), and whether a sibling combinator follows: only an element one of them matches reaches beyond
    /// itself when its state changes; None until first asked.
    state_ancestors: Option<Vec<(Complex, bool)>>,
    /// A state in a complex selector inside a pseudo-class (`:is(nav:hover *)`): every change reaches its subtree and
    /// its next siblings', as before.
    state_reach_unbounded: bool,
    state_reach: HashMap<ElementId, (bool, bool)>,
    /// Per-element sorted stylesheet declarations and pseudo-element declarations for a given `MatchState`, reused when
    /// only an element's inline `style` attribute changes (e.g. `row.style.top = "264px"` during virtualized scrolling).
    /// Each declaration kept as its rule (its place in `entries`) and its index there, 8 bytes, the rule giving the rest
    /// when it is served (`Entry::found`): a `Found` kept whole was 72, 2 to 3 MB of them on a workbench page.
    matched_rules: HashMap<ElementId, (selector::MatchState, Rc<[(u32, u32)]>, Rc<[(String, Cascaded)]>)>,
    /// The rules naming each id, class, attribute and pseudo-class (kinds 1, 2, 3, 4 at 0, 1, 2, 3) in a compound
    /// (`invalidation`); None until first asked.
    invalidation_index: Option<Rc<[Lists; 4]>>,
    /// What a change of each reaches, found once asked.
    invalidation_cache: [HashMap<selector::Name, Rc<Invalidation>>; 4],
    /// The subjects' compounds of the rules naming each in their subject (`changes_own_rules`): by their types, and by
    /// their keys; found once asked.
    subject_cache: [HashMap<selector::Name, Rc<(Invalidation, Invalidation)>>; 4],
    /// What a change of an element's children can restyle among its children and next siblings that stay
    /// (`positional_reach`); None until first asked.
    positional: Option<Rc<Positional>>,
    /// Valid CSS the compiler cannot evaluate yet, once in the stylesheets.
    pub unsupported: HashSet<String>,
    /// What the browser drops: invalid selectors and the like.
    pub warnings: Vec<String>,
    /// The page's @keyframes by name: their keyframes as style rules (selectors, declarations) whose selectors are offsets.
    pub keyframes: HashMap<String, Vec<(String, Vec<crate::css_parser::Declaration>)>>,
    /// The custom properties the page's @property rules register (CSS Properties and Values API 1 §3), by name: the
    /// last valid rule of a name wins.
    pub registered: HashMap<String, Rc<crate::registered::Registered>>,
    /// The style rules inside @starting-style (CSS Transitions 2 §3.2): each selector, its rule's declarations and its
    /// place, matched only for an element's starting style (`starting_declarations`).
    starting: Vec<(Complex, Rc<Vec<Declaration>>, i32)>,
    /// The page's @counter-style rules by name, in the order first met (the last of a name wins, in its place), their
    /// descriptors as written (the C# `CounterStyles`).
    pub counter_styles: Vec<(String, Vec<crate::css_parser::Declaration>)>,
    /// The style sheets' @font-face fonts: (face as the platform's are named, e.g. "codicon" or "inter bold italic",
    /// its sources' addresses in order, as the sheet wrote them, rebased to the site's root, its unicode-range). A face
    /// may have several rules, one per unicode-range subset (Google Fonts' latin, latin-ext, cyrillic...), in the
    /// order the sheets declare them.
    pub font_faces: Vec<FontFaceRule>,
}

/// What a change on an element can restyle under it (`Cascade::invalidation`): every element (`all`), or those of
/// these types, ids or classes; and whether its next siblings and what is under them too.
#[derive(Default, Debug, Clone)]
pub struct Invalidation {
    pub all: bool,
    pub siblings: bool,
    pub tags: HashSet<selector::Name>,
    pub ids: HashSet<selector::Name>,
    pub classes: HashSet<selector::Name>,
    /// The root element (`:root`).
    pub root: bool,
    /// The elements whose style attribute sets an animation too (@keyframes changed: `Cascade::changed_since`).
    pub inline_animation: bool,
    /// The elements of these types, ids or classes whose whole subtree may be restyled: a rule whose subject names
    /// none, under a compound that does (`.menu .bar :focus`: what is under `.bar`; `Cascade::changed_since`).
    pub under_tags: HashSet<selector::Name>,
    pub under_ids: HashSet<selector::Name>,
    pub under_classes: HashSet<selector::Name>,
    /// By what an ancestor must be: the elements under it that may be restyled, for the rules whose subject names its
    /// type alone under a compound that names more (`.xterm-rows span`, in the sheet VS Code's terminal adds: every
    /// span and div of the page was restyled; `Cascade::changed_since`). `may_match` does not look at these: who reads
    /// them knows the element's ancestors (`compiler::structure`).
    pub scoped: ByKey<Invalidation>,
}

/// Values by the one name (a type, an id, a class, or being the root) an element must have to match a compound, as
/// `keys_of` gives it.
#[derive(Debug, Clone)]
pub struct ByKey<T> {
    tags: HashMap<selector::Name, T>,
    ids: HashMap<selector::Name, T>,
    classes: HashMap<selector::Name, T>,
    root: Option<Box<T>>,
}

impl<T> Default for ByKey<T> {
    fn default() -> Self {
        ByKey { tags: HashMap::new(), ids: HashMap::new(), classes: HashMap::new(), root: None }
    }
}

impl<T: Default> ByKey<T> {
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.ids.is_empty() && self.classes.is_empty() && self.root.is_none()
    }

    /// The value for a compound's key (`keys`: what `keys_of` gave for it, naming something).
    fn at(&mut self, keys: &Invalidation) -> &mut T {
        if let Some(n) = keys.ids.iter().next() {
            self.ids.entry(n.clone()).or_default()
        } else if let Some(n) = keys.classes.iter().next() {
            self.classes.entry(n.clone()).or_default()
        } else if let Some(n) = keys.tags.iter().next() {
            self.tags.entry(n.clone()).or_default()
        } else {
            self.root.get_or_insert_with(Default::default)
        }
    }

    /// The values of the keys `element` has (a type in capitals, an SVG one, is not compared: every type's).
    pub fn of<'a>(&'a self, element: &crate::html::Element, out: &mut Vec<&'a T>) {
        if !self.tags.is_empty() {
            if element.tag.bytes().any(|b| b.is_ascii_uppercase()) {
                out.extend(self.tags.values());
            } else if let Some(v) = self.tags.get(element.local_name()) {
                out.push(v);
            }
        }
        if !self.ids.is_empty()
            && let Some(v) = element.id().and_then(|i| self.ids.get(i))
        {
            out.push(v);
        }
        if !self.classes.is_empty()
            && let Some(c) = element.attr("class")
        {
            out.extend(crate::html::class_words(c).filter_map(|w| self.classes.get(w)));
        }
        if let Some(v) = &self.root
            && element.parent == Some(crate::html::DOCUMENT)
        {
            out.push(v);
        }
    }
}

impl ByKey<Invalidation> {
    fn add(&mut self, other: &ByKey<Invalidation>) {
        for (mine, theirs) in [(&mut self.tags, &other.tags), (&mut self.ids, &other.ids), (&mut self.classes, &other.classes)] {
            for (name, reach) in theirs {
                mine.entry(name.clone()).or_default().add(reach);
            }
        }
        if let Some(reach) = &other.root {
            self.root.get_or_insert_with(Default::default).add(reach);
        }
    }
}

impl Invalidation {
    /// Nothing under the element.
    pub fn is_empty(&self) -> bool {
        !self.all
            && self.tags.is_empty()
            && self.ids.is_empty()
            && self.classes.is_empty()
            && !self.root
            && !self.inline_animation
            && self.under_tags.is_empty()
            && self.under_ids.is_empty()
            && self.under_classes.is_empty()
            && self.scoped.is_empty()
    }

    fn add(&mut self, other: &Invalidation) {
        if self.all {
            return;
        }
        if other.all {
            self.all = true;
            (self.tags, self.ids, self.classes) = Default::default();
            (self.under_tags, self.under_ids, self.under_classes) = Default::default();
            self.scoped = Default::default();
            return;
        }
        self.scoped.add(&other.scoped);
        self.tags.extend(other.tags.iter().cloned());
        self.ids.extend(other.ids.iter().cloned());
        self.classes.extend(other.classes.iter().cloned());
        self.root |= other.root;
        self.inline_animation |= other.inline_animation;
        self.under_tags.extend(other.under_tags.iter().cloned());
        self.under_ids.extend(other.under_ids.iter().cloned());
        self.under_classes.extend(other.under_classes.iter().cloned());
    }

    /// Whether everything under this element may be restyled (`under_*`).
    pub fn restyles_under(&self, element: &crate::html::Element) -> bool {
        self.under_tags.contains(element.local_name())
            || element.id().is_some_and(|i| self.under_ids.contains(i))
            || element.attr("class").is_some_and(|c| crate::html::class_words(c).any(|w| self.under_classes.contains(w)))
    }

    /// Whether an element under the changed one may be restyled (a type in capitals, an SVG one, is not compared).
    pub fn may_match(&self, element: &crate::html::Element) -> bool {
        self.all
            || self.tags.contains(element.local_name())
            || element.tag.bytes().any(|b| b.is_ascii_uppercase())
            || element.id().is_some_and(|i| self.ids.contains(i))
            || element.attr("class").is_some_and(|c| crate::html::class_words(c).any(|w| self.classes.contains(w)))
            || (self.root && element.parent == Some(crate::html::DOCUMENT))
            || (self.inline_animation && element.attr("style").is_some_and(|s| s.to_ascii_lowercase().contains("animation")))
    }
}

/// What a change of an element's children (one inserted, removed or moved) can restyle among the elements that stay
/// around it, besides the element itself and what is new under it (`Cascade::positional_reach`): the children and
/// next siblings `element` may be, and those `subtree` may be with what is under them; every child of an element
/// `children_of` may be, and every child's subtree of one `subtrees_of` may be (a rule whose positional compound names
/// nothing, under a parent that does: `math mfrac > :nth-child(2)`). `scoped`: the rules whose positional compound is
/// under a compound that names what it is (`.history .list div:nth-of-type(3) > p`): (what one of the element's ancestors
/// must be, what the element may be, whether with what is under it). Without the ancestor, such a rule of VS Code's,
/// about one hover's third div, had every div's subtree restyled whenever any element got or lost a child. They are
/// kept by the ancestor's key: (what the element may be, what it may be with what is under it).
#[derive(Default, Debug)]
pub struct Positional {
    pub scoped: ByKey<(Invalidation, Invalidation)>,
    pub element: Invalidation,
    pub subtree: Invalidation,
    pub children_of: Invalidation,
    pub subtrees_of: Invalidation,
}

/// The pseudo-classes that match by an element's place among its siblings.
const POSITIONAL: &[&str] = &[
    "first-child", "last-child", "only-child", "first-of-type", "last-of-type", "only-of-type", "nth-child", "nth-last-child",
    "nth-of-type", "nth-last-of-type",
];

/// Whether a compound matches by its element's place among its siblings (a positional pseudo-class, in it or in a
/// one-compound selector list inside one of its pseudo-classes: `:not(:first-child)`), and whether a longer list
/// inside it matches by places or siblings (`:is(.a + .b)`, `:not(.a :first-child)`: anything around may be reached).
/// A longer list without either (`:is(.list .row.action) .title`, in VS Code's workbench) matches by ancestors only.
/// Not `:has()`'s list: what it looks at is built again from the elements it was asked of (`Compilation::has_reach`),
/// and its places and siblings are those of what is under or after its element, not its element's.
fn positional_of(compound: &selector::Compound) -> (bool, bool) {
    let (mut positional, mut unbounded) = (false, false);
    for part in compound.parts.iter() {
        if let Simple::Pseudo(p) = part {
            positional |= POSITIONAL.contains(&p.name.as_str());
            if p.name == "has" {
                continue;
            }
            for complex in p.selectors.iter().flat_map(|list| &list.selectors) {
                let (a, b) = positional_in_list(complex);
                positional |= a;
                unbounded |= b;
            }
        }
    }
    (positional, unbounded)
}

/// What a selector in a pseudo-class's list adds to its compound's `positional_of`: positional when one of its compounds
/// is (a single compound), unbounded when it has more than one compound and one of them is positional or a sibling
/// combinator, or a compound of it is unbounded.
fn positional_in_list(complex: &Complex) -> (bool, bool) {
    let (mut inner, mut unbounded) = (false, false);
    for compound in complex.compounds.iter() {
        let (a, b) = positional_of(compound);
        inner |= a;
        unbounded |= b;
    }
    let siblings = complex.combinators.iter().any(|&c| c == b'+' || c == b'~');
    if complex.compounds.len() > 1 && (inner || siblings) {
        (false, true)
    } else {
        (inner, unbounded)
    }
}

/// LF_TRACE_RULES=1: the rules a style sheet's change added and removed.
fn trace_rules(added: &[Rc<Entry>], removed: &[Rc<Entry>]) {
    for e in added {
        eprintln!("trace: rule added {}", e.source());
    }
    for e in removed {
        eprintln!("trace: rule removed {}", e.source());
    }
}

/// Whether a rule's declarations name one of these @keyframes in an animation (`animation`, `animation-name`, their
/// -webkit- forms); None when one of them goes through var() (its name not known here).
fn names_animation(entry: &Entry, names: &[&str]) -> Option<bool> {
    let mut found = false;
    for d in entry.declarations.iter() {
        let property = d.property.strip_prefix("-webkit-").unwrap_or(&d.property);
        if property != "animation" && property != "animation-name" {
            continue;
        }
        if d.value.contains("var(") {
            return None;
        }
        found |= d.value.split(|c: char| c.is_whitespace() || c == ',').map(|t| t.trim_matches(['"', '\''])).any(|t| names.contains(&t));
    }
    Some(found)
}

/// The elements a selector's subject may be: by its type, id or class; any element when it names none.
fn subject_of(selector: &Complex) -> Invalidation {
    keys_of(&selector.compounds[selector.compounds.len() - 1])
}

/// What a rule added, removed or changed can restyle (`Cascade::changed_since`): the elements its subject may be; when
/// its subject names no type, id or class (`.context-view .monaco-action-bar.vertical :focus`, in VS Code's menu sheet:
/// the whole page restyled at each menu), what is under the elements of the nearest compound that names one, reached
/// through descendant or child combinators only (as a descendant invalidation set of Blink's, which targets the
/// subtree of the elements an ancestor compound matches: core/css/invalidation/invalidation_set.h); every element
/// otherwise.
fn reach_of_rule(selector: &Complex) -> Invalidation {
    let subject = subject_of(selector);
    if !subject.all {
        // Named by its type alone: the elements of that type under the nearest ancestor a compound names
        // (`Invalidation::scoped`), not every one of the page.
        if subject.ids.is_empty()
            && subject.classes.is_empty()
            && !subject.root
            && let Some(ancestor) = named_ancestor(selector, selector.compounds.len() - 1)
        {
            let mut out = Invalidation::default();
            out.scoped.at(&ancestor).add(&subject);
            return out;
        }
        return subject;
    }
    for c in (0..selector.compounds.len() - 1).rev() {
        if !matches!(selector.combinators[c], b' ' | b'>') {
            break;
        }
        let keys = keys_of(&selector.compounds[c]);
        if !keys.all {
            return Invalidation { under_tags: keys.tags, under_ids: keys.ids, under_classes: keys.classes, ..Default::default() };
        }
    }
    subject
}

/// What compound `i` of an entry's selector adds to the positional reach (`Cascade::positional_reach`): Break when it
/// reaches every element and subtree (a selector list with a combinator), nothing more to add.
fn add_positional(p: &mut Positional, entry: &Entry, i: usize) -> ControlFlow<()> {
    let s = &entry.selector;
    let n = s.compounds.len();
    let (positional, unbounded) = positional_of(&s.compounds[i]);
    if unbounded {
        if std::env::var_os("LF_TRACE_POSITIONAL").is_some() {
            eprintln!("positional: every subtree (a selector list with a combinator) from {}", entry.source());
        }
        p.element.all = true;
        p.subtree.all = true;
        return ControlFlow::Break(());
    }
    let after_sibling = i > 0 && matches!(s.combinators[i - 1], b'+' | b'~');
    if !positional && !after_sibling {
        return ControlFlow::Continue(());
    }
    let keys = keys_of(&s.compounds[i]);
    let subject = i == n - 1;
    let under = !subject && s.combinators[i..].iter().all(|c| matches!(c, b' ' | b'>'));
    if !subject && !under {
        // (A sibling combinator after it: the sibling it reaches is the compound past that combinator, itself taken by
        // its own turn of the loop.)
        return ControlFlow::Continue(());
    }
    // Naming nothing: the compound of the children's parent may name what that parent is.
    if keys.all
        && let Some(parent) = parent_keys(s, i)
    {
        if subject { p.children_of.add(&parent) } else { p.subtrees_of.add(&parent) }
        return ControlFlow::Continue(());
    }
    // Under a compound that names what it is: only the elements with such an ancestor. (A compound before a descendant
    // or child combinator is an ancestor of every element the compounds after it match: of the next one's, and of that
    // one's siblings and what is under them.)
    if let Some(ancestor) = named_ancestor(s, i) {
        let reach = p.scoped.at(&ancestor);
        if subject { reach.0.add(&keys) } else { reach.1.add(&keys) }
        return ControlFlow::Continue(());
    }
    // LF_TRACE_POSITIONAL=1: the rules that reach every child (or subtree) of any element.
    if keys.all && std::env::var_os("LF_TRACE_POSITIONAL").is_some() {
        eprintln!("positional: every {} from {}", if subject { "child" } else { "subtree" }, entry.source());
    }
    // LF_TRACE_POSITIONAL=1: the rules that reach the subtree of every element of a type.
    if !subject && !keys.tags.is_empty() && std::env::var_os("LF_TRACE_POSITIONAL").is_some() {
        eprintln!("positional: the subtrees of {:?} from {}", keys.tags, entry.source());
    }
    if subject { p.element.add(&keys) } else { p.subtree.add(&keys) }
    ControlFlow::Continue(())
}

/// The keys of the compound of the children's parent for compound `i` (past the sibling combinators on its left, the
/// one before a child combinator), when it names what that parent is.
fn parent_keys(s: &Complex, i: usize) -> Option<Invalidation> {
    let mut j = i;
    while j > 0 && matches!(s.combinators[j - 1], b'+' | b'~') {
        j -= 1;
    }
    if j > 0 && s.combinators[j - 1] == b'>' {
        let parent = keys_of(&s.compounds[j - 1]);
        if !parent.all {
            return Some(parent);
        }
    }
    None
}

/// An element's `style` attribute's declarations, added to what the cascade sorts (`precedence`).
fn push_inline(found: &mut Vec<Found>, declarations: Vec<Declaration>) {
    let source: Rc<str> = Rc::from("style attribute");
    for (i, declaration) in declarations.into_iter().enumerate() {
        let important = declaration.important;
        found.push(Found {
            rank: if important { 4 } else { 2 },
            layer: unlayered(),
            reverse: important,
            specificity: Specificity::default(),
            order: i32::MAX,
            index: i as i32,
            entry: u32::MAX,
            value: Cascaded { declaration: Rc::new(declaration), source: source.clone() },
        });
    }
}

/// A selector's compounds before its subject that name a state, directly or in a list (`Cascade::state_reach`): each
/// added to `found` as a selector of its own, with whether a sibling combinator follows it. True when a list in one names
/// a state on an ancestor of what it matches (`state_on_ancestor`): then any element's state may restyle anything.
fn state_ancestors_of(selector: &Complex, found: &mut Vec<(Complex, bool)>) -> bool {
    let mut unbounded = false;
    for (c, compound) in selector.compounds.iter().enumerate() {
        let nested_lists = || {
            compound.parts.iter().filter_map(|p| match p {
                Simple::Pseudo(pseudo) => pseudo.selectors.as_ref(),
                _ => None,
            })
        };
        let direct = compound.parts.iter().any(|p| matches!(p, Simple::Pseudo(pseudo) if pseudo.selectors.is_none() && selector::is_state(&pseudo.name)));
        let nested = nested_lists().any(|list| list.selectors.iter().any(selector::uses_state));
        if nested && nested_lists().any(|list| list.selectors.iter().any(state_on_ancestor)) {
            unbounded = true;
        }
        if !(direct || nested) || c == selector.compounds.len() - 1 {
            continue;
        }
        let siblings = selector.combinators[c..].iter().any(|&k| k != b' ' && k != b'>');
        found.push((Complex { compounds: Box::new([compound.clone()]), combinators: Box::new([]), specificity: Specificity::default() }, siblings));
    }
    unbounded
}

/// What a change of `element`'s state can restyle (its next siblings and what is under them, what is under it): the
/// state compounds (`state_ancestors_of`) it matches with the element in every state, and in none, either side of the
/// change.
fn state_reach_of(dom: &Dom, element: ElementId, ancestors: &[(Complex, bool)]) -> (bool, bool) {
    let mut reach = (false, false);
    let saved = selector::state();
    for in_state in [true, false] {
        let e = in_state.then_some(element);
        selector::set_state(MatchState { focused: e, focus_visible: in_state, hovered: e, active: e, any_state: false });
        for (compound, siblings) in ancestors {
            let mut why = None;
            if selector::matches(dom, compound, element, &mut why) != Match::No {
                reach = if *siblings { (true, true) } else { (true, reach.1) };
            }
        }
    }
    selector::set_state(saved);
    reach
}

/// Whether a rule may match the element in some state (`RuleIndex::may_match`): its ancestor filter (`ancestors`, the
/// element's, found once) passed and its selector not failing. A step for the rule and for each name its filter asks
/// for, as in `Cascade::cascade`: None past the budget.
fn may_match_rule(entry: &Entry, dom: &Dom, element: ElementId, ancestors: &mut Option<Rc<selector::AncestorFilter>>) -> Option<bool> {
    if !selector::spend(1 + entry.ancestor_keys.len() as u64, &mut None) {
        return None;
    }
    if !entry.ancestor_keys.is_empty() {
        let filter = ancestors.get_or_insert_with(|| selector::ancestors_of(dom, element));
        if entry.ancestor_keys.iter().any(|&key| !filter.may_contain(key)) {
            return Some(false);
        }
    }
    let mut why = None;
    Some(selector::matches(dom, &entry.selector, element, &mut why) != Match::No)
}

/// The nearest compound before compound `i` that names what it is and is an ancestor of the elements compound `i`
/// matches: one before a descendant or child combinator (an ancestor of the next compound's element, so of that one's
/// siblings and of what is under them).
fn named_ancestor(selector: &Complex, i: usize) -> Option<Invalidation> {
    (0..i).rev().filter(|&j| matches!(selector.combinators[j], b' ' | b'>')).map(|j| keys_of(&selector.compounds[j])).find(|k| !k.all)
}

/// The one name an element must have to match a compound, the narrowest it gives: being the root (`:root`), else an
/// id, else a class (its last), else its type; every element when it names none. (One is enough, each being needed:
/// `span.xterm-bold` is told by its class, not by being a span as every span would then be.)
fn keys_of(compound: &selector::Compound) -> Invalidation {
    let mut subject = Invalidation::default();
    let (mut tag, mut id, mut class) = (None, None, None);
    for part in compound.parts.iter() {
        match part {
            Simple::Type(n) if &**n != "*" => tag = Some(n),
            Simple::Id(n) => id = Some(n),
            Simple::Class(n) => class = Some(n),
            // (`:root { --x: … }`, a theme's colours: the root element, and what inherits from it as it changes.)
            Simple::Pseudo(p) if p.name == "root" => subject.root = true,
            _ => {}
        }
    }
    if subject.root {
    } else if let Some(n) = id {
        subject.ids.insert(n.clone());
    } else if let Some(n) = class {
        subject.classes.insert(n.clone());
    } else if let Some(n) = tag {
        subject.tags.insert(n.clone());
    }
    subject.all = subject.is_empty();
    subject
}

/// Whether two rules are the same, or alike (a style sheet parsed again): `Cascade::changed_since`'s comparison.
fn same_rule(a: &Rc<Entry>, b: &Rc<Entry>) -> bool {
    Rc::ptr_eq(a, b) || content_hash(a) == content_hash(b)
}

/// Whether a rule is in the state rules' index (`Cascade::stateful`): one the compiler knows naming a state.
fn is_stateful(entry: &Entry) -> bool {
    entry.unknown.is_none() && selector::uses_state(&entry.selector)
}

/// Whether a rule is in the conditional rules' index (`Cascade::conditional`): one the compiler knows under a condition.
fn is_conditional(entry: &Entry) -> bool {
    entry.unknown.is_none() && !entry.conditions.is_empty()
}

/// A rule's content, its place among the others aside: two rules alike (a style sheet parsed again) hash the same.
fn content_hash(entry: &Entry) -> u64 {
    if let Some(h) = entry.hashed.get() {
        return h;
    }
    let h = content_hash_of(entry);
    entry.hashed.set(Some(h));
    h
}

fn content_hash_of(entry: &Entry) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&*entry.sheet, &*entry.selectors).hash(&mut h);
    (entry.origin as u8).hash(&mut h);
    entry.layer.hash(&mut h);
    entry.conditions.hash(&mut h);
    entry.unknown.hash(&mut h);
    format!("{:?}", entry.selector.specificity).hash(&mut h);
    entry.selector.compounds.len().hash(&mut h);
    for d in entry.declarations.iter() {
        (&d.property, &d.value, d.important).hash(&mut h);
    }
    h.finish()
}

/// The ids, classes, attributes' names and pseudo-classes a compound names (`compiler::structure`'s kinds 1, 2, 3 and
/// 4), those of the selector lists inside its pseudo-classes included; `unbounded` when one of those lists has a
/// combinator or counts siblings (what it names may then be anywhere around the element). Not what `:has()`'s list
/// names: a change of it is seen from the elements `:has()` was asked of, above or before it (`Compilation::has_reach`),
/// not around it. (A pseudo-class is named for what a field's value or checkedness changes: `:checked`, a textarea's
/// `:empty`; `Compilation::restructure`.)
fn compound_features(compound: &selector::Compound, out: &mut Vec<(u8, selector::Name)>, unbounded: &mut bool) {
    for part in compound.parts.iter() {
        match part {
            Simple::Id(n) => out.push((1, n.clone())),
            Simple::Class(n) => out.push((2, n.clone())),
            Simple::Attribute(a) => out.push((3, selector::intern(&a.name.to_ascii_lowercase()))),
            Simple::Pseudo(p) if p.name == "has" => {}
            Simple::Pseudo(p) => {
                out.push((4, selector::intern(&p.name)));
                if let Some(list) = &p.selectors {
                    for complex in &list.selectors {
                        if complex.compounds.len() > 1 || p.name.starts_with("nth-") {
                            *unbounded = true;
                        }
                        for inner in complex.compounds.iter() {
                            compound_features(inner, out, unbounded);
                        }
                    }
                }
            }
            Simple::Type(_) => {}
        }
    }
}

/// The rules naming each id, class, attribute and pseudo-class (by kind, as `compound_features` gives them), each rule
/// once per name: what `Cascade::invalidation` looks up. Of the rules from `from` on (their places in `entries`).
fn invalidation_index(entries: &[Rc<Entry>], from: usize) -> [Lists; 4] {
    let mut index: [HashMap<selector::Name, Vec<u32>>; 4] = Default::default();
    let mut found = Vec::new();
    for (i, entry) in entries.iter().enumerate().skip(from) {
        if entry.unknown.is_some() {
            continue;
        }
        for compound in entry.selector.compounds.iter() {
            found.clear();
            compound_features(compound, &mut found, &mut false);
            for (kind, name) in found.drain(..) {
                let rules = index[kind as usize - 1].entry(name).or_default();
                if rules.last() != Some(&(i as u32)) {
                    rules.push(i as u32);
                }
            }
        }
    }
    index.map(Lists::new)
}

fn unlayered() -> Rc<[i32]> {
    Rc::from([i32::MAX].as_slice())
}

#[derive(Clone)]
struct Found {
    rank: i32,
    layer: Rc<[i32]>,
    reverse: bool,
    specificity: Specificity,
    order: i32,
    index: i32,
    /// The rule's place in `entries` (`u32::MAX`: the style attribute's): what `matched_rules` keeps.
    entry: u32,
    value: Cascaded,
}

fn precedence(a: &Found, b: &Found) -> Ordering {
    let c = a.rank.cmp(&b.rank);
    if c != Ordering::Equal {
        return c;
    }
    let c = compare_layers(&a.layer, &b.layer);
    if c != Ordering::Equal {
        return if a.reverse { c.reverse() } else { c };
    }
    a.specificity.cmp(&b.specificity).then(a.order.cmp(&b.order)).then(a.index.cmp(&b.index))
}

/// An element's declarations sorted (`precedence`) with `revert`, `revert-layer` and the `all` shorthand resolved
/// (CSS Cascade 5 §3.2, §7.3, §7.4), what `Computed` reads.
///
/// A property's `revert-layer` rolls its cascade back to the layers under its own: it is dropped, and with it each
/// declaration of that property it outranks in the same origin, importance and layer. `revert` rolls back to the
/// origin under its own: each it outranks in the same origin goes. Both of the `all` shorthand do so for every property
/// but `direction`, `unicode-bidi` and the custom ones; its other values (`initial`, `inherit`, `unset`) stand for
/// each property declared for the element and the inherited ones, at its place. What is left falls to the lower
/// declarations, which come first (Kassina's `all: revert-layer` under `[data-kx]` in its `lf-page` layer: a div a
/// block again, the browser's, not the layer's flex).
fn resolved(found: Vec<Found>) -> Vec<Cascaded> {
    let wide = |f: &Found| {
        let v = f.value.declaration.value.trim();
        WIDE.iter().find(|w| v.eq_ignore_ascii_case(w)).copied()
    };
    if !found.iter().any(|f| matches!(wide(f), Some("revert" | "revert-layer")) || f.value.declaration.property.eq_ignore_ascii_case("all")) {
        return found.into_iter().map(|f| f.value).collect();
    }
    let n = found.len();
    let mut keep = vec![true; n];
    for i in (0..n).rev() {
        let kind = wide(&found[i]);
        if !keep[i] || !matches!(kind, Some("revert" | "revert-layer")) {
            continue;
        }
        keep[i] = false;
        let property = found[i].value.declaration.property.to_ascii_lowercase();
        let user_agent = |f: &Found| f.rank == 0 || f.rank == 5;
        for j in 0..i {
            let same = if kind == Some("revert-layer") {
                found[j].rank == found[i].rank && compare_layers(&found[j].layer, &found[i].layer) == Ordering::Equal
            } else {
                user_agent(&found[j]) == user_agent(&found[i])
            };
            if same && keep[j] && rolled_back(&property, &found[j].value.declaration.property) {
                keep[j] = false;
            }
        }
    }
    let mut out = Vec::with_capacity(n);
    for (i, f) in found.iter().enumerate() {
        if !keep[i] {
            continue;
        }
        let d = &f.value.declaration;
        let Some(kind @ ("initial" | "inherit" | "unset")) = (d.property.eq_ignore_ascii_case("all")).then(|| wide(f)).flatten() else {
            out.push(f.value.clone());
            continue;
        };
        // `all` with any other keyword: that keyword for each property the element declares and the inherited ones.
        let mut names: Vec<String> = crate::compiler::INHERITED.iter().chain(ALSO_INHERITED).map(|p| p.to_string()).collect();
        for g in &found {
            let p = g.value.declaration.property.to_ascii_lowercase();
            if !names.contains(&p) {
                names.push(p);
            }
        }
        for p in names {
            if rolled_back("all", &p) {
                out.push(Cascaded { declaration: Rc::new(Declaration { property: p, value: kind.to_string(), important: d.important }), source: f.value.source.clone() });
            }
        }
    }
    out
}

/// The CSS-wide keywords as `resolved` reads them.
const WIDE: &[&str] = &["revert-layer", "revert", "initial", "inherit", "unset"];

/// Inherited properties the compiler's list leaves to their own code: `all: initial` sets them too.
const ALSO_INHERITED: &[&str] = &["color", "visibility", "cursor", "font-variant", "text-shadow", "list-style-type", "list-style-position", "quotes"];

/// Whether a declaration of `other` is rolled back by `revert` or `revert-layer` on `property`: the same one, or one of
/// its longhands (`margin` takes `margin-top` with it); `all` takes every one but `direction`, `unicode-bidi`, the
/// custom ones and itself.
fn rolled_back(property: &str, other: &str) -> bool {
    let other = other.to_ascii_lowercase();
    if property == "all" {
        return !matches!(other.as_str(), "direction" | "unicode-bidi" | "all") && !other.starts_with("--");
    }
    other == property || other.strip_prefix(property).is_some_and(|rest| rest.starts_with('-'))
}

fn compare_layers(a: &[i32], b: &[i32]) -> Ordering {
    for i in 0..a.len().min(b.len()) {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    a.len().cmp(&b.len())
}

impl Cascade {
    pub fn new(media: Media, load: Option<Loader>) -> Cascade {
        Cascade {
            containers: HashMap::new(),
            query_box: std::cell::Cell::new(None),
            container_rules: false,
            conditions: Rc::from(Vec::new()),
            index: None,
            holds: HashMap::new(),
            viewport: media,
            load,
            entries: Vec::new(),
            layer_ids: HashMap::new(),
            layer_paths: vec![(Rc::from(Vec::new()), 0)],
            layer_journal: Vec::new(),
            unsupported_journal: Vec::new(),
            keyframes_journal: Vec::new(),
            anonymous: 0,
            order: 0,
            stateful: None,
            conditional: None,
            all_conditions: None,
            state_ancestors: None,
            state_reach_unbounded: false,
            state_reach: HashMap::new(),
            matched_rules: HashMap::new(),
            invalidation_index: None,
            invalidation_cache: Default::default(),
            subject_cache: Default::default(),
            positional: None,
            unsupported: HashSet::new(),
            warnings: Vec::new(),
            keyframes: HashMap::new(),
            registered: HashMap::new(),
            starting: Vec::new(),
            counter_styles: Vec::new(),
            font_faces: Vec::new(),
        }
    }

    /// Adds the stylesheets `inputs` in order (`add` for each), to a cascade that has none yet. With a seed, the ones
    /// the seed's last compilation added the same, in the same order from the first, are not parsed again: their rules
    /// are the seed's (shared), and the seed keeps this cascade's for the next compilation.
    pub fn add_all(&mut self, inputs: Vec<SheetInput>, seed: Option<&RefCell<CascadeSeed>>) {
        let Some(seed) = seed else {
            for i in &inputs {
                self.add(&i.css, i.origin, &i.source, i.media.as_deref(), None);
            }
            return;
        };
        let mut seed = seed.borrow_mut();
        let common = seed.inputs.iter().zip(&inputs).take_while(|(a, b)| a == b).count();
        if common > 0 {
            let at = &seed.states[common - 1];
            self.entries = seed.entries[..at.entries].to_vec();
            for (parent, segment) in Gathered::all(&at.layers) {
                self.add_layer(parent, segment);
            }
            self.anonymous = at.anonymous;
            self.order = at.order;
            self.unsupported_journal = Gathered::all(&at.unsupported);
            self.unsupported = self.unsupported_journal.iter().cloned().collect();
            // Their @keyframes, the last of a name winning, as when they were added (else they would seem removed, and
            // the elements their animations move restyled without them).
            self.keyframes_journal = Gathered::all(&at.keyframes);
            self.keyframes = self.keyframes_journal.iter().cloned().collect();
            self.warnings = Gathered::all(&at.warnings);
            // The faces of the stylesheets it shares, as when they were added (else the fonts would seem to change).
            self.font_faces = seed.font_faces[..at.font_faces].to_vec();
            // Their @property, @starting-style and @counter-style rules too.
            self.registered = (*at.registered).clone();
            self.starting = (*at.starting).clone();
            self.counter_styles = (*at.counter_styles).clone();
            if common == inputs.len() && common == seed.inputs.len() {
                (self.index, self.stateful, self.conditional) = (seed.index.clone(), seed.stateful.clone(), seed.conditional.clone());
            }
            seed.reused += 1;
        }
        let mut states = seed.states[..common].to_vec();
        // (What each stylesheet adds to the warnings, the unsupported features and the layers, linked to what was before
        // it: the journals' ends, no walk of what is there.)
        let (mut warned, mut unsupported, mut layers, mut held) = match states.last() {
            Some(at) => (at.warnings.clone(), at.unsupported.clone(), at.layers.clone(), at.held),
            None => (None, None, None, 0),
        };
        // (And what each adds to the @keyframes, the same way.)
        let mut keyframes = states.last().and_then(|at| at.keyframes.clone());
        for i in &inputs[common..] {
            let (warnings_before, unsupported_before, layers_before) = (self.warnings.len(), self.unsupported_journal.len(), self.layer_journal.len());
            let keyframes_before = self.keyframes_journal.len();
            self.add(&i.css, i.origin, &i.source, i.media.as_deref(), None);
            let new_warnings = self.warnings.get(warnings_before..).map_or_else(|| self.warnings.clone(), <[String]>::to_vec);
            let new_unsupported = self.unsupported_journal[unsupported_before..].to_vec();
            let new_layers = self.layer_journal[layers_before..].to_vec();
            held += new_warnings.len() + new_unsupported.len() + new_layers.len();
            warned = Gathered::after(&warned, new_warnings);
            unsupported = Gathered::after(&unsupported, new_unsupported);
            layers = Gathered::after(&layers, new_layers);
            keyframes = Gathered::after(&keyframes, self.keyframes_journal[keyframes_before..].to_vec());
            let before = states.last();
            let registered = match before {
                Some(b) if *b.registered == self.registered => b.registered.clone(),
                _ => Rc::new(self.registered.clone()),
            };
            // (@starting-style rules are only added to.)
            let starting = match before {
                Some(b) if b.starting.len() == self.starting.len() => b.starting.clone(),
                _ => Rc::new(self.starting.clone()),
            };
            let counter_styles = match before {
                Some(b) if *b.counter_styles == self.counter_styles => b.counter_styles.clone(),
                _ => Rc::new(self.counter_styles.clone()),
            };
            states.push(Rc::new(SheetState {
                entries: self.entries.len(),
                layers: layers.clone(),
                anonymous: self.anonymous,
                order: self.order,
                unsupported: unsupported.clone(),
                warnings: warned.clone(),
                keyframes: keyframes.clone(),
                font_faces: self.font_faces.len(),
                registered,
                starting,
                counter_styles,
                held,
            }));
        }
        if common < inputs.len() || common < seed.inputs.len() {
            (seed.index, seed.stateful, seed.conditional) = (None, None, None);
        }
        // Past the budget the seed keeps nothing (the next compilation parses the page's stylesheets again).
        if held > SEED_HELD_AT_MOST {
            if std::env::var_os("LF_TRACE_SHEETS").is_some() {
                eprintln!("trace: sheets: the cascade's seed keeps nothing: {held} layers, warnings and unsupported features (at most {SEED_HELD_AT_MOST})");
            }
            (seed.inputs, seed.states, seed.entries, seed.font_faces) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            (seed.index, seed.stateful, seed.conditional) = (None, None, None);
            seed.dropped = Some("the page's stylesheets declare more layers, warnings and unsupported features than a seed keeps");
            return;
        }
        seed.inputs = inputs;
        seed.states = states;
        seed.entries = self.entries.clone();
        seed.font_faces = self.font_faces.clone();
    }

    /// Gives the seed this cascade's rule indexes (built while the page was compiled), for the next compilation that
    /// adds the same stylesheets.
    pub fn keep_indexes(&self, seed: &RefCell<CascadeSeed>) {
        let mut seed = seed.borrow_mut();
        if seed.entries.len() == self.entries.len() && seed.entries.iter().zip(&self.entries).all(|(a, b)| Rc::ptr_eq(a, b)) {
            (seed.index, seed.stateful, seed.conditional) = (self.index.clone(), self.stateful.clone(), self.conditional.clone());
        }
    }

    /// The viewport media queries are answered for.
    pub fn media(&self) -> Media {
        self.viewport
    }

    pub fn set_media(&mut self, value: Media) {
        if value == self.viewport {
            return;
        }
        self.viewport = value;
        self.holds.clear();
        self.matched_rules.clear();
    }

    /// Whether every media query list of `lists` holds for the viewport (one that cannot be answered does).
    pub fn holds(&mut self, lists: &[String]) -> bool {
        for list in lists {
            // An @container rule's: answered per element (`container_holds`).
            if list.starts_with(CONTAINER_MARK) {
                continue;
            }
            let value = match self.holds.get(list) {
                Some(&v) => v,
                None => {
                    let v = self.evaluate(list) != Some(false);
                    self.holds.insert(list.clone(), v);
                    v
                }
            };
            if !value {
                return false;
            }
        }
        true
    }

    fn with_condition(&mut self, list: Option<&str>, flatten: impl FnOnce(&mut Cascade)) {
        let Some(list) = list else {
            flatten(self);
            return;
        };
        let outer = self.conditions.clone();
        let mut inner: Vec<String> = outer.to_vec();
        inner.push(list.to_string());
        self.conditions = Rc::from(inner);
        flatten(self);
        self.conditions = outer;
    }

    /// Adds a stylesheet; its media list and layer, as a `<link media>` or an `@import` gives them.
    pub fn add(&mut self, css: &str, origin: Origin, source: &str, media_list: Option<&str>, layer: Option<&str>) {
        let sheet = css_parser::parse_stylesheet(css);
        let mut key = unlayered();
        let mut prefix = None;
        if let Some(layer) = layer {
            let p = if layer.is_empty() {
                let p = format!("\0anonymous{}", self.anonymous);
                self.anonymous += 1;
                p
            } else {
                layer.to_string()
            };
            // A layer named too deep: the sheet is not added (an @import whose layer() is invalid).
            let Some(path) = self.register(&p) else { return };
            key = direct_rules(&path);
            prefix = Some(p);
        }
        let source: Rc<str> = Rc::from(source);
        self.with_condition(media_list, |c| c.flatten(&sheet.rules, origin, &source, &key, prefix.as_deref(), None));
    }

    fn flatten(&mut self, rules: &[Rule], origin: Origin, source: &Rc<str>, layer: &Rc<[i32]>, layer_name: Option<&str>, unknown: Option<&str>) {
        for rule in rules {
            match rule {
                Rule::Style { selectors, declarations } => self.add_style_rule(selectors, declarations, origin, source, layer, unknown),
                Rule::Block { name, prelude, rules } if name == "media" => {
                    if self.evaluate(prelude).is_none() {
                        let why = unknown.map(str::to_string).unwrap_or_else(|| format!("@media {prelude}"));
                        self.flatten(rules, origin, source, layer, layer_name, Some(&why));
                    } else {
                        self.with_condition(Some(prelude), |c| c.flatten(rules, origin, source, layer, layer_name, unknown));
                    }
                }
                Rule::Block { name, prelude, rules } if name == "supports" => {
                    if supports(prelude) {
                        self.flatten(rules, origin, source, layer, layer_name, unknown);
                    }
                }
                Rule::Block { name, prelude, rules } if name == "layer" => {
                    let full = self.block_layer_name(prelude, layer_name);
                    // A layer named too deep: the block is dropped, its rules with it.
                    let Some(path) = self.register(&full) else { continue };
                    self.flatten(rules, origin, source, &direct_rules(&path), Some(&full), unknown);
                }
                Rule::Block { name, prelude, rules } if name == "container" => {
                    // CSS Conditional 5 §3: `[<name>]? <condition>`, answered per element against its nearest
                    // container of that name (`container_holds`).
                    let prelude = prelude.trim();
                    let (container, query) = match prelude.split_once(|ch: char| ch.is_whitespace() || ch == '(') {
                        _ if prelude.starts_with('(') || prelude.starts_with("not") => ("", prelude),
                        Some((n, _)) => (n, prelude[n.len()..].trim()),
                        None => (prelude, ""),
                    };
                    self.container_rules = true;
                    let condition = format!("{CONTAINER_MARK}{container}{CONTAINER_MARK}{}", query.lower_invariant());
                    self.with_condition(Some(&condition), |c| c.flatten(rules, origin, source, layer, layer_name, unknown));
                }
                Rule::Block { name, rules, .. } if name == "starting-style" => self.add_starting(rules),
                Rule::Block { name, rules, .. } if name == "scope" => {
                    let why = unknown.map(str::to_string).unwrap_or_else(|| format!("@{name}"));
                    self.flatten(rules, origin, source, layer, layer_name, Some(&why));
                }
                Rule::Block { name, prelude, rules } if name == "keyframes" || name == "-webkit-keyframes" => self.add_keyframes(prelude, rules),
                Rule::Block { .. } => {}
                Rule::At { name, prelude } if name == "layer" => {
                    for n in prelude.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                        let full = match layer_name {
                            None => n.to_string(),
                            Some(l) => format!("{l}.{n}"),
                        };
                        self.register(&full);
                    }
                }
                Rule::At { name, prelude } if name == "import" => self.import(prelude, origin, layer_name),
                Rule::Property { name, descriptors } => {
                    let pairs: Vec<(String, String)> = descriptors.iter().map(|d| (d.property.to_ascii_lowercase(), d.value.clone())).collect();
                    if let Some((name, registered)) = crate::registered::register(name, &pairs) {
                        self.registered.insert(name, Rc::new(registered));
                    }
                }
                Rule::At { .. } => {}
                Rule::FontFace { declarations } => self.font_face(declarations),
                Rule::CounterStyle { name, descriptors } => self.add_counter_style(name, descriptors),
            }
        }
    }

    /// An @layer block's full name: its own (an anonymous one numbered) after its parent layer's.
    fn block_layer_name(&mut self, prelude: &str, layer_name: Option<&str>) -> String {
        let n = if prelude.is_empty() {
            let n = format!("\0anonymous{}", self.anonymous);
            self.anonymous += 1;
            n
        } else {
            prelude.trim().to_string()
        };
        match layer_name {
            None => n,
            Some(l) => format!("{l}.{n}"),
        }
    }

    /// An @keyframes rule: the last of a name wins (CSS Animations 1 §4); its keyframes are read per element. Noted in
    /// the journal too (what a seed's states keep).
    fn add_keyframes(&mut self, prelude: &str, rules: &[Rule]) {
        let frames: Vec<(String, Vec<Declaration>)> = rules
            .iter()
            .filter_map(|r| match r {
                Rule::Style { selectors, declarations } => Some((selectors.clone(), declarations.clone())),
                _ => None,
            })
            .collect();
        let name = prelude.trim().trim_matches(['"', '\'']).to_string();
        self.keyframes_journal.push((name.clone(), frames.clone()));
        self.keyframes.insert(name, frames);
    }

    /// An @counter-style rule of a name of its own (CSS Counter Styles 3 §3): not none, not a CSS-wide keyword, not
    /// decimal or disc. The last of a name wins.
    fn add_counter_style(&mut self, name: &str, descriptors: &[Declaration]) {
        let name = name.trim();
        let lower = crate::compiler::lower_invariant(name);
        if name.is_empty()
            || name.contains(' ')
            || matches!(lower.as_str(), "none" | "decimal" | "disc" | "initial" | "inherit" | "unset" | "default" | "revert" | "revert-layer")
        {
            return;
        }
        match self.counter_styles.iter_mut().find(|(key, _)| key == name) {
            Some(entry) => entry.1 = descriptors.to_vec(),
            None => self.counter_styles.push((name.to_string(), descriptors.to_vec())),
        }
    }

    /// An @font-face rule: its family, weight and style named as the platform's faces are, and its first TrueType,
    /// OpenType, WOFF 1.0 or WOFF 2.0 source, its CSS escapes read (VS Code's `CSS.escape`d `file\:\/\/\/…`): a WOFF
    /// is decoded to its sfnt when the site's faces are registered (`woff::font_file`).
    fn font_face(&mut self, declarations: &[crate::css_parser::Declaration]) {
        let value = |name: &str| declarations.iter().rev().find(|d| d.property == name).map(|d| d.value.trim().to_string());
        let Some(family) = value("font-family") else { return };
        let family = crate::compiler::lower_invariant(family.trim_matches(['"', '\'']).trim());
        let Some(src) = value("src") else { return };
        let one = |w: &str| match w {
            "bold" | "bolder" => 700,
            "normal" | "lighter" => 400,
            n => n.parse::<f64>().map_or(400, |v| v.round() as i32),
        };
        // One weight, or a variable font's range (`font-weight: 100 900`, CSS Fonts 4 §4.4).
        let weights: Vec<i32> = value("font-weight").map(|w| w.split_whitespace().take(2).map(one).collect()).unwrap_or_default();
        let range = match weights[..] {
            [a, b] => (a.min(b), a.max(b)),
            [a] => (a, a),
            _ => (400, 400),
        };
        let weight = range.0;
        let italic = value("font-style").is_some_and(|s| s.starts_with("italic") || s.starts_with("oblique"));
        // Every source of a format the host reads, in order: the first that loads is the face's (as a browser falls
        // back to the next source when one fails).
        let mut files = Vec::new();
        for part in src.split(',') {
            let part = part.trim();
            let Some(open) = part.find("url(") else { continue };
            let Some(close) = part[open..].find(')') else { continue };
            let address = css_unescape(part[open + 4..open + close].trim().trim_matches(['"', '\'']));
            let format = part.to_ascii_lowercase();
            let lower = address.to_ascii_lowercase();
            let path = lower.split(['?', '#']).next().unwrap_or("");
            // Its format() by its exact name: truetype, opentype, woff (WOFF 1.0) or woff2 (WOFF 2.0), their -variations
            // too; embedded-opentype (an .eot, which only names "opentype" inside it) and svg are not read. Without
            // format(), by its file's extension: .ttf, .otf, .woff or .woff2 (the C# host's CssCascade).
            let named = format.find("format(").map(|at| {
                let rest = &format[at + 7..];
                rest[..rest.find(')').unwrap_or(rest.len())].trim().trim_matches(['"', '\'']).trim().to_string()
            });
            let readable = match &named {
                Some(name) => matches!(
                    name.as_str(),
                    "truetype" | "opentype" | "truetype-variations" | "opentype-variations" | "woff" | "woff-variations" | "woff2"
                        | "woff2-variations"
                ),
                None => path.ends_with(".ttf") || path.ends_with(".otf") || path.ends_with(".woff") || path.ends_with(".woff2"),
            };
            if readable {
                files.push(address);
            }
        }
        if files.is_empty() {
            return;
        }
        let face = format!("{family}{}{}", if weight >= 600 { " bold" } else { "" }, if italic { " italic" } else { "" });
        // Its unicode-range: the characters it is used for (Google Fonts' families come as one rule per subset, the
        // latin one last of seven); one that does not read is dropped, as a browser drops an invalid descriptor.
        let ranges = value("unicode-range").and_then(|r| unicode_range(&r)).unwrap_or_default();
        if !self.font_faces.iter().any(|r| r.face == face && r.ranges == ranges && r.weight == range) {
            self.font_faces.push(FontFaceRule { face, family, italic, weight: range, sources: files, ranges });
        }
    }

    fn add_style_rule(&mut self, selectors: &str, declarations: &[Declaration], origin: Origin, source: &Rc<str>, layer: &Rc<[i32]>, unknown: Option<&str>) {
        let list = match selector::parse(selectors, false) {
            Ok(list) => list,
            Err(selector::ParseError::Unsupported(u)) => {
                self.note_unsupported(format!("{u} ({selectors})"));
                return;
            }
            Err(selector::ParseError::Invalid(i)) => {
                self.warnings.push(format!("rule dropped, {i}: {selectors}"));
                return;
            }
        };
        let at = self.order;
        self.order += 1;
        let declarations: Rc<Vec<Rc<Declaration>>> = Rc::new(declarations.iter().cloned().map(Rc::new).collect());
        let entry_selectors: Rc<str> = Rc::from(selectors);
        for selector in list.selectors {
            self.entries.push(Rc::new(Entry {
                ancestor_keys: selector::ancestor_keys(&selector),
                selector,
                declarations: declarations.clone(),
                origin,
                layer: layer.clone(),
                order: at,
                unknown: unknown.map(Box::from),
                sheet: source.clone(),
                selectors: entry_selectors.clone(),
                conditions: self.conditions.clone(),
                hashed: std::cell::Cell::new(None),
            }));
        }
        self.index = None;
        self.stateful = None;
        self.conditional = None;
        self.all_conditions = None;
        self.invalidation_index = None;
        self.invalidation_cache = Default::default();
        self.subject_cache = Default::default();
        self.positional = None;
        self.matched_rules.clear();
    }

    fn import(&mut self, prelude: &str, origin: Origin, layer_name: Option<&str>) {
        let Some((url, end)) = import_prelude(prelude) else {
            self.warnings.push(format!("@import dropped: {prelude}"));
            return;
        };
        let mut rest = prelude[end..].trim().to_string();
        let mut layer: Option<String> = None;
        if let Some((at, len, name)) = import_layer(&rest) {
            let name = name.map(|n| n.trim().to_string()).unwrap_or_default();
            layer = Some(match layer_name {
                None => name,
                Some(l) if name.is_empty() => l.to_string(),
                Some(l) => format!("{l}.{name}"),
            });
            rest = format!("{}{}", &rest[..at], &rest[at + len..]).trim().to_string();
        }
        if let Some((at, len, condition)) = import_supports(&rest) {
            if !supports(&format!("({condition})")) {
                return;
            }
            rest = format!("{}{}", &rest[..at], &rest[at + len..]).trim().to_string();
        }
        let css = self.load.as_ref().and_then(|load| load(&url));
        let Some(css) = css else {
            self.note_unsupported(format!("a stylesheet the compiler cannot load ({url})"));
            return;
        };
        let media = if rest.is_empty() { None } else { Some(rest.as_str()) };
        self.add(&css, origin, &url, media, layer.as_deref());
    }

    /// The declarations that apply to `element`, lowest precedence first; rules targeting a pseudo-element of the
    /// element go to `pseudo`, lowest precedence first too.
    pub fn cascade(&mut self, dom: &Dom, element: ElementId, inline_style: Option<&str>, pseudo: &mut Vec<(String, Cascaded)>) -> Vec<Cascaded> {
        let cur_state = selector::state();
        // An inspector's edits (`set_edits`): applied, and nothing cached while they are set.
        let edits = inspect::edits();
        if !cur_state.any_state
            && edits.is_none()
            && let Some((st, cached_found, cached_pseudo)) = self.matched_rules.get(&element)
            && *st == cur_state
            // (Every rule it names still there: the rules only grow, and clear the cache when they do.)
            && cached_found.iter().all(|&(at, i)| self.entries.get(at as usize).is_some_and(|e| (i as usize) < e.declarations.len()))
        {
            return self.cached_cascade(cached_found, cached_pseudo, inline_style, pseudo);
        }
        let mut found: Vec<Found> = Vec::new();
        let mut generated: Vec<(String, Found)> = Vec::new();
        let mut exhausted = false;
        if self.index.is_none() {
            let started = std::time::Instant::now();
            self.index = Some(Rc::new(RuleIndex::new(&self.entries, (0..self.entries.len()).collect())));
            add_index_ms(started);
        }
        let candidates = self.index.as_ref().unwrap().candidates(dom, element);
        // The ancestor filter: the element's ancestors' keys once, each rule needing one they lack passed over.
        let mut ancestors = None;
        for candidate in candidates {
            // Each rule tried is a step of the matching's budget, and each name its ancestor filter asks for, whether the
            // filters pass it over or not (the audit of 2026-11-25, N-3): past it the page is refused, and nothing more is
            // tried.
            let keys = &self.entries[candidate].ancestor_keys;
            if !selector::spend(1 + keys.len() as u64, &mut None) {
                exhausted = true;
                break;
            }
            if !self.may_apply(dom, element, candidate, &mut ancestors) {
                continue;
            }
            let entry = &self.entries[candidate];
            let mut why = None;
            let m = selector::matches(dom, &entry.selector, element, &mut why);
            if m == Match::No {
                continue;
            }
            if m == Match::Unknown || entry.unknown.is_some() {
                let reason = why.or_else(|| entry.unknown.as_deref().map(str::to_string)).unwrap_or_default();
                let text = format!("{reason} ({})", entry.source());
                self.note_unsupported(text);
                continue;
            }
            let edited = edits.as_deref().map(|t| inspect::applied(&entry.declarations, Some(t), entry.order, &entry.selectors, &entry.sheet));
            entry.push_found(candidate, edited.as_deref(), &mut found, &mut generated);
        }
        generated.sort_by(|a, b| precedence(&a.1, &b.1));
        let pseudo_sorted: Vec<(String, Cascaded)> = generated.into_iter().map(|(n, f)| (n, f.value)).collect();
        if !exhausted && !cur_state.any_state && edits.is_none() {
            found.sort_by(precedence);
            let sheet_found: Rc<[(u32, u32)]> = found.iter().map(|f| (f.entry, f.index as u32)).collect();
            let sheet_pseudo: Rc<[(String, Cascaded)]> = pseudo_sorted.clone().into();
            self.matched_rules.insert(element, (cur_state, sheet_found, sheet_pseudo));
        }
        if let Some(inline) = inline_style {
            push_inline(&mut found, css_parser::parse_declarations(inline));
        }
        found.sort_by(precedence);
        pseudo.extend(pseudo_sorted);
        resolved(found)
    }

    /// The cascade from the rules the element matched before in the same state (`matched_rules`), its inline style's
    /// declarations added; nothing past the matching's budget.
    fn cached_cascade(&self, cached_found: &[(u32, u32)], cached_pseudo: &[(String, Cascaded)], inline_style: Option<&str>, pseudo: &mut Vec<(String, Cascaded)>) -> Vec<Cascaded> {
        if !selector::spend(1, &mut None) {
            return Vec::new();
        }
        pseudo.extend(cached_pseudo.iter().cloned());
        let entries = &self.entries;
        let cached = cached_found.iter().map(|&(at, index)| {
            let entry = &entries[at as usize];
            entry.found(at as usize, index as usize, &entry.declarations[index as usize])
        });
        let Some(inline) = inline_style else {
            return resolved(cached.collect());
        };
        let decls = css_parser::parse_declarations(inline);
        if decls.is_empty() {
            return resolved(cached.collect());
        }
        let mut found: Vec<Found> = Vec::with_capacity(cached_found.len() + decls.len());
        found.extend(cached);
        push_inline(&mut found, decls);
        found.sort_by(precedence);
        resolved(found)
    }

    /// Whether rule `candidate` may apply to the element before its selector is matched: the ancestor filter (the
    /// element's ancestors' keys, `ancestors`, found once) holds every key it needs, its conditions hold, and it is not
    /// the browser's stylesheet's on a foreign element (that styles HTML, SVG and MathML elements, not an XML page's
    /// others).
    fn may_apply(&mut self, dom: &Dom, element: ElementId, candidate: usize, ancestors: &mut Option<Rc<selector::AncestorFilter>>) -> bool {
        let keys = &self.entries[candidate].ancestor_keys;
        if !keys.is_empty() {
            let filter = ancestors.get_or_insert_with(|| selector::ancestors_of(dom, element));
            if keys.iter().any(|&key| !filter.may_contain(key)) {
                return false;
            }
        }
        let conditions = self.entries[candidate].conditions.clone();
        if !conditions.is_empty() && (!self.holds(&conditions) || !self.container_holds(dom, element, &conditions)) {
            return false;
        }
        !(self.entries[candidate].origin == Origin::UserAgent && dom[element].is_foreign())
    }

    // Layers: each named layer gets a path of indices (its parent's, then its rank among its siblings); a layer's
    // own rules come after its sublayers; rules outside any layer come last.

    /// A layer's path, each layer it is in (each prefix of `a.b.c`) registered before it, from the outermost; None for a
    /// name of more than `MAX_LAYER_SEGMENTS` segments, with an empty one (`a..b`: no layer name, as Edge drops its rule)
    /// or with white space in it (`a. b`, `a .b`: Blink's ConsumeCascadeLayerName wants an identifier right after each dot;
    /// the audit's counter-check of 2026-11-25), whose rule is then dropped. Each layer is found by its parent's id and its
    /// segment (`layer_ids`).
    fn register(&mut self, name: &str) -> Option<Rc<[i32]>> {
        if name.split('.').count() > MAX_LAYER_SEGMENTS || name.split('.').any(str::is_empty) || name.chars().any(char::is_whitespace) {
            return None;
        }
        let mut id = 0u32;
        for segment in name.split('.') {
            id = match self.layer_ids.get(&(id, segment.to_string())) {
                Some(&known) => known,
                None => self.add_layer(id, segment.to_string()),
            };
        }
        Some(self.layer_paths[id as usize].0.clone())
    }

    /// A new layer under `parent` (its id), named `segment` there: its id. Journalled, for a seed's states (`add_all`
    /// makes the tables again from the journal, in the same order).
    fn add_layer(&mut self, parent: u32, segment: String) -> u32 {
        let above = &mut self.layer_paths[parent as usize];
        let index = above.1;
        above.1 += 1;
        let path: Rc<[i32]> = above.0.iter().copied().chain(std::iter::once(index)).collect();
        let new = self.layer_paths.len() as u32;
        self.layer_paths.push((path, 0));
        self.layer_ids.insert((parent, segment.clone()), new);
        self.layer_journal.push((parent, segment));
        new
    }

    /// An unsupported feature met: noted once, in order (`unsupported_journal`).
    fn note_unsupported(&mut self, feature: String) {
        if !self.unsupported.contains(&feature) {
            self.unsupported_journal.push(feature.clone());
            self.unsupported.insert(feature);
        }
    }

    // Media queries (Media Queries level 4, the parts a static screen answers): true, false, or None when unknown.

    /// Evaluates a media query list; None when it depends on something the compiler does not know.
    pub fn evaluate(&self, media_list: &str) -> Option<bool> {
        let text = media_list.trim().lower_invariant();
        if text.is_empty() {
            return Some(true);
        }
        let mut result = Some(false);
        for query in selector::split_top_level(&text, b',') {
            let value = self.query(query.trim());
            if value == Some(true) {
                return Some(true);
            }
            if value.is_none() {
                result = None;
            }
        }
        result
    }

    fn query(&self, query: &str) -> Option<bool> {
        if query.starts_with('(') || query.starts_with("not (") || query.starts_with("not(") {
            return self.condition(query, 0).unwrap_or(Some(false));
        }
        if let Some((not, ty, end)) = media_type(query) {
            let type_matches = Some(matches!(ty, "all" | "screen"));
            let rest = query[end..].trim();
            let mut condition = Some(true);
            if !rest.is_empty() {
                if !rest.starts_with("and") {
                    return Some(false);
                }
                let Ok(read) = self.condition(rest[3..].trim(), 0) else { return Some(false) };
                condition = read;
            }
            let both = join_known(false, type_matches, condition);
            return if not { both.map(|b| !b) } else { both };
        }
        self.condition(query, 0).unwrap_or(Some(false))
    }

    /// A media condition `nesting` conditions inside the query's; `TooDeep` past `MAX_CONDITION_DEPTH`.
    fn condition(&self, text: &str, nesting: usize) -> Result<Option<bool>, TooDeep> {
        if nesting >= MAX_CONDITION_DEPTH {
            return Err(TooDeep);
        }
        let text = text.trim();
        if text.starts_with("not ") || text.starts_with("not(") {
            return Ok(self.condition(&text[3..], nesting + 1)?.map(|b| !b));
        }
        let Some((parts, joins)) = condition_parts(text) else { return Ok(Some(false)) };
        let distinct: HashSet<&str> = joins.iter().copied().collect();
        if parts.is_empty() || distinct.len() > 1 {
            return Ok(Some(false));
        }
        let is_or = joins.first() == Some(&"or");
        let mut result = Some(!is_or);
        for part in parts {
            let inner = part.trim();
            let value = if inner.starts_with('(') || inner.starts_with("not") { self.condition(inner, nesting + 1)? } else { self.feature(inner) };
            result = join_known(is_or, result, value);
        }
        Ok(result)
    }

    /// A range feature (`width >= 600px`, `400px < width <= 700px`): the name on either side of the first comparison,
    /// false when its value or a bound is unknown.
    fn range_feature(&self, left: &str, op: &str, right: &str, op2: Option<(&str, &str)>) -> bool {
        let name_left = left.chars().next().is_some_and(char::is_alphabetic);
        let name = if name_left { left } else { right };
        let actual = self.dimension(name);
        let bound = self.media_length(if name_left { right } else { left });
        let (Some(actual), Some(bound)) = (actual, bound) else { return false };
        let effective = if name_left {
            op
        } else {
            match op {
                "<" => ">",
                "<=" => ">=",
                ">" => "<",
                ">=" => "<=",
                _ => op,
            }
        };
        let mut result = compare(actual, effective, bound);
        if let Some((op2, right2)) = op2 {
            let upper = self.media_length(right2.trim());
            result &= upper.is_some_and(|u| compare(actual, op2, u));
        }
        result
    }

    /// @starting-style's rules (a grouping rule's inside it: an @media's that holds).
    fn add_starting(&mut self, rules: &[Rule]) {
        for rule in rules {
            match rule {
                Rule::Style { selectors, declarations } => {
                    let Ok(list) = selector::parse(selectors, false) else { continue };
                    let at = self.order;
                    self.order += 1;
                    let declarations = Rc::new(declarations.clone());
                    for selector in list.selectors {
                        self.starting.push((selector, declarations.clone(), at));
                    }
                }
                Rule::Block { name, prelude, rules } if name == "media" && self.evaluate(prelude) == Some(true) => self.add_starting(rules),
                Rule::Block { name, rules, .. } if name == "starting-style" || name == "layer" => self.add_starting(rules),
                _ => {}
            }
        }
    }

    /// Whether the page has @starting-style rules.
    pub fn has_starting_style(&self) -> bool {
        !self.starting.is_empty()
    }

    /// The declarations @starting-style gives `element` (CSS Transitions 2 §3.2), in cascade order (specificity, then
    /// place; an important one after the others).
    pub fn starting_declarations(&self, dom: &Dom, element: ElementId) -> Vec<Declaration> {
        let mut found: Vec<(&Complex, &Rc<Vec<Declaration>>, i32)> = self
            .starting
            .iter()
            .filter(|(s, _, _)| s.pseudo_element().is_none() && selector::matches(dom, s, element, &mut None) == Match::Yes)
            .map(|(s, d, at)| (s, d, *at))
            .collect();
        found.sort_by(|a, b| a.0.specificity.cmp(&b.0.specificity).then(a.2.cmp(&b.2)));
        let mut out: Vec<Declaration> = found.iter().flat_map(|f| f.1.iter().filter(|d| !d.important).cloned()).collect();
        out.extend(found.iter().flat_map(|f| f.1.iter().filter(|d| d.important).cloned()));
        out
    }

    /// Whether a page has @container rules: what its elements' styles then read (`containers`).
    pub fn has_container_queries(&self) -> bool {
        self.container_rules
    }

    /// Whether each @container condition among `conditions` holds for `element` (CSS Conditional 5 §3.1): its query
    /// against its nearest ancestor container of the name it gives (any, without one); false without such a container.
    /// A size feature the container cannot answer (a height in an inline-size one) is unknown: false.
    pub fn container_holds(&self, dom: &Dom, element: ElementId, conditions: &[String]) -> bool {
        for condition in conditions {
            let Some(rest) = condition.strip_prefix(CONTAINER_MARK) else { continue };
            let Some((name, query)) = rest.split_once(CONTAINER_MARK) else { return false };
            let mut e = dom[element].parent;
            let found = loop {
                let Some(p) = e else { break None };
                if let Some(b) = self.containers.get(&p)
                    && (name.is_empty() || b.names.as_ref().is_some_and(|n| n.iter().any(|n| n == name)))
                {
                    break Some(b);
                }
                e = dom[p].parent;
            };
            let Some(b) = found else { return false };
            if query.is_empty() {
                continue;
            }
            let height = if b.kind == 2 { b.height } else { f64::NAN };
            self.query_box.set(Some((b.width, height, b.font_size)));
            let holds = self.condition(query, 0).unwrap_or(Some(false)) == Some(true);
            self.query_box.set(None);
            if !holds {
                return false;
            }
        }
        true
    }

    /// A size feature of a container query (CSS Conditional 5 §3.2) against `query_box`: width, height, inline-size,
    /// block-size (horizontal-tb), aspect-ratio and orientation, as a range or with min- and max-; em and rem lengths
    /// are of the container's font size and of 16 px. Anything else, or a height the container cannot answer: false.
    fn container_feature(&self, feature: &str) -> bool {
        let Some((width, height, font_size)) = self.query_box.get() else { return false };
        let actual = |name: &str| match name {
            "width" | "inline-size" => Some(width),
            "height" | "block-size" => Some(height),
            "aspect-ratio" => Some(width / height),
            _ => None,
        };
        let length = |value: &str| -> Option<f64> {
            let value = value.trim();
            if let Some(n) = value.strip_suffix("rem").and_then(parse_double) {
                return Some(n * 16.0);
            }
            if let Some(n) = value.strip_suffix("em").and_then(parse_double) {
                return Some(n * font_size);
            }
            if let Some((a, b)) = value.split_once('/') {
                return Some(parse_double(a.trim())? / parse_double(b.trim())?);
            }
            parse_double(value).or_else(|| self.media_length(value))
        };
        if let Some((left, op, right, op2)) = media_range(feature) {
            let (left, right) = (left.trim(), right.trim());
            let name_left = left.chars().next().is_some_and(char::is_alphabetic);
            let (Some(value), Some(bound)) = (actual(if name_left { left } else { right }), length(if name_left { right } else { left })) else {
                return false;
            };
            let op = if name_left {
                op
            } else {
                match op {
                    "<" => ">",
                    "<=" => ">=",
                    ">" => "<",
                    ">=" => "<=",
                    _ => op,
                }
            };
            let mut result = compare(value, op, bound);
            if let Some((op2, right2)) = op2 {
                result &= length(right2).is_some_and(|u| compare(value, op2, u));
            }
            return result;
        }
        let (key, value) = match feature.split_once(':') {
            Some((k, v)) => (k.trim(), Some(v.trim())),
            None => (feature.trim(), None),
        };
        if key == "orientation" {
            return match value {
                Some("portrait") => height >= width,
                Some("landscape") => width > height,
                _ => false,
            };
        }
        let bare = key.strip_prefix("min-").or_else(|| key.strip_prefix("max-")).unwrap_or(key);
        let Some(value_now) = actual(bare) else { return false };
        match value.and_then(|v| length(v)) {
            Some(wanted) => min_max(key, value_now, wanted),
            None => value.is_none() && value_now > 0.0,
        }
    }

    fn feature(&self, feature: &str) -> Option<bool> {
        if self.query_box.get().is_some() {
            return Some(self.container_feature(feature));
        }
        if let Some((left, op, right, op2)) = media_range(feature) {
            return Some(self.range_feature(left.trim(), op, right.trim(), op2));
        }
        let colon = feature.find(':');
        let key = colon.map_or(feature, |c| &feature[..c]).trim();
        let value = colon.map(|c| feature[c + 1..].trim());
        let bare = if key.starts_with("min-") || key.starts_with("max-") { &key[4..] } else { key };
        if matches!(bare, "width" | "height" | "device-width" | "device-height") {
            let actual = if bare.ends_with("width") { self.viewport.width } else { self.viewport.height };
            let Some(value) = value else { return Some(actual > 0.0) };
            let Some(length) = self.media_length(value) else { return Some(false) };
            return Some(min_max(key, actual, length));
        }
        if bare == "aspect-ratio" {
            if let Some(value) = value {
                let ratio: Vec<&str> = value.split('/').map(str::trim).collect();
                let Some(a) = parse_double(ratio[0]) else { return Some(false) };
                let b = if ratio.len() > 1 { parse_double(ratio[1]).unwrap_or(1.0) } else { 1.0 };
                let actual = self.viewport.width / self.viewport.height;
                return Some(min_max(key, actual, a / b));
            }
        }
        Some(match (key, value) {
            ("orientation", Some("portrait")) => self.viewport.height >= self.viewport.width,
            ("orientation", Some("landscape")) => self.viewport.width > self.viewport.height,
            ("prefers-color-scheme", Some("light")) => !self.viewport.dark,
            ("prefers-color-scheme", Some("dark")) => self.viewport.dark,
            ("scripting", Some("enabled")) => self.viewport.scripting,
            ("scripting", Some("none")) => !self.viewport.scripting,
            ("prefers-reduced-motion", Some("no-preference"))
            | ("prefers-reduced-transparency", Some("no-preference"))
            | ("prefers-contrast", Some("no-preference"))
            | ("forced-colors", Some("none"))
            | ("inverted-colors", Some("none"))
            | ("update", Some("fast"))
            | ("display-mode", Some("browser"))
            | ("color-gamut", Some("srgb"))
            | ("dynamic-range", Some("standard"))
            | ("grid", Some("0"))
            | ("monochrome", Some("0")) => true,
            // The pointer the device has (crate::device): a finger is coarse and cannot hover, a mouse is fine and hovers.
            ("pointer" | "any-pointer", Some("fine")) => !crate::device::get().touch,
            ("pointer" | "any-pointer", Some("coarse")) => crate::device::get().touch,
            ("hover" | "any-hover", Some("hover")) | ("hover" | "any-hover", None) => !crate::device::get().touch,
            ("hover" | "any-hover", Some("none")) => crate::device::get().touch,
            ("color" | "pointer" | "any-pointer", None) => true,
            ("monochrome" | "grid", None) => false,
            ("resolution" | "min-resolution" | "max-resolution", Some(dpr)) => resolution(key, dpr),
            ("-webkit-device-pixel-ratio" | "-webkit-min-device-pixel-ratio" | "-webkit-max-device-pixel-ratio", Some(ratio)) => {
                parse_double(ratio).is_some_and(|r| {
                    if key.contains("min") {
                        1.0 >= r
                    } else if key.contains("max") {
                        1.0 <= r
                    } else {
                        r == 1.0
                    }
                })
            }
            _ => false,
        })
    }

    fn dimension(&self, name: &str) -> Option<f64> {
        match name {
            "width" | "device-width" => Some(self.viewport.width),
            "height" | "device-height" => Some(self.viewport.height),
            "aspect-ratio" => Some(self.viewport.width / self.viewport.height),
            _ => None,
        }
    }

    /// A length in a media query: em and rem are the initial font size, 16 px. A math function is evaluated once its
    /// lengths are pixels (MDN: `@media (width < calc(1rem * 2 + (15rem + 2rem) * 2 + 31rem))`, 1072 px: taken for
    /// unknown, the query was false and a window of 1000 px got the layout of a wider one).
    fn media_length(&self, value: &str) -> Option<f64> {
        // A length of math (calc(), min(), max(), clamp()), as Edge reads `(max-width: calc(1120px - 1px))` (Wikipedia's
        // Vector 2022 skin; never matched before): its lengths in pixels as a query has them, then reduced to one length
        // (values::resolve_math, no deeper than MAX_MATH_DEPTH). The C# MediaLength.
        if value.contains('(') {
            // A percentage is no length of a query (Edge: `calc(1119px + 0%)` matches nothing), nor is a number.
            if value.contains('%') {
                return None;
            }
            let pixels = crate::values::replace_unit_numbers(value, &mut |number, unit| {
                let px = self.media_unit(parse_double(number)?, unit)?;
                Some(format!("{}px", crate::values::format(px)))
            });
            let reduced = crate::values::resolve_math(&pixels);
            let reduced = reduced.trim();
            return if reduced.ends_with("px") && !reduced.contains('(') { self.media_length(reduced) } else { None };
        }
        let b = value.as_bytes();
        let end = validity::scan_number(b, 0, true);
        let unit_ok = end.is_some_and(|e| e < b.len() && b[e..].iter().all(|c| c.is_ascii_lowercase()));
        if !unit_ok {
            return if value == "0" { Some(0.0) } else { None };
        }
        let e = end.unwrap();
        self.media_unit(parse_double(&value[..e])?, &value[e..])
    }

    /// `number` of `unit` in pixels as a media query has it: em and rem the initial font's 16 px, the viewport's units.
    fn media_unit(&self, number: f64, unit: &str) -> Option<f64> {
        let vw = self.viewport.width;
        let vh = self.viewport.height;
        match unit {
            "px" => Some(number),
            "em" | "rem" => Some(number * 16.0),
            "vw" => Some(number * vw / 100.0),
            "vh" => Some(number * vh / 100.0),
            "in" => Some(number * 96.0),
            "cm" => Some(number * 96.0 / 2.54),
            "mm" => Some(number * 96.0 / 25.4),
            "pt" => Some(number * 96.0 / 72.0),
            "pc" => Some(number * 16.0),
            _ => None,
        }
    }

    // What can change an element's style after the page is compiled (CssCascade.States.cs).

    fn stateful(&mut self) -> &RuleIndex {
        if self.stateful.is_none() {
            let started = std::time::Instant::now();
            let rules: Vec<usize> = (0..self.entries.len()).filter(|&i| is_stateful(&self.entries[i])).collect();
            self.stateful = Some(Rc::new(RuleIndex::new(&self.entries, rules)));
            add_index_ms(started);
        }
        self.stateful.as_ref().unwrap()
    }

    fn conditional(&mut self) -> &RuleIndex {
        if self.conditional.is_none() {
            let started = std::time::Instant::now();
            let rules: Vec<usize> = (0..self.entries.len()).filter(|&i| is_conditional(&self.entries[i])).collect();
            self.conditional = Some(Rc::new(RuleIndex::new(&self.entries, rules)));
            add_index_ms(started);
        }
        self.conditional.as_ref().unwrap()
    }

    /// Takes the rule indexes `before` built (the cascade the page had, its style sheets since changed) for the rules
    /// alike in both from the start (the same rules in the same places, shared through the seed or parsed again alike),
    /// and indexes the rules after them alone: VS Code's `<style>` elements, each added or changed before a few others,
    /// built the indexes of its 15,000 rules again at each change (some 380 ms of its start). The indexes this cascade
    /// has not built yet: its rules', its state rules', its conditional rules' and its invalidation's. When more than a
    /// quarter of the rules are new, none (each built from nothing when first needed).
    pub fn take_indexes_from(&mut self, before: &Cascade) {
        let n = self.entries.len();
        let alike = self.entries.iter().zip(&before.entries).take_while(|(a, b)| same_rule(a, b)).count();
        let tracing = std::env::var_os("LF_TRACE_SHEETS").is_some();
        if n == 0 || alike * 4 < n * 3 {
            if tracing {
                eprintln!("trace: sheets: the indexes built again: {alike} rules of {n} alike from the start");
            }
            return;
        }
        let started = std::time::Instant::now();
        if alike == n && alike == before.entries.len() {
            // The same rules: the same indexes.
            self.index = self.index.take().or_else(|| before.index.clone());
            self.stateful = self.stateful.take().or_else(|| before.stateful.clone());
            self.conditional = self.conditional.take().or_else(|| before.conditional.clone());
            self.invalidation_index = self.invalidation_index.take().or_else(|| before.invalidation_index.clone());
        } else {
            let tail = |keep: fn(&Entry) -> bool| (alike..n).filter(|&i| keep(&self.entries[i])).collect::<Vec<usize>>();
            if self.index.is_none()
                && let Some(old) = &before.index
            {
                self.index = Some(Rc::new(RuleIndex::rebased(old, &self.entries, alike, tail(|_| true))));
            }
            if self.stateful.is_none()
                && let Some(old) = &before.stateful
            {
                self.stateful = Some(Rc::new(RuleIndex::rebased(old, &self.entries, alike, tail(is_stateful))));
            }
            if self.conditional.is_none()
                && let Some(old) = &before.conditional
            {
                self.conditional = Some(Rc::new(RuleIndex::rebased(old, &self.entries, alike, tail(is_conditional))));
            }
            if self.invalidation_index.is_none()
                && let Some(old) = &before.invalidation_index
            {
                let added = invalidation_index(&self.entries, alike);
                let mut lists = old.iter().zip(added.iter()).map(|(old, added)| Lists::rebased(old, alike as u32, added, 0));
                self.invalidation_index = Some(Rc::new(std::array::from_fn(|_| lists.next().unwrap())));
            }
        }
        add_index_ms(started);
        if tracing {
            eprintln!(
                "trace: sheets: the indexes kept for {alike} rules of {n} alike from the start ({} then), in {:.1} ms",
                before.entries.len(),
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    /// Whether a rule of the page names a state of the pointer or the focus.
    pub fn has_states(&mut self) -> bool {
        let rules = self.stateful().rules.clone();
        rules.iter().any(|&i| self.entries[i].origin == Origin::Author)
    }

    /// Whether a rule is under a media condition.
    pub fn has_conditions(&mut self) -> bool {
        !self.conditional().rules.is_empty()
    }

    /// For each rule of `before`'s state index, its place in this cascade's (the same entry, shared through the seed,
    /// or one alike: a sheet parsed again); None for a rule that is gone. An element's state rules found under
    /// `before` stay true here for the rules that stayed: only a rule added can apply to it besides, and an element a
    /// changed rule may match is restyled with the change, its state rules found again (`Compilation::restructure`).
    pub fn state_places_from(&mut self, before: &mut Cascade) -> Vec<Option<usize>> {
        let old: Vec<usize> = before.stateful().rules.clone();
        self.stateful();
        let new = &self.stateful.as_ref().unwrap().rules;
        let mut by_pointer: HashMap<*const Entry, usize> = HashMap::with_capacity(new.len());
        for (place, &i) in new.iter().enumerate() {
            by_pointer.insert(Rc::as_ptr(&self.entries[i]), place);
        }
        let mut by_content: Option<HashMap<u64, usize>> = None;
        old.iter()
            .map(|&i| {
                let entry = &before.entries[i];
                by_pointer.get(&Rc::as_ptr(entry)).copied().or_else(|| {
                    let contents = by_content.get_or_insert_with(|| {
                        let mut m = HashMap::with_capacity(new.len());
                        for (place, &j) in new.iter().enumerate() {
                            m.entry(content_hash(&self.entries[j])).or_insert(place);
                        }
                        m
                    });
                    contents.get(&content_hash(entry)).copied()
                })
            })
            .collect()
    }

    /// The state rules that may apply to `element` in some state, in order.
    pub fn state_rules_for(&mut self, dom: &Dom, element: ElementId) -> Vec<usize> {
        self.stateful();
        let index = self.stateful.as_ref().unwrap();
        index.may_match(&self.entries, dom, element)
    }

    /// Forgets what was found about `element` for its states (its attributes changed: what it matches may have).
    pub fn forget(&mut self, element: ElementId) {
        self.state_reach.remove(&element);
        self.matched_rules.remove(&element);
    }

    /// Whether a change of these (as `invalidation` takes them) on `element` may change the rules `element` itself
    /// matches: a rule names one of them in its subject's compound (in a selector list of it with a combinator or a
    /// sibling count, anything may then match otherwise), and that compound may be the element's: by its type, for an
    /// id or a class (one that changed may be what the element had, not what it has); by its keys (`keys_of`) for an
    /// attribute or a pseudo-class, the element's id and classes being those it had unless one of them changed too,
    /// which is then a feature looked at on its own. Otherwise the element's rules are those it matched, kept
    /// (`matched_rules`, `compiler::structure`): a row's `aria-label` or `data-index`, a label's text (`:empty`), an
    /// inline style no `[style]` rule's subject may be.
    pub fn changes_own_rules(&mut self, features: &[(u8, String)], element: &crate::html::Element) -> bool {
        let _ = self.invalidation(&[]);
        for (kind, name) in features {
            let k = *kind as usize - 1;
            let Some((key, rules)) = self.invalidation_index.as_ref().unwrap()[k].get_key_value(name.as_str()) else { continue };
            let subjects = match self.subject_cache[k].get(name.as_str()) {
                Some(s) => s.clone(),
                None => {
                    let key = key.clone();
                    let s = Rc::new(self.subjects_naming(*kind, &key, rules));
                    self.subject_cache[k].insert(key, s.clone());
                    s
                }
            };
            let compounds = if *kind <= 2 { &subjects.0 } else { &subjects.1 };
            if compounds.may_match(element) {
                return true;
            }
        }
        false
    }

    /// The subjects' compounds of the rules (among `rules`, those naming it somewhere) naming one id, class, attribute or
    /// pseudo-class in their subject: by their types, and by their keys; every element for a subject naming it in a
    /// selector list with a combinator or a sibling count.
    fn subjects_naming(&self, kind: u8, name: &str, rules: &[u32]) -> (Invalidation, Invalidation) {
        let (mut by_type, mut by_keys) = (Invalidation::default(), Invalidation::default());
        let mut found = Vec::new();
        for &i in rules {
            let Some(subject) = self.entries[i as usize].selector.compounds.last() else { continue };
            found.clear();
            let mut unbounded = false;
            compound_features(subject, &mut found, &mut unbounded);
            if !found.iter().any(|(k, n)| *k == kind && &**n == name) {
                continue;
            }
            if unbounded {
                by_type.all = true;
                by_keys.all = true;
                break;
            }
            let mut of_type = Invalidation::default();
            match subject.parts.iter().find_map(|p| match p {
                Simple::Type(n) if &**n != "*" => Some(n),
                _ => None,
            }) {
                Some(tag) => {
                    of_type.tags.insert(tag.clone());
                }
                None => of_type.all = true,
            }
            by_type.add(&of_type);
            by_keys.add(&keys_of(subject));
        }
        (by_type, by_keys)
    }

    /// The cascade set aside and taken again for the same stylesheets (`Compilation::reload_sheets`): what it remembers
    /// of the elements, which changed meanwhile, forgotten; its rules, their indexes and invalidation sets kept.
    pub fn taken_again(&mut self) {
        self.state_reach.clear();
        self.matched_rules.clear();
    }

    /// Whether a change of `element`'s state (hovered, pressed, focused, or no longer) can restyle what is under it (a rule
    /// naming the state in a compound before a descendant or child combinator that it matches, in either state) or its
    /// next siblings and what is under them (before a sibling combinator): (subtree, siblings). A change on `html`,
    /// entered with the first hover, reached a big page's every element and every one's state rules (the C#
    /// `CssCascade.StateReach`).
    pub fn state_reach(&mut self, dom: &Dom, element: ElementId) -> (bool, bool) {
        if self.state_ancestors.is_none() {
            let rules = self.stateful().rules.clone();
            let mut found = Vec::new();
            let mut unbounded = false;
            for i in rules {
                unbounded |= state_ancestors_of(&self.entries[i].selector, &mut found);
            }
            self.state_ancestors = Some(found);
            self.state_reach_unbounded = unbounded;
        }
        if self.state_reach_unbounded {
            return (true, true);
        }
        if let Some(&known) = self.state_reach.get(&element) {
            return known;
        }
        let ancestors = self.state_ancestors.as_ref().unwrap();
        let reach = if ancestors.is_empty() { (false, false) } else { state_reach_of(dom, element, ancestors) };
        self.state_reach.insert(element, reach);
        reach
    }

    /// Whether a rule of the page reads what comes after an element or under it: a `:has()`, an `:empty`, or a
    /// pseudo-class matching by the siblings after it (`:last-child`, `:nth-last-of-type()`…), in any compound or in a
    /// pseudo-class's list. Without any, an element is matched as it will be once all that follows it is there
    /// (`CompiledPage::may_hold_back`): what matches by place or by a sibling combinator reads the siblings before it.
    pub fn reads_later_or_under(&self) -> bool {
        const LATER: &[&str] = &["has", "empty", "last-child", "only-child", "last-of-type", "only-of-type", "nth-last-child", "nth-last-of-type"];
        fn reads(compound: &selector::Compound) -> bool {
            compound.parts.iter().any(|part| match part {
                Simple::Pseudo(p) => {
                    LATER.contains(&p.name.as_str()) || p.selectors.iter().flat_map(|list| &list.selectors).any(|c| c.compounds.iter().any(reads))
                }
                _ => false,
            })
        }
        self.entries.iter().any(|e| e.selector.compounds.iter().any(reads))
    }

    /// What a change of an element's children can restyle among its children and next siblings that stay: the elements
    /// a compound that matches by place (`:first-child`, `:nth-child()`, `:last-of-type`…) or by its previous siblings
    /// (the one after `+` or `~`) may be, by their types, ids and classes; as the rule's subject, the element; before a
    /// descendant or child combinator, what is under it too. Every element (and subtree) when such a compound names
    /// none, or a selector list inside a pseudo-class has a combinator. As Blink, which marks a parent whose children
    /// positional rules match (ChildrenAffectedByForwardPositionalRules and its backward kin) and restyles only those
    /// when its children change (core/css/style_engine.cc, PossiblyScheduleNthPseudoInvalidations).
    pub fn positional_reach(&mut self) -> Rc<Positional> {
        if let Some(p) = &self.positional {
            return p.clone();
        }
        let mut p = Positional::default();
        // (Each Invalidation names its elements by tag, id or class; `all` when it names none: every element.)
        'entries: for entry in &self.entries {
            if entry.unknown.is_some() {
                continue;
            }
            for i in 0..entry.selector.compounds.len() {
                if add_positional(&mut p, entry, i).is_break() {
                    break 'entries;
                }
            }
        }
        let p = Rc::new(p);
        self.positional = Some(p.clone());
        p
    }

    /// What a change of these (kind 1 an id, 2 a class, 3 an attribute's name, 4 a pseudo-class whose match it may turn,
    /// as `compiler::structure` finds them) on an element can restyle besides the element itself, as a browser's invalidation sets: for every rule naming one in a
    /// compound before a descendant or child combinator, the elements under it its subject may be (by its type, id or
    /// class; any of them when it names none); before a sibling combinator, the next siblings and what is under them.
    /// Named in a selector list inside a pseudo-class with a combinator or a sibling count (`:is(.a .b)`,
    /// `:nth-child(2 of .a)`), anything around it.
    pub fn invalidation(&mut self, features: &[(u8, String)]) -> Invalidation {
        if self.invalidation_index.is_none() {
            let started = std::time::Instant::now();
            self.invalidation_index = Some(Rc::new(invalidation_index(&self.entries, 0)));
            add_index_ms(started);
        }
        let mut out = Invalidation::default();
        for (kind, name) in features {
            let k = *kind as usize - 1;
            // A name no rule has reaches nothing.
            let Some((key, rules)) = self.invalidation_index.as_ref().unwrap()[k].get_key_value(name.as_str()) else { continue };
            let reach = match self.invalidation_cache[k].get(name.as_str()) {
                Some(r) => r.clone(),
                None => {
                    let (key, rules) = (key.clone(), rules.to_vec());
                    let r = Rc::new(self.reach_of(*kind, &key, &rules));
                    self.invalidation_cache[k].insert(key, r.clone());
                    r
                }
            };
            out.siblings |= reach.siblings;
            out.add(&reach);
        }
        out
    }

    /// What going from `before`'s rules to this cascade's can restyle (its style sheets changed): the elements the
    /// subjects of the rules added, removed, changed or moved may be, by their types, ids and classes (every element
    /// when such a subject names none, or when the keyframes or the fonts changed). The rules the same in both, in the
    /// same order, before and after what changed (shared through the seed, or parsed again alike) restyle nothing: an
    /// element no other rule matches has the same rules in the same order. A `<style>` VS Code adds restyles what its
    /// rules are about, not the page.
    pub fn changed_since(&self, before: &Cascade) -> Invalidation {
        let mut out = Invalidation::default();
        // LF_TRACE_REGION=1: why a style sheet's change restyles every element.
        let why_all = |what: &str| {
            if std::env::var_os("LF_TRACE_REGION").is_some() {
                eprintln!("trace: style sheets restyle every element: {what}");
            }
        };
        if self.font_faces != before.font_faces || self.registered != before.registered {
            why_all("the @font-face fonts or the @property registrations changed");
            out.all = true;
            return out;
        }
        // @keyframes added, changed or removed: the elements whose animations name them, not the page (VS Code adds two
        // with each menu's style sheet: 511 of 513 elements restyled, 91 ms). As Blink invalidates the keyframe effects of
        // the animations that name them (core/css/resolver/scoped_style_resolver.cc, KeyframesRulesAdded): the subjects
        // of the rules, of either cascade, whose animation names one or goes through var() (it may name one: still only
        // on the elements the rule matches; VS Code's menu sheet sets `animation: <name> var(--duration)`), and the
        // elements whose style attribute sets an animation.
        let changed: Vec<&str> = self
            .keyframes
            .keys()
            .chain(before.keyframes.keys())
            .filter(|n| self.keyframes.get(*n) != before.keyframes.get(*n))
            .map(String::as_str)
            .collect();
        if !changed.is_empty() {
            out.inline_animation = true;
            if let Some(e) = self.add_animating_rules(before, &changed, &mut out) {
                why_all(&format!("@keyframes named (or perhaps, through var()) by a rule whose subject and ancestors name nothing: {}", e.source()));
                return out;
            }
        }
        let (new, old) = (&self.entries, &before.entries);
        let compared = std::time::Instant::now();
        let hashed = std::cell::Cell::new(0usize);
        let same = |a: &Rc<Entry>, b: &Rc<Entry>| {
            Rc::ptr_eq(a, b) || {
                hashed.set(hashed.get() + 1);
                content_hash(a) == content_hash(b)
            }
        };
        let mut first = 0;
        while first < new.len() && first < old.len() && same(&new[first], &old[first]) {
            first += 1;
        }
        let mut last = 0;
        while last < new.len() - first && last < old.len() - first && same(&new[new.len() - 1 - last], &old[old.len() - 1 - last]) {
            last += 1;
        }
        // LF_TRACE_SHEETS=1: what the comparison of the two cascades' rules took.
        if std::env::var_os("LF_TRACE_SHEETS").is_some() {
            eprintln!(
                "trace: sheets: {} @keyframes changed; rules {} then, {} now, alike {first} from the start and {last} from the end ({} pairs compared by content) in {:.1} ms",
                changed.len(),
                old.len(),
                new.len(),
                hashed.get(),
                compared.elapsed().as_secs_f64() * 1000.0
            );
        }
        if std::env::var_os("LF_TRACE_RULES").is_some() {
            trace_rules(&new[first..new.len() - last], &old[first..old.len() - last]);
        }
        for e in new[first..new.len() - last].iter().chain(&old[first..old.len() - last]) {
            out.add(&reach_of_rule(&e.selector));
            if out.all {
                why_all(&format!("a rule changed whose subject and ancestors name nothing: {}", e.source()));
                return out;
            }
        }
        out
    }

    /// What the rules of either cascade whose animations name one of the `changed` @keyframes (or perhaps do, through
    /// var()) reach, added to `out`; the rule that made it every element, if one did (nothing added after it).
    fn add_animating_rules<'a>(&'a self, before: &'a Cascade, changed: &[&str], out: &mut Invalidation) -> Option<&'a Rc<Entry>> {
        for e in self.entries.iter().chain(&before.entries) {
            match names_animation(e, changed) {
                Some(true) | None => out.add(&reach_of_rule(&e.selector)),
                Some(false) => {}
            }
            if out.all {
                return Some(e);
            }
        }
        None
    }

    /// What a change of one id, class, attribute or pseudo-class reaches, from the rules naming it.
    fn reach_of(&self, kind: u8, name: &str, rules: &[u32]) -> Invalidation {
        let mut out = Invalidation::default();
        let mut found = Vec::new();
        for &i in rules {
            let selector = &self.entries[i as usize].selector;
            let last = selector.compounds.len() - 1;
            for (c, compound) in selector.compounds.iter().enumerate() {
                found.clear();
                let mut unbounded = false;
                compound_features(compound, &mut found, &mut unbounded);
                if !found.iter().any(|(k, n)| *k == kind && &**n == name) {
                    continue;
                }
                if unbounded {
                    (out.all, out.siblings) = (true, true);
                    return out;
                }
                out.siblings |= c < last && selector.combinators[c..].iter().any(|&k| k == b'+' || k == b'~');
                if c < last && selector.combinators[c..].iter().any(|&k| k == b' ' || k == b'>') {
                    out.add(&subject_of(selector));
                }
            }
        }
        out
    }

    /// Whether the state rule `rule` applies to `element` in the current state and viewport.
    pub fn state_rule_matches(&mut self, rule: usize, dom: &Dom, element: ElementId) -> bool {
        let entry_index = self.stateful().rules[rule];
        let conditions = self.entries[entry_index].conditions.clone();
        if !conditions.is_empty() && (!self.holds(&conditions) || !self.container_holds(dom, element, &conditions)) || (self.entries[entry_index].origin == Origin::UserAgent && dom[element].is_foreign()) {
            return false;
        }
        let mut why = None;
        selector::matches(dom, &self.entries[entry_index].selector, element, &mut why) == Match::Yes
    }

    /// The media conditions of the rules that may apply to `element` in some state (empty for none).
    pub fn conditions_for(&mut self, dom: &Dom, element: ElementId) -> Vec<Rc<[String]>> {
        self.conditional();
        let index = self.conditional.as_ref().unwrap();
        let mut out: Vec<Rc<[String]>> = Vec::new();
        for i in index.may_match(&self.entries, dom, element) {
            let c = self.entries[index.rules[i]].conditions.clone();
            if !out.iter().any(|o| **o == *c) {
                out.push(c);
            }
        }
        out
    }

    /// The media query lists whose answer differs between `from` and `to`.
    pub fn flipped(&mut self, from: Media, to: Media) -> HashSet<String> {
        if self.all_conditions.is_none() {
            let mut all: Vec<String> = Vec::new();
            for e in &self.entries {
                for c in e.conditions.iter() {
                    if !all.contains(c) {
                        all.push(c.clone());
                    }
                }
            }
            self.all_conditions = Some(all);
        }
        let all = self.all_conditions.clone().unwrap();
        let now = self.viewport;
        self.set_media(from);
        let before: Vec<Option<bool>> = all.iter().map(|c| self.evaluate(c)).collect();
        self.set_media(to);
        let mut flipped = HashSet::new();
        for (i, c) in all.iter().enumerate() {
            if self.evaluate(c) != before[i] {
                flipped.insert(c.clone());
            }
        }
        self.set_media(now);
        flipped
    }
}

fn direct_rules(path: &[i32]) -> Rc<[i32]> {
    let mut v = path.to_vec();
    v.push(i32::MAX);
    Rc::from(v)
}

fn resolution(key: &str, value: &str) -> bool {
    let dppx = if let Some(v) = value.strip_suffix("dppx") {
        parse_double(v)
    } else if let Some(v) = value.strip_suffix('x') {
        parse_double(v)
    } else if let Some(v) = value.strip_suffix("dpi") {
        parse_double(v).map(|d| d / 96.0)
    } else if let Some(v) = value.strip_suffix("dpcm") {
        parse_double(v).map(|d| d * 2.54 / 96.0)
    } else {
        None
    };
    let Some(dppx) = dppx else { return false };
    if key.starts_with("min-") {
        1.0 >= dppx
    } else if key.starts_with("max-") {
        1.0 <= dppx
    } else {
        (1.0 - dppx).abs() < 1e-9
    }
}

/// A `min-` feature's value at least the wanted one, a `max-` one's at most, another's equal to it.
fn min_max(key: &str, actual: f64, wanted: f64) -> bool {
    if key.starts_with("min-") {
        actual >= wanted
    } else if key.starts_with("max-") {
        actual <= wanted
    } else {
        (actual - wanted).abs() < 1e-9
    }
}

/// A condition's parts in parentheses (their text inside them) and the `and` or `or` words between them; None when
/// another word is there.
fn condition_parts(text: &str) -> Option<(Vec<&str>, Vec<&str>)> {
    let b = text.as_bytes();
    let mut parts: Vec<&str> = Vec::new();
    let mut joins: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        while let Some(c) = text[i..].chars().next().filter(|c| c.is_whitespace()) {
            i += c.len_utf8();
        }
        if i >= b.len() {
            break;
        }
        if b[i] != b'(' {
            let word = match text[i..].find(' ') {
                Some(s) => &text[i..i + s],
                None => &text[i..],
            };
            if word != "and" && word != "or" {
                return None;
            }
            joins.push(word);
            i += word.len();
            continue;
        }
        let start = i;
        i = closing_parenthesis(b, i);
        parts.push(&text[start + 1..i.min(b.len())]);
        i += 1;
    }
    Some((parts, joins))
}

/// The index of the `)` closing the `(` at `start`, or the end.
fn closing_parenthesis(b: &[u8], start: usize) -> usize {
    let mut depth = 0;
    let mut i = start;
    while i < b.len() {
        if b[i] == b'(' {
            depth += 1;
        } else if b[i] == b')' {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
        i += 1;
    }
    i
}

/// Three-valued `or` (`is_or`) or `and` of the result so far and the next part's (None: unknown).
fn join_known(is_or: bool, result: Option<bool>, value: Option<bool>) -> Option<bool> {
    let decisive = Some(is_or);
    if result == decisive || value == decisive {
        decisive
    } else if result.is_none() || value.is_none() {
        None
    } else {
        Some(!is_or)
    }
}

fn compare(a: f64, op: &str, b: f64) -> bool {
    match op {
        "<" => a < b,
        "<=" => a <= b,
        ">" => a > b,
        ">=" => a >= b,
        _ => (a - b).abs() < 1e-9,
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Where a case-insensitive `word` starts in `text` after a word boundary (`\bword`), from `from`.
fn find_word(text: &str, word: &str, from: usize) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let mut at = from;
    while let Some(p) = lower.get(at..).and_then(|r| r.find(word)) {
        let i = at + p;
        let before_ok = text[..i].chars().next_back().is_none_or(|c| !is_word(c));
        if before_ok {
            return Some(i);
        }
        at = i + 1;
        while !text.is_char_boundary(at) {
            at += 1;
        }
    }
    None
}

/// An address with its CSS escapes read as a CSS string's are (`\:` is `:`, `\2F ` is `/`); as it is without any.
pub fn css_unescape(address: &str) -> String {
    if !address.contains('\\') {
        return address.to_string();
    }
    let mut text = String::new();
    // Read as a string between two NULs (a character no address holds).
    crate::compiler::pseudo::read_string(&format!("\0{address}\0"), 0, &mut text);
    text
}

/// `^\s*(?:url\(\s*(?<q>['"]?)(?<url>[^'")]*)\k<q>\s*\)|(?<q2>['"])(?<url>[^'"]*)\k<q2>)`, ignoring case: the url
/// and where the match ends.
fn import_prelude(prelude: &str) -> Option<(String, usize)> {
    let b = prelude.as_bytes();
    let i = skip_white(prelude, 0);
    if b.len() >= i + 4 && b[i..i + 4].eq_ignore_ascii_case(b"url(") {
        return import_url(prelude, i + 4);
    }
    if i < b.len() && (b[i] == b'\'' || b[i] == b'"') {
        let q = b[i];
        let start = i + 1;
        let mut j = start;
        while j < b.len() && !matches!(b[j], b'\'' | b'"') {
            j += 1;
        }
        if j < b.len() && b[j] == q {
            return Some((prelude[start..j].to_string(), j + 1));
        }
    }
    None
}

/// The index of the first character from `j` that is not white space.
fn skip_white(text: &str, mut j: usize) -> usize {
    while let Some(c) = text[j..].chars().next().filter(|c| c.is_whitespace()) {
        j += c.len_utf8();
    }
    j
}

/// An @import's `url(…)` from just past its `url(`: the address (quoted or not) and the index past the `)`.
fn import_url(prelude: &str, from: usize) -> Option<(String, usize)> {
    let b = prelude.as_bytes();
    let mut j = skip_white(prelude, from);
    let quote = if j < b.len() && (b[j] == b'\'' || b[j] == b'"') { Some(b[j]) } else { None };
    if quote.is_some() {
        j += 1;
    }
    let start = j;
    while j < b.len() && !matches!(b[j], b'\'' | b'"' | b')') {
        j += 1;
    }
    let url = prelude[start..j].to_string();
    if let Some(q) = quote {
        if j < b.len() && b[j] == q {
            j += 1;
        } else {
            return None;
        }
    }
    let j = skip_white(prelude, j);
    if j < b.len() && b[j] == b')' {
        return Some((url, j + 1));
    }
    None
}

/// `\blayer(?:\((?<name>[^)]*)\))?`, ignoring case: where, how long, the name.
fn import_layer(rest: &str) -> Option<(usize, usize, Option<String>)> {
    let at = find_word(rest, "layer", 0)?;
    let after = at + 5;
    if rest[after..].starts_with('(') {
        if let Some(close) = rest[after + 1..].find(')') {
            let name = rest[after + 1..after + 1 + close].to_string();
            return Some((at, 5 + 1 + close + 1, Some(name)));
        }
    }
    Some((at, 5, None))
}

/// `\bsupports\((?<condition>(?:[^()]|\([^()]*\))*)\)`, ignoring case: where, how long, the condition.
fn import_supports(rest: &str) -> Option<(usize, usize, String)> {
    let b = rest.as_bytes();
    let mut from = 0;
    while let Some(at) = find_word(rest, "supports(", from) {
        let start = at + 9;
        let mut j = start;
        let mut ok = false;
        while j < b.len() {
            match b[j] {
                b')' => {
                    ok = true;
                    break;
                }
                b'(' => match b[j + 1..].iter().position(|&c| c == b'(' || c == b')') {
                    Some(p) if b[j + 1 + p] == b')' => j = j + 1 + p + 1,
                    _ => break,
                },
                _ => j += 1,
            }
        }
        if ok {
            return Some((at, j + 1 - at, rest[start..j].to_string()));
        }
        from = at + 1;
    }
    None
}

/// `^(?<not>(?:not|only)\s+)?(?<type>[a-z-]+)(?=\s|$)`: whether it is `not`, the type and where it ends.
fn media_type(query: &str) -> Option<(bool, &str, usize)> {
    let ty = |from: usize| -> Option<usize> {
        let b = query.as_bytes();
        let mut j = from;
        while j < b.len() && (b[j].is_ascii_lowercase() || b[j] == b'-') {
            j += 1;
        }
        if j == from {
            return None;
        }
        let next_ok = query[j..].chars().next().is_none_or(char::is_whitespace);
        next_ok.then_some(j)
    };
    for prefix in ["not", "only"] {
        if let Some(rest) = query.strip_prefix(prefix) {
            let ws: usize = rest.chars().take_while(|c| c.is_whitespace()).map(char::len_utf8).sum();
            if ws > 0 {
                // \s+ is greedy, then backtracks: the type must start right after some of the white space, which
                // [a-z-] cannot be, so only after all of it.
                let from = prefix.len() + ws;
                if let Some(end) = ty(from) {
                    return Some((prefix == "not", &query[from..end], end));
                }
            }
        }
    }
    ty(0).map(|end| (false, &query[..end], end))
}

/// `^(?<left>[^<>=]+?)\s*(?<op><=|>=|<|>|=)\s*(?<right>[^<>=]+?)(?:\s*(?<op2><=|<)\s*(?<right2>[^<>=]+))?$`.
fn media_range(f: &str) -> Option<(&str, &str, &str, Option<(&str, &str)>)> {
    let is_op = |c: u8| c == b'<' || c == b'>' || c == b'=';
    let b = f.as_bytes();
    let p = b.iter().position(|&c| is_op(c))?;
    if p == 0 {
        return None;
    }
    let left = &f[..p];
    let oplen = if b.get(p + 1) == Some(&b'=') && b[p] != b'=' { 2 } else { 1 };
    let op = &f[p..p + oplen];
    let rest = &f[p + oplen..];
    let rb = rest.as_bytes();
    match rb.iter().position(|&c| is_op(c)) {
        None => {
            if rest.is_empty() {
                return None;
            }
            Some((left, op, rest, None))
        }
        Some(q) => {
            let right = &rest[..q];
            if right.is_empty() || rb[q] != b'<' {
                return None;
            }
            let op2len = if rb.get(q + 1) == Some(&b'=') { 2 } else { 1 };
            let op2 = &rest[q..q + op2len];
            let right2 = &rest[q + op2len..];
            if right2.is_empty() || right2.bytes().any(is_op) {
                return None;
            }
            Some((left, op, right, Some((op2, right2))))
        }
    }
}

/// How deep the conditions of a media or feature query nest (parentheses and `not`): the bound of CSS syntax's nesting
/// (`css_parser::MAX_NESTING`). Past it the whole query is false, as Blink takes a query it cannot read (`not all`);
/// Blink has no bound of its own (its readers recurse), this one keeps a query nesting a million on a stack of 1 MiB and
/// its time linear (each level reads its text again) (audit of 2026-11-25, C1).
pub const MAX_CONDITION_DEPTH: usize = crate::css_parser::MAX_NESTING;

/// A query nested past `MAX_CONDITION_DEPTH`: the whole query is false.
struct TooDeep;

/// How many segments a layer's name has at most (`a.b.c` has three, the layers it is nested in counted): past it the
/// @layer rule is dropped, its rules with it (an @import's layer() too). Blink has no bound; each prefix of a name is a
/// layer, registered once per segment: `@layer a.a.….a` of 6 KB overflowed the stack in a recursion, and 40 KB took 1.5 GB
/// in the C# (audit of 2026-11-25, N1). The C# CssCascade.MaxLayerSegments.
pub const MAX_LAYER_SEGMENTS: usize = 64;

/// Feature queries; false past `MAX_CONDITION_DEPTH`.
pub fn supports(condition: &str) -> bool {
    supports_at(condition, 0).unwrap_or(false)
}

/// `CSS.supports(property, value)` (CSS Conditional 3, §8.1): the property one the engine knows by that name (any case;
/// a custom property's name as it is) and the value one it keeps for it, as `@supports (property: value)` answers;
/// the value alone, never a condition (`red) or (display: grid` is no colour). The host answers the bridge's
/// `CSS.supports` with this and `supports`, so that a script and a style sheet asking the same hear the same.
pub fn supports_declaration(property: &str, value: &str) -> bool {
    // A declaration's value: no `;` or `!` outside a block, every bracket closed by its own (a custom property's may
    // hold `{}`, no other's).
    let custom = property.starts_with("--");
    let b = value.as_bytes();
    let mut open: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            quote @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != quote {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'\\' => i += 1,
            b'(' => open.push(b')'),
            b'[' => open.push(b']'),
            b'{' if custom => open.push(b'}'),
            c @ (b')' | b']' | b'}') if open.last() == Some(&c) => {
                open.pop();
            }
            b')' | b']' | b'{' | b'}' => return false,
            b';' | b'!' if open.is_empty() => return false,
            _ => {}
        }
        i += 1;
    }
    if !open.is_empty() {
        return false;
    }
    if custom {
        return true;
    }
    validity::is_valid(&property.to_ascii_lowercase(), &value.trim().lower_invariant())
}

/// A feature query `nesting` conditions inside the outer one. Every part is read, as Blink reads the whole condition
/// before it answers: one too deep anywhere makes the whole query false.
fn supports_at(condition: &str, nesting: usize) -> Result<bool, TooDeep> {
    if nesting >= MAX_CONDITION_DEPTH {
        return Err(TooDeep);
    }
    let text = condition.trim();
    let tb = text.as_bytes();
    if tb.len() > 3 && tb[..3].eq_ignore_ascii_case(b"not") && text[3..].chars().next().is_some_and(|c| c.is_whitespace() || c == '(') {
        return Ok(!supports_at(&text[3..], nesting + 1)?);
    }
    let Some((parts, joins)) = supports_parts(text) else { return Ok(false) };
    let distinct: HashSet<&String> = joins.iter().collect();
    if parts.is_empty() || distinct.len() > 1 {
        return Ok(false);
    }
    let is_or = joins.first().map(String::as_str) == Some("or");
    let tested = parts.iter().map(|part| supports_part(part, nesting)).collect::<Result<Vec<bool>, TooDeep>>()?;
    Ok(if is_or { tested.iter().any(|&t| t) } else { tested.iter().all(|&t| t) })
}

/// An @supports condition's parts (a function with its name, or what is inside bare parentheses) and the `and` or `or`
/// words between them; None when a part has no parenthesis.
fn supports_parts(text: &str) -> Option<(Vec<String>, Vec<String>)> {
    let tb = text.as_bytes();
    let mut parts: Vec<String> = Vec::new();
    let mut joins: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tb.len() {
        while let Some(c) = text[i..].chars().next().filter(|c| c.is_whitespace()) {
            i += c.len_utf8();
        }
        if i >= tb.len() {
            break;
        }
        let open = text[i..].find('(').map(|p| p + i)?;
        let word = text[i..open].trim().lower_invariant();
        if word == "and" || word == "or" {
            joins.push(word);
            i = open;
            continue;
        }
        let end = closing_parenthesis(tb, open);
        let inside = &text[open + 1..end.min(tb.len())];
        parts.push(if word.is_empty() { inside.to_string() } else { format!("{word}({inside})") });
        i = end + 1;
    }
    Some((parts, joins))
}

/// One part of an @supports condition: `selector()`, a nested condition, or a declaration (`font-tech()` and
/// `font-format()` false).
fn supports_part(part: &str, nesting: usize) -> Result<bool, TooDeep> {
    let p = part.trim();
    let lower = p.to_ascii_lowercase();
    if lower.starts_with("selector(") {
        return Ok(p.len() >= 10 && selector::parse(&p[9..p.len() - 1], false).is_ok());
    }
    if lower.starts_with("font-tech(") || lower.starts_with("font-format(") {
        return Ok(false);
    }
    if p.starts_with('(') || lower.starts_with("not") {
        return supports_at(p, nesting + 1);
    }
    let Some(colon) = p.find(':') else { return Ok(false) };
    let property = p[..colon].trim().lower_invariant();
    let value = p[colon + 1..].trim().lower_invariant();
    Ok(property.starts_with("--") || validity::is_valid(&property, &value))
}

/// Whether a selector names a state on a compound before its last one (an ancestor's or a sibling's state), or in a
/// selector nested in one of its compounds that does: a state on its last compound is the element's own.
fn state_on_ancestor(selector: &Complex) -> bool {
    let last = selector.compounds.len().saturating_sub(1);
    for (i, compound) in selector.compounds.iter().enumerate() {
        for part in &compound.parts {
            let Simple::Pseudo(pseudo) = part else { continue };
            let nested_state = pseudo.selectors.as_ref().is_some_and(|l| l.selectors.iter().any(selector::uses_state));
            if i < last && (selector::is_state(&pseudo.name) || nested_state) {
                return true;
            }
            if pseudo.selectors.as_ref().is_some_and(|l| l.selectors.iter().any(state_on_ancestor)) {
                return true;
            }
        }
    }
    false
}

/// Numbers by name, every name's in one array, in the order they were given. A `Vec` a name cost VS Code's style
/// sheets 28,601 blocks and 1.6 MB in the rule indexes, and 25,803 blocks and 2.2 MB in the invalidation index (a
/// window's malloc recorded at rest, 2026-11-30): most hold one to three numbers, in malloc's smallest blocks or in a
/// `Vec`'s first four places.
#[derive(Default)]
struct Lists {
    /// Each name's list: where it starts in `items`, and its length.
    by_name: HashMap<selector::Name, (u32, u32)>,
    items: Box<[u32]>,
}

impl Lists {
    fn new(lists: HashMap<selector::Name, Vec<u32>>) -> Lists {
        let mut items = Vec::with_capacity(lists.values().map(Vec::len).sum());
        let mut by_name = HashMap::with_capacity(lists.len());
        for (name, list) in lists {
            by_name.insert(name, (items.len() as u32, list.len() as u32));
            items.extend_from_slice(&list);
        }
        Lists { by_name, items: items.into_boxed_slice() }
    }

    fn get(&self, name: &str) -> Option<&[u32]> {
        self.get_key_value(name).map(|(_, list)| list)
    }

    /// `old`'s lists cut before their first number from `kept` on, each followed by its name's list in `added` with
    /// `offset` added to each number (in order, as each list is: `old`'s numbers kept are below `kept`, and those
    /// added from `kept` on).
    fn rebased(old: &Lists, kept: u32, added: &Lists, offset: u32) -> Lists {
        let mut items: Vec<u32> = Vec::with_capacity(old.items.len() + added.items.len());
        let mut by_name = HashMap::with_capacity(old.by_name.len() + added.by_name.len());
        let slice = |(at, len): (u32, u32)| -> std::ops::Range<usize> { at as usize..(at + len) as usize };
        for (name, &place) in &old.by_name {
            let start = items.len();
            let list = &old.items[slice(place)];
            items.extend_from_slice(&list[..list.partition_point(|&i| i < kept)]);
            if let Some(more) = added.get(name) {
                items.extend(more.iter().map(|&i| i + offset));
            }
            if items.len() > start {
                by_name.insert(name.clone(), (start as u32, (items.len() - start) as u32));
            }
        }
        for (name, &place) in &added.by_name {
            if !old.by_name.contains_key(name) {
                let start = items.len();
                items.extend(added.items[slice(place)].iter().map(|&i| i + offset));
                by_name.insert(name.clone(), (start as u32, (items.len() - start) as u32));
            }
        }
        Lists { by_name, items: items.into_boxed_slice() }
    }

    fn get_key_value(&self, name: &str) -> Option<(&selector::Name, &[u32])> {
        let (name, &(at, len)) = self.by_name.get_key_value(name)?;
        Some((name, &self.items[at as usize..(at + len) as usize]))
    }
}

/// Rules found by the last compound of their selector: its id, else a class, else its tag, else anywhere.
struct RuleIndex {
    /// The entries indexed, by their place in the cascade's list.
    rules: Vec<usize>,
    /// The places in `rules` of the rules whose last compound names each id, class, type; and of the others.
    by_id: Lists,
    by_class: Lists,
    by_tag: Lists,
    anywhere: Box<[u32]>,
    /// The rules of a crowded bucket (past `CROWDED` rules naming ancestors) that name ancestors, out of its list and
    /// found by one of the ancestors they need instead (`under`), each bucket by its kind (0 id, 1 class, 2 type, 3
    /// anywhere) and name: four hundred `.row .uN:hover > span` were each tried against every span of a page, and its
    /// 24,000 spans spent 29 million of the matching's budget (the worst-case bench of 2026-12-10).
    under: [HashMap<selector::Name, HashMap<u64, Box<[u32]>>>; 4],
    /// The keys of the last parent's ancestors (`ancestor_keys_of`): its children come one after the other. With the
    /// pass they were read in (`selector::pass_number`): a parent's classes may change before the next, or its id be
    /// another element's (kept until now, a parent's keys missed the class a script gave it, and a crowded bucket's
    /// rules naming it).
    last_ancestors: RefCell<Option<(u64, ElementId, Rc<[u64]>)>>,
}

/// How many rules naming ancestors a bucket holds before they are found by their ancestors.
const CROWDED: usize = 16;

thread_local! {
    /// LF_TRACE_SHEETS: the time the cascade's indexes built since `take_index_ms` took.
    static INDEX_MS: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// LF_TRACE_SHEETS: how long the cascade's indexes (its rules', its state and conditional rules', its invalidation's)
/// built on this thread since the last call took, in milliseconds.
pub fn take_index_ms() -> f64 {
    INDEX_MS.with(|c| c.replace(0.0))
}

fn add_index_ms(since: std::time::Instant) {
    INDEX_MS.with(|c| c.set(c.get() + since.elapsed().as_secs_f64() * 1000.0));
}

impl RuleIndex {
    fn new(entries: &[Rc<Entry>], rules: Vec<usize>) -> RuleIndex {
        let (mut by_id, mut by_class, mut by_tag, mut anywhere) =
            (HashMap::<selector::Name, Vec<u32>>::new(), HashMap::<selector::Name, Vec<u32>>::new(), HashMap::<selector::Name, Vec<u32>>::new(), Vec::new());
        let mut buckets: Vec<(u8, selector::Name)> = Vec::with_capacity(rules.len());
        // How many rules' last compounds name each class: a rule goes under the rarest class of its last compound (an
        // element must have them all), `.codicon.codicon-gear` under codicon-gear, not under codicon, which VS Code's
        // hundreds of icon rules name: its buttons were each tried against 400 rules.
        let mut named: HashMap<&selector::Name, usize> = HashMap::new();
        for &r in &rules {
            for p in &entries[r].selector.compounds.last().unwrap().parts {
                if let Simple::Class(n) = p {
                    *named.entry(n).or_default() += 1;
                }
            }
        }
        for &r in &rules {
            let last = entries[r].selector.compounds.last().unwrap();
            let id = last.parts.iter().find_map(|p| if let Simple::Id(n) = p { Some(n) } else { None });
            let class = last
                .parts
                .iter()
                .filter_map(|p| if let Simple::Class(n) = p { Some(n) } else { None })
                .min_by_key(|n| named.get(n).copied().unwrap_or(0));
            let ty = last.parts.iter().find_map(|p| if let Simple::Type(n) = p { (&**n != "*").then_some(n) } else { None });
            let bucket = if let Some(id) = id {
                (0, id.clone())
            } else if let Some(class) = class {
                (1, class.clone())
            } else if let Some(ty) = ty {
                (2, ty.clone())
            } else {
                (3, selector::Name::from(""))
            };
            buckets.push(bucket);
        }
        drop(named);
        // Each crowded bucket's rules naming ancestors, each under the ancestor key the fewest of them need (an element
        // must have them all above it): `.row .u7:hover > span` under u7, not under row.
        let mut crowd: HashMap<&(u8, selector::Name), Vec<u32>> = HashMap::new();
        for (i, bucket) in buckets.iter().enumerate() {
            if !entries[rules[i]].ancestor_keys.is_empty() {
                crowd.entry(bucket).or_default().push(i as u32);
            }
        }
        crowd.retain(|_, list| list.len() > CROWDED);
        let mut under: HashMap<(u8, selector::Name), HashMap<u64, Vec<u32>>> = HashMap::new();
        let mut moved = vec![false; rules.len()];
        for (bucket, list) in &crowd {
            let mut needed: HashMap<u64, usize> = HashMap::new();
            for &i in list {
                for &key in entries[rules[i as usize]].ancestor_keys.iter() {
                    *needed.entry(key).or_default() += 1;
                }
            }
            let keyed = under.entry((*bucket).clone()).or_default();
            for &i in list {
                let keys = &entries[rules[i as usize]].ancestor_keys;
                let key = *keys.iter().min_by_key(|k| (needed[k], **k)).unwrap();
                keyed.entry(key).or_default().push(i);
                moved[i as usize] = true;
            }
        }
        drop(crowd);
        for (i, (kind, name)) in buckets.into_iter().enumerate() {
            if moved[i] {
                continue;
            }
            let i = i as u32;
            match kind {
                0 => by_id.entry(name).or_default().push(i),
                1 => by_class.entry(name).or_default().push(i),
                2 => by_tag.entry(name).or_default().push(i),
                _ => anywhere.push(i),
            }
        }
        let mut split: [HashMap<selector::Name, HashMap<u64, Box<[u32]>>>; 4] = Default::default();
        for ((kind, name), keyed) in under {
            split[kind as usize].insert(name, keyed.into_iter().map(|(k, l)| (k, l.into_boxed_slice())).collect());
        }
        RuleIndex {
            rules,
            by_id: Lists::new(by_id),
            by_class: Lists::new(by_class),
            by_tag: Lists::new(by_tag),
            anywhere: anywhere.into(),
            under: split,
            last_ancestors: RefCell::new(None),
        }
    }

    /// The index of `entries` whose first `alike` are those `old` indexed (the same rules in the same places): `old`'s
    /// rules before `alike`, in their buckets, then `added` (the rules from `alike` on that this index holds, in order)
    /// indexed alone, as `new` would. A rule is found by any id, class or type its last compound names and any ancestor
    /// key it needs: their buckets may be others than a new index would choose, not the rules each element's candidates
    /// are (sorted by their places, which are those a new index gives them).
    fn rebased(old: &RuleIndex, entries: &[Rc<Entry>], alike: usize, added: Vec<usize>) -> RuleIndex {
        let kept = old.rules.partition_point(|&r| r < alike);
        let new = RuleIndex::new(entries, added);
        let offset = kept as u32;
        let cut = |list: &[u32]| list[..list.partition_point(|&i| i < offset)].to_vec();
        let mut rules = old.rules[..kept].to_vec();
        rules.extend_from_slice(&new.rules);
        let mut anywhere = cut(&old.anywhere);
        anywhere.extend(new.anywhere.iter().map(|&i| i + offset));
        let mut under: [HashMap<selector::Name, HashMap<u64, Box<[u32]>>>; 4] = Default::default();
        for (kind, (old_keyed, new_keyed)) in old.under.iter().zip(new.under).enumerate() {
            for (name, keyed) in old_keyed {
                let lists: HashMap<u64, Box<[u32]>> =
                    keyed.iter().map(|(&key, list)| (key, cut(list).into_boxed_slice())).filter(|(_, list)| !list.is_empty()).collect();
                if !lists.is_empty() {
                    under[kind].insert(name.clone(), lists);
                }
            }
            for (name, keyed) in new_keyed {
                let lists = under[kind].entry(name).or_default();
                for (key, list) in keyed {
                    let mut merged = lists.remove(&key).map(Vec::from).unwrap_or_default();
                    merged.extend(list.iter().map(|&i| i + offset));
                    lists.insert(key, merged.into_boxed_slice());
                }
            }
        }
        RuleIndex {
            rules,
            by_id: Lists::rebased(&old.by_id, offset, &new.by_id, offset),
            by_class: Lists::rebased(&old.by_class, offset, &new.by_class, offset),
            by_tag: Lists::rebased(&old.by_tag, offset, &new.by_tag, offset),
            anywhere: anywhere.into(),
            under,
            last_ancestors: RefCell::new(None),
        }
    }

    /// The keys of `element`'s ancestors (its parent up to the document: types, ids and classes, as the ancestor
    /// filter has them), sorted, each once; the last parent's kept for its next child.
    fn ancestor_keys_of(&self, dom: &Dom, element: ElementId) -> Rc<[u64]> {
        let Some(parent) = dom[element].parent else { return Rc::from([]) };
        let pass = selector::pass_number();
        if let Some((read_in, known, keys)) = &*self.last_ancestors.borrow()
            && *read_in == pass
            && *known == parent
        {
            return keys.clone();
        }
        let mut keys: Vec<u64> = Vec::new();
        let mut at = Some(parent);
        while let Some(a) = at {
            let e = &dom[a];
            keys.push(selector::ancestor_key(0, e.local_name()));
            if let Some(id) = e.id() {
                keys.push(selector::ancestor_key(1, id));
            }
            if let Some(classes) = e.attr("class") {
                keys.extend(class_words(classes).map(|c| selector::ancestor_key(2, c)));
            }
            at = e.parent;
        }
        keys.sort_unstable();
        keys.dedup();
        let keys: Rc<[u64]> = keys.into();
        *self.last_ancestors.borrow_mut() = Some((pass, parent, keys.clone()));
        keys
    }

    /// The rules of a crowded bucket whose ancestor key `element`'s ancestors have, each called with `f`.
    fn under<'a>(&'a self, dom: &Dom, element: ElementId, kind: u8, name: &str, ancestors: &mut Option<Rc<[u64]>>, mut f: impl FnMut(&'a [u32])) {
        let Some(keyed) = self.under[kind as usize].get(name) else { return };
        let keys = ancestors.get_or_insert_with(|| self.ancestor_keys_of(dom, element));
        for key in keys.iter() {
            if let Some(list) = keyed.get(key) {
                f(list);
            }
        }
    }

    fn distinct_classes(dom: &Dom, element: ElementId) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        if let Some(classes) = dom[element].attr("class") {
            for n in class_words(classes) {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        names
    }

    /// The rules whose last compound may match `element`, in order (the entries' own indices).
    fn candidates(&self, dom: &Dom, element: ElementId) -> Vec<usize> {
        let mut found: Vec<u32> = Vec::new();
        let mut ancestors = None;
        if let Some(id) = dom[element].id() {
            if let Some(ids) = self.by_id.get(id) {
                found.extend_from_slice(ids);
            }
            self.under(dom, element, 0, id, &mut ancestors, |l| found.extend_from_slice(l));
        }
        for name in Self::distinct_classes(dom, element) {
            if let Some(named) = self.by_class.get(name) {
                found.extend_from_slice(named);
            }
            self.under(dom, element, 1, name, &mut ancestors, |l| found.extend_from_slice(l));
        }
        let tag = dom[element].local_name();
        if let Some(tagged) = self.by_tag.get(tag) {
            found.extend_from_slice(tagged);
        }
        self.under(dom, element, 2, tag, &mut ancestors, |l| found.extend_from_slice(l));
        found.extend_from_slice(&self.anywhere);
        self.under(dom, element, 3, "", &mut ancestors, |l| found.extend_from_slice(l));
        found.sort_unstable();
        found.into_iter().map(|i| self.rules[i as usize]).collect()
    }

    /// The rules that may apply to `element` in some state (its states unknown), in order (indices in this index).
    fn may_match(&self, entries: &[Rc<Entry>], dom: &Dom, element: ElementId) -> Vec<usize> {
        if self.rules.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<usize> = Vec::new();
        let state = MatchState { any_state: true, ..selector::state() };
        // The ancestor filter, as `Cascade::cascade` has it: a rule whose ancestors' types, ids or classes the element's
        // ancestors lack is not tried (those keys name no state: `.a:hover .b` needs an `.a` above in any state).
        let mut ancestors = None;
        selector::with_state(state, || {
            let mut try_bucket = |bucket: Option<&[u32]>| {
                for &i in bucket.unwrap_or_default() {
                    let i = i as usize;
                    match may_match_rule(&entries[self.rules[i]], dom, element, &mut ancestors) {
                        None => break,
                        Some(true) => found.push(i),
                        Some(false) => {}
                    }
                }
            };
            let mut keys = None;
            let mut lists: Vec<&[u32]> = Vec::new();
            if let Some(id) = dom[element].id() {
                lists.extend(self.by_id.get(id));
                self.under(dom, element, 0, id, &mut keys, |l| lists.push(l));
            }
            for name in Self::distinct_classes(dom, element) {
                lists.extend(self.by_class.get(name));
                self.under(dom, element, 1, name, &mut keys, |l| lists.push(l));
            }
            let tag = dom[element].local_name();
            lists.extend(self.by_tag.get(tag));
            self.under(dom, element, 2, tag, &mut keys, |l| lists.push(l));
            lists.push(&self.anywhere);
            self.under(dom, element, 3, "", &mut keys, |l| lists.push(l));
            for list in lists {
                try_bucket(Some(list));
            }
        });
        found.sort_unstable();
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::{parse, DOCUMENT};

    /// The texts a seed's states hold of their own (each once, however many states share them).
    fn gathered_held(seed: &CascadeSeed) -> usize {
        fn count<T: Clone>(chain: &Option<Rc<Gathered<T>>>, seen: &mut HashSet<usize>) -> usize {
            let mut held = 0;
            let mut at = chain.as_ref();
            while let Some(link) = at {
                if !seen.insert(Rc::as_ptr(link) as usize) {
                    break;
                }
                held += link.own.len();
                at = link.prev.as_ref();
            }
            held
        }
        let mut seen: HashSet<usize> = HashSet::new();
        seed.states.iter().map(|state| count(&state.warnings, &mut seen) + count(&state.unsupported, &mut seen) + count(&state.layers, &mut seen)).sum()
    }

    /// The audit of main's merge 2, S5: 600 stylesheets of 200 layers each made the seed's states hold 72 million layer
    /// entries (each state the tables whole). Each layer is held once now, by the state of the stylesheet that
    /// registered it; a cascade made again from the seed has the same layers, ids and order as one made whole; past
    /// SEED_HELD_AT_MOST (20,000 in tests) the seed keeps nothing and says why, the cascades still right.
    #[test]
    fn a_seeds_states_hold_each_layer_once_and_the_seed_keeps_nothing_past_its_budget() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let sheet = |i: usize, layers: usize| {
            let mut css = String::new();
            for k in 0..layers {
                css.push_str(&format!("@layer s{i}l{k}.inner {{ .x{i}-{k} {{ color: red }} }} "));
            }
            css.push_str(&format!("@layer {{ .anon{i} {{ color: blue }} }} p:bogus{i} {{ color: red }} ns{i}|p {{ color: green }} nsdup|q {{ color: green }}"));
            SheetInput { css: css.into(), origin: Origin::Author, source: format!("s{i}.css"), media: None }
        };
        let (n, layers) = (60, 20);
        let inputs: Vec<SheetInput> = (0..n).map(|i| sheet(i, layers)).collect();
        let seed = RefCell::new(CascadeSeed::default());
        let mut first = Cascade::new(media, None);
        first.add_all(inputs.clone(), Some(&seed));
        assert_eq!(first.layer_journal.len(), n * (layers * 2 + 1), "two layers each (a.inner), and an anonymous one a stylesheet");
        let held = gathered_held(&seed.borrow());
        assert_eq!(held, first.layer_journal.len() + first.warnings.len() + first.unsupported.len(), "each held once, not {held}");
        assert_eq!(seed.borrow().states.last().unwrap().held, held);
        // The last stylesheet changed: the layers made again from the seed are those of a cascade made whole.
        let mut changed = inputs.clone();
        changed[n - 1] = sheet(999, 3);
        let mut again = Cascade::new(media, None);
        again.add_all(changed.clone(), Some(&seed));
        let mut whole = Cascade::new(media, None);
        whole.add_all(changed.clone(), None);
        assert_eq!(again.layer_ids, whole.layer_ids);
        assert_eq!(again.layer_paths, whole.layer_paths);
        assert_eq!(again.layer_journal, whole.layer_journal);
        assert_eq!((again.anonymous, again.order), (whole.anonymous, whole.order));
        assert_eq!(again.unsupported_journal, whole.unsupported_journal);
        assert_eq!(again.warnings, whole.warnings);
        assert!(seed.borrow().dropped.is_none());
        // Past the budget: the seed keeps nothing, says why; a cascade made after it is still the whole one's.
        let many: Vec<SheetInput> = (0..400).map(|i| sheet(i, 30)).collect();
        let big = RefCell::new(CascadeSeed::default());
        // (A seed that holds states first: past the budget they go too.)
        Cascade::new(media, None).add_all(many[..10].to_vec(), Some(&big));
        assert!(!big.borrow().states.is_empty() && big.borrow().dropped.is_none());
        let mut over = Cascade::new(media, None);
        over.add_all(many.clone(), Some(&big));
        assert!(big.borrow().dropped.is_some());
        assert!(big.borrow().states.is_empty() && big.borrow().inputs.is_empty());
        let mut after = Cascade::new(media, None);
        after.add_all(many.clone(), Some(&big));
        let mut alone = Cascade::new(media, None);
        alone.add_all(many, None);
        assert_eq!(after.layer_paths, alone.layer_paths);
        assert_eq!(after.warnings, alone.warnings);
    }

    /// The second-pass audit of sheet-reload 9e5ca33, S5: 1,200 stylesheets with a warning each (and an unsupported
    /// feature) made the seed and its snapshots hold every state's warnings whole: 705 MB. Each warning is now held
    /// once, by the state of the stylesheet that gave it; a snapshot shares the states; a cascade made again from the
    /// seed has the same warnings and features as one made whole.
    #[test]
    fn a_seeds_states_hold_each_warning_once_and_its_snapshots_share_them() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let n = 300;
        let inputs: Vec<SheetInput> = (0..n)
            .map(|i| SheetInput { css: format!("p:bogus{i} {{ color: red }} .x{i} {{ color: blue }} ns{i}|p {{ color: green }}").into(), origin: Origin::Author, source: format!("s{i}.css"), media: None })
            .collect();
        let seed = RefCell::new(CascadeSeed::default());
        let mut first = Cascade::new(media, None);
        first.add_all(inputs.clone(), Some(&seed));
        assert!(first.warnings.len() >= n, "a warning a stylesheet: {}", first.warnings.len());
        assert!(first.unsupported.len() >= n, "an unsupported selector a stylesheet: {}", first.unsupported.len());
        let held = gathered_held(&seed.borrow());
        assert_eq!(held, first.warnings.len() + first.unsupported.len(), "each text held once, not {held}");
        // A snapshot shares the states.
        let snapshot = seed.borrow().snapshot();
        assert!(snapshot.states.iter().zip(&seed.borrow().states).all(|(a, b)| Rc::ptr_eq(a, b)));
        // The last stylesheet changed: the cascade made again from the seed has the warnings a whole one has.
        let mut changed = inputs.clone();
        changed[n - 1] = SheetInput { css: "p:other { color: red }".into(), origin: Origin::Author, source: "last.css".into(), media: None };
        let mut again = Cascade::new(media, None);
        again.add_all(changed.clone(), Some(&seed));
        let mut whole = Cascade::new(media, None);
        whole.add_all(changed, None);
        assert_eq!(again.warnings, whole.warnings);
        assert_eq!(again.unsupported, whole.unsupported);
        assert_eq!(gathered_held(&seed.borrow()), again.warnings.len() + again.unsupported.len());
        // A chain of many links drops without a deep recursion.
        let mut long: Option<Rc<Gathered<String>>> = None;
        for i in 0..200_000 {
            long = Gathered::after(&long, vec![i.to_string()]);
        }
        drop(long);
    }

    /// A cascade made again from the seed had none of the @keyframes of the stylesheets it shared with the seed's last
    /// compilation: a script's `<style>`, whatever it said, made the page's @keyframes seem removed, and every element
    /// animated by them was restyled without its animations (FrogLight froze a page's CSS animation for good at the
    /// first stylesheet added after load). Made again from the seed, with a stylesheet more or with the same ones, the
    /// cascade has the @keyframes a cascade made whole has, the last of a name winning, and no @keyframes changed.
    #[test]
    fn a_cascade_made_again_from_its_seed_keeps_the_keyframes_of_the_stylesheets_it_shares() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let sheet = |source: &str, css: &str| SheetInput { css: css.into(), origin: Origin::Author, source: source.into(), media: None };
        let inputs = vec![
            sheet("a.css", "@keyframes slide { from { transform: translateX(40px) } to { transform: translateX(680px) } } .dot { animation: slide 2s }"),
            sheet("b.css", "@keyframes fade { from { opacity: 0 } to { opacity: 1 } } @keyframes slide { to { left: 10px } }"),
        ];
        let seed = RefCell::new(CascadeSeed::default());
        let mut first = Cascade::new(media, None);
        first.add_all(inputs.clone(), Some(&seed));
        assert_eq!(first.keyframes.len(), 2);
        // A stylesheet added (`<style>.nothing{color:red}</style>`): the first two shared with the seed.
        let mut added = inputs.clone();
        added.push(sheet("c.css", ".nothing { color: red }"));
        let mut again = Cascade::new(media, None);
        again.add_all(added.clone(), Some(&seed));
        let mut whole = Cascade::new(media, None);
        whole.add_all(added.clone(), None);
        assert_eq!(again.keyframes, whole.keyframes);
        assert!(!again.changed_since(&first).inline_animation, "no @keyframes changed");
        // The same stylesheets once more: all of them shared.
        let mut same = Cascade::new(media, None);
        same.add_all(added, Some(&seed));
        assert_eq!(same.keyframes, whole.keyframes);
    }

    /// A cascade made again from its seed (a stylesheet a script added) has the @property registrations, the
    /// @starting-style rules and the @counter-style rules of the stylesheets it shares: without them its registrations
    /// seemed changed, and every element of the page was restyled (VS Code's workbench, twice a start).
    #[test]
    fn a_cascade_made_again_from_its_seed_keeps_the_property_starting_and_counter_style_rules() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let sheet = |source: &str, css: &str| SheetInput { css: css.into(), origin: Origin::Author, source: source.into(), media: None };
        let inputs = vec![
            sheet("a.css", "@property --angle { syntax: '<angle>'; inherits: false; initial-value: 0deg } .a { color: red }"),
            sheet(
                "b.css",
                "@starting-style { .b { opacity: 0 } } @counter-style thumbs { system: cyclic; symbols: '+'; suffix: ' ' } \
                 @property --size { syntax: '<length>'; inherits: true; initial-value: 4px }",
            ),
        ];
        let seed = RefCell::new(CascadeSeed::default());
        let mut first = Cascade::new(media, None);
        first.add_all(inputs.clone(), Some(&seed));
        assert_eq!((first.registered.len(), first.starting.len(), first.counter_styles.len()), (2, 1, 1));
        let mut added = inputs.clone();
        added.push(sheet("c.css", ".nothing { color: red }"));
        let mut again = Cascade::new(media, None);
        again.add_all(added.clone(), Some(&seed));
        let mut whole = Cascade::new(media, None);
        whole.add_all(added.clone(), None);
        assert_eq!(
            (&again.registered, &again.starting, &again.counter_styles),
            (&whole.registered, &whole.starting, &whole.counter_styles)
        );
        assert!(!again.changed_since(&first).all, "not every element restyled");
        // The same stylesheets once more: all of them shared.
        let mut same = Cascade::new(media, None);
        same.add_all(added, Some(&seed));
        assert_eq!((&same.registered, &same.starting, &same.counter_styles), (&whole.registered, &whole.starting, &whole.counter_styles));
    }

    #[test]
    fn cascade_orders_layers_and_media() {
        let dom = parse("<p id=x class=a style='color: green'>t</p>", false);
        let p = dom.find_by_id(DOCUMENT, "x").unwrap();
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add("p { color: red } @layer base { .a { color: blue !important } } @media (max-width: 500px) { #x { color: pink } } #x { margin: 0 }", Origin::Author, "a.css", None, None);
        let mut pseudo = Vec::new();
        let found = c.cascade(&dom, p, Some("color: green"), &mut pseudo);
        let values: Vec<String> = found.iter().map(|f| format!("{}:{}", f.declaration.property, f.declaration.value)).collect();
        assert_eq!(values, ["color:red", "margin:0", "color:green", "color:blue"]);
        assert_eq!(c.evaluate("screen and (min-width: 600px) and (orientation: landscape)"), Some(true));
        assert_eq!(c.evaluate("print, (400px <= width <= 700px)"), Some(false));
        assert_eq!(c.evaluate("not all and (monochrome)"), Some(true));
        assert!(supports("(display: grid) and (not (display: inline-grid))") == false);
        assert!(supports("selector(:is(a))"));
    }

    /// A colour property is one `@supports` and `CSS.supports` know, its value judged by the colour parser the paint path
    /// draws with: Tailwind 4 puts its translucent colours (`bg-danger-200/10`) behind `@supports (color: color-mix(in
    /// lab, red, red))`, and every colour property answered false (Claude desktop's error card drew its opaque fallback).
    #[test]
    fn colour_properties_are_supported_with_the_colours_the_engine_reads() {
        assert!(supports("(color:color-mix(in lab, red, red))"));
        assert!(supports("(color: red)"));
        assert!(supports("(background-color: hsl(0 56.2% 45.4% / 1))"));
        assert!(supports("(color: lab(50% 0 0)) and (color: oklch(0.5 0.1 120))"));
        assert!(supports("(border-color: red #fff transparent currentcolor)"));
        assert!(supports("(color: var(--x))"));
        assert!(supports("(caret-color: auto)"));
        assert!(!supports("(color: notacolor)"));
        assert!(!supports("(color: 12px)"));
        assert!(!supports("(background-color: red blue)"));
        assert!(!supports("(border-color: red red red red red)"));
        assert!(supports_declaration("color", "color-mix(in oklab, red 10%, transparent)"));
        assert!(!supports_declaration("outline-color", "solid"));
    }

    /// A media length may be a math function (MDN's layout: `(width < calc(1rem * 2 + (15rem + 2rem) * 2 + 31rem))`,
    /// 1072 px): evaluated with a media query's units (em and rem 16 px, vw and vh the window's), in a range, in
    /// min-/max- forms and in `or`; one that cannot be evaluated makes its feature false, as any length this does not
    /// read, and a nesting past the math parser's bound does not overflow.
    #[test]
    fn a_media_length_may_be_a_math_function() {
        let at = |width: f64| Cascade::new(Media { width, height: 600.0, dark: false, scripting: true }, None);
        let mdn = "(width < calc(1rem * 2 + (15rem + 2rem) * 2 + 31rem))";
        assert_eq!(at(1000.0).evaluate(mdn), Some(true), "1000 px is under 1072 px");
        assert_eq!(at(1071.0).evaluate(mdn), Some(true));
        assert_eq!(at(1072.0).evaluate(mdn), Some(false));
        assert_eq!(at(1200.0).evaluate(mdn), Some(false));
        assert_eq!(at(1200.0).evaluate("(width >= calc(1rem * 2 + (15rem + 2rem) * 2 + 31rem))"), Some(true));
        assert_eq!(at(1000.0).evaluate("(width <= 769px) or (width < calc(1rem * 2 + 15rem + 2rem + 31rem))"), Some(false), "800 px");
        assert_eq!(at(790.0).evaluate("(width <= 769px) or (width < calc(1rem * 2 + 15rem + 2rem + 31rem))"), Some(true));
        assert_eq!(at(500.0).evaluate("(min-width: calc(20em + 10vw))"), Some(true), "320 + 50 px");
        assert_eq!(at(350.0).evaluate("(min-width: calc(20em + 10vw))"), Some(false), "320 + 35 px");
        assert_eq!(at(500.0).evaluate("(max-width: min(600px, 40rem))"), Some(true));
        assert_eq!(at(700.0).evaluate("(width <= max(600px, 50em))"), Some(true), "up to 800 px");
        assert_eq!(at(900.0).evaluate("(width <= max(600px, 50em))"), Some(false));
        assert_eq!(at(700.0).evaluate("(300px <= width <= calc(50em))"), Some(true), "300 to 800 px");
        assert_eq!(at(900.0).evaluate("(300px <= width <= calc(50em))"), Some(false));
        // (Not read: a function as the first thing of a feature, `(calc(10px * 30) <= width)`: its parenthesis is taken
        // for a nested condition's. False, as before.)
        assert_eq!(at(700.0).evaluate("(calc(10px * 30) <= width)"), Some(false));
        // Not a length: false, as before.
        for bad in ["(width < calc(1rem * ))", "(width < calc(10px + 5%))", "(width < calc(3))", "(width < calc(1furlong * 2))", "(width < calc(1px / 0))"] {
            assert_eq!(at(1000.0).evaluate(bad), Some(false), "{bad}");
        }
        // (A unit that is none is not a pixel: the query that would be true with it taken for one is false.)
        assert_eq!(at(1000.0).evaluate("(width > calc(1furlong * 2))"), Some(false));
        assert_eq!(at(1000.0).evaluate("(min-width: calc(1furlong * 2))"), Some(false));
        let deep = format!("(width < calc({}1px{}))", "(".repeat(100_000), ")".repeat(100_000));
        assert_eq!(at(1000.0).evaluate(&deep), Some(false), "nested past any bound: false, no overflow");
    }

    #[test]
    fn a_rule_is_found_under_the_rarest_class_of_its_subject() {
        let dom = parse("<p id=x class='icon gear'>t</p><p id=y class='icon other'>u</p><div class=icon><p id=z class=gear>v</p></div>", false);
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add(
            ".icon { color: red } .icon.gear { color: blue } .icon .gear { margin: 0 } .icon.other { padding: 0 } .x, .icon { border: 0 } p.gear.icon { top: 0 }",
            Origin::Author,
            "a.css",
            None,
            None,
        );
        let mut found = |id: &str| {
            let e = dom.find_by_id(DOCUMENT, id).unwrap();
            let mut pseudo = Vec::new();
            let values: Vec<String> =
                c.cascade(&dom, e, None, &mut pseudo).iter().map(|f| format!("{}:{}", f.declaration.property, f.declaration.value)).collect();
            values
        };
        // Found from several buckets, in precedence order (specificity, then the style sheet's order).
        assert_eq!(found("x"), ["color:red", "border:0", "color:blue", "top:0"]);
        assert_eq!(found("y"), ["color:red", "border:0", "padding:0"]);
        assert_eq!(found("z"), ["margin:0"]);
        // `.icon.gear` and `p.gear.icon` under gear (3 subjects name it), not icon (5); `.icon.other` under other.
        let index = c.index.as_ref().unwrap();
        let rules_of = |class: &str| index.by_class.get(class).map_or(0, |r| r.len());
        assert_eq!((rules_of("icon"), rules_of("gear"), rules_of("other")), (2, 3, 1));
    }

    /// Blocks and bytes this thread holds from the allocator: what a structure built between two readings keeps.
    mod held {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static HELD: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
        }

        fn add(blocks: isize, bytes: isize) {
            let _ = HELD.try_with(|held| {
                let (b, n) = held.get();
                held.set((b + blocks, n + bytes));
            });
        }

        struct Counting;

        // SAFETY: the system's allocator, each call passed on; only counted.
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                let p = unsafe { System.alloc(layout) };
                if !p.is_null() {
                    add(1, layout.size() as isize);
                }
                p
            }
            unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
                let p = unsafe { System.alloc_zeroed(layout) };
                if !p.is_null() {
                    add(1, layout.size() as isize);
                }
                p
            }
            unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
                unsafe { System.dealloc(p, layout) };
                add(-1, -(layout.size() as isize));
            }
            unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
                let q = unsafe { System.realloc(p, layout, size) };
                if !q.is_null() {
                    add(0, size as isize - layout.size() as isize);
                }
                q
            }
        }

        #[global_allocator]
        static COUNTING: Counting = Counting;

        /// (blocks, bytes) held by this thread now.
        pub fn now() -> (isize, isize) {
            HELD.with(Cell::get)
        }
    }

    /// 3,000 rules whose subjects name 3,000 classes, under 1,000 ancestors' classes (VS Code's sheets name thousands of
    /// classes once or twice each): every class's list in one array. A `Vec` a name held a block each (28,601 blocks
    /// and 1.6 MB in a VS Code window's rule indexes, 25,803 and 2.2 MB in its invalidation index).
    #[test]
    fn the_rule_indexes_keep_their_lists_in_one_array() {
        let css: String = (0..3000).map(|i| format!(".c{} .x{i} {{ color: red }}\n", i % 1000)).collect();
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add(&css, Origin::Author, "a.css", None, None);
        let entries = c.entries.clone();
        let before = held::now();
        let index = RuleIndex::new(&entries, (0..entries.len()).collect());
        let (blocks, bytes) = (held::now().0 - before.0, held::now().1 - before.1);
        eprintln!("the rule index: {blocks} blocks, {bytes} bytes");
        assert!(blocks <= 12, "the rule index: {blocks} blocks, {bytes} bytes");
        // Each class's rules, in order.
        let list = |rules: Option<&[u32]>| rules.map(<[u32]>::to_vec);
        assert_eq!(list(index.by_class.get("x7")), Some(vec![7]));
        assert_eq!(list(index.by_class.get("x2999")), Some(vec![2999]));
        assert_eq!(list(index.by_class.get("c7")), None, "a class no subject names");
        let dom = parse("<div class=c7><p id=p class='x7 x1007'>t</p></div>", false);
        let p = dom.find_by_id(DOCUMENT, "p").unwrap();
        assert_eq!(index.candidates(&dom, p), [7, 1007]);
        drop(index);
        // The invalidation index: the rules naming each ancestor's class, and each subject's.
        let before = held::now();
        let reach = c.invalidation(&[(2, "c7".into())]);
        let (blocks, bytes) = (held::now().0 - before.0, held::now().1 - before.1);
        assert!(reach.classes.contains("x7") && reach.classes.contains("x1007") && reach.classes.contains("x2007"), "{reach:?}");
        assert!(!reach.classes.contains("x8"));
        eprintln!("the invalidation index and one reach: {blocks} blocks, {bytes} bytes");
        assert!(blocks <= 40, "the invalidation index and one reach: {blocks} blocks, {bytes} bytes");
        let named = c.invalidation_index.as_ref().unwrap();
        assert_eq!(list(named[1].get("c7")), Some(vec![7, 1007, 2007]));
        assert_eq!(named[1].get_key_value("x5").map(|(k, v)| (k.to_string(), v.to_vec())), Some(("x5".to_string(), vec![5])));
    }

    /// 400 rules `.row .uN:hover > span` and `.list .uN .label` (a page written as badly as it can be): each span and
    /// label is tried against the few its ancestors name, not against the 400 (each a step of the matching's budget,
    /// 24,000 spans past it), and still against every one they name, in order, with the uncrowded rules.
    #[test]
    fn a_crowded_buckets_rules_are_found_by_their_ancestors() {
        let mut css = String::from("span { color: red }
.x .label { color: blue }
");
        for i in 0..400 {
            css += &format!(".row .u{i}:hover > span {{ color: green }}
.list .u{i} .label {{ color: gray }}
");
        }
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add(&css, Origin::Author, "a.css", None, None);
        let entries = c.entries.clone();
        let index = RuleIndex::new(&entries, (0..entries.len()).collect());
        assert_eq!(index.by_tag.get("span").map(<[u32]>::to_vec), Some(vec![0]), "the span rule naming no ancestor stays");
        let dom = parse(
            "<div class='list row'><div class='u7 u300'><span id=s>t</span><i id=l class=label>u</i></div><b class=x><i id=m class=label>v</i></b></div>",
            false,
        );
        let at = |id| dom.find_by_id(DOCUMENT, id).unwrap();
        assert_eq!(index.candidates(&dom, at("s")), [0, 2 + 2 * 7, 2 + 2 * 300]);
        assert_eq!(index.candidates(&dom, at("l")), [3 + 2 * 7, 3 + 2 * 300], "`.x .label` with them, under x");
        assert_eq!(index.candidates(&dom, at("m")), [1]);
        // Any state: the same rules.
        assert_eq!(index.may_match(&entries, &dom, at("s")), [0, 2 + 2 * 7, 2 + 2 * 300]);
    }

    /// A cascade made again for style sheets that changed after its first rules (VS Code's `<style>` elements: one added
    /// before the last sheets, one at the end, the same sheets parsed again, the last taken out) takes the indexes the
    /// cascade before built for the rules alike, and finds what indexes built from nothing find: each element's
    /// declarations and the rules it may match in any state, its state and conditional rules, what a class's change
    /// reaches. (Its candidates may be more: a rule added is in its bucket's list, where a new index may find it by an
    /// ancestor.)
    #[test]
    fn a_cascade_made_again_takes_the_indexes_of_the_rules_alike() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let mut first = String::from("span { color: red }\n.x .label { color: blue }\n@media (min-width: 100px) { .label { color: teal } }\n");
        for i in 0..400 {
            first += &format!(".row .u{i}:hover > span {{ color: green }}\n.list .u{i} .label {{ color: gray }}\n");
        }
        let last = ".x:hover .label { color: navy }\n#s { color: black }\n";
        let more = ".row .u7:hover > span { color: olive }\n.u300 .label:focus { color: lime }\n@media (max-width: 2000px) { span.extra { color: pink } }\n";
        let made = |sheets: &[&str]| {
            let mut c = Cascade::new(media, None);
            for (i, css) in sheets.iter().enumerate() {
                c.add(css, Origin::Author, &format!("{i}.css"), None, None);
            }
            c
        };
        let dom = parse(
            "<div class='list row'><div class='u7 u300'><span id=s class=extra>t</span><i id=l class=label>u</i></div><b class=x><i id=m class=label>v</i></b></div>",
            false,
        );
        let elements: Vec<ElementId> = ["s", "l", "m"].iter().map(|id| dom.find_by_id(DOCUMENT, id).unwrap()).collect();
        let names = |set: &HashSet<selector::Name>| {
            let mut v: Vec<String> = set.iter().map(|n| n.to_string()).collect();
            v.sort();
            v
        };
        let found = |c: &mut Cascade| {
            let mut out = Vec::new();
            for &e in &elements {
                let mut pseudo = Vec::new();
                let declarations = c.cascade(&dom, e, None, &mut pseudo);
                let index = c.index.clone().unwrap();
                out.push(format!("{declarations:?} {pseudo:?} {:?}", index.may_match(&c.entries, &dom, e)));
                out.push(format!("{:?} {:?}", c.state_rules_for(&dom, e), c.conditions_for(&dom, e)));
            }
            for class in ["u7", "x", "label", "extra"] {
                let reach = c.invalidation(&[(2, class.to_string())]);
                out.push(format!("{} {} {:?} {:?} {:?}", reach.all, reach.siblings, names(&reach.tags), names(&reach.ids), names(&reach.classes)));
            }
            out
        };
        for sheets in [vec![first.as_str(), more, last], vec![first.as_str(), last, more], vec![first.as_str(), last], vec![first.as_str()]] {
            let mut before = made(&[first.as_str(), last]);
            let _ = found(&mut before);
            let mut kept = made(&sheets);
            kept.take_indexes_from(&before);
            assert!(
                kept.index.is_some() && kept.stateful.is_some() && kept.conditional.is_some() && kept.invalidation_index.is_some(),
                "{} sheets: the indexes taken",
                sheets.len()
            );
            assert_eq!(found(&mut kept), found(&mut made(&sheets)), "{} sheets", sheets.len());
        }
        // Mostly new rules: built from nothing, when first needed.
        let mut few = made(&[last]);
        let _ = found(&mut few);
        let mut many = made(&[last, first.as_str()]);
        many.take_indexes_from(&few);
        assert!(many.index.is_none());
    }

    /// An index's ancestor keys are read again in each pass: a parent whose class a script changed between two is found
    /// by the rules of a crowded bucket naming its new class.
    #[test]
    fn an_index_reads_the_ancestors_again_in_each_pass() {
        let mut css = String::new();
        for i in 0..40 {
            css += &format!(".open{i} .item {{ color: green }}\n");
        }
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add(&css, Origin::Author, "a.css", None, None);
        let index = RuleIndex::new(&c.entries, (0..c.entries.len()).collect());
        let window = selector::PageWindow::default();
        let mut dom = parse("<div id=p class=open1><i id=a class=item>a</i><i id=b class=item>b</i></div>", false);
        let (p, a, b) = (dom.find_by_id(DOCUMENT, "p").unwrap(), dom.find_by_id(DOCUMENT, "a").unwrap(), dom.find_by_id(DOCUMENT, "b").unwrap());
        {
            let _pass = selector::start_match_pass(&window, "test");
            assert_eq!(index.candidates(&dom, a), [1]);
        }
        dom[p].set_attr("class", "open2".to_string());
        let _pass = selector::start_match_pass(&window, "test");
        assert_eq!(index.candidates(&dom, b), [2]);
    }

    /// A rule keeps its selectors' text, its style sheet's name shared: VS Code's workbench sheet, a long address, was
    /// written again in each of its 10,000 rules' texts (1.3 MB). Diagnostics still name the rule `<sheet>: <selectors>`.
    #[test]
    fn a_rule_does_not_keep_its_style_sheets_name_again() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let css: String = (0..1000).map(|i| format!(".r{i} {{ color: red }}\n")).collect();
        let held_by = |sheet: &str| {
            let before = held::now();
            let mut c = Cascade::new(media, None);
            c.add(&css, Origin::Author, sheet, None, None);
            let held = held::now().1 - before.1;
            (held, c)
        };
        let long = format!("vscode-file://vscode-app/{}/workbench.desktop.main.css", "folder/".repeat(20));
        // The selectors' names are interned once, for every cascade: by the first.
        drop(held_by("warm.css"));
        let (short_held, _) = held_by("a.css");
        let (long_held, c) = held_by(&long);
        eprintln!("a long sheet name: {} bytes more", long_held - short_held);
        assert!(long_held - short_held < 1024, "a sheet's name of {} bytes cost {} bytes over 1,000 rules", long.len(), long_held - short_held);
        let text = c.entries[5].source().to_string();
        assert_eq!(text, format!("{long}: .r5"));
        // A rule the compiler cannot evaluate names its sheet and its selectors.
        let dom = parse("<p id=p>t</p>", false);
        let mut c = Cascade::new(media, None);
        c.add("@scope (body) { p { color: red } }", Origin::Author, "b.css", None, None);
        let mut pseudo = Vec::new();
        c.cascade(&dom, dom.find_by_id(DOCUMENT, "p").unwrap(), None, &mut pseudo);
        assert!(c.unsupported.iter().any(|u| u.ends_with("(b.css: p)")), "{:?}", c.unsupported);
    }

    /// The cache of matched rules keeps a rule's place and a declaration's index (`matched_rules`). Should it name a
    /// declaration its rule no longer has (the rules only grow, and clear the cache when they do), the element is matched
    /// again, not served out of bounds.
    #[test]
    fn matched_rules_naming_a_declaration_gone_are_matched_again() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let dom = parse("<!doctype html><p class=a>x</p>", false);
        let p = (0..dom.nodes.len()).find(|&e| dom.nodes[e].tag == "p").expect("a paragraph");
        let mut c = Cascade::new(media, None);
        c.add(".a { color: red; padding-left: 1px }", Origin::Author, "s", None, None);
        let said = |l: &[Cascaded]| l.iter().map(|x| (x.declaration.property.clone(), x.declaration.value.clone())).collect::<Vec<_>>();
        let first = said(&c.cascade(&dom, p, None, &mut Vec::new()));
        assert!(first.iter().any(|(name, value)| name == "color" && value == "red"), "{first:?}");
        // Each index just past its rule's last declaration.
        let lengths: Vec<usize> = c.entries.iter().map(|e| e.declarations.len()).collect();
        let cached = c.matched_rules.get_mut(&p).expect("the element's rules cached");
        cached.1 = cached.1.iter().map(|&(at, _)| (at, lengths[at as usize] as u32)).collect();
        assert_eq!(said(&c.cascade(&dom, p, None, &mut Vec::new())), first);
    }

    /// The last value each property is given in an element's cascade (what `Computed` keeps).
    fn last_values(css: &str, html: &str, inline: Option<&str>) -> HashMap<String, String> {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let dom = parse(html, false);
        let e = (0..dom.nodes.len()).find(|&e| dom.nodes[e].tag == "div").expect("a div");
        let mut c = Cascade::new(media, None);
        c.add("div { display: block }", Origin::UserAgent, "ua", None, None);
        c.add(css, Origin::Author, "s", None, None);
        let mut out = HashMap::new();
        // Twice: the second from the element's rules kept (`cached_cascade`).
        for _ in 0..2 {
            out.clear();
            for x in c.cascade(&dom, e, inline, &mut Vec::new()) {
                out.insert(x.declaration.property.clone(), x.declaration.value.clone());
            }
        }
        out
    }

    /// `all: revert-layer` in a layer: the layer's own values gone, the browser's back (Kassina's page-reset.css under
    /// lf-page: a div a block, not the layer's flex); a later layer, the unlayered rules and the style attribute stand.
    #[test]
    fn all_revert_layer_rolls_back_to_the_layers_under_it() {
        let css = "@layer base, top; @layer base { :where(div) { display: flex; margin-top: 3px; color: red; --k: 1 } \
                   :where(div) { all: revert-layer } } @layer top { div { padding: 2px } }";
        let v = last_values(css, "<!doctype html><div>x</div>", Some("width: 5px"));
        assert_eq!(v.get("display").map(String::as_str), Some("block"), "{v:?}");
        assert!(!v.contains_key("margin-top") && !v.contains_key("color") && !v.contains_key("all"), "{v:?}");
        assert_eq!(v.get("--k").map(String::as_str), Some("1"), "custom properties stay: {v:?}");
        assert_eq!(v.get("padding").map(String::as_str), Some("2px"), "{v:?}");
        assert_eq!(v.get("width").map(String::as_str), Some("5px"), "{v:?}");
    }

    /// One property's `revert-layer` rolls back that property (and its longhands) to the layer under its own; `revert`
    /// to the browser's, past every author layer.
    #[test]
    fn revert_layer_and_revert_on_one_property() {
        let css = "@layer a, b; @layer a { div { display: grid } } @layer b { div { display: flex; margin: 1px; margin-top: 2px } \
                   div { display: revert-layer; margin: revert-layer } }";
        let v = last_values(css, "<!doctype html><div>x</div>", None);
        assert_eq!(v.get("display").map(String::as_str), Some("grid"), "{v:?}");
        assert!(!v.contains_key("margin") && !v.contains_key("margin-top"), "{v:?}");
        let v = last_values("@layer a { div { display: grid } } div { display: revert }", "<!doctype html><div>x</div>", None);
        assert_eq!(v.get("display").map(String::as_str), Some("block"), "{v:?}");
    }

    /// `all: initial` stands for each property the element declares and the inherited ones, in its place: what comes
    /// after it still wins.
    #[test]
    fn all_initial_stands_for_each_property() {
        let v = last_values("div { display: flex; all: initial; width: 4px }", "<!doctype html><div>x</div>", None);
        assert_eq!(v.get("display").map(String::as_str), Some("initial"), "{v:?}");
        assert_eq!(v.get("color").map(String::as_str), Some("initial"), "{v:?}");
        assert_eq!(v.get("width").map(String::as_str), Some("4px"), "{v:?}");
        assert!(!v.contains_key("direction"), "{v:?}");
    }
}
