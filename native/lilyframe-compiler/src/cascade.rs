//! CSS Cascading and Inheritance level 5 for one page, ported from the C# `Css/CssCascade.cs` and
//! `Css/CssCascade.States.cs`: rules from the user agent's and the author's stylesheets sorted for each element by
//! origin and importance, inline style, cascade layer, specificity and order of appearance; `@media` against the
//! viewport, `@supports` against what the browser parses, `@import` through the loader, `@layer`; the rules a state
//! of the pointer or the focus, or the viewport, can bring in.

use crate::casing::InvariantCase;
use crate::css_parser::{self, Declaration, Rule};
use crate::html::{class_words, Dom, ElementId};
use crate::number::parse_double;
use crate::selector::{self, Complex, Match, MatchState, Simple, Specificity, SubjectIn};
use crate::validity;
use std::cmp::Ordering;
use std::cell::RefCell;
use crate::fast::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::rc::Rc;

#[path = "cascade_alike.rs"]
mod alike;
#[path = "cascade_inspect.rs"]
mod inspect;
#[path = "cascade_kept.rs"]
pub mod kept;
#[path = "cascade_lists.rs"]
mod lists;
#[path = "cascade_reuse.rs"]
mod reuse;
#[path = "cascade_scope.rs"]
mod scope;
#[path = "cascade_wide.rs"]
mod wide;
pub use wide::{Names, Wide};

/// The weight of an @font-face rule that declares none.
pub const ANY_WEIGHT: (i32, i32) = (1, 1000);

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
    /// What it changes of its file's measures.
    pub metrics: FaceMetrics,
    /// Whether its texts are not seen while its file is to come (`font-display`: `auto` and `block`).
    pub hides: bool,
    /// Of an @font-feature-values rule, which has no source: the alternates it names (their kind, the name in lower case,
    /// its values), for `font-variant-alternates`.
    pub alternates: Vec<(String, String, Vec<u16>)>,
    /// What it asks of its font for all its texts.
    pub settings: Option<Box<FaceSettings>>,
}

/// An @font-face rule's `font-feature-settings` and `font-variation-settings` (CSS Fonts 4 §4.6), empty for none: a text's
/// own go over them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceSettings {
    pub features: String,
    pub variations: String,
}

/// The measures an @font-face rule gives its font in place of its file's (CSS Fonts 5 §4): `size-adjust`, which scales its
/// glyphs and all its measures, and its lines' ascent, descent and gap, each a part of the font size (as next/font fits
/// Arial to the page's font until that one is there: `ascent-override: 90.49%; size-adjust: 107.06%`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceMetrics {
    pub size: f64,
    pub ascent: Option<f64>,
    pub descent: Option<f64>,
    pub gap: Option<f64>,
}

impl FaceMetrics {
    pub const NORMAL: FaceMetrics = FaceMetrics { size: 1.0, ascent: None, descent: None, gap: None };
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

pub use lists::{Generated, OfPseudo, Own, Sheets};
use lists::Declared;

/// The style sheets a rule is of, by the trees they style: the document's, every tree's (the browser's own), and past
/// those a shadow tree's, by its style sheets (`Trees`): the same for each of a component's instances.
const DOCUMENT_SHEETS: u64 = 0;
const EVERY_TREE: u64 = 1;
/// A shadow tree with no style sheet.
const NO_SHEETS: u64 = 2;

/// Which style sheets each shadow tree of the page has, by the tree's number (`Element::tree`): a number for the list
/// of them, the same for the trees that have the same ones (a page's thousand buttons of one component have theirs
/// read once); and each tree's host.
#[derive(Default, Debug)]
pub struct Trees {
    pub sheets: HashMap<i32, u64>,
    pub hosts: HashMap<i32, ElementId>,
}

/// The number of a shadow tree's list of style sheets, given what is in it (`Trees::sheets`): never one of the
/// numbers above.
pub fn sheets_number(hash: u64) -> u64 {
    hash | 1 << 63
}

/// The trees a rule may match an element from, each with its style sheets (`Trees::sheets`): its own; the one it is the
/// host of; those of the slots it is in; those its `part` names are seen from.
struct Within {
    own: [(i32, u64); 2],
    slots: Vec<(i32, u64)>,
    parts: Vec<(i32, u64)>,
}

impl Trees {
    /// The hosts of the shadow trees that have one of these lists of style sheets.
    pub fn hosts_of(&self, sheets: &HashSet<u64>) -> Vec<ElementId> {
        let mut hosts: Vec<ElementId> =
            self.hosts.iter().filter(|(tree, _)| self.sheets.get(tree).is_some_and(|s| sheets.contains(s))).map(|(_, &host)| host).collect();
        hosts.sort_unstable();
        hosts
    }

    /// The hosts of the shadow trees whose style sheets are not those they had `before`: what is in them is styled
    /// again.
    pub fn restyled_since(&self, before: &Trees) -> Vec<ElementId> {
        let mut hosts: Vec<ElementId> =
            self.hosts.iter().filter(|(tree, _)| self.sheets.get(tree) != before.sheets.get(tree)).map(|(_, &host)| host).collect();
        hosts.sort_unstable();
        hosts
    }

    fn sheets_of(&self, tree: i32) -> u64 {
        if tree == 0 { DOCUMENT_SHEETS } else { self.sheets.get(&tree).copied().unwrap_or(NO_SHEETS) }
    }

    fn around(&self, dom: &Dom, element: ElementId) -> Within {
        let e = &dom[element];
        let host = if e.shadow == 0 { NO_SHEETS } else { self.sheets_of(e.shadow) };
        let mut within = Within { own: [(e.tree, self.sheets_of(e.tree)), (e.shadow, host)], slots: Vec::new(), parts: Vec::new() };
        if self.sheets.is_empty() && e.tree == 0 {
            return within;
        }
        let mut at = selector::parent_element(dom, element);
        while let Some(slot) = at.filter(|&p| dom[p].tag == "slot" && dom[p].tree != e.tree) {
            within.slots.push((dom[slot].tree, self.sheets_of(dom[slot].tree)));
            at = selector::parent_element(dom, slot);
        }
        if e.has_attr("part") {
            let mut host = selector::host_of(dom, element);
            while let Some(h) = host {
                within.parts.extend([dom[h].tree, dom[h].shadow].map(|t| (t, self.sheets_of(t))));
                host = if dom[h].has_attr("exportparts") { selector::host_of(dom, h) } else { None };
            }
        }
        within
    }
}

/// The custom properties a value reads with `var()`, added to `names`.
fn names_read(value: &str, names: &mut HashSet<String>) {
    let lower = value.to_ascii_lowercase();
    for (at, open) in lower.match_indices("var(") {
        let name = value[at + open.len()..].split([',', ')']).next().unwrap_or("").trim();
        if name.starts_with("--") {
            names.insert(name.to_string());
        }
    }
    // (Those an `if()` asks of are named alone, `style(--a: 1)`: each name in it is taken for one.)
    if lower.contains("style(") {
        for (at, _) in value.match_indices("--") {
            let name = value[at..].split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_').next().unwrap_or("");
            names.insert(name.to_string());
        }
    }
}

/// One selector of a rule. What it shares is reached through it as its own members: the rule's (`RuleShared`), and through
/// that its block's (`BlockShared`).
struct Entry {
    rule: Rc<RuleShared>,
    selector: Complex,
    /// Where the elements it matches are, seen from its style sheets.
    subject: SubjectIn,
    /// What the selector requires of the subject's ancestors (`selector::ancestor_keys`): the ancestor filter's keys.
    ancestor_keys: Box<[u64]>,
    /// Whether the selector has a `:has()` anywhere: told as it is made, its parts at hand (`has_may_see` read them all
    /// again at the first change of a page, 25 ms of GitHub's).
    has: bool,
    /// The @scope it is in, which few rules are.
    scoped: Option<Box<scope::Scoped>>,
    /// `content_hash`, once asked: the state rules of a cascade made again for a style sheet change are found in it by
    /// their content (each of VS Code's pane toggles hashed every state rule's declarations, 1.7 ms a toggle).
    hashed: std::cell::Cell<Option<u64>>,
    /// What the elements alike share of it (`alike::Kind`), once asked.
    kind: std::cell::OnceCell<alike::Kind>,
}

/// What the selectors of one rule share.
struct RuleShared {
    block: Rc<BlockShared>,
    declarations: Box<[Rc<Declaration>]>,
    /// The rule's selectors as written.
    selectors: Box<str>,
}

/// What the rules of a style sheet share, those one after another in the same layer under the same conditions: held by
/// each selector, it was half of a page's rules.
struct BlockShared {
    /// The stylesheet's name.
    sheet: Rc<str>,
    /// The style sheets it is of (`Trees`).
    sheets: u64,
    origin: Origin,
    layer: Rc<[i32]>,
    unknown: Option<Box<str>>,
    conditions: Rc<[String]>,
    /// Whether one of them asks the size of a container (`CONTAINER_MARK`).
    contained: bool,
    /// Whether the others hold, as last answered, and when (`Cascade::holding`).
    holds: std::cell::Cell<(u64, bool)>,
}

impl std::ops::Deref for Entry {
    type Target = RuleShared;
    fn deref(&self) -> &RuleShared {
        &self.rule
    }
}

impl std::ops::Deref for RuleShared {
    type Target = BlockShared;
    fn deref(&self) -> &BlockShared {
        &self.block
    }
}

impl Entry {
    /// The trees the rule may match the element from.
    fn trees<'a>(&self, within: &'a Within) -> &'a [(i32, u64)] {
        match self.subject {
            SubjectIn::Tree => &within.own[..1],
            SubjectIn::Host => &within.own,
            SubjectIn::Slotted => &within.slots,
            SubjectIn::Part => &within.parts,
        }
    }

    /// Whether the rule's style sheets are one of those trees'.
    fn is_of(&self, within: &Within) -> bool {
        self.sheets == EVERY_TREE || self.trees(within).iter().any(|t| t.1 == self.sheets)
    }

    /// `matches`, and for a rule of an @scope how far above the element the root it matches with is (`Found::up`).
    fn matches_from(&self, dom: &Dom, element: ElementId, within: &Within, why: &mut Option<String>) -> (Match, u16) {
        let Some(scoped) = &self.scoped else { return (self.matches(dom, element, within, why), scope::UNSCOPED) };
        if self.sheets == EVERY_TREE {
            return scoped.matches(std::iter::once(selector::ANY_TREE), dom, element, why);
        }
        scoped.matches(self.trees(within).iter().filter(|t| t.1 == self.sheets).map(|t| t.0), dom, element, why)
    }

    /// What its @scope names, the first compound of its selector: of a root or a limit, above its subject or the subject
    /// itself.
    fn scope_names(&self) -> Option<&selector::Compound> {
        self.scoped.as_ref().and_then(|s| s.scope.names.as_ref()).and_then(|_| self.selector.compounds.first())
    }

    /// Whether the rule's selector matches the element, in one of the trees that have its style sheets.
    fn matches(&self, dom: &Dom, element: ElementId, within: &Within, why: &mut Option<String>) -> Match {
        if self.scoped.is_some() {
            return self.matches_from(dom, element, within, why).0;
        }
        if self.sheets == EVERY_TREE {
            return selector::matches(dom, &self.selector, element, why);
        }
        let mut result = Match::No;
        for &(tree, _) in self.trees(within).iter().filter(|t| t.1 == self.sheets) {
            match selector::matches_in(tree, dom, &self.selector, element, why) {
                Match::Yes => return Match::Yes,
                Match::Unknown => result = Match::Unknown,
                Match::No => {}
            }
        }
        result
    }

    /// How far out the tree the rule comes from is, seen from the element's (CSS Cascade 5 §6.1, "Context"): the
    /// element's own shadow tree and the trees it is slotted in within it, `::part()`'s outside; the outermost wins, the
    /// innermost for an important declaration.
    fn context(&self) -> i8 {
        match self.subject {
            _ if self.sheets == EVERY_TREE => 0,
            SubjectIn::Tree => 0,
            SubjectIn::Host | SubjectIn::Slotted => -1,
            SubjectIn::Part => 1,
        }
    }

    /// The rule as diagnostics name it: `<sheet>: <selectors>`.
    fn source(&self) -> RuleSource<'_> {
        RuleSource(self)
    }

    /// The rule's declarations as the inspector's edits have them, for the cascade to weigh: in `found`, or in
    /// `generated` with its pseudo-element's name; `up` as `matches_from` gave it.
    fn push_edited(&self, order: i32, up: u16, edited: &[(i32, Rc<Declaration>)], found: &mut Vec<Found>, generated: &mut Vec<(crate::atom::Atom, Found)>) {
        for (i, declaration) in edited {
            let item = Found { up, ..self.found(order, *i as usize, declaration) };
            if let Some(name) = self.selector.pseudo_element() {
                generated.push((name.into(), item));
                continue;
            }
            found.push(item);
        }
    }

    /// The rule's declaration `index` (`declaration`, the inspector's edit of it when there is one) as the cascade
    /// sorts it; `order` is the rule's number (`Cascade::orders`).
    fn found(&self, order: i32, index: usize, declaration: &Rc<Declaration>) -> Found {
        let rank = if self.origin == Origin::UserAgent {
            if declaration.important { 5 } else { 0 }
        } else if declaration.important {
            3
        } else {
            1
        };
        Found {
            rank,
            context: self.context(),
            up: scope::UNSCOPED,
            layer: self.layer.clone(),
            reverse: declaration.important,
            specificity: self.selector.specificity,
            order,
            index: index as i32,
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
#[derive(Clone)]
pub struct SheetInput {
    pub css: Rc<str>,
    pub origin: Origin,
    pub source: String,
    pub media: Option<String>,
    /// The shadow trees it is of (`Trees::sheets`); 0 for the document's.
    pub sheets: u64,
    /// The element its own (`<style>`, `<link>`) is in, the root of an @scope that names none (CSS Cascade 6 §2.5.1);
    /// None for one of no element, or at the top of a shadow tree.
    pub owner: Option<ElementId>,
}

impl SheetInput {
    /// Whether it gives the same rules as `other` but for their text.
    fn is_as(&self, other: &SheetInput) -> bool {
        (self.origin, &self.source, &self.media, self.sheets) == (other.origin, &other.source, &other.media, other.sheets)
            && (self.owner == other.owner || !has_scope(&self.css) && !has_scope(&other.css))
    }
}

impl PartialEq for SheetInput {
    fn eq(&self, other: &SheetInput) -> bool {
        self.css == other.css && self.is_as(other)
    }
}

/// Whether a style sheet may have an @scope rule, whose root is told by where the sheet is.
pub(crate) fn has_scope(css: &str) -> bool {
    css.match_indices('@').any(|(i, _)| css.as_bytes()[i..].get(..6).is_some_and(|w| w.eq_ignore_ascii_case(b"@scope")))
}

/// Shared declaration values while flattening one sheet. The computed-style cache identifies a rule declaration
/// by its address, so an imported sheet (in particular, a different base for relative URLs) gets its own table.
/// Each rule keeps its own positions, layer, conditions and inspector identity.
struct SheetDeclarations {
    source: Rc<str>,
    values: HashSet<Rc<Declaration>>,
    /// The last rule's block.
    block: Option<Rc<BlockShared>>,
}

impl SheetDeclarations {
    /// The block of a rule: the last one's when all of it is the same.
    fn block(&mut self, sheets: u64, origin: Origin, layer: &Rc<[i32]>, unknown: Option<&str>, conditions: &Rc<[String]>) -> Rc<BlockShared> {
        let same = |b: &&Rc<BlockShared>| {
            (b.sheets, b.origin, b.unknown.as_deref()) == (sheets, origin, unknown) && Rc::ptr_eq(&b.layer, layer) && Rc::ptr_eq(&b.conditions, conditions)
        };
        if let Some(block) = self.block.as_ref().filter(same) {
            return block.clone();
        }
        let block = Rc::new(BlockShared {
            sheet: self.source.clone(),
            sheets,
            origin,
            layer: layer.clone(),
            unknown: unknown.map(Box::from),
            conditions: conditions.clone(),
            contained: conditions.iter().any(|c| c.starts_with(CONTAINER_MARK)),
            holds: std::cell::Cell::new((0, false)),
        });
        self.block.insert(block).clone()
    }

    fn intern(&mut self, mut declaration: Declaration) -> Rc<Declaration> {
        if let Some(value) = self.values.get(&declaration) {
            return value.clone();
        }
        // (Kept as long as the page: without the room its parsing left.)
        declaration.property.shrink_to_fit();
        declaration.value.shrink_to_fit();
        let value = Rc::new(declaration);
        // Bound the temporary table on sheets with many distinct declarations.
        if self.values.len() < 16_384 {
            self.values.insert(value.clone());
        }
        value
    }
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

    /// What the chain holds after the link `first`, one of its own (None: everything).
    fn since<'a>(last: &'a Option<Rc<Gathered<T>>>, first: &Option<Rc<Gathered<T>>>) -> Vec<&'a T> {
        let mut links = Vec::new();
        let mut at = last.as_ref();
        while let Some(link) = at.filter(|link| !first.as_ref().is_some_and(|f| Rc::ptr_eq(f, link))) {
            links.push(link);
            at = link.prev.as_ref();
        }
        links.into_iter().rev().flat_map(|link| &link.own).collect()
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
    /// The @property, @starting-style, @counter-style and @container rules so far (`Cascade::other_journal`).
    others: Option<Rc<Gathered<reuse::Other>>>,
    /// How many of the cascade's @font-face faces it had (they are only added to).
    font_faces: usize,
    /// How many layers, warnings and unsupported features the states up to this one hold (`SEED_HELD_AT_MOST`).
    held: usize,
    /// Whether its stylesheet's text ends between two rules, once asked (`reuse::added_text`).
    whole: std::cell::Cell<Option<bool>>,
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
    /// Whether its selectors' names are in lower case (`Cascade::any_case`): of no use to a cascade that has them otherwise.
    any_case: bool,
    /// The cascade's state after each input.
    states: Vec<Rc<SheetState>>,
    entries: Vec<Rc<Entry>>,
    orders: Vec<i32>,
    font_faces: Vec<FontFaceRule>,
    index: Option<Rc<RuleIndex>>,
    stateful: Option<Rc<RuleIndex>>,
    conditional: Option<Rc<RuleIndex>>,
    alike: Option<Box<alike::Alike>>,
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
    orders: Vec<i32>,
    font_faces: Vec<FontFaceRule>,
}

impl SeedSnapshot {
    /// Whether the cascade was made from these very stylesheets.
    pub fn is_of(&self, inputs: &[SheetInput]) -> bool {
        self.inputs == inputs
    }
}

impl CascadeSeed {
    /// Whether the style sheets it was made of have one of this text.
    pub(crate) fn holds_text(&self, css: &Rc<str>) -> bool {
        self.inputs.iter().any(|known| Rc::ptr_eq(&known.css, css) || known.css == *css)
    }

    /// Whether no compilation gave it anything yet: the next one parses all its stylesheets.
    pub fn is_new(&self) -> bool {
        self.inputs.is_empty()
    }

    pub fn snapshot(&self) -> SeedSnapshot {
        SeedSnapshot { inputs: self.inputs.clone(), states: self.states.clone(), entries: self.entries.clone(), orders: self.orders.clone(), font_faces: self.font_faces.clone() }
    }

    /// The seed as it was when `cascade`, taken again, was last made from it; its rule indexes the cascade's own.
    pub fn restore(&mut self, snapshot: &SeedSnapshot, cascade: &Cascade) {
        self.inputs = snapshot.inputs.clone();
        self.any_case = cascade.any_case;
        self.states = snapshot.states.clone();
        self.entries = snapshot.entries.clone();
        self.orders = snapshot.orders.clone();
        self.font_faces = snapshot.font_faces.clone();
        self.take_indexes(cascade);
    }

    fn take_indexes(&mut self, cascade: &Cascade) {
        (self.index, self.stateful, self.conditional) = (cascade.index.clone(), cascade.stateful.clone(), cascade.conditional.clone());
        self.alike = cascade.alike.as_ref().map(|alike| Box::new(alike.again()));
    }

    fn drop_indexes(&mut self) {
        (self.index, self.stateful, self.conditional, self.alike) = (None, None, None, None);
    }
}

/// A query container (CSS Conditional 5 §2) as the compilation registers it: its type (1 inline-size, 2 size), its
/// names, its content box's width and height (NaN: unknown) and its font size (a query's em).
#[derive(Clone, Debug)]
pub struct ContainerBox {
    /// (0: one a `style()` alone may ask, or a name.)
    pub kind: u8,
    pub names: Option<Rc<[String]>>,
    pub width: f64,
    pub height: f64,
    pub font_size: f64,
    /// Its custom properties, where a `style()` may ask them (`Cascade::asks_styles`).
    pub custom: Option<Rc<crate::computed::CustomProperties>>,
}

/// What an @container rule's condition is kept as among a rule's conditions: this mark, its container's name (empty
/// for any), this mark again, then its query.
pub(crate) const CONTAINER_MARK: char = '\u{1}';

pub struct Cascade {
    /// The style sheets of the page's shadow trees.
    pub trees: Rc<Trees>,
    /// Whether the page's classes and ids match in any case (`Dom::any_case`): said before its sheets are added.
    pub any_case: bool,
    /// The selectors of the sheet being added that another core read (`sheets_ahead`).
    selectors_read: crate::sheets_ahead::Selectors,
    /// The ones being added (`SheetInput::sheets`), and the element they are in (`SheetInput::owner`).
    adding: u64,
    owner: Option<ElementId>,
    /// The @scope rule whose rules are being added.
    scope: Option<Rc<scope::Scope>>,
    /// The query containers, by element, as their styles are computed (ancestors first): what an @container rule asks.
    pub containers: HashMap<ElementId, ContainerBox>,
    /// The container a query is being answered for (`container_holds`): its width and height stand for the viewport's.
    query_box: std::cell::Cell<Option<(f64, f64, f64)>>,
    /// Whether a rule is inside @container.
    container_rules: bool,
    conditions: Rc<[String]>,
    index: Option<Rc<RuleIndex>>,
    holds: HashMap<String, bool>,
    /// Since when these answers are (`moment`): what a block of rules keeps of them is of then or not at all.
    holding: u64,
    viewport: Media,
    ratio: f64,
    ratio_asked: std::cell::Cell<bool>,
    /// `prefers-reduced-motion`, which the page is styled for (`motion_preference`, when it was compiled), and whether a
    /// rule of it asked.
    less_motion: bool,
    motion_asked: std::cell::Cell<bool>,
    load: Option<Loader>,
    entries: Vec<Rc<Entry>>,
    /// Each entry's rule by its number among the page's rules: those of one rule's selector list have the same. Kept
    /// apart, for a rule to stay shared when others come before it (`cascade_reuse`).
    orders: Vec<i32>,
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
    /// Each @property, @starting-style and @counter-style rule added, in order, and each sheet with @container rules.
    other_journal: Vec<reuse::Other>,
    anonymous: i32,
    order: i32,
    stateful: Option<Rc<RuleIndex>>,
    conditional: Option<Rc<RuleIndex>>,
    all_conditions: Option<Vec<String>>,
    /// The @container conditions of the rules, each once, a name and a query; empty until asked (`container_flips`).
    container_queries: std::cell::OnceCell<Box<[(Box<str>, Box<str>)]>>,
    /// Whether one of those rules is a pseudo-element's (`asks_own_container`), for as many rules.
    contained_pseudo: std::cell::OnceCell<bool>,
    contained_styles: std::cell::OnceCell<bool>,
    /// The custom properties and the font size of the container a query is being answered for (`query_box`).
    query_style: std::cell::RefCell<Option<(Rc<crate::computed::CustomProperties>, f64)>>,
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
    matched_rules: HashMap<ElementId, (selector::MatchState, Rc<Declared>, OfPseudo)>,
    /// The lists the elements' rules give, one for those that match the same (`lists`).
    weighed: lists::Weighed,
    /// What the elements alike match, found once for them (`alike`).
    alike: Option<Box<alike::Alike>>,
    /// What a load before this one kept of the page, while it is compiled (`kept`).
    kept: Option<Box<kept::Kept>>,
    /// Parsed style attributes shared by elements, independent of selector matches and computed values.
    inline_styles: InlineStyles,
    /// The rules naming each id, class, attribute and pseudo-class (kinds 1, 2, 3, 4 at 0, 1, 2, 3) in a compound
    /// (`invalidation`); None until first asked.
    invalidation_index: Option<Rc<[Lists; 4]>>,
    /// Whether a rule names `:defined` (`names_defined`), once asked.
    names_defined: std::cell::OnceCell<bool>,
    /// Whether a rule gives an `animation-timeline` (`names_timeline`), once asked.
    names_timeline: std::cell::OnceCell<bool>,
    /// What the rules' `:has()` name in their arguments (`has_may_see`), for so many rules and so many starting ones.
    has_names: Option<(usize, usize, HashSet<(u8, selector::Name)>)>,
    /// Whether a rule styles a part of a scroll container (`has_scroll_parts`), for as many rules.
    scroll_parts: Option<(usize, bool)>,
    /// The custom properties its rules and keyframes read (`reads_custom`), for as many of both.
    custom_read: Option<((usize, usize), HashMap<String, u32>)>,
    /// `readers_of`, once asked: of how many rules and keyframes.
    custom_readers: Option<((usize, usize), HashMap<String, Rc<Invalidation>>)>,
    /// `forces_a_transform_or_an_opacity`, once asked: of how many rules.
    forced: Option<(usize, bool)>,
    /// Whether a rule styles a first line (`has_first_line`), for as many rules.
    first_line: Option<(usize, bool)>,
    /// What a change of each reaches, found once asked.
    invalidation_cache: [HashMap<selector::Name, Rc<Invalidation>>; 4],
    /// The subjects' compounds of the rules naming each in their subject (`changes_own_rules`): by their types, and by
    /// their keys; found once asked.
    subject_cache: [HashMap<selector::Name, Rc<(Invalidation, Invalidation)>>; 4],
    /// What a change of an element's children can restyle among its children and next siblings that stay
    /// (`positional_reach`); None until first asked.
    positional: Option<Rc<ByPlace>>,
    /// Valid CSS the compiler cannot evaluate yet, once in the stylesheets.
    pub unsupported: HashSet<String>,
    /// What the browser drops: invalid selectors and the like.
    pub warnings: Vec<String>,
    /// The page's @keyframes by name: their keyframes as style rules (selectors, declarations) whose selectors are offsets.
    pub keyframes: HashMap<String, Vec<(String, Vec<crate::css_parser::Declaration>)>>,
    /// The custom properties the page's @property rules register (CSS Properties and Values API 1 §3), by name: the
    /// last valid rule of a name wins.
    pub registered: HashMap<String, Rc<crate::registered::Registered>>,
    /// Its @function rules (CSS Mixins 1), None without one.
    pub(crate) functions: Option<Rc<crate::compiler::Functions>>,
    /// Its @view-transition rules, in their order (`reuse::Other::Navigates`).
    navigates: Vec<(Rc<[String]>, Option<String>)>,
    /// Whether what was made of the rules is forgotten already for the sheet being added.
    rules_added: bool,
    /// The same, listed once asked for.
    registered_names: std::cell::OnceCell<crate::computed::RegisteredNames>,
    /// The style rules inside @starting-style (CSS Transitions 2 §3.2): each selector, its rule's declarations and its
    /// place, matched only for an element's starting style (`starting_declarations`).
    starting: Vec<(Complex, Rc<Vec<Declaration>>, i32)>,
    /// The page's @counter-style rules by name, in the order first met (the last of a name wins, in its place), their
    /// descriptors as written (the C# `CounterStyles`).
    pub counter_styles: Vec<(String, Vec<crate::css_parser::Declaration>)>,
    /// The @position-try rules by name, the last of a name (CSS Anchor Positioning 1 §5.3).
    pub position_tries: HashMap<String, Rc<Vec<crate::css_parser::Declaration>>>,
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
    /// The families, in lower case, whose @font-face fonts changed (`Cascade::changed_since`): the elements whose fonts
    /// name one. `may_match` does not look at these: who reads them knows the elements' styles (`compiler::structure`).
    pub fonts: HashSet<String>,
    /// The style sheets of shadow trees (`Trees::sheets`) a rule of which may style anything in them otherwise: what is
    /// in the trees that have them (`Trees::hosts_of`). `may_match` does not look at these either.
    pub trees: HashSet<u64>,
    /// The rules whose subject names none of these (`.menu .bar :focus`) or a type alone, or that go through siblings: what each reaches
    /// is found by following it (`followed`, `followed_anywhere`), as `may_match` cannot tell.
    pub wide: Vec<Wide>,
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
        ByKey { tags: HashMap::default(), ids: HashMap::default(), classes: HashMap::default(), root: None }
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
            && let Some(v) = element.id_name().and_then(|i| self.ids.get(i))
        {
            out.push(v);
        }
        if !self.classes.is_empty()
            && let Some(c) = element.class_names()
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
            && self.fonts.is_empty()
            && self.trees.is_empty()
            && self.wide.is_empty()
            && self.scoped.is_empty()
    }

    fn add(&mut self, other: &Invalidation) {
        if self.all {
            return;
        }
        if other.all {
            self.all = true;
            (self.tags, self.ids, self.classes) = Default::default();
            self.wide = Vec::new();
            self.scoped = Default::default();
            return;
        }
        self.scoped.add(&other.scoped);
        self.tags.extend(other.tags.iter().cloned());
        self.ids.extend(other.ids.iter().cloned());
        self.classes.extend(other.classes.iter().cloned());
        self.root |= other.root;
        self.inline_animation |= other.inline_animation;
        self.fonts.extend(other.fonts.iter().cloned());
        self.trees.extend(&other.trees);
        for w in &other.wide {
            if !self.wide.iter().any(|mine| mine.is(w)) {
                self.wide.push(w.clone());
            }
        }
    }

    /// Whether an element under the changed one may be restyled (a type in capitals, an SVG one, is not compared).
    pub fn may_match(&self, element: &crate::html::Element) -> bool {
        self.all
            || self.tags.contains(element.local_name())
            // (`linearGradient` as a script or an XML page made it, the names here being lower case.)
            || (!self.tags.is_empty() && element.tag.bytes().any(|b| b.is_ascii_uppercase()))
            || element.id_name().is_some_and(|i| self.ids.contains(i))
            || element.class_names().is_some_and(|c| crate::html::class_words(c).any(|w| self.classes.contains(w)))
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

/// `Positional`, apart for each change of an element's place that may turn a rule's match: a comment added after the others
/// of a video turns no `:first-child` nor `:nth-child()` of theirs, and `:last-child` for one of them.
pub type ByPlace = [Positional; 4];
/// Something before the element among its siblings changed (`:nth-child()`, `:first-of-type`, `+`, `~`).
pub const PRECEDING: usize = 0;
/// Something after it did (`:nth-last-child()`, `:last-of-type`).
pub const FOLLOWING: usize = 1;
/// It is the first one now and was not, or the other way round (`:first-child`, `:only-child`).
pub const FIRST: usize = 2;
/// The last one, likewise (`:last-child`, `:only-child`).
pub const LAST: usize = 3;

/// The changes of its element's place (bits `1 << PRECEDING`…) that may turn a compound's match, those of what its selector
/// lists hold with them (not `:has()`'s).
fn places_in(compound: &selector::Compound) -> u8 {
    let mut bits = 0;
    for part in compound.parts.iter() {
        let Simple::Pseudo(p) = part else { continue };
        bits |= match p.name.as_str() {
            "has" => continue,
            "first-child" => 1 << FIRST,
            "last-child" => 1 << LAST,
            "only-child" => 1 << FIRST | 1 << LAST,
            "nth-child" | "nth-of-type" | "first-of-type" => 1 << PRECEDING,
            "nth-last-child" | "nth-last-of-type" | "last-of-type" => 1 << FOLLOWING,
            "only-of-type" => 1 << PRECEDING | 1 << FOLLOWING,
            _ => 0,
        };
        for complex in p.selectors.iter().flat_map(|list| &list.selectors) {
            for j in 0..complex.compounds.len() {
                bits |= places_at(complex, j);
            }
        }
    }
    bits
}

/// The changes among its siblings that may turn whether an element matches compound `i` of a selector, with the compounds
/// its sibling combinators name before it: `a:nth-last-child(3) + b` turns for `b` with what is after `a`.
fn places_at(s: &Complex, i: usize) -> u8 {
    let mut bits = places_in(&s.compounds[i]);
    let mut j = i;
    while j > 0 && matches!(s.combinators[j - 1], b'+' | b'~') {
        j -= 1;
        bits |= 1 << PRECEDING | places_in(&s.compounds[j]);
    }
    bits
}

/// The pseudo-classes that match by an element's place among its siblings.
const POSITIONAL: &[&str] = &[
    "first-child", "last-child", "only-child", "first-of-type", "last-of-type", "only-of-type", "nth-child", "nth-last-child",
    "nth-of-type", "nth-last-of-type",
];

/// Whether a compound names a pseudo-class that matches by its element's place among its siblings.
fn is_positional(compound: &selector::Compound) -> bool {
    compound.parts.iter().any(|part| matches!(part, Simple::Pseudo(p) if POSITIONAL.contains(&p.name.as_str())))
}

/// Whether a compound's match depends on a place among siblings: its element's, or in its selector lists (not `:has()`'s)
/// any element's, or what comes before one.
fn by_place(compound: &selector::Compound) -> bool {
    is_positional(compound)
        || compound.parts.iter().any(|part| match part {
            Simple::Pseudo(p) if p.name != "has" => p
                .selectors
                .iter()
                .flat_map(|list| &list.selectors)
                .any(|c| c.combinators.iter().any(|&k| matches!(k, b'+' | b'~')) || c.compounds.iter().any(by_place)),
            _ => false,
        })
}

/// What the selector lists in a compound's pseudo-classes (`:not(:first-child)`, `:is(p, thead + tbody)`) add to the
/// positional reach: to `places`, what the compound's element may be when its own place, or what is before it, can turn
/// the match (`keys` its own compound's); to `p`, the subtrees of the elements a list matches above it
/// (`:is(.a:first-child .b)`: those of `.a`). Every element used to be taken when a list had a combinator: with
/// `.innercollapse > :is(p, table, thead + tbody)` in Wikipedia's sheet, each script put in the head built the whole
/// article again. Not `:has()`'s list: what it looks at is built again from the elements it was asked of
/// (`Compilation::has_reach`), and its places and siblings are those of what is under or after its element.
fn add_lists(p: &mut ByPlace, compound: &selector::Compound, keys: &Invalidation, places: &mut Vec<(Invalidation, u8)>) {
    for part in compound.parts.iter() {
        let Simple::Pseudo(pseudo) = part else { continue };
        if pseudo.name == "has" {
            continue;
        }
        for complex in pseudo.selectors.iter().flat_map(|list| &list.selectors) {
            let last = complex.compounds.len() - 1;
            for (j, inner) in complex.compounds.iter().enumerate() {
                let inner_keys = keys_of(inner);
                let mut inner_places = Vec::new();
                add_lists(p, inner, &inner_keys, &mut inner_places);
                if is_positional(inner) || j > 0 && matches!(complex.combinators[j - 1], b'+' | b'~') {
                    inner_places.push((inner_keys, places_at(complex, j)));
                }
                if j == last {
                    // The compound's element itself: what the list says it is, when the compound says nothing (but
                    // `:nth-child(2 of .a)`, whose element is counted among others the list matches otherwise).
                    let named_here = !keys.all || pseudo.name.starts_with("nth-");
                    places.extend(inner_places.into_iter().map(|(k, turned)| (if named_here { keys.clone() } else { k }, turned)));
                } else if selector::reaches_down(complex.combinators[j]) {
                    for (k, turned) in inner_places {
                        for p in turned_by(p, turned) {
                            match named_ancestor(complex, j) {
                                Some(ancestor) => p.scoped.at(&ancestor).1.add(&k),
                                None => p.subtree.add(&k),
                            }
                        }
                    }
                }
                // (A sibling combinator after it: the sibling is the next compound's, taken by its own turn.)
            }
        }
    }
}

/// The reaches of the changes of place in `bits`.
fn turned_by(p: &mut ByPlace, bits: u8) -> impl Iterator<Item = &mut Positional> {
    p.iter_mut().enumerate().filter(move |(k, _)| bits & 1 << k != 0).map(|(_, p)| p)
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
        if crate::compiler::has_substitution(&d.value) {
            return None;
        }
        found |= d.value.split(|c: char| c.is_whitespace() || c == ',').map(|t| t.trim_matches(['"', '\''])).any(|t| names.contains(&t));
    }
    Some(found)
}

/// Whether a `font` or `font-family` value names one of `families` (in lower case), perhaps: by its text.
pub fn names_family(value: &str, families: &HashSet<String>) -> bool {
    let value = crate::compiler::lower_invariant(value);
    // (A family's name written with an escape is not told apart: perhaps.)
    value.contains('\\') || families.iter().any(|f| value.contains(f.as_str()))
}

/// The elements a selector's subject may be: by its type, id or class; any element when it names none.
fn subject_of(selector: &Complex) -> Invalidation {
    keys_of(&selector.compounds[selector.compounds.len() - 1])
}

/// What a rule added, removed or changed can restyle (`Cascade::changed_since`): the elements its subject may be; when
/// its subject names no type, id or class (`.context-view .monaco-action-bar.vertical :focus`, in VS Code's menu sheet:
/// the whole page restyled at each menu), those it is followed to from the compounds that do (`Wide`), or that name an
/// attribute (`[class*=banner]`: Le Monde's 2,200 elements restyled for one banner's sheet); every element when none does.
fn reach_of_rule(entry: &Rc<Entry>) -> Invalidation {
    let selector = &entry.selector;
    // (`:host` in the document's style sheets matches nothing.)
    let host = |p: &Simple| matches!(p, Simple::Pseudo(p) if matches!(p.name.as_str(), "host" | "host-context"));
    if entry.sheets == DOCUMENT_SHEETS && selector.compounds.iter().any(|c| c.parts.iter().any(host)) {
        return Invalidation::default();
    }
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
    let last = selector.compounds.len() - 1;
    let told = selector.compounds[..last].iter().any(|c| !keys_of(c).all)
        || selector.compounds.iter().any(|c| c.parts.iter().any(|p| matches!(p, Simple::Attribute(_))));
    if told && let Some(wide) = Wide::of(entry, None) {
        return Invalidation { wide: vec![wide], ..Default::default() };
    }
    subject
}

/// What compound `i` of an entry's selector adds to the positional reach (`Cascade::positional_reach`): Break when
/// every element's subtree is reached, nothing more to add.
fn add_positional(p: &mut ByPlace, entry: &Entry, i: usize) -> ControlFlow<()> {
    let s = &entry.selector;
    let compound = &s.compounds[i];
    let keys = keys_of(compound);
    let mut places = Vec::new();
    add_lists(p, compound, &keys, &mut places);
    if is_positional(compound) || i > 0 && matches!(s.combinators[i - 1], b'+' | b'~') {
        places.push((keys, places_at(s, i)));
    }
    let subject = i == s.compounds.len() - 1;
    let of_scope = i == 0 && entry.scope_names().is_some();
    // (A sibling combinator after it: the sibling it reaches is the compound past that combinator, itself taken by its
    // own turn. Whatever comes after a descendant or child combinator is in its subtree.)
    if subject || selector::reaches_down(s.combinators[i]) {
        for (keys, turned) in &places {
            for p in turned_by(p, *turned).filter(|p| !p.subtree.all) {
                add_place(p, entry, i, keys, subject);
                if of_scope {
                    add_place(p, entry, i, keys, true);
                }
            }
        }
    }
    if p.iter().all(|p| p.subtree.all) { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
}

/// An element compound `i` of an entry's selector may match otherwise after a change among its siblings, `keys` what it
/// may be: itself restyled (`subject`), or what is under it.
fn add_place(p: &mut Positional, entry: &Entry, i: usize, keys: &Invalidation, subject: bool) {
    let s = &entry.selector;
    // Naming nothing: the compound of the children's parent may name what that parent is.
    if keys.all
        && let Some(parent) = parent_keys(s, i)
    {
        if subject { p.children_of.add(&parent) } else { p.subtrees_of.add(&parent) }
        return;
    }
    // Under a compound that names what it is: only the elements with such an ancestor. (A compound before a descendant
    // or child combinator is an ancestor of every element the compounds after it match: of the next one's, and of that
    // one's siblings and what is under them.)
    if let Some(ancestor) = named_ancestor(s, i) {
        let reach = p.scoped.at(&ancestor);
        if subject { reach.0.add(keys) } else { reach.1.add(keys) }
        return;
    }
    // LF_TRACE_POSITIONAL=1: the rules that reach every child of any element, or the subtree of every one of a type.
    if (keys.all || !subject && !keys.tags.is_empty()) && std::env::var_os("LF_TRACE_POSITIONAL").is_some() {
        eprintln!("positional: {} from {}", if subject { "every child".to_string() } else { format!("the subtrees of {:?} (every one: {})", keys.tags, keys.all) }, entry.source());
    }
    if subject { p.element.add(keys) } else { p.subtree.add(keys) }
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

const INLINE_SLOTS: usize = 256;
const INLINE_BYTES: usize = 512;
const INLINE_DECLARATIONS: usize = 8;

#[derive(Default)]
struct InlineSlot {
    last_miss: Option<u64>,
    kept: Option<(Box<str>, Rc<[Rc<Declaration>]>)>,
}

/// A scrolling list can have a new `top` at each frame. Keep only a fingerprint on the first miss in a slot,
/// leaving its previous entry in place. A second miss for the same text admits it. Always check the full text on
/// a hit. Only parsed declarations are shared: variables, inheritance and the cascade still resolve per element.
#[derive(Default)]
struct InlineStyles {
    slots: Vec<InlineSlot>,
    source: Option<Rc<str>>,
}

impl InlineStyles {
    /// The declarations of a style attribute.
    fn read(&mut self, text: &str) -> Rc<[Rc<Declaration>]> {
        use std::hash::{Hash, Hasher};
        let mut admit = None;
        if text.len() <= INLINE_BYTES {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            text.hash(&mut h);
            let hash = h.finish();
            if self.slots.is_empty() {
                self.slots.resize_with(INLINE_SLOTS, InlineSlot::default);
            }
            let slot = &mut self.slots[hash as usize % INLINE_SLOTS];
            if let Some((key, declarations)) = &slot.kept
                && key.as_ref() == text
            {
                return declarations.clone();
            }
            if slot.last_miss.replace(hash) == Some(hash) {
                admit = Some(slot);
            }
        }
        let declarations: Rc<[Rc<Declaration>]> = css_parser::parse_declarations(text).into_iter().map(Rc::new).collect();
        if let Some(slot) = admit
            && !declarations.is_empty()
            && declarations.len() <= INLINE_DECLARATIONS
        {
            slot.kept = Some((text.into(), declarations.clone()));
        }
        declarations
    }

    /// The name of a style attribute as a declaration's source.
    fn source(&mut self) -> Rc<str> {
        self.source.get_or_insert_with(|| Rc::from("style attribute")).clone()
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
        let siblings = selector.combinators[c..].iter().any(|&k| !selector::reaches_down(k));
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
            // (`:host(:hover) .item`: the host as its shadow tree's rules see it.)
            let hosts = dom[element].shadow != 0 && selector::matches_in(dom[element].shadow, dom, compound, element, &mut why) != Match::No;
            if hosts || selector::matches(dom, compound, element, &mut why) != Match::No {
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
fn may_match_rule(entry: &Entry, dom: &Dom, element: ElementId, within: &Within, ancestors: &mut Option<Rc<selector::AncestorFilter>>) -> Option<bool> {
    if !entry.is_of(within) {
        return Some(false);
    }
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
    Some(entry.matches(dom, element, within, &mut why) != Match::No)
}

/// The nearest compound before compound `i` that names what it is and is an ancestor of the elements compound `i`
/// matches: one before a descendant or child combinator (an ancestor of the next compound's element, so of that one's
/// siblings and of what is under them).
fn named_ancestor(selector: &Complex, i: usize) -> Option<Invalidation> {
    (0..i).rev().filter(|&j| selector::reaches_down(selector.combinators[j])).map(|j| keys_of(&selector.compounds[j])).find(|k| !k.all)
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
    entry.sheets.hash(&mut h);
    entry.layer.hash(&mut h);
    entry.conditions.hash(&mut h);
    entry.unknown.hash(&mut h);
    entry.scoped.as_ref().map(|s| s.scope.hash).hash(&mut h);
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
            Simple::Pseudo(p) if p.name == "part" => out.push((3, selector::intern("part"))),
            Simple::Pseudo(p) if p.name.starts_with("active-view-transition") => out.push((3, selector::intern(selector::VIEW_TRANSITION))),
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

/// What the arguments of a compound's `:has()` name, as `compound_features` gives it.
fn has_features(compound: &selector::Compound, out: &mut Vec<(u8, selector::Name)>) {
    for part in compound.parts.iter() {
        let Simple::Pseudo(p) = part else { continue };
        for inner in p.selectors.iter().flat_map(|list| list.selectors.iter()).flat_map(|complex| complex.compounds.iter()) {
            if p.name == "has" {
                compound_features(inner, out, &mut false);
            }
            has_features(inner, out);
        }
    }
}

/// The rules naming each id, class, attribute and pseudo-class (by kind, as `compound_features` gives them), each rule
/// once per name: what `Cascade::invalidation` looks up. Of the rules at `of` (their places in `entries`).
fn invalidation_index(entries: &[Rc<Entry>], of: std::ops::Range<usize>) -> [Lists; 4] {
    let mut index: [HashMap<selector::Name, Vec<u32>>; 4] = Default::default();
    let mut found = Vec::new();
    for (i, entry) in entries.iter().enumerate().take(of.end).skip(of.start) {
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

/// The style attribute's place among the layers: none, as an unlayered rule's.
fn unlayered() -> Rc<[i32]> {
    Rc::from([i32::MAX].as_slice())
}

/// A number no other call on this thread gives.
fn moment() -> u64 {
    thread_local! {
        static LAST: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    LAST.with(|last| {
        last.set(last.get() + 1);
        last.get()
    })
}

#[derive(Clone)]
struct Found {
    rank: i32,
    /// `Entry::context`.
    context: i8,
    /// How many elements above it the scoping root of its rule is (`scope`): the nearest wins.
    up: u16,
    layer: Rc<[i32]>,
    reverse: bool,
    specificity: Specificity,
    order: i32,
    index: i32,
    value: Cascaded,
}

impl Found {
    /// The style attribute's declaration `index`.
    fn inline(index: usize, value: Cascaded) -> Found {
        let important = value.declaration.important;
        Found {
            rank: if important { 4 } else { 2 },
            context: 0,
            up: scope::UNSCOPED,
            layer: unlayered(),
            reverse: important,
            specificity: Specificity::default(),
            order: i32::MAX,
            index: index as i32,
            value,
        }
    }
}

fn precedence(a: &Found, b: &Found) -> Ordering {
    let c = a.rank.cmp(&b.rank);
    if c != Ordering::Equal {
        return c;
    }
    let c = a.context.cmp(&b.context).then_with(|| compare_layers(&a.layer, &b.layer));
    if c != Ordering::Equal {
        return if a.reverse { c.reverse() } else { c };
    }
    a.specificity.cmp(&b.specificity).then(b.up.cmp(&a.up)).then(a.order.cmp(&b.order)).then(a.index.cmp(&b.index))
}

/// An element's declarations sorted (`precedence`) with `revert`, `revert-layer` and the `all` shorthand resolved
/// (CSS Cascade 5 §3.2, §7.3, §7.4), what `Computed` reads.
///
/// A property's `revert-layer` rolls its cascade back to the layers under its own: it is dropped, and with it each
/// declaration of that property it outranks in the same origin, importance and layer. `revert` rolls back to the
/// origin under its own: each it outranks in the same origin goes. `revert-rule` (Cascade 6 §6.3) rolls back its own rule, or its
/// style attribute: each of that one's it outranks goes. All of the `all` shorthand do so for every property
/// but `direction`, `unicode-bidi` and the custom ones; its other values (`initial`, `inherit`, `unset`) stand for
/// each property declared for the element and the inherited ones, at its place. What is left falls to the lower
/// declarations, which come first (Kassina's `all: revert-layer` under `[data-kx]` in its `lf-page` layer: a div a
/// block again, the browser's, not the layer's flex).
///
/// With them, the properties a `revert` of the page's rolls back to the browser's style: past the presentational hints too.
fn resolved(found: Vec<Found>) -> (Vec<Cascaded>, Vec<String>) {
    if !found.iter().any(|f| resets(&f.value.declaration)) {
        return (found.into_iter().map(|f| f.value).collect(), Vec::new());
    }
    let mut reverts = Vec::new();
    let n = found.len();
    let mut keep = vec![true; n];
    for i in (0..n).rev() {
        let kind = wide(&found[i].value.declaration);
        if !keep[i] || !matches!(kind, Some("revert" | "revert-layer" | "revert-rule")) {
            continue;
        }
        keep[i] = false;
        let property = found[i].value.declaration.property.to_ascii_lowercase();
        let user_agent = |f: &Found| f.rank == 0 || f.rank == 5;
        for j in 0..i {
            let same = if kind == Some("revert-rule") {
                found[j].order == found[i].order && user_agent(&found[j]) == user_agent(&found[i])
            } else if kind == Some("revert-layer") {
                found[j].rank == found[i].rank && compare_layers(&found[j].layer, &found[i].layer) == Ordering::Equal
            } else {
                user_agent(&found[j]) == user_agent(&found[i])
            };
            if same && keep[j] && rolled_back(&property, &found[j].value.declaration.property) {
                keep[j] = false;
            }
        }
        if kind == Some("revert") && !user_agent(&found[i]) {
            reverts.push(property);
        }
    }
    let mut out = Vec::with_capacity(n);
    for (i, f) in found.iter().enumerate() {
        if !keep[i] {
            continue;
        }
        let d = &f.value.declaration;
        let Some(kind @ ("initial" | "inherit" | "unset")) = (d.property.eq_ignore_ascii_case("all")).then(|| wide(d)).flatten() else {
            out.push(f.value.clone());
            continue;
        };
        // `all` with any other keyword: that keyword for each property the element declares and the inherited ones; the
        // others only have a value to take from the parent's.
        let others = if kind == "inherit" { NOT_INHERITED } else { &[] };
        let mut names: Vec<String> = crate::compiler::INHERITED.iter().chain(ALSO_INHERITED).chain(others).map(|p| p.to_string()).collect();
        let mut known: HashSet<String> = names.iter().cloned().collect();
        for g in &found {
            let p = g.value.declaration.property.to_ascii_lowercase();
            if !known.contains(&p) {
                known.insert(p.clone());
                names.push(p);
            }
        }
        for p in names {
            if rolled_back("all", &p) {
                out.push(Cascaded { declaration: Rc::new(Declaration { property: p, value: kind.to_string(), important: d.important }), source: f.value.source.clone() });
            }
        }
    }
    (out, reverts)
}

/// `resolved` for an element's pseudo-elements, each by its name: one's `all: revert` leaves the others' declarations
/// (getbootstrap.com's advertisement resets its own, `#carbon-responsive :after { all: revert }`, the page's
/// `.carbon-img:after` frame with them).
fn resolved_by_name(mut found: Vec<(crate::atom::Atom, Found)>) -> Vec<(crate::atom::Atom, Cascaded)> {
    if !found.iter().any(|(_, f)| resets(&f.value.declaration)) {
        return found.into_iter().map(|(name, f)| (name, f.value)).collect();
    }
    let mut out = Vec::with_capacity(found.len());
    while let Some((name, _)) = found.first() {
        let name = name.clone();
        let (of, others): (Vec<_>, Vec<_>) = found.into_iter().partition(|(n, _)| *n == name);
        found = others;
        out.extend(resolved(of.into_iter().map(|(_, f)| f).collect()).0.into_iter().map(|value| (name.clone(), value)));
    }
    out
}

/// The CSS-wide keyword a declaration is.
fn wide(d: &Declaration) -> Option<&'static str> {
    let v = d.value.trim();
    WIDE.iter().find(|w| v.eq_ignore_ascii_case(w)).copied()
}

/// Whether a declaration takes others' place (`resolved`): `revert`, `revert-layer`, `revert-rule`, the `all` shorthand.
fn resets(d: &Declaration) -> bool {
    matches!(wide(d), Some("revert" | "revert-layer" | "revert-rule")) || d.property.eq_ignore_ascii_case("all")
}

/// The CSS-wide keywords as `resolved` reads them.
const WIDE: &[&str] = &["revert-layer", "revert-rule", "revert", "initial", "inherit", "unset"];

/// Inherited properties the compiler's list leaves to their own code: `all: initial` sets them too.
const ALSO_INHERITED: &[&str] = &["color", "visibility", "cursor", "font-variant", "text-shadow", "list-style-type", "list-style-position", "quotes"];

/// The properties `all: inherit` takes from the parent besides the inherited ones.
const NOT_INHERITED: &[&str] = &[
    "display", "position", "inset", "float", "clear", "z-index", "box-sizing", "width", "height", "min-width", "min-height", "max-width", "max-height",
    "aspect-ratio", "margin", "padding", "border-width", "border-style", "border-color", "border-radius", "background", "opacity", "box-shadow", "outline",
    "text-decoration", "overflow", "vertical-align", "flex-direction", "flex-wrap", "flex", "order", "gap", "justify-content", "justify-items",
    "justify-self", "align-content", "align-items", "align-self", "grid-template-columns", "grid-template-rows", "grid-template-areas",
    "grid-auto-columns", "grid-auto-rows", "grid-auto-flow", "grid-row-start", "grid-row-end", "grid-column-start", "grid-column-end", "table-layout",
    "transform", "translate", "rotate", "scale", "transform-origin", "contain",
];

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
            trees: Rc::default(),
            any_case: false,
            selectors_read: Default::default(),
            adding: DOCUMENT_SHEETS,
            owner: None,
            scope: None,
            containers: HashMap::default(),
            query_box: std::cell::Cell::new(None),
            container_rules: false,
            conditions: Rc::from(Vec::new()),
            index: None,
            holds: HashMap::default(),
            holding: moment(),
            viewport: media,
            ratio: crate::device::get().pixel_ratio,
            ratio_asked: std::cell::Cell::new(false),
            less_motion: crate::motion_preference::reduced_motion(),
            motion_asked: std::cell::Cell::new(false),
            load,
            entries: Vec::new(),
            orders: Vec::new(),
            layer_ids: HashMap::default(),
            layer_paths: vec![(Rc::from(Vec::new()), 0)],
            layer_journal: Vec::new(),
            unsupported_journal: Vec::new(),
            keyframes_journal: Vec::new(),
            other_journal: Vec::new(),
            anonymous: 0,
            order: 0,
            stateful: None,
            conditional: None,
            all_conditions: None,
            container_queries: std::cell::OnceCell::new(),
            contained_pseudo: std::cell::OnceCell::new(),
            contained_styles: std::cell::OnceCell::new(),
            query_style: std::cell::RefCell::new(None),
            state_ancestors: None,
            state_reach_unbounded: false,
            state_reach: HashMap::default(),
            matched_rules: HashMap::default(),
            weighed: Default::default(),
            alike: None,
            kept: None,
            inline_styles: InlineStyles::default(),
            invalidation_index: None,
            names_defined: std::cell::OnceCell::new(),
            names_timeline: std::cell::OnceCell::new(),
            has_names: None,
            scroll_parts: None,
            custom_read: None,
            forced: None,
            custom_readers: None,
            first_line: None,
            invalidation_cache: Default::default(),
            subject_cache: Default::default(),
            positional: None,
            unsupported: HashSet::default(),
            warnings: Vec::new(),
            keyframes: HashMap::default(),
            registered: HashMap::default(),
            functions: None,
            navigates: Vec::new(),
            registered_names: Default::default(),
            rules_added: false,
            starting: Vec::new(),
            counter_styles: Vec::new(),
            position_tries: Default::default(),
            font_faces: Vec::new(),
        }
    }

    fn add_input(&mut self, i: &SheetInput) {
        self.add_text(i, &i.css);
    }

    /// Adds the rules of `css`, the stylesheet's `i` or the end of it.
    fn add_text(&mut self, i: &SheetInput, css: &str) {
        (self.adding, self.owner) = (i.sheets, i.owner);
        let had = std::mem::replace(&mut self.container_rules, false);
        self.add(css, i.origin, &i.source, i.media.as_deref(), None);
        if self.container_rules {
            self.add_other(reuse::Other::Container);
        }
        self.container_rules |= had;
        (self.adding, self.owner) = (DOCUMENT_SHEETS, None);
    }

    /// Adds the stylesheets `inputs` in order (`add` for each), to a cascade that has none yet. With a seed, the ones
    /// the seed's last compilation added the same, in the same order from the first, are not parsed again: their rules
    /// are the seed's (shared), and the seed keeps this cascade's for the next compilation. Nor are those after the ones
    /// that changed, nor the rules a changed one had already, when others were added at its end (`cascade_reuse`).
    pub fn add_all(&mut self, inputs: Vec<SheetInput>, seed: Option<&RefCell<CascadeSeed>>) {
        let Some(seed) = seed else {
            for i in &inputs {
                self.add_input(i);
            }
            return;
        };
        let mut seed = seed.borrow_mut();
        if seed.any_case != self.any_case {
            *seed = CascadeSeed { any_case: self.any_case, ..CascadeSeed::default() };
        }
        let common = seed.inputs.iter().zip(&inputs).take_while(|(a, b)| a == b).count();
        if common > 0 {
            let at = &seed.states[common - 1];
            self.entries = seed.entries[..at.entries].to_vec();
            self.orders = seed.orders[..at.entries].to_vec();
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
            // Their @property, @starting-style, @counter-style and @container rules (a script's stylesheet took the
            // page's registered properties and container queries away).
            for other in Gathered::all(&at.others) {
                self.add_other(other);
            }
            // The faces of the stylesheets it shares, as when they were added (else the fonts would seem to change).
            self.font_faces = seed.font_faces[..at.font_faces].to_vec();
            if common == inputs.len() && common == seed.inputs.len() {
                (self.index, self.stateful, self.conditional) = (seed.index.clone(), seed.stateful.clone(), seed.conditional.clone());
                self.alike = seed.alike.as_ref().map(|alike| Box::new(alike.again()));
            }
            seed.reused += 1;
        }
        let mut states = seed.states[..common].to_vec();
        // The stylesheets after those that changed that are the seed's last ones.
        let rest = inputs.len().min(seed.inputs.len()) - common;
        let last = seed.inputs.iter().rev().zip(inputs.iter().rev()).take(rest).take_while(|(a, b)| a == b).count();
        let (was, now) = (seed.inputs.len() - last, inputs.len() - last);
        let changed = self.mark();
        for i in &inputs[common..now] {
            // (One a script added rules to the end of: those alone are read.)
            let had = (states.len() == common && common < was).then(|| seed.states[common].clone());
            if let Some((had, added)) = had.and_then(|had| reuse::added_text(&seed.inputs[common], i, &had).map(|added| (had, added))) {
                self.take_sheet(&seed, common);
                let mark = self.mark();
                self.add_text(i, added);
                states.push(Rc::new(self.state_after(Some(&had), &mark, Some(css_parser::ends_between_rules(added)))));
                continue;
            }
            let mark = self.mark();
            self.add_input(i);
            states.push(Rc::new(self.state_after(states.last().map(|s| &**s), &mark, None)));
        }
        let shadows = inputs[now..].iter().any(|i| i.sheets != DOCUMENT_SHEETS);
        let alike = last > 0 && self.adds_alike(&seed, common, was, &changed, shadows);
        for (k, i) in inputs[now..].iter().enumerate() {
            let mark = self.mark();
            let state = if alike {
                self.take_sheet(&seed, was + k);
                self.state_taken(&seed, was + k, states.last().map(|s| &**s))
            } else {
                self.add_input(i);
                self.state_after(states.last().map(|s| &**s), &mark, None)
            };
            states.push(Rc::new(state));
        }
        let held = states.last().map_or(0, |s| s.held);
        if common < inputs.len() || common < seed.inputs.len() {
            seed.drop_indexes();
        }
        // Past the budget the seed keeps nothing (the next compilation parses the page's stylesheets again).
        if held > SEED_HELD_AT_MOST {
            if std::env::var_os("LF_TRACE_SHEETS").is_some() {
                eprintln!("trace: sheets: the cascade's seed keeps nothing: {held} layers, warnings and unsupported features (at most {SEED_HELD_AT_MOST})");
            }
            (seed.inputs, seed.states, seed.entries, seed.orders, seed.font_faces) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
            seed.drop_indexes();
            seed.dropped = Some("the page's stylesheets declare more layers, warnings and unsupported features than a seed keeps");
            return;
        }
        seed.inputs = inputs;
        seed.states = states;
        seed.entries = self.entries.clone();
        seed.orders = self.orders.clone();
        seed.font_faces = self.font_faces.clone();
    }

    /// Gives the seed this cascade's rule indexes (built while the page was compiled), for the next compilation that
    /// adds the same stylesheets.
    pub fn keep_indexes(&self, seed: &RefCell<CascadeSeed>) {
        let mut seed = seed.borrow_mut();
        if seed.entries.len() == self.entries.len() && seed.entries.iter().zip(&self.entries).all(|(a, b)| Rc::ptr_eq(a, b)) {
            seed.take_indexes(self);
        }
    }

    /// The viewport media queries are answered for.
    pub fn media(&self) -> Media {
        self.viewport
    }

    /// The screen's pixels a CSS pixel covers, which the page is styled for (`device::set_pixel_ratio`, when it was
    /// compiled); asked by what depends on it (`ratio_asked`).
    pub fn ratio(&self) -> f64 {
        self.ratio_asked.set(true);
        self.ratio
    }

    /// `ratio`, for the page itself: nothing of it asks it.
    pub(crate) fn ratio_styled(&self) -> f64 {
        self.ratio
    }

    /// The page is on a screen of another density: whether that is another than it was styled for.
    pub fn set_ratio(&mut self, ratio: f64) -> bool {
        if ratio == self.ratio {
            return false;
        }
        self.ratio = ratio;
        self.holds.clear();
        self.holding = moment();
        self.forget_matches();
        true
    }

    /// The density the page is styled for; None when nothing of it asked it yet.
    pub fn ratio_asked(&self) -> Option<f64> {
        self.ratio_asked.get().then_some(self.ratio)
    }

    fn less_motion(&self) -> bool {
        self.motion_asked.set(true);
        self.less_motion
    }

    /// The user's wish for less motion is now `less`: whether a rule of the page asked for it and is answered otherwise.
    pub fn set_less_motion(&mut self, less: bool) -> bool {
        if less == self.less_motion {
            return false;
        }
        self.less_motion = less;
        self.holds.clear();
        self.holding = moment();
        self.forget_matches();
        self.motion_asked.get()
    }

    pub fn set_media(&mut self, value: Media) {
        if value == self.viewport {
            return;
        }
        self.viewport = value;
        self.holds.clear();
        self.holding = moment();
        self.forget_matches();
    }

    /// What the elements match may be otherwise: a condition may hold no longer.
    fn forget_matches(&mut self) {
        self.matched_rules.clear();
        if let Some(alike) = &mut self.alike {
            alike.forget();
        }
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

    /// `holds` for a rule's conditions: answered once for all the rules of its block.
    fn block_holds(&mut self, block: &BlockShared) -> bool {
        let (when, held) = block.holds.get();
        if when == self.holding {
            return held;
        }
        let holds = self.holds(&block.conditions);
        block.holds.set((self.holding, holds));
        holds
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
        let (sheet, selectors) = match crate::sheets_ahead::take(css) {
            Some(read) => (read.sheet, read.selectors),
            None => (css_parser::parse_stylesheet(css), Default::default()),
        };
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
        let mut values = SheetDeclarations { source: Rc::from(source), values: HashSet::default(), block: None };
        // (Selectors read ahead are read without the namespaces of their sheet.)
        let spaces = namespaces(&sheet.rules);
        let outer = std::mem::replace(&mut self.selectors_read, if spaces.is_empty() { selectors } else { Default::default() });
        selector::with_namespaces(spaces, || {
            self.with_condition(media_list, |c| c.flatten(sheet.rules, origin, &mut values, &key, prefix.as_deref(), None));
        });
        self.selectors_read = outer;
        // (The next sheet's first rule forgets again what is made of these from now on.)
        self.rules_added = false;
    }

    fn flatten(&mut self, rules: Vec<Rule>, origin: Origin, sheet: &mut SheetDeclarations, layer: &Rc<[i32]>, layer_name: Option<&str>, unknown: Option<&str>) {
        for rule in rules {
            match rule {
                Rule::Style { selectors, declarations } => self.add_style_rule(selectors, declarations, origin, sheet, layer, unknown),
                Rule::Block { name, prelude, rules } if name == "media" => {
                    if self.evaluate(&prelude).is_none() {
                        let why = unknown.map(str::to_string).unwrap_or_else(|| format!("@media {prelude}"));
                        self.flatten(rules, origin, sheet, layer, layer_name, Some(&why));
                    } else {
                        self.with_condition(Some(&prelude), |c| c.flatten(rules, origin, sheet, layer, layer_name, unknown));
                    }
                }
                Rule::Block { name, prelude, rules } if name == "supports" => {
                    if supports(&prelude) {
                        self.flatten(rules, origin, sheet, layer, layer_name, unknown);
                    }
                }
                Rule::Block { name, prelude, rules } if name == "layer" => {
                    let full = self.block_layer_name(&prelude, layer_name);
                    // A layer named too deep: the block is dropped, its rules with it.
                    let Some(path) = self.register(&full) else { continue };
                    self.flatten(rules, origin, sheet, &direct_rules(&path), Some(&full), unknown);
                }
                Rule::Block { name, prelude, rules } if name == "container" => {
                    self.container_rules = true;
                    let condition = container_condition(&prelude);
                    self.with_condition(Some(&condition), |c| c.flatten(rules, origin, sheet, layer, layer_name, unknown));
                }
                // (A shadow tree's are not kept: they would be matched in every tree.)
                Rule::Block { name, rules, .. } if name == "starting-style" => {
                    if self.adding == DOCUMENT_SHEETS && self.scope.is_none() {
                        self.add_starting(&rules);
                    }
                }
                Rule::Block { name, prelude, rules } if name == "scope" => {
                    let Some(scope) = scope::Scope::new(&prelude, self.any_case, self.owner, self.scope.clone()) else {
                        self.warnings.push(format!("rule dropped: @scope {prelude}"));
                        continue;
                    };
                    let outer = self.scope.replace(Rc::new(scope));
                    self.flatten(rules, origin, sheet, layer, layer_name, unknown);
                    self.scope = outer;
                }
                Rule::Block { name, prelude, rules } if name == "keyframes" || name == "-webkit-keyframes" => self.add_keyframes(&prelude, &rules),
                // (A shadow tree's name is its own: it does not take the document's.)
                Rule::Block { name, prelude, rules } if name == "function" => {
                    if let Some((name, function)) = crate::compiler::Function::read(&prelude, &rules, &self.conditions, layer)
                        && (self.adding == DOCUMENT_SHEETS || self.functions.as_ref().is_none_or(|f| !f.contains_key(&name)))
                    {
                        self.add_other(reuse::Other::Function(name, Rc::new(function)));
                    }
                }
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
                Rule::At { name, prelude } if name == "import" => self.import(&prelude, origin, layer_name),
                Rule::Property { name, descriptors } if name == crate::css_parser::VIEW_TRANSITION_RULE => {
                    let value = |name: &str| descriptors.iter().rev().find(|d| d.property.eq_ignore_ascii_case(name)).map(|d| d.value.trim());
                    // (Of the document alone.)
                    if self.adding == DOCUMENT_SHEETS {
                        let types = value("types").filter(|types| !types.eq_ignore_ascii_case("none")).unwrap_or("").to_string();
                        let auto = value("navigation").is_some_and(|v| v.eq_ignore_ascii_case("auto"));
                        self.add_other(reuse::Other::Navigates(self.conditions.clone(), auto.then_some(types)));
                    }
                }
                Rule::Property { name, descriptors } => {
                    let pairs: Vec<(String, String)> = descriptors.iter().map(|d| (d.property.to_ascii_lowercase(), d.value.clone())).collect();
                    if let Some((name, registered)) = crate::registered::register(&name, &pairs) {
                        self.add_other(reuse::Other::Registered(name, Rc::new(registered)));
                    }
                }
                Rule::At { .. } => {}
                Rule::FontFace { declarations } => self.font_face(&declarations),
                Rule::CounterStyle { name, descriptors } => self.add_counter_style(&name, &descriptors),
                // (A shadow tree's are its own: not kept. Names are compared as the values naming them are kept.)
                Rule::PositionTry { name, declarations } => {
                    let name = name.trim().to_lowercase();
                    if self.adding == DOCUMENT_SHEETS && name.starts_with("--") {
                        self.add_other(reuse::Other::PositionTry(name, Rc::new(declarations)));
                    }
                }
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
                // (An important declaration has no place in a keyframe: CSS Animations 1 §3.)
                Rule::Style { selectors, declarations } => Some((selectors.clone(), declarations.iter().filter(|d| !d.important).cloned().collect())),
                _ => None,
            })
            .collect();
        let name = prelude.trim().trim_matches(['"', '\'']).to_string();
        // (A shadow tree's name is its own: it does not take the document's.)
        if self.adding != DOCUMENT_SHEETS && self.keyframes.contains_key(&name) {
            return;
        }
        self.keyframes_journal.push((name.clone(), frames.clone()));
        self.keyframes.insert(name, frames);
    }

    /// An @counter-style rule of a name of its own (CSS Counter Styles 3 §3): not none, not a CSS-wide keyword, not one of
    /// the styles a page does not redefine (decimal and the symbols drawn). The last of a name wins.
    fn add_counter_style(&mut self, name: &str, descriptors: &[Declaration]) {
        let name = name.trim();
        let lower = crate::compiler::lower_invariant(name);
        if name.is_empty()
            || name.contains(' ')
            || matches!(lower.as_str(), "decimal" | "disc" | "square" | "circle" | "disclosure-open" | "disclosure-closed")
            || matches!(lower.as_str(), "none" | "initial" | "inherit" | "unset" | "default" | "revert" | "revert-layer")
        {
            return;
        }
        let name = if name != lower && crate::compiler::counter_styles::is_predefined(&lower) { lower } else { name.to_string() };
        self.add_other(reuse::Other::CounterStyle(name, descriptors.to_vec()));
    }

    /// An @font-face rule: its family, weight and style named as the platform's faces are, and its first TrueType,
    /// OpenType, WOFF 1.0 or WOFF 2.0 source, its CSS escapes read (VS Code's `CSS.escape`d `file\:\/\/\/…`): a WOFF
    /// is decoded to its sfnt when the site's faces are registered (`woff::font_file`).
    fn font_face(&mut self, declarations: &[crate::css_parser::Declaration]) {
        if declarations.iter().any(|d| d.property.starts_with(crate::css_parser::FEATURE_VALUES)) {
            self.feature_values(declarations);
            return;
        }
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
            // None given is `auto` (CSS Fonts 4 §4.4): all the weights a variable file has. A file without the axis is
            // the family's one face, whatever the range.
            _ => ANY_WEIGHT,
        };
        let weight = range.0;
        let italic = value("font-style").is_some_and(|s| s.starts_with("italic") || s.starts_with("oblique"));
        // Every source of a format the host reads, in order: the first that loads is the face's (as a browser falls
        // back to the next source when one fails).
        let mut files = Vec::new();
        // (Between top-level commas: the one of a data: URL is in its url(), quoted or not.)
        for part in crate::selector::split_top_level(&src, b',') {
            let part = part.trim();
            // A face the machine has, by its name (`local("Arial")`).
            if part.get(..6).is_some_and(|f| f.eq_ignore_ascii_case("local(")) {
                if let Some(close) = part.rfind(')') {
                    files.push(format!("local({})", css_unescape(part[6..close].trim().trim_matches(['"', '\'']))));
                }
                continue;
            }
            let Some(open) = part.find("url(") else { continue };
            let Some(close) = url_end(&part[open..]) else { continue };
            let address = css_unescape(part[open + 4..open + close].trim().trim_matches(['"', '\'']));
            let format = part[open + close..].to_ascii_lowercase();
            let data = address.get(..5).is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"));
            let lower = if data { String::new() } else { address.to_ascii_lowercase() };
            let path = lower.split(['?', '#']).next().unwrap_or("");
            // Its format() by its exact name: truetype, opentype, woff (WOFF 1.0) or woff2 (WOFF 2.0), their -variations
            // too; embedded-opentype (an .eot, which only names "opentype" inside it) and svg are not read. Without
            // format(), any file but one of those by its extension: what it holds says what it is once it is there, as a
            // browser finds out (an address that ends in no extension, a service's).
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
                None => data || !(path.ends_with(".eot") || path.ends_with(".svg") || path.ends_with(".svgz")),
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
        // (A percentage, none negative; `normal` and what does not read leave the file's own.)
        let part = |name: &str| {
            value(name).and_then(|v| crate::values::number(v.strip_suffix('%')?.trim())).filter(|p| (0.0..=10_000.0).contains(p)).map(|p| p / 100.0)
        };
        let metrics = FaceMetrics {
            size: part("size-adjust").filter(|&s| s > 0.0).unwrap_or(1.0),
            ascent: part("ascent-override"),
            descent: part("descent-override"),
            gap: part("line-gap-override"),
        };
        // (`normal`, and what does not read, ask for nothing.)
        let settings = FaceSettings {
            features: value("font-feature-settings").filter(|v| !crate::var_instance::font_features("", v).is_empty()).unwrap_or_default(),
            variations: value("font-variation-settings").filter(|v| !crate::var_instance::variation_settings(v).is_empty()).unwrap_or_default(),
        };
        let settings = (settings != FaceSettings::default()).then(|| Box::new(settings));
        // Declared again with other sources, it is noted beside the first: the last whose file loads is the one drawn
        // (`add_site_faces`), as a browser takes the last of a family's faces that match.
        let last = self.font_faces.iter().rev().find(|r| r.face == face && r.ranges == ranges && r.weight == range);
        if last.is_none_or(|r| r.sources != files || r.metrics != metrics || r.settings != settings) {
            // (`fallback` and `optional` hide them a tenth of a second: shown at once.)
            let hides = !value("font-display").is_some_and(|d| ["swap", "fallback", "optional"].iter().any(|shown| d.eq_ignore_ascii_case(shown)));
            self.font_faces.push(FontFaceRule { face, family, italic, weight: range, sources: files, ranges, metrics, hides, alternates: Vec::new(), settings });
        }
    }

    /// An @font-feature-values rule: kept among the faces' rules, one a family, with nothing to load.
    fn feature_values(&mut self, declarations: &[crate::css_parser::Declaration]) {
        let mut alternates = Vec::new();
        for d in declarations {
            let Some(kind) = d.property.strip_prefix(crate::css_parser::FEATURE_VALUES) else { continue };
            let mut words = d.value.split_ascii_whitespace();
            let Some(name) = words.next() else { continue };
            // (One value that is no number, or one too many to be meant, and the name is not given.)
            if let Ok(values) = words.map(str::parse::<u16>).collect::<Result<Vec<_>, _>>()
                && (1..=99).contains(&values.len())
            {
                alternates.push((kind.to_string(), name.to_ascii_lowercase(), values));
            }
        }
        let families = declarations.iter().find(|d| d.property == "font-family").map(|d| d.value.clone()).unwrap_or_default();
        for family in crate::selector::split_top_level(&families, b',') {
            let family = crate::compiler::lower_invariant(family.trim().trim_matches(['"', '\'']).trim());
            if !family.is_empty() {
                self.font_faces.push(FontFaceRule {
                    face: String::new(),
                    family,
                    italic: false,
                    weight: ANY_WEIGHT,
                    sources: Vec::new(),
                    ranges: Vec::new(),
                    metrics: FaceMetrics::NORMAL,
                    hides: false,
                    alternates: alternates.clone(),
                    settings: None,
                });
            }
        }
    }

    fn add_style_rule(&mut self, selectors: String, declarations: Vec<Declaration>, origin: Origin, sheet: &mut SheetDeclarations, layer: &Rc<[i32]>, unknown: Option<&str>) {
        let read = if self.selectors_read.is_empty() { None } else { self.selectors_read.remove(&(selectors.as_ptr() as usize)) };
        let list = match read.unwrap_or_else(|| selector::parse(&selectors, false)) {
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
        let sheets = if origin == Origin::UserAgent { EVERY_TREE } else { self.adding };
        let rule = Rc::new(RuleShared {
            block: sheet.block(sheets, origin, layer, unknown, &self.conditions),
            declarations: declarations.into_iter().map(|d| sheet.intern(d)).collect(),
            selectors: selectors.into(),
        });
        for mut selector in list.selectors {
            if self.any_case {
                selector::lower_names(&mut selector);
            }
            self.orders.push(at);
            let ancestor_keys = selector::ancestor_keys(&selector);
            let mut subject = selector.subject_in();
            let (scoped, selector) = match &self.scope {
                None => (None, selector),
                Some(scope) => {
                    // (Its root the host: `:scope` is an element of its own tree, or that host.)
                    if subject == SubjectIn::Tree && self.adding != DOCUMENT_SHEETS && scope.may_be_host() && selector::is_of_scope(&selector) {
                        subject = SubjectIn::Host;
                    }
                    let (scoped, named) = scope::Scoped::new(scope, selector);
                    (Some(Box::new(scoped)), named)
                }
            };
            self.entries.push(Rc::new(Entry {
                rule: rule.clone(),
                ancestor_keys,
                has: selector::uses_has(&selector),
                subject,
                selector,
                scoped,
                hashed: std::cell::Cell::new(None),
                kind: std::cell::OnceCell::new(),
            }));
        }
        if !std::mem::replace(&mut self.rules_added, true) {
            self.forget_rules();
        }
    }

    /// What was made of the rules, before some are added.
    fn forget_rules(&mut self) {
        self.index = None;
        self.stateful = None;
        self.conditional = None;
        self.all_conditions = None;
        self.container_queries = std::cell::OnceCell::new();
        self.contained_pseudo = std::cell::OnceCell::new();
        self.contained_styles = std::cell::OnceCell::new();
        self.invalidation_index = None;
        self.has_names = None;
        self.scroll_parts = None;
        self.custom_read = None;
        self.forced = None;
        self.custom_readers = None;
        self.first_line = None;
        self.invalidation_cache = Default::default();
        self.subject_cache = Default::default();
        self.positional = None;
        self.alike = None;
        self.matched_rules.clear();
        self.weighed.clear();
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
    pub fn cascade(&mut self, dom: &Dom, element: ElementId, inline_style: Option<&str>, pseudo: &mut Vec<(crate::atom::Atom, Cascaded)>) -> Vec<Cascaded> {
        let (own, of_pseudo) = self.cascade_shared(dom, element, inline_style);
        pseudo.extend_from_slice(&of_pseudo);
        own.to_vec()
    }

    /// `cascade`, as the lists kept of them.
    pub fn cascade_shared(&mut self, dom: &Dom, element: ElementId, inline_style: Option<&str>) -> (Own, OfPseudo) {
        crate::breaks::step();
        let cur_state = selector::state();
        // An inspector's edits (`set_edits`): applied, and nothing cached while they are set.
        let edits = inspect::edits();
        if self.kept.is_some() && edits.is_none() && !self.matched_rules.contains_key(&element) {
            self.match_kept(dom, element);
        }
        if !cur_state.any_state
            && edits.is_none()
            && let Some((st, declared, pseudo)) = self.matched_rules.get(&element)
            && *st == cur_state
            && declared.fits(&self.entries)
        {
            let (declared, pseudo) = (declared.clone(), pseudo.clone());
            return self.served(&declared, pseudo, inline_style);
        }
        if !cur_state.any_state
            && edits.is_none()
            && let Some(matched) = self.match_alike(dom, element)
        {
            let (declared, pseudo) = (matched.1.clone(), matched.2.clone());
            self.matched_rules.insert(element, matched);
            return self.served(&declared, pseudo, inline_style);
        }
        let mut rules: Vec<u32> = Vec::new();
        let mut ups: Vec<(u32, u16)> = Vec::new();
        let mut found: Vec<Found> = Vec::new();
        let mut generated: Vec<(crate::atom::Atom, Found)> = Vec::new();
        let mut exhausted = false;
        let candidates = self.index().candidates(dom, element);
        let within = self.trees.around(dom, element);
        // The ancestor filter: the element's ancestors' keys once, each rule needing one they lack passed over.
        let mut ancestors = None;
        for candidate in candidates {
            // Each rule tried is a step of the matching's budget, and each name its ancestor filter asks for, whether the
            // filters pass it over or not (the audit of 2026-11-25, N-3): past it the page is refused, and nothing more is
            // tried.
            // (Not a rule of another tree's style sheets.)
            if !self.entries[candidate].is_of(&within) {
                continue;
            }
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
            let (m, up) = entry.matches_from(dom, element, &within, &mut why);
            if m == Match::No {
                continue;
            }
            if m == Match::Unknown || entry.unknown.is_some() {
                let reason = why.or_else(|| entry.unknown.as_deref().map(str::to_string)).unwrap_or_default();
                let text = format!("{reason} ({})", entry.source());
                self.note_unsupported(text);
                continue;
            }
            let Some(edits) = edits.as_deref() else {
                rules.push(candidate as u32);
                if up != scope::UNSCOPED {
                    ups.push((candidate as u32, up));
                }
                continue;
            };
            let order = self.orders[candidate];
            entry.push_edited(order, up, &inspect::applied(&entry.declarations, Some(edits), order, &entry.selectors, &entry.sheet), &mut found, &mut generated);
        }
        if edits.is_some() {
            return (self.own_edited(found, inline_style), Cascade::generated_edited(generated));
        }
        let (declared, pseudo) = self.weighed_scoped(&rules, &ups);
        if !exhausted && !cur_state.any_state {
            self.matched_rules.insert(element, (cur_state, declared.clone(), pseudo.clone()));
        }
        (self.own(&declared, inline_style), pseudo)
    }

    /// What the rules the element matched give it, its style attribute's declarations added; nothing past the matching's
    /// budget.
    fn served(&mut self, declared: &Rc<Declared>, pseudo: OfPseudo, inline_style: Option<&str>) -> (Own, OfPseudo) {
        if !selector::spend(1, &mut None) {
            return (Own::none(), OfPseudo::default());
        }
        (self.own(declared, inline_style), pseudo)
    }

    /// Whether a rule the element matched declares a property `of` wants (its own style apart): true when what it
    /// matches is not known yet, or a rule may roll others back. An icon's hundred paths, which the page's rules rarely
    /// name, are asked for their SVG properties each time a script changes one.
    pub fn may_declare(&self, element: ElementId, of: impl Fn(&str) -> bool) -> bool {
        if inspect::edits().is_some() {
            return true;
        }
        let Some((state, found, _)) = self.matched_rules.get(&element).filter(|m| m.0 == selector::state()) else { return true };
        if state.any_state {
            return true;
        }
        found.places().iter().any(|&(at, i)| {
            let declaration = self.entries.get(at as usize).and_then(|e| e.declarations.get(i as usize));
            declaration.is_none_or(|d| of(d.property.as_str()))
        })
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
        if !self.entries[candidate].conditions.is_empty() {
            let entry = self.entries[candidate].clone();
            let of_pseudo = || entry.selector.pseudo_element().is_some();
            if !self.block_holds(&entry) || entry.contained && !self.container_holds(dom, element, of_pseudo(), &entry.conditions) {
                return false;
            }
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
            // (One not known is no truer turned round: CSS Conditional 5 §2.)
            if self.query_box.get().is_none() && unknown_feature(&text[3..]) {
                return Ok(Some(false));
            }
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
        let length = |v: &str| if name == "resolution" { dppx(v) } else { self.media_length(v) };
        let bound = length(if name_left { right } else { left });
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
            let upper = length(right2.trim());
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
                    for mut selector in list.selectors {
                        if self.any_case {
                            selector::lower_names(&mut selector);
                        }
                        self.add_other(reuse::Other::Starting(selector, declarations.clone(), at));
                    }
                }
                Rule::Block { name, prelude, rules } if name == "media" && self.evaluate(prelude) == Some(true) => self.add_starting(rules),
                Rule::Block { name, rules, .. } if name == "starting-style" || name == "layer" => self.add_starting(rules),
                _ => {}
            }
        }
    }

    /// The types of the view transition a navigation from this page, or to it, has (`@view-transition { navigation: auto }`,
    /// CSS View Transitions 2 §2.2): the last rule's whose conditions hold; None without one.
    pub fn navigation_transition(&self) -> Option<&str> {
        let there = |conditions: &[String]| conditions.iter().all(|query| query.starts_with(CONTAINER_MARK) || self.evaluate(query) != Some(false));
        self.navigates.iter().rev().find(|(conditions, _)| there(conditions)).and_then(|(_, types)| types.as_deref())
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

    /// Whether an @container rule is a pseudo-element's, which asks the element it is of when that one is a container.
    pub fn asks_own_container(&self) -> bool {
        self.container_rules
            && *self.contained_pseudo.get_or_init(|| self.entries.iter().any(|e| e.contained && e.selector.pseudo_element().is_some()))
    }

    /// Whether an @container rule asks a `style()`: any element is then a container (CSS Conditional 5 §3.3).
    pub fn asks_styles(&self) -> bool {
        let asks = |c: &String| c.starts_with(CONTAINER_MARK) && c.contains("style(");
        self.container_rules && *self.contained_styles.get_or_init(|| self.entries.iter().any(|e| e.contained && e.conditions.iter().any(asks)))
            || self.functions.as_ref().is_some_and(|all| all.values().flatten().any(|f| f.queries().any(asks)))
    }

    /// Whether each @container condition among `conditions` holds for `element`, or for a pseudo-element of it
    /// (`of_pseudo`; CSS Conditional 5 §3.1): its query against its nearest ancestor container of the name it gives (any,
    /// without one), the element being the first ancestor of its pseudo-elements; false without such a container.
    /// A size feature the container cannot answer (a height in an inline-size one) is unknown: false.
    pub fn container_holds(&self, dom: &Dom, element: ElementId, of_pseudo: bool, conditions: &[String]) -> bool {
        for condition in conditions {
            let Some(rest) = condition.strip_prefix(CONTAINER_MARK) else { continue };
            let Some((name, query)) = rest.split_once(CONTAINER_MARK) else { return false };
            let least = axes_asked(query);
            let mut e = if of_pseudo { Some(element) } else { dom[element].parent };
            let found = loop {
                let Some(p) = e else { break None };
                if let Some(b) = self.containers.get(&p)
                    && b.kind >= least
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
            if !self.container_answers(b, query) {
                return false;
            }
        }
        true
    }

    /// Whether an @container query holds for this container.
    fn container_answers(&self, b: &ContainerBox, query: &str) -> bool {
        let height = if b.kind == 2 { b.height } else { f64::NAN };
        self.query_box.set(Some((b.width, height, b.font_size)));
        *self.query_style.borrow_mut() = b.custom.clone().map(|custom| (custom, b.font_size));
        let holds = self.condition(query, 0).unwrap_or(Some(false)) == Some(true);
        self.query_box.set(None);
        *self.query_style.borrow_mut() = None;
        holds
    }

    /// Whether an @container query that may be asked of this container answers otherwise `after` than `before`. `read`:
    /// what the queries asked in the same pass took to read; past `MOST_READ` the answer is yes, without asking.
    pub fn container_flips(&self, before: &ContainerBox, after: &ContainerBox, read: &mut usize) -> bool {
        const MOST_READ: usize = 8 << 20;
        let queries = self.container_queries.get_or_init(|| {
            let mut seen: HashSet<&str> = HashSet::default();
            let conditions = self.entries.iter().filter(|e| e.contained).flat_map(|e| e.conditions.iter());
            let each = conditions.filter_map(|c| c.strip_prefix(CONTAINER_MARK).filter(|rest| seen.insert(rest))?.split_once(CONTAINER_MARK));
            each.filter(|(_, query)| !query.is_empty()).map(|(name, query)| (name.into(), query.into())).collect()
        });
        let names = before.names.as_deref().unwrap_or_default();
        queries.iter().any(|(name, query)| {
            *read += 8 + names.len() + query.len();
            *read > MOST_READ
                || (name.is_empty() || names.iter().any(|n| **n == **name)) && self.container_answers(before, query) != self.container_answers(after, query)
        })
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
        if let Some(asked) = feature.strip_prefix("style(").and_then(|f| f.strip_suffix(')')) {
            let style = self.query_style.borrow().clone();
            return style.map_or(Some(false), |(custom, font_size)| crate::compiler::style_holds(self, asked, &custom, font_size));
        }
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
            ("prefers-reduced-motion", Some("no-preference")) => !self.less_motion(),
            ("prefers-reduced-motion", Some("reduce") | None) => self.less_motion(),
            ("prefers-reduced-transparency", Some("no-preference"))
            | ("prefers-contrast", Some("no-preference"))
            | ("forced-colors", Some("none"))
            | ("overflow-block" | "overflow-inline", Some("scroll"))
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
            ("resolution" | "min-resolution" | "max-resolution", Some(dpr)) => resolution(key, dpr, self.ratio()),
            ("-webkit-device-pixel-ratio" | "-webkit-min-device-pixel-ratio" | "-webkit-max-device-pixel-ratio", Some(ratio)) => {
                parse_double(ratio).is_some_and(|r| {
                    let ratio = self.ratio();
                    if key.contains("min") {
                        ratio >= r
                    } else if key.contains("max") {
                        ratio <= r
                    } else {
                        r == ratio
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
            "resolution" => Some(self.ratio()),
            _ => None,
        }
    }

    /// A length in a media query: em and rem are the initial font size, 16 px. A math function is evaluated once its
    /// lengths are pixels (MDN: `@media (width < calc(1rem * 2 + (15rem + 2rem) * 2 + 31rem))`, 1072 px: taken for
    /// unknown, the query was false and a window of 1000 px got the layout of a wider one).
    pub(crate) fn media_length(&self, value: &str) -> Option<f64> {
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
    pub(crate) fn media_unit(&self, number: f64, unit: &str) -> Option<f64> {
        let vw = self.viewport.width;
        let vh = self.viewport.height;
        match unit {
            "px" => Some(number),
            "em" | "rem" => Some(number * 16.0),
            "vw" | "svw" | "lvw" | "dvw" => Some(number * vw / 100.0),
            "vh" | "svh" | "lvh" | "dvh" => Some(number * vh / 100.0),
            "vmin" => Some(number * vw.min(vh) / 100.0),
            "vmax" => Some(number * vw.max(vh) / 100.0),
            "q" => Some(number * 96.0 / 101.6),
            "in" => Some(number * 96.0),
            "cm" => Some(number * 96.0 / 2.54),
            "mm" => Some(number * 96.0 / 25.4),
            "pt" => Some(number * 96.0 / 72.0),
            "pc" => Some(number * 16.0),
            _ => None,
        }
    }

    // What can change an element's style after the page is compiled (CssCascade.States.cs).

    /// The index of all the rules: those of the elements that are not matched as those alike (`alike`).
    fn index(&mut self) -> Rc<RuleIndex> {
        if self.index.is_none() {
            let started = std::time::Instant::now();
            self.index = Some(Rc::new(RuleIndex::new(&self.entries, (0..self.entries.len()).collect())));
            add_index_ms(started);
        }
        self.index.clone().unwrap()
    }

    /// The registered custom properties, one list while none is added.
    pub(crate) fn registered_names(&self) -> &crate::computed::RegisteredNames {
        self.registered_names.get_or_init(|| self.registered.iter().map(|(name, r)| (name.as_str().into(), r.clone())).collect())
    }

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
    /// alike in both from the start and from the end (shared through the seed or parsed again alike), and indexes the
    /// rules between them alone: VS Code's `<style>` elements, each added or changed before a few others, built the
    /// indexes of its 15,000 rules again at each change (some 380 ms of its start). The indexes this cascade has not
    /// built yet: its rules', its state rules', its conditional rules' and its invalidation's. When more than a quarter
    /// of the rules are new, none (each built from nothing when first needed).
    pub fn take_indexes_from(&mut self, before: &Cascade) {
        let n = self.entries.len();
        let (first, last) = self.alike(before);
        let tracing = std::env::var_os("LF_TRACE_SHEETS").is_some();
        if n == 0 || (first + last) * 4 < n * 3 {
            if tracing {
                eprintln!("trace: sheets: the indexes built again: {first} rules of {n} alike from the start, {last} from the end");
            }
            return;
        }
        let started = std::time::Instant::now();
        if self.viewport == before.viewport {
            self.holds = before.holds.clone();
        }
        if first == n && first == before.entries.len() {
            // The same rules: the same indexes.
            self.index = self.index.take().or_else(|| before.index.clone());
            self.stateful = self.stateful.take().or_else(|| before.stateful.clone());
            self.conditional = self.conditional.take().or_else(|| before.conditional.clone());
            self.invalidation_index = self.invalidation_index.take().or_else(|| before.invalidation_index.clone());
            self.positional = self.positional.take().or_else(|| before.positional.clone());
            self.alike = self.alike.take().or_else(|| before.alike.as_ref().map(|a| Box::new(a.again())));
        } else {
            let (was, now) = (before.entries.len() - last, n - last);
            let spliced = |old: &Option<Rc<RuleIndex>>, keep: fn(&Entry) -> bool| {
                let added = (first..now).filter(|&i| keep(&self.entries[i])).collect::<Vec<usize>>();
                old.as_ref().map(|old| Rc::new(RuleIndex::spliced(old, &self.entries, first, was, now, added)))
            };
            let index = self.index.is_none().then(|| spliced(&before.index, |_| true)).flatten();
            let stateful = self.stateful.is_none().then(|| spliced(&before.stateful, is_stateful)).flatten();
            let conditional = self.conditional.is_none().then(|| spliced(&before.conditional, is_conditional)).flatten();
            self.index = self.index.take().or(index);
            self.stateful = self.stateful.take().or(stateful);
            self.conditional = self.conditional.take().or(conditional);
            if self.alike.is_none() {
                self.alike = before.alike.as_ref().map(|a| Box::new(a.spliced(&self.entries, first, was, now)));
            }
            if self.invalidation_index.is_none()
                && let Some(old) = &before.invalidation_index
            {
                let added = invalidation_index(&self.entries, first..now);
                let splice = reuse::Splice { kept: first as u32, tail: was as u32, to: now as u32 };
                let mut lists = old.iter().zip(added.iter()).map(|(old, added)| Lists::spliced(old, &splice, added, 0));
                self.invalidation_index = Some(Rc::new(std::array::from_fn(|_| lists.next().unwrap())));
            }
            // (What the rules matching by an element's place reach, when none of those that changed does.)
            let by_place = |e: &Rc<Entry>| {
                e.selector.combinators.iter().any(|&c| matches!(c, b'+' | b'~')) || e.selector.compounds.iter().any(by_place)
            };
            if self.positional.is_none() && !self.entries[first..now].iter().chain(&before.entries[first..was]).any(by_place) {
                self.positional = before.positional.clone();
            }
        }
        add_index_ms(started);
        if tracing {
            eprintln!(
                "trace: sheets: the indexes kept for {first} rules of {n} alike from the start and {last} from the end ({} then), in {:.1} ms",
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
        let mut by_pointer: HashMap<*const Entry, usize> = HashMap::with_capacity_and_hasher(new.len(), Default::default());
        for (place, &i) in new.iter().enumerate() {
            by_pointer.insert(Rc::as_ptr(&self.entries[i]), place);
        }
        let mut by_content: Option<HashMap<u64, usize>> = None;
        old.iter()
            .map(|&i| {
                let entry = &before.entries[i];
                by_pointer.get(&Rc::as_ptr(entry)).copied().or_else(|| {
                    let contents = by_content.get_or_insert_with(|| {
                        let mut m = HashMap::with_capacity_and_hasher(new.len(), Default::default());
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
        index.may_match(&self.entries, dom, element, &self.trees)
    }

    /// Forgets what was found about `element` for its states (its attributes changed: what it matches may have).
    pub fn forget(&mut self, element: ElementId) {
        self.state_reach.remove(&element);
        self.forget_matched(element);
    }

    /// Forgets the rules it matched alone: a container above it has another size, which an @container rule asks.
    pub fn forget_matched(&mut self, element: ElementId) {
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

    /// Whether a rule or a keyframe reads a custom property with `var()`.
    pub fn reads_custom(&mut self, name: &str) -> bool {
        self.times_read(name) > 0
    }

    /// How many declarations of the page's rules and keyframes read a custom property.
    pub fn times_read(&mut self, name: &str) -> u32 {
        let of = (self.entries.len(), self.keyframes_journal.len());
        if self.custom_read.as_ref().is_none_or(|(at, _)| *at != of) {
            let (mut names, mut times) = (HashSet::default(), HashMap::<String, u32>::default());
            let rules = self.entries.iter().flat_map(|e| e.declarations.iter().map(|d| d.value.as_str()));
            let keyframes = self.keyframes.values().flatten().flat_map(|(_, ds)| ds.iter().map(|d| d.value.as_str()));
            let functions = self.functions.iter().flat_map(|f| f.values().flatten()).flat_map(|f| f.values());
            for value in rules.chain(keyframes).chain(functions) {
                names_read(value, &mut names);
                for name in names.drain() {
                    *times.entry(name).or_default() += 1;
                }
            }
            self.custom_read = Some((of, times));
        }
        self.custom_read.as_ref().and_then(|(_, times)| times.get(name)).copied().unwrap_or(0)
    }

    /// The elements a declaration that reads a custom property may be for: those the subjects of its rules may be, all of them
    /// for a keyframe's or a function's, and for a subject that names nothing.
    pub fn readers_of(&mut self, name: &str) -> Rc<Invalidation> {
        let of = (self.entries.len(), self.keyframes_journal.len());
        if self.custom_readers.as_ref().is_none_or(|(at, _)| *at != of) {
            self.custom_readers = Some((of, HashMap::default()));
        }
        if let Some(known) = self.custom_readers.as_ref().and_then(|(_, known)| known.get(name)) {
            return known.clone();
        }
        let mut names = HashSet::default();
        let mut reads = |value: &str| {
            names.clear();
            value.contains(name) && {
                names_read(value, &mut names);
                names.contains(name)
            }
        };
        let mut readers = Invalidation::default();
        let elsewhere = self.keyframes.values().flatten().flat_map(|(_, ds)| ds.iter().map(|d| d.value.as_str()));
        let functions = self.functions.iter().flat_map(|f| f.values().flatten()).flat_map(|f| f.values());
        readers.all = elsewhere.chain(functions).any(&mut reads);
        for entry in self.entries.iter() {
            if !readers.all && entry.declarations.iter().any(|d| reads(&d.value)) {
                match entry.selector.compounds.last() {
                    Some(subject) => readers.add(&keys_of(subject)),
                    None => readers.all = true,
                }
            }
        }
        let readers = Rc::new(readers);
        self.custom_readers.as_mut().expect("made above").1.insert(name.to_string(), readers.clone());
        readers
    }

    /// Whether a rule's selector names this attribute, in a `:has()` too, or may in its `@scope`.
    pub fn names_attribute(&mut self, name: &str) -> bool {
        let _ = self.invalidation(&[]);
        self.invalidation_index.as_ref().is_some_and(|index| index[2].get_key_value(name).is_some())
            || self.has_may_see(&[(3, name.to_string())])
            || self.entries.iter().any(|e| e.scoped.is_some())
    }

    /// Whether a rule gives a transformation, or an opacity other than 1, with `!important`: above an element's own style, and
    /// perhaps with the value it has. (`none`, as the browser's own sheet gives a full-screen element, is no transformation.)
    pub fn forces_a_transform_or_an_opacity(&mut self) -> bool {
        let count = self.entries.len();
        match self.forced {
            Some((of, forced)) if of == count => forced,
            _ => {
                let forces = |d: &Declaration| {
                    d.important
                        && matches!(d.property.as_str(), "transform" | "-webkit-transform" | "opacity" | "-webkit-opacity")
                        && !matches!(d.value.trim(), "none" | "1" | "initial" | "unset" | "revert")
                };
                let forced = self.entries.iter().any(|e| e.declarations.iter().any(|d| forces(d)));
                self.forced = Some((count, forced));
                forced
            }
        }
    }

    /// Whether a rule is for the parts of a scroll container (`::scroll-button()`, `::scroll-marker-group`,
    /// `::scroll-marker`).
    pub fn has_scroll_parts(&mut self) -> bool {
        let count = self.entries.len();
        match self.scroll_parts {
            Some((of, has)) if of == count => has,
            _ => {
                let has = self.entries.iter().any(|e| e.selector.pseudo_element().is_some_and(|name| name.starts_with("scroll-")));
                self.scroll_parts = Some((count, has));
                has
            }
        }
    }

    /// Whether a rule is for `::first-line`.
    pub fn has_first_line(&mut self) -> bool {
        let count = self.entries.len();
        match self.first_line {
            Some((of, has)) if of == count => has,
            _ => {
                let has = self.entries.iter().any(|e| e.selector.pseudo_element() == Some("first-line"));
                self.first_line = Some((count, has));
                has
            }
        }
    }

    /// Whether a change of these (as `invalidation` takes them) on an element may turn what some rule's `:has()` finds: one
    /// of them is named in its argument, or they may turn a pseudo-class and it names one.
    pub fn has_may_see(&mut self, features: &[(u8, String)]) -> bool {
        let of = (self.entries.len(), self.starting.len());
        if self.has_names.as_ref().is_none_or(|n| (n.0, n.1) != of) {
            let mut found = Vec::new();
            for selector in self.entries.iter().filter(|e| e.has).map(|e| &e.selector).chain(self.starting.iter().map(|s| &s.0)) {
                for compound in selector.compounds.iter() {
                    has_features(compound, &mut found);
                }
            }
            self.has_names = Some((of.0, of.1, found.into_iter().collect()));
        }
        let names = &self.has_names.as_ref().unwrap().2;
        !names.is_empty()
            && features.iter().any(|(kind, name)| {
                if *kind == 4 { names.iter().any(|n| n.0 == 4) } else { names.iter().any(|n| n.0 == *kind && n.1.eq_ignore_ascii_case(name)) }
            })
    }

    /// The subjects' compounds of the rules (among `rules`, those naming it somewhere) naming one id, class, attribute or
    /// pseudo-class in their subject, or in their @scope (whose root or limit the subject may be): by their types, and by
    /// their keys; every element for a subject naming it in a selector list with a combinator or a sibling count.
    fn subjects_naming(&self, kind: u8, name: &str, rules: &[u32]) -> (Invalidation, Invalidation) {
        let (mut by_type, mut by_keys) = (Invalidation::default(), Invalidation::default());
        let mut found = Vec::new();
        for &i in rules {
            let entry = &self.entries[i as usize];
            let Some(subject) = entry.selector.compounds.last() else { continue };
            found.clear();
            let mut unbounded = false;
            for compound in entry.scope_names().into_iter().chain([subject]) {
                compound_features(compound, &mut found, &mut unbounded);
            }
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

    /// Drop the per-element matches and their backing tables as soon as the cascade goes dormant. They must be
    /// forgotten on reuse anyway, and a page may keep several dormant cascades alongside its current one.
    pub(crate) fn set_aside(&mut self) {
        self.state_reach = HashMap::default();
        self.matched_rules = HashMap::default();
        self.weighed.let_go();
        if let Some(alike) = &mut self.alike {
            alike.forget();
        }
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
    pub fn positional_reach(&mut self) -> Rc<ByPlace> {
        if let Some(p) = &self.positional {
            return p.clone();
        }
        let mut p = ByPlace::default();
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

    /// Whether a rule names one of these pseudo-classes, its selector lists read too.
    pub fn names_pseudo(&mut self, names: &[&str]) -> bool {
        let _ = self.invalidation(&[]);
        let index = &self.invalidation_index.as_ref().unwrap()[3];
        names.iter().any(|name| index.get_key_value(name).is_some())
    }

    /// Whether a rule moves an animation along something else than the clock (`animation-timeline`): the scripts' side then
    /// says where, at each scroll.
    pub fn names_timeline(&self) -> bool {
        *self.names_timeline.get_or_init(|| self.entries.iter().any(|entry| entry.declarations.iter().any(|d| d.property == "animation-timeline")))
    }

    /// Whether a rule names `:defined`: a page of custom elements has it told of each, for nothing where none does.
    pub fn names_defined(&self) -> bool {
        *self.names_defined.get_or_init(|| {
            let mut found = Vec::new();
            self.entries.iter().any(|entry| {
                found.clear();
                for compound in entry.selector.compounds.iter() {
                    compound_features(compound, &mut found, &mut false);
                    has_features(compound, &mut found);
                }
                found.iter().any(|(kind, name)| *kind == 4 && &**name == "defined")
            })
        })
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
            self.invalidation_index = Some(Rc::new(invalidation_index(&self.entries, 0..self.entries.len())));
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
    /// when such a subject names none), those the keyframes that changed animate and those drawn in a family whose fonts
    /// did. The rules the same in both, in the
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
        if self.registered != before.registered {
            why_all("the @property registrations changed");
            out.all = true;
            return out;
        }
        if self.functions != before.functions {
            why_all("the @function rules changed");
            out.all = true;
            return out;
        }
        // @font-face fonts added, changed or taken out: the elements whose fonts name their families, not the page (a
        // consent banner's sheet has its own fonts: Le Monde's 2,200 elements were restyled for them, 166 ms). Those of
        // the generated boxes by the rules that give them their fonts.
        if self.font_faces != before.font_faces {
            out.fonts = self.families_changed(before);
            if let Some(e) = self.add_generated_fonts(before, &mut out) {
                why_all(&format!("@font-face fonts named (or perhaps, through var()) by a generated box's rule whose subject names nothing: {}", e.source()));
                return out;
            }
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
            // (A shadow tree's style sheets changed: its host and what is under it are restyled, `reload_sheets`.)
            if e.sheets > NO_SHEETS {
                continue;
            }
            out.add(&reach_of_rule(e));
            if out.all {
                why_all(&format!("a rule changed whose subject and ancestors name nothing: {}", e.source()));
                return out;
            }
        }
        out
    }

    /// The families whose @font-face rules are not those `before` had, in lower case.
    fn families_changed(&self, before: &Cascade) -> HashSet<String> {
        fn by_family(c: &Cascade) -> HashMap<&str, Vec<&FontFaceRule>> {
            let mut all: HashMap<&str, Vec<&FontFaceRule>> = HashMap::default();
            for rule in &c.font_faces {
                all.entry(&rule.family).or_default().push(rule);
            }
            all
        }
        let (now, then) = (by_family(self), by_family(before));
        now.keys().chain(then.keys()).filter(|f| now.get(**f) != then.get(**f)).map(|f| f.to_string()).collect()
    }

    /// What the rules of either cascade that give a generated box (`::before`, `::placeholder`…) a font of the families
    /// `out.fonts` (or perhaps do, through var()) reach, added to `out`; the rule that made it every element, if one did.
    fn add_generated_fonts<'a>(&'a self, before: &'a Cascade, out: &mut Invalidation) -> Option<&'a Rc<Entry>> {
        let fonts = out.fonts.clone();
        for e in self.entries.iter().chain(&before.entries) {
            let names = |value: &str| value.contains("var(") || names_family(value, &fonts);
            if e.selector.pseudo_element().is_none()
                || !e.declarations.iter().any(|d| matches!(&*d.property, "font" | "font-family") && names(&d.value))
            {
                continue;
            }
            self.add_everywhere(e, out);
            if out.all {
                return Some(e);
            }
        }
        None
    }

    /// What a rule reaches, added to `out`: one of a shadow tree's that names nothing (`:host`), all that is in the trees
    /// of its style sheets.
    fn add_everywhere(&self, e: &Rc<Entry>, out: &mut Invalidation) {
        let reach = reach_of_rule(e);
        if reach.all && e.sheets > NO_SHEETS {
            out.trees.insert(e.sheets);
        } else {
            out.add(&reach);
        }
    }

    /// What the rules of either cascade whose animations name one of the `changed` @keyframes (or perhaps do, through
    /// var()) reach, added to `out`; the rule that made it every element, if one did (nothing added after it).
    fn add_animating_rules<'a>(&'a self, before: &'a Cascade, changed: &[&str], out: &mut Invalidation) -> Option<&'a Rc<Entry>> {
        for e in self.entries.iter().chain(&before.entries) {
            match names_animation(e, changed) {
                Some(true) | None => self.add_everywhere(e, out),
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
            let entry = &self.entries[i as usize];
            let selector = &entry.selector;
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
                if c == last {
                    continue;
                }
                let sideways = selector.combinators[c..].iter().any(|&k| k == b'+' || k == b'~');
                let subject = subject_of(selector);
                // One whose subject names nothing or a type alone, or through siblings, followed from here; the others by
                // their subject.
                let vague = subject.all || !subject.tags.is_empty();
                if (sideways || vague) && let Some(wide) = Wide::of(entry, Some(c as u32)) {
                    out.add(&Invalidation { wide: vec![wide], ..Default::default() });
                    continue;
                }
                out.siblings |= sideways;
                if selector.combinators[c..].iter().any(|&k| selector::reaches_down(k)) {
                    out.add(&subject);
                }
            }
        }
        out
    }

    /// Whether the state rule `rule` applies to `element` in the current state and viewport.
    pub fn state_rule_matches(&mut self, rule: usize, dom: &Dom, element: ElementId) -> bool {
        let entry_index = self.stateful().rules[rule];
        let conditions = self.entries[entry_index].conditions.clone();
        let of_pseudo = self.entries[entry_index].selector.pseudo_element().is_some();
        if !conditions.is_empty() && (!self.holds(&conditions) || !self.container_holds(dom, element, of_pseudo, &conditions)) || (self.entries[entry_index].origin == Origin::UserAgent && dom[element].is_foreign()) {
            return false;
        }
        let mut why = None;
        self.entries[entry_index].matches(dom, element, &self.trees.around(dom, element), &mut why) == Match::Yes
    }

    /// The media conditions of the rules that may apply to `element` in some state (empty for none).
    pub fn conditions_for(&mut self, dom: &Dom, element: ElementId) -> Vec<Rc<[String]>> {
        self.conditional();
        let index = self.conditional.as_ref().unwrap();
        let mut out: Vec<Rc<[String]>> = Vec::new();
        for i in index.may_match(&self.entries, dom, element, &self.trees) {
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
        let mut flipped = HashSet::default();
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

/// A `<resolution>` in dppx (CSS Values 4 §7.4); None for none.
pub(crate) fn dppx(value: &str) -> Option<f64> {
    if let Some(v) = value.strip_suffix("dppx") {
        parse_double(v)
    } else if let Some(v) = value.strip_suffix('x') {
        parse_double(v)
    } else if let Some(v) = value.strip_suffix("dpi") {
        parse_double(v).map(|d| d / 96.0)
    } else if let Some(v) = value.strip_suffix("dpcm") {
        parse_double(v).map(|d| d * 2.54 / 96.0)
    } else {
        None
    }
}

fn resolution(key: &str, value: &str, ratio: f64) -> bool {
    let Some(dppx) = dppx(value) else { return false };
    if key.starts_with("min-") {
        ratio >= dppx
    } else if key.starts_with("max-") {
        ratio <= dppx
    } else {
        (ratio - dppx).abs() < 1e-9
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
        // (A `style()` is a part with its name.)
        if text[i..].starts_with("style(") {
            let start = i;
            i = closing_parenthesis(b, i + 5);
            parts.push(&text[start..(i + 1).min(b.len())]);
            i += 1;
            continue;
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

/// Whether a condition is one media feature of a name nothing here knows.
fn unknown_feature(text: &str) -> bool {
    let Some(inside) = text.trim().strip_prefix('(').and_then(|t| t.strip_suffix(')')) else { return false };
    let name = inside.split(':').next().unwrap_or("").trim();
    let bare = name.strip_prefix("min-").or_else(|| name.strip_prefix("max-")).unwrap_or(name);
    name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !name.starts_with("-webkit-")
        && !matches!(
            bare,
            "width" | "height" | "device-width" | "device-height" | "aspect-ratio" | "device-aspect-ratio" | "orientation" | "resolution" | "scan" | "grid"
                | "update" | "overflow-block" | "overflow-inline" | "color" | "color-index" | "monochrome" | "color-gamut" | "dynamic-range" | "video-dynamic-range"
                | "pointer" | "hover" | "any-pointer" | "any-hover" | "scripting" | "prefers-reduced-motion" | "prefers-reduced-transparency" | "prefers-contrast"
                | "prefers-color-scheme" | "prefers-reduced-data" | "forced-colors" | "display-mode" | "viewport-segments" | "horizontal-viewport-segments"
                | "vertical-viewport-segments" | "device-posture" | "shape" | "display-state" | "resizable"
        )
}

/// What an @container query asks of its container: nothing of its size (0), its width (1), or its height too (2). One
/// that cannot say it is passed over for the next one above (CSS Conditional 5 §3.1).
fn axes_asked(query: &str) -> u8 {
    let mut most = 0;
    let mut rest = query;
    loop {
        // (What a `style()` holds is no size: the names in it are the page's.)
        let (before, after) = match rest.find("style(") {
            Some(at) => (&rest[..at], rest.get(closing_parenthesis(rest.as_bytes(), at + 5) + 1..).unwrap_or("")),
            None => (rest, ""),
        };
        if ["height", "block-size", "aspect-ratio", "orientation"].iter().any(|n| before.contains(n)) {
            return 2;
        }
        if !before.is_empty() && ["width", "inline-size"].iter().any(|n| before.contains(n)) {
            most = 1;
        }
        if after.is_empty() {
            return most;
        }
        rest = after;
    }
}

/// What an @container rule asks (CSS Conditional 5 §3: `[<name>]? <condition>`), among the conditions of the rules in it:
/// answered per element against its nearest container of that name (`Cascade::container_holds`).
pub(crate) fn container_condition(prelude: &str) -> String {
    let prelude = prelude.trim();
    let (container, query) = match prelude.split_once(|ch: char| ch.is_whitespace() || ch == '(') {
        _ if prelude.starts_with('(') || prelude.starts_with("not") || prelude.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("style(")) => ("", prelude),
        Some((n, _)) => (n, prelude[n.len()..].trim()),
        None => (prelude, ""),
    };
    format!("{CONTAINER_MARK}{container}{CONTAINER_MARK}{}", lowered_query(query))
}

/// An @container query in lower case, but what its `style()`s hold: a custom property's name and its value are as they
/// are written.
fn lowered_query(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    let mut rest = query;
    while let Some(at) = rest.get(..).and_then(|r| r.to_ascii_lowercase().find("style(")) {
        let end = (closing_parenthesis(rest.as_bytes(), at + 5) + 1).min(rest.len());
        out.push_str(&rest[..at + 6].lower_invariant());
        out.push_str(&rest[at + 6..end]);
        rest = &rest[end..];
    }
    out.push_str(&rest.lower_invariant());
    out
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
pub(crate) fn join_known(is_or: bool, result: Option<bool>, value: Option<bool>) -> Option<bool> {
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

/// The namespaces a style sheet declares: its `@namespace` rules before any other but `@import` and `@layer x;` (CSS
/// Namespaces 3 §3).
fn namespaces(rules: &[Rule]) -> selector::Namespaces {
    let mut spaces = Vec::new();
    for rule in rules {
        let Rule::At { name, prelude } = rule else { break };
        match name.as_str() {
            "namespace" => {
                let prelude = prelude.trim();
                let prefix = if import_prelude(prelude).is_some() { "" } else { prelude.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'')).next().unwrap_or("") };
                if let Some((space, end)) = import_prelude(&prelude[prefix.len()..])
                    && prelude[prefix.len() + end..].trim().is_empty()
                {
                    spaces.push((prefix.to_string(), space.trim().to_string()));
                }
            }
            "import" | "layer" | "charset" => {}
            _ => break,
        }
    }
    spaces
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

/// Where the `url(` that `text` starts with closes: at the first parenthesis past its address, which when quoted may
/// hold some.
fn url_end(text: &str) -> Option<usize> {
    let inside = text.get(4..)?;
    let blank = inside.len() - inside.trim_start().len();
    let quoted = inside[blank..].chars().next().filter(|c| matches!(c, '"' | '\''));
    let from = match quoted {
        Some(quote) => blank + 1 + inside[blank + 1..].find(quote)?,
        None => 0,
    };
    Some(4 + from + inside[from..].find(')')?)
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
    crate::supported::declaration(&property.to_ascii_lowercase(), &crate::css_parser::separated(value.trim()).lower_invariant())
}

/// Whether a browser throws `property: value` away when a script sets it (`accepted`): Chromium's answer, but for a value
/// this engine takes and Chromium does not know.
pub fn refused_declaration(property: &str, value: &str) -> bool {
    if property.starts_with("--") {
        return false;
    }
    let property = property.to_ascii_lowercase();
    let value = crate::css_parser::separated(value.trim()).lower_invariant();
    if (!crate::compiler::has_substitution(&value) || crate::compiler::siblings_counted(&value).is_some())
        && let Some(takes) = crate::grammar::keeps(&property, &value)
    {
        return !takes;
    }
    crate::accepted::refused(&property, &value) && !supports_declaration(&property, &value)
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

/// The rules this engine reads, as Chromium answers of them (it says nothing of `@charset`, which is no rule).
const AT_RULES: &[&str] = &[
    "container", "counter-style", "font-face", "font-feature-values", "font-palette-values", "function", "import", "keyframes", "-webkit-keyframes", "layer", "media", "namespace", "page",
    "position-try", "property", "scope", "starting-style", "supports", "view-transition", "annotation", "character-variant", "ornaments", "styleset", "stylistic", "swash", "top-left-corner",
    "top-left", "top-center", "top-right", "top-right-corner", "bottom-left-corner", "bottom-left", "bottom-center", "bottom-right", "bottom-right-corner", "left-top", "left-middle", "left-bottom",
    "right-top", "right-middle", "right-bottom",
];

/// One part of an @supports condition: `selector()`, `at-rule()`, `font-tech()`, `font-format()`, a nested condition, or a
/// declaration.
fn supports_part(part: &str, nesting: usize) -> Result<bool, TooDeep> {
    let p = part.trim();
    let lower = p.to_ascii_lowercase();
    if lower.starts_with("selector(") {
        // (Not closed where the condition ends: `(selector(a`.)
        let inside = &p["selector(".len()..];
        let inside = inside.strip_suffix(')').unwrap_or(inside);
        // (`&` is the rule around, or the page's root: a compound of its own, whatever it is.)
        let whole = if inside.contains('&') { inside.replace('&', ":where(*)") } else { String::new() };
        return Ok(!inside.is_empty() && selector::parse(if whole.is_empty() { inside } else { &whole }, false).is_ok());
    }
    // A rule by its name (CSS Conditional 5 §2.3), those of a rule's own among them.
    if let Some(name) = lower.strip_prefix("at-rule(").and_then(|v| v.strip_suffix(')')) {
        return Ok(name.trim().strip_prefix('@').is_some_and(|name| AT_RULES.contains(&name)));
    }
    // What a font's file and its tables may be, as Chromium answers (CSS Conditional 5 §2).
    if let Some(format) = lower.strip_prefix("font-format(").and_then(|v| v.strip_suffix(')')) {
        return Ok(matches!(format.trim(), "opentype" | "truetype" | "collection" | "woff" | "woff2"));
    }
    if let Some(tech) = lower.strip_prefix("font-tech(").and_then(|v| v.strip_suffix(')')) {
        return Ok(matches!(tech.trim(), "features-opentype" | "features-aat" | "variations" | "palettes" | "color-colrv0" | "color-colrv1" | "color-cbdt" | "color-sbix"));
    }
    if p.starts_with('(') || lower.starts_with("not") {
        return supports_at(p, nesting + 1);
    }
    let Some(colon) = p.find(':') else { return Ok(false) };
    let property = p[..colon].trim().lower_invariant();
    let value = crate::css_parser::separated(p[colon + 1..].trim()).lower_invariant();
    // (A declaration, and it may be an important one.)
    let value = value.strip_suffix("important").and_then(|v| v.trim_end().strip_suffix('!')).map_or(value.as_str(), str::trim_end);
    Ok(crate::supported::declaration(&property, value))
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
        let mut by_name = HashMap::with_capacity_and_hasher(lists.len(), Default::default());
        for (name, list) in lists {
            by_name.insert(name, (items.len() as u32, list.len() as u32));
            items.extend_from_slice(&list);
        }
        Lists { by_name, items: items.into_boxed_slice() }
    }

    fn get(&self, name: &str) -> Option<&[u32]> {
        self.get_key_value(name).map(|(_, list)| list)
    }

    /// `old`'s lists after a change of the rules (`Splice::list`), each with its name's list in `added`.
    fn spliced(old: &Lists, splice: &reuse::Splice, added: &Lists, offset: u32) -> Lists {
        let mut items: Vec<u32> = Vec::with_capacity(old.items.len() + added.items.len());
        let mut by_name = HashMap::with_capacity_and_hasher(old.by_name.len() + added.by_name.len(), Default::default());
        let slice = |(at, len): (u32, u32)| -> std::ops::Range<usize> { at as usize..(at + len) as usize };
        for (name, &place) in &old.by_name {
            let start = items.len();
            splice.list(&old.items[slice(place)], added.get(name).unwrap_or_default(), offset, &mut items);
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
    /// The keys of the last parent's ancestors (`ancestor_keys_of`): its children come one after the other.
    last_ancestors: RefCell<AncestorKeys>,
}

/// The keys of the last elements asked for, each with its ancestors' (types, ids and classes, as the ancestor filter
/// has them: sorted, each once), from the top of the document down: a page's elements come in its order, and the keys
/// of the next one are its parent's with its own (read again up to the document for each parent, they were an eighth of
/// Wikipedia's compilation).
#[derive(Default)]
struct AncestorKeys {
    /// The pass they were read in (`selector::pass_number`): a parent's classes may change before the next, or its id be
    /// another element's (kept until now, a parent's keys missed the class a script gave it, and a crowded bucket's
    /// rules naming it).
    pass: u64,
    chain: Vec<(ElementId, Rc<[u64]>)>,
}

impl AncestorKeys {
    /// How many elements' keys are held, and how far above an element one held is looked for: past it (a document
    /// thousands of elements deep), the element's are read whole and alone.
    const MOST: usize = 64;

    /// The keys of `element` and of its ancestors.
    fn of(&mut self, dom: &Dom, element: ElementId) -> Rc<[u64]> {
        let pass = selector::pass_number();
        if self.pass != pass {
            self.pass = pass;
            self.chain.clear();
        }
        // The nearest one held, and the elements from this one up to it.
        let (mut below, mut at, mut known) = (Vec::new(), Some(element), 0);
        while let Some(a) = at {
            if let Some(i) = self.chain.iter().rposition(|(e, _)| *e == a) {
                known = i + 1;
                break;
            }
            if below.len() == Self::MOST {
                let mut keys = Vec::new();
                let mut at = Some(element);
                while let Some(a) = at {
                    Self::own(dom, a, &mut keys);
                    at = dom[a].parent;
                }
                keys.sort_unstable();
                keys.dedup();
                let keys: Rc<[u64]> = keys.into();
                self.chain.clear();
                self.chain.push((element, keys.clone()));
                return keys;
            }
            below.push(a);
            at = dom[a].parent;
        }
        self.chain.truncate(known);
        let mut own = Vec::new();
        for &a in below.iter().rev() {
            let above = self.chain.last().map_or_else(|| Rc::from([]), |(_, keys)| keys.clone());
            own.clear();
            Self::own(dom, a, &mut own);
            own.retain(|key| above.binary_search(key).is_err());
            own.sort_unstable();
            own.dedup();
            let keys = if own.is_empty() {
                above
            } else {
                let mut keys = Vec::with_capacity(above.len() + own.len());
                let mut from = 0;
                for &key in &own {
                    let to = from + above[from..].partition_point(|&k| k < key);
                    keys.extend_from_slice(&above[from..to]);
                    keys.push(key);
                    from = to;
                }
                keys.extend_from_slice(&above[from..]);
                keys.into()
            };
            if self.chain.len() == Self::MOST {
                self.chain.drain(..Self::MOST / 2);
            }
            self.chain.push((a, keys));
        }
        self.chain.last().map_or_else(|| Rc::from([]), |(_, keys)| keys.clone())
    }

    /// The keys of `element` alone, added to `keys`.
    fn own(dom: &Dom, element: ElementId, keys: &mut Vec<u64>) {
        let e = &dom[element];
        keys.push(selector::ancestor_key(0, e.local_name()));
        if let Some(id) = e.id_name() {
            keys.push(selector::ancestor_key(1, id));
        }
        if let Some(classes) = e.class_names() {
            keys.extend(class_words(classes).map(|c| selector::ancestor_key(2, c)));
        }
    }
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
        // (Each rule under the one name its last compound gives, or under each of those one of which it wants.)
        let (mut by_id, mut by_class, mut by_tag, mut anywhere) =
            (HashMap::<selector::Name, Vec<u32>>::default(), HashMap::<selector::Name, Vec<u32>>::default(), HashMap::<selector::Name, Vec<u32>>::default(), Vec::new());
        let mut buckets: Vec<(u32, (u8, selector::Name))> = Vec::with_capacity(rules.len());
        // How many rules' last compounds name each class: a rule goes under the rarest class of its last compound (an
        // element must have them all), `.codicon.codicon-gear` under codicon-gear, not under codicon, which VS Code's
        // hundreds of icon rules name: its buttons were each tried against 400 rules.
        let mut named: HashMap<&selector::Name, usize> = HashMap::default();
        for &r in &rules {
            for p in &entries[r].selector.compounds.last().unwrap().parts {
                if let Simple::Class(n) = p {
                    *named.entry(n).or_default() += 1;
                }
            }
        }
        for (i, &r) in rules.iter().enumerate() {
            let at = buckets.len();
            if !subject_names(entries[r].selector.compounds.last().unwrap(), &named, &mut |name| buckets.push((i as u32, name))) {
                buckets.truncate(at);
                buckets.push((i as u32, (3, selector::Name::from(""))));
            }
        }
        drop(named);
        // Each crowded bucket's rules naming ancestors, each under the ancestor key the fewest of them need (an element
        // must have them all above it): `.row .u7:hover > span` under u7, not under row.
        let mut crowd: HashMap<&(u8, selector::Name), Vec<u32>> = HashMap::default();
        for (at, (i, bucket)) in buckets.iter().enumerate() {
            if !entries[rules[*i as usize]].ancestor_keys.is_empty() {
                crowd.entry(bucket).or_default().push(at as u32);
            }
        }
        crowd.retain(|_, list| list.len() > CROWDED);
        let mut under: HashMap<(u8, selector::Name), HashMap<u64, Vec<u32>>> = HashMap::default();
        let mut moved = vec![false; buckets.len()];
        for (bucket, list) in &crowd {
            let mut needed: HashMap<u64, usize> = HashMap::default();
            let keys = |at: u32| &entries[rules[buckets[at as usize].0 as usize]].ancestor_keys;
            for &at in list {
                for &key in keys(at).iter() {
                    *needed.entry(key).or_default() += 1;
                }
            }
            let keyed = under.entry((*bucket).clone()).or_default();
            for &at in list {
                let key = *keys(at).iter().min_by_key(|k| (needed[k], **k)).unwrap();
                keyed.entry(key).or_default().push(buckets[at as usize].0);
                moved[at as usize] = true;
            }
        }
        drop(crowd);
        for (at, (i, (kind, name))) in buckets.into_iter().enumerate() {
            if moved[at] {
                continue;
            }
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
            last_ancestors: RefCell::default(),
        }
    }

    /// The index of `entries` when `old` indexed the same rules but those from `first` to `was`, which are now those from
    /// `first` to `now`: `old`'s rules before and after them, in their buckets, and `added` (the rules between that this
    /// index holds, in order) indexed alone, as `new` would. A rule is found by any id, class or type its last compound
    /// names and any ancestor key it needs: their buckets may be others than a new index would choose, not the rules
    /// each element's candidates are (sorted by their places, which are those a new index gives them).
    fn spliced(old: &RuleIndex, entries: &[Rc<Entry>], first: usize, was: usize, now: usize, added: Vec<usize>) -> RuleIndex {
        let (kept, tail) = (old.rules.partition_point(|&r| r < first), old.rules.partition_point(|&r| r < was));
        let new = RuleIndex::new(entries, added);
        let offset = kept as u32;
        let splice = reuse::Splice { kept: offset, tail: tail as u32, to: (kept + new.rules.len()) as u32 };
        let list = |old: &[u32], added: &[u32]| -> Vec<u32> {
            let mut out = Vec::with_capacity(old.len() + added.len());
            splice.list(old, added, offset, &mut out);
            out
        };
        let mut rules = old.rules[..kept].to_vec();
        rules.extend_from_slice(&new.rules);
        rules.extend(old.rules[tail..].iter().map(|&r| r - was + now));
        let anywhere = list(&old.anywhere, &new.anywhere);
        let mut under: [HashMap<selector::Name, HashMap<u64, Box<[u32]>>>; 4] = Default::default();
        for (kind, (old_keyed, mut new_keyed)) in old.under.iter().zip(new.under).enumerate() {
            for (name, keyed) in old_keyed {
                let mut more = new_keyed.remove(name).unwrap_or_default();
                let mut lists: HashMap<u64, Box<[u32]>> = keyed
                    .iter()
                    .map(|(&key, old)| (key, list(old, &more.remove(&key).unwrap_or_default()).into_boxed_slice()))
                    .filter(|(_, list)| !list.is_empty())
                    .collect();
                lists.extend(more.into_iter().map(|(key, added)| (key, list(&[], &added).into_boxed_slice())));
                if !lists.is_empty() {
                    under[kind].insert(name.clone(), lists);
                }
            }
            for (name, keyed) in new_keyed {
                under[kind].insert(name, keyed.into_iter().map(|(key, added)| (key, list(&[], &added).into_boxed_slice())).collect());
            }
        }
        RuleIndex {
            rules,
            by_id: Lists::spliced(&old.by_id, &splice, &new.by_id, offset),
            by_class: Lists::spliced(&old.by_class, &splice, &new.by_class, offset),
            by_tag: Lists::spliced(&old.by_tag, &splice, &new.by_tag, offset),
            anywhere: anywhere.into(),
            under,
            last_ancestors: RefCell::default(),
        }
    }

    /// The keys of `element`'s ancestors (its parent up to the document: types, ids and classes, as the ancestor
    /// filter has them), sorted, each once; the last parent's kept for its next child.
    fn ancestor_keys_of(&self, dom: &Dom, element: ElementId) -> Rc<[u64]> {
        let Some(parent) = dom[element].parent else { return Rc::from([]) };
        self.last_ancestors.borrow_mut().of(dom, parent)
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
        if let Some(classes) = dom[element].class_names() {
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
        if let Some(id) = dom[element].id_name() {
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
        found.dedup();
        found.into_iter().map(|i| self.rules[i as usize]).collect()
    }

    /// The rules that may apply to `element` in some state (its states unknown), in order (indices in this index).
    fn may_match(&self, entries: &[Rc<Entry>], dom: &Dom, element: ElementId, trees: &Trees) -> Vec<usize> {
        if self.rules.is_empty() {
            return Vec::new();
        }
        let within = trees.around(dom, element);
        let mut found: Vec<usize> = Vec::new();
        let state = MatchState { any_state: true, ..selector::state() };
        // The ancestor filter, as `Cascade::cascade` has it: a rule whose ancestors' types, ids or classes the element's
        // ancestors lack is not tried (those keys name no state: `.a:hover .b` needs an `.a` above in any state).
        let mut ancestors = None;
        selector::with_state(state, || {
            let mut try_bucket = |bucket: Option<&[u32]>| {
                for &i in bucket.unwrap_or_default() {
                    let i = i as usize;
                    match may_match_rule(&entries[self.rules[i]], dom, element, &within, &mut ancestors) {
                        None => break,
                        Some(true) => found.push(i),
                        Some(false) => {}
                    }
                }
            };
            let mut keys = None;
            let mut lists: Vec<&[u32]> = Vec::new();
            if let Some(id) = dom[element].id_name() {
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
        found.dedup();
        found
    }
}

/// The names one of which an element must have to match a compound, each given to `add` with its kind (0 id, 1 class, 2
/// type): its id, else its rarest class (`named`: how many rules have each), else its type, else those of the selectors
/// of its `:is()`, when each of these has one. False when it has none, whatever was added.
fn subject_names(compound: &selector::Compound, named: &HashMap<&selector::Name, usize>, add: &mut dyn FnMut((u8, selector::Name))) -> bool {
    let id = compound.parts.iter().find_map(|p| if let Simple::Id(n) = p { Some(n) } else { None });
    let class = || {
        let classes = compound.parts.iter().filter_map(|p| if let Simple::Class(n) = p { Some(n) } else { None });
        classes.min_by_key(|n| named.get(n).copied().unwrap_or(0))
    };
    let ty = || compound.parts.iter().find_map(|p| if let Simple::Type(n) = p { (&**n != "*").then_some(n) } else { None });
    let name = id.map(|n| (0, n)).or_else(|| class().map(|n| (1, n))).or_else(|| ty().map(|n| (2, n)));
    if let Some((kind, name)) = name {
        add((kind, name.clone()));
        return true;
    }
    let one_of = |p: &Simple| if let Simple::Pseudo(p) = p { p.any_of().is_some_and(|list| (1..=MOST_NAMES).contains(&list.selectors.len())) } else { false };
    let Some(Simple::Pseudo(list)) = compound.parts.iter().find(|p| one_of(p)) else { return false };
    let mut each = list.any_of().into_iter().flat_map(|list| &list.selectors);
    each.all(|s| s.combinators.iter().all(|c| matches!(c, b' ' | b'>' | b'+' | b'~')) && s.compounds.last().is_some_and(|last| subject_names(last, named, add)))
}

/// A rule whose `:is()` has more selectors than this is tried on every element, not found by each of their names.
const MOST_NAMES: usize = 16;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::{parse, DOCUMENT};

    /// An element's keys are its parent's with its own: the same as read up to the document, whatever the order the
    /// elements come in, however deep they are, and read again in the next pass (a class may have changed).
    #[test]
    fn an_elements_ancestor_keys_are_those_read_up_to_the_document() {
        let deep = |n: usize| (0..n).map(|i| format!("<div class='a{} b{}'>", i % 7, i)).collect::<String>() + "<i id=end>x</i><b>y</b>" + &"</div>".repeat(n);
        let html = format!(
            "<!DOCTYPE html><body class='page dark page'><ul id=list><li class=row><span class='u1 u2'>a</span><span>b</span></li>\
             <li class='row odd'><p>c<em>d</em></p></li></ul><section>{}</section><section class=dark>{}</section><p>end</p>",
            deep(20),
            deep(150)
        );
        let mut dom = parse(&html, false);
        let whole = |dom: &Dom, element: ElementId| {
            let (mut keys, mut at) = (Vec::new(), Some(element));
            while let Some(a) = at {
                AncestorKeys::own(dom, a, &mut keys);
                at = dom[a].parent;
            }
            keys.sort_unstable();
            keys.dedup();
            keys
        };
        let all: Vec<ElementId> = dom.descendants_and_self(DOCUMENT);
        assert!(all.len() > 180);
        let mut held = AncestorKeys::default();
        let mut orders = vec![all.clone(), all.iter().rev().copied().collect::<Vec<_>>()];
        // (Any order: each element once, 7,919 places after the last.)
        orders.push((0..all.len()).map(|i| all[i * 7919 % all.len()]).collect());
        for order in &orders {
            for &element in order {
                assert_eq!(held.of(&dom, element)[..], whole(&dom, element)[..], "element {element:?}");
                assert!(held.chain.len() <= AncestorKeys::MOST);
            }
        }
        // Another pass: what the elements are now.
        let row = all.iter().copied().find(|&e| dom[e].attr("class") == Some("row")).unwrap();
        let inside = dom.elements(row).next().unwrap();
        let before = held.of(&dom, inside);
        dom[row].set_attr("class", "row chosen".into());
        let window = selector::PageWindow::default();
        let _pass = selector::start_match_pass(&window, "test");
        let after = held.of(&dom, inside);
        assert_ne!(before, after);
        assert_eq!(after[..], whole(&dom, inside)[..]);
    }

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
        let mut seen: HashSet<usize> = HashSet::default();
        seed.states.iter().map(|state| count(&state.warnings, &mut seen) + count(&state.unsupported, &mut seen) + count(&state.layers, &mut seen)).sum()
    }

    /// A sheet read on another core (`sheets_ahead`) gives the cascade the one read here gives: its rules in order, their
    /// selectors, what of it was dropped and why; one short, or never asked for, is no trouble.
    #[test]
    fn a_sheet_read_on_another_core_gives_the_same_cascade() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let of = |i: usize| -> Rc<str> {
            let mut css = format!("@import url(none{i}.css); @layer a, b; @font-face {{ font-family: F{i}; src: url(f.woff2) }} ");
            for k in 0..200 {
                css.push_str(&format!(".r{i}-{k}, #x{k} > a:not(.b, .c{k})::before {{ color: rgb({k}, 0, 0); --v{k}: {{ a }} }} "));
                css.push_str(&format!("@media (min-width: {}px) {{ @layer b {{ p:bogus{k} {{ color: red }} .n{k} {{ color: blue; &:hover {{ color: red !important }} }} }} }} ", k * 10));
                css.push_str(&format!("@supports (display: nothing{k}) {{ .never {{ color: red }} }} @keyframes k{k} {{ from {{ top: 0 }} 50% {{ top: {k}px }} }} "));
            }
            css.into()
        };
        let sheets: Vec<Rc<str>> = (0..9).map(of).chain([Rc::from("p { color: red }")]).collect();
        let input = |css: &Rc<str>| SheetInput { css: css.clone(), origin: Origin::Author, source: "s.css".into(), media: None, sheets: 0, owner: None };
        let made = |ahead: bool| {
            if ahead {
                sheets.iter().for_each(crate::sheets_ahead::begin);
                crate::sheets_ahead::begin(&of(99));
            }
            let mut cascade = Cascade::new(media, None);
            cascade.add_all(sheets.iter().map(input).collect(), None);
            assert!(cascade.selectors_read.is_empty());
            crate::sheets_ahead::end();
            cascade
        };
        let (here, there) = (made(false), made(true));
        assert_eq!(here.entries.len(), there.entries.len());
        assert!(here.entries.len() > 9 * 600);
        for (a, b) in here.entries.iter().zip(&there.entries) {
            assert_eq!((&a.selector, &a.selectors, &a.declarations, &a.layer, &a.conditions), (&b.selector, &b.selectors, &b.declarations, &b.layer, &b.conditions));
        }
        assert_eq!((&here.orders, &here.warnings, &here.unsupported_journal, &here.layer_paths), (&there.orders, &there.warnings, &there.unsupported_journal, &there.layer_paths));
        assert_eq!(here.font_faces, there.font_faces);
    }

    /// A seed's rules have their names as the page they were read for matches them: a page of another mode reads its own.
    #[test]
    fn a_seed_gives_its_rules_to_no_page_of_another_mode() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let inputs = vec![SheetInput { css: ".Foo { color: red } @starting-style { #Up { color: red } }".into(), origin: Origin::Author, source: "s.css".into(), media: None, sheets: 0, owner: None }];
        let seed = RefCell::new(CascadeSeed::default());
        for (any_case, reused) in [(true, 0), (true, 1), (false, 0), (false, 1), (true, 0)] {
            let mut cascade = Cascade::new(media, None);
            cascade.any_case = any_case;
            cascade.add_all(inputs.clone(), Some(&seed));
            let [Simple::Class(name)] = &*cascade.entries[0].selector.compounds[0].parts else { panic!("a class") };
            assert_eq!((&**name, seed.borrow().reused), (if any_case { "foo" } else { "Foo" }, reused));
        }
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
            SheetInput { css: css.into(), origin: Origin::Author, source: format!("s{i}.css"), media: None, sheets: 0, owner: None }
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
            .map(|i| SheetInput { css: format!("p:bogus{i} {{ color: red }} .x{i} {{ color: blue }} .c{i} || td {{ color: green }}").into(), origin: Origin::Author, source: format!("s{i}.css"), media: None, sheets: 0, owner: None })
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
        changed[n - 1] = SheetInput { css: "p:other { color: red }".into(), origin: Origin::Author, source: "last.css".into(), media: None, sheets: 0, owner: None };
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
        let sheet = |source: &str, css: &str| SheetInput { css: css.into(), origin: Origin::Author, source: source.into(), media: None, sheets: 0, owner: None };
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
        let sheet = |source: &str, css: &str| SheetInput { css: css.into(), origin: Origin::Author, source: source.into(), media: None, sheets: 0, owner: None };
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
        assert!(supports("selector(&)") && supports("selector(& > a)") && supports("selector(:has(&))") && !supports("selector(> &)"));
        assert!(supports("at-rule(@media)") && supports("at-rule( @STARTING-STYLE )") && !supports("at-rule(media)") && !supports("at-rule(@document)"));
        assert!(supports("selector(é)") && supports("(selector(é") && supports("(selector(aé"));
        assert!(!supports("selector()") && !supports("(selector("));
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
        // An infinite length is the longest there is (Chromium 152).
        assert_eq!(at(1000.0).evaluate("(width < calc(1px / 0))"), Some(true));
        // Not a length: false, as before.
        for bad in ["(width < calc(1rem * ))", "(width < calc(10px + 5%))", "(width < calc(3))", "(width < calc(1furlong * 2))"] {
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
        let index = c.index();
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
        assert_eq!(index.may_match(&entries, &dom, at("s"), &Trees::default()), [0, 2 + 2 * 7, 2 + 2 * 300]);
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
                let index = c.index();
                out.push(format!("{declarations:?} {pseudo:?} {:?}", index.may_match(&c.entries, &dom, e, &c.trees)));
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
        assert!(many.index.is_none() && many.alike.is_none());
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
        let dom = parse("<input id=p>", false);
        let mut c = Cascade::new(media, None);
        c.add("input:blank { color: red }", Origin::Author, "b.css", None, None);
        let mut pseudo = Vec::new();
        c.cascade(&dom, dom.find_by_id(DOCUMENT, "p").unwrap(), None, &mut pseudo);
        assert!(c.unsupported.iter().any(|u| u.ends_with("(b.css: input:blank)")), "{:?}", c.unsupported);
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
        cached.1 = Rc::new(cached.1.moved(|(at, _)| (at, lengths[at as usize] as u32)));
        assert_eq!(said(&c.cascade(&dom, p, None, &mut Vec::new())), first);
    }

    #[test]
    fn sheet_declarations_share_exact_values_within_one_source_only() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let load: Loader = Rc::new(|_| Some(".other { background-image: url(icon.svg) }".into()));
        let mut c = Cascade::new(media, Some(load));
        c.add(
            r#"@import "other/site.css";
               .a { background-image: url(icon.svg); --Ink: red; color: red; color: red }
               @media screen { @layer base { .b { background-image: url(icon.svg); --ink: red; color: red !important; color: blue } } }"#,
            Origin::Author, "main/site.css", None, None,
        );
        let dom = parse("<p id=a class=a></p><p id=b class=other></p>", false);
        let a = c.cascade(&dom, dom.find_by_id(DOCUMENT, "a").unwrap(), None, &mut Vec::new());
        let imported = c.cascade(&dom, dom.find_by_id(DOCUMENT, "b").unwrap(), None, &mut Vec::new());
        assert_eq!(&*a[0].source, "main/site.css");
        assert_eq!(&*imported[0].source, "other/site.css");
        assert_eq!(a[0].declaration, imported[0].declaration);
        assert!(!Rc::ptr_eq(&a[0].declaration, &imported[0].declaration));
        let b = &c.entries[2].declarations;
        assert!(Rc::ptr_eq(&a[0].declaration, &b[0]));
        assert!(Rc::ptr_eq(&a[2].declaration, &a[3].declaration));
        assert!(!Rc::ptr_eq(&a[1].declaration, &b[1]));
        assert!(!Rc::ptr_eq(&a[2].declaration, &b[2]));
        assert!(!Rc::ptr_eq(&a[2].declaration, &b[3]));
    }

    #[test]
    fn sharing_declarations_preserves_rule_edits_and_invalidation() {
        let dom = parse("<p id=a class=a></p><p id=b class=b></p>", false);
        let (a, b) = (dom.find_by_id(DOCUMENT, "a").unwrap(), dom.find_by_id(DOCUMENT, "b").unwrap());
        let make = |css: &str| {
            let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
            c.add(css, Origin::Author, "s.css", None, None);
            c
        };
        let css = ".a { color: red } .b { color: red }";
        let mut c = make(css);
        assert!(make(css).changed_since(&c).is_empty());
        let changed = make(".a { color: blue } .b { color: red }").changed_since(&c);
        assert!(changed.may_match(&dom[a]));
        assert!(!changed.may_match(&dom[b]));
        let rule = c.matched_rules(&dom, a, None).remove(0);
        let key = EditKey { order: rule.order, selectors: rule.selectors, sheet: rule.sheet, index: 0 };
        set_edits(&HashMap::from_iter([(key, DeclarationEdit::Disabled)]));
        let first = c.cascade(&dom, a, None, &mut Vec::new());
        let second = c.cascade(&dom, b, None, &mut Vec::new());
        set_edits(&HashMap::default());
        assert!(first.is_empty());
        assert_eq!(second[0].declaration.value, "red");
        assert!(Rc::ptr_eq(&c.cascade(&dom, a, None, &mut Vec::new())[0].declaration, &second[0].declaration));
    }

    #[test]
    fn a_dormant_cascade_releases_element_matches_and_keeps_rule_indexes() {
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add(".a { color: red } .b { color: blue } .a:hover span { color: green }", Origin::Author, "s", None, None);
        let dom = parse("<p id=x class=a></p>", false);
        let x = dom.find_by_id(DOCUMENT, "x").unwrap();
        assert_eq!(c.cascade(&dom, x, None, &mut Vec::new())[0].declaration.value, "red");
        assert!(c.state_reach(&dom, x).0);
        assert!(c.state_reach.contains_key(&x) && c.matched_rules.contains_key(&x));
        let index = c.index();
        c.set_aside();
        assert_eq!((c.state_reach.capacity(), c.matched_rules.capacity()), (0, 0));
        c.taken_again();
        let changed = parse("<p id=x class=b></p>", false);
        assert_eq!(c.cascade(&changed, x, None, &mut Vec::new())[0].declaration.value, "blue");
        assert!(!c.state_reach(&changed, x).0);
        assert!(Rc::ptr_eq(c.index.as_ref().unwrap(), &index));
    }

    #[test]
    fn repeated_inline_styles_share_declarations_across_matches_without_sharing_the_cascade() {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let dom = parse("<!doctype html><p id=a>A</p><p id=b>B</p>", false);
        let a = dom.find_by_id(DOCUMENT, "a").unwrap();
        let b = dom.find_by_id(DOCUMENT, "b").unwrap();
        let mut c = Cascade::new(media, None);
        c.add("#a { color: red !important } #b { color: blue }", Origin::Author, "s", None, None);
        let inline = Some("--Ink: green; color: var(--Ink); color: lime !important");
        let mut read = |element, text: Option<&str>| c.cascade(&dom, element, text, &mut Vec::new());
        let first = read(a, inline);
        let second = read(a, inline);
        let hit = read(a, inline);
        let other = read(b, inline);
        let values = |items: &[Cascaded]| items.iter().map(|d| d.declaration.value.clone()).collect::<Vec<_>>();
        assert_eq!(values(&first), ["green", "var(--Ink)", "red", "lime"]);
        assert_eq!(values(&second), values(&first));
        assert_eq!(values(&hit), values(&first));
        assert_eq!(values(&other), ["blue", "green", "var(--Ink)", "lime"]);
        assert!(Rc::ptr_eq(&second[0].declaration, &hit[0].declaration));
        assert!(Rc::ptr_eq(&hit[0].declaration, &other[1].declaration));
        assert_eq!(hit[0].declaration.property, "--Ink");
        assert_eq!(values(&read(a, Some("color: teal"))), ["teal", "red"]);
        assert_eq!(values(&read(a, Some(""))), ["red"]);
        assert_eq!(values(&read(a, None)), ["red"]);
    }

    #[test]
    fn one_off_or_large_styles_do_not_displace_or_accumulate_with_repeated_styles() {
        let mut cache = InlineStyles::default();
        let mut read = |text: &str| Rc::downgrade(&cache.read(text)[0]);
        let _ = read("color: red");
        let hot = read("color: red");
        for i in 0..INLINE_SLOTS * 8 {
            let _ = read(&format!("top: {i}px"));
        }
        let long = format!("--text: {}", "x".repeat(INLINE_BYTES));
        let many = "top: 2px;".repeat(INLINE_DECLARATIONS + 1);
        for _ in 0..3 {
            let _ = read(&long);
            let _ = read(&many);
        }
        assert!(hot.ptr_eq(&read("color: red")));
        assert_eq!(cache.slots.iter().filter(|s| s.kept.is_some()).count(), 1);
        assert!(hot.upgrade().is_some());
        drop(cache);
        assert!(hot.upgrade().is_none());
    }

    /// The last value each property is given in an element's cascade (what `Computed` keeps).
    fn last_values(css: &str, html: &str, inline: Option<&str>) -> HashMap<String, String> {
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let dom = parse(html, false);
        let e = (0..dom.nodes.len()).find(|&e| dom.nodes[e].tag == "div").expect("a div");
        let mut c = Cascade::new(media, None);
        c.add("div { display: block }", Origin::UserAgent, "ua", None, None);
        c.add(css, Origin::Author, "s", None, None);
        let mut out = HashMap::default();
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

    /// `revert-rule` rolls back to the rule under its own, through any origin of the page's, with what its own rule says of the
    /// property whether important or not (Edge 159's answers).
    #[test]
    fn revert_rule_rolls_back_its_own_rule() {
        let color = |css: &str, inline: Option<&str>| last_values(css, "<!doctype html><div>x</div>", inline).get("color").cloned();
        for (css, inline, value) in [
            ("div { color: red } div { color: blue; color: revert-rule }", None, Some("red")),
            ("div { color: red } div { color: revert-rule } div { color: revert-rule }", None, Some("red")),
            ("div { color: revert-rule }", None, None),
            ("div { color: red }", Some("color: blue; color: revert-rule"), Some("red")),
            ("@layer a { div { color: red } } @layer b { div { color: revert-rule } }", None, Some("red")),
            ("div { color: red } div { color: blue !important; color: revert-rule !important }", None, Some("red")),
            ("div { color: red } div { color: blue; color: revert-rule !important }", None, Some("red")),
            ("div { color: red } div { color: blue !important; color: revert-rule }", None, Some("blue")),
            ("div { color: red } div { color: blue; all: revert-rule }", None, Some("red")),
            ("div, p { color: red } div, p { color: blue; color: revert-rule }", None, Some("red")),
        ] {
            assert_eq!(color(css, inline).as_deref(), value, "{css} {inline:?}");
        }
        let v = last_values("div { --a: 1 } div { --a: 2; --a: revert-rule; display: revert-rule }", "<!doctype html><div>x</div>", None);
        assert_eq!((v.get("--a").map(String::as_str), v.get("display").map(String::as_str)), (Some("1"), Some("block")), "{v:?}");
    }

    /// A reset of one pseudo-element's declarations (`.reset :after { all: revert }`) leaves the other's, and none of
    /// the rules under it (Chromium 158: no `content`, so no box).
    #[test]
    fn a_reset_reaches_pseudo_elements_by_name() {
        let css = ".k:after, .k:before { content: 'x'; color: red } .r .k:after { all: revert }";
        let dom = parse("<!doctype html><div class=r><p class=k id=p>x</div>", false);
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add(css, Origin::Author, "s", None, None);
        let mut pseudo = Vec::new();
        c.cascade(&dom, dom.find_by_id(DOCUMENT, "p").unwrap(), None, &mut pseudo);
        let named = |name: &str| pseudo.iter().filter(|p| p.0 == name).map(|p| p.1.declaration.property.as_str()).collect::<Vec<_>>();
        assert_eq!((named("before"), named("after")), (vec!["content", "color"], vec![]));
    }

    /// `all: initial` stands for each property the element declares and the inherited ones, in its place: what comes
    /// after it still wins.
    /// What is noted as taken by name (`compiler::taken`) is what the engine knows: each property of `all: inherit` is.
    #[test]
    fn all_stands_for_known_properties() {
        for name in super::NOT_INHERITED {
            assert!(crate::supported::known(name), "{name}");
        }
    }

    #[test]
    fn all_initial_stands_for_each_property() {
        let v = last_values("div { display: flex; all: initial; width: 4px }", "<!doctype html><div>x</div>", None);
        assert_eq!(v.get("display").map(String::as_str), Some("initial"), "{v:?}");
        assert_eq!(v.get("color").map(String::as_str), Some("initial"), "{v:?}");
        assert_eq!(v.get("width").map(String::as_str), Some("4px"), "{v:?}");
        assert!(!v.contains_key("direction"), "{v:?}");
    }
}
