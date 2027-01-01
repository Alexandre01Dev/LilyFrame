//! A static site's page compiled in the process by the Rust compiler (`lilyframe_compiler`), no .NET and no bundle
//! file: the page, its DOM for its scripts (each node an id, as the C# bundle writer numbers them), and the changes
//! scripts report applied to the compiler's DOM, which is compiled again (the C# host's `LilyFrameScripts` rule).

use std::collections::{HashMap, HashSet};

use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges, UsedBox};
use lilyframe_compiler::html::{Dom, Element, ElementId, DOCUMENT, VIEW_TRANSITION_TREE};
use lilyframe_compiler::node::{NodeId, Tree};
use lilyframe_compiler::record::{node_records, record};
use lilyframe_compiler::site::{AskedAs, asking, decode_text, desktop_options, page_options, platform_faces, site_options, viewport_root_in};

use crate::bundle::Bundle;
use crate::json::{self, Json};
use crate::record::{Node, NodeKind, Record};

/// A compiled page's states (`:hover`, `:active`, `:focus`, media queries, viewport units): its compilation, which
/// restyles its nodes (the C# `LilyPageStates`), and each node's place in the page. A restyle that gives an element
/// other boxes adds the new ones and takes the old ones out (`CompiledPage::set_restructures`, the C# host's restyle
/// exact): the page in that state or at that width is the one compiled there.
pub struct LiveStates {
    page: CompiledPage,
    /// The document's geometry its containers were last measured in (`View::lay_out`).
    containers_at: Option<u64>,
    /// Until the first change a prepared static page only needs its DOM,
    /// element places and the inputs for rebuilding the live compilation.
    deferred: Option<Box<Deferred>>,
    /// Each node of the page by its place, and back.
    at: Placement,
    /// The compilation of the site's DOM the page's copy of it (`page.dom`) follows (`Touched::epoch`).
    epoch: u64,
    /// Whether the places are walked again whole at every change (`LF_LIVE_WHOLE`, or a test's `walk_whole`) rather
    /// than followed from the nodes whose children changed (`spliced`).
    whole: bool,
    /// How the last change's places were found (`LF_TRACE_LIVE`).
    how: &'static str,
    /// The nodes the last change in place gave another transformation or group opacity alone (`Restructured::light`).
    light: HashSet<NodeId>,
    /// The elements asleep (`sleep`), each with its children as they were in the page's copy of the DOM, out of it while
    /// it sleeps, and the width and height it was laid out at.
    asleep: HashMap<ElementId, (Vec<(ElementId, std::sync::Arc<lilyframe_compiler::html::Element>)>, f64, f64)>,
    /// The elements a large change brought held out of the page's copy of the DOM until the parts before them are
    /// laid out (`hold_back`, `release_held`), by their parents there, in document order.
    held: std::collections::VecDeque<Held>,
    /// The parents of the elements held and the elements above them: none of them may sleep while they are held (put
    /// back, they would go under an element asleep).
    held_above: HashSet<ElementId>,
    /// How many new elements a change brings, at least, for some to be held, and how many go in a part (`hold_back`):
    /// `HOLD_MIN` and `HOLD_PART` when far elements sleep (None), another pair in a test.
    hold: Option<(usize, usize)>,
}

struct Deferred {
    options: CompileOptions,
    canvas: u32,
    archive: crate::prepared::Cache,
    elements: Vec<(ElementId, usize)>,
    /// The screen's density it was compiled for; None when nothing of it depends on one.
    ratio: Option<f64>,
}

/// How many new elements a change brings, at least, for all but its first `HOLD_PART` to be held out of the page's
/// copy of the DOM while the parts before them are laid out and put to sleep (`LiveStates::hold_back`); how many go in
/// at each part after (`LiveStates::release_held`).
const HOLD_MIN: usize = 16_384;
pub(crate) const HOLD_PART: usize = 8_192;

/// Elements held out of the page's copy of the DOM (`LiveStates::hold_back`): their parent, its children as the site
/// has them, and those of them held, in order, each with the element `Nodes::detach` took out of the copy.
struct Held {
    parent: ElementId,
    children: Vec<ElementId>,
    held: std::collections::VecDeque<(ElementId, std::sync::Arc<Element>)>,
}

/// `children` but for those `held` (a part of them, in the same order).
fn without_held(children: &[ElementId], held: &std::collections::VecDeque<(ElementId, std::sync::Arc<Element>)>) -> Vec<ElementId> {
    let mut next = held.iter().map(|h| h.0).peekable();
    let mut out = Vec::with_capacity(children.len().saturating_sub(held.len()));
    for &c in children {
        if next.peek() == Some(&c) {
            next.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// The elements of a site's DOM its scripts' records changed since the page's states last took them
/// (`LiveSite::take_touched`), and the compilation of that DOM they are of: what the states need to bring their copy of
/// the DOM up to date without copying it whole.
#[derive(Debug, Default)]
pub struct Touched {
    pub epoch: u64,
    pub elements: Vec<ElementId>,
}

impl std::fmt::Debug for LiveStates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LiveStates({} nodes)", self.at.nodes.len())
    }
}

/// What a restyle did to a page compiled in the process: the records of the nodes it patched in place, by their place;
/// or, when it added or took out boxes, the page's new tree (`View::rebase` shows it, as for its scripts' changes).
#[derive(Debug)]
pub enum Restyled {
    /// The patched nodes, (place, node); `LiveStates::record_of` makes each one's record.
    Records(Vec<(usize, NodeId)>),
    Tree(TreeChange),
    /// Not shown: it gives an element past the core's depth what flattening would lose (the audit's counter-check of
    /// 2026-11-25, M-1); the page is then shown no more (`Page::refusal`).
    Refused(String),
}

/// What compiling scripts' DOM changes into a live page did: either kept every node in place (returning only the
/// records of the nodes whose content changed), or restructured the tree (`TreeChange`).
#[derive(Debug)]
pub enum DomRestructured {
    /// As `Restyled::Records`: (place, node), each record made by `LiveStates::record_of`.
    InPlace(Vec<(usize, NodeId)>),
    Tree(TreeChange),
}

/// What a script's animation changes of a node (`LiveStates::light_of`).
pub(crate) struct LightChange<'a> {
    /// As its style holds it (`style::Style::transform`).
    pub transform: [f64; 10],
    pub source: Option<&'a lilyframe_compiler::compiler::transform::TransformSource>,
    pub group_opacity: Option<f64>,
    /// Where its picture is drawn from.
    pub picture: Option<&'a str>,
}

/// Why a page whose tree changed cannot be shown in place, which compiling it again says better.
const FLATTENED: &str = "the page nests deeper than the core lays out under an element whose effect flattening would lose";
const MOVED: &str = "a node kept under another parent, or before a sibling it was after";

/// Whether `LF_LIVE_WHOLE` is set: a live page's places walked again whole at each change (what they were before they
/// followed the changed nodes alone), to compare.
fn whole_by_default() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LF_LIVE_WHOLE").is_some())
}

/// Whether `LF_VERIFY_SPLICE` is set: each change's places followed from its changed nodes checked against the same
/// places walked whole (and the walked ones taken, and said, when they differ).
fn verify_splice() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LF_VERIFY_SPLICE").is_some())
}

impl LiveStates {
    /// Small DOM patches stay off the compiler's bulk interning path. Coalesce
    /// their duplicate styles during idle trim, keeping the tree's spare nodes.
    pub(crate) fn trim_styles(&mut self) {
        // Bound synchronous work on the input thread. Large inserts already
        // run this pass in Compilation::restructure.
        if self.deferred.is_none() && self.page.tree.nodes.len() <= 4096 {
            self.page.tree.intern_unshared();
        }
        self.page.rest();
    }

    /// The states of a page compiled in the process, its nodes by their place (`order`, pre-order from the viewport's
    /// node): restyles restructure its tree.
    pub fn new(page: CompiledPage, order: Vec<NodeId>, epoch: u64) -> LiveStates {
        let (at, _) = Placement::of(&page.tree, order);
        LiveStates::placed(page, at, epoch)
    }

    fn placed(mut page: CompiledPage, at: Placement, epoch: u64) -> LiveStates {
        page.set_restructures(true);
        // Its host runs the transitions of visibility: a change holds what is drawn while one runs.
        page.set_holds_visibility(true);
        LiveStates {
            page,
            containers_at: None,
            deferred: None,
            at,
            epoch,
            whole: whole_by_default(),
            how: "",
            light: HashSet::new(),
            asleep: HashMap::new(),
            held: Default::default(),
            held_above: HashSet::new(),
            hold: None,
        }
    }

    /// Materialise the original state before applying the first change. The
    /// old places may be used for patches only if all original records agree.
    fn resume(&mut self) -> Result<(), &'static str> {
        let Some(pending) = &self.deferred else { return Ok(()) };
        let mut page = crate::prepared::during_open(Some(pending.archive.clone()), || {
            compile_dom(self.page.dom.clone(), pending.options.clone())
        });
        let mismatch = "prepared page differs from its live compilation";
        let root = viewport_root_in(&mut page, pending.canvas, false).ok_or(mismatch)?;
        let bytes = pending.archive.load(crate::prepared::Part::Page, &[]).ok_or(mismatch)?;
        if !page.has_states() || prepared_nodes(&bytes).is_none_or(|b| b.nodes != node_records(&page.tree, root)) {
            return Err(mismatch);
        }
        let (at, refusal) = Placement::of(&page.tree, page.tree.placed(root));
        if refusal.is_some() || pending.elements.len() != page.built.len()
            || pending.elements.iter().any(|&(e, p)| page.built.get(&e).and_then(|node| at.place(node)) != Some(p))
        {
            return Err(mismatch);
        }
        let whole = self.whole;
        (page.elements, page.unsupported, page.warnings, page.not_drawn) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        page.built = Default::default();
        *self = Self::placed(page, at, self.epoch);
        self.whole = whole;
        Ok(())
    }

    /// The places walked again whole at every change from now on (`LF_LIVE_WHOLE`): what a test compares the places
    /// followed from the changed nodes with.
    pub fn walk_whole(&mut self, whole: bool) {
        self.whole = whole;
    }

    /// What a restyle did (`restructured`: the compilation's count of restructurings before it): the records of the
    /// nodes it patched, or the tree it made when it added or took out boxes.
    fn restyled(&mut self, restructured: u32, patched: HashSet<NodeId>) -> Restyled {
        // With what flattening puts beside a patched node past the core's depth (a state hiding it hides them).
        let (patched, refused) = lilyframe_compiler::record::with_flattened(&self.page.tree, &patched);
        if let Some(why) = refused {
            return Restyled::Refused(why);
        }
        if self.page.restructured() == restructured {
            self.page.take_reparented();
            return Restyled::Records(self.records(patched));
        }
        match self.retree(None, &patched) {
            Ok(change) => Restyled::Tree(change),
            Err(why) => Restyled::Refused(why.to_string()),
        }
    }

    /// The nodes a change patched, by their place; their records are made one at a time as the page takes them
    /// (`record_of`), not all held at once (a restyle of a large page made tens of MB of them).
    fn records(&self, patched: HashSet<NodeId>) -> Vec<(usize, NodeId)> {
        let mut out: Vec<(usize, NodeId)> = patched.iter().filter_map(|&n| self.at.place(n).map(|i| (i, n))).collect();
        out.sort_unstable_by_key(|e| e.0);
        out
    }

    /// A node's record as the page is now (`Restyled::Records`, `DomRestructured::InPlace` name the nodes).
    pub fn record_of(&self, node: NodeId) -> Vec<u8> {
        record(&self.page.tree, node, &self.at.places)
    }

    /// The transformation, its functions, the group opacity and the picture's address of a node the last change gave these alone; None for any
    /// other. (Its record says the same, and all the rest, which did not change: made and read, it was half of what an
    /// animated box cost.)
    pub(crate) fn light_of(&self, node: NodeId) -> Option<LightChange<'_>> {
        self.light.contains(&node).then(|| {
            let n = &self.page.tree[node];
            let t = &n.style.transform;
            LightChange { transform: [t.a, t.b, t.c, t.d, t.e, t.f, t.ew, t.fw, t.eh, t.fh], source: n.transform_source.as_deref(), group_opacity: n.group_opacity, picture: n.image.as_deref().map(|i| i.address.as_str()) }
        })
    }

    /// What the last change gave so is on the page: the next names its own.
    pub(crate) fn light_shown(&mut self) {
        self.light.clear();
    }

    /// The page restyled for these states (nodes by their place: the one under the pointer, the pressed one, the
    /// focused one and whether the keyboard focused it); the records of the nodes that changed.
    pub fn apply(&mut self, hover: Option<usize>, active: Option<usize>, focus: Option<(usize, bool)>) -> Restyled {
        self.apply_drawn(hover, active, focus, [None; 2])
    }

    /// As `apply`, where what is hovered or pressed is an element an inline svg draws (`drawn`).
    pub fn apply_drawn(&mut self, hover: Option<usize>, active: Option<usize>, focus: Option<(usize, bool)>, drawn: [Option<ElementId>; 2]) -> Restyled {
        if self.deferred.is_some() && focus.is_none() {
            // No author state selectors or interactive elements. The UA
            // focus-visible rule still applies if the host requests focus.
            return Restyled::Records(Vec::new());
        }
        if self.resume().is_err() {
            return Restyled::Tree(TreeChange::default());
        }
        let node = |i: Option<usize>| i.and_then(|i| self.at.nodes.get(i).copied());
        let (hovered, pressed, focused) = (node(hover), node(active), node(focus.map(|f| f.0)));
        let before = self.page.restructured();
        let (_, patched) = self.page.apply_states_drawn(hovered, pressed, focused, focus.is_some_and(|f| f.1), drawn);
        self.restyled(before, patched)
    }

    /// The elements the picture of the inline svg at a place draws (`CompiledPage::drawn_in_svg`).
    pub fn drawn_in_svg(&mut self, node: usize) -> Vec<ElementId> {
        if self.resume().is_err() {
            return Vec::new();
        }
        self.at.nodes.get(node).copied().map_or_else(Vec::new, |id| self.page.drawn_in_svg(id))
    }

    /// The cursor over an element an inline svg draws (`CompiledPage::cursor_in_svg`).
    pub fn cursor_in_svg(&mut self, element: ElementId) -> u8 {
        if self.resume().is_err() { 0 } else { self.page.cursor_in_svg(element) }
    }

    /// Why the page is refused: a restyle, or a compilation of its scripts' changes, went past the selectors' matching
    /// budget (`CompiledPage::refused`; its window is the site's, `LiveSite`). Nothing of it is drawn after.
    pub fn refused(&self) -> Option<String> {
        self.page.refused()
    }

    /// The boxes states and resizes should have added or removed, which are not (they restyle boxes in place).
    pub fn unapplied(&self) -> u32 {
        self.page.unapplied()
    }

    /// The page for another colour scheme; the records of the nodes that changed.
    pub fn set_dark(&mut self, dark: bool) -> Restyled {
        if self.deferred.as_ref().is_some_and(|p| p.options.color_scheme_dark == Some(dark)) {
            return Restyled::Records(Vec::new());
        }
        if self.resume().is_err() {
            return Restyled::Tree(TreeChange::default());
        }
        let before = self.page.restructured();
        let (_, patched) = self.page.set_dark(dark);
        self.restyled(before, patched)
    }

    /// The page for a screen of another density (`set_screen_scale`); the records of the nodes that changed.
    pub fn set_pixel_ratio(&mut self, ratio: f64) -> Restyled {
        if self.deferred.as_ref().is_some_and(|p| p.ratio.unwrap_or(lilyframe_compiler::device::get().pixel_ratio) == ratio) || self.resume().is_err() {
            return Restyled::Records(Vec::new());
        }
        let before = self.page.restructured();
        let (_, patched) = self.page.set_pixel_ratio(ratio);
        self.restyled(before, patched)
    }

    /// The page for a user who asked for less motion, or no longer does; the records of the nodes that changed.
    pub fn set_less_motion(&mut self, less: bool) -> Restyled {
        if self.resume().is_err() {
            return Restyled::Records(Vec::new());
        }
        let before = self.page.restructured();
        let (_, patched) = self.page.set_less_motion(less);
        self.restyled(before, patched)
    }

    pub fn window_border(&self) -> lilyframe_compiler::compiler::WindowBorder {
        self.page.window_border()
    }

    /// An element's visibility (`node`, its node's place) drawn as `drawn`, or as it computes it (None): a transition's
    /// or an animation's of this moment (`CompiledPage::animate_visibility`); the records of the nodes that changed.
    pub fn animate_visibility(&mut self, node: usize, drawn: Option<u8>, animation: bool) -> Restyled {
        if self.resume().is_err() {
            return Restyled::Tree(TreeChange::default());
        }
        let Some(&id) = self.at.nodes.get(node) else { return Restyled::Records(Vec::new()) };
        let before = self.page.restructured();
        let (_, patched) = self.page.animate_visibility(id, drawn, animation);
        self.restyled(before, patched)
    }

    /// The declarations the host's animations give elements now (`CompiledPage::animate_declarations`), and those their
    /// transitions do, over all of their own.
    pub fn animate_declarations(&mut self, moments: Vec<Moment>) -> Restyled {
        if self.resume().is_err() {
            return Restyled::Tree(TreeChange::default());
        }
        let of = |m: Moment| Some(lilyframe_compiler::compiler::Moment { node: *self.at.nodes.get(m.node)?, animations: m.animations, transitions: m.transitions });
        let moments: Vec<_> = moments.into_iter().filter_map(of).collect();
        let before = self.page.restructured();
        let (_, patched) = self.page.animate_declarations(moments);
        self.restyled(before, patched)
    }

    /// What the page's changes gave the properties a transition moves by declarations
    /// (`CompiledPage::take_changes`): by node (its place), the property, its value before and after.
    pub fn take_changes(&mut self) -> Vec<(usize, String, String, String)> {
        let taken = self.page.take_changes();
        taken.into_iter().filter_map(|c| Some((self.at.place(c.node)?, c.property, c.before, c.after))).collect()
    }

    /// The transitions of an element an inline svg draws (`CompiledPage::transitions_in_svg`).
    pub fn transitions_in_svg(&self, element: ElementId) -> Option<Vec<lilyframe_compiler::motion::TransitionSpec>> {
        self.page.transitions_in_svg(element)
    }

    /// A script's keyframes compiled for an element (`node`, its node's place) as its `@keyframes` would be
    /// (`CompiledPage::script_effect`).
    pub fn script_effect(
        &mut self,
        node: usize,
        keyframes: &[lilyframe_compiler::motion::ScriptKeyframe],
        timing: &lilyframe_compiler::motion::ScriptTiming,
    ) -> Result<lilyframe_compiler::motion::ScriptEffect, String> {
        self.resume()?;
        let Some(&id) = self.at.nodes.get(node) else { return Err("no element there".into()) };
        self.page.script_effect(id, keyframes, timing)
    }

    /// The page for a window of this size; the records of the nodes that changed.
    pub fn resize(&mut self, width: f64, height: f64) -> Restyled {
        if self.deferred.as_ref().is_some_and(|p| (p.options.viewport_width, p.options.viewport_height) == (width, height)) {
            return Restyled::Records(Vec::new());
        }
        if self.resume().is_err() {
            return Restyled::Tree(TreeChange::default());
        }
        let before = self.page.restructured();
        let (_, patched) = self.page.resize(width, height);
        self.restyled(before, patched)
    }

    /// Whether something of the page asks the size of a query container (`CompiledPage::holds_containers`).
    pub fn holds_containers(&self) -> bool {
        self.page.holds_containers()
    }

    /// Whether its containers are to be measured in the document's geometry as it is now: not once they were
    /// (`containers_measured`), until boxes move.
    pub fn containers_unmeasured(&self, geometry: u64) -> bool {
        self.holds_containers() && self.containers_at != Some(geometry)
    }

    pub fn containers_measured(&mut self, geometry: u64) {
        self.containers_at = Some(geometry);
    }

    /// The page's query containers: each one's place and node.
    pub fn containers(&self) -> Vec<(usize, NodeId)> {
        self.page.containers().into_iter().filter_map(|n| self.at.place(n).map(|p| (p, n))).collect()
    }

    /// The sizes they were laid out at (`CompiledPage::measure_containers`).
    pub fn measure_containers(&mut self, sizes: &[(NodeId, f64, f64)], round: u8) -> [bool; 2] {
        self.page.measure_containers(sizes, round)
    }

    /// What they hold styled for those sizes (`CompiledPage::restyle_contained`); the records of the nodes that changed.
    pub fn restyle_contained(&mut self, first: bool) -> Restyled {
        let before = self.page.restructured();
        let (_, patched) = self.page.restyle_contained(first);
        self.restyled(before, patched)
    }

    /// Whether the page's copy of its DOM has all of it: no part asleep, held out or still to be compiled.
    pub(crate) fn holds_all(&self) -> bool {
        self.deferred.is_none() && self.asleep.is_empty() && self.held.is_empty()
    }

    /// The element drawn at a node of the page (its place), or the nearest around it: a text's, a pseudo-element's.
    pub(crate) fn element_at(&self, place: usize) -> Option<ElementId> {
        let node = *self.at.nodes.get(place)?;
        std::iter::successors(Some(node), |&n| self.page.tree[n].parent).find_map(|n| self.page.element_of_node(n))
    }

    /// A checkbox ticked or a radio button chosen by the user of a page without scripts, in the page's own DOM: each
    /// control whose tick changed, and what that did in the page's places as `restructure_dom` says it (Err: the page must
    /// be compiled again). None: nothing changes.
    #[allow(clippy::type_complexity)]
    pub(crate) fn tick(&mut self, control: ElementId) -> Option<(Vec<(ElementId, bool)>, Result<DomRestructured, &'static str>)> {
        use lilyframe_compiler::selector::STATES;
        self.resume().ok()?;
        let changed = lilyframe_compiler::press::ticked(&self.page.dom, control);
        if changed.is_empty() {
            return None;
        }
        let mut changes = DomChanges::default();
        for &(e, on) in &changed {
            changes.attributes.insert(e);
            changes.note_previous(e, "checked", self.page.dom[e].attr("checked"));
            crate::ticks::set_tick(&mut self.page.dom[e], on);
        }
        // (`:user-valid`, `:user-invalid`.)
        if !self.page.dom[control].has_attr(STATES) {
            changes.note_previous(control, STATES, None);
            self.page.dom[control].set_attr(STATES, "user".to_owned());
        }
        let shown = self.page.restructure(&changes).and_then(|r| {
            if self.patches_in_place(&r) { self.patched_in_place(&r) } else { self.retree(r.remap.as_deref(), &r.patched).map(DomRestructured::Tree) }
        });
        Some((changed, shown))
    }

    /// The page after its scripts changed its DOM (`dom`, the site's as it is now; `touched`, the elements the records
    /// changed; `changes`, what changed): its copy of the DOM brought up to date, the changes compiled into its tree in
    /// place (`CompiledPage::restructure`), and what that did in the page's places. Err (why) when it cannot be done in
    /// place: the page must then be compiled again. `LF_TRACE_LIVE` says how long each part took.
    pub fn restructure(&mut self, dom: &Dom, touched: &Touched, changes: &DomChanges) -> Result<TreeChange, &'static str> {
        self.resume()?;
        let t0 = std::time::Instant::now();
        let unheld = self.unhold_all();
        let (copied, woken) = self.follow(dom, touched);
        let t1 = std::time::Instant::now();
        let r = self.page.restructure(&with_unheld(with_woken(changes, &woken), &unheld))?;
        let t2 = std::time::Instant::now();
        let out = self.retree(r.remap.as_deref(), &r.patched);
        self.trace(dom, copied, t0, t1, t2);
        out
    }

    /// As `restructure`, returning `DomRestructured::InPlace` when the tree's topology and element places stayed
    /// identical (avoiding a full-page `retree` and `View::rebase`).
    pub fn restructure_dom(&mut self, dom: &Dom, touched: &Touched, changes: &DomChanges) -> Result<DomRestructured, &'static str> {
        self.resume()?;
        let t0 = std::time::Instant::now();
        let unheld = self.unhold_all();
        let kept = self.page.dom.nodes.len();
        let (copied, woken) = self.follow(dom, touched);
        if copied.is_some() {
            self.hold_back(kept);
        }
        let t1 = std::time::Instant::now();
        let r = self.page.restructure(&with_unheld(with_woken(changes, &woken), &unheld))?;
        let t2 = std::time::Instant::now();
        // (Not a style sheet's change, measured on 300 boxes a rule reaches: placing the page again costs nothing beside
        // computing them again.)
        let out = if !changes.sheets && self.patches_in_place(&r) {
            self.patched_in_place(&r)
        } else {
            self.retree(r.remap.as_deref(), &r.patched).map(DomRestructured::Tree)
        };
        self.trace(dom, copied, t0, t1, t2);
        out
    }

    /// `LF_TRACE_LIVE`: how long bringing the DOM up to date, compiling the change and placing its nodes took.
    fn trace(&self, dom: &Dom, copied: Option<usize>, t0: std::time::Instant, t1: std::time::Instant, t2: std::time::Instant) {
        if crate::trace::live() {
            let copied = copied.map_or("whole".to_string(), |n| format!("{n} elements"));
            eprintln!(
                "trace: live: DOM ({} elements) brought up to date in {:.2} ms ({copied}), restructured in {:.2} ms, places in {:.2} ms ({}); the tree's arena {} nodes of {}",
                dom.nodes.len(),
                (t1 - t0).as_secs_f64() * 1000.0,
                (t2 - t1).as_secs_f64() * 1000.0,
                t2.elapsed().as_secs_f64() * 1000.0,
                self.how,
                self.page.tree.nodes.len(),
                self.page.tree.nodes.capacity()
            );
        }
    }

    /// The page's copy of the site's DOM made `dom`: the elements the records touched copied again and the new ones
    /// added (how many were copied); copied whole (None) when the copy is of another compilation's DOM (the page was
    /// compiled again since, and this one kept) or longer than it. `LF_VERIFY_LIVE_DOM` checks the copy against the DOM
    /// (and copies it whole when they differ).
    ///
    /// The elements asleep that the records changed, or under which they changed something, are woken first (their
    /// children back in the copy), and all of them when the copy is made whole: returned with the height each slept at,
    /// for the change to build them again (`with_woken`). Those the records touched and left as they were sleep on
    /// (`asleep_changed`).
    fn follow(&mut self, dom: &Dom, touched: &Touched) -> (Option<usize>, Vec<(ElementId, Option<String>)>) {
        let whole = touched.epoch != self.epoch || self.page.dom.nodes.len() > dom.nodes.len();
        let woken = if whole { self.asleep.keys().copied().collect() } else { self.asleep_changed(dom, &touched.elements) };
        let woken: Vec<(ElementId, Option<String>)> = woken.into_iter().map(|e| (e, self.wake_in_copy(e))).collect();
        let copy = &mut self.page.dom;
        if whole {
            *copy = dom.clone();
            self.epoch = touched.epoch;
            return (None, woken);
        }
        let kept = copy.nodes.len();
        let mut copied = 0;
        // (Shared with the site's DOM, not copied: the copy holds the site's elements until one changes in either.)
        for &e in &touched.elements {
            if e >= kept {
                continue;
            }
            // An element still asleep, and a child of one out of the copy, as the batch left them (`asleep_changed`):
            // kept as the copy has them, the child held as the site's now (the one put back when its parent wakes).
            if self.asleep.contains_key(&e) {
                continue;
            }
            if copy.nodes.is_detached(e) {
                if let Some(p) = dom.nodes.get(e).and_then(|x| x.parent)
                    && let Some((held, _, _)) = self.asleep.get_mut(&p)
                    && let Some(h) = held.iter_mut().find(|h| h.0 == e)
                    && let Some(now) = dom.nodes.shared(e)
                {
                    h.1 = now;
                }
                continue;
            }
            copy.nodes.share(e, &dom.nodes);
            copied += 1;
        }
        copy.nodes.share_from(&dom.nodes, kept);
        // A woken element as the site has it, its children under it (the copy's own was made when it fell asleep).
        for &(e, _) in &woken {
            if e < copy.nodes.len() {
                copy.nodes.share(e, &dom.nodes);
            }
        }
        if self.asleep.is_empty() && std::env::var_os("LF_VERIFY_LIVE_DOM").is_some() {
            if let Some(e) = first_difference(copy, dom) {
                eprintln!("verify: the page's copy of the DOM differs from the site's at element {e} ({}): copied whole", dom.nodes.get(e).map_or("", |x| x.tag.as_str()));
                *copy = dom.clone();
                return (None, woken);
            }
        }
        (Some(copied + dom.nodes.len() - kept), woken)
    }

    /// The elements asleep at or above `elements` in the site's DOM (`dom`) under which one of them is not as the copy
    /// knows it: touched and left as it was, it lets it sleep on. A page that builds its 3,000 rows again at each hover
    /// has each of them put back as it was (`LiveSite::reconcile`), touched: every row asleep woke, the whole page
    /// built again and put to sleep again, 3 to 4.6 s a hover.
    fn asleep_changed(&self, dom: &Dom, elements: &[ElementId]) -> Vec<ElementId> {
        let mut found = HashSet::new();
        if self.asleep.is_empty() {
            return Vec::new();
        }
        for &t in elements {
            let mut e = Some(t);
            while let Some(x) = e {
                if self.asleep.contains_key(&x) {
                    if !found.contains(&x) && self.changed_under(dom, x, t) {
                        found.insert(x);
                    }
                    break;
                }
                e = dom.nodes.get(x).and_then(|n| n.parent);
            }
        }
        found.into_iter().collect()
    }

    /// Whether the site's element `t`, `x` asleep or under it, is not as the copy knows it: `x` itself but for the
    /// attribute its sleep set and its children, which are those it fell asleep with; a child of it taken out of the
    /// copy as it was held; one under those as the copy has it.
    fn changed_under(&self, dom: &Dom, x: ElementId, t: ElementId) -> bool {
        let Some(now) = dom.nodes.get(t) else { return true };
        let Some((held, _, _)) = self.asleep.get(&x) else { return true };
        let copy = &self.page.dom.nodes;
        if t == x {
            let Some(was) = copy.get(t) else { return true };
            let asleep = lilyframe_compiler::compiler::ASLEEP;
            return now.tag != was.tag
                || now.local != was.local
                || now.namespace != was.namespace
                || now.text != was.text
                || now.parent != was.parent
                || !now.attributes.iter().filter(|a| a.0 != asleep).eq(was.attributes.iter().filter(|a| a.0 != asleep))
                || now.children.len() != held.len()
                || now.children.iter().zip(held).any(|(&c, h)| c != h.0);
        }
        if copy.is_detached(t) {
            return held.iter().find(|h| h.0 == t).is_none_or(|h| *h.1 != *now);
        }
        copy.get(t).is_none_or(|was| was != now)
    }

    /// An element asleep woken in the page's copy of the DOM: its children back under it, its attribute taken off; the
    /// height it slept at (its attribute's value).
    fn wake_in_copy(&mut self, e: ElementId) -> Option<String> {
        let (held, _, _) = self.asleep.remove(&e)?;
        let copy = &mut self.page.dom;
        // (Each child put back as it was taken out, shared with the site's DOM, unless the site's was copied in since.)
        let mut children = Vec::with_capacity(held.len());
        for (c, element) in held {
            copy.nodes.attach(c, element);
            children.push(c);
        }
        let node = copy.nodes.get_mut(e)?;
        let height = node.attr(lilyframe_compiler::compiler::ASLEEP).map(str::to_string);
        node.remove_attr(lilyframe_compiler::compiler::ASLEEP);
        node.children = children;
        height
    }

    /// How many elements sleep (`sleep`).
    pub fn asleep_count(&self) -> usize {
        self.asleep.len()
    }

    /// The elements asleep: each one's place (None: none, out of the page), and the width and height it slept at.
    pub fn asleep_places(&self) -> Vec<(Option<usize>, ElementId, f64, f64)> {
        let nodes = self.page.element_nodes();
        self.asleep
            .iter()
            .map(|(&e, &(_, width, height))| (nodes.and_then(|m| m.get(&e)).and_then(|n| self.at.place(n)), e, width, height))
            .collect()
    }

    /// The element whose node is at `place`, if one made it and it may sleep (`CompiledPage::may_sleep`).
    pub fn sleeper_at(&mut self, place: usize) -> Option<ElementId> {
        let n = *self.at.nodes.get(place)?;
        let e = self.page.element_of_node(n)?;
        (!self.asleep.contains_key(&e) && !self.held_above.contains(&e) && self.page.may_sleep(e)).then_some(e)
    }

    /// Puts elements to sleep (`ASLEEP`), each with the height of its border box as laid out: its children out of the
    /// page's copy of the DOM, built again as an empty box that tall, what was under it forgotten by the compilation
    /// (nothing of it in the tree, the host's page or the core's document). The places changed; None when no element
    /// given may sleep.
    pub fn sleep(&mut self, plan: &[(ElementId, f64, f64)]) -> Result<Option<TreeChange>, &'static str> {
        let mut changes = DomChanges::default();
        let mut under: Vec<ElementId> = Vec::new();
        for &(e, height, width) in plan {
            if self.asleep.contains_key(&e) || self.held_above.contains(&e) || !self.page.may_sleep(e) {
                continue;
            }
            let copy = &mut self.page.dom;
            // (The element is made the copy's own. Its children are taken out of the copy, as they are, neither copied
            // nor changed: what the compilation reads of them while it sleeps is an element of no parent, as a child
            // taken out is. With their parent still it, each child's node was the element's drawn child to the
            // restructure (`drawn_children`), its siblings and all under them built again, for each element: the
            // first sleep of 5,908 rows took 13.8 s instead of 0.9 s.)
            let children = std::mem::take(&mut copy.nodes[e].children);
            let mut held = Vec::with_capacity(children.len());
            for &c in &children {
                under.extend(copy.descendants_and_self(c));
                held.push((c, copy.nodes.detach(c)));
            }
            copy.nodes[e].set_attr(lilyframe_compiler::compiler::ASLEEP, format!("{height}"));
            changes.note_children(e, Some(false));
            changes.attributes.insert(e);
            changes.note_previous(e, lilyframe_compiler::compiler::ASLEEP, None);
            self.asleep.insert(e, (held, width, height));
        }
        if changes.is_empty() {
            return Ok(None);
        }
        let t0 = std::time::Instant::now();
        let r = self.page.restructure(&changes)?;
        let t1 = std::time::Instant::now();
        // (After the change: taking their nodes out reads the compilation's maps of them.)
        self.page.forget_elements(&under);
        let t2 = std::time::Instant::now();
        let change = self.retree(r.remap.as_deref(), &r.patched);
        if crate::trace::live() {
            let ms = |a: std::time::Instant, b: std::time::Instant| (b - a).as_secs_f64() * 1000.0;
            eprintln!(
                "trace: live: sleep: {} elements, {} under them: restructured in {:.1} ms, forgotten in {:.1} ms, places in {:.1} ms ({})",
                self.asleep.len(),
                under.len(),
                ms(t0, t1),
                ms(t1, t2),
                ms(t2, std::time::Instant::now()),
                self.how
            );
        }
        change.map(Some)
    }

    /// Wakes elements asleep (all of them for None): their children back in the page's copy of the DOM, built again.
    /// The places changed; None when none was asleep.
    pub fn wake(&mut self, elements: Option<&[ElementId]>) -> Result<Option<TreeChange>, &'static str> {
        let list: Vec<ElementId> = match elements {
            Some(l) => l.iter().copied().filter(|e| self.asleep.contains_key(e)).collect(),
            None => self.asleep.keys().copied().collect(),
        };
        if list.is_empty() {
            return Ok(None);
        }
        let woken: Vec<(ElementId, Option<String>)> = list.into_iter().map(|e| (e, self.wake_in_copy(e))).collect();
        let r = self.page.restructure(&with_woken(&DomChanges::default(), &woken))?;
        self.retree(r.remap.as_deref(), &r.patched).map(Some)
    }

    /// Whether the page was built without some of its pictures, which are to come (`bring_in_pictures`).
    pub fn awaits_pictures(&self) -> bool {
        self.page.awaits_pictures()
    }

    /// The elements built without a picture that has come since (`come` holds of its address) built again with it, and
    /// what that did in the page's places; None when none has. Err as `restructure`'s.
    pub fn bring_in_pictures(&mut self, come: &dyn Fn(&str) -> bool) -> Result<Option<DomRestructured>, &'static str> {
        if self.brings_in_parts() {
            return Ok(None);
        }
        let changes = self.page.pictures_come(come);
        self.show_pictures(&changes)
    }

    /// Whether a picture has come for an element built without it that `is` holds of, by its node in the page.
    pub fn picture_came_for(&self, come: &dyn Fn(&str) -> bool, is: &mut dyn FnMut(usize) -> bool) -> bool {
        self.page.picture_came_for(come, &mut |n| self.at.place(n).is_some_and(&mut *is))
    }

    /// Whether a large change's parts are still brought in (`View::bring_in_held`): the pictures come after them.
    fn brings_in_parts(&self) -> bool {
        self.deferred.is_some() || !self.held.is_empty()
    }

    /// The lazy images that wait to be near the window (`CompiledPage::waiting_images`): how many joined them so far, a
    /// number to compare. None when none waits, or not now (`brings_in_parts`).
    pub fn waiting_images_revision(&self) -> Option<u64> {
        self.page.waiting_images().filter(|_| !self.brings_in_parts()).map(|(_, revision)| revision)
    }

    /// Whether this image waits still, and can be asked for now.
    pub fn image_waits(&self, image: ElementId) -> bool {
        !self.brings_in_parts() && self.page.waiting_images().is_some_and(|(waiting, _)| waiting.contains(&image))
    }

    /// Whether the page's lazy images wait to be near the window (`CompileOptions::lazy_images`).
    pub fn lazy_images_wait(&self) -> bool {
        self.page.lazy_images_wait()
    }

    /// Those that have a place in the page, each with it.
    pub fn waiting_images(&self) -> Vec<(ElementId, usize)> {
        let (Some((waiting, _)), Some(nodes)) = (self.page.waiting_images(), self.page.element_nodes()) else { return Vec::new() };
        waiting.iter().filter_map(|&e| Some((e, self.at.place(nodes.get(&e)?)?))).collect()
    }

    /// Asks for the pictures of lazy images that came near the window. Gives those asked for, then those whose picture is
    /// had already, which still wait (`images_near` shows them).
    pub fn ask_near_images(&mut self, near: &[ElementId]) -> (Vec<ElementId>, Vec<ElementId>) {
        self.page.ask_near_images(near)
    }

    /// Asks for the pictures of lazy images that came near the window; those had already are shown (as
    /// `bring_in_pictures`), the others once they come.
    pub fn images_near(&mut self, near: &[ElementId]) -> Result<Option<DomRestructured>, &'static str> {
        let changes = self.page.images_near(near);
        self.show_pictures(&changes)
    }

    /// The page with the elements built again whose pictures are had now; None for no such element.
    fn show_pictures(&mut self, changes: &DomChanges) -> Result<Option<DomRestructured>, &'static str> {
        if changes.is_empty() {
            return Ok(None);
        }
        let started = std::time::Instant::now();
        let count = changes.attributes.len() + changes.struts.len();
        let r = self.page.restructure(changes)?;
        let out = if self.patches_in_place(&r) { self.patched_in_place(&r) } else { self.retree(r.remap.as_deref(), &r.patched).map(DomRestructured::Tree) };
        if crate::trace::live() {
            eprintln!("trace: live: pictures come for {count} elements, built again in {:.2} ms ({})", started.elapsed().as_secs_f64() * 1000.0, self.how);
        }
        out.map(Some)
    }

    /// Whether a style sheet a script added is to come, the page made without it: the one at `address`, or any.
    pub fn awaits_sheet(&self, address: Option<&str>) -> bool {
        self.page.awaits_sheet(address)
    }

    /// The page restyled with the style sheets that have come since it was made without them (`come` holds of their
    /// addresses); None when none has. Err as `restructure`'s.
    pub fn bring_in_sheets(&mut self, come: &dyn Fn(&str) -> bool) -> Result<Option<TreeChange>, &'static str> {
        if !self.page.sheet_come(come) {
            return Ok(None);
        }
        self.resume()?;
        let unheld = self.unhold_all();
        let started = std::time::Instant::now();
        let r = self.page.restructure(&with_unheld(std::borrow::Cow::Owned(DomChanges { sheets: true, ..DomChanges::default() }), &unheld))?;
        let out = self.retree(r.remap.as_deref(), &r.patched);
        if crate::trace::live() {
            eprintln!("trace: live: a style sheet came, the page restyled in {:.2} ms ({})", started.elapsed().as_secs_f64() * 1000.0, self.how);
        }
        out.map(Some)
    }

    /// Whether what a change did can be shown by patching nodes where they are (`patched_in_place`).
    fn patches_in_place(&self, r: &lilyframe_compiler::compiler::Restructured) -> bool {
        // (With elements held, a tree change: what shows it brings them in, `View::bring_in_held`.)
        self.held.is_empty()
            && r.in_place
            && !r.patched.iter().any(|&n| {
                let x = &self.page.tree[n];
                x.iframe.is_some() || x.media.is_some() || x.date_input.is_some()
            })
    }

    fn patched_in_place(&mut self, r: &lilyframe_compiler::compiler::Restructured) -> Result<DomRestructured, &'static str> {
        self.page.take_reparented();
        self.how = "in place";
        self.light.clone_from(&r.light);
        let (patched, refused) = lilyframe_compiler::record::with_flattened(&self.page.tree, &r.patched);
        if refused.is_some() { Err(FLATTENED) } else { Ok(DomRestructured::InPlace(self.records(patched))) }
    }

    /// Whether elements a change brought are held out of the page's copy of the DOM (`hold_back`).
    pub fn holds_back(&self) -> bool {
        !self.held.is_empty()
    }

    /// Large changes held back from `min` new elements on, `part` of them in at a time (`hold_back`), whether far
    /// elements sleep or not.
    #[cfg(test)]
    fn hold_large_changes(&mut self, min: usize, part: usize) {
        self.hold = Some((min, part));
    }

    /// When a change brings many new elements (`HOLD_MIN`) and the page's elements far from the screen sleep
    /// (`view::dormant_enabled`), all but the first `HOLD_PART` of them in document order held out of the page's copy
    /// of the DOM (`cut`): the page is built, laid out and put to sleep a part at a time (`release_held`,
    /// `View::bring_in_held`) rather than built whole at once (a script's first build of 57,000 nodes held 340 MB of
    /// the Rust heap at its peak, most of it far from the screen). Only new elements, none with an element of before
    /// under it, and only when no rule reads what follows an element or is under it (`CompiledPage::may_hold_back`):
    /// each part is built as it is once all of the change is in. `kept`: how many elements the copy had before.
    fn hold_back(&mut self, kept: usize) {
        let (min, part) = match self.hold {
            Some(hold) => hold,
            None if crate::view::dormant_enabled() => (HOLD_MIN, HOLD_PART),
            None => return,
        };
        let len = self.page.dom.nodes.len();
        if !self.held.is_empty() || len < kept + min {
            return;
        }
        // (An element of before moved under a new one would be built again there, not moved: nothing held then.)
        let copy = &self.page.dom.nodes;
        if (1..kept).any(|e| copy.get(e).and_then(|x| x.parent).is_some_and(|p| p >= kept)) || !self.page.may_hold_back() {
            return;
        }
        let (held, kept_in) = self.cut(DOCUMENT, kept, part);
        if crate::trace::live() {
            let tops: usize = held.iter().map(|h| h.held.len()).sum();
            eprintln!(
                "trace: live: {} new elements, {kept_in} in, {tops} held with what is under them under {} parents",
                len - kept,
                held.len()
            );
        }
        self.held = held.into();
        self.note_held_above();
    }

    /// The new elements (`new_from` on) under `root` past its first `budget` new descendants in document order taken
    /// out of the page's copy of the DOM: each one met past them, with what is under it (`Nodes::detach`, and out of
    /// its parent's children there; an element of before is walked into). The parents they were taken from, the
    /// deepest first (in document order but for an element of before after them), and how many new descendants stay.
    fn cut(&mut self, root: ElementId, new_from: usize, budget: usize) -> (Vec<Held>, usize) {
        let copy = &mut self.page.dom.nodes;
        let mut out: Vec<Held> = Vec::new();
        let mut count = 0usize;
        // Each element walked into: the place of its next child, and those of its children held.
        let mut stack: Vec<(ElementId, usize, std::collections::VecDeque<(ElementId, std::sync::Arc<Element>)>)> =
            vec![(root, 0, Default::default())];
        while let Some(top) = stack.last_mut() {
            let Some(c) = copy.get(top.0).and_then(|x| x.children.get(top.1)).copied() else {
                let Some((e, _, held)) = stack.pop() else { break };
                if !held.is_empty()
                    && let Some(element) = copy.get_mut(e)
                {
                    let children = std::mem::take(&mut element.children);
                    element.children = without_held(&children, &held);
                    out.push(Held { parent: e, children, held });
                }
                continue;
            };
            top.1 += 1;
            if c >= new_from && count >= budget {
                top.2.push_back((c, copy.detach(c)));
                continue;
            }
            if c >= new_from {
                count += 1;
            }
            stack.push((c, 0, Default::default()));
        }
        (out, count)
    }

    /// The next part of the elements held (`hold_back`): at most `budget` of them put back in the page's copy of the
    /// DOM in document order (one with more under it put back with the first ones under it, the others held on:
    /// `cut`), compiled into the page's tree. The places changed; None when nothing was held.
    pub fn release_held(&mut self, budget: usize) -> Result<Option<TreeChange>, &'static str> {
        let t0 = std::time::Instant::now();
        let mut changes = DomChanges::default();
        let mut count = 0usize;
        while count < budget
            && let Some(mut entry) = self.held.pop_front()
        {
            let parent = entry.parent;
            let empty = self.page.dom.nodes.get(parent).is_none_or(|p| p.children.is_empty());
            changes.note_children(parent, Some(empty));
            let mut under: Vec<Held> = Vec::new();
            while count < budget
                && let Some((c, element)) = entry.held.pop_front()
            {
                if !self.page.dom.nodes.attach(c, element) {
                    return Err("an element held out of the page's DOM was replaced");
                }
                count += 1;
                let (cut, kept_in) = self.cut(c, 0, budget - count);
                count += kept_in;
                under.extend(cut);
            }
            if let Some(p) = self.page.dom.nodes.get_mut(parent) {
                p.children = without_held(&entry.children, &entry.held);
            }
            if !entry.held.is_empty() {
                self.held.push_front(entry);
            }
            for h in under.into_iter().rev() {
                self.held.push_front(h);
            }
        }
        self.note_held_above();
        if changes.is_empty() {
            return Ok(None);
        }
        let t1 = std::time::Instant::now();
        let r = self.page.restructure(&changes)?;
        let t2 = std::time::Instant::now();
        let change = self.retree(r.remap.as_deref(), &r.patched);
        if crate::trace::live() {
            let ms = |a: std::time::Instant, b: std::time::Instant| (b - a).as_secs_f64() * 1000.0;
            eprintln!(
                "trace: live: {count} held elements brought in ({} parents still holding some): put back in {:.1} ms, restructured in {:.1} ms, places in {:.1} ms ({})",
                self.held.len(),
                ms(t0, t1),
                ms(t1, t2),
                ms(t2, std::time::Instant::now()),
                self.how
            );
        }
        change.map(Some)
    }

    /// Every element held (`hold_back`) put back in the page's copy of the DOM, not compiled (a change came before
    /// they all were): the parents they go back in, each with whether it had no child there before.
    fn unhold_all(&mut self) -> Vec<(ElementId, bool)> {
        let mut parents = Vec::new();
        for entry in std::mem::take(&mut self.held) {
            let copy = &mut self.page.dom.nodes;
            let empty = copy.get(entry.parent).is_none_or(|p| p.children.is_empty());
            for (c, element) in entry.held {
                copy.attach(c, element);
            }
            if let Some(p) = copy.get_mut(entry.parent) {
                p.children = entry.children;
            }
            parents.push((entry.parent, empty));
        }
        self.held_above.clear();
        parents
    }

    /// `held_above` made again from the elements held.
    fn note_held_above(&mut self) {
        self.held_above.clear();
        for h in &self.held {
            let mut e = Some(h.parent);
            while let Some(x) = e {
                if !self.held_above.insert(x) {
                    break;
                }
                e = self.page.dom.nodes.get(x).and_then(|n| n.parent);
            }
        }
    }

    /// Forgets the elements asleep among `freed` (the site freed them).
    fn forget_asleep(&mut self, freed: &[ElementId]) {
        if !self.asleep.is_empty() {
            for e in freed {
                self.asleep.remove(e);
            }
        }
    }

    /// The page's places after its tree changed (`remap`: the nodes' new ids when the tree was compacted; `patched`:
    /// the kept nodes whose content changed): which ranges of places went and which new nodes came in their place, the
    /// records the places need, the new elements' places. Followed from the nodes whose children changed alone
    /// (`spliced`), or walked again whole (`rebuilt`) when the tree was compacted or they cannot be followed so.
    fn retree(&mut self, remap: Option<&[Option<NodeId>]>, patched: &HashSet<NodeId>) -> Result<TreeChange, &'static str> {
        let reparented = self.page.take_reparented();
        // With what flattening puts beside a patched node past the core's depth (a script's class hiding it hides them).
        let (patched, refused) = lilyframe_compiler::record::with_flattened(&self.page.tree, patched);
        if refused.is_some() {
            return Err(FLATTENED);
        }
        let page = &self.page;
        let element_of = |n: NodeId| page.element_of_node(n);
        if remap.is_none() && !self.whole {
            let reference = verify_splice().then(|| rebuilt(&page.tree, &self.at, None, &patched, &element_of));
            if let Some(change) = spliced(&page.tree, &mut self.at, &reparented, &patched, &element_of) {
                self.how = "spliced";
                if let Some(reference) = reference {
                    return Ok(self.checked(change, reference));
                }
                return Ok(change);
            }
        }
        self.how = if remap.is_some() { "walked whole: compacted" } else { "walked whole" };
        let (change, next) = rebuilt(&self.page.tree, &self.at, remap, &patched, &element_of)?;
        self.at = next;
        Ok(change)
    }

    /// `LF_VERIFY_SPLICE`: a change's places followed from its changed nodes (`spliced`, already taken) against the
    /// same change's walked whole: the walked one taken, and said, when they differ.
    fn checked(&mut self, change: TreeChange, reference: Result<(TreeChange, Placement), &'static str>) -> TreeChange {
        match reference {
            Ok((walked, next)) if walked == change && next == self.at => change,
            Ok((walked, next)) => {
                eprintln!(
                    "verify: a change's places followed from its changed nodes differ from those walked whole ({}): the walked ones taken",
                    differences(&change, &self.at, &walked, &next)
                );
                self.at = next;
                walked
            }
            Err(why) => {
                eprintln!("verify: a change followed from its changed nodes could not be walked whole ({why})");
                change
            }
        }
    }

    /// An element's resolved values, as `getComputedStyle` gives them (`CompiledPage::resolved_style`): `used` its box as
    /// laid out, `only` one property.
    pub fn resolved_style(&mut self, element: ElementId, pseudo: Option<&str>, used: Option<&UsedBox>, only: Option<&str>) -> Option<Vec<(&'static str, String)>> {
        self.resume().ok()?;
        self.page.resolved_style(element, pseudo, used, only)
    }

    /// The elements a view transition may show apart, with their nodes' places (`CompiledPage::view_transitions`).
    pub fn view_transitions(&mut self) -> Vec<(ElementId, usize)> {
        if self.resume().is_err() {
            return Vec::new();
        }
        self.page.view_transitions().into_iter().filter_map(|(e, n)| Some((e, self.at.place(n)?))).collect()
    }

    /// The types of the transition a navigation from the page, or to it, has.
    pub fn navigation_transition(&self) -> Option<String> {
        self.page.navigation_transition()
    }

    /// What one of them is shown by.
    pub fn view_transition_of(&mut self, element: ElementId) -> Option<lilyframe_compiler::compiler::view_transition::Named> {
        self.page.view_transition_of(element)
    }

    /// The group each of these is in, among them (`CompiledPage::containing_groups`).
    pub fn containing_groups(&self, elements: &[(ElementId, &lilyframe_compiler::compiler::view_transition::Named)]) -> Vec<Option<usize>> {
        self.page.containing_groups(elements)
    }

    /// How a transition's picture is fitted in the box at this place, as a background's size and position.
    pub fn picture_fit(&self, place: usize) -> Option<&(String, String)> {
        self.page.tree[*self.at.nodes.get(place)?].fit.as_deref()
    }

    /// Whether an animation of the page goes along something else than the clock (`CompiledPage::names_timeline`).
    pub fn names_timeline(&self) -> bool {
        self.page.names_timeline()
    }

    /// A custom property of an element, or of its pseudo-element (`CompiledPage::resolved_custom`).
    pub fn resolved_custom(&mut self, element: ElementId, pseudo: Option<&str>, name: &str) -> Option<String> {
        self.resume().ok()?;
        self.page.resolved_custom(element, pseudo, name)
    }

    /// Every element's place now (elements by their ids in the DOM): what the scripts' elements are found by when
    /// several changes went by before they looked (`View::pending_element_places`).
    /// The page's DOM as its states last followed it (the site's, as the scripts left it, at its last change).
    pub fn dom(&self) -> &Dom {
        &self.page.dom
    }

    /// The rules that match an element of the page, as an inspector shows them (`CompiledPage::matched_rules`).
    pub fn matched_rules(&mut self, element: ElementId) -> Vec<lilyframe_compiler::cascade::MatchedRule> {
        if self.resume().is_err() {
            return Vec::new();
        }
        self.page.matched_rules(element)
    }

    pub fn element_places(&self) -> Vec<(ElementId, usize)> {
        if let Some(pending) = &self.deferred {
            return pending.elements.clone();
        }
        self.page
            .element_nodes()
            .map(|m| m.iter().filter_map(|(e, n)| self.at.place(n).map(|p| (e, p))).collect())
            .unwrap_or_default()
    }
}

/// A live page's nodes in their places (pre-order from the viewport's node), kept as its tree changes
/// (`LiveStates::retree`).
#[derive(Debug, Clone, PartialEq, Default)]
struct Placement {
    /// Each place's node.
    nodes: Vec<NodeId>,
    /// Each node's place by its id (-1: not in the page): `nodes` read backwards, a vector rather than a map, as a
    /// node's id is its index in the tree's arena (and ids are not given again until the tree is compacted).
    places: Vec<i32>,
    /// Each place's parent's place in the tree the core is handed (`record::core_tree`; -1 for the top).
    parents: Vec<i32>,
    /// The nodes whose records name others by their place (a field's text leaf, a counter's label), which places
    /// moving changes: recorded at each change of the tree. In the order of their places.
    naming: Vec<NodeId>,
    /// Whether the page nests as deep as the core may flatten it (`SHALLOW`): its places are walked whole then.
    deep: bool,
    /// Whether it has boxes in the top layer, placed elsewhere than under their parent (`Tree::placed`): walked whole too.
    layered: bool,
}

/// How deep a page's nodes may be for its places to be followed from its changed nodes (`spliced`): two levels short of
/// the core's deepest, so that nothing is flattened (`record::core_tree`) and its parents are the tree's.
const SHALLOW: usize = lilyframe_compiler::record::CORE_MAX_DEPTH - 2;

impl Placement {
    /// The places of `nodes` (a pre-order from the top), and why the core cannot be handed them (`record::core_tree`).
    fn of(tree: &Tree, nodes: Vec<NodeId>) -> (Placement, Option<String>) {
        let mut places = vec![-1; tree.nodes.len()];
        for (i, &n) in nodes.iter().enumerate() {
            places[n] = i as i32;
        }
        let (parents, refused) = lilyframe_compiler::record::core_tree(tree, &nodes, &places);
        let naming = nodes.iter().copied().filter(|&n| names_places(&tree[n])).collect();
        let deep = deepest(&parents) > SHALLOW;
        let layered = nodes.iter().any(|&n| tree[n].top_layer != 0);
        (Placement { nodes, places, parents, naming, deep, layered }, refused)
    }

    fn place(&self, n: NodeId) -> Option<usize> {
        self.places.get(n).and_then(|&p| usize::try_from(p).ok())
    }
}

/// Whether a node's record names other nodes by their place: a field's text leaf, a counter's label.
fn names_places(node: &lilyframe_compiler::node::Node) -> bool {
    node.field.is_some() || node.counter.is_some()
}

/// The depth of the deepest of these places (their parents in pre-order; the top at 1).
fn deepest(parents: &[i32]) -> usize {
    let mut depths: Vec<u32> = Vec::with_capacity(parents.len());
    let mut most = 0;
    for &p in parents {
        let d = usize::try_from(p).map_or(1, |p| depths[p] + 1);
        depths.push(d);
        most = most.max(d);
    }
    most as usize
}

/// One run of children a change made another under a kept node (`spliced`): from old place `at`, `removed` places taken
/// out and `inserted` put there, in pre-order; `depth`, the kept node's (the deeper of two runs at one place comes
/// first: it ends that node's children, the other's come after).
struct Cut {
    at: usize,
    removed: usize,
    depth: usize,
    inserted: Vec<NodeId>,
}

/// The page's places after a change that kept every node's id, followed from the kept nodes whose child list it may have
/// made another (`reparented`) alone: each one's children now against those it had (the places its subtree held), each
/// run between two kept ones a splice. None, with nothing changed, when they cannot be followed so (the page as deep as
/// the core may flatten it, a kept child under another parent or before a sibling it was after, a new subtree holding a
/// kept node or going that deep): `rebuilt` walks them whole then, and says why when it cannot either.
fn spliced(
    tree: &Tree,
    at: &mut Placement,
    reparented: &[NodeId],
    patched: &HashSet<NodeId>,
    element_of: &dyn Fn(NodeId) -> Option<ElementId>,
) -> Option<TreeChange> {
    if at.deep || at.layered {
        return None;
    }
    let old_count = at.nodes.len();
    let mut tops: Vec<usize> = reparented.iter().filter_map(|&n| at.place(n)).collect();
    tops.sort_unstable();
    tops.dedup();
    let mut cuts: Vec<Cut> = Vec::new();
    let mut removed_roots: Vec<usize> = Vec::new();
    let mut old_children: Vec<usize> = Vec::new();
    let mut stack: Vec<(NodeId, usize)> = Vec::new();
    for &p0 in &tops {
        // Taken out with an earlier top's child (nothing of it to follow then); its depth.
        if cuts.iter().any(|c| (c.at..c.at + c.removed).contains(&p0)) {
            continue;
        }
        let (mut depth, mut up) = (1, at.parents[p0]);
        while up >= 0 {
            depth += 1;
            up = at.parents[up as usize];
        }
        // The children it had (the places whose parent it was) and where its subtree ended.
        old_children.clear();
        let mut end = p0 + 1;
        while end < old_count && at.parents[end] >= p0 as i32 {
            if at.parents[end] == p0 as i32 {
                old_children.push(end);
            }
            end += 1;
        }
        let (mut next, mut gap) = (0, p0 + 1);
        let mut run: Vec<NodeId> = Vec::new();
        for &c in &tree[at.nodes[p0]].children {
            match at.place(c) {
                Some(o) => {
                    // A kept child: one of its own, after the one kept before it; those between taken out.
                    let j = next + old_children[next..].binary_search(&o).ok()?;
                    removed_roots.extend_from_slice(&old_children[next..j]);
                    if o > gap || !run.is_empty() {
                        cuts.push(Cut { at: gap, removed: o - gap, depth, inserted: std::mem::take(&mut run) });
                    }
                    next = j + 1;
                    gap = old_children.get(next).copied().unwrap_or(end);
                }
                None => {
                    // A new one: its subtree in pre-order, none of it kept, none of it as deep as the core flattens.
                    stack.push((c, depth + 1));
                    while let Some((n, d)) = stack.pop() {
                        if at.place(n).is_some() || d > SHALLOW || tree[n].top_layer != 0 {
                            return None;
                        }
                        run.push(n);
                        stack.extend(tree[n].children.iter().rev().map(|&k| (k, d + 1)));
                    }
                }
            }
        }
        removed_roots.extend_from_slice(&old_children[next..]);
        if end > gap || !run.is_empty() {
            cuts.push(Cut { at: gap, removed: end - gap, depth, inserted: run });
        }
    }
    // In the order of their places, the runs at one place merged (and those touching).
    cuts.sort_by_key(|c| (c.at, std::cmp::Reverse(c.depth)));
    removed_roots.sort_unstable();
    let mut splices: Vec<Splice> = Vec::new();
    let mut inserted: Vec<NodeId> = Vec::new();
    let mut shift: isize = 0;
    for cut in cuts {
        let to = (cut.at as isize + shift) as usize;
        match splices.last_mut() {
            Some(s) if s.at + s.removed == cut.at => {
                s.removed += cut.removed;
                s.inserted += cut.inserted.len();
            }
            _ => splices.push(Splice { at: cut.at, removed: cut.removed, inserted: cut.inserted.len(), to }),
        }
        shift += cut.inserted.len() as isize - cut.removed as isize;
        inserted.extend(cut.inserted);
    }
    let count = (old_count as isize + shift) as usize;
    // Applied: the places taken out have no node; the nodes and their parents spliced (from the last splice back, so
    // that the earlier ones' places still hold); every place from the first splice on numbered again.
    for s in &splices {
        for &n in &at.nodes[s.at..s.at + s.removed] {
            at.places[n] = -1;
        }
    }
    at.places.resize(tree.nodes.len(), -1);
    let mut k = inserted.len();
    for s in splices.iter().rev() {
        let from = k - s.inserted;
        at.nodes.splice(s.at..s.at + s.removed, inserted[from..k].iter().copied());
        at.parents.splice(s.at..s.at + s.removed, std::iter::repeat_n(-1, s.inserted));
        k = from;
    }
    let first = splices.first().map_or(count, |s| s.to);
    for p in first..count {
        at.places[at.nodes[p]] = p as i32;
    }
    // The kept places' parents, by where they went (the same shift as theirs when in their run).
    let new_of = |o: i32, change: &[Splice]| -> i32 { TreeChange::place_in(change, o as usize).map_or(-1, |p| p as i32) };
    for (i, s) in splices.iter().enumerate() {
        let (from, upto) = (s.to + s.inserted, splices.get(i + 1).map_or(count, |t| t.to));
        let (run_start, shift) = (s.at + s.removed, (s.to + s.inserted) as i32 - (s.at + s.removed) as i32);
        for p in from..upto {
            let q = at.parents[p];
            if q >= run_start as i32 {
                at.parents[p] = q + shift;
            } else if q >= splices[0].at as i32 {
                at.parents[p] = new_of(q, &splices);
            }
        }
    }
    // The new nodes' parents: their tree's (nothing is flattened, `SHALLOW`), placed now.
    let mut inserted_parents = Vec::with_capacity(inserted.len());
    for s in &splices {
        for p in s.to..s.to + s.inserted {
            let parent = tree[at.nodes[p]].parent.and_then(|q| at.place(q)).expect("a new node's parent is placed");
            at.parents[p] = parent as i32;
            inserted_parents.push(parent);
        }
    }
    // The nodes naming others: those still there (a patched one as it is now), and the new ones.
    let places = &at.places;
    at.naming.retain(|&n| places[n] >= 0 && (!patched.contains(&n) || names_places(&tree[n])));
    at.naming.extend(patched.iter().copied().filter(|&n| places.get(n).is_some_and(|&p| p >= 0) && names_places(&tree[n])));
    at.naming.extend(inserted.iter().copied().filter(|&n| names_places(&tree[n])));
    at.naming.sort_unstable_by_key(|&n| places[n]);
    at.naming.dedup();
    // The records of the new nodes, of the patched ones and of those naming others.
    let mut recorded: Vec<usize> = splices.iter().flat_map(|s| s.to..s.to + s.inserted).collect();
    recorded.extend(patched.iter().filter_map(|&n| at.place(n)));
    recorded.extend(at.naming.iter().map(|&n| at.places[n] as usize));
    recorded.sort_unstable();
    recorded.dedup();
    let records = recorded.into_iter().map(|p| (p, at.nodes[p])).collect();
    let elements_added = splices
        .iter()
        .flat_map(|s| s.to..s.to + s.inserted)
        .filter_map(|p| element_of(at.nodes[p]).map(|e| (e, p)))
        .collect();
    Some(TreeChange { old_count, count, splices, removed_roots, inserted_parents, records, elements_added })
}

/// The page's places after its tree changed, walked again whole from its top (`remap`: each old id's new one when the
/// tree was compacted): each kept node's old place against its new one, the runs between kept ones the splices. Err
/// when a kept node is under another parent than it was or before a sibling it was after (which the core's document,
/// changed in place, cannot follow), or when the core cannot be handed the tree (`record::core_tree`): the page is
/// compiled again then. Changes nothing: the places it returns are taken when it succeeds.
fn rebuilt(
    tree: &Tree,
    at: &Placement,
    remap: Option<&[Option<NodeId>]>,
    patched: &HashSet<NodeId>,
    element_of: &dyn Fn(NodeId) -> Option<ElementId>,
) -> Result<(TreeChange, Placement), &'static str> {
    let old_count = at.nodes.len();
    let top = match remap {
        None => at.nodes[0],
        Some(map) => map.get(at.nodes[0]).copied().flatten().ok_or("the viewport's node taken out")?,
    };
    let (next, refused) = Placement::of(tree, tree.placed(top));
    // One it could not (N6): compiled again, which says why.
    if refused.is_some() {
        return Err(FLATTENED);
    }
    // Each node's old place, by its id now.
    let renamed: Option<Vec<i32>> = remap.map(|map| {
        let mut by_new = vec![-1; tree.nodes.len()];
        for (o, &n) in at.nodes.iter().enumerate() {
            if let Some(m) = map.get(n).copied().flatten() {
                by_new[m] = o as i32;
            }
        }
        by_new
    });
    let olds: &[i32] = renamed.as_deref().unwrap_or(&at.places);
    let was = |p: usize| olds.get(next.nodes[p]).and_then(|&o| usize::try_from(o).ok());
    let count = next.nodes.len();
    let (mut splices, mut gap, mut run, mut last) = (Vec::new(), 0, 0, None);
    for p in 0..count {
        let Some(o) = was(p) else { continue };
        let parent_kept = match usize::try_from(next.parents[p]) {
            Ok(q) => was(q).map(|w| w as i32) == Some(at.parents[o]),
            Err(_) => at.parents[o] < 0,
        };
        if !parent_kept || last.is_some_and(|l| o <= l) {
            return Err(MOVED);
        }
        if o > gap || p > run {
            splices.push(Splice { at: gap, removed: o - gap, inserted: p - run, to: run });
        }
        (gap, run, last) = (o + 1, p + 1, Some(o));
    }
    if old_count > gap || count > run {
        splices.push(Splice { at: gap, removed: old_count - gap, inserted: count - run, to: run });
    }
    let mut removed_roots = Vec::new();
    for s in &splices {
        removed_roots.extend((s.at..s.at + s.removed).filter(|&o| at.parents[o] < s.at as i32));
    }
    let inserted_parents = splices.iter().flat_map(|s| s.to..s.to + s.inserted).map(|p| next.parents[p] as usize).collect();
    // The records of the new nodes, of the kept ones whose content changed, and of those naming other nodes by their
    // place (a field's text leaf, a counter's label), which may have moved.
    let records = (0..count)
        .filter(|&p| {
            let n = next.nodes[p];
            was(p).is_none() || patched.contains(&n) || names_places(&tree[n])
        })
        .map(|p| (p, next.nodes[p]))
        .collect();
    let elements_added = (0..count).filter(|&p| was(p).is_none()).filter_map(|p| element_of(next.nodes[p]).map(|e| (e, p))).collect();
    Ok((TreeChange { old_count, count, splices, removed_roots, inserted_parents, records, elements_added }, next))
}

/// Where two changes' places differ (`LF_VERIFY_SPLICE`).
fn differences(a: &TreeChange, a_at: &Placement, b: &TreeChange, b_at: &Placement) -> String {
    let mut out = Vec::new();
    if a.count != b.count {
        out.push(format!("{} places against {}", a.count, b.count));
    }
    if a.splices != b.splices {
        out.push(format!("splices {:?} against {:?}", a.splices, b.splices));
    }
    if a.removed_roots != b.removed_roots {
        out.push("the subtrees taken out".into());
    }
    if a.inserted_parents != b.inserted_parents {
        out.push("the new nodes' parents".into());
    }
    if a.records.iter().map(|r| r.0).ne(b.records.iter().map(|r| r.0)) {
        out.push("the places recorded".into());
    } else if a.records != b.records {
        out.push("the records".into());
    }
    if a.elements_added != b.elements_added {
        out.push("the new elements' places".into());
    }
    if a_at.nodes != b_at.nodes || a_at.parents != b_at.parents {
        out.push("the nodes' places or parents".into());
    }
    if a_at.places.iter().zip(&b_at.places).any(|(x, y)| x != y) {
        out.push("the places by node".into());
    }
    if a_at.naming != b_at.naming {
        out.push("the nodes naming others".into());
    }
    out.join(", ")
}

/// A run of old places a change took out and the new places it put there (`TreeChange::splices`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Splice {
    /// The first old place taken out (or the one the new ones go before).
    pub at: usize,
    pub removed: usize,
    pub inserted: usize,
    /// The new place of the first new node.
    pub to: usize,
}

/// `items` (one by old place) spliced as `splices` say, `fresh` (the new ones, in order) put in their places: in one
/// pass, the kept ones moved once. (Spliced one splice at a time, each moved the whole tail: the 5,908 elements put to
/// sleep at once in a page of 57,000 nodes took 0.9 s.) A few splices of fewer new items than old ones are made in
/// place; otherwise the items are moved into a new vector as `fresh` makes the new ones, none of them gathered first (a
/// page's first build of 57,000 nodes into one of 11).
pub fn splice_all<T>(items: &mut Vec<T>, splices: &[Splice], fresh: impl IntoIterator<Item = T>) {
    if splices.len() <= 4 && splices.iter().map(|s| s.inserted).sum::<usize>() <= items.len() {
        let mut fresh: Vec<T> = fresh.into_iter().collect();
        let mut k = fresh.len();
        for s in splices.iter().rev() {
            items.splice(s.at..s.at + s.removed, fresh.drain(k - s.inserted..k));
            k -= s.inserted;
        }
        return;
    }
    let old = std::mem::take(items);
    let mut out = Vec::with_capacity(old.len() + splices.iter().map(|s| s.inserted).sum::<usize>() - splices.iter().map(|s| s.removed).sum::<usize>());
    let mut fresh = fresh.into_iter();
    let mut old = old.into_iter().enumerate().peekable();
    for s in splices {
        while old.peek().is_some_and(|(i, _)| *i < s.at) {
            out.push(old.next().unwrap().1);
        }
        for _ in 0..s.removed {
            old.next();
        }
        out.extend(fresh.by_ref().take(s.inserted));
    }
    out.extend(old.map(|(_, x)| x));
    *items = out;
}

/// What the animations and the transitions of an element give it at a moment (`Page::animate_declarations`): its node, by
/// its place, then each a property and its value, none for none any more.
#[derive(Debug, Clone, Default)]
pub struct Moment {
    pub node: usize,
    pub animations: Vec<(String, String)>,
    pub transitions: Vec<(String, String)>,
}

/// What compiling scripts' changes into a page's tree, or a restyle that restructured it, did in the page's places
/// (pre-order from the viewport's node): the runs of old places taken out and of new ones put there, the kept places
/// moving by what came and went before them, each keeping its node.
#[derive(Debug, Default, PartialEq)]
pub struct TreeChange {
    /// How many places the page had, and has now.
    pub old_count: usize,
    pub count: usize,
    /// The runs of places taken out and put in, in order (none touching another).
    pub splices: Vec<Splice>,
    /// The old places of the topmost nodes taken out (what the core's document removes with what is under them), in
    /// order.
    pub removed_roots: Vec<usize>,
    /// Each new node's parent's place now: the splices' new nodes after one another.
    pub inserted_parents: Vec<usize>,
    /// The nodes recorded: the new ones, the kept ones whose content changed and those naming others by their place,
    /// by their place now, in order, with their node in the compilation's tree. Their records are made one at a time
    /// as the page takes them (`LiveStates::record_of`, `Page::rebase`), not all held at once: a script's first build
    /// of 57,000 nodes held 198 MB of records, each a whole style and more, beside the page made from them.
    pub records: Vec<(usize, NodeId)>,
    /// The elements whose node is new, with its place now (elements by their ids in the DOM); the others' places are
    /// their nodes' (`place`).
    pub elements_added: Vec<(ElementId, usize)>,
}

impl TreeChange {
    /// An old place's new one; None for a node taken out.
    pub fn place(&self, old: usize) -> Option<usize> {
        TreeChange::place_in(&self.splices, old)
    }

    /// `place` by these splices alone (what a change's elements follow, `View::pending_element_places`).
    pub(crate) fn place_in(splices: &[Splice], old: usize) -> Option<usize> {
        let i = splices.partition_point(|s| s.at <= old);
        let Some(s) = i.checked_sub(1).map(|i| &splices[i]) else { return Some(old) };
        (old >= s.at + s.removed).then(|| old - (s.at + s.removed) + s.to + s.inserted)
    }

    /// A new place's old one; None for a new node.
    pub fn was(&self, new: usize) -> Option<usize> {
        let i = self.splices.partition_point(|s| s.to <= new);
        let Some(s) = i.checked_sub(1).map(|i| &self.splices[i]) else { return Some(new) };
        (new >= s.to + s.inserted).then(|| new - (s.to + s.inserted) + s.at + s.removed)
    }

    /// Whether the node at this new place is new.
    pub fn is_new(&self, new: usize) -> bool {
        self.was(new).is_none()
    }

    /// How many nodes are new.
    pub fn added(&self) -> usize {
        self.inserted_parents.len()
    }

    /// The compilation's node recorded at this new place, when it has a record.
    pub fn recorded(&self, new: usize) -> Option<NodeId> {
        self.records.binary_search_by_key(&new, |r| r.0).ok().map(|i| self.records[i].1)
    }

    /// The new places, the splices' after one another (each new node's, in pre-order).
    pub fn inserted(&self) -> impl Iterator<Item = usize> + '_ {
        self.splices.iter().flat_map(|s| s.to..s.to + s.inserted)
    }
}

/// The page compiled again for the window as it is now and shown in place of the old one, the element with the focus
/// keeping it (`node_element`: the old page's elements by node); the new page's DOM for its scripts.
pub fn recompile_into(
    live: &mut LiveSite,
    view: &mut crate::view::View,
    node_element: &HashMap<usize, i32>,
) -> Result<Option<crate::scripts::Dom>, String> {
    live.set_viewport(view.bounds.w as f64, view.bounds.h as f64);
    live.set_gutters(&view.options.scrollbar);
    // (The node still to focus after a layout first: the page compiled again twice before one, its focus goes on.)
    let (focused, visible) = view.refocus.map_or_else(|| view.doc.focused(), |(n, visible)| (Some(n), visible));
    let focused = focused.and_then(|n| crate::scripts::element_of(&view.page, node_element, n));
    let trace = crate::trace::enabled().then(|| (std::time::Instant::now(), crate::trace::private_mb()));
    let mut bundle = live.compile()?;
    let compiled = trace.map(|_| (std::time::Instant::now(), crate::trace::private_mb()));
    let page = crate::page::Page::from_bundle(&bundle).map_err(|e| format!("the page compiled again is malformed: {e}"))?;
    let page = page.with_live(bundle.live.take());
    // Its iframes still showing the same page (the same element) go on in the new page, with their scroll and state.
    let frames = view.take_frames();
    if let Err(e) = view.replace_page(page, &bundle.faces) {
        // (Freed at the view's next frame, not inside the script's call this may run in: `View::retired_frames`.)
        view.retired_frames.extend(frames.into_values());
        return Err(format!("the page compiled again cannot be shown: {e}"));
    }
    if let (Some((t0, m0)), Some((t1, m1))) = (trace, compiled) {
        eprintln!(
            "trace: compile #{} {} nodes: compile {:.1} ms ({:.1} -> {:.1} MB), page {:.1} ms (-> {:.1} MB)",
            live.compiles,
            view.page.nodes.len(),
            (t1 - t0).as_secs_f64() * 1000.0,
            m0,
            m1,
            t1.elapsed().as_secs_f64() * 1000.0,
            crate::trace::private_mb()
        );
    }
    let dom = bundle.dom.take();
    if let Some(d) = &dom {
        let element_node: HashMap<i32, usize> = d.map.iter().map(|&(e, n)| (e, n as usize)).collect();
        view.refocus = focused.and_then(|e| element_node.get(&e).map(|&n| (n, visible)));
        // What ran on the previous page goes on on its elements' new nodes (its transitions now, its animations with the
        // first frame).
        view.adopt(&|old| node_element.get(&old).and_then(|e| element_node.get(e).copied()));
        if !frames.is_empty() {
            view.give_frames(frames, &|old| node_element.get(&old).and_then(|e| element_node.get(e).copied()));
        }
        // (The messages waiting for its iframes or from them follow them.)
        view.renumber_frame_messages(&|old| node_element.get(&old).and_then(|e| element_node.get(e).copied()));
    } else {
        view.retired_frames.extend(frames.into_values());
        view.renumber_frame_messages(&|_| None);
    }
    Ok(dom)
}

/// A page compiled in the process that runs no scripts: nothing of its site is kept (its DOM is its file's), it is read
/// again from its file when a resize adds or removes boxes (what a restyle in place cannot do) and compiled for the
/// window's size. Its scripts' world, megabytes, is made only when its user does something that world answers (`wakes`,
/// `wake`): follows a link, opens a list or a `details`, sends a form.
pub struct Reopen {
    folder: String,
    page: String,
    /// The DOM of a page compiled ahead, which has no file to be read again from.
    compiled: Option<crate::scripts::Dom>,
    /// The elements a press on does something, and all they hold (`Dom::acting`).
    acting: HashSet<i32>,
    /// The page's elements by node (their ids as the DOM numbers them, the same at each reading).
    node_element: HashMap<usize, i32>,
    /// It has declarative shadow roots: its states' DOM is its flat tree, not its file's.
    shadows: bool,
    /// How many times the page was compiled again.
    pub compiles: u32,
}

impl Reopen {
    pub fn new(folder: &str, page: &str, dom: &crate::scripts::Dom) -> Reopen {
        let mut opened = Reopen {
            folder: folder.to_owned(),
            page: page.to_owned(),
            compiled: None,
            acting: HashSet::new(),
            node_element: HashMap::new(),
            shadows: dom.document.contains("\"shadowrootmode\""),
            compiles: 0,
        };
        opened.read(dom);
        opened
    }

    /// The same for a page compiled ahead: never compiled again.
    pub fn compiled(dom: crate::scripts::Dom) -> Reopen {
        let mut opened = Reopen::new("", "", &dom);
        opened.compiled = Some(dom);
        opened
    }

    fn read(&mut self, dom: &crate::scripts::Dom) {
        self.node_element = dom.map.iter().map(|&(e, n)| (n as usize, e)).collect();
        self.acting = dom.acting();
    }

    /// The frame's turn: the page compiled again when a resize asked for it.
    pub fn frame(&mut self, view: &mut crate::view::View) {
        view.ticks.itself = !self.shadows && self.compiled.is_none();
        if !view.recompile_wanted || self.compiled.is_some() {
            return;
        }
        view.recompile_wanted = false;
        match self.compile(view) {
            Ok((dom, _)) => {
                if let Some(d) = dom {
                    self.read(&d);
                }
            }
            Err(e) => eprintln!("froglight: {e}"),
        }
    }

    fn compile(&mut self, view: &mut crate::view::View) -> Result<(Option<crate::scripts::Dom>, LiveSite), String> {
        view.read_again = true;
        let area = view.app_window.as_ref().and_then(|a| a.titlebar_area());
        let mut site = LiveSite::open(&self.folder, &self.page, view.bounds.w as f64, view.bounds.h as f64)?;
        site.set_titlebar_area(area);
        site.share_math_budget(view.math_budget.clone(), view.math_budget_key);
        // (Where its elements are now: a state or a tick may have given the page another tree since it was read.)
        if let Some(states) = view.page.live().filter(|_| !self.shadows) {
            self.node_element = states.element_places().into_iter().filter_map(|(e, n)| Some((n, site.js_id(e)?))).collect();
        }
        view.ticks.give(&mut site);
        let mut dom = recompile_into(&mut site, view, &self.node_element)?;
        if let Some(d) = dom.as_mut().filter(|_| !view.ticks.is_empty()) {
            d.document = site.tree_json(&view.ticks.taken_back(site.dom()), DOCUMENT);
        }
        self.compiles += 1;
        Ok((dom, site))
    }

    /// Whether this input is one the scripts' world answers and the view alone does not: a press on what acts (or in it), the
    /// key that goes to the next of them, a key or a character for the one that has the focus.
    pub fn wakes(&self, view: &mut crate::view::View, input: &crate::session::Input) -> bool {
        use crate::input::{PointerKind, keys};
        use crate::session::Input;
        if self.acting.is_empty() {
            return false;
        }
        if let Some(wakes) = self.wakes_shown(view, input) {
            return wakes;
        }
        match *input {
            Input::Button(PointerKind::Down, at, ..) => {
                view.doc.settle();
                let at = view.page_point(at.0, at.1);
                view.node_at(at.0, at.1)
                    .and_then(|n| crate::scripts::element_of(&view.page, &self.node_element, n))
                    .is_some_and(|e| self.acting.contains(&e))
            }
            Input::Key(key, action, ..) => action != keys::RELEASE && (key == keys::TAB || view.doc.focused().0.is_some()),
            Input::Text(_) => view.doc.focused().0.is_some(),
            _ => false,
        }
    }

    /// `wakes`, where the page itself knows what a press or a key does (`View::press_at`): a box is ticked and its rules
    /// follow without that world, and what nobody listens to asks for none.
    fn wakes_shown(&self, view: &mut crate::view::View, input: &crate::session::Input) -> Option<bool> {
        use crate::input::{PointerKind, keys};
        use crate::session::Input;
        use lilyframe_compiler::press::Press;
        view.ticks.itself = !self.shadows && self.compiled.is_none();
        match *input {
            Input::Button(PointerKind::Down, at, ..) => {
                view.doc.settle();
                let at = view.page_point(at.0, at.1);
                Some(view.press_at(view.node_at(at.0, at.1)?)? == Press::Document)
            }
            Input::Key(key, action, ..) if action != keys::RELEASE && key != keys::TAB => {
                let does = view.key_at(view.doc.focused().0?)?;
                // (Enter sends the form of a field, the arrows choose among the radio buttons of a group.)
                let more = matches!(key, keys::ENTER | keys::KP_ENTER | keys::LEFT | keys::RIGHT | keys::UP | keys::DOWN);
                Some(does == Press::Document || more && matches!(does, Press::Tick(_)))
            }
            Input::Text(_) => Some(view.key_at(view.doc.focused().0?)? == Press::Document),
            _ => None,
        }
    }

    /// What its scripts' world starts from: its DOM and its site. The page stays the one shown, its nodes, its animations
    /// and its scroll with it; only one whose DOM is not all here is read again and compiled.
    pub fn wake(mut self, view: &mut crate::view::View) -> Result<(crate::scripts::Dom, Option<LiveSite>), String> {
        view.ticks.itself = false;
        if let Some(dom) = self.compiled.take() {
            return Ok((dom, None));
        }
        if !self.shadows
            && !view.recompile_wanted
            && let Some(states) = view.page.live().filter(|states| states.holds_all())
        {
            let mut site = LiveSite::shown(&self.folder, &self.page, states, view.bounds.w as f64, view.bounds.h as f64)?;
            site.set_titlebar_area(view.app_window.as_ref().and_then(|a| a.titlebar_area()));
            site.share_math_budget(view.math_budget.clone(), view.math_budget_key);
            site.set_gutters(&view.options.scrollbar);
            let dom = site.dom_shown(states, &view.ticks);
            // (The places the scripts' side would follow are these, as they are now.)
            view.pending_element_places = None;
            return Ok((dom, Some(site)));
        }
        let (dom, site) = self.compile(view)?;
        Ok((dom.ok_or("the page read again has no DOM")?, Some(site)))
    }
}

/// A page of a site, kept to be compiled again.
pub struct LiveSite {
    options: CompileOptions,
    root: String,
    /// The page's folder (its scripts' files are found from there), its address (`location.href`).
    directory: String,
    href: String,
    /// An iframe's page: the box it fills is the frame's (a transparent canvas; no scrolling with `scrolling="no"`).
    frame: Option<bool>,
    /// The compiler's DOM (scripts change it), each element they change noted.
    dom: TrackedDom,
    /// How many times its DOM was handed to a compilation (the states made from it follow it from there).
    epoch: u64,
    /// Each DOM node's id, as the JS bridge knows it, and back.
    ids: HashMap<ElementId, i32>,
    by_id: HashMap<i32, ElementId>,
    width: f64,
    height: f64,
    /// How many times the page was compiled.
    pub compiles: u32,
    /// What the records applied since the page was last compiled or its changes compiled into it changed.
    changes: DomChanges,
    /// The nodes the records took out of the tree since the last `reclaim` (some put back since).
    detached: Vec<ElementId>,
    /// The bridge's ids this side stopped answering to without freeing their element (`take_forgotten`): a text node
    /// whose element a `textContent` assignment kept for the new text.
    forgotten: Vec<i32>,
    /// What the batch's records did, for `reconcile`: each element's children before the batch changed them, the
    /// elements the batch made, and the elements whose texts it changed in place.
    batch: Batch,
    /// The constructed style sheets the page's scripts adopted (`Record::Sheet`), by their numbers.
    constructed: HashMap<i32, std::sync::Arc<str>>,
    /// Those each shadow root (by its host), or the document, adopted, in order.
    adopted: HashMap<ElementId, Vec<i32>>,
    /// How many times its scripts opened a modal dialog or a popover: the order of the last one in the top layer.
    opened: u32,
}

/// What a batch of records did, for `LiveSite::reconcile`.
#[derive(Default)]
struct Batch {
    children_before: HashMap<ElementId, Vec<ElementId>>,
    made: HashSet<ElementId>,
    texts_changed: HashSet<ElementId>,
    /// The ids the elements the batch's inserts found again had, and those they have now (`LiveSite::insert_found`).
    renamed: Vec<(i32, i32)>,
}

/// The elements whose subtrees are never given another's: what they hold is more than their attributes say (a field's
/// value, a canvas's picture, a frame's page, a sheet's or a script's text).
fn holds_more_than_attributes(e: &Element) -> bool {
    matches!(
        e.tag.as_str(),
        "input" | "textarea" | "select" | "option" | "canvas" | "iframe" | "frame" | "video" | "audio" | "object" | "embed" | "style" | "link" | "script" | "template" | "slot" | "dialog" | "details"
    )
}


/// The colour under a window's page that paints no canvas of its own (RRGGBBAA): white, as Chromium's, unless the host
/// says otherwise (`set_window_canvas`: FrogLight's `--frames-out`, transparent, as a CEF windowless browser paints a
/// page without a background). An iframe's stays transparent.
static WINDOW_CANVAS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0xFFFF_FFFF);

/// The colour under the window's pages from now on (`WINDOW_CANVAS`).
pub fn set_window_canvas(rgba: u32) {
    WINDOW_CANVAS.store(rgba, std::sync::atomic::Ordering::Relaxed);
}

/// The colour under the page the calls are for: `WINDOW_CANVAS`, none for a view's clear page (`electron::clear_page`).
fn window_canvas() -> u32 {
    if crate::electron::clear_page() { 0 } else { WINDOW_CANVAS.load(std::sync::atomic::Ordering::Relaxed) }
}

/// A file's address: `file:///` and its path in forward slashes, `file:///C:/site/page.html` on Windows and
/// `file:///Users/me/site/page.html` on macOS and Linux (a path there starts with its slash: `file:///` and it made
/// `file:////Users/...`, whose addresses the host's site files did not match, so a site's bytecode was never used).
pub fn file_href(file: &str) -> String {
    let path = file.replace('\\', "/");
    format!("file://{}{path}", if path.starts_with('/') { "" } else { "/" })
}

/// A top page's address (its scripts' `location`, what their relative addresses are read against): its file's, query
/// and fragment kept; but a file that stands for an address of an Electron app's own scheme (an answer of its handler the
/// main process kept, `site::set_scheme_site`) is that address, the one the window was asked to load when it is that
/// page: the page's `fetch("/api/…")` then goes to the app's handler, as in Electron.
pub fn page_href(file: &str, rest: &str) -> String {
    match lilyframe_compiler::site::scheme_site_address(file) {
        Some(address) => crate::electron::initial_address_for(&address).unwrap_or_else(|| format!("{address}{rest}")),
        None => format!("{}{rest}", file_href(file)),
    }
}

/// A file the content names (a page, an iframe's page, a `<script src>`) read from the site in `root`: only when it is
/// inside it by `site::within_root`, the one rule of confinement (by component, links and junctions resolved, no
/// alternate stream nor trimmed name). Any failure, outside the site or missing or unreadable, is the same error: what
/// is outside is never touched, and a page cannot tell it from what is not there. The security audit of 2026-11-25:
/// H2, `<script src="../outside/secret.js">` (and a junction of the site's) ran a file of anywhere; V1, a bundle's
/// iframe read any file its record named.
pub fn read_site_file(root: &str, file: &str) -> std::io::Result<Vec<u8>> {
    let missing = || std::io::Error::new(std::io::ErrorKind::NotFound, "not a file of the site");
    // (A root that is no site's folder, `.` above all, confines nothing: nothing is read. The host-live audit's R1.)
    let Some(root) = crate::files::site_root(root) else { return Err(missing()) };
    if !lilyframe_compiler::site::within_root(&root, file) {
        return Err(missing());
    }
    lilyframe_compiler::held::read(file).map_err(|_| missing())
}

/// The text of a page's document, or an iframe's, its fonts kept as it is (`keep::fonts_of`).
fn read_document(root: &str, file: &str) -> Result<String, String> {
    let text = decode_text(&read_site_file(root, file).map_err(|e| format!("{file}: {e}"))?);
    lilyframe_compiler::keep::fonts_of(file, &text);
    Ok(text)
}

/// Only accept the four sections emitted by Bundle::write_page. A page
/// picture cannot introduce scripts, state deltas, media or an alternate DOM.
fn prepared_nodes(bytes: &[u8]) -> Option<Bundle> {
    use crate::bundle::Reader;
    if bytes.len() > 96 << 20 {
        return None;
    }
    let mut r = Reader::new(bytes);
    if r.bytes(8)? != b"LFBUNDLE" || r.u32()? != crate::bundle::VERSION || r.u32()? != 0 {
        return None;
    }
    for (tag, limit) in [(b"META", 16), (b"FACE", 1024), (b"NODE", 65536), (b"IMGS", 0), (b"END\0", 0)] {
        if r.bytes(4)? != tag || r.u32()? != 0 {
            return None;
        }
        let length = usize::try_from(r.u64()?).ok()?;
        let body = r.bytes(length)?;
        if tag == b"END\0" {
            if !body.is_empty() {
                return None;
            }
        } else if Reader::new(body).u32()? > limit || (tag == b"IMGS" && body.len() != 4) {
            return None;
        }
    }
    if !r.done() {
        return None;
    }
    let mut bundle = Bundle::parse(bytes).ok()?;
    for (_, file) in &mut bundle.faces {
        if let Some(own) = lilyframe_compiler::told_face::platform_face(file) {
            *file = platform_faces().get(own)?.clone();
        }
    }
    if !static_records(&bundle) {
        return None;
    }
    Some(bundle)
}

/// Never open an address or font file chosen by a stored record. The only
/// faces allowed here are exact entries of this machine's font catalogue.
fn static_records(bundle: &Bundle) -> bool {
    let faces = platform_faces();
    let platforms = |(name, file): &(String, String)| {
        let key = if name.is_empty() { "times new roman" } else { name.as_str() };
        faces.get(key).map_or("", String::as_str) == file && (name.is_empty() || !file.is_empty())
    };
    bundle.faces.iter().all(platforms) && static_nodes(bundle)
}

/// `static_records`, whatever files its faces have.
fn static_nodes(bundle: &Bundle) -> bool {
    if bundle.page_scrollbar.is_some() || !bundle.images.is_empty() || bundle.nodes.is_empty()
        || bundle.nodes.len() > 65536 || bundle.faces.first().is_none_or(|(name, _)| !name.is_empty())
        || bundle.meta.keys().any(|k| !matches!(k.as_str(), "viewport.width" | "viewport.height" | "states" |
            "overscroll-y" | "window.border" | "window.border.inactive" | "window.radius"))
    {
        return false;
    }
    let mut stack = Vec::new();
    for (i, (parent, bytes)) in bundle.nodes.iter().enumerate() {
        while stack.last().is_some_and(|p| p != parent) {
            stack.pop();
        }
        if (i == 0 && *parent != -1) || (i != 0 && stack.is_empty()) || stack.len() >= lilyframe_compiler::record::CORE_MAX_DEPTH {
            return false;
        }
        stack.push(i as i32);
        if !static_record(bytes, i == 0) {
            return false;
        }
    }
    true
}

/// Filter tags *before* decoding the general NODE format. In particular
/// reject recursive image layers, cursor image lists, animations, controls
/// and all location-bearing properties without following their counts.
fn static_record(bytes: &[u8], root: bool) -> bool {
    use crate::page::prop;
    let Some(props) = crate::page::props(bytes) else { return false };
    let mut seen = 0u128;
    for (tag, body) in props {
        if tag >= 128 || (seen & (1u128 << tag)) != 0 {
            return false;
        }
        seen |= 1u128 << tag;
        match tag {
            prop::STYLE if body.len() == crate::style::STYLE_SIZE => {}
            prop::FLAGS if body.len() == 4 => {}
            prop::CURSOR if body.len() == 5 && body[1..] == [0; 4] => {}
            prop::TEXT | prop::TEXT_STYLE | prop::STRUT | prop::NAME | prop::TAG | prop::LABEL | prop::Z_INDEX |
            prop::OUTLINE | prop::GRID | prop::GRID_PLACEMENT | prop::BORDER_SIDES | prop::CORNER_RADIUS |
            prop::RADII_PERCENT | prop::RADII_Y_PERCENT | prop::SELECTION | prop::GROUP_OPACITY | prop::VISIBILITY |
            prop::TEXT_OVERFLOW | prop::BACKGROUND_CLIP | prop::BOX_SHADOW | prop::TEXT_SHADOW | prop::DECORATION_RGBA |
            prop::DECORATION_STYLE | prop::UNDERLINE_OFFSET | prop::DECORATION_THICKNESS | prop::SCROLLBAR => {}
            _ => return false,
        }
    }
    let required = (1u128 << prop::STYLE) | (1u128 << prop::FLAGS);
    if seen & required != required {
        return false;
    }
    crate::page::Node::from_record(bytes).is_some_and(|n| !n.click && (!root || n.name.as_deref() == Some("#viewport")))
}

/// A conservative allow-list for the first page. The build separately
/// checks the compiled cascade (including linked sheets) and every NODE.
fn static_document(dom: &Dom) -> bool {
    nodes_and_self(dom, DOCUMENT).into_iter().all(|i| {
        let e = &dom[i];
        let inert = match e.tag.as_str() {
            "#document" | "#text" | "html" | "head" | "body" | "title" | "style" | "div" | "span" |
            "main" | "article" | "header" | "footer" | "nav" | "aside" | "section" | "figure" | "figcaption" |
            "p" | "br" | "hr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre" | "code" | "b" | "strong" |
            "i" | "em" | "small" | "s" | "u" | "mark" | "blockquote" | "ol" | "ul" | "li" | "dl" | "dt" | "dd" => true,
            "meta" => !e.has_attr("http-equiv"),
            "link" => e.attr("rel") == Some("stylesheet") && e.attr("href").is_some_and(|href| {
                !href.is_empty() && !href.starts_with("//") && !href.contains([':', '\\', '\0']) && !href.split('/').any(|p| p == "..")
            }),
            _ => false,
        };
        inert && !e.attributes.iter().any(|(name, _)| {
            name.starts_with("on") || matches!(name.as_str(), "contenteditable" | "autofocus" | "tabindex" | "draggable" | "popover" | "src" | "srcdoc")
        })
    })
}

impl LiveSite {
    /// Reads the page `page` of the site in `folder` for a window of `width` by `height`.
    pub fn open(folder: &str, page: &str, width: f64, height: f64) -> Result<LiveSite, String> {
        // A page with a query or a fragment (`workbench.html?folder=...`): its file, and its address with them.
        LiveSite::open_with(folder, page, width, height, |root, page, file, options| {
            crate::prepared::page_document(root, page, options.xhtml, options.scripting, || read_document(root, file))
        })
    }

    /// The site of a page shown already, its DOM the one its states keep (`LiveStates::holds_all`): neither its file read
    /// again nor its page compiled, and what its scripts change is compiled into the page as it is.
    fn shown(folder: &str, page: &str, states: &LiveStates, width: f64, height: f64) -> Result<LiveSite, String> {
        let mut live = LiveSite::open_with(folder, page, width, height, |_, _, _, _| Ok(states.page.dom.clone()))?;
        (live.epoch, live.compiles) = (states.epoch, 1);
        Ok(live)
    }

    fn open_with(
        folder: &str,
        page: &str,
        width: f64,
        height: f64,
        read: impl FnOnce(&str, &str, &str, &CompileOptions) -> Result<Dom, String>,
    ) -> Result<LiveSite, String> {
        let (page, rest) = page.find(['?', '#']).map_or((page, ""), |i| page.split_at(i));
        let (options, file) = site_options(folder, page, desktop_options(width, height));
        let root = lilyframe_compiler::site::full_path(folder);
        let dom = read(&root, page, &file, &options)?;
        let directory = file.rsplit_once('\\').map_or("", |d| d.0).to_string();
        let href = page_href(&file, rest);
        Ok(LiveSite::from_dom(options, root, directory, href, dom, None, width, height))
    }

    /// The page an iframe shows, for a frame of `width` by `height` (`LilyIframePages.Compile`): its `srcdoc`, in
    /// standards mode, its addresses starting in its parent page's folder `directory`; else the site's file `file`
    /// names (absolute); None for neither (an empty frame, as `about:blank`). `root` is the site's folder. `rest` is
    /// the query and the fragment its `src` gives the file (`?id=1#top`, `""` for none): they stay in its address, as a
    /// top page's (`open`), for its scripts' `location`.
    #[allow(clippy::too_many_arguments)]
    pub fn open_frame(
        root: &str,
        directory: &str,
        srcdoc: Option<&str>,
        file: Option<&str>,
        rest: &str,
        no_scrolling: bool,
        width: f64,
        height: f64,
        math_budget: Option<(std::rc::Rc<lilyframe_compiler::compiler::MathBudget>, u64)>,
    ) -> Result<Option<LiveSite>, String> {
        let (width, height) = (width.max(1.0), height.max(1.0));
        let root = lilyframe_compiler::site::full_path(root);
        let base = desktop_options(width, height);
        if let Some(html) = srcdoc {
            let directory = lilyframe_compiler::site::full_path(directory);
            let options = CompileOptions { standards_mode: Some(true), math_budget, ..page_options(&root, &directory, base) };
            return Ok(Some(LiveSite::from_html(options, root, directory, "about:srcdoc".into(), html, Some(no_scrolling), width, height)));
        }
        let Some(file) = file else { return Ok(None) };
        let file = lilyframe_compiler::site::full_path(file);
        // A file of the site only: the one a bundle's record names is the bundle's word (V1 of the audit of 2026-11-25).
        let text = read_document(&root, &file)?;
        let directory = file.rsplit_once('\\').map_or("", |d| d.0).to_string();
        // An XHTML file is read as XML; a srcdoc is HTML, whatever the page around it (the C# LilyIframePages, a7577b4c).
        let xhtml = lilyframe_compiler::site::is_xhtml(&file);
        let options = CompileOptions { xhtml, math_budget, ..page_options(&root, &directory, base) };
        // (A file that stands for an address, a page from the web's or an app scheme's (`site::set_scheme_site`), is that
        // address: a frame of `https://a.example` at `/frame.html` is `https://a.example/frame.html`, not a file: page.)
        let href = match lilyframe_compiler::site::scheme_site_address(&file) {
            Some(address) => format!("{address}{rest}"),
            None => format!("{}{rest}", file_href(&file)),
        };
        Ok(Some(LiveSite::from_html(options, root, directory, href, &text, Some(no_scrolling), width, height)))
    }

    /// The page a `data:` iframe shows (`frames::data_kind`): its decoded text `html` (XHTML read as XML), at its address
    /// `href` (the data: URL), for a frame of `width` by `height`, in the mode its doctype gives (not a srcdoc's
    /// standards mode). Its relative addresses are looked for in its parent page's folder `directory`, where Chromium's
    /// resolve to nothing (a data: URL is no base for them).
    #[allow(clippy::too_many_arguments)]
    pub fn open_data_frame(
        root: &str,
        directory: &str,
        html: &str,
        xhtml: bool,
        href: &str,
        no_scrolling: bool,
        width: f64,
        height: f64,
        math_budget: Option<(std::rc::Rc<lilyframe_compiler::compiler::MathBudget>, u64)>,
    ) -> LiveSite {
        let (width, height) = (width.max(1.0), height.max(1.0));
        let root = lilyframe_compiler::site::full_path(root);
        let directory = lilyframe_compiler::site::full_path(directory);
        let options = CompileOptions { xhtml, math_budget, ..page_options(&root, &directory, desktop_options(width, height)) };
        LiveSite::from_html(options, root, directory, href.to_owned(), html, Some(no_scrolling), width, height)
    }

    /// The page of an iframe from the web whose document the main process loaded (`electron::ask_frame`): its file
    /// `file`, kept in the folder `root` that stands for its origin (`site::set_scheme_site`), at the address `href` it
    /// ended at (query and fragment kept), for a frame of `width` by `height`. Its files are its origin's, asked of the
    /// main process by address as the page's are.
    #[allow(clippy::too_many_arguments)]
    pub fn open_web_frame(
        root: &str,
        file: &str,
        href: &str,
        no_scrolling: bool,
        width: f64,
        height: f64,
        math_budget: Option<(std::rc::Rc<lilyframe_compiler::compiler::MathBudget>, u64)>,
    ) -> Result<LiveSite, String> {
        let (width, height) = (width.max(1.0), height.max(1.0));
        let root = lilyframe_compiler::site::full_path(root);
        let file = lilyframe_compiler::site::full_path(file);
        let text = read_document(&root, &file)?;
        let directory = file.rsplit_once('\\').map_or("", |d| d.0).to_string();
        let options = CompileOptions { math_budget, ..page_options(&root, &directory, desktop_options(width, height)) };
        Ok(LiveSite::from_html(options, root, directory, href.to_owned(), &text, Some(no_scrolling), width, height))
    }

    #[allow(clippy::too_many_arguments)]
    fn from_html(
        options: CompileOptions,
        root: String,
        directory: String,
        href: String,
        text: &str,
        frame: Option<bool>,
        width: f64,
        height: f64,
    ) -> LiveSite {
        // As a browser running scripts reads it (a noscript's content raw text), as the C# compiler does.
        let dom = crate::prepared::document(text, options.xhtml, options.scripting);
        LiveSite::from_dom(options, root, directory, href, dom, frame, width, height)
    }

    #[allow(clippy::too_many_arguments)]
    fn from_dom(
        options: CompileOptions,
        root: String,
        directory: String,
        href: String,
        mut dom: Dom,
        frame: Option<bool>,
        width: f64,
        height: f64,
    ) -> LiveSite {
        // The device's data-platform and data-form-factor on the root, when the app's host asked for them.
        lilyframe_compiler::device::mark_root(&mut dom);
        let base_resolve = options.resolve_image.clone();
        let base_size = options.image_size.clone();
        let resolve_image: lilyframe_compiler::compiler::ResolveFn = std::rc::Rc::new(move |src: &str| {
            let address = base_resolve.as_ref().and_then(|r| r(src)).or_else(|| crate::images::resolve_live_image(src));
            // (The image trace: a picture the page names that the compiler cannot draw, a grey box in its place; the
            // node names no picture then, so the view's lines never show it.)
            if address.is_none() && !lilyframe_compiler::site::picture_coming() {
                crate::images::trace_image!(
                    "unresolved",
                    src,
                    "{}: named by the page, but no file nor picture for it (its box grey, or its alternative text, in its place)",
                    crate::images::traced(src)
                );
            }
            address
        });
        let image_size: lilyframe_compiler::compiler::ImageSizeFn = std::rc::Rc::new(move |src: &str| {
            base_size.as_ref().and_then(|s| s(src)).or_else(|| crate::images::live_image_size(src))
        });
        let image_rows: lilyframe_compiler::compiler::ImageRowsFn = {
            let (resolve, root, framed) = (resolve_image.clone(), root.clone(), frame.is_some());
            let pictures = crate::images::ShapePictures::default();
            std::rc::Rc::new(move |src: &str, threshold| pictures.rows(&resolve(src)?, threshold, &root, framed))
        };
        // Its stylesheets parsed once: each compilation after the scripts' changes starts from the last one's; its
        // compilation kept, for the scripts' changes to be compiled into its tree (`LiveStates::restructure`).
        // Its selectors' matching counted over its compilations and restyles together, in one window (the audit of
        // 2026-11-25, N-1: each compilation began a second of its own); refused once one goes past its budget.
        let options = CompileOptions {
            cascade_seed: Some(std::rc::Rc::new(std::cell::RefCell::new(Default::default()))),
            keep_compilation: true,
            sparse_hidden: std::env::var_os("LF_DENSE_HIDDEN").is_none(),
            match_window: Some(Default::default()),
            // (The view tells which are near: `View::ask_near_pictures`.)
            lazy_images: options.scripting.then(Default::default),
            resolve_image: Some(resolve_image),
            image_size: Some(image_size),
            image_rows: Some(image_rows),
            ..options
        };
        let mut live = LiveSite {
            options,
            root,
            directory,
            href,
            frame,
            dom: TrackedDom { dom, touched: Vec::new(), free: Vec::new() },
            epoch: 0,
            ids: HashMap::new(),
            by_id: HashMap::new(),
            width,
            height,
            compiles: 0,
            changes: DomChanges::default(),
            detached: Vec::new(),
            forgotten: Vec::new(),
            batch: Batch::default(),
            constructed: HashMap::new(),
            adopted: HashMap::new(),
            opened: 0,
        };
        // Ids in document order, the document 0 (the C# bundle writer's numbering).
        let mut next = 1;
        for n in nodes_and_self(&live.dom, DOCUMENT) {
            let id = if n == DOCUMENT { 0 } else { next };
            if n != DOCUMENT {
                next += 1;
            }
            live.ids.insert(n, id);
            live.by_id.insert(id, n);
        }
        live
    }

    /// The site's folder.
    pub fn root(&self) -> &str {
        &self.root
    }

    /// The page's address (its scripts' `location.href`).
    pub fn href(&self) -> &str {
        &self.href
    }

    /// Whether the page is compiled for a dark colour scheme (`prefers-color-scheme`): its options' choice, else the
    /// system's, as the compiler answers its media queries.
    pub fn color_scheme_dark(&self) -> bool {
        self.options.color_scheme_dark.unwrap_or_else(lilyframe_compiler::site::platform_dark)
    }

    /// The colour scheme the page is compiled for from now on (the system's theme changed).
    pub fn set_color_scheme(&mut self, dark: bool) {
        self.options.color_scheme_dark = Some(dark);
    }

    /// The web app manifest the page links (`<link rel="manifest">`), if any.
    pub fn app_manifest(&self) -> Option<crate::app_window::AppManifest> {
        crate::app_window::manifest_of(&self.dom, &self.directory, &self.root)
    }

    /// The title bar area of the window's Window Controls Overlay the page is compiled for from now on
    /// (`env(titlebar-area-*)`); None without one.
    pub fn set_titlebar_area(&mut self, area: Option<lilyframe_compiler::compiler::TitlebarArea>) {
        self.options.titlebar_area = area;
    }

    /// The page's folder (an iframe's srcdoc page: its parent page's).
    pub fn directory(&self) -> &str {
        &self.directory
    }

    /// The window the page is compiled for from now on (it was resized).
    pub fn set_viewport(&mut self, width: f64, height: f64) {
        if width > 0.0 && height > 0.0 {
            (self.width, self.height) = (width, height);
        }
    }

    /// The page's share of MathML assembly glyphs: the budget it shares with its frames, and its key in it.
    pub fn share_math_budget(&mut self, budget: std::rc::Rc<lilyframe_compiler::compiler::MathBudget>, key: u64) {
        self.options.math_budget = Some((budget, key));
    }

    /// The room the window's scrollbar takes beside the page, and a thin bar's (`scrollbar-width: thin`), as the
    /// scrollbar style the page is shown with leaves it: none for an overlay bar (macOS). The C# host compiles with its
    /// style's `Gutter` and `Thin().Gutter` alike (LilyFrameDesktop); without this the page kept the default 15 px and
    /// a centred page sat 7 px left of Edge's with `--scrollbar macos`.
    pub fn set_gutters(&mut self, style: &crate::scrollbar::ScrollbarStyle) {
        self.options.scrollbar_width = style.gutter as f64;
        self.options.thin_scrollbar_width = style.thin_gutter() as f64;
    }

    /// The page compiled from its DOM as it is now, as a bundle (in memory): its nodes in their window, the fonts they
    /// use, and its DOM for its scripts.
    pub fn compile(&mut self) -> Result<Bundle, String> {
        if self.compiles == 0 && self.frame.is_none() && self.changes.is_empty() && self.dom.touched.is_empty()
            && let Some(cache) = crate::prepared::archive()
            && cache.stage() == crate::prepared::Stage::Packed
            && cache.of_site(&self.root)
            && let Some(bundle) = self.open_prepared(cache)
        {
            return Ok(bundle);
        }
        self.compile_inspected(|_| {})
    }

    /// Whether the page is one of those that change by nothing of their own, opened as a window's page is.
    fn opens_still(&self, dom: &Dom) -> bool {
        // A prebuilt page's text runs were split for the system fonts. A custom face
        // may cover only some sequences and must be applied before that split.
        let o = &self.options;
        crate::font_fallback::emoji_file().is_none() && !o.xhtml && o.scripting && o.keep_compilation && o.states && o.best_effort
            && o.stylesheets.is_empty() && o.root_id.is_none() && o.standards_mode.is_none() && o.small_viewport.is_none()
            && o.large_viewport.is_none() && o.titlebar_area.is_none() && static_document(dom)
    }

    /// Only used by LiveSite::open, whose site callbacks come from the
    /// current platform. Files inside the build directory are never inputs.
    fn prepared_inputs(&self, dom: &Dom, document: &str, picture: &[u8]) -> Option<Vec<u8>> {
        if !self.opens_still(dom) || !lilyframe_compiler::site::site_faces().is_empty() {
            return None;
        }
        let o = &self.options;
        let mut data = b"LFEL\x03".to_vec();
        let canvas = window_canvas();
        data.extend_from_slice(&canvas.to_le_bytes());
        data.push(self.color_scheme_dark() as u8 | (lilyframe_compiler::motion_preference::reduced_motion() as u8) << 1);
        for value in [self.width, self.height, o.scrollbar_width, o.thin_scrollbar_width] {
            if !value.is_finite() {
                return None;
            }
            data.extend_from_slice(&value.to_le_bytes());
        }
        // These are stale-input checks within an archive. All file and
        // node references are validated independently of these stamps.
        // (The screen's density apart: a page that depends on it says which it was made for, after these.)
        let device = lilyframe_compiler::device::Device { pixel_ratio: 1.0, ..lilyframe_compiler::device::get() };
        let platform = format!("{device:?}/{:?}/{:?}", o.platform, o.weight_matching);
        let mut families = platform_faces().keys().map(String::as_str).collect::<Vec<_>>();
        families.sort_unstable();
        let family_names = families.join("\0");
        for bytes in [document.as_bytes(), picture, platform.as_bytes(), family_names.as_bytes()] {
            data.extend_from_slice(&crate::bytecode::fnv1a64(bytes).to_le_bytes());
        }
        Some(data)
    }

    fn open_prepared(&mut self, cache: crate::prepared::Cache) -> Option<Bundle> {
        use crate::prepared::Part;
        let eligibility = cache.load(Part::Page, b"eligibility")?;
        let picture = cache.load(Part::Page, &[])?;
        let mut dom = self.dom.dom.clone();
        lilyframe_compiler::compiler::mark_platform(&mut dom, &self.options);
        let document = self.tree_json(&dom, DOCUMENT);
        let inputs = self.prepared_inputs(&dom, &document, &picture)?;
        let mut reader = crate::bundle::Reader::new(eligibility.strip_prefix(inputs.as_slice())?);
        let ratio = Some(reader.f64()?).filter(|&r| r != 0.0);
        // (None: styled for any that has a CSS pixel cover whole pixels of the screen.)
        let screen = lilyframe_compiler::device::get().pixel_ratio;
        if ratio.map_or(screen.fract() != 0.0, |r| r != screen) {
            return None;
        }
        let mut bundle = prepared_nodes(&picture)?;
        if bundle.meta_f64("viewport.width") != Some(self.width) || bundle.meta_f64("viewport.height") != Some(self.height) {
            return None;
        }
        let count = reader.u32()? as usize;
        if count == 0 || count > self.ids.len() || count > bundle.nodes.len() {
            return None;
        }
        let mut map = Vec::with_capacity(count);
        let mut elements = Vec::with_capacity(count);
        let mut seen = HashSet::new();
        let mut prior = 0;
        for _ in 0..count {
            let id = reader.i32()?;
            let place = reader.i32()?;
            let element = *self.by_id.get(&id)?;
            if id <= prior || place <= 0 || place as usize >= bundle.nodes.len() || dom[element].is_text() || !seen.insert(place) {
                return None;
            }
            prior = id;
            elements.push((element, place as usize));
            map.push((id, place));
        }
        if !reader.done() {
            return None;
        }
        let border = lilyframe_compiler::compiler::WindowBorder {
            active: bundle.meta_rgba("window.border"),
            inactive: bundle.meta_rgba("window.border.inactive"),
            radius: bundle.meta_f64("window.radius").map(|v| v as f32),
        };
        let mut page = CompiledPage::default();
        page.dom = dom.clone();
        page.viewport = Some(lilyframe_compiler::compiler::CompiledViewport { window_border: border, ..Default::default() });
        let options = CompileOptions {
            viewport_width: self.width,
            viewport_height: self.height,
            color_scheme_dark: Some(self.color_scheme_dark()),
            pixel_ratio: ratio,
            less_motion: Some(lilyframe_compiler::motion_preference::reduced_motion()),
            ..self.options.clone()
        };
        let canvas = window_canvas();
        self.epoch += 1;
        self.compiles += 1;
        self.dom.dom = dom;
        let mut states = LiveStates::placed(page, Placement::default(), self.epoch);
        states.deferred = Some(Box::new(Deferred { options, canvas, archive: cache, elements, ratio }));
        bundle.live = Some(states);
        bundle.dom = Some(crate::scripts::Dom { href: self.href.clone(), document, map, sources: HashMap::new() });
        Some(bundle)
    }

    /// `compile`, the compiled page shown to `inspect` before it becomes the bundle: a bench reads there what the
    /// compiler approximated and each element's display (by the ids of `dom`), without compiling the page twice.
    pub fn compile_inspected(&mut self, inspect: impl FnOnce(&CompiledPage)) -> Result<Bundle, String> {
        let mut dom = std::mem::take(&mut self.dom.dom);
        // A page with declarative shadow roots is compiled as its flat tree (`compile_dom`): the site keeps its DOM as read,
        // for its scripts, which attach them as they start.
        lilyframe_compiler::compiler::mark_platform(&mut dom, &self.options);
        let read = (!self.options.xhtml && lilyframe_compiler::html::has_declarative_shadows(&dom)).then(|| dom.clone());
        let mut page = compile_dom(dom, CompileOptions { viewport_width: self.width, viewport_height: self.height, ..self.options.clone() });
        inspect(&page);
        self.compiles += 1;
        // (The states this compilation makes copy its DOM: what was touched before is in it.)
        self.epoch += 1;
        let archive = if self.compiles == 1 && self.frame.is_none() {
            crate::prepared::archive().filter(|s| s.stage() == crate::prepared::Stage::Build)
        } else {
            None
        };
        let eligible = archive.is_some() && page.can_defer_styles();
        let ratio = page.pixel_ratio_asked().unwrap_or(0.0);
        let dom = read.unwrap_or_else(|| std::mem::take(&mut page.dom));
        let bundle = self.bundle(page, &dom);
        if let (Some(cache), Ok(b)) = (archive, &bundle) {
            let told = crate::bundle::told_faces(&b.faces);
            if cache.wants_picture() {
                cache.picture(match &told {
                    Ok(faces) => Ok((b.write_page_with(faces, &b.nodes), eligible && self.opens_still(&dom) && static_nodes(b))),
                    Err(face) => Err(format!("its font '{face}' is the page's own")),
                });
            }
            let inputs = b.dom.as_ref().filter(|_| eligible && static_records(b)).zip(told.ok()).and_then(|(d, faces)| {
                let picture = b.write_page_with(&faces, &b.nodes);
                Some((d, self.prepared_inputs(&dom, &d.document, &picture)?, picture))
            });
            // (A page that is compiled again as it opens has no use for its records, ten times its HTML or more: read, checked
            // and thrown away at each opening; nor for its faces, found again then. Its root alone keeps the file one of the
            // format. A host that compiles nothing has the whole picture, above.)
            let (inputs, picture) = match inputs {
                Some((script_dom, data, picture)) => (Some((script_dom, data)), picture),
                None => (None, b.write_page_with(&[], &b.nodes[..1])),
            };
            cache.save(crate::prepared::Part::Page, &[], &picture);
            if let Some((script_dom, mut data)) = inputs {
                data.extend_from_slice(&ratio.to_le_bytes());
                data.extend_from_slice(&(script_dom.map.len() as u32).to_le_bytes());
                for (id, place) in &script_dom.map {
                    data.extend_from_slice(&id.to_le_bytes());
                    data.extend_from_slice(&place.to_le_bytes());
                }
                cache.save(crate::prepared::Part::Page, b"eligibility", &data);
            }
        }
        // (The places freed stay free: the compilation reads the tree from the document, where none is.)
        self.dom = TrackedDom { dom, touched: Vec::new(), free: std::mem::take(&mut self.dom.free) };
        bundle
    }

    /// Frees the elements the records took out of the document and left out, with all under them, once the page's
    /// compilation took them out of its tree (`restructure`, or compiled again): their places go to the elements made
    /// next, their ids are forgotten, and `states` (the page's, if it has some) forget them. Returns the bridge's ids of
    /// the nodes freed (the host's maps keyed by them let them go).
    ///
    /// A browser keeps a node taken out as long as its script holds it, and lays out again one put back; the bridge
    /// sends a node put back whole (`materialize`), so the host needs nothing of it meanwhile. Without this, every node a
    /// script took out stayed in the host's DOM, in the states' copy of it, and in the compilation's maps, as long as
    /// the page: Scalpel's tables, written again each second, grew FrogLight by some 100 MB an hour.
    pub fn reclaim(&mut self, mut states: Option<&mut LiveStates>) -> Vec<i32> {
        let mut roots = std::mem::take(&mut self.detached);
        // (One taken out twice is freed once.)
        roots.sort_unstable();
        roots.dedup();
        let mut freed_ids = Vec::new();
        let mut freed = Vec::new();
        for root in roots {
            // Put back since, or freed already, or the document.
            if root == DOCUMENT || root >= self.dom.nodes.len() || self.dom.is_free(root) || self.dom[root].parent.is_some() {
                continue;
            }
            let start = freed.len();
            let mut stack = vec![root];
            while let Some(e) = stack.pop() {
                freed.push(e);
                stack.extend(self.dom[e].held());
            }
            // Still drawn, by the compilation's map (a compilation that kept its old tree): tried again next time.
            if states.as_ref().is_some_and(|s| s.page.draws_any(&freed[start..])) {
                freed.truncate(start);
                self.detached.push(root);
            }
        }
        for &e in &freed {
            if let Some(id) = self.ids.remove(&e) {
                self.by_id.remove(&id);
                freed_ids.push(id);
            }
            self.adopted.remove(&e);
            self.dom.free(e);
        }
        if let Some(s) = states.as_mut() {
            s.page.forget_elements(&freed);
            s.forget_asleep(&freed);
        }
        freed_ids
    }

    /// The bridge's ids this side no longer answers to since the last call, their elements kept for other nodes (the
    /// host's maps keyed by them let them go, as for `reclaim`'s).
    pub fn take_forgotten(&mut self) -> Vec<i32> {
        std::mem::take(&mut self.forgotten)
    }

    /// How many elements the site's DOM holds in all, freed places included, and how many of them are free.
    pub fn dom_slots(&self) -> (usize, usize) {
        (self.dom.nodes.len(), self.dom.free.len())
    }

    /// An iframe's page: its iframe's `scrolling="no"` set or taken off, taken with its next compilation. (Nothing for
    /// a page that is no iframe's.)
    pub(crate) fn set_frame_scrolling(&mut self, no_scrolling: bool) {
        if self.frame.is_some() {
            self.frame = Some(no_scrolling);
        }
    }

    fn bundle(&self, mut page: CompiledPage, dom: &Dom) -> Result<Bundle, String> {
        let (canvas, no_scrolling) = match self.frame {
            Some(no_scrolling) => (0, no_scrolling),
            None => (window_canvas(), false),
        };
        let overscroll = page.viewport.as_ref().map(|v| v.overscroll_y).unwrap_or_default();
        let window_border = page.viewport.as_ref().map(|v| v.window_border).unwrap_or_default();
        // The window's bar as the page styles it (a window's page only: an iframe's bar is its frame's box's).
        let page_scrollbar = page
            .viewport
            .as_ref()
            .filter(|_| self.frame.is_none())
            .and_then(|v| v.scrollbar.filter(|s| !s.hidden).map(|s| (s, v.scrollbar_width as f32)));
        let Some(root) = viewport_root_in(&mut page, canvas, no_scrolling) else {
            return Err(format!("the page is not compiled: {}", page.unsupported.join("; ")));
        };
        // A tree the core could not be handed flattened (audit of 2026-11-25, N6): the page is not shown, and why.
        if let Some(why) = lilyframe_compiler::record::core_refusal(&page.tree, root) {
            return Err(why);
        }
        let (at, _) = Placement::of(&page.tree, page.tree.placed(root));
        let mut bundle = Bundle { nodes: node_records(&page.tree, root), page_scrollbar, ..Bundle::default() };
        // The fonts: the page's own (Times New Roman), then each face its texts and struts name.
        bundle.faces.push((String::new(), lilyframe_compiler::site::default_font_file().unwrap_or_default()));
        let mut used: Vec<String> = Vec::new();
        for &n in &at.nodes {
            let node = &page.tree[n];
            for face in [node.text.as_ref().and(node.text_style.face.as_ref()), node.strut.as_ref().and_then(|s| s.face.as_ref())].into_iter().flatten() {
                if !used.contains(face) {
                    used.push(face.clone());
                }
            }
        }
        for face in used {
            // a site's own face (@font-face) before the platform's
            if let Some(file) = lilyframe_compiler::site::face_file(&face) {
                bundle.faces.push((face, file));
            }
        }
        bundle.meta.insert("viewport.width".into(), lilyframe_compiler::number::format_double(self.width));
        bundle.meta.insert("viewport.height".into(), lilyframe_compiler::number::format_double(self.height));
        bundle.meta.insert("states".into(), if page.has_states() { "1" } else { "0" }.into());
        bundle.meta.insert("overscroll-y".into(), overscroll.name().into());
        if let Some(active) = window_border.active {
            bundle.meta.insert("window.border".into(), format!("{active:08x}"));
        }
        if let Some(inactive) = window_border.inactive {
            bundle.meta.insert("window.border.inactive".into(), format!("{inactive:08x}"));
        }
        if let Some(radius) = window_border.radius {
            bundle.meta.insert("window.radius".into(), lilyframe_compiler::number::format_double(radius as f64));
        }
        // The DOM for the scripts: the tree, each element's node, the scripts' files.
        let mut map = Vec::new();
        for (element, node) in page.built.iter() {
            if let (Some(&id), Some(place)) = (self.ids.get(&element), at.place(node)) {
                map.push((id, place as i32));
            }
        }
        map.sort_unstable();
        // (A page from the web is shown before its scripts' files are there, as a browser shows one: they were sent for as it
        // was compiled, and each is asked for as it runs, `script.load`.)
        let mut sources = HashMap::new();
        let directory = &self.directory;
        let read = self.frame.is_some() || !crate::electron::network_page();
        // (What a template holds is no part of the page: where a file is asked of an authority, a script in there is asked
        // for once a script puts it in the page, `script.load`, as Chromium does. On this disk nobody is asked, and a page
        // compiled into a bundle has no other copy of the text.)
        let elements = if lilyframe_compiler::site::asks_ahead() { dom.descendants_and_self(DOCUMENT) } else { nodes_and_self(dom, DOCUMENT) };
        for n in elements {
            let e = &dom[n];
            // (Nor a module of an iframe's page: it is asked for as one.)
            let module = self.frame.is_some() && crate::electron::network_page() && e.attr("type").is_some_and(|t| t.trim().eq_ignore_ascii_case("module"));
            if e.tag == "script" && read && !module {
                // The site's own files only, found as its style sheets and images are (`site::resolve`: from its root or
                // the page's folder, inside it by `within_root`); one outside it is not read, as one missing is not.
                // (An svg's names its file by its `href`: each of the two reads its own word.)
                for src in ["src", "href", "xlink:href"].into_iter().filter_map(|word| e.attr(word)) {
                    let file = asking(AskedAs::Script, || lilyframe_compiler::site::resolve(&self.root, directory, src));
                    if let Some(text) = file.and_then(|path| read_site_file(&self.root, &path).ok()) {
                        sources.insert(src.to_string(), decode_text(&text));
                    }
                }
            }
        }
        bundle.dom = Some(crate::scripts::Dom {
            href: self.href.clone(),
            document: self.tree_json(dom, DOCUMENT),
            map,
            sources,
        });
        // A page with states keeps a copy of its DOM for them (the scripts change the site's).
        if page.has_states() {
            // What states do not read: the elements' list and the reports.
            (page.elements, page.unsupported, page.warnings, page.not_drawn) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            page.built = Default::default();
            // (As it was compiled: the flat tree of its declarative shadow roots, `compile_dom`.)
            page.dom = if self.options.xhtml { None } else { lilyframe_compiler::html::flat_tree(dom) }.unwrap_or_else(|| dom.clone());
            bundle.live = Some(LiveStates::placed(page, at, self.epoch));
        }
        Ok(bundle)
    }

    /// The `__lily_load` NODE tree of the DOM from `n` (ids, tags, attributes, raw texts, children).
    fn tree_json(&self, dom: &Dom, n: ElementId) -> String {
        let mut out = String::new();
        let mut comments = Comments::default();
        for c in dom.comments.iter() {
            match c.before {
                Some(before) => comments.before.entry(before).or_default().push(&c.text),
                None => comments.last.entry(c.parent).or_default().push(&c.text),
            }
        }
        self.write_json(dom, n, &comments, &mut out);
        out
    }

    fn write_json(&self, dom: &Dom, n: ElementId, comments: &Comments, out: &mut String) {
        use std::fmt::Write;
        let e = &dom[n];
        let id = self.ids.get(&n).copied().unwrap_or(-1);
        if e.is_text() {
            _ = write!(out, "{{\"i\":{id},\"x\":");
            json::quote_into(out, e.text.as_deref().unwrap_or(""));
            out.push('}');
            return;
        }
        _ = write!(out, "{{\"i\":{id},\"t\":");
        json::quote_into(out, &e.tag);
        if n == DOCUMENT {
            // (`document.compatMode` and `document.doctype`: the mode the page is laid out in, 1 for quirks.)
            let quirks = !self.options.standards_mode.unwrap_or(self.options.xhtml || !lilyframe_compiler::html::is_quirks_mode(dom));
            let limited = !quirks && !self.options.xhtml && lilyframe_compiler::html::has_line_quirk(dom);
            _ = write!(out, ",\"m\":{},\"d\":", if quirks { 1 } else if limited { 2 } else { 0 });
            match lilyframe_compiler::html::doctype(dom) {
                Some(ids) => out.push_str(&format!("[{}]", ids.map(|id| json::quote(&id)).join(","))),
                None => out.push_str("null"),
            }
        }
        out.push_str(",\"a\":{");
        let mut first = true;
        for (k, v) in e.attributes.iter().filter(|(k, _)| !k.starts_with('#')) {
            if !first {
                out.push(',');
            }
            first = false;
            json::quote_into(out, k);
            out.push(':');
            json::quote_into(out, v);
        }
        out.push('}');
        // (A noscript read as raw text, as a page that runs its scripts has it: a lazy picture's real one is there, its
        // script reads it by `textContent`. Without it apple.com's pictures were the wrong ones, or none.)
        if e.tag == "script" || e.tag == "style" || e.tag == "noscript" && e.text.is_some() {
            out.push_str(&format!(",\"r\":{}}}", json::quote(e.text.as_deref().unwrap_or(""))));
            return;
        }
        out.push_str(",\"c\":[");
        let mut first = true;
        let mut comma = |out: &mut String| {
            if !std::mem::take(&mut first) {
                out.push(',');
            }
        };
        // (A comment has no id: the host draws none, and is told of none.)
        let write = |text: &str, out: &mut String| out.push_str(&format!("{{\"t\":\"#comment\",\"x\":{}}}", json::quote(text)));
        for c in e.held() {
            for text in comments.before.get(&c).into_iter().flatten() {
                comma(out);
                write(text, out);
            }
            comma(out);
            self.write_json(dom, c, comments, out);
        }
        for text in comments.last.get(&n).into_iter().flatten() {
            comma(out);
            write(text, out);
        }
        out.push_str("]}");
    }

    /// Notes that an element's children are about to change, with whether `:empty` matches it before they do.
    fn note_children(&mut self, element: ElementId) {
        let empty = lilyframe_compiler::selector::is_empty(&self.dom, element);
        self.changes.note_children(element, Some(empty));
        if !self.batch.children_before.contains_key(&element) {
            let before = self.dom[element].children.clone();
            self.batch.children_before.insert(element, before);
        }
    }

    /// The subtrees the batch made that are the same as subtrees it took out of the same parent, and that nothing else
    /// changed: the old ones put back in their places, with the new ones' ids, and the new ones let go; a parent whose
    /// children are then what they were is no change. A new element only like an old one (its tag, its attributes) has
    /// the old one in its place too, the new one's children given to it and matched to its old ones the same way. A
    /// page that builds a list again from scratch at each click (a `replaceChildren` of 3,000 rows, two of them changed)
    /// changes two rows: the others keep their styles, their boxes and their places, as a framework's keyed
    /// reconciliation would keep them, whoever wrote the page. Returns each id the bridge's elements had and the one
    /// they have now (the host's maps keyed by them follow).
    pub fn reconcile(&mut self) -> Vec<(i32, i32)> {
        let mut batch = std::mem::take(&mut self.batch);
        let mut renamed = std::mem::take(&mut batch.renamed);
        if batch.made.is_empty() && renamed.is_empty() {
            return renamed;
        }
        let mut parents: Vec<(ElementId, Vec<ElementId>)> = batch.children_before.iter().map(|(&p, b)| (p, b.clone())).collect();
        parents.sort_unstable_by_key(|(p, _)| *p);
        for (parent, before) in parents {
            if batch.made.contains(&parent) || self.dom.is_free(parent) {
                continue;
            }
            self.match_children(parent, &before, &batch, &mut renamed);
        }
        renamed
    }

    /// `parent`'s children the batch made matched to the ones it had before (`before`) that are out of the tree now
    /// (`reconcile`); `parent` no change if they are then what they were.
    fn match_children(&mut self, parent: ElementId, before: &[ElementId], batch: &Batch, renamed: &mut Vec<(i32, i32)>) {
        // The children it had that are out of the tree now, and that the batch did not change themselves: by their
        // whole subtree's shape (those changed in nothing under them), and by their own.
        let mut whole: HashMap<u64, Vec<ElementId>> = HashMap::new();
        let mut own: HashMap<u64, Vec<ElementId>> = HashMap::new();
        for &o in before {
            if self.dom.is_free(o) || self.dom[o].parent.is_some() || !self.kept_itself(o, batch) {
                continue;
            }
            if self.unchanged(o, batch) {
                whole.entry(self.shape(o)).or_default().push(o);
            }
            own.entry(self.own_shape(o)).or_default().push(o);
        }
        if own.is_empty() {
            self.unchanged_if_as_before(parent, before, batch);
            return;
        }
        let mut used: HashSet<ElementId> = HashSet::new();
        let now = self.dom[parent].children.clone();
        for (k, c) in now.into_iter().enumerate() {
            if !batch.made.contains(&c) || holds_more_than_attributes(&self.dom[c]) {
                continue;
            }
            if self.all_made(c, batch)
                && let Some(o) = whole.get(&self.shape(c)).and_then(|l| l.iter().copied().find(|&o| !used.contains(&o) && self.same(o, c)))
            {
                used.insert(o);
                self.put_back(parent, c, o, renamed);
                continue;
            }
            // One only like it: the one in its place first.
            let like = |o: ElementId| !used.contains(&o) && self.dom[o].parent.is_none() && self.same_itself(o, c);
            let o = before
                .get(k)
                .copied()
                .filter(|&o| own.get(&self.own_shape(o)).is_some_and(|l| l.contains(&o)) && like(o))
                .or_else(|| own.get(&self.own_shape(c)).and_then(|l| l.iter().copied().find(|&o| like(o))));
            let Some(o) = o else { continue };
            used.insert(o);
            self.adopt(parent, c, o, batch, renamed);
        }
        self.unchanged_if_as_before(parent, before, batch);
    }

    /// `parent` no change if its children are what they were.
    fn unchanged_if_as_before(&mut self, parent: ElementId, before: &[ElementId], batch: &Batch) {
        if self.dom[parent].children == before && !batch.texts_changed.contains(&parent) {
            self.changes.parents.remove(&parent);
            self.changes.empty_before.remove(&parent);
        }
    }

    /// The node an `insert` record sends (`n`), found again among what the batch took out of `parent`: the child it had
    /// in the place the node goes to, the same itself (`own_same`), and nothing of it changed in the batch. It takes
    /// the node's ids, and its children are matched to the node's the same way, those not found made (`materialize`):
    /// what `reconcile` would make of the node built then matched to it, without building it. A page building a list
    /// of 60,000 rows again at each hover built 60,000 elements, kept both lists, then matched them; it now walks it.
    fn found_again(&mut self, parent: ElementId, before: Option<ElementId>, n: &Node) -> Option<ElementId> {
        let was = self.batch.children_before.get(&parent)?;
        if self.batch.made.contains(&parent) || self.dom.is_free(parent) {
            return None;
        }
        let children = &self.dom[parent].children;
        let at = match before {
            Some(b) => children.iter().position(|&c| c == b)?,
            None => children.len(),
        };
        let old = *was.get(at)?;
        if self.dom.is_free(old) || self.dom[old].parent.is_some() || !self.may_find_again(old, n) {
            return None;
        }
        self.take_ids(old, n);
        Some(old)
    }

    /// Whether `old` may be found again as `n`: nothing of it changed in the batch, it holds no more than its
    /// attributes say, it is the same itself, and `n` is no node the page has (one moved).
    fn may_find_again(&self, old: ElementId, n: &Node) -> bool {
        !self.by_id.contains_key(&n.id)
            && !self.batch.made.contains(&old)
            && !self.changes.attributes.contains(&old)
            && !self.changes.parents.contains(&old)
            && !self.batch.texts_changed.contains(&old)
            && !holds_more_than_attributes(&self.dom[old])
            && self.own_same(old, n)
    }

    /// Whether an element is itself what a node sent is: tag, attributes (in any order), text.
    fn own_same(&self, e: ElementId, n: &Node) -> bool {
        let el = &self.dom[e];
        if el.local.is_some() || el.namespace.is_some() {
            return false;
        }
        match &n.kind {
            NodeKind::Text(x) => el.is_text() && el.children.is_empty() && el.text.as_deref() == Some(x.as_str()),
            NodeKind::Element { tag, attrs, raw, tree, shadow, .. } => {
                el.tag == *tag
                    && el.tree == *tree
                    && el.shadow == 0
                    && shadow.is_none()
                    && el.text == *raw
                    && el.attributes.len() == attrs.len()
                    && attrs.iter().all(|(k, v)| el.attributes.iter().any(|(k2, v2)| k == k2 && v == v2))
            }
        }
    }

    /// `old`, found again as `n`, given its ids; its children matched to `n`'s in their places, found again or made.
    fn take_ids(&mut self, old: ElementId, n: &Node) {
        let new = n.id;
        if let Some(was) = self.ids.remove(&old) {
            self.by_id.remove(&was);
            self.batch.renamed.push((was, new));
        }
        self.register(old, new);
        let sent = n.children();
        if self.dom[old].is_text() {
            return;
        }
        let had = self.dom[old].children.clone();
        let mut now = Vec::with_capacity(sent.len());
        for (k, c) in sent.iter().enumerate() {
            match had.get(k).copied().filter(|&o| self.may_find_again(o, c)) {
                Some(o) => {
                    self.take_ids(o, c);
                    now.push(o);
                }
                None => now.push(self.materialize(c)),
            }
        }
        if now == had {
            return;
        }
        // Not all found: its children change, as `adopt` changes them (and `reconcile` matches those made to those
        // left out). The list set at once: a list of 60,000 rows one of them changed is no 60,000 removals.
        self.note_children(old);
        let kept: HashSet<ElementId> = now.iter().copied().collect();
        for &h in &had {
            if !kept.contains(&h) {
                self.dom.el(h).parent = None;
                self.detached.push(h);
            }
        }
        for &c in &now {
            // A node the page had, moved into it: it leaves its parent.
            if let Some(from) = self.dom[c].parent
                && from != old
            {
                self.note_children(from);
                self.dom.detach(c);
            }
            self.dom.el(c).parent = Some(old);
        }
        self.dom.el(old).children = now;
    }

    /// Whether the batch changed nothing of `e` itself (its attributes, its children, its text), and it holds no more
    /// than its attributes say.
    fn kept_itself(&self, e: ElementId, batch: &Batch) -> bool {
        !(batch.made.contains(&e)
            || self.changes.attributes.contains(&e)
            || self.changes.parents.contains(&e)
            || batch.texts_changed.contains(&e)
            || holds_more_than_attributes(&self.dom[e]))
    }

    /// A hash of an element's own tag, attributes (in any order) and text.
    fn own_shape(&self, e: ElementId) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let el = &self.dom[e];
        (&el.tag, &el.local, &el.namespace, &el.text, el.tree).hash(&mut h);
        let mut attributes: Vec<&(String, String)> = el.attributes.iter().collect();
        attributes.sort_unstable();
        attributes.hash(&mut h);
        h.finish()
    }

    /// Whether two elements are the same themselves: tag, attributes (in any order), text.
    fn same_itself(&self, a: ElementId, b: ElementId) -> bool {
        let (x, y) = (&self.dom[a], &self.dom[b]);
        // (A shadow host stays itself: its tree's elements name it.)
        x.tag == y.tag
            && x.tree == y.tree
            && x.shadow == 0
            && y.shadow == 0
            && x.local == y.local
            && x.namespace == y.namespace
            && x.text == y.text
            && x.attributes.len() == y.attributes.len()
            && x.attributes.iter().all(|(k, v)| y.attributes.iter().any(|(k2, v2)| k == k2 && v == v2))
    }

    /// `old` put back in `made`'s place under `parent` with `made`'s id, `made`'s children given to it in place of its
    /// own, and matched to them (`match_children`); `made` taken out, to be freed.
    fn adopt(&mut self, parent: ElementId, made: ElementId, old: ElementId, batch: &Batch, renamed: &mut Vec<(i32, i32)>) {
        self.dom.insert_before(parent, old, Some(made));
        self.dom.detach(made);
        self.detached.push(made);
        if let Some(new) = self.ids.remove(&made) {
            self.by_id.remove(&new);
            if let Some(was) = self.ids.remove(&old) {
                self.by_id.remove(&was);
                renamed.push((was, new));
            }
            self.register(old, new);
        }
        self.changes.attributes.remove(&made);
        self.changes.previous.remove(&made);
        self.changes.parents.remove(&made);
        self.changes.empty_before.remove(&made);
        let before = self.dom[old].children.clone();
        let kids = self.dom[made].children.clone();
        if kids == before {
            return;
        }
        let empty = lilyframe_compiler::selector::is_empty(&self.dom, old);
        self.changes.note_children(old, Some(empty));
        for &b in &before {
            self.dom.detach(b);
            self.detached.push(b);
        }
        for k in kids {
            self.dom.insert_before(old, k, None);
        }
        self.match_children(old, &before, batch, renamed);
    }

    /// Whether nothing in `e`'s subtree changed in the batch (its attributes, its children, its texts), and none of it
    /// holds more than its attributes say.
    fn unchanged(&self, e: ElementId, batch: &Batch) -> bool {
        let mut stack = vec![e];
        while let Some(n) = stack.pop() {
            let el = &self.dom[n];
            if batch.made.contains(&n)
                || self.changes.attributes.contains(&n)
                || self.changes.parents.contains(&n)
                || batch.texts_changed.contains(&n)
                || holds_more_than_attributes(el)
            {
                return false;
            }
            stack.extend(el.children.iter().copied());
        }
        true
    }

    /// Whether the batch made all of `e`'s subtree (none of it moved in from elsewhere).
    fn all_made(&self, e: ElementId, batch: &Batch) -> bool {
        let mut stack = vec![e];
        while let Some(n) = stack.pop() {
            if !batch.made.contains(&n) || holds_more_than_attributes(&self.dom[n]) {
                return false;
            }
            stack.extend(self.dom[n].children.iter().copied());
        }
        true
    }

    /// A hash of a subtree's tags, attributes (in any order) and texts: two the same have the same.
    fn shape(&self, e: ElementId) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut stack = vec![e];
        while let Some(n) = stack.pop() {
            let el = &self.dom[n];
            (&el.tag, &el.local, &el.namespace, &el.text, el.tree, el.children.len()).hash(&mut h);
            let mut attributes: Vec<&(String, String)> = el.attributes.iter().collect();
            attributes.sort_unstable();
            attributes.hash(&mut h);
            stack.extend(el.children.iter().rev().copied());
        }
        h.finish()
    }

    /// Whether two subtrees are the same: tags, attributes (in any order), texts, children.
    fn same(&self, a: ElementId, b: ElementId) -> bool {
        let mut stack = vec![(a, b)];
        while let Some((x, y)) = stack.pop() {
            let (x, y) = (&self.dom[x], &self.dom[y]);
            if x.tree != y.tree || x.shadow != 0 || y.shadow != 0 {
                return false;
            }
            if x.tag != y.tag || x.local != y.local || x.namespace != y.namespace || x.text != y.text || x.children.len() != y.children.len() {
                return false;
            }
            if x.attributes.len() != y.attributes.len() || !x.attributes.iter().all(|(k, v)| y.attributes.iter().any(|(k2, v2)| k == k2 && v == v2)) {
                return false;
            }
            stack.extend(x.children.iter().copied().zip(y.children.iter().copied()));
        }
        true
    }

    /// `old` put back in `made`'s place under `parent`, each of its nodes given the id of `made`'s in the same place;
    /// `made` taken out, to be freed.
    fn put_back(&mut self, parent: ElementId, made: ElementId, old: ElementId, renamed: &mut Vec<(i32, i32)>) {
        self.dom.insert_before(parent, old, Some(made));
        self.dom.detach(made);
        self.detached.push(made);
        let mut stack = vec![(made, old)];
        while let Some((m, o)) = stack.pop() {
            if let Some(new) = self.ids.remove(&m) {
                self.by_id.remove(&new);
                if let Some(was) = self.ids.remove(&o) {
                    self.by_id.remove(&was);
                    renamed.push((was, new));
                }
                self.register(o, new);
            }
            // (What the records noted of the new one is the old one's now: it is as they left the new one.)
            self.changes.attributes.remove(&m);
            self.changes.previous.remove(&m);
            self.changes.parents.remove(&m);
            self.changes.empty_before.remove(&m);
            stack.extend(self.dom[m].children.iter().copied().zip(self.dom[o].children.iter().copied()));
        }
    }

    /// A record from its JSON applied (`apply`).
    pub fn apply_json(&mut self, m: &Json) -> bool {
        self.apply(&Record::from_json(m))
    }

    /// Applies one of the DOM's change records (`__lily_mutations`) to the compiler's DOM; whether it may change what
    /// is drawn (and so needs the page compiled again).
    pub fn apply(&mut self, m: &Record) -> bool {
        let get = |live: &LiveSite, i: i32| live.by_id.get(&i).copied();
        match m {
            &Record::Img { i } => {
                let Some(e) = get(self, i) else { return false };
                self.changes.attributes.insert(e);
                let before = self.dom[e].attr("src").map(str::to_string);
                self.changes.note_previous(e, "src", before.as_deref());
                true
            }
            &Record::Shadow { i } => {
                let Some(e) = get(self, i) else { return false };
                self.hosts(e, i, &[]);
                true
            }
            Record::Sheet { i, x } => {
                self.constructed.insert(*i, x.as_str().into());
                let users: Vec<ElementId> = self.adopted.iter().filter(|(_, l)| l.contains(i)).map(|(&e, _)| e).collect();
                for &e in &users {
                    self.adopt_sheets(e);
                }
                !users.is_empty()
            }
            Record::Adopt { i, l } => {
                let e = match i {
                    Some(i) => match get(self, *i) {
                        Some(e) => e,
                        None => return false,
                    },
                    None => DOCUMENT,
                };
                self.adopted.insert(e, l.clone());
                self.adopt_sheets(e);
                true
            }
            Record::Attr { i, n: name, v } => {
                let Some(e) = get(self, *i) else { return false };
                let name = name.as_str();
                if !name.starts_with("on") {
                    self.changes.attributes.insert(e);
                    self.changes.sheets |= self.is_sheet(e);
                    // Its value before: what a rule can reach from the change (a class, an id…) is restyled, no more.
                    let before = self.dom[e].attr(name).map(str::to_string);
                    self.changes.note_previous(e, name, before.as_deref());
                }
                match v {
                    Some(v) => self.dom.el(e).set_attr(name, v.clone()),
                    None => {
                        self.dom.el(e).remove_attr(name);
                    }
                }
                self.dom.dom.name(e);
                !name.starts_with("on")
            }
            // A field's value, a checkbox's checkedness, an option's selectedness: what the page shows of them is what the
            // compiler reads from their attributes.
            Record::Prop { i, n: name, v: value } => {
                let Some(e) = get(self, *i) else { return false };
                let name = name.as_str();
                // (Restyled where a rule asks for it alone.)
                if name == "defined" {
                    self.dom.el(e).defined = true;
                    self.changes.attributes.insert(e);
                    self.changes.note_previous(e, lilyframe_compiler::compiler::DEFINED, None);
                    return true;
                }
                // (A view transition of the page is on, of these types: `:active-view-transition`.)
                if name == "viewTransition" {
                    use lilyframe_compiler::selector::VIEW_TRANSITION;
                    let before = self.dom[e].attr(VIEW_TRANSITION).map(str::to_string);
                    if let crate::record::PropValue::Text(types) = value {
                        self.dom.el(e).set_attr(VIEW_TRANSITION, types.clone());
                    } else {
                        self.dom.el(e).remove_attr(VIEW_TRANSITION);
                    }
                    self.changes.attributes.insert(e);
                    self.changes.note_previous(e, VIEW_TRANSITION, before.as_deref());
                    return true;
                }
                // (The states its scripts say it is in: `:target`, `:state()`.)
                if name == "states" {
                    use lilyframe_compiler::selector::STATES;
                    let before = self.dom[e].attr(STATES).map(str::to_string);
                    if let crate::record::PropValue::Text(states) = value {
                        self.dom.el(e).set_attr(STATES, states.clone());
                    } else {
                        self.dom.el(e).remove_attr(STATES);
                    }
                    self.changes.attributes.insert(e);
                    self.changes.note_previous(e, STATES, before.as_deref());
                    return true;
                }
                self.changes.attributes.insert(e);
                // Noted as the attribute the compiler reads it from, with its value before (a textarea's value, its
                // text): what a rule naming it can reach is restyled, no more (`[value]`, `:checked`, `:empty`). Monaco
                // sets its textarea's value at each key.
                match name {
                    "value" | "checked" | "selected" if self.dom[e].tag != "textarea" => {
                        let before = self.dom[e].attr(name).map(str::to_string);
                        self.changes.note_previous(e, name, before.as_deref());
                    }
                    "value" => self.changes.note_textarea_value(e),
                    // (A property the invalidation does not know: its subtree and next siblings are restyled.)
                    _ => self.changes.note_previous(e, "\0prop", None),
                }
                match name {
                    "value" => {
                        let v = match value {
                            crate::record::PropValue::Text(v) => v.clone(),
                            _ => String::new(),
                        };
                        if self.dom[e].tag == "textarea" {
                            let children = std::mem::take(&mut self.dom.el(e).children);
                            for c in children {
                                self.dom.el(c).parent = None;
                                self.detached.push(c);
                            }
                            let t = self.dom.create(Element { tag: "#text".into(), text: Some(v), ..Default::default() });
                            self.dom.add(e, t);
                        } else {
                            self.dom.el(e).set_attr("value", v);
                        }
                    }
                    "popoverOpen" | "modal" | "fullscreen" => {
                        let on = *value == crate::record::PropValue::On(true);
                        self.opened += on as u32;
                        let order = if on { self.opened } else { 0 };
                        let element = self.dom.el(e);
                        match name {
                            "modal" => element.modal = on,
                            "fullscreen" => element.fullscreen = on,
                            _ => element.popover_open = on,
                        }
                        // (A dialog that leaves full screen is still open over the page. The root, in full screen, stays the page.)
                        if element.tag == "html" {
                            element.top_layer = 0;
                        } else if on || !(element.modal || element.popover_open || element.fullscreen) {
                            element.top_layer = order;
                        }
                    }
                    "picker" => {
                        self.opened += 1;
                        let order = self.opened;
                        let text = if let crate::record::PropValue::Text(text) = value { text.as_str() } else { "" };
                        self.dom.el(e).picker = lilyframe_compiler::html::Picker::parse(order, text).map(Box::new);
                    }
                    // (What the scripts show over the page, a dialog and its popover included: a select's list.)
                    "topLayer" => {
                        self.opened += 1;
                        self.dom.el(e).top_layer = self.opened;
                    }
                    "chosen" => {
                        let said = if let crate::record::PropValue::Text(text) = value { text.as_str() } else { "" };
                        self.dom.el(e).chosen = (!said.is_empty()).then(|| said.into());
                    }
                    "indeterminate" if self.dom[e].tag == "input" => {
                        self.dom.el(e).indeterminate = *value == crate::record::PropValue::On(true);
                    }
                    "checked" | "selected" => {
                        let on = *value == crate::record::PropValue::On(true);
                        if on {
                            self.dom.el(e).set_attr(name, String::new());
                        } else {
                            self.dom.el(e).remove_attr(name);
                        }
                    }
                    _ => return false,
                }
                true
            }
            Record::Text { i, x, t } => {
                let Some(e) = get(self, *i) else { return false };
                self.note_children(e);
                self.changes.sheets |= self.is_sheet(e);
                // An element holding one text whose text is set again (a counter, a table's cells rewritten each tick):
                // that text's element kept, its text the new one and its id the new node's, as a `data` record would
                // change it. A new element each time left the old one taken out until the page was next compiled,
                // which a text changed in place never asks for: a page rewriting 1,000 cells four times a second grew
                // FrogLight by some 75 MB a minute. (The old text node, if its script still holds it and puts it back,
                // comes back whole, as a node the page does not have.)
                if let (Some(t), [only]) = (*t, self.dom[e].children.as_slice())
                    && self.dom[*only].is_text()
                    && !self.by_id.contains_key(&t)
                {
                    let only = *only;
                    if let Some(old) = self.ids.remove(&only) {
                        self.by_id.remove(&old);
                        self.forgotten.push(old);
                    }
                    self.dom.el(only).text = Some(x.to_string());
                    self.register(only, t);
                    self.batch.texts_changed.insert(e);
                    self.batch.texts_changed.insert(only);
                    return true;
                }
                let children = std::mem::take(&mut self.dom.el(e).children);
                for c in children {
                    self.dom.el(c).parent = None;
                    self.detached.push(c);
                }
                if let Some(t) = *t {
                    let node = self.dom.create(Element { tag: "#text".into(), text: Some(x.to_string()), ..Default::default() });
                    self.register(node, t);
                    self.batch.made.insert(node);
                    self.dom.add(e, node);
                }
                true
            }
            Record::Data { i, x } | Record::Raw { i, x } => {
                let Some(e) = get(self, *i) else { return false };
                // A text node's data: its element's children changed; a style element's or a script's own text.
                self.batch.texts_changed.insert(e);
                match self.dom[e].parent {
                    Some(p) if self.dom[e].is_text() => {
                        self.note_children(p);
                        self.batch.texts_changed.insert(p);
                        self.changes.sheets |= self.is_sheet(p);
                    }
                    _ => self.changes.sheets |= self.is_sheet(e),
                }
                self.dom.el(e).text = Some(x.to_string());
                matches!(m, Record::Data { .. }) || self.dom[e].tag == "style"
            }
            Record::Insert { p, b, n } => {
                let Some(parent) = get(self, *p) else { return false };
                let before = b.and_then(|b| self.by_id.get(&b).copied());
                let node = match self.found_again(parent, before, n) {
                    Some(old) => old,
                    None => self.materialize(n),
                };
                // A node moved here leaves its parent.
                if let Some(from) = self.dom[node].parent {
                    self.note_children(from);
                }
                self.note_children(parent);
                // No deeper than the parser nests: past it, beside the deepest (audit of 2026-11-25, N4).
                self.dom.insert_capped(parent, node, before);
                if let Some(placed) = self.dom[node].parent {
                    // (Where it went, noted once it is there: empty before or not, not known.)
                    self.changes.note_children(placed, None);
                }
                self.changes.sheets |= self.holds_sheet(node);
                true
            }
            &Record::Remove { p, i } => {
                let (Some(p), Some(e)) = (get(self, p), get(self, i)) else { return false };
                self.note_children(p);
                self.changes.sheets |= self.holds_sheet(e);
                self.dom.detach(e);
                self.detached.push(e);
                true
            }
            _ => false,
        }
    }

    /// The boxes of a view transition of the page put under its root element, beside its own, in place of those there; None:
    /// taken out. They are in a tree of their own (`VIEW_TRANSITION_TREE`), and the scripts' side knows nothing of them.
    pub fn show_view_transition(&mut self, boxes: Option<&crate::view::transition::TransitionBox>) {
        let Some(root) = self.dom.elements(DOCUMENT).next() else { return };
        let old = self.dom[root].children.iter().copied().find(|&c| self.dom[c].tree == VIEW_TRANSITION_TREE);
        if old.is_none() && boxes.is_none() {
            return;
        }
        self.note_children(root);
        if let Some(old) = old {
            self.dom.detach(old);
            self.detached.push(old);
        }
        if let Some(boxes) = boxes {
            let made = self.transition_box(boxes);
            // (Over all there is, the page's own top layer too.)
            self.dom.el(made).top_layer = u32::MAX / 4;
            self.dom.insert_before(root, made, None);
        }
        self.changes.note_children(root, None);
    }

    /// The boxes changed: what they are given, where they are the same ones; whether they were.
    pub fn move_view_transition(&mut self, boxes: &crate::view::transition::TransitionBox) -> bool {
        let Some(root) = self.dom.elements(DOCUMENT).next() else { return false };
        let Some(old) = self.dom[root].children.iter().copied().find(|&c| self.dom[c].tree == VIEW_TRANSITION_TREE) else { return false };
        let mut pairs = vec![(old, boxes)];
        let mut at = 0;
        while let Some(&(element, one)) = pairs.get(at) {
            let children = &self.dom[element].children;
            if children.len() != one.children.len() || self.dom[element].attr("id") != Some(one.id.as_str()) {
                return false;
            }
            pairs.extend(children.iter().copied().zip(&one.children));
            at += 1;
        }
        for (element, one) in pairs {
            for (name, value) in one.attributes() {
                if self.dom[element].attr(name) != Some(value.as_str()) {
                    let before = self.dom[element].attr(name).map(str::to_string);
                    self.dom.el(element).set_attr(name, value);
                    self.changes.attributes.insert(element);
                    self.changes.note_previous(element, name, before.as_deref());
                }
            }
        }
        true
    }

    /// The box of a transition that is this pseudo-element (without its colons).
    pub fn transition_element(&self, pseudo: &str) -> Option<ElementId> {
        let root = self.dom.elements(DOCUMENT).next()?;
        let boxes = self.dom[root].children.iter().copied().find(|&c| self.dom[c].tree == VIEW_TRANSITION_TREE)?;
        let is_it = |&e: &ElementId| self.dom[e].attr("id").and_then(|id| id.strip_prefix("::")) == Some(pseudo);
        self.dom.descendants_and_self(boxes).into_iter().find(is_it)
    }

    fn transition_box(&mut self, one: &crate::view::transition::TransitionBox) -> ElementId {
        let mut element = Element::new(if one.picture.is_some() { "canvas" } else { "div" });
        element.tree = VIEW_TRANSITION_TREE;
        for (name, value) in one.attributes() {
            element.set_attr(name, value);
        }
        let made = self.dom.create(element);
        for child in &one.children {
            let child = self.transition_box(child);
            self.dom.insert_before(made, child, None);
        }
        made
    }

    /// A control ticked by the user of a page without scripts, before it is compiled again (`Ticks::give`).
    pub(crate) fn tick(&mut self, e: ElementId, on: bool, by_user: bool) {
        crate::ticks::set_tick(self.dom.el(e), on);
        if by_user {
            self.dom.el(e).set_attr(lilyframe_compiler::selector::STATES, "user".to_owned());
        }
    }

    /// The DOM its scripts start from, of a page without scripts shown already: its elements where `states` have them, its
    /// attributes as its file has them, not as its user's ticks left them (`Scripts::tell_ticks` says those).
    fn dom_shown(&self, states: &LiveStates, ticks: &crate::ticks::Ticks) -> crate::scripts::Dom {
        let mut map: Vec<(i32, i32)> = states.element_places().into_iter().filter_map(|(e, n)| Some((self.js_id(e)?, n as i32))).collect();
        map.sort_unstable();
        crate::scripts::Dom { href: self.href.clone(), document: self.tree_json(&ticks.taken_back(self.dom()), DOCUMENT), map, sources: HashMap::new() }
    }

    /// The DOM element the JS bridge knows by `id`.
    pub fn element(&self, id: i32) -> Option<ElementId> {
        self.by_id.get(&id).copied()
    }

    /// The id the JS bridge knows a DOM element by.
    pub fn js_id(&self, e: ElementId) -> Option<i32> {
        self.ids.get(&e).copied()
    }

    /// The page's selectors' matching in its current second, over its compilations and its restyles together (the steps
    /// taken, and why it is refused once a pass went past its budget): `selector::MatchWindow`.
    pub fn matching(&self) -> (u64, Option<String>) {
        self.options.match_window.as_ref().map_or((0, None), |w| (w.borrow().used, w.borrow().refused.clone()))
    }

    /// The page's DOM as its scripts left it.
    pub fn dom(&self) -> &Dom {
        &self.dom.dom
    }

    /// The elements the records changed since the last call (and forgets them), for the page's states
    /// (`LiveStates::restructure`).
    pub fn take_touched(&mut self) -> Touched {
        Touched { epoch: self.epoch, elements: self.dom.take_touched() }
    }

    /// What the records applied since the last call changed (and forgets it).
    pub fn take_changes(&mut self) -> DomChanges {
        // (A batch not reconciled is over too.)
        self.batch = Batch::default();
        std::mem::take(&mut self.changes)
    }

    /// Whether an element is a style sheet's (a `<style>`, a `<link>`).
    fn is_sheet(&self, e: ElementId) -> bool {
        matches!(self.dom[e].tag.as_str(), "style" | "link")
    }

    /// Whether a style sheet's element is at or under `e`.
    fn holds_sheet(&self, e: ElementId) -> bool {
        self.dom.descendants_and_self(e).into_iter().any(|n| self.is_sheet(n))
    }

    fn register(&mut self, node: ElementId, id: i32) {
        self.ids.insert(node, id);
        self.by_id.insert(id, node);
    }

    /// An element hosts the shadow tree of its own id, whose root adopted the sheets of these numbers.
    fn hosts(&mut self, e: ElementId, id: i32, sheets: &[i32]) {
        if self.dom[e].shadow != id {
            self.dom.el(e).shadow = id;
            self.changes.attributes.insert(e);
            self.changes.note_previous(e, "\0prop", None);
            self.changes.sheets = true;
        }
        if self.adopted.get(&e).map_or(!sheets.is_empty(), |l| l != sheets) {
            self.adopted.insert(e, sheets.to_vec());
            self.adopt_sheets(e);
        }
    }

    /// The texts of the sheets a tree adopted, given to its host (the document's to it).
    fn adopt_sheets(&mut self, e: ElementId) {
        let texts = self.adopted.get(&e).into_iter().flatten().filter_map(|n| self.constructed.get(n).cloned()).collect();
        self.dom.el(e).adopted = texts;
        self.changes.sheets = true;
    }

    /// The shadow tree an element is in and the one it hosts, as sent.
    fn place(&mut self, e: ElementId, id: i32, tree: i32, shadow: Option<&[i32]>) {
        if self.dom[e].tree != tree {
            self.dom.el(e).tree = tree;
            self.changes.attributes.insert(e);
            self.changes.note_previous(e, "\0prop", None);
        }
        if let Some(sheets) = shadow {
            self.hosts(e, id, sheets);
        }
    }

    /// A node the DOM sent: one the page already has (it moved), or a new one built from it.
    fn materialize(&mut self, n: &Node) -> ElementId {
        let id = n.id;
        if let Some(&existing) = self.by_id.get(&id) {
            self.sync(existing, n);
            return existing;
        }
        let (tag, attrs, raw, children, tree, shadow) = match &n.kind {
            NodeKind::Text(text) => {
                let node = self.dom.create(Element { tag: "#text".into(), text: Some(text.clone()), ..Default::default() });
                self.register(node, id);
                self.batch.made.insert(node);
                return node;
            }
            NodeKind::Element { tag, attrs, raw, children, tree, shadow } => (tag, attrs, raw, children, *tree, shadow),
        };
        let mut element = Element::new(tag);
        element.text = raw.clone();
        element.tree = tree;
        for (k, v) in attrs {
            element.set_attr(k, v.clone());
        }
        let node = self.dom.create(element);
        self.register(node, id);
        self.batch.made.insert(node);
        if let Some(sheets) = shadow {
            self.hosts(node, id, sheets);
        }
        for c in children {
            let child = self.materialize(c);
            // A node the page had, moved into the new one: it leaves its parent.
            if let Some(from) = self.dom[child].parent {
                self.note_children(from);
            }
            self.dom.insert_before(node, child, None);
        }
        node
    }

    /// A node the page had, sent again as the DOM has it now (moved, or put back after it was out of the document, where
    /// the DOM records nothing: VS Code's terminal group emptied while its panel was detached came back with its old
    /// child, a ghost that pushed the new terminal out of sight): its text, attributes and children made what is sent,
    /// what differs noted as changed.
    fn sync(&mut self, node: ElementId, n: &Node) {
        let (attrs, raw, children) = match &n.kind {
            NodeKind::Element { attrs, raw, children, tree, shadow, .. } => {
                self.place(node, n.id, *tree, shadow.as_deref());
                (attrs, raw, children)
            }
            NodeKind::Text(text) => {
                let text = text.as_str();
            if self.dom[node].text.as_deref() != Some(text) {
                self.batch.texts_changed.insert(node);
                if let Some(p) = self.dom[node].parent {
                    self.batch.texts_changed.insert(p);
                    self.note_children(p);
                    self.changes.sheets |= self.is_sheet(p);
                }
                self.dom.el(node).text = Some(text.to_string());
            }
            return;
            }
        };
        let sent: Vec<(&String, &str)> = attrs.iter().map(|(k, v)| (k, v.as_str())).collect();
        let same = self.dom[node].attributes.len() == sent.len() && sent.iter().all(|(k, v)| self.dom[node].attr(k) == Some(*v));
        if !same {
            self.changes.attributes.insert(node);
            // (Any attribute may have changed: its subtree restyled.)
            self.changes.note_previous(node, "\0prop", None);
            self.changes.sheets |= self.is_sheet(node);
            let element = self.dom.el(node);
            element.attributes.clear();
            for (k, v) in sent {
                element.set_attr(k, v.to_string());
            }
            self.dom.dom.name(node);
        }
        if let Some(raw) = raw.as_deref() {
            if self.dom[node].text.as_deref() != Some(raw) {
                self.dom.el(node).text = Some(raw.to_string());
                self.changes.sheets |= self.is_sheet(node);
            }
            return;
        }
        let kids: Vec<ElementId> = children.iter().map(|c| self.materialize(c)).collect();
        if self.dom[node].children != kids {
            // (Its kids are made already, but not yet put in it: it is as it was.)
            self.note_children(node);
            for old in std::mem::take(&mut self.dom.el(node).children) {
                if self.dom[old].parent == Some(node) {
                    self.dom.el(old).parent = None;
                    // (One sent again among `kids` is put back below.)
                    self.detached.push(old);
                }
            }
            for k in kids {
                // A node moved in from elsewhere leaves its parent.
                if let Some(from) = self.dom[k].parent {
                    self.note_children(from);
                }
                self.dom.insert_before(node, k, None);
            }
        }
    }
}

/// A page's comments by the node they are before, and by the element they end (`Live::write_json`).
#[derive(Default)]
struct Comments<'a> {
    before: HashMap<ElementId, Vec<&'a str>>,
    last: HashMap<ElementId, Vec<&'a str>>,
}

/// The site's DOM as its scripts change it, each element they change noted (`LiveSite::take_touched`): what the page's
/// states need to bring their copy of it up to date without copying it whole (`LiveStates::restructure`). It changes
/// only through it (it has no `IndexMut`): no change goes unnoted. A new element is past the end of the copy, or in the
/// place of one freed (`LiveSite::reclaim`), noted.
#[derive(Default)]
struct TrackedDom {
    dom: Dom,
    touched: Vec<ElementId>,
    /// The elements freed, whose places the next elements made take (a freed element is an empty one: no tag).
    free: Vec<ElementId>,
}

impl std::ops::Deref for TrackedDom {
    type Target = Dom;
    fn deref(&self) -> &Dom {
        &self.dom
    }
}

impl TrackedDom {
    /// Notes an element as changed. The list holds each element a few times at most: an element changed again and
    /// again (a parent given its children one by one: noted once for each, its children copied as many times, 977 ms
    /// for 40 000 insertions) is in it once when it is taken, and while nothing takes it (a page without states) it
    /// stays within a few times the DOM's size (the audit of 2026-11-25, L1 and L2).
    fn note(&mut self, e: ElementId) {
        if self.touched.last() != Some(&e) {
            self.touched.push(e);
        }
        if self.touched.len() > 2 * self.dom.nodes.len() + 64 {
            self.touched.sort_unstable();
            self.touched.dedup();
        }
    }

    /// The elements noted since the last call, each once.
    fn take_touched(&mut self) -> Vec<ElementId> {
        let mut touched = std::mem::take(&mut self.touched);
        touched.sort_unstable();
        touched.dedup();
        touched
    }

    /// The element, to change it.
    fn el(&mut self, e: ElementId) -> &mut Element {
        self.note(e);
        &mut self.dom[e]
    }

    /// A new element, not yet in the tree: in the place of one freed (noted: the states' copy has the old one there),
    /// else past the end.
    fn create(&mut self, element: Element) -> ElementId {
        match self.free.pop() {
            Some(e) => {
                self.dom.nodes.set(e, element);
                self.dom.name(e);
                self.note(e);
                e
            }
            None => self.dom.create(element),
        }
    }

    /// Frees an element out of the tree whose children are freed too: what it holds let go, its place given to the next
    /// element made. Noted, for the states' copy to let go of it as well.
    fn free(&mut self, e: ElementId) {
        self.dom.nodes.set_empty(e);
        self.note(e);
        self.free.push(e);
    }

    /// Whether the element was freed (and not made again since).
    fn is_free(&self, e: ElementId) -> bool {
        self.dom.nodes[e].tag.is_empty()
    }

    /// Whether `child` put under `parent` would be under itself (the parent is the child, or under it). No DOM
    /// records that (it throws), but a record is what a page's script says: the tree walked after such a one never
    /// ended (the same audit, L3). Such a record is not applied.
    fn would_loop(&self, parent: ElementId, child: ElementId) -> bool {
        let mut at = Some(parent);
        let mut steps = 0;
        while let Some(a) = at {
            if a == child || steps > self.dom.nodes.len() {
                return true;
            }
            at = self.dom[a].parent;
            steps += 1;
        }
        false
    }

    fn add(&mut self, parent: ElementId, child: ElementId) {
        if self.would_loop(parent, child) {
            return;
        }
        self.note(parent);
        self.note(child);
        self.dom.add(parent, child);
    }

    fn insert_before(&mut self, parent: ElementId, child: ElementId, before: Option<ElementId>) {
        if self.would_loop(parent, child) {
            return;
        }
        if let Some(from) = self.dom[child].parent {
            self.note(from);
        }
        self.note(parent);
        self.note(child);
        self.dom.insert_before(parent, child, before);
    }

    /// `insert_before` no deeper than the parser nests (`html::insert_capped`): past it, beside the deepest. Every
    /// element it may have moved is noted: the parents, the child, and what the child holds (the capping moves
    /// descendants under the deepest's parent).
    fn insert_capped(&mut self, parent: ElementId, child: ElementId, before: Option<ElementId>) {
        if self.would_loop(parent, child) {
            return;
        }
        if let Some(from) = self.dom[child].parent {
            self.note(from);
        }
        self.note(parent);
        if let Some(grand) = self.dom[parent].parent {
            self.note(grand);
        }
        lilyframe_compiler::html::insert_capped(&mut self.dom, parent, child, before);
        let mut stack = vec![child];
        while let Some(e) = stack.pop() {
            self.note(e);
            if let Some(p) = self.dom[e].parent {
                self.note(p);
            }
            stack.extend(self.dom[e].children.iter().copied());
        }
    }

    fn detach(&mut self, child: ElementId) {
        if let Some(from) = self.dom[child].parent {
            self.note(from);
        }
        self.note(child);
        self.dom.detach(child);
    }
}

/// A change with the elements woken in it (`LiveStates::follow`, `LiveStates::wake`), each with the height it slept at:
/// its children and its attribute changed, built again with what is under it.
/// `changes` with the parents the elements held were put back in (`LiveStates::unhold_all`).
fn with_unheld<'a>(mut changes: std::borrow::Cow<'a, DomChanges>, unheld: &[(ElementId, bool)]) -> std::borrow::Cow<'a, DomChanges> {
    if !unheld.is_empty() {
        let c = changes.to_mut();
        for &(e, empty) in unheld {
            c.note_children(e, Some(empty));
        }
    }
    changes
}

fn with_woken<'a>(changes: &'a DomChanges, woken: &[(ElementId, Option<String>)]) -> std::borrow::Cow<'a, DomChanges> {
    if woken.is_empty() {
        return std::borrow::Cow::Borrowed(changes);
    }
    let mut c = changes.clone();
    for (e, height) in woken {
        c.note_children(*e, Some(true));
        c.attributes.insert(*e);
        c.note_previous(*e, lilyframe_compiler::compiler::ASLEEP, height.as_deref());
    }
    std::borrow::Cow::Owned(c)
}

/// The first element where two DOMs differ (their lengths aside: past the shorter one's end), None when they are the same.
fn first_difference(a: &Dom, b: &Dom) -> Option<ElementId> {
    let same = |x: &Element, y: &Element| {
        x.tag == y.tag
            && (x.tree, x.shadow) == (y.tree, y.shadow)
            && x.adopted == y.adopted
            && x.local == y.local
            && x.namespace == y.namespace
            && x.attributes == y.attributes
            && x.children == y.children
            && x.contents == y.contents
            && x.parent == y.parent
            && x.text == y.text
    };
    (0..a.nodes.len().max(b.nodes.len())).find(|&i| match (a.nodes.get(i), b.nodes.get(i)) {
        (Some(x), Some(y)) => !same(x, y),
        _ => true,
    })
}

/// Where a document at `address` sends its page by itself, and after how many seconds: its first `<meta
/// http-equiv=refresh>` that says so (none of a template's), from its `<base>`.
pub(crate) fn refresh_asked(dom: &Dom, address: &str) -> Option<(f64, String)> {
    let nodes = dom.descendants_and_self(DOCUMENT);
    let is = |n: &ElementId, tag: &str| dom[*n].tag == tag;
    let (seconds, url) = nodes
        .iter()
        .filter(|n| is(n, "meta") && dom[**n].attr("http-equiv").is_some_and(|h| h.trim().eq_ignore_ascii_case("refresh")))
        .find_map(|n| crate::goes::refresh_of(dom[*n].attr("content")?))?;
    if url.is_empty() {
        return Some((seconds, address.to_owned()));
    }
    let base = nodes.iter().filter(|n| is(n, "base")).find_map(|n| dom[*n].attr("href"));
    let base = base.map_or_else(|| address.to_owned(), |b| lilyframe_compiler::site::join_address(address, b));
    Some((seconds, lilyframe_compiler::site::join_address(&base, &url)))
}

/// This node and every node under it, text and templates' contents included, in document order.
fn nodes_and_self(dom: &Dom, n: ElementId) -> Vec<ElementId> {
    let mut out = Vec::new();
    let mut stack = vec![n];
    while let Some(x) = stack.pop() {
        out.push(x);
        stack.extend(dom[x].held().rev());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct NodesArchive {
        packed: std::sync::atomic::AtomicBool,
        page: std::sync::Mutex<HashMap<Vec<u8>, Vec<u8>>>,
    }

    impl crate::prepared::Store for NodesArchive {
        fn stage(&self) -> crate::prepared::Stage {
            if self.packed.load(std::sync::atomic::Ordering::Relaxed) {
                crate::prepared::Stage::Packed
            } else {
                crate::prepared::Stage::Build
            }
        }
        fn enabled(&self, part: crate::prepared::Part) -> bool {
            part == crate::prepared::Part::Page
        }
        fn load(&self, _: crate::prepared::Part, key: &[u8]) -> Option<Vec<u8>> {
            self.page.lock().unwrap().get(key).cloned()
        }
        fn save(&self, _: crate::prepared::Part, key: &[u8], data: &[u8]) {
            self.page.lock().unwrap().insert(key.to_vec(), data.to_vec());
        }
    }

    fn static_site(source: &str) -> LiveSite {
        let mut options = desktop_options(800.0, 600.0);
        options.color_scheme_dark = Some(false);
        LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), source, None, 800.0, 600.0)
    }

    #[test]
    fn the_scripts_document_has_the_pages_doctype_and_mode() {
        let xhtml = "html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\"";
        let limited = r#""m":2,"d":["html","-//W3C//DTD XHTML 1.0 Transitional//EN","http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd"]"#;
        for (doctype, said) in [
            ("<!DOCTYPE HTML>", r#""m":0,"d":["html","",""]"#),
            ("", r#""m":1,"d":null"#),
            ("<!doctype html public \"-//W3C//DTD HTML 3.2//EN\">", r#""m":1,"d":["html","-//W3C//DTD HTML 3.2//EN",""]"#),
            (&format!("<!doctype {xhtml}>"), limited),
        ] {
            let live = static_site(&format!("{doctype}<title>t</title><p>a"));
            let document = live.tree_json(&live.dom, DOCUMENT);
            assert!(document.starts_with(&format!("{{\"i\":0,\"t\":\"#document\",{said},\"a\":{{")), "{document}");
        }
    }

    #[test]
    fn a_noscripts_text_reaches_the_scripts() {
        // As in a browser running scripts: a lazy picture's real one is read there (`noscript.textContent`).
        let live = static_site("<!doctype html><title>t</title><div><noscript><img src=\"a.png\"></noscript></div>");
        let document = live.tree_json(&live.dom, DOCUMENT);
        assert!(document.contains(r#""t":"noscript","a":{},"r":"<img src=\"a.png\">"}"#), "{document}");
    }

    #[test]
    fn prepared_nodes_open_before_compilation_and_resume_for_size_and_theme() {
        use crate::prepared::during_open;
        // The archive is valid only on a host with no registered site fonts.
        // Other tests populate the process-wide font table. Clearing it here
        // would invalidate the fonts of concurrently running tests.
        const CHILD: &str = "LILYFRAME_TEST_FRESH_FONT_TABLE";
        if std::env::var_os(CHILD).is_none() {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "live::tests::prepared_nodes_open_before_compilation_and_resume_for_size_and_theme"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let report = String::from_utf8_lossy(&result.stdout);
            assert!(result.status.success() && report.contains("1 passed"), "{report}\n{}", String::from_utf8_lossy(&result.stderr));
            return;
        }
        assert!(lilyframe_compiler::site::site_faces().is_empty());
        let html = "<!doctype html><style>p{width:50vw}@media (prefers-color-scheme: dark){p{color:red}}</style><p id=p>Hi</p>";
        let archive = std::sync::Arc::new(NodesArchive::default());
        let original = during_open(Some(archive.clone()), || static_site(html).compile().unwrap());
        assert!(archive.page.lock().unwrap().contains_key(b"eligibility".as_slice()));
        archive.packed.store(true, std::sync::atomic::Ordering::Relaxed);
        for theme_first in [true, false] {
            let packed = during_open(Some(archive.clone()), || static_site(html).compile().unwrap());
            assert_eq!(packed.nodes, original.nodes);
            assert_eq!(packed.dom.as_ref().unwrap().map, original.dom.as_ref().unwrap().map);
            let mut live = packed.live.unwrap();
            assert!(live.deferred.is_some() && live.page.tree.nodes.is_empty());
            live.resize(800.0, 600.0);
            live.set_dark(false);
            assert!(live.deferred.is_some());
            let mut reference = static_site(html).compile().unwrap().live.unwrap();
            for dark in [theme_first, !theme_first] {
                for state in [&mut live, &mut reference] {
                    if dark {
                        state.set_dark(true);
                    } else {
                        state.resize(500.0, 410.0);
                    }
                }
                assert!(live.deferred.is_none());
                assert_eq!(records_of(&live.page), records_of(&reference.page));
            }
        }
        for change in 0..3 {
            let mut site = static_site(html);
            match change {
                0 => site.set_viewport(600.0, 500.0),
                1 => site.set_color_scheme(true),
                _ => site.options.scrollbar_width += 1.0,
            }
            let full = during_open(Some(archive.clone()), || site.compile().unwrap());
            assert!(full.live.unwrap().deferred.is_none());
        }
    }

    /// An archive made for another screen's density: still opened by a page nothing of which depends on it (it had the
    /// device's, whole, in what it is told apart by: an application packed on one screen would have started slower on
    /// every other), compiled again by one that does; and a page opened from one follows its window to another screen.
    #[test]
    fn prepared_nodes_open_on_a_screen_of_another_density() {
        use crate::prepared::during_open;
        use lilyframe_compiler::device::set_pixel_ratio;
        // (Alone in its process: the fonts, as above, and the device are the process's.)
        const CHILD: &str = "LILYFRAME_TEST_PIXEL_RATIO";
        if std::env::var_os(CHILD).is_none() {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "live::tests::prepared_nodes_open_on_a_screen_of_another_density"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let report = String::from_utf8_lossy(&result.stdout);
            assert!(result.status.success() && report.contains("1 passed"), "{report}\n{}", String::from_utf8_lossy(&result.stderr));
            return;
        }
        let built = |html: &str| {
            let archive = std::sync::Arc::new(NodesArchive::default());
            during_open(Some(archive.clone()), || static_site(html).compile().unwrap());
            assert!(archive.page.lock().unwrap().contains_key(b"eligibility".as_slice()));
            archive.packed.store(true, std::sync::atomic::Ordering::Relaxed);
            archive
        };
        let open = |archive: &std::sync::Arc<NodesArchive>, html: &str| during_open(Some(archive.clone()), || static_site(html).compile().unwrap()).live.unwrap();
        let plain = "<!doctype html><style>p{width:50vw}</style><p id=p>Hi</p>";
        let asking = "<!doctype html><style>p{width:50vw}@media (min-resolution: 2dppx){p{width:9px}}</style><p id=p>Hi</p>";
        let (plain_one, asking_one) = (built(plain), built(asking));
        set_pixel_ratio(2.0);
        let mut live = open(&plain_one, plain);
        assert!(live.deferred.is_some());
        assert!(matches!(live.set_pixel_ratio(2.0), Restyled::Records(r) if r.is_empty()) && live.deferred.is_some());
        assert!(open(&asking_one, asking).deferred.is_none());
        let asking_two = built(asking);
        let mut live = open(&asking_two, asking);
        assert!(live.deferred.is_some());
        let two = records_of(&static_site(asking).compile().unwrap().live.unwrap().page);
        set_pixel_ratio(1.0);
        assert!(matches!(live.set_pixel_ratio(1.0), Restyled::Records(r) if !r.is_empty()));
        assert!(live.deferred.is_none());
        let one = records_of(&static_site(asking).compile().unwrap().live.unwrap().page);
        assert_eq!(records_of(&live.page), one);
        assert!(one != two);
    }

    /// A page a host draws without compiling it (FrogLight Lite) has all its nodes, whether or not a full host opens it from
    /// them, and its fonts by what they are; only the root is kept for a host that compiles it as it opens.
    #[test]
    fn a_picture_to_show_elsewhere_is_whole_and_names_no_font_file_of_this_machine() {
        use crate::prepared::{Part, Stage, Store, during_open};
        type Picture = Result<(Vec<u8>, bool), String>;
        #[derive(Default)]
        struct Packager(std::sync::Mutex<(Option<Picture>, Vec<u8>)>);
        impl Store for Packager {
            fn stage(&self) -> Stage {
                Stage::Build
            }
            fn enabled(&self, _: Part) -> bool {
                false
            }
            fn load(&self, _: Part, _: &[u8]) -> Option<Vec<u8>> {
                None
            }
            fn save(&self, part: Part, key: &[u8], data: &[u8]) {
                if part == Part::Page && key.is_empty() {
                    self.0.lock().unwrap().1 = data.to_vec();
                }
            }
            fn wants_picture(&self) -> bool {
                true
            }
            fn picture(&self, made: Picture) {
                self.0.lock().unwrap().0 = Some(made);
            }
        }
        for (style, still) in [("", true), ("p:hover{color:red}", false)] {
            let html = format!("<!doctype html><style>p{{font:700 20px system-ui}}{style}</style><p>Hello</p><p>Again</p>");
            let packager = std::sync::Arc::new(Packager::default());
            let page = during_open(Some(packager.clone()), || static_site(&html).compile().unwrap());
            let (picture, kept) = std::mem::take(&mut *packager.0.lock().unwrap());
            let (picture, is_still) = picture.unwrap().unwrap();
            let picture = Bundle::parse(&picture).unwrap();
            assert_eq!((&picture.nodes, is_still), (&page.nodes, still), "{style}");
            assert_eq!(picture.faces.len(), page.faces.len());
            for ((face, told), (own, file)) in picture.faces.iter().zip(&page.faces) {
                assert_eq!(face, own);
                assert!(!told.contains(".cache") && !told.contains("LilyFrame"), "{told}");
                assert_eq!(lilyframe_compiler::told_face::found(face, told).as_ref(), Some(file));
            }
            if !still {
                let kept = Bundle::parse(&kept).unwrap();
                assert_eq!((kept.nodes.len(), kept.faces.len()), (1, 0));
            }
        }
    }

    #[test]
    fn prepared_nodes_reject_dynamic_pages_files_and_invalid_records() {
        use crate::prepared::during_open;
        for html in [
            "<script>document.title='x'</script><div>Hi</div>",
            "<style>p:hover{color:red}</style><p>Hi</p>",
            "<p onclick='x()'>Hi</p>",
            "<input>",
            "<iframe src='other.html'></iframe>",
        ] {
            let archive = std::sync::Arc::new(NodesArchive::default());
            during_open(Some(archive.clone()), || static_site(html).compile().unwrap());
            assert!(!archive.page.lock().unwrap().contains_key(b"eligibility".as_slice()), "{html}");
        }
        let mut b = static_site("<p>Hi</p>").compile().unwrap();
        let bytes = b.write_page();
        assert!(prepared_nodes(&bytes).is_some());
        assert!(prepared_nodes(&bytes[..bytes.len() - 1]).is_none());
        b.nodes[1].0 = 1;
        assert!(prepared_nodes(&b.write_page()).is_none());
        b.nodes[1].0 = 0;
        // (By its face's name too, what stands in a file made on a machine that has the font of its user.)
        let own = std::mem::replace(&mut b.faces[0].1, "lily-face:times new roman".into());
        assert_eq!(prepared_nodes(&b.write_page()).map(|b| b.faces[0].1.clone()), Some(own).filter(|own| !own.is_empty()));
        for none in ["/not/a/platform-font.ttf", "lily-face:no such face", "lily-face:times new roman\nweight 700"] {
            b.faces[0].1 = none.into();
            assert!(prepared_nodes(&b.write_page()).is_none(), "{none}");
        }
    }

    /// A record (`__lily_mutations`) from its JSON.
    fn record_of(text: &str) -> Record {
        Record::from_json(&crate::json::parse(text).unwrap_or_else(|| panic!("not JSON: {text}")))
    }

    /// A list a script builds again from scratch (its children cleared, three rows made again, one of them changed): the
    /// two rows the same as before are the old ones, with the new ids, and only the changed one is new; built again all
    /// the same, the list is no change at all.
    /// A page building its whole list again in one insert, one row's text changed (the worst-case page at each hover):
    /// the list and its rows found again as the records come (`found_again`), only the changed text made, the DOM
    /// grown by no more than it, and the result the page's.
    #[test]
    fn a_list_inserted_again_is_found_again_as_it_comes_and_only_what_changed_is_made() {
        let rows = 200;
        let mut html = String::from("<!doctype html><style>li:hover{color:red}</style><body><div id=w><ul class=l>");
        for k in 0..rows {
            html.push_str(&format!("<li class=r{k}><b>row {k}</b></li>"));
        }
        html.push_str("</ul></div></body>");
        let options = desktop_options(800.0, 600.0);
        let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), &html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let w = live.dom().find_by_id(DOCUMENT, "w").unwrap();
        let ul = live.dom()[w].children[0];
        let lis = live.dom()[ul].children.clone();
        let wid = live.js_id(w).unwrap();
        let mut next = 70_000;
        let mut id = || {
            next += 1;
            next
        };
        let mut items = Vec::new();
        for k in 0..rows {
            let text = if k == 100 { "row hovered".to_string() } else { format!("row {k}") };
            items.push(format!(r#"{{"i":{},"t":"li","a":{{"class":"r{k}"}},"c":[{{"i":{},"t":"b","a":{{}},"c":[{{"i":{},"x":"{text}"}}]}}]}}"#, id(), id(), id()));
        }
        let list = format!(r#"{{"i":{},"t":"ul","a":{{"class":"l"}},"c":[{}]}}"#, id(), items.join(","));
        let slots = live.dom_slots().0;
        live.apply(&record_of(&format!(r#"{{"o":"text","i":{wid},"x":""}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"insert","p":{wid},"b":null,"n":{list}}}"#)));
        assert_eq!(live.dom()[w].children, vec![ul], "the list found again");
        assert_eq!(live.dom()[ul].children, lis, "its rows found again");
        assert!(live.dom_slots().0 <= slots + 1, "one text made: {} slots, {slots} before", live.dom_slots().0);
        let renamed = live.reconcile();
        assert_eq!(renamed.len(), 1 + 2 * rows + (rows - 1), "every node found again took its new id");
        assert_eq!(live.js_id(ul), Some(70_000 + 3 * rows as i32 + 1));
        let (touched, changes) = (live.take_touched(), live.take_changes());
        assert!(!changes.parents.contains(&w) && !changes.parents.contains(&ul), "the list itself unchanged");
        assert!(states.restructure(live.dom(), &touched, &changes).is_ok());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        let b = live.dom()[lis[100]].children[0];
        assert_eq!(live.dom()[live.dom()[b].children[0]].text.as_deref(), Some("row hovered"));
    }

    /// A shadow tree a script attaches: its elements and host known as such, its sheets, those it adopted too, styling
    /// it alone, in the states brought up to date as in the page compiled again.
    #[test]
    fn a_shadow_trees_sheets_style_it_alone_as_records_bring_it() {
        let html = "<!doctype html><style>p { width: 10px } p:hover { width: 11px }</style><body><p id=out></p><x-a id=a></x-a></body>";
        let mut live = LiveSite::from_html(desktop_options(800.0, 600.0), String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let a = live.dom().find_by_id(DOCUMENT, "a").unwrap();
        let i = live.js_id(a).unwrap();
        for r in [
            format!(r#"{{"o":"shadow","i":{i}}}"#),
            format!(r#"{{"o":"insert","p":{i},"b":null,"n":{{"i":9001,"t":"style","a":{{}},"s":{i},"r":"p {{ height: 20px }} :host {{ display: block; height: 50px }}"}}}}"#),
            format!(r#"{{"o":"insert","p":{i},"b":null,"n":{{"i":9002,"t":"p","a":{{"id":"in"}},"s":{i},"c":[]}}}}"#),
        ] {
            assert!(live.apply(&record_of(&r)), "{r}");
        }
        // A sheet nothing adopted yet changes nothing.
        assert!(!live.apply(&record_of(r#"{"o":"sheet","i":1,"x":"p { width: 30px }"}"#)));
        assert!(live.apply(&record_of(&format!(r#"{{"o":"adopt","i":{i},"l":[1]}}"#))));
        live.reconcile();
        let (touched, changes) = (live.take_touched(), live.take_changes());
        assert!(changes.sheets);
        assert!(states.restructure(live.dom(), &touched, &changes).is_ok());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        let size = |page: &CompiledPage, id: &str| {
            let style = &page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no {id}")).style;
            (style.width.value, style.height.value)
        };
        let whole = compile_dom(live.dom().clone(), desktop_options(800.0, 600.0));
        for page in [&states.page, &whole] {
            assert_eq!(size(page, "in"), (30.0, 20.0));
            assert_eq!(size(page, "a").1, 50.0);
            assert_eq!(size(page, "out").0, 10.0);
        }
        // The sheet they adopted changed, then no more adopted.
        for (r, width) in [(r#"{"o":"sheet","i":1,"x":"p { width: 31px }"}"#.to_string(), 31.0), (format!(r#"{{"o":"adopt","i":{i},"l":[]}}"#), 0.0)] {
            assert!(live.apply(&record_of(&r)));
            let (touched, changes) = (live.take_touched(), live.take_changes());
            assert!(states.restructure(live.dom(), &touched, &changes).is_ok());
            assert_eq!(size(&states.page, "in").0, width);
        }
    }

    /// A page's declarative shadow roots: compiled, its states' copy of its DOM too, as the flat tree; its DOM as read kept
    /// for its scripts (its template there, which they attach themselves).
    #[test]
    fn a_declarative_shadow_root_is_compiled_and_the_scripts_dom_keeps_its_template() {
        let html = "<!doctype html><style>p:hover { color: red }</style><body><div id=host><template shadowrootmode=open>\
                    <style>p { width: 20px; height: 21px }</style><p id=in></p><slot></slot></template><p id=light></p></div></body>";
        let mut live = LiveSite::from_html(desktop_options(800.0, 600.0), String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let bundle = live.compile().unwrap();
        let host = live.dom().find_by_id(DOCUMENT, "host").unwrap();
        let template = live.dom()[host].children.iter().copied().find(|&c| live.dom()[c].tag == "template").unwrap();
        assert_eq!((live.dom()[template].contents.len(), live.dom()[template].children.len()), (3, 0));
        assert!(bundle.dom.as_ref().unwrap().document.contains("shadowrootmode"));
        let states = bundle.live.expect("a page with :hover has states");
        assert!(states.page.dom[host].shadow != 0);
        let style = &states.page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("in")).expect("the shadow tree's p").style;
        assert_eq!((style.width.value, style.height.value), (20.0, 21.0));
        assert!(states.page.tree.nodes.iter().any(|n| n.name.as_deref() == Some("light")), "the slotted p");
    }

    /// A template's contents: given to the page's scripts in its place, each node with its id; a node they take out of it is
    /// the page's; the rest is freed with the template.
    #[test]
    fn a_templates_contents_go_to_the_scripts_and_are_freed_with_it() {
        let html = "<!doctype html><style>p:hover { color: red }</style><body><p>a</p><template id=t>x<!--c--><b id=in>b</b><u></u></template></body>";
        let mut live = LiveSite::from_html(desktop_options(800.0, 600.0), String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let mut bundle = live.compile().unwrap();
        let states = bundle.live.as_mut().expect("a page with :hover has states");
        let template = live.dom().find_by_id(DOCUMENT, "t").unwrap();
        let body = live.dom()[template].parent.unwrap();
        let [x, b, u] = live.dom()[template].contents[..] else { panic!("three nodes") };
        let ids = [body, template, x, b, u, live.dom()[b].children[0]].map(|e| live.js_id(e).unwrap());
        let [body_id, t_id, x_id, b_id, u_id, text_id] = ids;
        let written = format!(
            r##""a":{{"id":"t"}},"c":[{{"i":{x_id},"x":"x"}},{{"t":"#comment","x":"c"}},{{"i":{b_id},"t":"b","a":{{"id":"in"}},"c":[{{"i":{text_id},"x":"b"}}]}},{{"i":{u_id},"t":"u","a":{{}},"c":[]}}]"##
        );
        let document = &bundle.dom.as_ref().unwrap().document;
        assert!(document.contains(&written), "{written}\n{document}");
        live.apply(&record_of(&format!(
            r#"{{"o":"insert","p":{body_id},"b":null,"n":{{"i":{b_id},"t":"b","a":{{"id":"in"}},"c":[{{"i":{text_id},"x":"b"}}]}}}}"#
        )));
        assert_eq!((live.dom()[template].contents.as_slice(), live.dom()[b].parent), ([x, u].as_slice(), Some(body)));
        let touched = live.take_touched();
        assert!(states.follow(live.dom(), &touched).0.is_some());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        live.apply(&record_of(&format!(r#"{{"o":"remove","p":{body_id},"i":{t_id}}}"#)));
        let mut freed = live.reclaim(None);
        freed.sort_unstable();
        assert_eq!(freed, [t_id, x_id, u_id]);
        assert_eq!(live.element(b_id), Some(b));
    }

    /// Rows asleep that a script builds again as they were (the worst-case page at each hover: its whole list made again,
    /// one row changed) sleep on: only an asleep row the batch changed wakes, and once all are woken the states' copy is
    /// the scripts' DOM.
    #[test]
    fn rows_asleep_built_again_as_they_were_sleep_on() {
        let rows = 200;
        let mut html = String::from("<!doctype html><style>p:hover{color:red}</style><body><div id=w><div class=l>");
        for k in 0..rows {
            html.push_str(&format!("<div class=r{k}><b>row {k}</b></div>"));
        }
        html.push_str("</div></div></body>");
        let options = desktop_options(800.0, 600.0);
        let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), &html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let w = live.dom().find_by_id(DOCUMENT, "w").unwrap();
        let list = live.dom()[w].children[0];
        let lis = live.dom()[list].children.clone();
        let plan: Vec<(ElementId, f64, f64)> = lis[100..].iter().map(|&e| (e, 18.0, 800.0)).collect();
        assert!(states.sleep(&plan).unwrap().is_some());
        assert_eq!(states.asleep_count(), 100);
        let wid = live.js_id(w).unwrap();
        let mut next = 70_000;
        let mut render = |live: &mut LiveSite, states: &mut LiveStates, changed: &[usize]| {
            let mut id = || {
                next += 1;
                next
            };
            let items: Vec<String> = (0..rows)
                .map(|k| {
                    let text = if changed.contains(&k) { format!("row {k} changed") } else { format!("row {k}") };
                    format!(r#"{{"i":{},"t":"div","a":{{"class":"r{k}"}},"c":[{{"i":{},"t":"b","a":{{}},"c":[{{"i":{},"x":"{text}"}}]}}]}}"#, id(), id(), id())
                })
                .collect();
            let made = format!(r#"{{"i":{},"t":"div","a":{{"class":"l"}},"c":[{}]}}"#, id(), items.join(","));
            live.apply(&record_of(&format!(r#"{{"o":"text","i":{wid},"x":""}}"#)));
            live.apply(&record_of(&format!(r#"{{"o":"insert","p":{wid},"b":null,"n":{made}}}"#)));
            live.reconcile();
            let (touched, changes) = (live.take_touched(), live.take_changes());
            assert!(states.restructure(live.dom(), &touched, &changes).is_ok());
        };
        // An awake row changed: the rows asleep, all put back as they were, sleep on.
        render(&mut live, &mut states, &[10]);
        assert_eq!(live.dom()[list].children, lis, "the rows found again");
        assert_eq!(states.asleep_count(), 100);
        // An asleep row changed: it alone wakes.
        render(&mut live, &mut states, &[10, 150]);
        assert_eq!(states.asleep_count(), 99);
        assert!(states.wake(None).unwrap().is_some());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        let b = live.dom()[lis[150]].children[0];
        assert_eq!(live.dom()[live.dom()[b].children[0]].text.as_deref(), Some("row 150 changed"));
    }

    /// A script's large insert held back and brought in a part at a time (`hold_back`, `release_held`), the first rows
    /// put to sleep between two parts, the element the held ones go back in kept awake: once all of it is in and every
    /// row woken, the page and its copy of the DOM are those of the same insert compiled at once.
    #[test]
    fn a_large_insert_brought_in_by_parts_is_the_page_of_it_compiled_at_once() {
        let html = "<!doctype html><style>b:hover{color:red} .s{margin:4px} .r{padding:2px}</style><body><div id=w></div><p id=after>after</p></body>";
        let open = || {
            let options = desktop_options(800.0, 600.0);
            let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
            let states = live.compile().unwrap().live.expect("a page with :hover has states");
            (live, states)
        };
        let insert = |live: &mut LiveSite, states: &mut LiveStates| {
            let w = live.dom().find_by_id(DOCUMENT, "w").unwrap();
            let wid = live.js_id(w).unwrap();
            let mut next = 70_000;
            let mut id = || {
                next += 1;
                next
            };
            let sections: Vec<String> = (0..30)
                .map(|s| {
                    let rows: Vec<String> = (0..5)
                        .map(|r| format!(r#"{{"i":{},"t":"div","a":{{"class":"r"}},"c":[{{"i":{},"t":"b","a":{{}},"c":[{{"i":{},"x":"row {s}.{r}"}}]}},{{"i":{},"x":" text"}}]}}"#, id(), id(), id(), id()))
                        .collect();
                    format!(r#"{{"i":{},"t":"div","a":{{"class":"s"}},"c":[{}]}}"#, id(), rows.join(","))
                })
                .collect();
            let made = format!(r#"{{"i":{},"t":"div","a":{{"class":"all"}},"c":[{}]}}"#, id(), sections.join(","));
            live.apply(&record_of(&format!(r#"{{"o":"insert","p":{wid},"b":null,"n":{made}}}"#)));
            live.reconcile();
            let (touched, changes) = (live.take_touched(), live.take_changes());
            assert!(matches!(states.restructure_dom(live.dom(), &touched, &changes), Ok(DomRestructured::Tree(_))));
            live.dom()[w].children[0]
        };
        let (mut live, mut states) = open();
        states.hold_large_changes(50, 40);
        let all = insert(&mut live, &mut states);
        assert!(states.holds_back(), "most of the insert held");
        assert!(states.page.dom.nodes.is_detached(*live.dom()[all].children.last().unwrap()), "the last section held");
        // The first section put to sleep (the first part ends in the second's rows); the elements the held ones go back
        // in may not sleep.
        let places: HashMap<ElementId, usize> = states.element_places().into_iter().collect();
        let sections = live.dom()[all].children.clone();
        assert_eq!(states.sleeper_at(places[&sections[0]]), Some(sections[0]));
        for e in [all, sections[1]] {
            assert_eq!(states.sleeper_at(places[&e]), None, "a parent of held elements stays awake");
        }
        let first = [(sections[0], 40.0, 800.0)];
        assert!(states.sleep(&first).unwrap().is_some());
        let mut parts = 0;
        while states.holds_back() {
            assert!(states.release_held(40).unwrap().is_some());
            parts += 1;
        }
        assert!(parts >= 5, "brought in by parts: {parts}");
        assert!(states.wake(None).unwrap().is_some());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        let (mut twin_live, mut twin) = open();
        insert(&mut twin_live, &mut twin);
        assert!(!twin.holds_back());
        assert_eq!(states.at.nodes.len(), twin.at.nodes.len());
        for p in 0..twin.at.nodes.len() {
            assert_eq!(states.record_of(states.at.nodes[p]), twin.record_of(twin.at.nodes[p]), "place {p}");
        }
    }

    #[test]
    fn a_subtree_built_again_the_same_keeps_its_elements() {
        let html = "<!doctype html><style>li:hover{color:red}</style><body><ul id=u><li class=a><b>1</b></li><li class=b><b>2</b></li><li class=c><b>3</b></li></ul></body>";
        let options = desktop_options(800.0, 600.0);
        let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let ul = live.dom().find_by_id(DOCUMENT, "u").unwrap();
        let u = live.js_id(ul).unwrap();
        let rows = |live: &LiveSite| live.dom()[ul].children.clone();
        let before = rows(&live);
        let row = |id: i32, class: &str, text: &str| format!(r#"{{"i":{id},"t":"li","a":{{"class":"{class}"}},"c":[{{"i":{},"t":"b","c":[{{"i":{},"x":"{text}"}}]}}]}}"#, id + 1, id + 2);
        let build = |live: &mut LiveSite, base: i32, second: &str| {
            live.apply(&record_of(&format!(r#"{{"o":"text","i":{u},"x":""}}"#)));
            for (k, (class, text)) in [("a", "1"), (second, "2"), ("c", "3")].into_iter().enumerate() {
                let n = row(base + 10 * k as i32, class, text);
                live.apply(&record_of(&format!(r#"{{"o":"insert","p":{u},"b":null,"n":{n}}}"#)));
            }
        };
        build(&mut live, 9000, "changed");
        let renamed = live.reconcile();
        let now = rows(&live);
        assert_eq!((now[0], now[2]), (before[0], before[2]), "the rows the same are the old ones");
        assert_ne!(now[1], before[1], "the changed one is new");
        assert_eq!(renamed.len(), 6, "three nodes in each row kept: {renamed:?}");
        assert_eq!(live.js_id(now[0]), Some(9000));
        assert_eq!(live.element(9022), Some(live.dom()[now[2]].children[0]).and_then(|b| live.dom()[b].children.first().copied()));
        let (touched, changes) = (live.take_touched(), live.take_changes());
        assert!(changes.parents.contains(&ul));
        assert!(states.restructure(live.dom(), &touched, &changes).is_ok());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        live.reclaim(Some(&mut states));
        // Built again the same: nothing changed.
        let kept = rows(&live);
        build(&mut live, 9100, "changed");
        assert_eq!(live.reconcile().len(), 9);
        assert_eq!(rows(&live), kept);
        let (touched, changes) = (live.take_touched(), live.take_changes());
        assert!(changes.is_empty(), "no change: {:?}", changes.parents);
        assert!(states.restructure(live.dom(), &touched, &changes).is_ok());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        assert!(live.element(9000).is_none() && live.element(9100) == Some(kept[0]));
    }

    #[test]
    fn the_states_copy_of_the_dom_follows_the_elements_the_records_touched_and_is_the_scripts_dom() {
        let html = "<!doctype html><style>p:hover{color:red}</style><body><div id=a class=x><p id=p1>one</p><p id=p2>two</p></div>\
                    <textarea id=t>old</textarea><ul id=u><li id=l1>1</li><li id=l2>2</li></ul></body>";
        let options = desktop_options(800.0, 600.0);
        let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let id = |live: &LiveSite, name: &str| live.js_id(live.dom().find_by_id(DOCUMENT, name).unwrap()).unwrap();
        let (a, p1, p2, t, u, l1, l2) =
            (id(&live, "a"), id(&live, "p1"), id(&live, "p2"), id(&live, "t"), id(&live, "u"), id(&live, "l1"), id(&live, "l2"));
        let p2_text = live.js_id(live.dom()[live.element(p2).unwrap()].children[0]).unwrap();
        // Each record on its own (none marks for another what it changed).
        let records = [
            format!(r#"{{"o":"attr","i":{a},"n":"class","v":"y"}}"#),
            format!(r#"{{"o":"attr","i":{a},"n":"title","v":null}}"#),
            format!(r#"{{"o":"prop","i":{t},"n":"value","v":"new"}}"#),
            format!(r#"{{"o":"text","i":{p1},"x":"uno","t":9001}}"#),
            format!(r#"{{"o":"data","i":{p2_text},"x":"dos"}}"#),
            // A node taken out; a node of the page moved; new nodes, one of the page's (a list item) moved into them.
            format!(r#"{{"o":"remove","p":{u},"i":{l2}}}"#),
            format!(r#"{{"o":"insert","p":{u},"b":{l1},"n":{{"i":{p1},"t":"p","a":{{"id":"p1"}},"c":[{{"i":9001,"x":"uno"}}]}}}}"#),
            format!(r#"{{"o":"insert","p":{a},"b":{p2},"n":{{"i":9002,"t":"span","a":{{"class":"n"}},"c":[{{"i":9003,"x":"new"}},{{"i":{l1},"t":"li","a":{{"id":"l1"}},"c":[]}}]}}}}"#),
            // A node of the page sent again elsewhere with other attributes and children (`sync`).
            format!(r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{p2},"t":"p","a":{{"title":"moved"}},"c":[{{"i":9004,"x":"synced"}}]}}}}"#),
        ];
        for r in &records {
            live.apply(&record_of(r));
            let touched = live.take_touched();
            assert!(!touched.elements.is_empty());
            assert!(states.follow(live.dom(), &touched).0.is_some(), "copied whole within one compilation");
            assert_eq!(first_difference(&states.page.dom, live.dom()), None, "after {r}");
        }
        // The changes compiled in place from the copy.
        live.apply(&record_of(&format!(r#"{{"o":"attr","i":{a},"n":"class","v":"z"}}"#)));
        let (touched, changes) = (live.take_touched(), live.take_changes());
        assert!(states.restructure(live.dom(), &touched, &changes).is_ok());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);

        // States kept from an older compilation (the page compiled again, the new one not shown): their copy is taken
        // whole, what the records touched before the compilation being forgotten with it.
        live.apply(&record_of(&format!(r#"{{"o":"attr","i":{a},"n":"class","v":"before"}}"#)));
        let _newer = live.compile().unwrap();
        live.apply(&record_of(&format!(r#"{{"o":"attr","i":{a},"n":"class","v":"after"}}"#)));
        let touched = live.take_touched();
        assert_eq!(states.follow(live.dom(), &touched).0, None);
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        assert_eq!(live.dom()[live.element(a).unwrap()].attr("class"), Some("after"));
    }

    /// A batch that changes one element again and again (a parent given thousands of children) notes it once: the
    /// states' copy takes each element once; with nothing taking them, the notes stay within a few times the DOM; a
    /// record putting a node under itself is not applied (the audit of 2026-11-25, L1, L2, L3).
    #[test]
    fn the_elements_touched_are_each_noted_once_and_a_node_is_never_put_under_itself() {
        let html = "<!doctype html><style>p:hover{color:red}</style><body><div id=a class=x><p id=p1>one</p><p id=p2>two</p></div><ul id=u></ul></body>";
        let options = desktop_options(800.0, 600.0);
        let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let id = |live: &LiveSite, name: &str| live.js_id(live.dom().find_by_id(DOCUMENT, name).unwrap()).unwrap();
        let (a, p1, u) = (id(&live, "a"), id(&live, "p1"), id(&live, "u"));
        // Nothing takes the notes: one element changed 100 000 times.
        for n in 0..100_000 {
            live.apply(&record_of(&format!(r#"{{"o":"attr","i":{a},"n":"title","v":"{n}"}}"#)));
            live.apply(&record_of(&format!(r#"{{"o":"attr","i":{p1},"n":"title","v":"{n}"}}"#)));
        }
        assert!(live.dom.touched.len() <= 2 * live.dom().nodes.len() + 65, "{} notes for {} nodes", live.dom.touched.len(), live.dom().nodes.len());
        // One parent given 3000 children in a batch: each element once, the parent among them.
        for n in 0..3000 {
            live.apply(&record_of(&format!(r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{},"t":"li","a":{{}},"c":[{{"i":{},"x":"item"}}]}}}}"#, 20_000 + 2 * n, 20_001 + 2 * n)));
        }
        let touched = live.take_touched();
        let mut once = touched.elements.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!(once.len(), touched.elements.len(), "an element noted twice");
        assert!(touched.elements.contains(&live.element(u).unwrap()));
        assert!(touched.elements.len() <= live.dom().nodes.len());
        assert!(states.follow(live.dom(), &touched).0.is_some());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        // A node put under itself, and under a node that is under it: not applied; the DOM is still a tree.
        let before = nodes_and_self(live.dom(), DOCUMENT).len();
        live.apply(&record_of(&format!(r#"{{"o":"insert","p":{a},"b":null,"n":{{"i":{a},"t":"div","a":{{"id":"a","class":"x"}},"c":[{{"i":{p1},"t":"p","a":{{"id":"p1"}},"c":[]}}]}}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"insert","p":{p1},"b":null,"n":{{"i":{a},"t":"div","a":{{"id":"a","class":"x"}},"c":[{{"i":{p1},"t":"p","a":{{"id":"p1"}},"c":[]}}]}}}}"#)));
        let after = nodes_and_self(live.dom(), DOCUMENT);
        assert!(after.len() <= before, "{} nodes after, {before} before", after.len());
        let mut once = after.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!(once.len(), after.len(), "a node reached twice: the DOM is no tree");
        let a_now = live.element(a).unwrap();
        assert_ne!(live.dom()[a_now].parent, Some(a_now));
        assert!(live.compile().is_ok());
    }

    /// Every node's record, in the order the page draws them.
    fn records_of(page: &CompiledPage) -> Vec<Vec<u8>> {
        let order = page.tree.placed(page.root.expect("compiled"));
        let index: HashMap<NodeId, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
        order.iter().map(|&n| record(&page.tree, n, &index)).collect()
    }

    /// A table a script writes again and again (`innerHTML`, as Scalpel's each second): the rows taken out are freed
    /// once the page no longer draws them, their places given to the next rows and their ids forgotten. The DOM stays
    /// the size of what is drawn, the states' copy stays the scripts' DOM, and the page compiled in place is the page
    /// compiled again. Before, every row ever written stayed (some 100 MB an hour in FrogLight).
    #[test]
    fn the_nodes_taken_out_are_freed_once_no_longer_drawn_and_their_places_given_to_new_ones() {
        let html = "<!doctype html><style>li:hover{color:red} .r2{font-weight:bold}</style><body><ul id=u><li>0</li></ul><p id=p>p</p></body>";
        let options = desktop_options(800.0, 600.0);
        let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let id = |live: &LiveSite, name: &str| live.js_id(live.dom().find_by_id(DOCUMENT, name).unwrap()).unwrap();
        let (u, p) = (id(&live, "u"), id(&live, "p"));
        let mut rows: Vec<i32> = live.dom()[live.element(u).unwrap()].children.iter().map(|&c| live.js_id(c).unwrap()).collect();
        let mut next = 50_000;
        let mut sizes = Vec::new();
        for step in 0..60 {
            let old = std::mem::take(&mut rows);
            for r in &old {
                live.apply(&record_of(&format!(r#"{{"o":"remove","p":{u},"i":{r}}}"#)));
            }
            // (Rows unlike those taken out, each step's class its own: rows the same are found again, not made.)
            for k in 0..5 {
                let (li, text) = (next, next + 1);
                next += 2;
                live.apply(&record_of(&format!(
                    r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{li},"t":"li","a":{{"class":"r{k} s{step}"}},"c":[{{"i":{text},"x":"row {step}.{k}"}}]}}}}"#
                )));
                rows.push(li);
            }
            // Taken out, but the page shown still draws them (not compiled since): kept, and tried again.
            if step == 0 {
                assert!(live.reclaim(Some(&mut states)).is_empty(), "freed while still drawn");
            }
            let (touched, changes) = (live.take_touched(), live.take_changes());
            states.restructure(live.dom(), &touched, &changes).unwrap_or_else(|why| panic!("step {step}: {why}"));
            let freed = live.reclaim(Some(&mut states));
            assert_eq!(freed.len(), 2 * old.len(), "step {step}: each row and its text freed");
            for r in &old {
                assert_eq!(live.element(*r), None, "step {step}: row {r} still known");
            }
            sizes.push(live.dom_slots().0);
        }
        assert_eq!(sizes[2], sizes[59], "the DOM grew: {sizes:?}");
        // No place freed twice (two new nodes would share it).
        let mut free = live.dom.free.clone();
        free.sort_unstable();
        free.dedup();
        assert_eq!(free.len(), live.dom.free.len());

        // A row taken out and put back in the same batch, and one taken out twice (moved, then out): the first kept as
        // it is, the other freed once.
        let (kept, twice) = (rows[0], rows[1]);
        let kept_element = live.element(kept).unwrap();
        live.apply(&record_of(&format!(r#"{{"o":"remove","p":{u},"i":{kept}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{kept},"t":"li","a":{{"class":"r0"}},"c":[]}}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"remove","p":{u},"i":{twice}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"insert","p":{p},"b":null,"n":{{"i":{twice},"t":"li","a":{{"class":"r1"}},"c":[]}}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"remove","p":{p},"i":{twice}}}"#)));
        let (touched, changes) = (live.take_touched(), live.take_changes());
        states.restructure(live.dom(), &touched, &changes).unwrap();
        let freed = live.reclaim(Some(&mut states));
        assert!(!freed.contains(&kept) && freed.contains(&twice), "{freed:?}");
        assert_eq!(live.element(kept), Some(kept_element));
        let mut free = live.dom.free.clone();
        free.sort_unstable();
        free.dedup();
        assert_eq!(free.len(), live.dom.free.len(), "a place freed twice");

        // A row freed, put back by its script (the bridge sends it whole): made again.
        live.apply(&record_of(&format!(
            r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{twice},"t":"li","a":{{"class":"r2"}},"c":[{{"i":{next},"x":"back"}}]}}}}"#
        )));
        let back = live.element(twice).expect("made again");
        assert_eq!(live.dom()[back].attr("class"), Some("r2"));
        assert_eq!(live.dom()[live.dom()[back].children[0]].text.as_deref(), Some("back"));
        let (touched, changes) = (live.take_touched(), live.take_changes());
        states.restructure(live.dom(), &touched, &changes).unwrap();
        assert!(live.reclaim(Some(&mut states)).is_empty());

        // The states' copy is the scripts' DOM, and the page compiled in place is the page compiled again.
        let touched = live.take_touched();
        assert!(states.follow(live.dom(), &touched).0.is_some());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        let fresh = live.compile().unwrap().live.expect("states");
        assert_eq!(records_of(&states.page), records_of(&fresh.page));
    }

    /// A field's value or checkedness set by a script is noted as the attribute the compiler reads it from, with its
    /// value before (a textarea's as its value: its text), so that the change restyles what a rule naming it reaches
    /// and not the field's next siblings (Monaco sets its textarea's value at each key); a property the invalidation
    /// does not know is noted as any attribute.
    #[test]
    fn a_fields_value_and_checkedness_are_noted_as_what_the_compiler_reads() {
        let html = "<!doctype html><style>p:hover{color:red}</style><body><textarea id=t>old</textarea><input id=i value=a>\
                    <input type=checkbox id=c><select><option id=o>x</option></select></body>";
        let mut live = LiveSite::from_html(desktop_options(800.0, 600.0), String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let id = |live: &LiveSite, name: &str| live.js_id(live.dom().find_by_id(DOCUMENT, name).unwrap()).unwrap();
        let (t, i, c, o) = (id(&live, "t"), id(&live, "i"), id(&live, "c"), id(&live, "o"));
        let records = [
            format!(r#"{{"o":"prop","i":{t},"n":"value","v":"typed"}}"#),
            format!(r#"{{"o":"prop","i":{i},"n":"value","v":"b"}}"#),
            format!(r#"{{"o":"prop","i":{c},"n":"checked","v":true}}"#),
            format!(r#"{{"o":"prop","i":{o},"n":"selected","v":true}}"#),
            format!(r#"{{"o":"prop","i":{t},"n":"checked","v":true}}"#),
        ];
        for r in &records {
            live.apply(&record_of(r));
        }
        let changes = live.take_changes();
        let noted = |js: i32| changes.previous[&live.element(js).unwrap()].clone();
        let textarea = vec![("\0value".to_string(), None), ("\0prop".to_string(), None)];
        assert_eq!(noted(t), textarea, "a textarea's value, and a property no rule reads");
        assert_eq!(noted(i), vec![("value".to_string(), Some("a".to_string()))]);
        assert_eq!(noted(c), vec![("checked".to_string(), None)]);
        assert_eq!(noted(o), vec![("selected".to_string(), None)]);
        let dom = live.dom();
        assert_eq!(dom[live.element(i).unwrap()].attr("value"), Some("b"));
        assert!(dom[live.element(c).unwrap()].has_attr("checked"));
        let text = dom[live.element(t).unwrap()].children[0];
        assert_eq!(dom[text].text.as_deref(), Some("typed"));
    }

    #[test]
    fn mixed_is_a_live_property_independent_of_checkedness() {
        let html = "<!doctype html><input type=checkbox id=c checked>";
        let mut live = LiveSite::from_html(desktop_options(800.0, 600.0), String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let element = live.dom().find_by_id(DOCUMENT, "c").unwrap();
        let id = live.js_id(element).unwrap();
        for mixed in [true, false] {
            live.apply(&record_of(&format!(r#"{{"o":"prop","i":{id},"n":"indeterminate","v":{mixed}}}"#)));
            assert_eq!(live.dom()[element].indeterminate, mixed);
            assert!(!live.dom()[element].has_attr("indeterminate"));
            assert!(live.dom()[element].has_attr("checked"));
        }
    }

    /// What a page's scripts refuse of a field, which no attribute says, draws it and its form as `:invalid`.
    #[test]
    fn a_field_its_scripts_refuse_is_drawn_invalid() {
        let html = "<!doctype html><style>input{width:50px} input:invalid{width:90px} form{height:10px} form:invalid{height:30px}</style><form id=f><input id=i></form>";
        let mut live = LiveSite::from_html(desktop_options(800.0, 600.0), String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let id = live.js_id(live.dom().find_by_id(DOCUMENT, "i").unwrap()).unwrap();
        let drawn = |live: &mut LiveSite| {
            let page = live.compile().unwrap().live.unwrap().page;
            let of = |name: &str| page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(name)).map(|n| (n.style.width, n.style.height)).unwrap();
            (of("i").0, of("f").1)
        };
        let points = lilyframe_compiler::ui::UiLength::Points;
        assert_eq!(drawn(&mut live), (points(50.0), points(10.0)));
        for (states, wanted) in [(r#""custom""#, (90.0, 30.0)), ("null", (50.0, 10.0))] {
            live.apply(&record_of(&format!(r#"{{"o":"prop","i":{id},"n":"states","v":{states}}}"#)));
            assert_eq!(drawn(&mut live), (points(wanted.0), points(wanted.1)));
        }
    }

    /// The states scripts say an element is in are no attribute of its page, and restyle what a rule asks of them alone.
    #[test]
    fn a_state_scripts_tell_restyles_what_names_it() {
        let html = "<!doctype html><style>i{color:red} i:hover{margin:1px} #a:target ~ i{color:blue} p:state(on){margin:5px}</style><p id=a>x</p><i id=b>y</i>";
        let mut live = LiveSite::from_html(desktop_options(800.0, 600.0), String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let of = |live: &LiveSite, id: &str| live.dom().find_by_id(DOCUMENT, id).unwrap();
        let (a, b) = (of(&live, "a"), of(&live, "b"));
        let id = live.js_id(a).unwrap();
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let colour = |states: &mut LiveStates| states.resolved_style(b, None, None, Some("color")).unwrap().remove(0).1;
        assert_eq!(colour(&mut states), "rgb(255, 0, 0)");
        for (told, seen) in [(r#""target""#, "rgb(0, 0, 255)"), (r#""user""#, "rgb(255, 0, 0)"), (r#""user target""#, "rgb(0, 0, 255)"), ("null", "rgb(255, 0, 0)")] {
            live.apply(&record_of(&format!(r#"{{"o":"prop","i":{id},"n":"states","v":{told}}}"#)));
            let (touched, changes) = (live.take_touched(), live.take_changes());
            assert!(states.restructure(live.dom(), &touched, &changes).is_ok());
            assert_eq!(colour(&mut states), seen, "{told}");
        }
        assert!(!live.dom()[a].has_attr(lilyframe_compiler::selector::STATES));
    }

    /// The records that change an element's children note whether it was empty before the batch's first of them
    /// (what `:empty` said of it then): a text set, a text node's data, a child inserted, removed or moved out.
    #[test]
    fn a_change_of_children_notes_whether_the_element_was_empty_before() {
        let html = "<!doctype html><style>p:hover{color:red}</style><body><p id=a>one</p><p id=b></p><p id=c><i id=i>i</i></p>\
                    <p id=d></p><p id=f>x</p></body>";
        let mut live = LiveSite::from_html(desktop_options(800.0, 600.0), String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let id = |live: &LiveSite, name: &str| live.js_id(live.dom().find_by_id(DOCUMENT, name).unwrap()).unwrap();
        let (a, b, c, i, d, f) = (id(&live, "a"), id(&live, "b"), id(&live, "c"), id(&live, "i"), id(&live, "d"), id(&live, "f"));
        let f_text = live.js_id(live.dom()[live.element(f).unwrap()].children[0]).unwrap();
        let records = [
            // A text set on one not empty, then on one empty; a text node's data emptied.
            format!(r#"{{"o":"text","i":{a},"x":"uno","t":9001}}"#),
            format!(r#"{{"o":"text","i":{b},"x":"now","t":9002}}"#),
            format!(r#"{{"o":"data","i":{f_text},"x":""}}"#),
            // A child moved from one to an empty one, then the first's text set again (its first note stands).
            format!(r#"{{"o":"insert","p":{d},"b":null,"n":{{"i":{i},"t":"i","a":{{"id":"i"}},"c":[]}}}}"#),
            format!(r#"{{"o":"text","i":{c},"x":"after","t":9003}}"#),
        ];
        for r in &records {
            live.apply(&record_of(r));
        }
        let changes = live.take_changes();
        let before = |js: i32| changes.empty_before.get(&live.element(js).unwrap()).copied();
        assert_eq!(before(a), Some(Some(false)));
        assert_eq!(before(b), Some(Some(true)));
        assert_eq!(before(f), Some(Some(false)), "its text node had a character before");
        assert_eq!(before(c), Some(Some(false)), "it had its <i> before the batch");
        assert_eq!(before(d), Some(Some(true)));
        assert!(lilyframe_compiler::selector::is_empty(live.dom(), live.element(f).unwrap()), "empty now");
    }

    /// The page made again from a tree as a compilation makes it (`node_records`): what a page rebased change after
    /// change must be.
    fn page_of(tree: &Tree, root: NodeId) -> crate::page::Page {
        crate::page::Page::from_bundle(&Bundle { nodes: node_records(tree, root), ..Bundle::default() }).unwrap()
    }

    /// Two states of one DOM compiled twice, one following its changes' places from the nodes whose children changed
    /// (`spliced`), the other walking them whole (`rebuilt`), and the page the first one shows.
    struct Twins {
        live: LiveSite,
        spliced: LiveStates,
        walked: LiveStates,
        page: crate::page::Page,
        /// The scripts' elements by their places, followed from each change as `Scripts::sync_view_rebase` follows them.
        elements: HashMap<ElementId, usize>,
    }

    impl Twins {
        fn new(html: &str) -> Twins {
            let mut live = LiveSite::from_html(desktop_options(800.0, 600.0), String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
            let mut walked = live.compile().unwrap().live.expect("a page with :hover has states");
            walked.walk_whole(true);
            let bundle = live.compile().unwrap();
            let page = crate::page::Page::from_bundle(&bundle).unwrap();
            let mut spliced = bundle.live.expect("a page with :hover has states");
            spliced.walk_whole(false);
            assert_eq!(spliced.at, walked.at, "one DOM compiled twice placed alike");
            let elements = spliced.element_places().into_iter().collect();
            Twins { live, spliced, walked, page, elements }
        }

        fn id(&self, name: &str) -> i32 {
            self.live.js_id(self.live.dom().find_by_id(DOCUMENT, name).unwrap()).unwrap()
        }

        /// A batch of records applied and compiled into both states, which must agree; how the first found its places, and
        /// how many runs of places the change took out or put in.
        fn change(&mut self, what: &str, batch: &[String]) -> (&'static str, usize) {
            for r in batch {
                self.live.apply(&record_of(r));
            }
            let (touched, changes) = (self.live.take_touched(), self.live.take_changes());
            let change = self.spliced.restructure(self.live.dom(), &touched, &changes);
            let reference = self.walked.restructure(self.live.dom(), &touched, &changes);
            assert_eq!(change, reference, "{what}: the change");
            assert_eq!(self.spliced.at, self.walked.at, "{what}: the places");
            let change = change.unwrap_or_else(|why| panic!("{what}: {why}"));
            self.check(what, &change);
            (self.spliced.how, change.splices.len())
        }

        /// The page the change rebases is the page made again from its tree, and the scripts' elements follow it.
        fn check(&mut self, what: &str, change: &TreeChange) {
            // The records the two states make are alike.
            for &(p, n) in &change.records {
                assert_eq!(self.spliced.record_of(n), self.walked.record_of(self.walked.at.nodes[p]), "{what}: the record of node {p}");
            }
            let spliced = &self.spliced;
            self.page.rebase_with(change, &|n| spliced.record_of(n)).unwrap_or_else(|why| panic!("{what}: {why}"));
            let again = page_of(&self.spliced.page.tree, self.spliced.at.nodes[0]);
            assert_eq!(self.page.nodes.len(), again.nodes.len(), "{what}: the page's nodes");
            if let Some(p) = (0..again.nodes.len()).find(|&p| self.page.nodes[p] != again.nodes[p]) {
                panic!("{what}: node {p} rebased is not the node made again:\n{:?}\n{:?}", self.page.nodes[p], again.nodes[p]);
            }
            // The scripts' elements followed from the change are the elements' places now.
            self.elements.retain(|_, p| change.place(*p).map(|m| *p = m).is_some());
            self.elements.extend(change.elements_added.iter().copied());
            let mut followed: Vec<(ElementId, usize)> = self.elements.iter().map(|(&e, &p)| (e, p)).collect();
            let mut now = self.spliced.element_places();
            (followed.sort_unstable(), now.sort_unstable());
            assert_eq!(followed, now, "{what}: the elements' places");
        }

        /// An element's node's place.
        fn place(&self, name: &str) -> usize {
            let e = self.live.element(self.id(name)).unwrap();
            self.spliced.element_places().into_iter().find(|&(x, _)| x == e).unwrap().1
        }

        /// The depth of an element's node (the viewport's node at 1).
        fn depth(&self, name: &str) -> usize {
            let (mut depth, mut up) = (1, self.spliced.at.parents[self.place(name)]);
            while up >= 0 {
                depth += 1;
                up = self.spliced.at.parents[up as usize];
            }
            depth
        }
    }

    /// A page's places after its scripts changed its tree, followed from the nodes whose children changed alone
    /// (`spliced`), are the places walked again whole (`rebuilt`): the same change (splices, subtrees taken out, records,
    /// new elements), the same nodes, parents and nodes naming others; the page the change rebases is the page made again
    /// from the tree, and the scripts' elements follow it. For children put first, between and last, three runs ending
    /// at one place, a subtree taken out with a change inside it, an element given no boxes and given them back, a node
    /// moved, a change of an attribute alone, and several parts of the page changed at once.
    #[test]
    fn a_change_followed_from_the_nodes_it_changed_is_the_change_walked_whole() {
        let mut twins = Twins::new(
            "<!doctype html><style>p:hover{color:red} .gone{display:none}</style><body>\
             <div id=a><p id=p1>one</p><p id=p2>two <b id=b1>bold</b></p></div>\
             <ul id=o><li id=l1>first</li><li id=l2>second</li></ul><input id=f value=typed>\
             <section id=s><div id=d1><span id=s1>x</span></div></section><p id=z>end</p></body>",
        );
        let [a, p1, p2, b1, o, l1, l2, s, d1, z] = ["a", "p1", "p2", "b1", "o", "l1", "l2", "s", "d1", "z"].map(|n| twins.id(n));
        let body = twins.live.js_id(twins.live.dom()[twins.live.element(a).unwrap()].parent.unwrap()).unwrap();
        let li = |i: u32, text: &str| format!(r#"{{"i":{i},"t":"li","a":{{}},"c":[{{"i":{},"x":"{text}"}}]}}"#, i + 1);
        let batches: Vec<(&str, Vec<String>)> = vec![
            // (The input after the list: its record names its text leaf by its place, which moved.)
            ("an item put first", vec![format!(r#"{{"o":"insert","p":{o},"b":{l1},"n":{}}}"#, li(9100, "zero"))]),
            (
                "children put last in the last node and after it",
                vec![
                    format!(r#"{{"o":"insert","p":{z},"b":null,"n":{{"i":9102,"t":"span","a":{{}},"c":[{{"i":9103,"x":" more"}}]}}}}"#),
                    format!(r#"{{"o":"insert","p":{body},"b":null,"n":{{"i":9104,"t":"p","a":{{}},"c":[{{"i":9105,"x":"after"}}]}}}}"#),
                ],
            ),
            (
                "three runs ending at one place",
                vec![
                    format!(r#"{{"o":"insert","p":{b1},"b":null,"n":{{"i":9106,"t":"i","a":{{}},"c":[{{"i":9107,"x":"!"}}]}}}}"#),
                    format!(r#"{{"o":"insert","p":{p2},"b":null,"n":{{"i":9108,"t":"em","a":{{}},"c":[{{"i":9109,"x":"em"}}]}}}}"#),
                    format!(r#"{{"o":"insert","p":{a},"b":null,"n":{{"i":9110,"t":"p","a":{{"id":"p3"}},"c":[{{"i":9111,"x":"three"}}]}}}}"#),
                ],
            ),
            (
                "a subtree taken out with a change inside it",
                vec![
                    format!(r#"{{"o":"insert","p":{d1},"b":null,"n":{{"i":9112,"t":"span","a":{{}},"c":[{{"i":9113,"x":"y"}}]}}}}"#),
                    format!(r#"{{"o":"remove","p":{body},"i":{s}}}"#),
                ],
            ),
            (
                "an element given no boxes, another's text",
                vec![format!(r#"{{"o":"attr","i":{l2},"n":"class","v":"gone"}}"#), format!(r#"{{"o":"text","i":{p1},"x":"uno","t":9114}}"#)],
            ),
            ("a node moved", vec![format!(r#"{{"o":"insert","p":{o},"b":null,"n":{{"i":{p1},"t":"p","a":{{"id":"p1"}},"c":[{{"i":9114,"x":"uno"}}]}}}}"#)]),
            ("an element given its boxes back", vec![format!(r#"{{"o":"attr","i":{l2},"n":"class","v":null}}"#)]),
            ("an attribute alone", vec![format!(r#"{{"o":"attr","i":{a},"n":"title","v":"t"}}"#)]),
            (
                "several parts at once",
                vec![
                    format!(
                        r#"{{"o":"insert","p":{a},"b":{p2},"n":{{"i":9120,"t":"div","a":{{}},"c":[{{"i":9121,"t":"div","a":{{}},"c":[{{"i":9122,"t":"span","a":{{}},"c":[{{"i":9123,"x":"deep"}}]}}]}},{{"i":9124,"x":"tail"}}]}}}}"#
                    ),
                    format!(r#"{{"o":"remove","p":{o},"i":{l1}}}"#),
                    format!(r#"{{"o":"insert","p":{body},"b":{z},"n":{{"i":9130,"t":"ul","a":{{}},"c":[{},{},{}]}}}}"#, li(9131, "a"), li(9133, "b"), li(9135, "c")),
                    format!(r#"{{"o":"text","i":{z},"x":"the end","t":9137}}"#),
                ],
            ),
        ];
        for (what, batch) in &batches {
            let (how, splices) = twins.change(what, batch);
            assert_eq!(how, "spliced", "{what}: followed from its changed nodes");
            assert_eq!(splices == 0, *what == "an attribute alone", "{what}: {splices} runs of places");
        }
    }

    /// A modal dialog and a popover opened, one in the other, moved, changed and closed: the places of what is put on top
    /// of the page are walked whole, the page rebased the page made again; closed, a change is followed from its nodes again.
    #[test]
    fn what_is_opened_over_the_page_has_its_places_last_until_it_is_closed() {
        let mut twins = Twins::new(
            "<!doctype html><style>p:hover{color:red}</style><body><div id=a><dialog id=d><p id=p1>one</p><div id=v popover>pop</div></dialog></div><p id=z>after</p></body>",
        );
        let (a, d, v, z) = (twins.id("a"), twins.id("d"), twins.id("v"), twins.id("z"));
        let prop = |i: i32, n: &str, on: bool| format!(r#"{{"o":"prop","i":{i},"n":"{n}","v":{on}}}"#);
        let open = |on: bool| format!(r#"{{"o":"attr","i":{d},"n":"open","v":{}}}"#, if on { "\"\"" } else { "null" });
        let title = |t: &str| format!(r#"{{"o":"insert","p":{a},"b":{d},"n":{{"i":{},"t":"p","a":{{}},"c":[{{"i":{},"x":"{t}"}}]}}}}"#, 9500 + 2 * t.len(), 9501 + 2 * t.len());
        assert_eq!(twins.change("before", &[title("x")]).0, "spliced");
        for (what, batch) in [
            ("a modal dialog", vec![open(true), prop(d, "modal", true)]),
            ("a popover in it", vec![prop(v, "popoverOpen", true)]),
            ("a node before it", vec![title("xx")]),
            ("a text under it", vec![format!(r#"{{"o":"text","i":{z},"x":"later","t":9600}}"#)]),
            ("a node in it", vec![format!(r#"{{"o":"insert","p":{d},"b":null,"n":{{"i":9610,"t":"b","a":{{}},"c":[{{"i":9611,"x":"b"}}]}}}}"#)]),
        ] {
            assert_eq!(twins.change(what, &batch).0, "walked whole", "{what}");
            assert!(twins.place("d") > twins.place("z"), "{what}: the dialog is after the page");
        }
        assert!(twins.place("v") > twins.place("d"), "the last opened is last");
        assert_eq!(twins.spliced.at.parents[twins.place("v")], 0, "it is not in the dialog's boxes");
        twins.change("closed", &[prop(v, "popoverOpen", false), open(false), prop(d, "modal", false)]);
        assert_eq!(twins.change("after", &[title("xxx")]).0, "spliced");
    }

    /// A restyle that gives elements other boxes (a hover showing a list, hiding a hint, adding an ::after) follows its
    /// places from the nodes it rearranged (`states::rearrange`), as a change of the scripts does: the same change and
    /// places as walked whole, the page rebased the page made again.
    #[test]
    fn a_restyle_that_gives_elements_other_boxes_is_followed_as_it_is_walked_whole() {
        let mut twins = Twins::new(
            "<!doctype html><style>#m .menu{display:none} #m:hover .menu{display:block} #m:hover .hint{display:none} \
             #m:hover::after{content:'open'} p:hover{color:red}</style><body><p>before</p><div id=m><span class=hint>hint</span>\
             <ul class=menu><li>one</li><li>two</li></ul></div><p id=z>after</p></body>",
        );
        let m = twins.place("m");
        for (what, hover) in [("hovered", Some(m)), ("left", None), ("hovered again", Some(m))] {
            match (twins.spliced.apply(hover, None, None), twins.walked.apply(hover, None, None)) {
                (Restyled::Tree(change), Restyled::Tree(reference)) => {
                    assert_eq!(change, reference, "{what}: the change");
                    assert_eq!(twins.spliced.at, twins.walked.at, "{what}: the places");
                    assert_eq!(twins.spliced.how, "spliced", "{what}");
                    assert!(!change.splices.is_empty(), "{what}: no boxes added or taken out");
                    twins.check(what, &change);
                }
                (change, reference) => panic!("{what}: {change:?} against {reference:?}"),
            }
        }
    }

    /// A page nesting as deep as the core may flatten it is walked whole at each change, as is a change that would put
    /// a node that deep (what the core flattens is placed as `record::core_tree` places it); once the page nests less
    /// deep again its changes are followed from their nodes again.
    #[test]
    fn a_change_as_deep_as_the_core_flattens_is_walked_whole() {
        let mut html = String::from("<!doctype html><style>p:hover{color:red}</style><body><p id=top>top</p>");
        html.push_str(&"<div>".repeat(SHALLOW - 12));
        html.push_str("<div id=in>in</div>");
        html.push_str(&"</div>".repeat(SHALLOW - 12));
        let mut twins = Twins::new(&html);
        let (top, inner) = (twins.id("top"), twins.id("in"));
        let depth = twins.depth("in");
        assert!(depth + 4 < SHALLOW, "the page nests {depth} deep");
        let small = |i: u32| format!(r#"{{"o":"insert","p":{top},"b":null,"n":{{"i":{i},"t":"b","a":{{}},"c":[{{"i":{},"x":"b"}}]}}}}"#, i + 1);
        assert_eq!(twins.change("a node put in", &[small(9200)]).0, "spliced");
        // A chain of divs under #in going past SHALLOW.
        let mut chain = String::from(r#"{"i":9300,"t":"div","a":{"id":"chain"},"c":["#);
        let levels = SHALLOW - depth + 2;
        for k in 1..levels {
            chain.push_str(&format!(r#"{{"i":{},"t":"div","a":{{}},"c":["#, 9300 + k));
        }
        chain.push_str(r#"{"i":9999,"x":"deepest"}"#);
        chain.push_str(&"]}".repeat(levels));
        assert_eq!(twins.change("a subtree past SHALLOW", &[format!(r#"{{"o":"insert","p":{inner},"b":null,"n":{chain}}}"#)]).0, "walked whole");
        assert!(twins.spliced.at.deep);
        assert_eq!(twins.change("a node put in a deep page", &[small(9202)]).0, "walked whole");
        let chain = twins.id("chain");
        assert_eq!(twins.change("the deep subtree taken out", &[format!(r#"{{"o":"remove","p":{inner},"i":{chain}}}"#)]).0, "walked whole");
        assert!(!twins.spliced.at.deep);
        assert_eq!(twins.change("a node put in once the page is shallow again", &[small(9204)]).0, "spliced");
    }

    /// A page compiled again is still of its origin, asks the main process as the iframe it is and stays in its sandbox, is
    /// told what it was told of the page around it, and the messages waiting for its iframes go to them.
    #[test]
    fn a_page_compiled_again_keeps_its_origin_and_its_iframes_messages() {
        let html = "<!doctype html><p>a<iframe srcdoc=b></iframe>";
        let mut live = LiveSite::from_html(desktop_options(400.0, 300.0), String::new(), String::new(), "https://page.test/a".into(), html, None, 400.0, 300.0);
        let mut opened = crate::open_bundle(live.compile().unwrap(), None).unwrap();
        let view = &mut opened.view;
        assert_eq!(view.origin, "https://page.test");
        let elements: HashMap<usize, i32> = opened.dom.unwrap().map.iter().map(|&(e, n)| (n as usize, e)).collect();
        let iframe = view.page.nodes.iter().position(|n| n.iframe.is_some()).unwrap();
        (view.parent_origin, view.frame_withheld) = (Some("https://around.test".into()), true);
        let frame = crate::electron::WebFrame { id: 7, url: "https://page.test/a".into(), root: String::new(), policy: 0, policies: String::new() };
        let asker = crate::electron::Asker { frame: Some(frame), apart: true, says: None };
        let sandboxed = crate::frames::Sandboxed { opaque: true, scriptless: true, kept: 3 };
        (view.asker, view.sandboxed) = (asker.clone(), sandboxed);
        assert!(view.post_to_frame(iframe, "https://page.test", "hello".into()));
        recompile_into(&mut live, view, &elements).unwrap();
        assert_eq!((view.origin.as_str(), view.parent_origin.as_deref(), view.frame_withheld), ("https://page.test", Some("https://around.test"), true));
        assert_eq!((&view.asker, view.sandboxed), (&asker, sandboxed));
        let iframe = view.page.nodes.iter().position(|n| n.iframe.is_some()).unwrap();
        assert_eq!(view.frame_posts[&iframe].len(), 1);
    }

    /// What else a page compiled again keeps for being the page it is: the grants and the presses it had from the user, the
    /// cap on MathML's glyphs it shares with its iframes (those it gets later had another each), what it was told of the
    /// pages around it, where it is in them, and the iframes gone in this call of a script, not freed inside it.
    #[test]
    fn a_page_compiled_again_keeps_its_grants_its_caps_and_its_place() {
        let html = "<!doctype html><p>a<iframe srcdoc=b></iframe>";
        let url = "https://page.test/a".into();
        let mut live = LiveSite::from_html(desktop_options(400.0, 300.0), String::new(), String::new(), url, html, None, 400.0, 300.0);
        let mut opened = crate::open_bundle(live.compile().unwrap(), None).unwrap();
        let view = &mut opened.view;
        let elements: HashMap<usize, i32> = opened.dom.unwrap().map.iter().map(|&(e, n)| (n as usize, e)).collect();
        let budget = lilyframe_compiler::compiler::MathBudget::new();
        (view.math_budget, view.math_budget_key) = (budget.clone(), 7);
        view.froglet_worlds = Some(std::rc::Rc::new(|_, _| None));
        view.media_wanted.insert("https://film.test/a.mp4".into());
        (view.ancestors, view.referrer) = (vec!["https://around.test".into()], "https://around.test/".into());
        let seen = crate::draw::Rect { x: 1.0, y: 2.0, w: 30.0, h: 40.0 };
        let place = crate::view::FramePlace { origin: (5.0, 6.0), visible: None, top: seen };
        (view.frame_place, view.top_view) = (Some(place), Some((seen, false)));
        let iframe = view.page.nodes.iter().find_map(|n| n.iframe.as_deref().cloned()).unwrap();
        view.retired_frames.push(crate::frames::Frame::new(iframe, view.sandboxed));
        recompile_into(&mut live, view, &elements).unwrap();
        assert!(std::rc::Rc::ptr_eq(&view.math_budget, &budget) && view.math_budget_key == 7);
        assert!(view.froglet_worlds.is_some() && view.media_wanted.contains("https://film.test/a.mp4"));
        assert_eq!((view.ancestors.as_slice(), view.referrer.as_str()), (&["https://around.test".to_owned()][..], "https://around.test/"));
        assert_eq!((view.frame_place, view.top_view), (Some(place), Some((seen, false))));
        assert_eq!(view.retired_frames.len(), 1);
    }

    /// A page of `body`, laid out in a window of 400 by 300; its elements by node, and the node of the element of each id.
    fn laid_out(body: &str) -> (LiveSite, crate::view::View, HashMap<usize, i32>) {
        let html = format!("<!doctype html><style>body {{ margin: 0 }} .box {{ width: 100px; height: 40px; overflow: auto }}</style><body>{body}");
        let url = "https://page.test/a".into();
        let mut live = LiveSite::from_html(desktop_options(400.0, 300.0), String::new(), String::new(), url, &html, None, 400.0, 300.0);
        let opened = crate::open_bundle(live.compile().unwrap(), None).unwrap();
        let elements = opened.dom.unwrap().map.iter().map(|&(e, n)| (n as usize, e)).collect();
        let mut view = opened.view;
        view.bounds = crate::draw::Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 };
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        (live, view, elements)
    }

    fn named(view: &crate::view::View, id: &str) -> usize {
        view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
    }

    /// A page compiled again keeps its screen's pixel ratio, its zoom's too: at 1 until its next frame, its scripts were told
    /// of another screen before it and loaded that one's pictures.
    #[test]
    fn a_page_compiled_again_keeps_its_pixel_ratio() {
        let (mut live, mut view, elements) = laid_out("<p>a");
        view.pixel_ratio = 2.5;
        recompile_into(&mut live, &mut view, &elements).unwrap();
        assert_eq!(view.device_pixel_ratio(), 2.5);
    }

    /// Its boxes stay scrolled where they were, as soon as a script has it laid out again, with no scroll event; one a script
    /// scrolls meanwhile is not taken back by the frame that follows.
    #[test]
    fn a_page_compiled_again_keeps_its_boxes_scrolled() {
        let tall = "<div style='width: 900px; height: 900px'></div>";
        let body = format!("<div class=box id=a>{tall}</div><div class=box id=b>{tall}</div><div class=box id=c>{tall}</div>");
        let (mut live, mut view, mut elements) = laid_out(&body);
        let at = |view: &crate::view::View, id: &str| view.doc.scroll_state(named(view, id)).map(|s| (s.x, s.y)).unwrap();
        let (a, b) = (named(&view, "a"), named(&view, "b"));
        view.doc.scroll(a, 30.0, 50.0);
        view.doc.scroll(b, 0.0, 70.0);
        view.doc.take_scrolled();
        // Twice, the second time before it is laid out.
        for _ in 0..2 {
            let dom = recompile_into(&mut live, &mut view, &elements).unwrap().unwrap();
            elements = dom.map.iter().map(|&(e, n)| (n as usize, e)).collect();
        }
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_eq!((at(&view, "a"), at(&view, "b"), at(&view, "c")), ((30.0, 50.0), (0.0, 70.0), (0.0, 0.0)));
        assert_eq!(view.doc.take_scrolled(), Vec::<usize>::new());
        let b = named(&view, "b");
        view.doc.scroll(b, 0.0, 10.0);
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_eq!((at(&view, "a"), at(&view, "b")), ((30.0, 50.0), (0.0, 10.0)));
        // Laid out for a script that scrolls one, then compiled again, all before a frame: each is where it was last.
        for to in [20.0, 35.0, 5.0] {
            let dom = recompile_into(&mut live, &mut view, &elements).unwrap().unwrap();
            elements = dom.map.iter().map(|&(e, n)| (n as usize, e)).collect();
            view.lay_out_as_shown(400.0, 300.0).unwrap();
            let b = named(&view, "b");
            view.doc.scroll(b, 0.0, to);
        }
        recompile_into(&mut live, &mut view, &elements).unwrap();
        view.lay_out_as_shown(400.0, 300.0).unwrap();
        assert_eq!((at(&view, "a"), at(&view, "b"), at(&view, "c")), ((30.0, 50.0), (0.0, 5.0), (0.0, 0.0)));
    }

    /// A page of forty thousand boxes, each scrolled, compiled again: how long until its first frame. (Run by hand, in
    /// release: `--release -- --ignored forty_thousand --nocapture`.)
    #[test]
    #[ignore = "a time"]
    fn a_page_of_forty_thousand_boxes_scrolled_is_compiled_again() {
        let count = 40_000;
        let (mut live, mut view, elements) = laid_out(&"<div class=box><div style='height: 90px'></div></div>".repeat(count));
        // (Not the page itself, which scrolls with its window.)
        let boxes: Vec<usize> = (1..view.page.nodes.len()).filter(|&n| view.page.nodes[n].style.scroll_container()).collect();
        let since = |from: std::time::Instant| from.elapsed().as_secs_f64() * 1000.0;
        let from = std::time::Instant::now();
        let scrolled = boxes.iter().filter(|&&n| view.doc.scroll(n, 0.0, 1.0 + (n % 40) as f64).is_some_and(|s| s.y != 0.0)).count();
        eprintln!("{scrolled} boxes scrolled one after the other: {:.0} ms", since(from));
        assert_eq!(scrolled, count);
        view.doc.take_scrolled();
        let where_they_are = |view: &crate::view::View| {
            let mut all: Vec<_> = view.doc.scroll_offsets().collect();
            all.sort_by_key(|o| o.0);
            all
        };
        let before = where_they_are(&view);
        for _ in 0..3 {
            let mut times = Vec::new();
            let from = std::time::Instant::now();
            recompile_into(&mut live, &mut view, &elements).unwrap();
            times.push(since(from));
            // (A script reads a box, twice.)
            for _ in 0..2 {
                let from = std::time::Instant::now();
                view.lay_out_as_shown(400.0, 300.0).unwrap();
                times.push(since(from));
            }
            let (from, bounds) = (std::time::Instant::now(), view.bounds);
            view.frame(&mut crate::test_host::Glyphless, &mut crate::draw::DrawList::new(), bounds, 1.0).unwrap();
            times.push(since(from));
            eprintln!("compiled again, laid out, laid out, drawn: {times:.0?} ms, {:.0} in all", times.iter().sum::<f64>());
            assert_eq!(where_they_are(&view), before);
        }
        assert_eq!(view.doc.take_scrolled(), Vec::<usize>::new());
    }

    /// What the user is in the middle of goes on on its elements: the text typed, its caret and what it undoes, a selection
    /// being dragged, a press, the wheel's turn and the pinch of the window.
    #[test]
    fn a_page_compiled_again_keeps_what_the_user_is_in_the_middle_of() {
        let (mut live, mut view, elements) =
            laid_out("<input id=typed value=a><input id=left value=b><p id=text>one <b>two</b> three</p><button id=press>c</button><div style='height: 900px'>");
        // (What the window can scroll is known once it is drawn.)
        let bounds = view.bounds;
        view.frame(&mut crate::test_host::Glyphless, &mut crate::draw::DrawList::new(), bounds, 1.0).unwrap();
        let typed = named(&view, "typed");
        let field = view.fields.get_mut(&typed).unwrap();
        field.type_text("bc");
        (field.caret, field.anchor) = (1, 1);
        view.field_scroll.insert(typed, 3.0);
        let texts = |view: &crate::view::View| {
            let p = named(view, "text");
            let of: Vec<usize> = view.page.nodes[p].children.iter().copied().filter(|&c| view.page.nodes[c].text.is_some()).collect();
            (of[0], of[of.len() - 1])
        };
        let ends = |view: &crate::view::View| {
            let place = |leaf: usize, offset: usize| Some(crate::selection::Place { leaf, offset });
            let (first, last) = texts(view);
            (place(first, 1), place(last, 3))
        };
        (view.selection.anchor, view.selection.focus) = ends(&view);
        (view.selecting, view.held, view.presses) = (true, true, 1);
        (view.pressed, view.states_active) = (Some(named(&view, "press")), Some(named(&view, "press")));
        view.scroll_by(100.0, false);
        view.pinch(2.0, 10.0, 10.0, crate::input::pinch_phase::BEGAN);
        let pinched = view.pinch_scale();
        recompile_into(&mut live, &mut view, &elements).unwrap();
        let typed = named(&view, "typed");
        let field = view.fields.get_mut(&typed).unwrap();
        assert_eq!((field.value_string().as_str(), field.caret), ("abc", 1));
        assert!(field.undo() && field.value_string() == "a", "what it undoes");
        assert_eq!(view.field_scroll.get(&typed), Some(&3.0));
        assert_eq!(view.fields[&named(&view, "left")].value_string(), "b");
        assert_eq!((view.selection.anchor, view.selection.focus), ends(&view));
        assert!(view.selecting && view.held && view.presses == 1);
        let press = Some(named(&view, "press"));
        assert_eq!((view.pressed, view.states_active), (press, press));
        assert!(view.motion.running && view.motion.target() == 100.0, "the window's scroll goes on");
        assert_eq!(view.pinch_scale(), pinched);
    }

    /// The animations of its svgs go on from where they were, as its own do: they began again at each compilation.
    #[test]
    fn a_page_compiled_again_keeps_its_svgs_clock() {
        let (mut live, mut view, elements) = laid_out("<svg><rect width=9 height=9><animate attributeName=x to=9 dur=1s /></rect></svg>");
        view.motion_virtual_clock = true;
        let drawn = |view: &mut crate::view::View| {
            let bounds = view.bounds;
            view.frame(&mut crate::test_host::Glyphless, &mut crate::draw::DrawList::new(), bounds, 1.0).unwrap();
            crate::test_host::SVG_TIME.get()
        };
        let first: Vec<f64> = (0..3).map(|_| drawn(&mut view)).collect();
        assert_eq!(first[0], 0.0);
        recompile_into(&mut live, &mut view, &elements).unwrap();
        let step = first[2] - first[1];
        assert!(step > 0.0 && (drawn(&mut view) - (first[2] + step)).abs() < 1e-6, "{first:?}, a step of {step}");
    }

    /// Without scripts, a page read again from its file has nothing of what the user did of its controls: the view gives it.
    #[test]
    fn a_page_read_again_keeps_its_controls_as_the_user_left_them() {
        let (mut live, mut view, elements) = laid_out(
            "<input id=box type=checkbox><input id=one type=radio name=r checked><input id=two type=radio name=r><input id=day type=date>",
        );
        view.read_again = true;
        for id in ["box", "two"] {
            let n = named(&view, id);
            view.activate(n);
        }
        let day = named(&view, "day");
        view.page.nodes[day].date_input.as_mut().unwrap().fields[0].value = Some(7);
        view.dates_touched.push(day);
        recompile_into(&mut live, &mut view, &elements).unwrap();
        let checked = ["box", "one", "two"].map(|id| view.page.nodes[named(&view, id)].checked);
        assert_eq!(checked, [true, false, true]);
        let day = named(&view, "day");
        assert_eq!(view.page.nodes[day].date_input.as_ref().unwrap().fields[0].value, Some(7));
        assert_eq!(view.dates_touched, [day]);
    }

    #[test]
    fn a_files_address_has_three_slashes_on_every_system() {
        assert_eq!(file_href(r"C:\site\workbench.html"), "file:///C:/site/workbench.html");
        assert_eq!(file_href("C:/site/workbench.html"), "file:///C:/site/workbench.html");
        // macOS and Linux: the path's own slash is the third.
        assert_eq!(file_href("/Users/me/site/workbench.html"), "file:///Users/me/site/workbench.html");
        assert_eq!(file_href(r"\Users\me\site\workbench.html"), "file:///Users/me/site/workbench.html");
    }
}

#[cfg(test)]
mod overscroll_tests {
    use super::*;

    fn page(html: &str) -> crate::page::Page {
        let mut live = LiveSite::from_html(desktop_options(400.0, 300.0), String::new(), String::new(), "about:blank".into(), html, None, 400.0, 300.0);
        crate::page::Page::from_bundle(&live.compile().unwrap()).unwrap()
    }

    #[test]
    fn the_roots_overscroll_behavior_none_reaches_the_page_and_nothing_else_does() {
        assert!(page("<!doctype html><style>html { overscroll-behavior-y: none }</style><p>a").overscroll_none);
        assert!(page("<!doctype html><style>:root { overscroll-behavior: auto none }</style><p>a").overscroll_none);
        // The x axis alone, contain, the body's (not propagated), nothing: the band stays.
        for css in ["html { overscroll-behavior-x: none }", "html { overscroll-behavior: none auto }", "html { overscroll-behavior: contain }", "body { overscroll-behavior: none }", ""] {
            assert!(!page(&format!("<!doctype html><style>{css}</style><p>a")).overscroll_none, "{css}");
        }
    }
}
