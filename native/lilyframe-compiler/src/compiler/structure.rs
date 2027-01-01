//! A compiled page's DOM changed by its scripts (nodes inserted, removed or moved, texts, attributes, style sheets),
//! compiled into its tree as a browser restyles: what a change can reach is built again in the page's states, and the
//! fresh nodes reconciled with the page's own, element by element. A node that corresponds keeps its id and takes the
//! fresh content; a new one is adopted with what is under it; one that no longer corresponds is taken out. What the
//! host is told: the nodes whose content changed, and the tree as it is now (its new and removed nodes are those whose
//! ids appear or disappear). The records are those of the same DOM compiled from scratch (`tests/incremental.rs`).

use super::states::{set_states, RestylePass};
use super::{noted_place, CompiledPage, Compilation};
use crate::by_element::NumberOf;
use crate::cascade::{Cascade, Invalidation, Names};
use crate::html::{ElementId, DOCUMENT};
use crate::node::{Node, NodeId};
use crate::ui::{lot48, UiOverflow};
use std::collections::{HashMap, HashSet};

/// What scripts changed in a page's DOM since its tree was last compiled (elements by their ids in its DOM).
#[derive(Default, Debug, Clone)]
pub struct DomChanges {
    /// Elements whose children changed: a node inserted, removed or moved in or out, a text child's text.
    pub parents: HashSet<ElementId>,
    /// Elements whose attributes changed (a class, an inline style, a field's value or checkedness…).
    pub attributes: HashSet<ElementId>,
    /// A style sheet changed: a `<style>`'s text, a `<style>` or `<link rel=stylesheet>` added, removed or changed.
    pub sheets: bool,
    /// For elements of `attributes`: each attribute changed and its value before the batch (None: it had none). An
    /// element whose changes are all told here restyles only what a rule can reach from what changed (its classes, its
    /// id, an inline style, a `data-` or `aria-` attribute: `Cascade::invalidation`); without it (or with another
    /// attribute), its subtree and its next siblings' are restyled.
    pub previous: HashMap<ElementId, Vec<(String, Option<String>)>>,
    /// For elements of `parents`: whether `:empty` matched it before the batch (None: not known, noted after a change).
    /// One empty as before matches what it matched (`Compilation::restructure`), whatever `:empty` rule there is.
    pub empty_before: HashMap<ElementId, Option<bool>>,
    /// Elements whose strut alone is to be made again, a font of it come (`CompiledPage::pictures_come`).
    pub struts: Vec<ElementId>,
}

impl DomChanges {
    pub fn is_empty(&self) -> bool {
        self.parents.is_empty() && self.attributes.is_empty() && !self.sheets && self.struts.is_empty()
    }

    /// Notes an attribute's value before it changes (the first one in the batch is kept).
    pub fn note_previous(&mut self, element: ElementId, name: &str, value: Option<&str>) {
        let list = self.previous.entry(element).or_default();
        if !list.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
            list.push((name.to_ascii_lowercase(), value.map(str::to_string)));
        }
    }

    /// Notes that an element's children change (one inserted, removed or moved, a text child's text), with whether it is
    /// empty before they do (`selector::is_empty`; None once a change of them was made: the batch's first note stands).
    pub fn note_children(&mut self, element: ElementId, empty_before: Option<bool>) {
        self.parents.insert(element);
        self.empty_before.entry(element).or_insert(empty_before);
    }

    /// Notes a textarea's value set by a script, which the compiler reads as the textarea's text (no attribute holds
    /// it): what is restyled is what `:empty` can reach from it, as for an attribute.
    pub fn note_textarea_value(&mut self, element: ElementId) {
        self.attributes.insert(element);
        self.note_previous(element, TEXTAREA_VALUE, None);
    }
}

/// What a picture that came for an element is noted as (`DomChanges::previous`, `CompiledPage::pictures_come`).
pub(super) const PICTURE: &str = "\0picture";

/// What a form or a radio button is noted as when a control of its own changed (`Compilation::with_forms`).
const VALIDITY: &str = "\0validity";

/// What a textarea's value set by a script is noted as (`DomChanges::previous`): the compiler reads that value as the
/// textarea's text, which no attribute holds.
pub const TEXTAREA_VALUE: &str = "\0value";

/// What a custom element is noted as when a script defines it (`DomChanges::previous`): no attribute says it.
pub const DEFINED: &str = "\0defined";

/// What an element's attribute changes can be matched by in a selector (kind 1 an id, 2 a class, 3 an attribute's
/// name, 4 a pseudo-class), when they are all of the kinds the invalidation knows; None otherwise (a `lang`, a `dir`,
/// an `href`: pseudo-classes read them; a list item's `value`, which numbers the items after it).
///
/// `picture`: the element is an inline svg's or in one, its attributes the picture's (`d`, `transform`, `fill`, `x`): the
/// picture is drawn again with them, and a rule sees them by an attribute selector only.
/// `any_case`: classes and ids match in any case, their names here in lower case (`Dom::any_case`).
fn changed_features(element: &crate::html::Element, previous: &[(String, Option<String>)], picture: bool, any_case: bool) -> Option<Vec<(u8, String)>> {
    let mut features = Vec::new();
    for (name, before) in previous {
        let before = &before.as_ref().map(|b| if any_case && matches!(name.as_str(), "class" | "id") { b.to_ascii_lowercase().into() } else { std::borrow::Cow::from(b.as_str()) });
        match name.as_str() {
            "class" => {
                let was: HashSet<&str> = before.as_deref().map(|c| crate::html::class_words(c).collect()).unwrap_or_default();
                let is: HashSet<&str> = element.class_names().map(|c| crate::html::class_words(c).collect()).unwrap_or_default();
                features.extend(was.symmetric_difference(&is).map(|c| (2, c.to_string())));
            }
            "id" => features.extend(before.as_deref().into_iter().chain(element.id_name()).map(|i| (1, i.to_string()))),
            "style" | "role" | "title" | "tabindex" | "draggable" => {}
            n if n.starts_with("data-") || n.starts_with("aria-") => {}
            n if picture && !matches!(n, "lang" | "xml:lang" | "dir" | "href" | "xlink:href") => {}
            // Follow only the pseudo-classes that can change with the value (a textarea changes on every key).
            "value" if element.tag == "input" => {
                features.extend(["placeholder-shown", "valid", "invalid", "in-range", "out-of-range"].map(|p| (4, p.to_string())));
            }
            DEFINED => {
                features.push((4, "defined".to_string()));
                continue;
            }
            VALIDITY => {
                features.extend(["valid", "invalid", "indeterminate"].map(|p| (4, p.to_string())));
                continue;
            }
            "checked" if element.tag == "input" => {
                features.extend(["checked", "valid", "invalid", "indeterminate", "default"].map(|p| (4, p.to_string())));
            }
            // What its scripts say of it (`:target`, `:state()`), a field's judgement among them.
            crate::selector::STATES => {
                if matches!(element.tag.as_str(), "input" | "textarea" | "select" | "button") {
                    features.extend(["valid", "invalid"].map(|p| (4, p.to_string())));
                }
            }
            "selected" if element.tag == "option" => features.push((4, "checked".to_string())),
            // An image's picture, its size and its text: its own, and a rule sees them by an attribute selector only.
            "src" | "srcset" | "sizes" | "width" | "height" | "alt" | "loading" | "decoding" | "fetchpriority" | "crossorigin" if element.tag == "img" => {}
            // A picture or a font of its own come: noted as what no rule names, the rules it matched kept. (With nothing
            // noted it was taken for an element a changed style sheet may reach, and matched against every rule again.)
            PICTURE => {}
            // A textarea's value is its text: what `:empty` says of it.
            TEXTAREA_VALUE if element.tag == "textarea" => {
                features.extend(["empty", "placeholder-shown", "valid", "invalid"].map(|p| (4, p.to_string())));
                continue;
            }
            _ => return None,
        }
        features.push((3, name.clone()));
    }
    Some(features)
}

/// What compiling a change into the tree did.
#[derive(Debug, Default)]
pub struct Restructured {
    /// The nodes (kept, by their ids after any compaction) whose content changed.
    pub patched: HashSet<NodeId>,
    /// Of these, those given another transformation, group opacity or picture's address and nothing else (`light.rs`).
    pub light: HashSet<NodeId>,
    /// When the tree was compacted: each old id's new one (None: taken out).
    pub remap: Option<Vec<Option<NodeId>>>,
    /// Nodes patched and adopted.
    pub count: usize,
    /// The drawn elements restyled (built again, or checked to be the same).
    pub restyled: usize,
    /// Every node of the tree kept its id, parent and child list (no node added, removed, moved or compacted).
    pub in_place: bool,
    /// The canvas's colour, taken again because the html element's or the body's background colour changed
    /// (`Compilation::recolour_canvas`): `CompiledPage::restructure` notes it in the page's viewport and paints the
    /// viewport's node with it.
    pub canvas: Option<u32>,
    /// The viewport's overflow, taken again because the html element's or the body's changed (`recolour_canvas`): noted
    /// and put on the viewport's node the same way.
    pub overflow: Option<UiOverflow>,
}

/// Where the numbers of the longest rising sequence in `numbers` are (no number is there twice), in order.
fn longest_rising(numbers: &[usize]) -> Vec<usize> {
    // Of the sequences of each length, the one that ends lowest: where its last is; and what is before each in its own.
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![usize::MAX; numbers.len()];
    for (i, &n) in numbers.iter().enumerate() {
        let length = ends.partition_point(|&end| numbers[end] < n);
        if length > 0 {
            before[i] = ends[length - 1];
        }
        match ends.get_mut(length) {
            Some(end) => *end = i,
            None => ends.push(i),
        }
    }
    let mut found = Vec::with_capacity(ends.len());
    let mut at = ends.last().copied();
    while let Some(i) = at {
        found.push(i);
        at = Some(before[i]).filter(|&b| b != usize::MAX);
    }
    found.reverse();
    found
}

/// One reconciliation's bookkeeping.
#[derive(Default)]
struct Reconcile {
    /// Each fresh node's node in the tree once reconciled (the old one it corresponds to, or itself when adopted).
    final_of: HashMap<NodeId, NodeId>,
    /// The old nodes given fresh content, with their content before.
    matched: Vec<(NodeId, Node)>,
    /// The roots of the fresh subtrees kept in the tree.
    adopted: Vec<NodeId>,
    /// The roots of the old subtrees taken out.
    removed: Vec<NodeId>,
    failed: Option<&'static str>,
    /// The html element's or the body's background colour changed (`keep_viewport_inputs`): the canvas is taken again
    /// once the pass is reconciled (`recolour_canvas`).
    canvas_colour: bool,
    /// Their overflow changed: the viewport's is taken again the same way.
    viewport_overflow: bool,
    /// The html element's children changed: the body the canvas may come from is looked for again (`recolour_canvas`).
    root_children: bool,
    /// The images of the background the canvas took from the body, changed for others: the html element's node has them.
    canvas_images: Option<Box<crate::node::Image>>,
    /// The canvas's colour taken again (`Restructured::canvas`).
    canvas: Option<u32>,
    /// The viewport's overflow taken again (`Restructured::overflow`).
    overflow: Option<UiOverflow>,
    /// The html element's or the body's node given another colour or overflow by the canvas or the viewport's overflow
    /// taken again, which the pass did not reconcile (not in `matched`): patched all the same.
    recoloured: Vec<NodeId>,
}

/// Two nodes' content alike (their places in the tree aside).
fn same_content(a: &Node, b: &Node) -> bool {
    if a.parent == b.parent && a.children == b.children {
        return a == b;
    }
    let (mut a, mut b) = (a.clone(), b.clone());
    (a.parent, a.children, b.parent, b.children) = (None, Vec::new(), None, Vec::new());
    a == b
}

impl Compilation {
    pub(super) fn in_document(&self, mut e: ElementId) -> bool {
        loop {
            if e == DOCUMENT {
                return true;
            }
            match self.dom[e].parent {
                Some(p) => e = p,
                None => return false,
            }
        }
    }

    /// The nearest element at or above `e` that has a node; None when nothing of it is drawn (the head's elements).
    pub(super) fn with_node(&self, e: ElementId) -> Option<ElementId> {
        let mut at = Some(e);
        while let Some(x) = at {
            if x == DOCUMENT {
                return None;
            }
            if self.node_of.contains_key(&x) {
                return Some(x);
            }
            at = self.dom[x].parent;
        }
        None
    }

    /// The cascade made again from the DOM's style sheets as they are now (the seed parses only what changed); what
    /// the rules that changed can restyle (`Cascade::changed_since`), and the hosts of the shadow trees whose style
    /// sheets changed.
    fn reload_sheets(&mut self) -> (Invalidation, Vec<ElementId>) {
        let t0 = std::time::Instant::now();
        super::files_ahead(&self.options, &self.dom, &self.linked_sheets, false, &self.referrer);
        self.coming_sheets.clear();
        let (inputs, unsupported, trees) =
            super::sheet_inputs(&self.options, &self.dom, &mut self.linked_sheets, Some(&mut self.coming_sheets), &mut self.shadow_sheets);
        let t1 = std::time::Instant::now();
        let seed = self.options.cascade_seed.clone();
        // What the seed said of the cascade the page has now when that one was made, to keep with it. (Not what the
        // seed says now: another compilation may have started from it since, a page compiled beside this one, and its
        // rules would be kept with this cascade's indexes, then given back to the seed with them: styles of the other
        // page, and an index past the rules' end.)
        let current = self.seed_then.take();
        // A cascade the page had for these very sheets, at this viewport (a menu's sheet added again, or taken out):
        // taken again, with its rule indexes and invalidation sets (building them again for VS Code's 15 000 rules took
        // some 20 ms of each submenu's opening and closing).
        let media = self.cascade.media();
        let ratio = self.cascade.ratio_styled();
        self.set_aside.retain(|(_, c)| c.media() == media && c.ratio_styled() == ratio);
        let again = self.set_aside.iter().position(|(s, _)| s.is_of(&inputs));
        // (Of those that changed: a megabyte of style sheets read again at each rule a script adds would be felt.)
        if !(self.sizes_page && self.wide_page && self.flips_page) {
            let known = seed.as_ref().map(|seed| seed.borrow());
            for css in inputs.iter().map(|i| &i.css).filter(|css| known.as_ref().is_none_or(|seed| !seed.holds_text(css))) {
                self.sizes_page |= super::compute::moves_sizes(css);
                self.wide_page |= crate::css_color::is_wide(css);
                self.flips_page |= super::changes::brings_flips(css);
            }
        }
        let reused = again.is_some();
        let mut cascade = match (again, &seed) {
            (Some(at), Some(seed)) => {
                let (snapshot, mut cascade) = self.set_aside.remove(at);
                seed.borrow_mut().restore(&snapshot, &cascade);
                cascade.taken_again();
                self.taken_again += 1;
                self.seed_then = Some(snapshot);
                cascade
            }
            _ => {
                let mut cascade = Cascade::new(media, self.options.load_stylesheet.clone());
                cascade.set_ratio(ratio);
                cascade.add_all(inputs, seed.as_deref());
                self.seed_then = seed.as_ref().map(|s| s.borrow().snapshot());
                // (The rule indexes of the rules alike: those the page had.)
                cascade.take_indexes_from(&self.cascade);
                cascade
            }
        };
        crate::sheets_ahead::end();
        let hosts = trees.restyled_since(&self.cascade.trees);
        cascade.trees = std::rc::Rc::new(trees);
        // (What its elements matched, but in the trees of sheets that changed; and its query containers.)
        if hosts.is_empty() {
            cascade.take_matches_from(&mut self.cascade);
        }
        cascade.containers = std::mem::take(&mut self.cascade.containers);
        let t2 = std::time::Instant::now();
        // (A cascade taken again: its @font-face fonts are the site's faces already. One whose @font-face rules are those
        // the page had: so are they, each face's file looked for on the disk at each of VS Code's pane toggles, 24 ms.)
        if !reused && cascade.font_faces != self.cascade.font_faces {
            super::add_site_faces(&mut self.options, &cascade, true);
        }
        self.unsupported.extend(unsupported);
        let t3 = std::time::Instant::now();
        let reach = cascade.changed_since(&self.cascade);
        let mut hosts = hosts;
        if !reach.trees.is_empty() {
            hosts.extend(cascade.trees.hosts_of(&reach.trees));
            hosts.sort_unstable();
            hosts.dedup();
        }
        // LF_TRACE_SHEETS=1: how long each part of a style sheet change took.
        if std::env::var_os("LF_TRACE_SHEETS").is_some() {
            let ms = |a: std::time::Instant, b: std::time::Instant| (b - a).as_secs_f64() * 1000.0;
            eprintln!(
                "trace: sheets: read in {:.1} ms, {} in {:.1} ms, faces in {:.1} ms, compared in {:.1} ms",
                ms(t0, t1),
                if reused { "taken again" } else { "added" },
                ms(t1, t2),
                ms(t2, t3),
                t3.elapsed().as_secs_f64() * 1000.0
            );
        }
        // The elements' state rules kept, renumbered for the new cascade's state index (every first hover after a menu's
        // sheet matched each element's rules again), and their media conditions kept as they are (named by their
        // text): what the changed rules may reach forgets its own in `restructure`, found again when next needed.
        if !self.state_rules.is_empty() {
            let places = cascade.state_places_from(&mut self.cascade);
            for rules in self.state_rules.values_mut() {
                let mut kept: Vec<usize> = rules.iter().filter_map(|&r| places.get(r).copied().flatten()).collect();
                kept.sort_unstable();
                *rules = kept;
            }
        }
        let mut before = std::mem::replace(&mut self.cascade, cascade);
        // The cascade the page had, set aside with what the seed said of it (the oldest let go).
        if let Some(snapshot) = current {
            before.set_aside();
            self.set_aside.push((snapshot, before));
            if self.set_aside.len() > super::KEPT_CASCADES {
                self.set_aside.remove(0);
            }
        }
        (reach, hosts)
    }

    /// The face of these elements' struts, a font of it come (`coming_struts`), but for those built again meanwhile.
    fn struts_again(&mut self, elements: &[ElementId], r: &mut Restructured) {
        let _late = crate::site::LatePictures::during(true);
        for &e in elements {
            let (Some(node), Some(c)) = (self.node_of.get(&e), self.computed.get(&e).cloned()) else { continue };
            let Some((_, text)) = self.coming_struts.remove(&e) else { continue };
            let (face, late) = crate::site::coming_in(|| if text { self.leaf_face(&c) } else { self.box_face(&c) });
            if !late.is_empty() {
                self.coming_struts.insert(e, (late, text));
            }
            if let Some(strut) = self.tree[node].strut.as_ref().filter(|strut| strut.face != face) {
                let strut = crate::node::TextStyle { face, ..(**strut).clone() };
                self.tree[node].strut = Some(strut.into());
                r.patched.insert(node);
                r.count += 1;
            }
        }
    }

    /// Compiles the DOM's changes into the tree (the DOM changed already). Err (why) when it cannot: the page must then
    /// be compiled again, and its tree may be half changed. What a script's animation moves is given to its nodes at once
    /// (`light.rs`), the rest is built again.
    pub(super) fn restructure(&mut self, changes: &DomChanges) -> Result<Restructured, &'static str> {
        let Some((made, left)) = self.take_light(changes) else { return self.build_changes(changes) };
        let mut r = if left.parents.is_empty() && left.attributes.is_empty() {
            Restructured { in_place: true, ..Restructured::default() }
        } else {
            self.build_changes(&left)?
        };
        r.restyled += made.len();
        match &r.remap {
            Some(map) => r.patched.extend(made.iter().filter_map(|&(_, n)| map[n])),
            None => {
                r.light = made.iter().map(|&(_, n)| n).filter(|n| !r.patched.contains(n)).collect();
                r.patched.extend(made.iter().map(|&(_, n)| n));
            }
        }
        if r.remap.is_none() && std::env::var_os("LF_VERIFY_RESTYLE").is_some() {
            self.verify_restyle(&made.iter().map(|&(e, _)| e).collect())?;
        }
        if std::env::var_os("LF_TRACE_REGION").is_some() {
            eprintln!("trace: light: {} elements moved, faded or given another picture in place", made.len());
        }
        Ok(r)
    }

    /// `restructure`, what changed built again.
    fn build_changes(&mut self, changes: &DomChanges) -> Result<Restructured, &'static str> {
        let around = self.with_forms(changes);
        let changes = around.as_ref().unwrap_or(changes);
        let root = self.root_element.ok_or("no root element")?;
        if !self.in_document(root) || !self.node_of.contains_key(&root) {
            return Err("the root element replaced");
        }
        self.moved.clear();
        self.placed_anew.clear();
        let started = std::time::Instant::now();
        let (sheets, hosts) = changes.sheets.then(|| self.reload_sheets()).unzip();
        let reloaded = std::time::Instant::now();
        // The elements to build again from: each changed one's nearest element with a node (none: nothing of it is drawn).
        let mut tops: HashSet<ElementId> = HashSet::new();
        // Elements whose attributes alone changed, in ways the invalidation knows: what changed in each.
        let mut narrow: Vec<(ElementId, Vec<(u8, String)>)> = Vec::new();
        // Elements whose children alone changed, drawn: restyled with what is new under them (`reach_of_children`).
        let mut parents: Vec<ElementId> = Vec::new();
        // The nearest drawn elements above the elements that changed (or that a changed rule may match) and are not
        // drawn: one hidden until now, one made by a script with what is in it and put in the page in the same batch
        // (a hover, a menu), one drawn by its parent's node. Each is built as its drawn ancestor's children that have
        // no node are (`reach_of_children`: that ancestor itself, they and all that is under them, and the children
        // that stay which a sibling combinator or a place may now match otherwise), not from that ancestor down:
        // VS Code's context view is a child of the workbench, the whole of which was built again at each tooltip and
        // each menu.
        let mut undrawn_under: HashSet<ElementId> = HashSet::new();
        // The elements in an inline svg whose attributes alone changed, the svg each is drawn by, and what changed.
        let mut pictures: Vec<(ElementId, ElementId, Vec<(u8, String)>)> = Vec::new();
        let mut changed_elements = self.changed_elements(changes, sheets.as_ref(), root)?;
        if !sheets.as_ref().is_some_and(|s: &Invalidation| s.all) {
            self.shadow_subjects(&hosts.unwrap_or_default(), &mut changed_elements);
        }
        let found_changed = std::time::Instant::now();
        for (e, rebuilt) in changed_elements {
            match rebuilt {
                Rebuilt::Attributes(features, children) => {
                    narrow.push((e, features));
                    if children {
                        parents.push(e);
                    }
                }
                Rebuilt::Children => parents.push(e),
                Rebuilt::Top => {
                    tops.insert(e);
                }
                Rebuilt::Undrawn(q) => {
                    undrawn_under.insert(q);
                }
                Rebuilt::InPicture(q, features) => pictures.push((q, e, features)),
                Rebuilt::Nothing => {}
            }
        }
        parents.extend(undrawn_under.into_iter().filter(|q| !changes.parents.contains(q) || changes.attributes.contains(q)));
        let not_rendered = self.hidden_above(&parents);
        // What a rule can reach from them: themselves, their subtrees (descendant and child combinators, inheritance,
        // :nth-child and the like for children), their next siblings' (+ and ~); and the elements above or before them
        // whose :has() looks at them (`has_reach`, below). (An element whose children alone changed reaches less:
        // `reach_of_children`.)
        let mut region: HashSet<ElementId> = HashSet::new();
        let tracing = std::env::var_os("LF_TRACE_REGION").is_some();
        if tracing && !tops.is_empty() {
            self.trace_tops(&tops);
        }
        for &t in &tops {
            region.extend(self.dom.descendants_and_self(t));
            for sibling in self.dom.next_elements(t) {
                region.extend(self.dom.descendants_and_self(sibling));
            }
        }
        let after_tops = region.len();
        // The elements built again whose own rules may stay those they matched (`keeps_rules`, their cascade not
        // forgotten: `Cascade::changes_own_rules`): one whose children alone changed, which no rule's subject naming
        // `:empty` may be (`:has()` is asked again below); one whose attributes alone changed, none of them named in a
        // rule's subject that may be it. Unless another change reaches it (`reached`): what is under or after an element
        // whose rules may match otherwise now, what a positional rule or a `:has()` reaches. VS Code's suggestions,
        // their rows' `aria-label`, `aria-posinset` and `data-index` and their labels' texts, were matched again from
        // their 15,000 rules at each key.
        let mut keeps_rules: HashSet<ElementId> = HashSet::new();
        let mut reached: HashSet<ElementId> = region.clone();
        let mut siblings_walked: HashSet<ElementId> = HashSet::new();
        for e in not_rendered {
            region.insert(e);
            keeps_rules.insert(e);
        }
        for p in parents {
            if matches!(self.dom[p].tag.as_str(), "select" | "optgroup") {
                let options = self.options_turned(p);
                add_reached(&mut region, &mut reached, options);
            }
            let turned = self.turned_for_siblings(changes, p);
            match self.reach_of_children(p, turned.then_some(&mut siblings_walked)) {
                Some(reach) => {
                    // (The element first, then what it reaches.)
                    reached.extend(reach.iter().skip(1).copied());
                    region.extend(reach);
                    if self.keeps_rules_as_parent(changes, p) {
                        keeps_rules.insert(p);
                    }
                }
                // (No node of its own: everything under it, and its next siblings'.)
                None => {
                    let all = std::iter::once(p).chain(self.dom.next_elements(p)).flat_map(|x| self.dom.descendants_and_self(x));
                    add_reached(&mut region, &mut reached, all);
                }
            }
        }
        // An element whose classes, id or such changed: itself, the elements under it a rule naming what changed before
        // a descendant or child combinator may now match (as a browser's invalidation sets: `.nopanel .part.panel`
        // restyles the `.part` and `.panel` under it, not the whole workbench), its next siblings' subtrees for a
        // sibling combinator. What inherits from a restyled element is restyled with it (`Compilation::kept`).
        let after_parents = region.len();
        let mut widest: Option<(usize, ElementId, Vec<(u8, String)>)> = None;
        for (e, features) in narrow {
            let before_this = region.len();
            region.insert(e);
            // (No features: an element a changed style sheet's rules may match.)
            if features.is_empty() || self.cascade.changes_own_rules(&features, &self.dom[e]) {
                reached.insert(e);
            } else {
                keeps_rules.insert(e);
            }
            let reach = self.attribute_reach(changes, e, &features);
            add_reached(&mut region, &mut reached, reach);
            let added = region.len() - before_this;
            if tracing && widest.as_ref().is_none_or(|w| added > w.0) {
                widest = Some((added, e, features.clone()));
            }
        }
        // What an inline svg holds is drawn by the svg's node, a picture made from all of it: the svg built again, and of
        // what it holds only the rules a change can reach asked again. (Before, all of it was matched again: an animated
        // icon's 150 elements at each frame, for the one a script moved.)
        for (svg, e, features) in pictures {
            // (No features: a changed style sheet's rules may match it, as above.)
            for (x, own) in [(svg, false), (e, features.is_empty() || self.cascade.changes_own_rules(&features, &self.dom[e]))] {
                region.insert(x);
                if own {
                    reached.insert(x);
                } else {
                    keeps_rules.insert(x);
                }
            }
            let reach = self.attribute_reach(changes, e, &features);
            add_reached(&mut region, &mut reached, reach);
        }
        if tracing {
            let widest = widest.map_or(String::new(), |(n, e, f)| format!("; widest {} by {f:?} ({n})", self.describe(e)));
            eprintln!("trace: region: tops {after_tops}, children changed {}, attributes and rules {}{widest}", after_parents - after_tops, region.len() - after_parents);
        }
        let mut has_region: HashSet<ElementId> = HashSet::new();
        self.has_reach(changes, &mut has_region);
        if tracing && !has_region.is_empty() {
            let named: Vec<String> = has_region.iter().filter(|&&e| !self.dom[e].parent.is_some_and(|p| has_region.contains(&p))).take(4).map(|&e| self.describe(e)).collect();
            eprintln!("trace: region: :has() asked again of {}: {}", has_region.len(), named.join(", "));
        }
        add_reached(&mut region, &mut reached, has_region);
        // The page's states where the change left them (`states_moved`), and the elements they left or came to built
        // again, their rules matched again: Monaco's `.lines-content:hover` stayed on the lines' container when the line
        // under the pointer was replaced, until the pointer came back to it.
        let moved = self.states_moved();
        if tracing && !moved.is_empty() {
            eprintln!("trace: region: states moved on {}", moved.len());
        }
        add_reached(&mut region, &mut reached, moved);
        // (Where each id is stays known while nothing is added, taken out or named otherwise.)
        let ids_stay = changes.parents.is_empty()
            && changes.attributes.iter().all(|e| changes.previous.get(e).is_some_and(|p| p.iter().all(|(n, _)| n != "id")));
        let mut restyled = self.forget_region(region, &keeps_rules, &reached, ids_stay);
        self.include_legend_groups(&mut restyled);
        // (What is in a list its page draws is in it or in its picker: built with it.)
        if !self.base_selects.is_empty() {
            let lists: Vec<ElementId> = restyled.iter().filter_map(|&e| self.base_select_of(e)).collect();
            restyled.extend(lists);
        }
        let verify = std::env::var_os("LF_VERIFY_RESTYLE").is_some();
        if restyled.is_empty() && !verify {
            return Ok(Restructured { in_place: true, ..Restructured::default() });
        }
        let rebuilding = std::time::Instant::now();
        let mut r = if restyled.is_empty() {
            Restructured { in_place: true, ..Restructured::default() }
        } else {
            self.note_styles_before(changes);
            self.rebuild_reconciling(restyled.clone())?
        };
        r.restyled = restyled.len();
        if std::env::var_os("LF_TRACE_SHEETS").is_some() {
            let ms = |a: std::time::Instant, b: std::time::Instant| (b - a).as_secs_f64() * 1000.0;
            eprintln!(
                "trace: restructure: {} elements found in {:.1} ms (style sheets {}: reloaded in {:.1} ms, changed elements in {:.1} ms, region in {:.1} ms), built again in {:.1} ms; indexes built meanwhile in {:.1} ms",
                restyled.len(),
                ms(started, rebuilding),
                sheets.is_some(),
                ms(started, reloaded),
                ms(reloaded, found_changed),
                ms(found_changed, rebuilding),
                rebuilding.elapsed().as_secs_f64() * 1000.0,
                crate::cascade::take_index_ms()
            );
        }
        // LF_TRACE_REGION=1: what each change built again, and in how long (VS Code's start: 66 changes, 1.9 s).
        if std::env::var_os("LF_TRACE_REGION").is_some() {
            eprintln!(
                "trace: restyled {} of {} drawn elements ({} changed parents, {} attributes, style sheets {}) in {:.1} ms",
                restyled.len(),
                self.node_of.len(),
                changes.parents.len(),
                changes.attributes.len(),
                sheets.is_some(),
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        if verify && r.remap.is_none() {
            self.verify_restyle(&restyled)?;
        }
        Ok(r)
    }

    /// LF_TRACE_REGION: an element as a trace names it (its tag and class).
    fn describe(&self, e: ElementId) -> String {
        format!("<{}{}>", self.dom[e].tag, self.dom[e].attr("class").map(|k| format!(" class={k:?}")).unwrap_or_default())
    }

    /// LF_TRACE_REGION: the elements built again from the top down, the widest three named.
    fn trace_tops(&self, tops: &HashSet<ElementId>) {
        let mut sizes: Vec<(usize, ElementId)> = tops.iter().map(|&t| (self.dom.descendants_and_self(t).len(), t)).collect();
        sizes.sort_by(|a, b| b.0.cmp(&a.0));
        let named: Vec<String> = sizes.iter().take(3).map(|&(n, t)| format!("{} ({n})", self.describe(t))).collect();
        eprintln!("trace: region tops: {} [{}]", tops.len(), named.join(", "));
    }

    /// Whether an element whose children alone changed keeps the rules it matched: empty as before, or not as before
    /// with no `:empty` rule's subject that may be it. VS Code's suggestion labels, whose texts change at each key, are
    /// such a rule's possible subjects.
    fn keeps_rules_as_parent(&mut self, changes: &DomChanges, p: ElementId) -> bool {
        let empty = [(4, "empty".to_string())];
        let empty_as_before = changes.empty_before.get(&p).copied().flatten() == Some(crate::selector::is_empty(&self.dom, p));
        empty_as_before || !self.cascade.changes_own_rules(&empty, &self.dom[p])
    }

    /// What the `region`'s elements matched let go (their cascade too, unless they keep their rules and no change
    /// `reached` them); its drawn elements, which say again what their :has() looks at as they are built again.
    fn forget_region(&mut self, region: HashSet<ElementId>, keeps_rules: &HashSet<ElementId>, reached: &HashSet<ElementId>, ids_stay: bool) -> HashSet<ElementId> {
        if !ids_stay {
            self.elements_by_id = None;
        }
        for &e in &region {
            self.state_rules.remove(&e);
            self.conditions_of.remove(&e);
            if !keeps_rules.contains(&e) || reached.contains(&e) {
                self.cascade.forget(e);
            }
        }
        let restyled: HashSet<ElementId> = region.into_iter().filter(|e| self.node_of.contains_key(e)).collect();
        for e in &restyled {
            self.has_asked.remove(e);
            self.has_answers.remove(e);
        }
        restyled
    }

    /// The elements the DOM's `changes` and the changed style sheets' rules (`sheets`) reach, and how each is built
    /// again: all from the root when a sheet's change reaches everything. Err when the page has no such element.
    fn changed_elements(&self, changes: &DomChanges, sheets: Option<&Invalidation>, root: ElementId) -> Result<Vec<(ElementId, Rebuilt)>, &'static str> {
        if sheets.is_some_and(|s| s.all) {
            return Ok(vec![(root, Rebuilt::Top)]);
        }
        let mut changed: Vec<(ElementId, Rebuilt)> = Vec::new();
        for &e in changes.parents.iter().chain(&changes.attributes) {
            changed.push((e, self.rebuilt_as(changes, e)?));
            // A picture's `source` added, taken out or changed: its image chosen again (`Compilation::picture`).
            let of = if self.dom[e].tag == "source" { self.dom[e].parent } else { Some(e) };
            if let Some(picture) = of.filter(|&p| self.dom[p].tag == "picture" && self.in_document(p)) {
                let images = self.dom[picture].children.iter().copied().filter(|&c| self.dom[c].tag == "img");
                changed.extend(images.map(|img| (img, self.drawn_as(img, Rebuilt::Attributes(vec![(3, PICTURE.to_string())], false)))));
            }
        }
        // Style sheets changed: the elements the changed rules' subjects may be (one not drawn: from its nearest element
        // that is), and those the rules whose subject names nothing are followed to.
        if let Some(reach) = sheets {
            changed.extend(self.sheet_subjects(changes, reach, root));
        }
        Ok(changed)
    }

    /// How an element the DOM's `changes` name is built again (`restructure`); Err when the page has no such element.
    fn rebuilt_as(&self, changes: &DomChanges, e: ElementId) -> Result<Rebuilt, &'static str> {
        if e >= self.dom.nodes.len() {
            return Err("an element the page does not have");
        }
        if !self.in_document(e) {
            return Ok(Rebuilt::Nothing);
        }
        let p_changed = changes.parents.contains(&e);
        let a_changed = changes.attributes.contains(&e);
        let drawn = self.node_of.contains_key(&e);
        let svg = if drawn { None } else { self.picture_of(e) };
        let picture = svg.is_some() || drawn && self.dom[e].tag == "svg";
        let features = || changes.previous.get(&e).and_then(|p| changed_features(&self.dom[e], p, picture, self.dom.matches_in_any_case()));
        if let Some(svg) = svg
            && !p_changed
            && let Some(features) = features()
        {
            return Ok(Rebuilt::InPicture(svg, features));
        }
        if p_changed && a_changed && drawn
            && let Some(features) = features()
        {
            return Ok(Rebuilt::Attributes(features, true));
        }
        if !p_changed
            && drawn
            && let Some(features) = features()
        {
            return Ok(Rebuilt::Attributes(features, false));
        }
        // (With a counter's value shown too: what it numbers otherwise is built again as it is counted, `counts_otherwise`
        // and `count_on`. From its top, each script a Wikipedia article put in its head and took out of it built the
        // article again, 290 ms each.)
        if p_changed && !a_changed && drawn {
            return Ok(Rebuilt::Children);
        }
        Ok(self.drawn_as(e, Rebuilt::Top))
    }

    /// The inline svg whose picture holds this element (one with no node: the svg's draws it); None for any other.
    pub(super) fn picture_of(&self, e: ElementId) -> Option<ElementId> {
        self.with_node(e).filter(|&svg| self.dom[svg].tag == "svg")
    }

    /// `rebuilt` for an element drawn; for one not, as the children with no node of its nearest drawn element.
    fn drawn_as(&self, e: ElementId, rebuilt: Rebuilt) -> Rebuilt {
        if self.node_of.contains_key(&e) {
            return rebuilt;
        }
        self.with_node(e).map_or(Rebuilt::Nothing, Rebuilt::Undrawn)
    }

    /// How the elements a changed style sheet's rules reach are built again: those the rules' subjects may be (no
    /// feature known), and those the rules whose subject names nothing are followed to (`drawn_as`). Walked from the root
    /// down, with what the rules scoped by an ancestor reach under the elements above (`Invalidation::scoped`).
    fn sheet_subjects(&self, changes: &DomChanges, reach: &Invalidation, root: ElementId) -> Vec<(ElementId, Rebuilt)> {
        let mut subjects = Vec::new();
        let mut matched = 0;
        // Those the rules it cannot tell by their names are followed to (`Invalidation::wide`).
        let rules = reach.wide.len();
        let (followed, reach) = &reach.clone().followed_anywhere(&Names::new(&self.dom, changes));
        let drawn_in = self.drawn_in(&reach.fonts);
        let mut scoped: Vec<&Invalidation> = Vec::new();
        let mut walk: Vec<(ElementId, Option<usize>)> = vec![(root, None)];
        while let Some((e, leaving)) = walk.pop() {
            if let Some(above) = leaving {
                scoped.truncate(above);
                continue;
            }
            let element = &self.dom[e];
            if reach.may_match(element) || followed.contains(&e) || drawn_in.contains(&e) || scoped.iter().any(|s| s.may_match(element)) {
                matched += 1;
                // (One in an inline svg: the svg drawn again, the others in it left the rules they matched.)
                let picture = if self.node_of.contains_key(&e) { None } else { self.picture_of(e) };
                let rebuilt = picture.map_or_else(|| self.drawn_as(e, Rebuilt::Attributes(Vec::new(), false)), |svg| Rebuilt::InPicture(svg, Vec::new()));
                subjects.push((e, rebuilt));
            }
            walk.push((e, Some(scoped.len())));
            reach.scoped.of(element, &mut scoped);
            walk.extend(element.children.iter().rev().filter(|&&c| !self.dom[c].is_text()).map(|&c| (c, None)));
        }
        if std::env::var_os("LF_TRACE_REGION").is_some() {
            trace_sheet_reach(reach, matched, rules, followed.len());
        }
        subjects
    }

    /// The elements drawn in a family of `fonts` (`Invalidation::fonts`), perhaps: whose style names it, or whose generic
    /// or system family is it; and the texts of the inline svgs, whose styles their pictures keep.
    fn drawn_in(&self, fonts: &crate::fast::HashSet<String>) -> HashSet<ElementId> {
        let mut out = HashSet::new();
        if fonts.is_empty() {
            return out;
        }
        // (A page has a handful of font lists for its thousands of elements.)
        let mut known: HashMap<(&str, Option<&str>), bool> = HashMap::new();
        for e in self.dom.descendants_and_self(DOCUMENT) {
            // (One without children has its values no more: its own font list, or its parent's.)
            let kept = self.computed.get(&e);
            let own = kept.is_none().then(|| self.own_fonts.get(&e)).flatten();
            let Some(c) = kept.or_else(|| self.computed.get(&self.dom[e].parent?)) else {
                if self.node_of.contains_key(&e) {
                    out.insert(e);
                }
                continue;
            };
            let (list, lang) = own.map_or((&c.font_family, &c.lang), |(list, lang)| (list, lang));
            let named = *known.entry((list.as_str(), lang.as_deref())).or_insert_with(|| {
                crate::cascade::names_family(list, fonts)
                    || match own {
                        None => self.families_of(c),
                        Some(_) => self.families_of(&crate::computed::Computed { font_family: list.clone(), lang: lang.clone(), ..crate::computed::Computed::clone(c) }),
                    }
                    .iter()
                    .any(|f| fonts.contains(f))
            });
            if named {
                out.insert(e);
            }
            if self.dom[e].tag == "svg" {
                out.extend(self.dom.descendants_and_self(e).into_iter().filter(|&x| self.dom[x].tag == "text"));
            }
        }
        if std::env::var_os("LF_TRACE_SHEETS").is_some() {
            let mut lists: Vec<&str> = known.iter().filter(|(_, named)| **named).map(|((list, _), _)| *list).collect();
            lists.sort_unstable();
            eprintln!("trace: fonts changed: {fonts:?}: {} elements drawn in them, by the lists {lists:?}", out.len());
        }
        out
    }

    /// The elements the style sheets of the shadow trees of `hosts` may style (`reload_sheets`): the hosts, and all that
    /// is under them in the flat tree, slotted elements and the parts of inner trees too.
    fn shadow_subjects(&self, hosts: &[ElementId], changed: &mut Vec<(ElementId, Rebuilt)>) {
        let mut seen: HashSet<ElementId> = HashSet::new();
        let mut walk = hosts.to_vec();
        while let Some(e) = walk.pop() {
            if self.dom[e].is_text() || !seen.insert(e) {
                continue;
            }
            changed.push((e, self.drawn_as(e, Rebuilt::Attributes(Vec::new(), false))));
            walk.extend(&self.dom[e].children);
        }
    }

    /// What a rule can reach from an element whose `features` changed, besides itself (`restructure`): its next
    /// siblings' subtrees for a sibling combinator, the elements under it a rule naming what changed may now match.
    fn attribute_reach(&mut self, changes: &DomChanges, e: ElementId, features: &[(u8, String)]) -> Vec<ElementId> {
        // (The rules followed from it, `Invalidation::wide`, and those told by their subject's names.)
        let (followed, reach) = self.cascade.invalidation(features).followed(&Names::new(&self.dom, changes), e);
        let mut elements: Vec<ElementId> = followed.into_iter().collect();
        // (The option its list shows now, or did, may be another that nothing says changed: `selector::option_chosen`.)
        if self.dom[e].tag == "option" && features.iter().any(|(kind, name)| *kind == 4 && name == "checked") {
            elements.extend(self.options_turned(e));
        }
        if reach.siblings {
            for sibling in self.dom.next_elements(e) {
                elements.extend(self.dom.descendants_and_self(sibling));
            }
        }
        if reach.all {
            elements.extend(self.dom.descendants_and_self(e).into_iter().skip(1));
        } else if !reach.is_empty() {
            elements.extend(self.dom.descendants_and_self(e).into_iter().skip(1).filter(|&d| reach.may_match(&self.dom[d])));
        }
        elements
    }

    /// The other options of an option's list (`within`: it, or what is around it) that may be chosen now, or were: those that
    /// say so, and the first that can be.
    fn options_turned(&self, within: ElementId) -> Vec<ElementId> {
        let Some(list) = std::iter::successors(Some(within), |&p| self.dom[p].parent).take(5).find(|&p| self.dom[p].tag == "select") else { return Vec::new() };
        let mut first = true;
        let turns = |&o: &ElementId| self.dom[o].tag == "option" && (self.dom[o].has_attr("selected") || !crate::selector::disabled(&self.dom, o) && std::mem::take(&mut first));
        self.dom.descendants_and_self(list).into_iter().filter(turns).collect()
    }

    /// The page's states after its DOM changed, and the drawn elements a rule naming a state may now apply to otherwise.
    /// The pointer's element and the press's, taken out of the document, give their states to the nearest element that
    /// was above them and still is in it, as Blink's (`Document::HoveredElementDetached`, `ActiveChainNodeDetached`):
    /// what was hovered stays so until the host finds what is under the pointer again (Monaco replaces the line under
    /// it at each key; the lines' container, hovered, stays); the focus taken out goes (`:focus-within` leaves what
    /// was above it). Each state then on other elements than those it was on as the page was last built
    /// (`state_chains`: one taken out, moved, or under an element moved), those it left or came to, and what a rule
    /// naming the state reaches from them (`Cascade::state_reach`), are the elements some such rule may apply to
    /// otherwise: those with a node and a state rule are returned. None when the states are where they were.
    fn states_moved(&mut self) -> Vec<ElementId> {
        let before = self.page_state;
        let up = |c: &Compilation, slot: usize, e: Option<ElementId>| {
            let e = e?;
            if c.in_document(e) {
                return Some(e);
            }
            c.state_chains[slot].above.iter().copied().find(|&x| c.in_document(x))
        };
        let focused = before.2.filter(|&e| self.in_document(e));
        let next = (up(self, 0, before.0), up(self, 1, before.1), focused, focused.is_some() && before.3);
        let mut changed = self.move_states(next);
        changed.retain(|&e| self.in_document(e));
        if changed.is_empty() {
            return Vec::new();
        }
        let mut around: HashSet<ElementId> = HashSet::new();
        for &element in &changed {
            around.insert(element);
            let (subtree, siblings) = self.cascade.state_reach(&self.dom, element);
            if subtree {
                around.extend(self.dom.descendants_and_self(element));
            }
            if siblings {
                for sibling in self.dom.next_elements(element) {
                    around.extend(self.dom.descendants_and_self(sibling));
                }
            }
        }
        around.into_iter().filter(|&e| self.node_of.contains_key(&e) && !self.cascade.state_rules_for(&self.dom, e).is_empty()).collect()
    }

    /// Where the DOM's `changes` a `:has()` may see are: each such element and what is above it. (Not one whose
    /// attributes alone changed, none of them named by a `:has()`: each picture a Wikipedia article's script gave its
    /// address built 590 elements again, those before it with a `:has(+ …)`.)
    fn change_chain(&mut self, changes: &DomChanges) -> HashSet<ElementId> {
        let mut seen: Vec<ElementId> = changes.parents.iter().copied().collect();
        for &e in &changes.attributes {
            if changes.parents.contains(&e) || e >= self.dom.nodes.len() {
                continue;
            }
            let picture = self.dom[e].tag == "svg" || self.picture_of(e).is_some();
            let features = changes.previous.get(&e).and_then(|p| changed_features(&self.dom[e], p, picture, self.dom.matches_in_any_case()));
            if features.is_none_or(|f| self.cascade.has_may_see(&f)) {
                seen.push(e);
            }
        }
        let mut chain: HashSet<ElementId> = HashSet::new();
        for e in seen {
            let mut at = Some(e);
            while let Some(x) = at {
                if x >= self.dom.nodes.len() || !chain.insert(x) {
                    break;
                }
                at = self.dom[x].parent;
            }
        }
        chain
    }

    /// For each parent the changes are under (`chain`): the place of the last of its children a change is at or under
    /// (the children before it look at it through `+` and `~`); all of them when its own children changed.
    fn last_changed(&self, changes: &DomChanges, chain: &HashSet<ElementId>) -> HashMap<ElementId, usize> {
        let mut last_changed: HashMap<ElementId, usize> = HashMap::new();
        for &q in chain {
            let children = &self.dom[q].children;
            if changes.parents.contains(&q) {
                last_changed.insert(q, children.len());
            } else if let Some(i) = children.iter().rposition(|c| chain.contains(c)) {
                last_changed.insert(q, i);
            }
        }
        last_changed
    }

    /// The elements whose `:has()` looks at what changed, added to the region built again (the audit of 2026-11-25,
    /// N-5: they kept their style, `.secret:has(~ .flag) { display: none }` stayed shown when a script added `.flag`):
    /// those `:has()` was asked of when they were last built (`has_asked`) that are above a change, for what they ask
    /// of what is under them, or before it or before an element above it, for what they ask of their later siblings.
    /// Asked from its rule's subject, the element alone (what inherits from it follows, `Compilation::kept`);
    /// from another compound, what that rule can reach from it too: what is under it, and its next siblings'. One that
    /// is not drawn (its `:has()` took it out) is built from its nearest element that is. Nothing for one asked from
    /// another compound alone whose answers are what they were (`selector::HasAnswer`).
    fn has_reach(&mut self, changes: &DomChanges, region: &mut HashSet<ElementId>) {
        use crate::selector::{HAS_AFTER, HAS_BELOW, HAS_OWN, HAS_WIDE};
        if self.has_asked.is_empty() {
            return;
        }
        let chain = self.change_chain(changes);
        let last_changed = self.last_changed(changes, &chain);
        let mut found: Vec<(ElementId, bool)> = Vec::new();
        for (&a, &how) in &self.has_asked {
            if a >= self.dom.nodes.len() || !self.in_document(a) {
                continue;
            }
            let below = how & HAS_BELOW != 0 && chain.contains(&a);
            let after = how & HAS_AFTER != 0
                && self.dom[a].parent.is_some_and(|q| {
                    last_changed.get(&q).is_some_and(|&last| self.dom[q].children[..last.min(self.dom[q].children.len())].contains(&a))
                });
            if below || after {
                let wide = how & HAS_WIDE != 0 && !self.has_answers.get(&a).is_some_and(|all| all.iter().all(|x| x.still_so(&self.dom, a)));
                if wide || how & HAS_OWN != 0 {
                    found.push((a, wide));
                }
            }
        }
        for (a, wide) in found {
            let drawn = self.node_of.contains_key(&a);
            let Some(top) = self.with_node(a) else { continue };
            if drawn && !wide {
                region.insert(a);
                continue;
            }
            region.extend(self.dom.descendants_and_self(top));
            for sibling in self.dom.next_elements(top) {
                region.extend(self.dom.descendants_and_self(sibling));
            }
        }
    }

    /// What a change of a drawn element's children (some inserted, removed, or moved in or out) restyles: the element
    /// itself (`:empty`, its text); the subtrees of its children that are new or were drawn elsewhere (moved in), which
    /// must be built; and of its children and next siblings that stay, those a positional rule or a sibling combinator
    /// may now match otherwise (`Cascade::positional_reach`), with what is under them when the rule goes on past them.
    /// Its other children keep their nodes as they are: their ancestors, and so what they match and inherit, did not
    /// change (the element's own values, restyled, reach them through `Compilation::kept` when they changed). Of children
    /// in another order than their nodes (moved within the element, or new ones in the places of those taken out,
    /// `CompiledPage::forget_elements`), as many as are in the same one stay, and the others are as moved in. (All that is
    /// under the element was built again: a table of 6,000 rows, for the 200 taken out at its start and put back at its
    /// end.)
    ///
    /// `siblings_walked`: the next siblings already looked at for another element whose children changed (what they
    /// reach is the same from any of their previous siblings): the walk ends at the first of them. 5,908 rows of a list
    /// of 3,000 put to sleep at once walked 9 million siblings (9.3 s).
    fn reach_of_children(&mut self, p: ElementId, siblings_walked: Option<&mut HashSet<ElementId>>) -> Option<Vec<ElementId>> {
        let node = self.node_of.get(&p)?;
        let before = self.drawn_children(node);
        let drawn: Vec<ElementId> = before.iter().copied().filter(|&c| self.dom[c].parent == Some(p)).collect();
        let children: Vec<ElementId> = self.dom[p].children.iter().copied().filter(|&c| !self.dom[c].is_text()).collect();
        let mut staying: HashSet<ElementId> = drawn.iter().copied().collect();
        let in_order: Vec<ElementId> = children.iter().copied().filter(|c| staying.contains(c)).collect();
        if in_order != drawn {
            let place: HashMap<ElementId, usize> = drawn.iter().enumerate().map(|(i, &c)| (c, i)).collect();
            let places: Vec<usize> = in_order.iter().map(|c| place[c]).collect();
            staying = longest_rising(&places).into_iter().map(|i| in_order[i]).collect();
            self.moved.extend(in_order.iter().filter(|c| !staying.contains(c)));
            if std::env::var_os("LF_TRACE_REGION").is_some() {
                eprintln!("trace: children of <{} class={:?}> in another order than their nodes: {} of {} stay", self.dom[p].tag, self.dom[p].attr("class"), staying.len(), drawn.len());
            }
        }
        let positional = self.cascade.positional_reach();
        // The rules scoped by an ancestor (`Positional::scoped`) that one of the ancestors of the element's children
        // (itself and those above it), or of its next siblings (those above it), is.
        type Scoped<'a> = Vec<&'a (crate::cascade::Invalidation, crate::cascade::Invalidation)>;
        let scoped_under = |from: Option<ElementId>, sides: u8| -> [Scoped; 4] {
            let mut found: [Scoped; 4] = Default::default();
            let mut at = from.filter(|&a| a != crate::html::DOCUMENT);
            while let Some(a) = at {
                for (k, found) in found.iter_mut().enumerate().filter(|(k, _)| sides & 1 << k != 0) {
                    positional[k].scoped.of(&self.dom[a], found);
                }
                at = self.dom[a].parent.filter(|&q| q != crate::html::DOCUMENT);
            }
            found
        };
        // (What of its place changed: `cascade::PRECEDING` and the others, a bit each.)
        let reach = |element: &crate::html::Element, parent: Option<&crate::html::Element>, scoped: &[Scoped; 4], turned: u8| -> (bool, bool) {
            let (mut subtree, mut itself) = (false, false);
            for (k, p) in positional.iter().enumerate().filter(|(k, _)| turned & 1 << k != 0) {
                subtree |= p.subtree.may_match(element)
                    || parent.is_some_and(|q| p.subtrees_of.may_match(q))
                    || scoped[k].iter().any(|s| s.1.may_match(element));
                itself |= p.element.may_match(element)
                    || parent.is_some_and(|q| p.children_of.may_match(q))
                    || scoped[k].iter().any(|s| s.0.may_match(element));
            }
            (subtree, itself)
        };
        // The children alike from the first, and from the last, before the change and now. (In a shadow tree or around one
        // the siblings the rules count are not those drawn: every child's place may be another then.)
        let shadowed = |e: ElementId| self.dom[e].tree != 0 || self.dom[e].shadow != 0;
        let known = !shadowed(p) && !children.iter().chain(&before).any(|&c| shadowed(c));
        let alike = |a: &mut dyn Iterator<Item = (&ElementId, &ElementId)>| if known { a.take_while(|(x, y)| x == y).count() } else { 0 };
        let first = alike(&mut before.iter().zip(&children));
        let last = alike(&mut before.iter().rev().zip(children.iter().rev()));
        let turned = |i: usize, c: ElementId| -> u8 {
            use crate::cascade::{FIRST, FOLLOWING, LAST, PRECEDING};
            let end = children.len() - 1;
            u8::from(i >= first) << PRECEDING
                | u8::from(i < children.len() - last) << FOLLOWING
                | u8::from(!known || (i == 0) != (before.first() == Some(&c))) << FIRST
                | u8::from(!known || (i == end) != (before.last() == Some(&c))) << LAST
        };
        let sides = children.iter().enumerate().filter(|(_, c)| staying.contains(c)).fold(0, |all, (i, &c)| all | turned(i, c));
        let for_children = scoped_under(Some(p), sides);
        let mut out = vec![p];
        // (What makes no node has nothing kept to forget: `take_out`, `with_resolved`.)
        let sparse = self.options.sparse_hidden && self.not_rendered(p, node);
        let mut placed_anew: Vec<ElementId> = Vec::new();
        for (i, &c) in children.iter().enumerate() {
            if sparse && !staying.contains(&c) && !self.moved.contains(&c) {
                continue;
            }
            let (subtree, itself) = reach(&self.dom[c], Some(&self.dom[p]), &for_children, turned(i, c));
            // LF_TRACE_POSITIONAL=1: why a child that stays is restyled with all that is under it.
            if subtree && staying.contains(&c) && std::env::var_os("LF_TRACE_POSITIONAL").is_some() {
                self.trace_positional(c, p, turned(i, c), &positional);
            }
            if !staying.contains(&c) || subtree {
                let under = out.len();
                out.extend(self.dom.descendants_and_self(c));
                if !staying.contains(&c) {
                    placed_anew.extend(out[under..].iter().copied().filter(|e| self.node_of.contains_key(e)));
                }
            } else if itself || turned(i, c) != 0 && self.sibling_readers.contains(&c) {
                out.push(c);
            }
        }
        let grand = self.dom[p].parent.filter(|&q| q != crate::html::DOCUMENT);
        if let Some(walked) = siblings_walked {
            let turned = 1 << crate::cascade::PRECEDING;
            let for_siblings = scoped_under(self.dom[p].parent, turned);
            for sibling in self.dom.next_elements(p) {
                if !walked.insert(sibling) {
                    break;
                }
                let (subtree, itself) = reach(&self.dom[sibling], grand.map(|q| &self.dom[q]), &for_siblings, turned);
                if subtree {
                    out.extend(self.dom.descendants_and_self(sibling));
                } else if itself {
                    out.push(sibling);
                }
            }
        }
        if std::env::var_os("LF_TRACE_REGION").is_some() {
            let new = self.dom[p].children.iter().filter(|&&c| !self.dom[c].is_text() && !staying.contains(&c)).count();
            eprintln!("trace: children of <{} class={:?}> changed: {} staying, {new} new or moved in, {} restyled", self.dom[p].tag, self.dom[p].attr("class"), staying.len(), out.len());
        }
        for &e in &placed_anew {
            self.forget_moments(e);
        }
        self.placed_anew.extend(placed_anew);
        Some(out)
    }

    /// What is around the `parents` that are not rendered, up to the element that is `display: none`: whether each still
    /// holds what needs a node may have changed with what is under it (`makes_no_node`).
    fn hidden_above(&self, parents: &[ElementId]) -> HashSet<ElementId> {
        let mut found = HashSet::new();
        for &p in parents.iter().filter(|_| self.options.sparse_hidden) {
            let mut at = p;
            while self.hidden_elements.contains(&at)
                && let Some(around) = self.dom[at].parent
                && self.node_of.contains_key(&around)
                && found.insert(around)
            {
                at = around;
            }
        }
        found
    }

    /// The changes with what a control's turn otherwise beside it, where a rule asks for it: the forms it is in, which are
    /// `:invalid` as it is, and the other radio buttons of its group.
    fn with_forms(&mut self, changes: &DomChanges) -> Option<DomChanges> {
        let turned = |c: &DomChanges, dom: &crate::html::Dom, e: ElementId| {
            matches!(dom[e].tag.as_str(), "input" | "textarea" | "select") && c.previous.get(&e).is_none_or(|p| p.iter().any(|(name, _)| !matches!(name.as_str(), "class" | "style")))
        };
        let controls: Vec<ElementId> = changes.attributes.iter().copied().filter(|&e| e < self.dom.nodes.len() && turned(changes, &self.dom, e)).collect();
        if controls.is_empty() || !self.cascade.names_pseudo(&["valid", "invalid", "indeterminate"]) {
            return None;
        }
        let mut all = changes.clone();
        for e in controls {
            let above = std::iter::successors(self.dom[e].parent, |&p| self.dom[p].parent).filter(|&p| matches!(self.dom[p].tag.as_str(), "form" | "fieldset"));
            let mut beside: Vec<ElementId> = above.collect();
            if self.dom[e].tag == "input" && self.dom[e].attr("type").is_some_and(|t| t.eq_ignore_ascii_case("radio")) {
                beside.extend(crate::selector::radio_group(&self.dom, e));
            }
            for other in beside {
                all.attributes.insert(other);
                let noted = all.previous.entry(other).or_default();
                if !noted.iter().any(|(name, _)| name == VALIDITY) {
                    noted.push((VALIDITY.to_string(), None));
                }
            }
        }
        Some(all)
    }

    /// Whether what is in the element of `node` is not rendered: it is `display: none`, or it is in an element that is.
    fn not_rendered(&self, element: ElementId, node: NodeId) -> bool {
        self.hidden_elements.contains(&element) || self.tree[node].style.display == crate::ui::UiDisplay::None
    }

    /// Whether the change of an element's children may turn a rule about its next siblings (`p:empty + div`,
    /// `form:valid ~ button`): it is empty and was not, or the other way round, and a rule asks for it.
    fn turned_for_siblings(&mut self, changes: &DomChanges, p: ElementId) -> bool {
        // (Not known what it was: as if it changed. One whose own children did not change is what it was.)
        let empty = || changes.parents.contains(&p) && changes.empty_before.get(&p).copied().flatten() != Some(crate::selector::is_empty(&self.dom, p));
        let form = matches!(self.dom[p].tag.as_str(), "form" | "fieldset");
        let empty = empty();
        empty && self.cascade.names_pseudo(&["empty"]) || form && self.cascade.names_pseudo(&["valid", "invalid", "user-valid", "user-invalid"])
    }

    /// The elements drawn as the children of a node's element before the change, those it took out with them (the nearest
    /// element's node above each one's node is its own: not one drawn deeper under it before, moved up), in the order of
    /// their nodes: the elements' own nodes under its node with none between (anonymous boxes passed, nothing under
    /// another element's node looked at: all of VS Code's editor lines were walked for each line changed).
    fn drawn_children(&self, node: NodeId) -> Vec<ElementId> {
        let mut drawn = Vec::new();
        let mut walk: Vec<NodeId> = self.tree[node].children.iter().rev().copied().collect();
        while let Some(n) = walk.pop() {
            match self.element_of.get(&n) {
                Some(e) if self.node_of.get(&e) == Some(n) => drawn.push(e),
                _ => walk.extend(self.tree[n].children.iter().rev()),
            }
        }
        drawn
    }

    /// LF_TRACE_POSITIONAL=1: why a child `c` of `p` that stays is restyled with all that is under it.
    fn trace_positional(&self, c: ElementId, p: ElementId, turned: u8, positional: &crate::cascade::ByPlace) {
        let Some(positional) = positional.iter().enumerate().find(|(k, r)| turned & 1 << k != 0 && r.subtree.may_match(&self.dom[c])).map(|(_, r)| r) else {
            return;
        };
        let e = &self.dom[c];
        let classes: Vec<&str> = e.class_names().map(|k| crate::html::class_words(k).filter(|w| positional.subtree.classes.contains(*w)).collect()).unwrap_or_default();
        eprintln!(
            "positional: the subtree of <{} class={:?}> restyled: every subtree {}, its tag {}, its id {}, its classes {:?}, as a child of its parent {}",
            e.tag,
            e.attr("class"),
            positional.subtree.all,
            positional.subtree.tags.contains(e.local_name()),
            e.id_name().is_some_and(|i| positional.subtree.ids.contains(i)),
            classes,
            positional.subtrees_of.may_match(&self.dom[p])
        );
    }

    /// LF_VERIFY_RESTYLE=1 (debugging, slow): after each change compiled in place, every element built again; what
    /// that still changes, the change missed: each such element and how its first nodes differ on stderr, then Err (the
    /// page compiled again).
    fn verify_restyle(&mut self, restyled: &HashSet<ElementId>) -> Result<(), &'static str> {
        let all: HashSet<ElementId> = self.node_of.keys().filter(|&e| self.in_document(e)).collect();
        for &e in &all {
            self.state_rules.remove(&e);
            self.conditions_of.remove(&e);
            self.cascade.forget(e);
        }
        // (What inline svgs hold has no node of its own.)
        for e in self.dom.descendants_and_self(DOCUMENT) {
            self.cascade.forget(e);
        }
        let before = self.tree.nodes.clone();
        // (Built without the cache of computed values: what the change computed from it is checked too.)
        let held = self.matched.take();
        let check = self.rebuild_reconciling_uncached(all);
        self.matched = held;
        let check = check?;
        // (Compacted: the change's node ids no longer hold; the page is compiled again.)
        if check.remap.is_some() {
            return Err("verify: the tree compacted by the check");
        }
        if check.patched.is_empty() {
            return Ok(());
        }
        for (i, n) in check.patched.iter().enumerate() {
            let Some(e) = self.element_of.get(n) else { continue };
            eprintln!("verify: missed <{} class={:?}> (restyled: {})", self.dom[e].tag, self.dom[e].attr("class"), restyled.contains(&e));
            if i < 3 {
                let (mut a, mut b) = (before[*n].clone(), self.tree[*n].clone());
                (a.parent, a.children, b.parent, b.children) = (None, Vec::new(), None, Vec::new());
                let (a, b) = (format!("{a:?}"), format!("{b:?}"));
                let at = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(0).saturating_sub(60);
                let cut = |s: &str| s.chars().skip(at).take(300).collect::<String>();
                eprintln!("verify:   was {}\nverify:   now {}", cut(&a), cut(&b));
            }
        }
        Err("verify: the change compiled in place missed nodes")
    }

    /// After a change's top built again while counters' values are shown: what is after it built again too, one element
    /// after the other, as long as the counters reach it with other values than those noted there, one of them shown
    /// there or later (`counters_shifted`); an element around it whose ::after counts, from its own top. `st.failed` set
    /// when the change cannot stand: a number it counted not known, or one to count again in an element not drawn.
    fn count_on(&mut self, top: ElementId, st: &mut Reconcile) {
        let mut at = top;
        while st.failed.is_none() {
            // (Nothing that is not rendered counts, nor is noted.)
            if self.hidden_elements.contains(&at) {
                return;
            }
            let pass = self.pass.as_ref().unwrap();
            if pass.counters_unknown {
                st.failed = Some("a counter's value a change would show is not known");
                return;
            }
            // (Past an element kept whose end is not known, the counters are those noted, unchanged.)
            if pass.flow_broken {
                return;
            }
            let Some(around) = self.dom[at].parent.filter(|&p| p != crate::html::DOCUMENT) else { return };
            let siblings = &self.dom[around].children;
            let place = siblings.iter().position(|&c| c == at).unwrap_or(siblings.len());
            let after = siblings.iter().skip(place + 1).copied().find(|&c| !self.dom[c].is_text());
            let noted: Vec<super::pseudo::Counter> = match self.counters_at.get(&noted_place(after.unwrap_or(around), after.is_none())) {
                Some(n) => n.to_vec(),
                // The end of the element around it, which has no ::after that counts: that of what is last in it.
                None if after.is_none() => {
                    let end = self.counters_noted();
                    self.counters_end.insert(around, end);
                    at = around;
                    continue;
                }
                None if after.is_some_and(|n| self.counted_none(n)) => Vec::new(),
                None => {
                    st.failed = Some("the counters after a change are not known");
                    return;
                }
            };
            at = after.unwrap_or(around);
            if !self.counters_shifted(at, noted) {
                return;
            }
            let owner = self.node_of.get(&at).and_then(|n| self.line_owner(n));
            at = owner.unwrap_or(at);
            let Some(parent) = self.parent_computed_of(at).filter(|_| self.node_of.contains_key(&at)) else {
                st.failed = Some("a change compiled in place changes a counter's value shown after it");
                return;
            };
            self.pass.as_mut().unwrap().restyled.insert(at);
            self.build_and_reconcile(at, &parent, (after.is_none() || owner.is_some()).then_some(at), st);
        }
    }

    /// An element built again and its fresh nodes reconciled with its node's; `top`: itself when it counts from the
    /// counters noted for it, None when it goes on from those before it.
    fn build_and_reconcile(&mut self, element: ElementId, parent: &crate::computed::Computed, top: Option<ElementId>, st: &mut Reconcile) {
        let is_root = Some(element) == self.root_element;
        let hidden = self.hidden_elements.contains(&element);
        let top_end = self.next_after(element).and_then(|n| self.order_of.get(&n)).map_or(u32::MAX, |o| o.saturating_sub(1));
        if let Some(pass) = self.pass.as_mut() {
            (pass.top, pass.top_end, pass.flow_broken) = (top, top_end, false);
            pass.first_line = super::states::FirstLine::No;
        }
        let old = self.node_of.of(element);
        self.said = super::Said::Before(old);
        let fresh = self.build_alone(element, parent, is_root, hidden);
        self.reconcile(old, fresh, st);
    }

    /// The first element after `top`'s subtree, in the document's order.
    fn next_after(&self, top: ElementId) -> Option<ElementId> {
        let mut at = top;
        loop {
            let p = self.dom[at].parent.filter(|&p| p != crate::html::DOCUMENT)?;
            let kids = &self.dom[p].children;
            let i = kids.iter().position(|&c| c == at).unwrap_or(kids.len());
            if let Some(&n) = kids.iter().skip(i + 1).find(|&&c| !self.dom[c].is_text()) {
                return Some(n);
            }
            at = p;
        }
    }

    /// Each element built again from the outermost, its fresh nodes reconciled with the tree's, with the pass's cache of
    /// computed values (`compute::MatchedCache`).
    fn rebuild_reconciling(&mut self, restyled: HashSet<ElementId>) -> Result<Restructured, &'static str> {
        let held = self.start_matched();
        let out = self.rebuild_reconciling_uncached(restyled);
        self.end_matched(held, "restyle");
        self.moved = HashSet::new();
        self.placed_anew = HashSet::new();
        out
    }

    fn rebuild_reconciling_uncached(&mut self, restyled: HashSet<ElementId>) -> Result<Restructured, &'static str> {
        set_states(self.page_state);
        let ordered = self.document_order(&restyled);
        self.ask_images_ahead(&ordered);
        let _late = crate::site::LatePictures::during(true);
        let counters_read = self.counters_read;
        self.pass = Some(RestylePass { restyled, at_once: true, counting: counters_read, ..Default::default() });
        let math_held = self.start_math_pass(false);
        let arena = self.tree.nodes.len();
        let mut st = Reconcile::default();
        for element in ordered {
            if self.pass.as_ref().unwrap().visited.contains(&element) || !self.node_of.contains_key(&element) {
                continue;
            }
            self.rebuild_top(element, counters_read, &mut st);
            if st.failed.is_some() {
                break;
            }
        }
        // (Built twice, `rebuild_top` and `count_on`: a node adopted, then taken out, was never the tree's.)
        if !st.adopted.is_empty() && !st.removed.is_empty() {
            let removed: HashSet<NodeId> = st.removed.iter().copied().collect();
            let brief: HashSet<NodeId> = st.adopted.iter().copied().filter(|n| removed.contains(n)).collect();
            st.adopted.retain(|n| !brief.contains(n));
            st.removed.retain(|n| !brief.contains(n));
        }
        // The first counter's value shown comes with this change: the changes before it restyled what they reached
        // without the numbers after them (nothing showed any), and this one found its elements as if none were shown.
        if !counters_read && self.counters_read && st.failed.is_none() {
            st.failed = Some("a counter's value shown for the first time");
        }
        // The canvas taken again from the html element's and the body's colours as the pass left them (before the pass
        // is let go: an adopted node's element is the pass's).
        if st.failed.is_none()
            && (st.canvas_colour || st.viewport_overflow || st.root_children)
            && let Err(why) = self.recolour_canvas(&mut st)
        {
            st.failed = Some(why);
        }
        if let Some(images) = st.canvas_images.take()
            && st.failed.is_none()
            && let Some(html) = self.root_element.and_then(|r| self.node_of.get(&r))
        {
            self.tree[html].background = Some(images);
            if !st.matched.iter().any(|(o, _)| *o == html) {
                st.recoloured.push(html);
            }
        }
        if std::mem::take(&mut self.body_recoloured) && st.failed.is_none() {
            st.failed = Some("the body's colour, which the tables of a page in quirks mode take");
        }
        let pass = self.pass.take().unwrap();
        set_states((None, None, None, false));
        if let Some(why) = st.failed {
            self.restore_math_pass(math_held);
            return Err(why);
        }
        // Drop temporary fresh nodes built for elements that matched existing nodes (`< arena`), packing only the
        // adopted fresh subtrees right at `arena..` so scrolling does not bloat `tree.nodes` with unmatched scratch
        // nodes and trigger full-tree compactions on every second frame.
        let mut live_fresh: Vec<NodeId> = Vec::new();
        for &f in &st.adopted {
            live_fresh.extend(self.tree.descendants_and_self(f));
        }
        let adopted_count = live_fresh.len();
        let adopted_owners: Vec<(NodeId, ElementId)> = if st.adopted.is_empty() {
            self.tree.nodes.truncate(arena);
            Vec::new()
        } else if self.tree.nodes.len() > arena
            && adopted_count < self.tree.nodes.len() - arena
            && live_fresh.iter().all(|&n| n >= arena)
        {
            self.pack_fresh(arena, &live_fresh, &mut st, &pass)
        } else {
            live_fresh.iter().filter_map(|&n| pass.fresh.get(&n).map(|&e| (n, e))).collect()
        };
        let adopted_elements: HashSet<ElementId> = adopted_owners.iter().map(|&(_, e)| e).collect();
        // What is taken out is no element's node any more (`take_out`); what is adopted is its elements' nodes.
        let removed_count = self.take_out(&st.removed, &adopted_elements);
        for (n, e) in adopted_owners {
            self.node_of.insert(e, n);
            self.element_of.insert(n, e);
        }
        self.rename_fresh(&st);
        let mut patched = HashSet::new();
        for (o, before) in &st.matched {
            if !same_content(before, &self.tree[*o]) {
                patched.insert(*o);
            }
        }
        patched.extend(st.recoloured.iter().copied());
        // The pass's nodes: unmatched scratch dropped above; the tree compacted once it carries too many removed nodes.
        let count = patched.len() + adopted_count;
        self.trim();
        let mut remap = None;
        let top = self.top_node();
        let live = self.live_count(top, adopted_count, removed_count);
        self.live_nodes = Some(live);
        if self.tree.nodes.len() > live + live / 4 + 64 {
            let map = self.compact(top);
            patched = patched.into_iter().filter_map(|n| map[n]).collect();
            remap = Some(map);
        }
        // A pass that built more than the room left doubled the array, and it stayed that large (a block of 4.6 MB
        // after Scalpel's first drag): given back to the tree and a pass's room once more than twice that room is spare.
        let (len, room) = (self.tree.nodes.len(), pass_room(self.tree.nodes.len()));
        if self.tree.nodes.capacity() > len + 2 * room {
            self.tree.nodes.shrink_to(len + room);
        }
        let in_place = st.removed.is_empty()
            && st.adopted.is_empty()
            && remap.is_none()
            && st.matched.iter().all(|(o, before)| before.children == self.tree[*o].children);
        self.settle_math_budget(true);
        Ok(Restructured { patched, light: HashSet::new(), remap, count, restyled: 0, in_place, canvas: st.canvas, overflow: st.overflow })
    }

    /// One element built again, the outermost left of those restyled, its fresh nodes reconciled with its node's
    /// (`reconcile`); `st.failed` set when the page must be compiled again.
    fn rebuild_top(&mut self, element: ElementId, counters_read: bool, st: &mut Reconcile) {
        // (From the list item whose marker is in its first line: the marker is that one's to put there.)
        let mut top = self.line_owner(self.node_of.of(element)).unwrap_or(element);
        // (Or from the box that holds those beside its own, `scroll_parts`.)
        if let Some(owner) = self.beside_owner(top) {
            top = self.line_owner(self.node_of.of(owner)).unwrap_or(owner);
        }
        self.beside.clear();
        self.pass.as_mut().unwrap().restyled.insert(top);
        // One that goes into the top layer or comes out of it is another node (`same_layer`): its parent's build puts it.
        while self.changes_layer(top)
            && let Some(around) = self.dom[top].parent.and_then(|p| self.with_node(p))
        {
            top = self.line_owner(self.node_of.of(around)).unwrap_or(around);
            self.pass.as_mut().unwrap().restyled.insert(top);
        }
        let Some(parent) = self.parent_computed_of(top) else {
            if std::env::var_os("LF_TRACE_REGION").is_some() {
                self.trace_no_parent_values(top);
            }
            st.failed = Some("an element whose parent's values are not kept");
            return;
        };
        let mut kind = self.kind_in(self.node_of.of(top), self.node_of.of(top));
        self.build_and_reconcile(top, &parent, Some(top), st);
        // Its box now another thing to its parent's: the parent built again around it, as `parents_built_again` does for
        // a state's change (a block put in an inline box makes a block of those around it too).
        while st.failed.is_none()
            && Some(top) != self.root_element
            && (self.kind_in(self.node_of.of(top), self.node_of.of(top)) != kind || !self.beside.is_empty())
            && let Some(around) = self.dom[top].parent.and_then(|p| self.with_node(p))
        {
            let around = self.line_owner(self.node_of.of(around)).unwrap_or(around);
            let Some(parent) = self.parent_computed_of(around) else {
                st.failed = Some("an element whose parent's values are not kept");
                return;
            };
            self.beside.clear();
            self.restyle_beside_summary(top);
            top = around;
            kind = self.kind_in(self.node_of.of(top), self.node_of.of(top));
            self.pass.as_mut().unwrap().restyled.insert(top);
            self.build_and_reconcile(top, &parent, Some(top), st);
        }
        if counters_read && self.counters_used && st.failed.is_none() {
            self.count_on(top, st);
        }
        if st.failed.is_none() && self.pass.as_ref().unwrap().lost {
            st.failed = Some("an element built twice whose node was replaced");
        }
    }

    /// Whether a change put the element in the top layer, took it out of it or opened it again (`Node::top_layer`).
    fn changes_layer(&self, element: ElementId) -> bool {
        let now = if self.hidden_elements.contains(&element) { 0 } else { super::build::top_layer_of(&self.dom, element) };
        self.tree[self.node_of.of(element)].top_layer != now
    }

    /// Whether a node and the fresh one of its element (or of its kind) have the same place in the top layer, or none:
    /// a box that goes there is another node, whose parent and place in the core are others (`Tree::placed`).
    pub(super) fn same_layer(&self, o: NodeId, f: NodeId) -> bool {
        let f = self.pass.as_ref().and_then(|p| p.stand_ins.get(&f).copied()).unwrap_or(f);
        self.tree[o].top_layer == self.tree[f].top_layer
    }

    /// LF_TRACE_REGION: why an element could not be built again (its parent's values not kept).
    fn trace_no_parent_values(&self, element: ElementId) {
        let p = self.dom[element].parent;
        eprintln!(
            "trace: no values kept for the parent {} of {}: drawn {}, element children {}, hidden {}, in the document {}",
            p.map_or("(none)".into(), |p| self.describe(p)),
            self.describe(element),
            p.is_some_and(|p| self.node_of.contains_key(&p)),
            p.map_or(0, |p| self.dom[p].children.iter().filter(|&&c| !self.dom[c].is_text()).count()),
            p.is_some_and(|p| self.hidden_elements.contains(&p)),
            p.is_some_and(|p| self.in_document(p))
        );
    }

    /// The adopted fresh subtrees (`live_fresh`, all built at `arena..`) packed right at `arena`, the pass's other fresh
    /// nodes dropped, and the nodes naming them (`st`) renamed; each adopted node that is an element's, with it.
    fn pack_fresh(&mut self, arena: usize, live_fresh: &[NodeId], st: &mut Reconcile, pass: &RestylePass) -> Vec<(NodeId, ElementId)> {
        let mut fresh_map: Vec<Option<NodeId>> = vec![None; self.tree.nodes.len() - arena];
        for (k, &old_n) in live_fresh.iter().enumerate() {
            fresh_map[old_n - arena] = Some(arena + k);
        }
        let remap_fresh = |id: NodeId| if id >= arena { fresh_map[id - arena].unwrap_or(id) } else { id };
        let mut adopted_owners = Vec::new();
        for &old_n in live_fresh {
            if let Some(&e) = pass.fresh.get(&old_n) {
                adopted_owners.push((remap_fresh(old_n), e));
            }
        }
        for &(o, _) in &st.matched {
            for c in &mut self.tree[o].children {
                *c = remap_fresh(*c);
            }
        }
        let mut tail: Vec<Option<Node>> = self.tree.nodes.split_off(arena).into_iter().map(Some).collect();
        for &old_n in live_fresh {
            let mut node = tail[old_n - arena].take().unwrap();
            node.parent = node.parent.map(&remap_fresh);
            for c in &mut node.children {
                *c = remap_fresh(*c);
            }
            self.tree.nodes.push(node);
        }
        for f in &mut st.adopted {
            *f = remap_fresh(*f);
        }
        for v in st.final_of.values_mut() {
            *v = remap_fresh(*v);
        }
        adopted_owners
    }

    /// The old subtrees taken out (`removed`): no element's nodes any more, but for an element whose node moved (e.g. a
    /// virtualized list row reordered earlier: its old node in `removed`, its fresh one adopted), which keeps its
    /// computed values, cascade cache and state sets, just as `states.rs::rebased` does. How many nodes they had.
    fn take_out(&mut self, removed: &[NodeId], adopted_elements: &HashSet<ElementId>) -> usize {
        let mut removed_count = 0;
        for &o in removed {
            for n in self.tree.descendants_and_self(o) {
                removed_count += 1;
                if let Some(e) = self.element_of.remove(&n)
                    && !adopted_elements.contains(&e)
                    && self.node_of.get(&e) == Some(n)
                {
                    self.let_go(e);
                }
                self.moved_to_viewport.remove(&n);
                self.viewport_inputs.remove(&n);
            }
            self.tree[o].parent = None;
        }
        removed_count
    }

    /// A field's text leaf and a counter's label that named fresh nodes, in the nodes matched and adopted: they name
    /// the nodes those became.
    fn rename_fresh(&mut self, st: &Reconcile) {
        let mut touched: Vec<NodeId> = st.matched.iter().map(|(o, _)| *o).collect();
        for &f in &st.adopted {
            touched.extend(self.tree.descendants_and_self(f));
        }
        for n in touched {
            let node = &mut self.tree[n];
            // (Read before it is asked for to write: a node without rare members would be given a box of them.)
            if node.field.is_some()
                && let Some(field) = node.field.as_deref_mut()
                && let Some(leaf) = field.leaf
                && let Some(&now) = st.final_of.get(&leaf)
            {
                field.leaf = Some(now);
            }
            if node.counter.is_some()
                && let Some(counter) = node.counter.as_deref_mut()
                && let Some(&now) = st.final_of.get(&counter.label)
            {
                counter.label = now;
            }
        }
    }

    /// How many nodes the top reaches: as many as before, with the subtrees adopted and without those taken out (no
    /// kept node is in either: `adopt` and `reconcile` refuse one), rather than walked (the whole tree, at each change);
    /// walked when not known, and in a debug build to check it.
    fn live_count(&self, top: NodeId, adopted_count: usize, removed_count: usize) -> usize {
        let carried = self.live_nodes.and_then(|before| (before + adopted_count).checked_sub(removed_count));
        match carried {
            Some(live) if !cfg!(debug_assertions) => live,
            _ => {
                let walked = self.tree.descendants_and_self(top).len();
                debug_assert!(carried.is_none_or(|c| c == walked), "{carried:?} nodes carried, {walked} reached");
                walked
            }
        }
    }

    pub(super) fn as_parent_computed(&self, mut p: crate::computed::Computed) -> crate::computed::Computed {
        let animates = p.motion.as_ref().and_then(|m| m.animations.as_ref()).is_some_and(|l| self.animates_opacity(l));
        let filter_opacity = p.filter.as_ref().map_or(1.0, |f| f.opacity);
        if p.opacity * filter_opacity < 1.0 || animates {
            p.group_took = p.opacity;
            p.opacity = 1.0;
        }
        super::finish::legacy_box(&mut p);
        p
    }

    fn parent_computed_of(&mut self, element: ElementId) -> Option<crate::computed::Computed> {
        if Some(element) == self.root_element {
            return Some(self.root_parent.clone());
        }
        let parent_id = self.dom[element].parent?;
        if !self.computed.contains_key(&parent_id) {
            let mut chain = Vec::new();
            let mut cur = parent_id;
            while !self.computed.contains_key(&cur) {
                chain.push(cur);
                if Some(cur) == self.root_element {
                    break;
                }
                cur = self.dom[cur].parent?;
            }
            for &anc in chain.iter().rev() {
                let anc_parent = if Some(anc) == self.root_element {
                    self.root_parent.clone()
                } else {
                    let p = crate::computed::Computed::clone(self.computed.get(&self.dom[anc].parent?)?);
                    self.as_parent_computed(p)
                };
                self.compute(anc, &anc_parent, &mut HashSet::new(), &mut HashSet::new());
            }
        }
        let p = crate::computed::Computed::clone(self.computed.get(&parent_id)?);
        Some(self.as_parent_computed(p))
    }

    /// The tree's top node (the viewport's, above the root element's).
    pub(super) fn top_node(&self) -> NodeId {
        let mut n = self.node_of.of(self.root_element.unwrap());
        while let Some(p) = self.tree[n].parent {
            n = p;
        }
        n
    }

    /// Gives `old` (and what is under it) what `fresh` has: its content, and children reconciled with its own.
    fn reconcile(&mut self, old: NodeId, fresh: NodeId, st: &mut Reconcile) {
        if let Some(&kept) = self.pass.as_ref().unwrap().stand_ins.get(&fresh) {
            if kept != old {
                st.failed = Some("a kept node in another place");
            }
            st.final_of.insert(fresh, old);
            return;
        }
        st.final_of.insert(fresh, old);
        let mut content = self.tree[fresh].clone();
        if let Err(why) = self.keep_viewport_inputs(old, &mut content, st) {
            st.failed = Some(why);
            return;
        }
        // A style change usually leaves every child in its slot. Check the
        // whole sequence before recursing, so edits still use match_children.
        let previous = &self.tree[old].children;
        let aligned = previous.len() == content.children.len()
            && previous.iter().zip(&content.children).all(|(&o, &f)| {
                match (self.key_of_old(o), self.key_of_fresh(f)) {
                    (Some(a), Some(b)) => a == b && self.same_layer(o, f),
                    (None, None) => self.alike_boxes(o, f),
                    _ => false,
                }
            });
        if aligned {
            for (index, child) in content.children.iter_mut().enumerate() {
                let prior = self.tree[old].children[index];
                self.reconcile(prior, *child, st);
                if st.failed.is_some() {
                    return;
                }
                *child = prior;
            }
        } else {
            let old_children = previous.to_vec();
            content.children = self.match_children(&old_children, &content.children, st);
            if st.failed.is_some() {
                return;
            }
            if self.tree[old].children != content.children {
                self.reparented.push(old);
                // (The html element's: its body may be another.)
                if self.viewport_inputs.contains_key(&old) && self.root_element.and_then(|r| self.node_of.get(&r)) == Some(old) {
                    st.root_children = true;
                }
            }
            for &child in &content.children {
                self.tree[child].parent = Some(old);
            }
        }
        content.parent = self.tree[old].parent;
        let before = std::mem::replace(&mut self.tree[old], content);
        st.matched.push((old, before));
    }

    /// The viewport took the html element's or the body's overflow and background (`old`'s): it keeps them, out of
    /// `content`. Their images changed: Err (the page is then compiled again, its viewport made again). Their colour or
    /// their overflow: the new one noted as what the viewport is made from, and the canvas and the viewport's overflow
    /// taken again once the pass is reconciled (`recolour_canvas`), which also decides which of the two each is of. (VS
    /// Code gives the body a background with a `<style>` at its start and takes it out once its workbench shows: each
    /// compiled the page again, some 58 ms. And most sites stop the page from scrolling under a menu or a dialog by the
    /// body's `overflow: hidden`: Le Monde's page was compiled whole twice as it loaded, 100 ms each.)
    fn keep_viewport_inputs(&mut self, old: NodeId, content: &mut Node, st: &mut Reconcile) -> Result<(), &'static str> {
        let Some((overflow, rgba, background, flow)) = self.viewport_inputs.get_mut(&old) else { return Ok(()) };
        if (content.style.writing_mode, content.style.text_direction) != *flow {
            return Err("the html element's or the body's writing mode or direction (the viewport's)");
        }
        // (Images for images: the canvas stays of the same element, a gradient a script moves at each frame. Each compiled
        // the page again.)
        let mut images = None;
        if content.background != *background {
            if content.background.is_none() || background.is_none() {
                return Err("the html element's or the body's background images (the viewport's)");
            }
            background.clone_from(&content.background);
            images = background.clone();
        }
        if content.style.overflow != *overflow {
            *overflow = content.style.overflow;
            st.viewport_overflow = true;
        }
        if content.style.rgba != *rgba {
            *rgba = content.style.rgba;
            st.canvas_colour = true;
        }
        // (The html element uses the body's: `viewport`.)
        let used = &self.tree[old].style;
        if (used.writing_mode, used.text_direction) != *flow {
            let mut style = *content.style;
            (style.writing_mode, style.text_direction) = (used.writing_mode, used.text_direction);
            content.style = style.into();
        }
        if let Some(&(overflow_moved, canvas_moved)) = self.moved_to_viewport.get(&old) {
            let mut style = *content.style;
            if overflow_moved {
                style.overflow = self.tree[old].style.overflow;
            }
            if canvas_moved {
                style.rgba = self.tree[old].style.rgba;
                // The canvas's images stay where the viewport put them (the root element's), or go there.
                content.background = self.tree[old].background.clone();
                let html = self.root_element.and_then(|r| self.node_of.get(&r)) == Some(old);
                if html && images.is_some() {
                    content.background = images;
                } else if images.is_some() {
                    st.canvas_images = images;
                }
            }
            content.style = style.into();
        }
        Ok(())
    }

    /// The viewport's overflow and the canvas taken again after a pass that changed the html element's or the body's
    /// (`keep_viewport_inputs`). The overflow is the root's, or the body's when the root's is visible: the element it is
    /// of is left visible, the other given its own. The canvas, by `viewport`'s rule, from their colours as the pass left them (`viewport_inputs`): the root's when it paints one,
    /// else the body's, else none. The element that paints it is left transparent, the other given its own colour, and
    /// the canvas's flag (`moved_to_viewport`) moves with it; a node so recoloured that the pass did not reconcile is
    /// patched all the same (`Reconcile::recoloured`). Err when the canvas cannot be taken so, and the page must be
    /// compiled again: the body is not the one the viewport was made from (it was replaced, or another was put before
    /// it: checked also when the html element's children alone changed), or either has images (the viewport moves them
    /// to the root element with the canvas).
    fn recolour_canvas(&mut self, st: &mut Reconcile) -> Result<(), &'static str> {
        let html = self.root_element.and_then(|r| self.node_of.get(&r)).filter(|h| self.viewport_inputs.contains_key(h));
        let Some(html) = html else { return Err("the root element's node not the one the viewport was made from") };
        let body = self.viewport_inputs.keys().copied().find(|&n| n != html);
        // (An adopted node is its element's only in the pass until the pass is done.)
        let pass = self.pass.as_ref().unwrap();
        let element = |n: NodeId| self.element_of.get(&n).or_else(|| pass.fresh.get(&n).copied());
        let first_body = self.tree[html].children.iter().copied().find(|&c| element(c).is_some_and(|e| self.dom[e].tag == "body"));
        if first_body != body {
            return Err("a body other than the one the viewport was made from");
        }
        if st.viewport_overflow {
            let own = |c: &Self, n: NodeId| c.viewport_inputs[&n].0;
            let from = body.filter(|_| lot48::overflow_visible(own(self, html))).unwrap_or(html);
            for n in std::iter::once(html).chain(body) {
                let takes = n == from;
                let overflow = if takes { UiOverflow::Visible } else { own(self, n) };
                if self.tree[n].style.overflow != overflow {
                    self.tree[n].style.overflow = overflow;
                    if !st.matched.iter().any(|(o, _)| *o == n) {
                        st.recoloured.push(n);
                    }
                }
                let canvas = self.moved_to_viewport.get(&n).is_some_and(|m| m.1);
                if takes || canvas {
                    self.moved_to_viewport.insert(n, (takes, canvas));
                } else {
                    self.moved_to_viewport.remove(&n);
                }
            }
            st.overflow = Some(super::build::viewport_overflow(own(self, from), own(self, html)));
        }
        if !st.canvas_colour {
            return Ok(());
        }
        if self.viewport_inputs.values().any(|v| v.2.is_some()) {
            return Err("the html element's or the body's background images (the viewport's)");
        }
        let rgba_of = |c: &Self, n: NodeId| c.viewport_inputs[&n].1;
        let paints = |c: &Self, n: NodeId| super::build::paints_canvas(rgba_of(c, n), None);
        let painted = if paints(self, html) { Some(html) } else { body.filter(|&b| paints(self, b)) };
        for n in std::iter::once(html).chain(body) {
            let takes = Some(n) == painted;
            let rgba = if takes { 0 } else { rgba_of(self, n) };
            if self.tree[n].style.rgba != rgba {
                self.tree[n].style.rgba = rgba;
                if !st.matched.iter().any(|(o, _)| *o == n) {
                    st.recoloured.push(n);
                }
            }
            let overflow = self.moved_to_viewport.get(&n).is_some_and(|m| m.0);
            if overflow || takes {
                self.moved_to_viewport.insert(n, (overflow, takes));
            } else {
                self.moved_to_viewport.remove(&n);
            }
        }
        st.canvas = Some(painted.map_or(0, |p| rgba_of(self, p)));
        Ok(())
    }

    /// The viewport's overflow and the canvas's colour after a restyle (a state, a width, a colour scheme) gave the html
    /// element or the body others (`patch_one`), as a script's change takes them (`recolour_canvas`); how many nodes that
    /// changed. The canvas stays while either has images, and all of it where it cannot be taken so (`unapplied`).
    pub(super) fn take_viewport_again(&mut self, patched: &mut HashSet<NodeId>) -> usize {
        let Some(pass) = self.pass.as_ref() else { return 0 };
        let canvas_colour = pass.canvas_colour && self.viewport_inputs.values().all(|v| v.2.is_none());
        if !pass.viewport_overflow && !canvas_colour {
            return 0;
        }
        let mut st = Reconcile { viewport_overflow: pass.viewport_overflow, canvas_colour, ..Reconcile::default() };
        if self.recolour_canvas(&mut st).is_err() {
            self.unapplied += 1;
            return 0;
        }
        self.viewport_taken = (st.overflow, st.canvas);
        let before = patched.len();
        patched.extend(st.recoloured);
        patched.len() - before
    }

    pub(super) fn key_of_old(&self, o: NodeId) -> Option<ElementId> {
        self.element_of.get(&o)
    }

    pub(super) fn key_of_fresh(&self, f: NodeId) -> Option<ElementId> {
        let pass = self.pass.as_ref().unwrap();
        match pass.stand_ins.get(&f) {
            Some(o) => self.element_of.get(o),
            None => pass.fresh.get(&f).copied(),
        }
    }

    /// The children a node keeps: the old ones the fresh ones correspond to (an element's node by its element; text,
    /// generated and anonymous boxes by their place between elements), and the fresh ones that are new.
    fn match_children(&mut self, old: &[NodeId], fresh: &[NodeId], st: &mut Reconcile) -> Vec<NodeId> {
        let mut out = Vec::with_capacity(fresh.len());
        let place: HashMap<ElementId, usize> = old.iter().enumerate().filter_map(|(j, &o)| self.key_of_old(o).map(|e| (e, j))).collect();
        let mut i = 0;
        let mut between: Vec<NodeId> = Vec::new();
        for &f in fresh {
            // (One moved among the others has no part in it: paired with its old node, those between would have none.)
            let kept = self.key_of_fresh(f).filter(|e| !self.moved.contains(e));
            match kept.and_then(|e| place.get(&e).copied()).filter(|&j| j >= i && self.same_layer(old[j], f)) {
                Some(j) => {
                    self.match_between(&old[i..j], &between, &mut out, st);
                    between.clear();
                    self.reconcile(old[j], f, st);
                    out.push(old[j]);
                    i = j + 1;
                }
                // A new element, one moved here from before, or what is not an element's.
                None => between.push(f),
            }
            if st.failed.is_some() {
                return out;
            }
        }
        self.match_between(&old[i..], &between, &mut out, st);
        out
    }

    fn alike_boxes(&self, o: NodeId, f: NodeId) -> bool {
        self.tree[o].text.is_some() == self.tree[f].text.is_some() && self.tree[o].name == self.tree[f].name && self.same_layer(o, f)
    }

    /// Between two elements that correspond: old elements taken out, fresh ones adopted, the rest paired by place when
    /// alike (a text with a text, a box with a box of the same name), past a few that are gone (a <details>'s own summary
    /// once it holds one: the box of what else it holds is the same).
    fn match_between(&mut self, old: &[NodeId], fresh: &[NodeId], out: &mut Vec<NodeId>, st: &mut Reconcile) {
        let rest: Vec<NodeId> = old.iter().copied().filter(|&o| self.key_of_old(o).is_none()).collect();
        for &o in old {
            if self.key_of_old(o).is_some() {
                st.removed.push(o);
            }
        }
        const PASSED: usize = 8;
        let mut k = 0;
        for &f in fresh {
            let next = if self.key_of_fresh(f).is_none() { rest[k..].iter().take(PASSED).position(|&o| self.alike_boxes(o, f)) } else { None };
            if let Some(passed) = next {
                st.removed.extend_from_slice(&rest[k..k + passed]);
                let o = rest[k + passed];
                k += passed + 1;
                self.reconcile(o, f, st);
                out.push(o);
            } else {
                self.adopt(f, st);
                out.push(f);
            }
            if st.failed.is_some() {
                return;
            }
        }
        st.removed.extend_from_slice(&rest[k..]);
    }

    /// A fresh node kept in the tree with what is under it.
    fn adopt(&mut self, f: NodeId, st: &mut Reconcile) {
        let pass = self.pass.as_ref().unwrap();
        for n in self.tree.descendants_and_self(f) {
            if pass.stand_ins.contains_key(&n) {
                st.failed = Some("a kept node under a new one (an element moved into a new one)");
                return;
            }
            st.final_of.insert(n, n);
        }
        self.tree[f].parent = None;
        st.adopted.push(f);
    }

    /// The tree rebuilt with only the nodes under `top`, in pre-order; each old id's new one.
    fn compact(&mut self, top: NodeId) -> Vec<Option<NodeId>> {
        let order = self.tree.descendants_and_self(top);
        let mut map: Vec<Option<NodeId>> = vec![None; self.tree.nodes.len()];
        for (i, &n) in order.iter().enumerate() {
            map[n] = Some(i);
        }
        // A shrinking viewport can discard hundreds of rows in one frame.
        // Move nodes in the existing arena instead of cloning every survivor's
        // strings, styles and images. Each swap puts one live node in its final
        // slot. Unreachable nodes have no destination and end up in the tail.
        let nodes = &mut self.tree.nodes;
        let mut destinations = map.clone();
        for i in 0..nodes.len() {
            while let Some(to) = destinations[i] && to != i {
                nodes.swap(i, to);
                destinations.swap(i, to);
            }
        }
        nodes.truncate(order.len());
        for node in nodes.iter_mut() {
            node.children.retain_mut(|c| map[*c].map(|m| *c = m).is_some());
            node.parent = node.parent.and_then(|p| map[p]);
            if node.field.is_some()
                && let Some(field) = node.field.as_deref_mut()
            {
                field.leaf = field.leaf.and_then(|l| map[l]);
            }
            if node.counter.is_some()
                && let Some(counter) = node.counter.as_deref_mut()
                && let Some(label) = map[counter.label]
            {
                counter.label = label;
            }
        }
        self.node_of = self.node_of.iter().filter_map(|(e, n)| map[n].map(|m| (e, m))).collect();
        self.element_of = self.element_of.iter().filter_map(|(n, e)| map[n].map(|m| (m, e))).collect();
        self.moved_to_viewport = self.moved_to_viewport.iter().filter_map(|(&n, &v)| map[n].map(|m| (m, v))).collect();
        self.viewport_inputs = self.viewport_inputs.iter().filter_map(|(&n, v)| map[n].map(|m| (m, v.clone()))).collect();
        map
    }
}

/// What `CompiledPage::restructure` says of a refused page (`CompiledPage::refused` gives the reason).
pub const REFUSED: &str = "the page is refused: its selectors' matching went past its budget";

impl Compilation {
    /// The changes without the custom elements its scripts only defined, where no rule asks (`:defined`): a page that
    /// defines thousands has none of them to restyle. None: the changes as they are.
    fn without_defined(&self, changes: &DomChanges) -> Option<DomChanges> {
        let alone = |list: &Vec<(String, Option<String>)>| matches!(&list[..], [(name, _)] if name == DEFINED);
        if !changes.previous.values().any(alone) || self.cascade.names_defined() {
            return None;
        }
        let mut fewer = changes.clone();
        for (element, _) in changes.previous.iter().filter(|(_, list)| alone(list)) {
            fewer.previous.remove(element);
            fewer.attributes.remove(element);
        }
        Some(fewer)
    }
}

impl CompiledPage {
    /// Compiles the changes scripts made to the page's DOM (`self.dom`, changed already) into its tree, in place: the
    /// nodes whose content changed, and each old node's new id when the tree was compacted. The canvas a change of the
    /// html element's or the body's colour takes again is noted in `viewport`, and painted on the viewport's node
    /// (`recolour_viewport`), and so is its overflow. Err (why) when it cannot (no compilation kept, the root element
    /// replaced, the viewport's background images changed, its body replaced…): the page must then be compiled again, and its tree
    /// may be half changed. A pass of the matching's budget, as a restyle is (the audit of 2026-11-25, N-1: it was not,
    /// and the thread's count went on): past it, or once the page is refused, Err (`REFUSED`), and `refused` says why.
    pub fn restructure(&mut self, changes: &DomChanges) -> Result<Restructured, &'static str> {
        let c = self.compilation.as_mut().ok_or("no compilation kept (a page without states)")?;
        if c.refused().is_some() {
            return Err(REFUSED);
        }
        std::mem::swap(&mut c.dom, &mut self.dom);
        std::mem::swap(&mut c.tree, &mut self.tree);
        let pass = c.match_pass("DOM changes");
        // (On the pixels the page is styled for, as a restyle is: `with_compilation`.)
        let measured = crate::device::Measured::at(c.cascade.ratio_styled());
        // (As the page's compilation holds it. Before, a font that came had its folder asked of the system for each of
        // the elements set in it.)
        let checking = crate::site::checking();
        let fewer = c.without_defined(changes);
        let mut out = c.restructure(fewer.as_ref().unwrap_or(changes));
        if let Ok(r) = out.as_mut() {
            c.struts_again(&changes.struts, r);
        }
        drop(checking);
        drop(measured);
        c.note_has_asked(&pass);
        if pass.refused().is_some() {
            out = Err(REFUSED);
        }
        drop(pass);
        std::mem::swap(&mut c.dom, &mut self.dom);
        std::mem::swap(&mut c.tree, &mut self.tree);
        if let Ok(r) = &out
            && let Some(map) = &r.remap
        {
            self.root = self.root.and_then(|n| map[n]);
            self.built = self.built.iter().filter_map(|(e, n)| map[n].map(|m| (e, m))).collect();
        }
        // The nodes it reparented name nothing once the tree is compacted, or half changed.
        if out.as_ref().map_or(true, |r| r.remap.is_some()) {
            c.reparented.clear();
        }
        if let Ok(r) = out.as_mut()
            && let Some(canvas) = r.canvas
        {
            self.recolour_viewport(canvas, r);
        }
        if let Ok(r) = out.as_mut()
            && let Some(overflow) = r.overflow
        {
            self.viewport_scrolls(overflow, r);
        }
        // A pass that built many nodes left each its own style: shared as the compile shares them (a pass of a few, a
        // hover's, is left as it is: scanning the tree would cost it more than its copies).
        if out.as_ref().is_ok_and(|r| r.count >= INTERN_AFTER) {
            self.tree.intern_unshared();
        }
        out
    }

    /// Whether elements were built without a picture of theirs, which is to come (`pictures_come`).
    pub fn awaits_pictures(&self) -> bool {
        self.compilation.as_ref().is_some_and(|c| !c.coming.is_empty() || !c.coming_struts.is_empty())
    }

    /// What `restructure` is to build again now that pictures the page was built without have come: the elements that
    /// asked for an address `come` holds of. (One with no node any more asks again when it is built.)
    pub fn pictures_come(&mut self, come: &dyn Fn(&str) -> bool) -> DomChanges {
        let mut changes = DomChanges::default();
        let Some(c) = self.compilation.as_deref_mut() else { return changes };
        c.parts_asked.get_mut().clear();
        let Compilation { coming, coming_struts, node_of, element_of, computed, .. } = c;
        coming.retain(|e, _| node_of.contains_key(e));
        coming_struts.retain(|e, _| node_of.contains_key(e));
        let mut known: HashMap<&str, bool> = HashMap::new();
        let whole = coming.iter().map(|(e, addresses)| (e, addresses, false));
        let struts = coming_struts.iter().map(|(e, (addresses, _))| (e, addresses, true));
        for (&e, addresses, strut) in whole.chain(struts) {
            if !addresses.iter().any(|a| *known.entry(a.as_str()).or_insert_with(|| come(a))) || changes.attributes.contains(&e) {
                continue;
            }
            // (A box of its own that is no element's may have its strut too: built again with it, as is one whose values
            // are not kept, and one that waits for something else as well, a text of its own in the same font.)
            let alone = strut
                && !coming.contains_key(&e)
                && computed.contains_key(&e)
                && self.tree[node_of.of(e)].children.iter().all(|n| element_of.contains_key(n));
            if alone {
                changes.struts.push(e);
            } else {
                changes.attributes.insert(e);
                changes.note_previous(e, PICTURE, None);
            }
        }
        changes
    }

    /// Whether a picture has come (`come` holds of its address) for an element built without it that `is` holds of, by its
    /// node: what `pictures_come` would build again, nothing changed.
    pub fn picture_came_for(&self, come: &dyn Fn(&str) -> bool, is: &mut dyn FnMut(usize) -> bool) -> bool {
        let Some(c) = self.compilation.as_deref() else { return false };
        let mut known: HashMap<&str, bool> = HashMap::new();
        c.coming.iter().any(|(e, addresses)| {
            c.node_of.get(e).is_some_and(|n| addresses.iter().any(|a| *known.entry(a.as_str()).or_insert_with(|| come(a))) && is(n))
        })
    }

    /// Whether a style sheet a script added is to come, the page made without it: the one at `address`, or any.
    pub fn awaits_sheet(&self, address: Option<&str>) -> bool {
        self.compilation.as_ref().is_some_and(|c| c.coming_sheets.iter().any(|a| address.is_none_or(|b| a == b)))
    }

    /// Whether a sheet the page was made without has come (`come` holds of its address): the sheets are to be read again.
    pub fn sheet_come(&self, come: &dyn Fn(&str) -> bool) -> bool {
        self.compilation.as_ref().is_some_and(|c| c.coming_sheets.iter().any(|a| come(a)))
    }

    /// What a restyle changed, with the viewport's node when it took its overflow or its colour again
    /// (`Compilation::take_viewport_again`).
    pub(super) fn viewport_restyled(&mut self, count: usize, patched: HashSet<NodeId>) -> (usize, HashSet<NodeId>) {
        let (overflow, canvas) = self.compilation.as_mut().map(|c| std::mem::take(&mut c.viewport_taken)).unwrap_or_default();
        let mut r = Restructured { count, patched, ..Restructured::default() };
        if let Some(canvas) = canvas {
            self.recolour_viewport(canvas, &mut r);
        }
        if let Some(overflow) = overflow {
            self.viewport_scrolls(overflow, &mut r);
        }
        (r.count, r.patched)
    }

    /// The canvas a change took again (`Restructured::canvas`): noted in the page's viewport, with the root element's
    /// colour scheme as the change left it, and the viewport's node (`site::viewport_root_in`'s, the root's parent in a
    /// host's page) painted as that function paints it (`CompiledViewport::shown_canvas`), patched.
    fn recolour_viewport(&mut self, canvas: u32, r: &mut Restructured) {
        let dark = self.compilation.as_ref().is_some_and(|c| c.root_dark);
        let Some(v) = self.viewport.as_mut() else { return };
        (v.canvas_rgba, v.dark) = (canvas, dark);
        let shown = v.shown_canvas();
        let top = self.root.and_then(|n| self.tree[n].parent).filter(|&p| self.tree[p].name.as_deref() == Some("#viewport"));
        if let Some(top) = top
            && self.tree[top].style.rgba != shown
        {
            self.tree[top].style.rgba = shown;
            r.patched.insert(top);
            r.count += 1;
        }
    }

    /// The viewport's overflow a change took again (`Restructured::overflow`): noted in the page's viewport, and its node
    /// patched, unless it never scrolls (`site::viewport_root_in`: an iframe with `scrolling=no`).
    fn viewport_scrolls(&mut self, overflow: UiOverflow, r: &mut Restructured) {
        let Some(v) = self.viewport.as_mut() else { return };
        v.overflow = overflow;
        let (overflow, never) = (v.shown_overflow(), v.no_scrolling);
        let top = self.root.and_then(|n| self.tree[n].parent).filter(|&p| self.tree[p].name.as_deref() == Some("#viewport"));
        if let Some(top) = top.filter(|&t| !never && self.tree[t].style.overflow != overflow) {
            self.tree[top].style.overflow = overflow;
            r.patched.insert(top);
            r.count += 1;
        }
    }

    /// Each element's node now (a page kept for its states: the compilation's map, kept current by `restructure`).
    pub fn element_nodes(&self) -> Option<&NumberOf<NodeId>> {
        self.compilation.as_ref().map(|c| &c.node_of)
    }

    /// Whether any of `elements` has a node in the page's tree (the compilation's map: a page kept for its states). The
    /// host frees only elements none of which is drawn.
    pub fn draws_any(&self, elements: &[ElementId]) -> bool {
        self.compilation.as_ref().is_some_and(|c| elements.iter().any(|e| c.node_of.contains_key(e)))
    }

    /// Forgets all the page knows of `elements`, which left its DOM for good: the host frees them and gives their ids to
    /// the elements its scripts make next. What `restructure` keeps of an element it takes out (its state rules, its
    /// media conditions, its place among the counters, what its math held…) would otherwise be read again as the new
    /// element's (a reused id is no new element to a map keyed by id), and stay as long as the page: the elements a
    /// script replaced again and again (VS Code's rows, Scalpel's tables each second) grew it without end.
    pub fn forget_elements(&mut self, elements: &[ElementId]) {
        for e in elements {
            self.built.remove(e);
        }
        if let Some(c) = self.compilation.as_mut() {
            c.forget_elements(elements);
        }
    }

    /// The page at rest: the room its lists keep for the next change given back (a hover's few nodes kept of the tree's),
    /// and of the cascades set aside the latest alone kept (each has a page's rules: the ones before it are those of the
    /// sheets a page added one after another while it loaded, which no change goes back to).
    pub fn rest(&mut self) {
        let (len, room) = (self.tree.nodes.len(), (self.tree.nodes.len() / 16).max(16));
        if self.tree.nodes.capacity() > len + 2 * room {
            self.tree.nodes.shrink_to(len + room);
        }
        self.built.shrink_to_fit();
        let Some(c) = self.compilation.as_mut() else { return };
        c.computed.shrink_to_fit();
        c.node_of.shrink_to_fit();
        c.element_of.shrink_to_fit();
        c.order_of.shrink_to_fit();
        c.counters_at.shrink_to_fit();
        c.counters_end.shrink_to_fit();
        let old = c.set_aside.len().saturating_sub(1);
        c.set_aside.drain(..old);
    }

    /// How many elements the page keeps something of (its maps keyed by element): the ones it draws or styles, and
    /// those taken out it was not told to forget (`forget_elements`). A measure, for tests and traces.
    pub fn remembered_elements(&self) -> usize {
        let mut all: HashSet<ElementId> = self.built.keys().collect();
        if let Some(c) = self.compilation.as_ref() {
            all.extend(c.node_of.keys());
            all.extend(c.computed.keys());
            all.extend(c.pseudo_of.keys());
            all.extend(&c.hidden_elements);
            all.extend(c.state_rules.keys());
            all.extend(c.conditions_of.keys());
            all.extend(c.counters_at.keys().map(|place| place / 2));
            all.extend(c.counters_end.keys());
            all.extend(&c.line_starts);
            all.extend(&c.rubies);
            all.extend(&c.first_lined);
            all.extend(&c.beside_of);
            all.extend(c.holders.keys());
            all.extend(c.coming.keys());
            all.extend(c.coming_struts.keys());
            all.extend(&c.waiting_images);
            all.extend(c.order_of.keys());
            all.extend(&c.viewport_elements);
            all.extend(c.built.keys());
            all.extend(c.math_built.keys());
            all.extend(c.math_metrics.keys());
            all.extend(c.math_widths.keys());
            all.extend(c.has_asked.keys());
        }
        all.len()
    }

    /// The element whose node `n` is now (None: no element's, or no compilation kept): `element_nodes` read backwards.
    pub fn element_of_node(&self, n: NodeId) -> Option<ElementId> {
        let c = self.compilation.as_ref()?;
        c.element_of.get(&n).filter(|e| c.node_of.get(e) == Some(n))
    }

    /// Whether the elements a large change of the DOM brings may be built a part at a time, the others held out of the
    /// page's copy of the DOM while the parts before them are laid out (the host's offscreen dormancy,
    /// `LiveStates::hold_back`): each part is then built as it is once all of it is there. Not with a rule reading what
    /// follows an element or is under it (`Cascade::reads_later_or_under`), nor a counter's value shown (a reversed
    /// list numbers its items by those after them).
    pub fn may_hold_back(&mut self) -> bool {
        let Some(c) = self.compilation.as_deref_mut() else { return false };
        c.has_asked.is_empty() && !c.counters_read && !c.cascade.reads_later_or_under()
    }

    /// Whether `element` (one with a node) may sleep (`ASLEEP`): its children taken out of the page's copy of the DOM
    /// change nothing anything else matches or numbers. Not with a `:has()` asked of the page (what it finds above
    /// them), nor a counter's value shown (the numbers after them), nor a rule naming `:empty` whose subject it may be.
    pub fn may_sleep(&mut self, element: ElementId) -> bool {
        let Some(c) = self.compilation.as_deref_mut() else { return false };
        if !c.has_asked.is_empty() || c.counters_read || !c.node_of.contains_key(&element) {
            return false;
        }
        let Some(e) = self.dom.nodes.get(element) else { return false };
        !c.cascade.changes_own_rules(&[(4, "empty".to_string())], e)
    }

    /// The kept nodes whose child list a restructure or a restyle made another since the last call
    /// (`Compilation::reparented`): what the host's places follow. Empty after a compaction, whose ids are others.
    pub fn take_reparented(&mut self) -> Vec<NodeId> {
        self.compilation.as_mut().map(|c| std::mem::take(&mut c.reparented)).unwrap_or_default()
    }
}

impl Compilation {
    /// `CompiledPage::forget_elements`: every map of the compilation keyed by element, and the states naming one.
    pub(super) fn forget_elements(&mut self, elements: &[ElementId]) {
        if elements.is_empty() {
            return;
        }
        let gone: HashSet<ElementId> = elements.iter().copied().collect();
        for &e in elements {
            if let Some(n) = self.node_of.remove(&e)
                && self.element_of.get(&n) == Some(e)
            {
                self.element_of.remove(&n);
            }
            self.computed.remove(&e);
            self.pictures_apart.remove(&e);
            self.forget_moments(e);
            self.own_fonts.remove(&e);
            self.pseudo_of.remove(&e);
            self.hidden_elements.remove(&e);
            self.state_rules.remove(&e);
            self.conditions_of.remove(&e);
            self.counters_at.remove(&noted_place(e, false));
            self.counters_at.remove(&noted_place(e, true));
            self.counters_end.remove(&e);
            self.line_starts.remove(&e);
            self.rubies.remove(&e);
            self.first_lined.remove(&e);
            self.beside_of.remove(&e);
            self.holders.remove(&e);
            self.coming.remove(&e);
            self.coming_struts.remove(&e);
            self.forget_image(e);
            self.order_of.remove(&e);
            self.viewport_elements.remove(&e);
            self.container_units.remove(&e);
            self.sibling_readers.remove(&e);
            self.measured.remove(&e);
            self.built.remove(&e);
            self.math_built.remove(&e);
            self.math_core.borrow_mut().remove(&e);
            self.math_space_like.borrow_mut().remove(&e);
            self.math_metrics.remove(&e);
            self.math_widths.remove(&e);
            self.release_assembly_glyphs(e);
            self.math_glyphs_kept.remove(&e);
            self.has_asked.remove(&e);
            self.has_answers.remove(&e);
            self.cascade.forget(e);
        }
        // An element whose math core a freed one was: found again when next asked.
        self.math_core.borrow_mut().retain(|_, core| core.is_none_or(|c| !gone.contains(&c)));
        // A freed element hovered, pressed or focused: in no state now (nor its focus visible).
        let (hovered, active, focused, visible) = self.page_state;
        let keep = |s: Option<ElementId>| s.filter(|e| !gone.contains(e));
        let focused = keep(focused);
        self.page_state = (keep(hovered), keep(active), focused, visible && focused.is_some());
        // Nor in the chains the states were on (`state_chains`): a reused id would otherwise be taken for an element
        // that was above the hovered one, and given its state when that one goes (`states_moved`).
        for chain in &mut self.state_chains {
            chain.above.retain(|e| !gone.contains(e));
            chain.controls.retain(|e| !gone.contains(e));
        }
        if self.root_element.is_some_and(|r| gone.contains(&r)) {
            self.root_element = None;
        }
        self.elements_by_id = None;
    }
}

/// The attribute an element of a page's copy of its DOM carries while it sleeps, its value the height of its border box
/// in CSS pixels: built as an empty box of that height, its children out of the copy. The host puts an element far from
/// the screen to sleep, and wakes it before it comes back (`LiveStates::sleep`): what is under it has no node, no values
/// kept, nothing in the host's page nor in the core's document. (A `data-` attribute: no rule a page has names it, and a
/// change of it restyles the element alone.)
pub const ASLEEP: &str = "data-lf-asleep";

/// The nodes a pass patches and adopts from which their styles are shared once it is done (`Tree::intern_unshared`).
const INTERN_AFTER: usize = 1024;

/// The room kept after a tree's nodes for a restyling pass's (a hover builds a few, dropped once it is patched): as many
/// as the tree has, from 16 up to 4,096 (`compile_dom`'s reserve; on Windows a block that large is committed whole).
pub(crate) fn pass_room(nodes: usize) -> usize {
    nodes.clamp(16, 4096)
}

/// How a changed element is built again (`Compilation::restructure`).
enum Rebuilt {
    /// Its attributes changed in ways the invalidation knows (what changed), alone or, when true, with its children.
    Attributes(Vec<(u8, String)>, bool),
    /// Its children alone changed, drawn: restyled with what is new under it (`reach_of_children`).
    Children,
    /// Drawn: from itself down.
    Top,
    /// Not drawn: as the children with no node of its nearest drawn element (this one).
    Undrawn(ElementId),
    /// In an inline svg (this one), which draws it, its attributes alone changed in ways the invalidation knows.
    InPicture(ElementId, Vec<(u8, String)>),
    /// Out of the document, or nothing of it or above it drawn.
    Nothing,
}

/// Elements built again that a change reaches (`Compilation::restructure`): their rules matched again.
fn add_reached(region: &mut HashSet<ElementId>, reached: &mut HashSet<ElementId>, elements: impl IntoIterator<Item = ElementId>) {
    for d in elements {
        region.insert(d);
        reached.insert(d);
    }
}

/// LF_TRACE_REGION: what a changed style sheet's rules reach (`Compilation::sheet_subjects`).
fn trace_sheet_reach(reach: &Invalidation, matched: usize, rules: usize, followed: usize) {
    let sample = |set: &crate::fast::HashSet<crate::selector::Name>| {
        let mut v: Vec<&str> = set.iter().map(|n| &**n).collect();
        v.sort();
        format!("{} {:?}", v.len(), v.iter().take(12).collect::<Vec<_>>())
    };
    eprintln!(
        "trace: sheet reach: {matched} elements matched, {followed} by {rules} rules followed; tags {}; classes {}; ids {}{}{}",
        sample(&reach.tags), sample(&reach.classes), sample(&reach.ids),
        if reach.root { "; :root" } else { "" },
        if reach.scoped.is_empty() { "" } else { "; some under a named ancestor only" }
    );
}
