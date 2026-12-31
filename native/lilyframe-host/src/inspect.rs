//! The inspector's host side (docs/inspector.md). The protocol's requests are answered for the page of a `View`:
//!
//! - its tree: the DOM of a page compiled in the process, or the core's nodes of a bundle;
//! - what describes a node: its boxes, its layout, the rules that match it and its computed values;
//! - the changes, each undone in turn: a declaration switched off or edited, a class, an element hidden or removed;
//! - what painted a pixel: the last frame's draw list and its owner marks;
//! - the overlay the host draws over the page: the boxes of the element under the pointer, and its size.
//!
//! The host owns an `Inspector` and hands each batch of requests to `Inspector::handle_batch`, with a `Target`: the view,
//! its scripts or its site, and the last frame's draw list. The answers and the events go back to the UI (or to an
//! agent) as JSON.

use crate::draw::{Corners, DrawList, ItemKind, Rect, Shape};
use crate::json::{self, Json};
use crate::live::LiveSite;
use crate::scripts::{JsWorld, Scripts};
use crate::view::{Host, View};
use lilyframe_compiler::cascade::{self, DeclarationEdit, EditKey, MatchedRule};
use lilyframe_compiler::css_parser::{self, Declaration};
use lilyframe_compiler::html::{Dom, ElementId, DOCUMENT};
use lilyframe_compiler::selector;
use std::collections::{BTreeMap, HashMap};

#[path = "inspect_device.rs"]
pub mod device;
use device::Device;

#[path = "inspect_panels.rs"]
pub mod panels;

#[path = "inspect_document.rs"]
pub mod document;

#[path = "inspect_embed.rs"]
pub mod embed;


/// A node as the protocol names it: `e<id>`, an element (or text) of the page's DOM by its index there, the same
/// across the page's compilations; `n<index>`, a core node of a page without a DOM (a bundle), by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeRef {
    Element(ElementId),
    Core(usize),
}

impl NodeRef {
    pub fn parse(s: &str) -> Option<NodeRef> {
        let (kind, n) = s.split_at_checked(1)?;
        let n: usize = n.parse().ok()?;
        match kind {
            "e" => Some(NodeRef::Element(n)),
            "n" => Some(NodeRef::Core(n)),
            _ => None,
        }
    }

    pub fn name(&self) -> String {
        match self {
            NodeRef::Element(e) => format!("e{e}"),
            NodeRef::Core(n) => format!("n{n}"),
        }
    }
}

/// What the host knows of itself that the page does not: shown in the UI's header and footer.
#[derive(Clone, Debug, Default)]
pub struct HostInfo {
    /// "FrogLight", "FrogUI"…
    pub host: String,
    pub title: String,
    pub url: String,
    /// The last frame's time and the frames per second over the last second.
    pub frame_ms: f64,
    pub fps: f64,
    /// The process's private memory, in MB (0: unknown).
    pub memory_mb: f64,
    /// What the Performance panel is told beside (docs/inspector.md, "Performance"), as `stats` says it; None where the host
    /// measures none of it.
    pub performance: Option<std::rc::Rc<Json>>,
}

/// What a batch of requests acts on.
pub struct Target<'a> {
    pub view: &'a mut View,
    /// The page's scripts and their world, when it runs any: its changes go through them.
    pub scripts: Option<(&'a mut Scripts, &'a mut dyn JsWorld)>,
    /// The page's site, kept for its changes when it runs no scripts (none: the page cannot be changed, a bundle).
    pub live: Option<&'a mut LiveSite>,
    /// The last frame's draw list (`paint.at`, `stats`).
    pub list: Option<&'a DrawList>,
    pub info: HostInfo,
}

/// One change, kept to be undone.
#[derive(Clone, Debug)]
enum Change {
    /// An attribute set (`before`: its value then, None: it had none).
    Attribute { element: ElementId, name: String, before: Option<String> },
    /// An element taken out of the page, and where it was.
    Removed { element: ElementId, parent: ElementId, before: Option<ElementId> },
    /// A declaration of a rule switched off or edited (`before`: the edit before, None for none).
    Edit { key: EditKey, before: Option<DeclarationEdit> },
}

/// The inspector's state for one inspected page.
#[derive(Default)]
pub struct Inspector {
    /// Pick mode: the pointer over the page highlights what is under it, a click selects it (and is not the page's).
    pub pick: bool,
    /// The node whose boxes the overlay draws.
    pub highlight: Option<NodeRef>,
    /// The highlight is the selection at rest (not hovered in the tree, not under the pointer in pick mode): the overlay
    /// outlines it quietly instead of covering it with its boxes.
    pub quiet: bool,
    /// The overlay moves: its box glides from where it was to the node it now shows, and fades in when it appears. A
    /// host turns it on; off (the default, what tests want), the overlay is drawn where it is at once.
    pub motion: bool,
    glide: Glide,
    /// A draw item outlined on the page (`paint.highlight`), by its index in the last frame's list.
    pub paint_highlight: Option<Rect>,
    /// The node selected in the UI.
    pub selected: Option<NodeRef>,
    changes: Vec<(Change, String)>,
    edits: lilyframe_compiler::fast::HashMap<EditKey, DeclarationEdit>,
    events: Vec<String>,
    /// The JS helper installed in the page's world (`HELPER`).
    helper: bool,
    /// The page's elements' nodes, and back, as of `places_frame`.
    places: HashMap<ElementId, usize>,
    elements: HashMap<usize, ElementId>,
    places_key: (u64, usize, usize),
    /// What the UI asked of the host itself: to dock it elsewhere (`right`, `bottom`, `window`), to close it; what an
    /// agent asked: to open it.
    pub dock_request: Option<String>,
    pub close_request: bool,
    pub open_request: bool,
    /// The agents connected to the host's endpoint (not the inspector's own window): `hello` says how many, so that a
    /// UI opened while one is connected shows it.
    pub agents: usize,
    /// What the UI remembers from one opening to the next (its panel, tab, splitter, side): kept here, not in the UI
    /// page's storage, so that it outlives the page, follows the inspector into a window of its own, and never mixes
    /// with the inspected application's storage. The host loads it (`load_prefs`) and saves what `take_prefs` gives.
    prefs: BTreeMap<String, Json>,
    prefs_changed: bool,
    /// Whether the page must be compiled again for the changes to show (a page without scripts, a rule's edit): the host
    /// compiles it at its next frame (`View::recompile_wanted` is set too).
    pub recompile: bool,
    /// Device mode (`device.set`, inspect_device.rs): what the host lays the page out at. A host that has it sets
    /// `offers_device`; elsewhere the UI shows no device button and `device.set` says why.
    pub device: Device,
    pub offers_device: bool,
    /// The device bar's menu is open: the host gives the bar the room under it, over the page, until it closes.
    pub device_menu: bool,
    /// The Network panel's log (inspect_panels.rs), and whether the panels' helpers are in the page's world.
    net: panels::NetLog,
    panels: bool,
}

/// The overlay's box on its way from one node to the next (`Inspector::motion`).
#[derive(Default)]
struct Glide {
    /// Where it is going, where it left from (None: it appeared there), and since when.
    to: Option<Rect>,
    from: Option<Rect>,
    since: Option<std::time::Instant>,
    /// When a node was last picked: a ripple runs out from its box (`PULSE_MS`).
    pulse: Option<std::time::Instant>,
}

/// The most the UI's remembered settings may weigh, as JSON.
const PREFS_MAX: usize = 16 * 1024;

/// How long the overlay's box takes to reach a new node (overshooting it a little, as if sprung), to fade in when it
/// appears, to glow brighter on arriving, and the ripple a pick sends out.
const GLIDE_MS: f32 = 260.0;
const FADE_MS: f32 = 180.0;
const POP_MS: f32 = 380.0;
const PULSE_MS: f32 = 640.0;

impl Glide {
    /// The box to draw at `now` for one at `target`, and the overlay's opacity (0 to 1).
    fn at(&mut self, target: Rect, now: std::time::Instant, motion: bool) -> (Rect, f32) {
        if !motion {
            *self = Glide { to: Some(target), ..Glide::default() };
            return (target, 1.0);
        }
        if self.to != Some(target) {
            let shown = self.to.map(|_| self.shown(now).0);
            *self = Glide { to: Some(target), from: shown, since: Some(now), pulse: self.pulse };
        }
        self.shown(now)
    }

    fn shown(&self, now: std::time::Instant) -> (Rect, f32) {
        let Some(to) = self.to else { return (Rect::default(), 0.0) };
        let ms = self.since.map_or(f32::INFINITY, |t| now.duration_since(t).as_secs_f32() * 1000.0);
        match self.from {
            Some(from) => (glide_rect(from, to, ease_out_back(ms / GLIDE_MS)), 1.0),
            None => (to, ease_out(ms / FADE_MS)),
        }
    }

    /// How fresh the node shown is: 1 the moment the box sets off for it (or appears on it), down to 0 once it has
    /// settled. The glow is brighter and wider while it is.
    fn fresh(&self, now: std::time::Instant) -> f32 {
        self.since.map_or(0.0, |t| 1.0 - ease_out(now.duration_since(t).as_secs_f32() * 1000.0 / POP_MS))
    }

    /// How far a pick's ripple has run (0 to 1), while it runs.
    fn pulse(&self, now: std::time::Instant) -> Option<f32> {
        let k = now.duration_since(self.pulse?).as_secs_f32() * 1000.0 / PULSE_MS;
        (k < 1.0).then_some(k)
    }

    fn moving(&self) -> bool {
        let now = std::time::Instant::now();
        self.since.is_some_and(|t| t.elapsed().as_secs_f32() * 1000.0 < GLIDE_MS.max(FADE_MS).max(POP_MS)) || self.pulse(now).is_some()
    }
}

/// CSS's `ease-out` near enough: a cubic that starts fast and settles (0 to 1 over 0 to 1, held past either end).
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// An ease-out that runs a little past its end and comes back (CSS's `cubic-bezier(0.34, 1.3, 0.64, 1)` near enough,
/// under 4 % over): faster off the mark than `ease_out`, and the box lands as if on a spring rather than sliding to a
/// stop. 0 at 0, 1 at 1 and past it.
pub fn ease_out_back(t: f32) -> f32 {
    const C1: f32 = 1.0;
    const C3: f32 = C1 + 1.0;
    let u = t.clamp(0.0, 1.0) - 1.0;
    1.0 + C3 * u.powi(3) + C1 * u.powi(2)
}

/// A rectangle `p` of the way from `a` to `b`.
pub fn glide_rect(a: Rect, b: Rect, p: f32) -> Rect {
    let mix = |x: f32, y: f32| x + (y - x) * p;
    Rect::new(mix(a.x, b.x), mix(a.y, b.y), mix(a.w, b.w).max(0.0), mix(a.h, b.h).max(0.0))
}

/// A colour with its alpha multiplied by `a` (0 to 1).
fn faded(rgba: u32, a: f32) -> u32 {
    if a >= 1.0 { rgba } else { (rgba & !0xFF) | (((rgba & 0xFF) as f32) * a.max(0.0)).round() as u32 }
}

/// A row of the tree.
fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<BTreeMap<_, _>>())
}

fn s(v: impl Into<String>) -> Json {
    Json::String(v.into())
}

fn n(v: f64) -> Json {
    Json::Number(if v.is_finite() { (v * 100.0).round() / 100.0 } else { 0.0 })
}

fn rect_json(r: Rect) -> Json {
    Json::Array(vec![n(r.x as f64), n(r.y as f64), n(r.w as f64), n(r.h as f64)])
}

fn rgba_hex(rgba: u32) -> String {
    format!("#{rgba:08x}")
}

/// How much of a text the tree and the context show.
const TEXT_PREVIEW: usize = 160;

fn preview(text: &str, max: usize) -> String {
    let t: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max {
        return t;
    }
    let mut out: String = t.chars().take(max).collect();
    out.push('…');
    out
}

/// The names the core gives `display`.
fn display_name(d: u32) -> &'static str {
    use crate::style::*;
    match d {
        DISPLAY_FLEX => "flex",
        DISPLAY_BLOCK => "block",
        DISPLAY_NONE => "none",
        DISPLAY_INLINE => "inline",
        DISPLAY_INLINE_BLOCK => "inline-block",
        DISPLAY_INLINE_FLEX => "inline-flex",
        DISPLAY_TABLE => "table",
        DISPLAY_INLINE_TABLE => "inline-table",
        DISPLAY_TABLE_ROW_GROUP => "table-row-group",
        DISPLAY_TABLE_HEADER_GROUP => "table-header-group",
        DISPLAY_TABLE_FOOTER_GROUP => "table-footer-group",
        DISPLAY_TABLE_ROW => "table-row",
        DISPLAY_TABLE_CELL => "table-cell",
        DISPLAY_GRID => "grid",
        DISPLAY_INLINE_GRID => "inline-grid",
        _ => "other",
    }
}

fn position_name(p: u32) -> &'static str {
    use crate::style::*;
    match p {
        POSITION_RELATIVE => "static/relative",
        POSITION_ABSOLUTE => "absolute",
        POSITION_FIXED => "fixed",
        POSITION_STICKY => "sticky",
        _ => "static",
    }
}

fn overflow_name(o: u32) -> &'static str {
    match o {
        0 => "visible",
        1 => "hidden",
        2 => "scroll",
        3 => "auto",
        4 => "clip",
        _ => "other",
    }
}

fn kind_name(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Rect => "rect",
        ItemKind::Ring => "ring",
        ItemKind::Image => "image",
        ItemKind::Glyph => "glyph",
        ItemKind::LayerBegin => "layer-begin",
        ItemKind::LayerEnd => "layer-end",
        ItemKind::LayerMask => "layer-mask",
        ItemKind::Backdrop => "backdrop",
        ItemKind::Shape => "shape",
    }
}

// The element's own style attribute as written, its declarations switched off kept in comments (as DevTools writes
// them: `/* color: red; */`), so that they survive the page's compilations and its scripts' reading of the attribute.

/// One declaration of a style attribute.
#[derive(Clone, Debug, PartialEq)]
pub struct InlineDeclaration {
    pub property: String,
    pub value: String,
    pub important: bool,
    pub disabled: bool,
}

/// A style attribute's declarations as written, those in comments switched off.
pub fn inline_declarations(text: &str) -> Vec<InlineDeclaration> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let flush = |plain: &mut String, out: &mut Vec<InlineDeclaration>, disabled: bool| {
        for d in css_parser::parse_declarations(plain) {
            out.push(InlineDeclaration { property: d.property, value: d.value, important: d.important, disabled });
        }
        plain.clear();
    };
    let chars: Vec<char> = text.chars().collect();
    let (mut i, mut quote, mut depth) = (0, None::<char>, 0i32);
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            plain.push(c);
            if c == q {
                quote = None;
            } else if c == '\\' && i + 1 < chars.len() {
                plain.push(chars[i + 1]);
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            let end = (i + 2..chars.len().saturating_sub(1)).find(|&j| chars[j] == '*' && chars[j + 1] == '/');
            let inner: String = chars[i + 2..end.unwrap_or(chars.len())].iter().collect();
            flush(&mut plain, &mut out, false);
            let mut inner = inner;
            flush(&mut inner, &mut out, true);
            i = end.map_or(chars.len(), |e| e + 2);
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' => depth += 1,
            ')' => depth -= 1,
            ';' if depth <= 0 => {
                flush(&mut plain, &mut out, false);
                i += 1;
                continue;
            }
            _ => {}
        }
        plain.push(c);
        i += 1;
    }
    flush(&mut plain, &mut out, false);
    out
}

/// A style attribute written back from its declarations.
pub fn inline_text(declarations: &[InlineDeclaration]) -> String {
    let mut parts = Vec::new();
    for d in declarations {
        let one = format!("{}: {}{};", d.property, d.value, if d.important { " !important" } else { "" });
        parts.push(if d.disabled { format!("/* {one} */") } else { one });
    }
    parts.join(" ")
}

/// The JS helper installed in an inspected page's world: changes made as a script makes them, so that the page, its
/// scripts and its next compilation agree. Elements are found by their path of child indexes from the document (the
/// host's DOM is the bridge's, node for node) and checked by their name.
const HELPER: &str = r#"(() => {
  if (globalThis.__lilyInspect) return;
  const removed = new Map();
  // A node by its path (the host's path_of): an element's index among its parent's elements at each step, a text
  // node's -1 - its index among its parent's text that is not white space alone at the last.
  const find = (path, name) => {
    let n = document;
    for (const i of path) {
      if (!n) break;
      const kids = Array.prototype.slice.call(n.childNodes);
      n = i >= 0 ? kids.filter((c) => c.nodeType === 1)[i] : kids.filter((c) => c.nodeType === 3 && c.data.trim())[-1 - i];
    }
    if (!n || (name && n.nodeType === 1 && n.localName !== name)) throw new Error('the element is not where the inspector expected it');
    return n;
  };
  const show = (v, depth) => {
    if (v === undefined) return 'undefined';
    if (v === null) return 'null';
    const t = typeof v;
    if (t === 'string') return depth ? JSON.stringify(v) : v;
    if (t === 'number' || t === 'boolean' || t === 'bigint') return String(v);
    if (t === 'function') return 'ƒ ' + (v.name || 'anonymous') + '()';
    if (t === 'symbol') return v.toString();
    if (v && v.nodeType === 1) return '<' + v.localName + (v.id ? '#' + v.id : '') + (v.className && typeof v.className === 'string' ? '.' + v.className.trim().split(/\s+/).join('.') : '') + '>';
    if (v && v.nodeType) return v.nodeName;
    if (depth > 1) return Array.isArray(v) ? '[…]' : '{…}';
    try {
      if (Array.isArray(v)) return '[' + v.slice(0, 20).map(x => show(x, depth + 1)).join(', ') + (v.length > 20 ? ', …' : '') + ']';
      const keys = Object.keys(v).slice(0, 20);
      return '{' + keys.map(k => k + ': ' + show(v[k], depth + 1)).join(', ') + (Object.keys(v).length > 20 ? ', …' : '') + '}';
    } catch (e) { return String(v); }
  };
  Object.defineProperty(globalThis, '__lilyInspect', { configurable: true, value: (arg) => {
    const m = JSON.parse(arg);
    try {
      switch (m.op) {
        case 'attr': {
          const el = find(m.path, m.name);
          if (m.value === null) el.removeAttribute(m.attr); else el.setAttribute(m.attr, m.value);
          return JSON.stringify({ ok: true });
        }
        case 'remove': {
          const el = find(m.path, m.name);
          removed.set(m.key, { el, parent: el.parentNode, next: el.nextSibling });
          el.remove();
          return JSON.stringify({ ok: true });
        }
        case 'restore': {
          const r = removed.get(m.key);
          if (!r) throw new Error('nothing to put back');
          r.parent.insertBefore(r.el, r.next && r.next.parentNode === r.parent ? r.next : null);
          removed.delete(m.key);
          return JSON.stringify({ ok: true });
        }
        case 'eval': {
          // $0 is the element selected in the inspector, as in DevTools.
          let selected = null;
          try { if (m.path) selected = find(m.path, m.name); } catch (e) {}
          Object.defineProperty(globalThis, '$0', { configurable: true, writable: true, value: selected });
          const v = (0, eval)(m.code);
          return JSON.stringify({ ok: true, value: show(v, 0), type: v === null ? 'null' : typeof v });
        }
      }
      throw new Error('unknown operation ' + m.op);
    } catch (e) {
      return JSON.stringify({ ok: false, error: String(e && e.message || e) });
    }
  }});
})();"#;

/// A node's path from the document, as the helper's `find` walks it: one step per element, its index among its parent's
/// elements; a text node's last step is negative, `-1 - k` with `k` its index among its parent's text nodes that are not
/// white space alone. Elements and such text are the same in the page's scripts' DOM and in the host's, which may differ
/// on the white space between them (the scripts' keeps the white space after a doctype, the parser drops it).
fn path_of(dom: &Dom, e: ElementId) -> Option<Vec<i64>> {
    let mut path = Vec::new();
    let mut at = e;
    while at != DOCUMENT {
        let parent = dom[at].parent?;
        let siblings = &dom[parent].children;
        let step = if dom[at].is_text() {
            let texts = siblings.iter().filter(|&&c| dom[c].is_text() && dom[c].text.as_deref().is_some_and(|t| !t.trim().is_empty()));
            -1 - texts.take_while(|&&c| c != at).count() as i64
        } else {
            siblings.iter().filter(|&&c| !dom[c].tag.starts_with('#')).position(|&c| c == at)? as i64
        };
        path.push(step);
        at = parent;
    }
    path.reverse();
    Some(path)
}

fn path_json(path: Vec<i64>) -> Json {
    Json::Array(path.into_iter().map(|i| Json::Number(i as f64)).collect())
}

/// A short name for an element: `div#main.card.wide`.
fn label_of(dom: &Dom, e: ElementId) -> String {
    let el = &dom[e];
    if el.is_text() {
        return "#text".into();
    }
    let mut out = el.local_name().to_string();
    if let Some(id) = el.id().filter(|i| !i.is_empty()) {
        out.push('#');
        out.push_str(id);
    }
    for c in el.attr("class").map(lilyframe_compiler::html::class_words).into_iter().flatten().take(3) {
        out.push('.');
        out.push_str(c);
    }
    out
}

/// Whether a DOM node is shown in the tree: elements, and text that is not white space alone.
fn shown_in_tree(dom: &Dom, c: ElementId) -> bool {
    let el = &dom[c];
    if el.is_text() {
        return el.text.as_deref().is_some_and(|t| !t.trim().is_empty());
    }
    el.tag != "#comment" && !el.tag.starts_with("#doctype")
}

/// The page's DOM as the changes see it: its scripts' (the bridge's mirror), its kept site's, or its states' copy.
fn dom_of<'b>(scripts: &'b Option<(&mut Scripts, &mut dyn JsWorld)>, live: &'b Option<&mut LiveSite>, view: &'b View) -> Option<&'b Dom> {
    if let Some((s, _)) = scripts
        && let Some(l) = s.live.as_ref()
    {
        return Some(l.dom());
    }
    if let Some(l) = live {
        return Some(l.dom());
    }
    view.page.live().map(|l| l.dom())
}

fn ok() -> Json {
    obj(vec![("ok", Json::Bool(true))])
}

impl Inspector {
    pub fn new() -> Inspector {
        Inspector::default()
    }

    /// The events since the last call (`hovered`, `picked`, `changed`), as JSON texts.
    pub fn take_events(&mut self) -> Vec<String> {
        std::mem::take(&mut self.events)
    }

    fn event(&mut self, name: &str, mut fields: Vec<(&str, Json)>) {
        fields.push(("event", s(name)));
        self.events.push(json::stringify(&obj(fields)));
    }

    /// The edits in force are given back to the compiler (`cascade::set_edits`): a host that inspects pages on several
    /// threads, or that closes its inspector, calls it (with none on close: `close`).
    pub fn close(&mut self) {
        cascade::set_edits(&Default::default());
        self.pick = false;
        self.highlight = None;
        self.paint_highlight = None;
    }

    /// Pick mode turned on or off by the host (a key over the page, the inspector opened with it): the UI is told
    /// (`pick`).
    pub fn set_pick(&mut self, on: bool) {
        if self.pick == on {
            return;
        }
        self.pick = on;
        if !on {
            self.highlight = self.selected;
            self.quiet = true;
        }
        self.event("pick", vec![("on", Json::Bool(on))]);
    }

    /// Where the host docked the UI (`right`, `bottom`): the UI is told (`docked`).
    pub fn docked(&mut self, side: &str) {
        self.event("docked", vec![("side", s(side))]);
    }

    /// Device mode changed (`device`): the UI, its device bar and the agents are told; what it is, remembered.
    fn device_changed(&mut self) {
        let fields = match self.device.to_json() {
            Json::Object(m) => m.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        self.event("device", fields.iter().map(|(k, v)| (k.as_str(), v.clone())).collect());
        let pref = self.device.to_pref();
        if self.prefs.get("device") != Some(&pref) {
            self.prefs.insert("device".to_string(), pref);
            self.prefs_changed = true;
        }
    }

    /// Device mode changed by the host (Cmd+Shift+M, a handle dragged): `change` applied, the UI told when it changed
    /// anything. Sizes are kept within `device::MIN_SIZE` and `MAX_SIZE`.
    pub fn change_device(&mut self, change: impl FnOnce(&mut Device)) {
        let before = self.device.clone();
        change(&mut self.device);
        let d = &mut self.device;
        (d.width, d.height) = (d.width.round().clamp(device::MIN_SIZE, device::MAX_SIZE), d.height.round().clamp(device::MIN_SIZE, device::MAX_SIZE));
        if self.device != before {
            self.device_changed();
        }
    }

    /// The scale the host drew the page at in device mode: the UI is told when it changed (its zoom shows it).
    pub fn device_shown(&mut self, scale: f32) {
        if (scale - self.device.scale).abs() > 0.0005 {
            self.device.scale = scale;
            let fields = match self.device.to_json() {
                Json::Object(m) => m.into_iter().collect::<Vec<_>>(),
                _ => Vec::new(),
            };
            self.event("device", fields.iter().map(|(k, v)| (k.as_str(), v.clone())).collect());
        }
    }

    /// Device mode as it was left (the remembered settings): the host calls it when the inspector opens, and turns it
    /// off when it closes (`change_device`), as DevTools does, without forgetting it.
    pub fn device_from_prefs(&mut self) {
        let Some(p) = self.prefs.get("device").cloned() else { return };
        let mut d = Device::default();
        let mut ask = vec![("on", p.get("on").cloned().unwrap_or(Json::Bool(false))), ("device", p.get("device").cloned().unwrap_or(s(device::RESPONSIVE)))];
        if let Some(z) = p.get("zoom") {
            ask.push(("zoom", z.clone()));
        }
        if p.get("device").and_then(Json::str).is_some_and(|name| device::preset_named(name).is_some()) {
            if p.get("landscape").and_then(Json::boolean) == Some(true) {
                ask.push(("rotate", Json::Bool(true)));
            }
        } else {
            for k in ["width", "height"] {
                if let Some(v) = p.get(k) {
                    ask.push((k, v.clone()));
                }
            }
        }
        if d.apply(&obj(ask)).is_ok() {
            d.scale = self.device.scale;
            self.device = d;
        }
    }

    /// An agent connected to the inspector or left (`agent`): the UI shows it. `connected`: whether one still is.
    pub fn agent(&mut self, connected: bool, name: &str) {
        self.event("agent", vec![("connected", Json::Bool(connected)), ("name", s(name))]);
    }

    /// Someone other than the UI (an agent, `by`) selected a node: the UI follows (`select {node, by}`). Not raised for
    /// the UI's own `node.select`, which would race with its next one.
    pub fn selected_by(&mut self, by: &str) {
        let node = self.selected.map_or(Json::Null, |n| s(n.name()));
        self.event("select", vec![("node", node), ("by", s(by))]);
    }

    /// The first element of the page that `selector` matches is selected, as if the user had: what the UI opens on (`hello`), or
    /// goes to when it is `up` already. False, and nothing changes, when it matches none or is no selector.
    pub fn select_first(&mut self, t: &mut Target, selector: &str, up: bool) -> bool {
        let wanted = obj(vec![("text", s(selector)), ("limit", n(1.0))]);
        // (A text that is no selector is searched for in the page's words: not what is meant here.)
        let found = self.query(t, &wanted).ok().filter(|f| f.get("how").and_then(Json::str) == Some("selector"));
        let node = found.as_ref().and_then(|f| f.get("nodes")?.array().first()?.get("node")?.str()).and_then(NodeRef::parse);
        let Some(node) = node else { return false };
        (self.selected, self.highlight, self.quiet) = (Some(node), Some(node), true);
        if up {
            self.selected_by("program");
        }
        true
    }

    /// The changes made so far, oldest first, as the UI lists them.
    pub fn change_labels(&self) -> Vec<String> {
        self.changes.iter().map(|(_, l)| l.clone()).collect()
    }

    /// Answers a batch of requests (a JSON array, or one request): one answer per request, in order, as JSON texts.
    pub fn handle_batch(&mut self, batch: &str, t: &mut Target) -> Vec<String> {
        let Some(parsed) = json::parse_limited(batch, 32) else { return vec![json::stringify(&obj(vec![("error", s("malformed request"))]))] };
        let requests: Vec<Json> = match parsed {
            Json::Array(a) => a,
            one => vec![one],
        };
        requests.iter().map(|r| json::stringify(&self.handle(r, t))).collect()
    }

    /// Answers one request: `{"id": n, "result": …}` or `{"id": n, "error": "…"}`.
    pub fn handle(&mut self, request: &Json, t: &mut Target) -> Json {
        let id = request.get("id").cloned().unwrap_or(Json::Null);
        let op = request.get("op").and_then(Json::str).unwrap_or("");
        match self.answer(op, request, t) {
            Ok(result) => obj(vec![("id", id), ("result", result)]),
            Err(e) => obj(vec![("id", id), ("error", s(e))]),
        }
    }

    fn node_arg(request: &Json) -> Result<NodeRef, String> {
        request.get("node").and_then(Json::str).and_then(NodeRef::parse).ok_or_else(|| "no such node".to_string())
    }

    fn answer(&mut self, op: &str, r: &Json, t: &mut Target) -> Result<Json, String> {
        match op {
            "hello" => Ok(self.hello(t)),
            "tree.root" => self.tree_root(t),
            "tree.children" => {
                let node = Self::node_arg(r)?;
                Ok(Json::Array(self.children(t, node)))
            }
            "tree.path" => {
                let node = Self::node_arg(r)?;
                Ok(Json::Array(self.path(t, node).into_iter().map(|n| s(n.name())).collect()))
            }
            "overlay.highlight" => {
                let node = r.get("node").and_then(Json::str).and_then(NodeRef::parse);
                self.highlight = node;
                self.quiet = r.get("quiet").and_then(Json::boolean) == Some(true);
                if let Some(node) = node
                    && r.get("reveal").and_then(Json::boolean) == Some(true)
                {
                    self.reveal(t, node);
                }
                Ok(ok())
            }
            "overlay.pick" => {
                self.pick = r.get("on").and_then(Json::boolean).unwrap_or(!self.pick);
                if !self.pick {
                    self.highlight = self.selected;
                    self.quiet = true;
                }
                Ok(obj(vec![("pick", Json::Bool(self.pick))]))
            }
            "node.select" => {
                let node = Self::node_arg(r)?;
                self.selected = Some(node);
                self.highlight = Some(node);
                self.quiet = true;
                Ok(ok())
            }
            "node.query" => self.query(t, r),
            "node.describe" => {
                let node = Self::node_arg(r)?;
                self.describe(t, node)
            }
            "style.toggle" => self.style_toggle(t, r),
            "style.set" => self.style_set(t, r),
            "inline.set" => {
                let node = Self::node_arg(r)?;
                let text = r.get("text").and_then(Json::str).unwrap_or("").to_string();
                self.set_attribute(t, node, "style", Some(text), "Edited the style attribute")
            }
            "class.toggle" => self.class_toggle(t, r),
            "attr.set" => {
                let node = Self::node_arg(r)?;
                let name = r.get("name").and_then(Json::str).ok_or("no attribute name")?.to_string();
                let value = r.get("value").and_then(Json::str).map(str::to_string);
                let label = format!("Set {name}");
                self.set_attribute(t, node, &name, value, &label)
            }
            "node.hide" => self.hide(t, r),
            "node.remove" => {
                let node = Self::node_arg(r)?;
                self.remove(t, node)
            }
            "undo" => self.undo(t),
            "changes" => Ok(Json::Array(self.change_labels().into_iter().map(s).collect())),
            "paint.at" => {
                let (x, y) = (r.get("x").and_then(Json::num).unwrap_or(0.0) as f32, r.get("y").and_then(Json::num).unwrap_or(0.0) as f32);
                Ok(self.paint_at(t, x, y))
            }
            "paint.highlight" => {
                self.paint_highlight = r.get("rect").map(|a| {
                    let v: Vec<f32> = a.array().iter().map(|x| x.num().unwrap_or(0.0) as f32).collect();
                    Rect::new(*v.first().unwrap_or(&0.0), *v.get(1).unwrap_or(&0.0), *v.get(2).unwrap_or(&0.0), *v.get(3).unwrap_or(&0.0))
                });
                Ok(ok())
            }
            "stats" => Ok(self.stats(t)),
            "console.eval" => {
                let code = r.get("code").and_then(Json::str).unwrap_or("");
                self.eval(t, code)
            }
            "console.read" => {
                let from = r.get("from").and_then(Json::int).unwrap_or(0).max(0) as usize;
                let Some((sc, _)) = t.scripts.as_ref() else { return Ok(obj(vec![("next", n(0.0)), ("messages", Json::Array(Vec::new()))])) };
                let all = sc.messages();
                let list = all.iter().skip(from).map(|(level, text)| obj(vec![("level", s(level.clone())), ("text", s(text.clone()))])).collect();
                Ok(obj(vec![("next", n(all.len() as f64)), ("messages", Json::Array(list))]))
            }
            "agent.context" => self.context(t, r),
            "dock" => {
                let side = r.get("side").and_then(Json::str).unwrap_or("right");
                if !matches!(side, "right" | "bottom" | "window") {
                    return Err(format!("cannot dock {side}"));
                }
                self.dock_request = Some(side.to_string());
                Ok(ok())
            }
            "close" => {
                self.close_request = true;
                Ok(ok())
            }
            "open" => {
                self.open_request = true;
                Ok(ok())
            }
            "prefs.set" => self.set_pref(r),
            "device.get" => {
                let mut state = self.device.to_json();
                if let Json::Object(m) = &mut state {
                    m.insert("presets".to_string(), Device::presets_json());
                }
                Ok(state)
            }
            "device.set" => {
                if !self.offers_device {
                    return Err("this host has no device mode".into());
                }
                let before = self.device.clone();
                self.device.apply(r)?;
                if let Some(open) = r.get("menu").and_then(Json::boolean) {
                    self.device_menu = open && self.device.on;
                }
                if !self.device.on {
                    self.device_menu = false;
                }
                if self.device != before {
                    self.device_changed();
                }
                Ok(self.device.to_json())
            }
            "network.list" => self.network_list(t, r),
            "network.body" => self.network_body(t, r),
            "network.clear" => self.network_clear(t),
            "network.record" => self.network_record(t, r),
            "storage.list" | "storage.usage" | "storage.set" | "storage.remove" | "storage.clear" | "idb.start" | "idb.result" => self.storage(t, op, r),
            "sources.list" => self.sources_list(t),
            "sources.read" => self.sources_read(t, r),
            _ => Err(format!("unknown request {op}")),
        }
    }

    fn hello(&self, t: &Target) -> Json {
        let dom = dom_of(&t.scripts, &t.live, t.view).is_some();
        let editable = t.scripts.is_some() || t.live.is_some() || t.view.page.live().is_some();
        let mut features = vec!["tree", "overlay", "pick", "describe", "paint", "stats", "prefs"];
        if dom {
            features.extend(["rules", "query"]);
        }
        if editable && dom {
            features.extend(["edit", "hide", "remove", "undo"]);
        }
        if t.scripts.is_some() {
            features.extend(["console", "storage"]);
        }
        if dom || t.scripts.is_some() {
            features.push("network");
        }
        if Self::site_of(t).is_some() || dom {
            features.push("sources");
        }
        features.push("performance");
        if self.offers_device {
            features.push("device");
        }
        obj(vec![
            ("host", s(t.info.host.clone())),
            ("title", s(t.info.title.clone())),
            ("url", s(t.info.url.clone())),
            ("kind", s(if dom { "page" } else { "core" })),
            ("features", Json::Array(features.into_iter().map(s).collect())),
            ("changes", Json::Array(self.change_labels().into_iter().map(s).collect())),
            ("selected", self.selected.map_or(Json::Null, |n| s(n.name()))),
            ("agents", n(self.agents as f64)),
            ("prefs", Json::Object(self.prefs.clone())),
            ("device", self.device.to_json()),
        ])
    }

    /// `prefs.set {key, value}`: one of the UI's remembered settings (a null value forgets it). A key is a short word, a
    /// value small: the UI cannot make the host keep more than `PREFS_MAX` bytes.
    fn set_pref(&mut self, r: &Json) -> Result<Json, String> {
        let key = r.get("key").and_then(Json::str).unwrap_or("");
        if key.is_empty() || key.len() > 64 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) {
            return Err(format!("not a setting's name: {key:?}"));
        }
        let value = r.get("value").cloned().unwrap_or(Json::Null);
        let mut next = self.prefs.clone();
        if value.is_null() {
            next.remove(key);
        } else {
            next.insert(key.to_string(), value);
        }
        if json::stringify(&Json::Object(next.clone())).len() > PREFS_MAX {
            return Err("too much to remember".to_string());
        }
        if next != self.prefs {
            self.prefs = next;
            self.prefs_changed = true;
        }
        Ok(ok())
    }

    /// The UI's remembered settings, as the host saved them (a JSON object; anything else is ignored).
    pub fn load_prefs(&mut self, text: &str) {
        if text.len() > PREFS_MAX {
            return;
        }
        if let Some(Json::Object(map)) = json::parse_limited(text, 8) {
            self.prefs = map;
            self.prefs_changed = false;
        }
    }

    /// One of the UI's remembered settings (the host reads `dock` to open where it was left).
    pub fn pref(&self, key: &str) -> Option<&Json> {
        self.prefs.get(key)
    }

    /// One of the settings remembered by the host itself (device mode as a page of another process left it).
    pub fn remember(&mut self, key: &str, value: Json) {
        if self.prefs.get(key) != Some(&value) {
            self.prefs.insert(key.to_string(), value);
            self.prefs_changed = true;
        }
    }

    /// The settings to save, when they changed since the last call (a JSON object), else None.
    pub fn take_prefs(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.prefs_changed) {
            return None;
        }
        Some(json::stringify(&Json::Object(self.prefs.clone())))
    }

    /// The page's elements' nodes and back, read again when the page changed since.
    fn refresh_places(&mut self, view: &View) {
        let key = (view.frames, view.page.nodes.len(), view.page.live().map_or(0, |l| l.dom().nodes.len()));
        if key == self.places_key && !self.places.is_empty() {
            return;
        }
        self.places_key = key;
        self.places = view.page.live().map(|l| l.element_places().into_iter().collect()).unwrap_or_default();
        self.elements = self.places.iter().map(|(&e, &n)| (n, e)).collect();
    }

    /// The page node a protocol node is drawn by (None: no box).
    fn page_node(&mut self, view: &View, node: NodeRef) -> Option<usize> {
        match node {
            NodeRef::Core(n) => (n < view.page.nodes.len()).then_some(n),
            NodeRef::Element(e) => {
                self.refresh_places(view);
                self.places.get(&e).copied()
            }
        }
    }

    /// The protocol node for a page node: its element, or its nearest ancestor's that has one (a generated box, an
    /// anonymous one); the core node itself on a page without a DOM.
    fn node_for(&mut self, view: &View, page_node: usize) -> Option<NodeRef> {
        if view.page.live().is_none() {
            return Some(NodeRef::Core(page_node));
        }
        self.refresh_places(view);
        let mut at = Some(page_node);
        while let Some(n) = at {
            if let Some(&e) = self.elements.get(&n) {
                return Some(NodeRef::Element(e));
            }
            at = view.page.nodes.get(n).and_then(|node| node.parent);
        }
        None
    }

    fn tree_root(&mut self, t: &mut Target) -> Result<Json, String> {
        let root = match dom_of(&t.scripts, &t.live, t.view) {
            Some(_) => NodeRef::Element(DOCUMENT),
            None => NodeRef::Core(t.view.page.root()),
        };
        let children = self.children(t, root);
        Ok(obj(vec![("node", s(root.name())), ("children", Json::Array(children))]))
    }

    /// A node's children as the tree shows them.
    fn children(&mut self, t: &mut Target, node: NodeRef) -> Vec<Json> {
        match node {
            NodeRef::Element(e) => {
                let Some(dom) = dom_of(&t.scripts, &t.live, t.view) else { return Vec::new() };
                if e >= dom.nodes.len() {
                    return Vec::new();
                }
                let kids: Vec<ElementId> = dom[e].held().filter(|&c| shown_in_tree(dom, c)).collect();
                let rows: Vec<(ElementId, Json)> = kids.iter().map(|&c| (c, Self::element_row(dom, c))).collect();
                self.refresh_places(t.view);
                rows.into_iter()
                    .map(|(c, mut row)| {
                        let shown = self.places.get(&c).is_some_and(|&p| {
                            t.view.doc.box_of(p).is_some_and(|b| b.width > 0.0 || b.height > 0.0)
                                && t.view.page.nodes[p].style.display() != crate::style::DISPLAY_NONE
                        });
                        if let Json::Object(m) = &mut row {
                            m.insert("shown".into(), Json::Bool(shown || dom_of(&t.scripts, &t.live, t.view).is_some_and(|d| d[c].is_text())));
                        }
                        row
                    })
                    .collect()
            }
            NodeRef::Core(p) => {
                let Some(node) = t.view.page.nodes.get(p) else { return Vec::new() };
                node.children.clone().into_iter().map(|c| Self::core_row(t.view, c)).collect()
            }
        }
    }

    fn element_row(dom: &Dom, c: ElementId) -> Json {
        let el = &dom[c];
        if el.is_text() {
            return obj(vec![
                ("node", s(NodeRef::Element(c).name())),
                ("kind", s("text")),
                ("text", s(preview(el.text.as_deref().unwrap_or(""), TEXT_PREVIEW))),
                ("children", n(0.0)),
            ]);
        }
        let kids: Vec<ElementId> = el.held().filter(|&k| shown_in_tree(dom, k)).collect();
        // One short text child: shown inline, as DevTools shows `<b>bold</b>`.
        let inline_text = match kids.as_slice() {
            [only] if dom[*only].is_text() => dom[*only].text.as_deref().map(|t| preview(t, 80)).filter(|t| t.chars().count() < 80),
            _ => None,
        };
        let mut fields = vec![
            ("node", s(NodeRef::Element(c).name())),
            ("kind", s("element")),
            ("tag", s(el.local_name())),
            ("attrs", Json::Array(el.attributes.iter().take(24).map(|(k, v)| Json::Array(vec![s(k.clone()), s(preview(v, 120))])).collect())),
            ("children", n(if inline_text.is_some() { 0.0 } else { kids.len() as f64 })),
        ];
        if let Some(text) = inline_text {
            fields.push(("text", s(text)));
        }
        obj(fields)
    }

    fn core_row(view: &View, c: usize) -> Json {
        let node = &view.page.nodes[c];
        let tag = node.tag.clone().or_else(|| node.name.clone()).unwrap_or_else(|| if node.text.is_some() { "#text".into() } else { "box".into() });
        let mut fields = vec![
            ("node", s(NodeRef::Core(c).name())),
            ("kind", s(if node.text.is_some() && node.children.is_empty() { "text" } else { "element" })),
            ("tag", s(tag.to_string())),
            ("attrs", Json::Array(node.label.iter().map(|l| Json::Array(vec![s("label"), s(preview(l, 80))])).collect())),
            ("children", n(node.children.len() as f64)),
            ("shown", Json::Bool(node.style.display() != crate::style::DISPLAY_NONE)),
        ];
        if let Some(text) = &node.text {
            fields.push(("text", s(preview(text, TEXT_PREVIEW))));
        }
        obj(fields)
    }

    /// A node's ancestors, the root first, itself last: what the tree opens to show it.
    fn path(&mut self, t: &mut Target, node: NodeRef) -> Vec<NodeRef> {
        let mut out = vec![node];
        match node {
            NodeRef::Element(e) => {
                if let Some(dom) = dom_of(&t.scripts, &t.live, t.view) {
                    let mut at = dom.nodes.get(e).and_then(|el| el.parent);
                    while let Some(p) = at {
                        out.push(NodeRef::Element(p));
                        at = dom[p].parent;
                    }
                }
            }
            NodeRef::Core(n) => {
                let mut at = t.view.page.nodes.get(n).and_then(|x| x.parent);
                while let Some(p) = at {
                    out.push(NodeRef::Core(p));
                    at = t.view.page.nodes[p].parent;
                }
            }
        }
        out.reverse();
        out
    }

    /// The border box of a page node where it is drawn, in the view's space (the window's, the view's origin added).
    fn drawn_box(view: &mut View, p: usize) -> Option<(Rect, crate::core::LayoutBox)> {
        let (b, _) = view.doc.read_box(p)?;
        let dy = view.shift(Some(p));
        let r = Rect::new(view.bounds.x + b.drawn_x as f32 - view.across(p), view.bounds.y + b.drawn_y as f32 + dy, b.drawn_width as f32, b.drawn_height as f32);
        Some((r, b))
    }

    /// Scrolls the page so that the node shows, when it is out of the view.
    fn reveal(&mut self, t: &mut Target, node: NodeRef) {
        let Some(p) = self.page_node(t.view, node) else { return };
        let Some((r, _)) = Self::drawn_box(t.view, p) else { return };
        let b = t.view.bounds;
        if r.y < b.y || r.bottom() > b.bottom() {
            let y = t.view.scroll_y() + (r.y - b.y) - b.h / 3.0;
            t.view.set_scroll_y(y.max(0.0));
        }
    }

    fn describe(&mut self, t: &mut Target, node: NodeRef) -> Result<Json, String> {
        let p = self.page_node(t.view, node);
        let mut fields: Vec<(&str, Json)> = vec![("node", s(node.name()))];
        // Its DOM side: its name, attributes, classes, rules.
        let mut rules: Vec<MatchedRule> = Vec::new();
        let mut inline: Option<String> = None;
        if let NodeRef::Element(e) = node {
            let dom = dom_of(&t.scripts, &t.live, t.view).ok_or("the page has no DOM")?;
            let el = dom.nodes.get(e).ok_or("no such node")?;
            fields.push(("label", s(label_of(dom, e))));
            fields.push(("tag", s(el.local_name())));
            if el.is_text() {
                fields.push(("text", s(preview(el.text.as_deref().unwrap_or(""), 2000))));
            }
            fields.push((
                "classes",
                Json::Array(el.attr("class").map(lilyframe_compiler::html::class_words).into_iter().flatten().map(s).collect()),
            ));
            fields.push(("attrs", Json::Array(el.attributes.iter().map(|(k, v)| Json::Array(vec![s(k.clone()), s(v.clone())])).collect())));
            inline = el.attr("style").map(str::to_string);
            if !el.is_text() {
                rules = t.view.page.live_mut().map(|l| l.matched_rules(e)).unwrap_or_default();
            }
        } else if let NodeRef::Core(c) = node {
            let n = t.view.page.nodes.get(c).ok_or("no such node")?;
            fields.push(("label", s(n.tag.as_deref().or(n.name.as_deref()).unwrap_or("box"))));
            if let Some(text) = &n.text {
                fields.push(("text", s(preview(text, 2000))));
            }
        }
        // The rules, the style attribute's declarations as written (those switched off in it among them).
        let written = inline_declarations(inline.as_deref().unwrap_or(""));
        let mut out_rules = Vec::new();
        let compiled_inline: Vec<bool> = rules.iter().find(|r| r.origin == "inline").map(|r| r.declarations.iter().map(|d| d.overridden).collect()).unwrap_or_default();
        if matches!(node, NodeRef::Element(_)) && fields.iter().all(|(k, _)| *k != "text") {
            let mut over = compiled_inline.into_iter();
            let decls: Vec<Json> = written
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    let overridden = if d.disabled { false } else { over.next().unwrap_or(false) };
                    obj(vec![
                        ("index", n(i as f64)),
                        ("property", s(d.property.clone())),
                        ("value", s(d.value.clone())),
                        ("important", Json::Bool(d.important)),
                        ("overridden", Json::Bool(overridden)),
                        ("disabled", Json::Bool(d.disabled)),
                        ("edited", Json::Bool(false)),
                    ])
                })
                .collect();
            out_rules.push(obj(vec![
                ("rule", s("inline")),
                ("selectors", s("element.style")),
                ("sheet", s("style attribute")),
                ("origin", s("inline")),
                ("specificity", Json::Array(vec![n(1.0), n(0.0), n(0.0), n(0.0)])),
                ("conditions", Json::Array(Vec::new())),
                ("declarations", Json::Array(decls)),
            ]));
        }
        for rule in rules.iter().filter(|r| r.origin != "inline") {
            out_rules.push(Self::rule_json(rule));
        }
        // What applies, property by property: the winning declaration's value and where it came from.
        let mut computed: BTreeMap<String, Json> = BTreeMap::new();
        for rule in rules.iter().filter(|r| r.pseudo.is_none()) {
            for d in rule.declarations.iter().filter(|d| !d.overridden && !d.disabled) {
                computed.entry(d.property.clone()).or_insert_with(|| obj(vec![("value", s(d.value.clone())), ("from", s(rule.selectors.clone()))]));
            }
        }
        // Its box and layout, from the core.
        if let Some(p) = p
            && let Some((r, b)) = Self::drawn_box(t.view, p)
        {
            let sides = |v: [f64; 4]| Json::Array(v.iter().map(|&x| n(x)).collect());
            fields.push((
                "box",
                obj(vec![
                    ("rect", rect_json(r)),
                    ("width", n(b.width)),
                    ("height", n(b.height)),
                    ("margin", sides(b.margin)),
                    ("border", sides(b.border)),
                    ("padding", sides(b.padding)),
                    ("client", Json::Array(vec![n(b.client_width), n(b.client_height)])),
                    ("scroll", Json::Array(vec![n(b.scroll_width), n(b.scroll_height), n(b.scroll_x), n(b.scroll_y)])),
                    ("scrolls", Json::Bool(b.flags & crate::core::BOX_SCROLLS != 0)),
                    ("fixed", Json::Bool(b.flags & crate::core::BOX_FIXED != 0)),
                    ("inline", Json::Bool(b.flags & crate::core::BOX_INLINE != 0)),
                ]),
            ));
            let used = |k: &str, v: f64| (k.to_string(), obj(vec![("value", s(format!("{}px", (v * 100.0).round() / 100.0))), ("from", s("layout"))]));
            // `width` and `height` as getComputedStyle reads them: the content box's, the border box's under
            // `box-sizing: border-box`.
            let border_box = computed.get("box-sizing").and_then(|c| c.get("value")).and_then(Json::str) == Some("border-box");
            let (inner_w, inner_h) = if border_box {
                (b.width, b.height)
            } else {
                (b.width - b.border[0] - b.border[2] - b.padding[0] - b.padding[2], b.height - b.border[1] - b.border[3] - b.padding[1] - b.padding[3])
            };
            for (k, v) in [("width", inner_w.max(0.0)), ("height", inner_h.max(0.0))] {
                let (k, v) = used(k, v);
                computed.insert(k, v);
            }
            for (i, side) in ["left", "top", "right", "bottom"].iter().enumerate() {
                for (what, v) in [("margin", b.margin[i]), ("padding", b.padding[i])] {
                    let (k, v) = used(&format!("{what}-{side}"), v);
                    computed.insert(k, v);
                }
                let (k, v) = used(&format!("border-{side}-width"), b.border[i]);
                computed.insert(k, v);
            }
            let node = &t.view.page.nodes[p];
            let style = &node.style;
            let mut layout = vec![
                ("display", s(display_name(style.display()))),
                ("position", s(position_name(style.position()))),
                ("overflow", s(format!("{} {}", overflow_name(style.overflow()), overflow_name(style.overflow_y())))),
                ("clips", Json::Bool(style.clips())),
                ("scrolls", Json::Bool(style.user_scrolls())),
                ("stacking", Json::Bool(style.stacking_context())),
                ("transformed", Json::Bool(style.transformed())),
                ("children", n(node.children.len() as f64)),
            ];
            if let Some(z) = node.z_index {
                layout.push(("zIndex", n(z as f64)));
            }
            if let Some(o) = node.group_opacity {
                layout.push(("opacity", n(o)));
            }
            if node.filter.is_some() {
                layout.push(("filter", Json::Bool(true)));
            }
            if node.mask.is_some() {
                layout.push(("mask", Json::Bool(true)));
            }
            if node.clip_path.is_some() {
                layout.push(("clipPath", Json::Bool(true)));
            }
            if node.backdrop.is_some() {
                layout.push(("backdrop", Json::Bool(true)));
            }
            if node.blend != 0 {
                layout.push(("blend", n(node.blend as f64)));
            }
            if let Some(shadows) = &node.shadows {
                layout.push(("shadows", n(shadows.len() as f64)));
            }
            if let Some(grid) = &node.grid {
                let names = ["columns", "rows", "areas", "autoColumns", "autoRows"];
                let g = names.iter().zip(grid.iter()).filter(|(_, v)| !v.is_empty()).map(|(k, v)| (*k, s(v.clone()))).collect();
                layout.push(("grid", obj(g)));
            }
            // Where its children are: a flex or grid container's items (their boxes), for the overlay's lines.
            let mut items = Vec::new();
            for &c in node.children.clone().iter().take(64) {
                if let Some((cr, _)) = Self::drawn_box(t.view, c) {
                    items.push(rect_json(cr));
                }
            }
            layout.push(("items", Json::Array(items)));
            fields.push(("layout", obj(layout)));
        }
        fields.push(("rules", Json::Array(out_rules)));
        fields.push(("computed", Json::Object(computed)));
        fields.push(("editable", Json::Bool(t.scripts.is_some() || t.live.is_some())));
        Ok(obj(fields))
    }

    fn rule_json(rule: &MatchedRule) -> Json {
        let decls = rule
            .declarations
            .iter()
            .map(|d| {
                obj(vec![
                    ("index", n(d.index as f64)),
                    ("property", s(d.property.clone())),
                    ("value", s(d.value.clone())),
                    ("important", Json::Bool(d.important)),
                    ("overridden", Json::Bool(d.overridden)),
                    ("disabled", Json::Bool(d.disabled)),
                    ("edited", Json::Bool(d.edited)),
                ])
            })
            .collect();
        let (a, b, c) = rule.specificity;
        obj(vec![
            ("rule", s(format!("{}", rule.order))),
            ("selectors", s(rule.selectors.clone())),
            ("sheet", s(rule.sheet.clone())),
            ("origin", s(rule.origin)),
            ("specificity", Json::Array(vec![n(0.0), n(a as f64), n(b as f64), n(c as f64)])),
            ("conditions", Json::Array(rule.conditions.iter().cloned().map(s).collect())),
            ("pseudo", rule.pseudo.clone().map_or(Json::Null, s)),
            ("declarations", Json::Array(decls)),
        ])
    }

    // Changes.

    /// The page's DOM, for a change: its element's path, its name and its attribute's value.
    fn element_info(t: &Target, e: ElementId, attr: &str) -> Result<(Vec<i64>, String, Option<String>, String), String> {
        let dom = dom_of(&t.scripts, &t.live, t.view).ok_or("the page has no DOM: it cannot be changed")?;
        let el = dom.nodes.get(e).ok_or("no such node")?;
        if el.is_text() {
            return Err("a text node has no attributes".into());
        }
        let path = path_of(dom, e).ok_or("the element is no longer in the page")?;
        Ok((path, el.local_name().to_string(), el.attr(attr).map(str::to_string), label_of(dom, e)))
    }

    fn install_helper(&mut self, scripts: &mut Scripts, world: &mut dyn JsWorld, view: &mut View) -> Result<(), String> {
        if !self.helper {
            world.eval(HELPER, "lilyframe-inspector.js")?;
            let _ = (scripts, view);
            self.helper = true;
        }
        Ok(())
    }

    /// Calls the helper in the page's world (its changes then come back as any script's do).
    fn call_helper(&mut self, t: &mut Target, message: Json) -> Result<Json, String> {
        let Some((scripts, world)) = t.scripts.as_mut() else { return Err("the page runs no scripts".into()) };
        self.install_helper(scripts, *world, t.view)?;
        let answer = scripts.call_function(*world, t.view, "__lilyInspect", &json::stringify(&message));
        let parsed = json::parse(&answer).ok_or_else(|| format!("the page answered {answer:?}"))?;
        if parsed.get("ok").and_then(Json::boolean) == Some(true) {
            Ok(parsed)
        } else {
            Err(parsed.get("error").and_then(Json::str).unwrap_or("the change failed").to_string())
        }
    }

    /// Sets (or removes, `value` None) an attribute of an element, through the page's scripts or its kept site.
    fn write_attribute(&mut self, t: &mut Target, e: ElementId, name: &str, value: Option<&str>) -> Result<(), String> {
        let (path, tag, _, _) = Self::element_info(t, e, name)?;
        if t.scripts.is_some() {
            let message = obj(vec![
                ("op", s("attr")),
                ("path", path_json(path)),
                ("name", s(tag)),
                ("attr", s(name)),
                ("value", value.map_or(Json::Null, s)),
            ]);
            self.call_helper(t, message)?;
            return Ok(());
        }
        let Some(live) = t.live.as_mut() else { return Err("the page cannot be changed (a bundle)".into()) };
        let id = live.js_id(e).ok_or("the element is not in the page's site")?;
        let record = obj(vec![("o", s("attr")), ("i", n(id as f64)), ("n", s(name)), ("v", value.map_or(Json::Null, s))]);
        live.apply_json(&record);
        self.ask_recompile(t);
        Ok(())
    }

    /// Compiles the page again from its kept site and shows it in the view (a page without scripts, after a change):
    /// what a host calls when `recompile` is set and it holds the page's site.
    pub fn recompile_site(&mut self, live: &mut LiveSite, view: &mut View) -> Result<(), String> {
        let node_element: HashMap<usize, i32> = view
            .page
            .live()
            .map(|l| l.element_places().into_iter().filter_map(|(e, p)| live.js_id(e).map(|id| (p, id))).collect())
            .unwrap_or_default();
        self.recompile = false;
        view.recompile_wanted = false;
        crate::live::recompile_into(live, view, &node_element)?;
        self.places.clear();
        Ok(())
    }

    fn ask_recompile(&mut self, t: &mut Target) {
        self.recompile = true;
        t.view.recompile_wanted = true;
    }

    fn record(&mut self, change: Change, label: String) {
        self.changes.push((change, label.clone()));
        self.event("changed", vec![("label", s(label)), ("count", n(self.changes.len() as f64))]);
    }

    fn set_attribute(&mut self, t: &mut Target, node: NodeRef, name: &str, value: Option<String>, label: &str) -> Result<Json, String> {
        let NodeRef::Element(e) = node else { return Err("a core node cannot be changed".into()) };
        let (_, _, before, who) = Self::element_info(t, e, name)?;
        if before == value {
            return Ok(ok());
        }
        self.write_attribute(t, e, name, value.as_deref())?;
        self.record(Change::Attribute { element: e, name: name.to_string(), before }, format!("{label} on {who}"));
        Ok(ok())
    }

    fn class_toggle(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        let NodeRef::Element(e) = Self::node_arg(r)? else { return Err("a core node has no classes".into()) };
        let name = r.get("name").and_then(Json::str).ok_or("no class name")?.trim().to_string();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err("a class name is one word".into());
        }
        let (_, _, before, _) = Self::element_info(t, e, "class")?;
        let mut words: Vec<String> = before.as_deref().map(lilyframe_compiler::html::class_words).into_iter().flatten().map(str::to_string).collect();
        let has = words.contains(&name);
        let on = r.get("on").and_then(Json::boolean).unwrap_or(!has);
        if on == has {
            return Ok(ok());
        }
        if on {
            words.push(name.clone());
        } else {
            words.retain(|w| *w != name);
        }
        let value = (!words.is_empty() || before.is_some()).then(|| words.join(" "));
        let label = format!("{} class {name}", if on { "Added" } else { "Removed" });
        self.set_attribute(t, NodeRef::Element(e), "class", value, &label)
    }

    fn hide(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        let NodeRef::Element(e) = Self::node_arg(r)? else { return Err("a core node cannot be hidden".into()) };
        let how = r.get("how").and_then(Json::str).unwrap_or("display");
        let (property, value) = match how {
            "display" => ("display", "none"),
            "visibility" => ("visibility", "hidden"),
            "opacity" => ("opacity", "0"),
            _ => return Err(format!("cannot hide by {how}")),
        };
        let (_, _, before, _) = Self::element_info(t, e, "style")?;
        let mut decls = inline_declarations(before.as_deref().unwrap_or(""));
        // Hidden by the inspector already: shown again.
        let mine = |d: &InlineDeclaration| d.property == property && d.value == value && d.important && !d.disabled;
        let hidden = decls.iter().any(mine);
        if hidden {
            decls.retain(|d| !mine(d));
        } else {
            decls.push(InlineDeclaration { property: property.into(), value: value.into(), important: true, disabled: false });
        }
        let text = inline_text(&decls);
        let value = (!text.is_empty() || before.is_some()).then_some(text);
        let label = if hidden { format!("Showed again ({property})") } else { format!("Hid ({property}: {value})", value = if how == "display" { "none" } else { value.as_deref().map_or("", |_| "") }) };
        let label = if hidden { label } else { format!("Hid by {property}") };
        self.set_attribute(t, NodeRef::Element(e), "style", value, &label)?;
        Ok(obj(vec![("hidden", Json::Bool(!hidden))]))
    }

    fn remove(&mut self, t: &mut Target, node: NodeRef) -> Result<Json, String> {
        let NodeRef::Element(e) = node else { return Err("a core node cannot be removed".into()) };
        let dom = dom_of(&t.scripts, &t.live, t.view).ok_or("the page has no DOM")?;
        let el = dom.nodes.get(e).ok_or("no such node")?;
        let parent = el.parent.ok_or("the element is not in the page")?;
        if parent == DOCUMENT {
            return Err("the document's element stays".into());
        }
        let siblings = &dom[parent].children;
        let at = siblings.iter().position(|&c| c == e).ok_or("the element is not in the page")?;
        let before = siblings.get(at + 1).copied();
        let path = path_of(dom, e).ok_or("the element is not in the page")?;
        let (tag, who) = (el.local_name().to_string(), label_of(dom, e));
        if t.scripts.is_some() {
            let message = obj(vec![
                ("op", s("remove")),
                ("path", path_json(path)),
                ("name", s(if el.is_text() { String::new() } else { tag })),
                ("key", s(NodeRef::Element(e).name())),
            ]);
            self.call_helper(t, message)?;
        } else {
            let Some(live) = t.live.as_mut() else { return Err("the page cannot be changed (a bundle)".into()) };
            let (Some(id), Some(pid)) = (live.js_id(e), live.js_id(parent)) else { return Err("the element is not in the page's site".into()) };
            live.apply_json(&obj(vec![("o", s("remove")), ("p", n(pid as f64)), ("i", n(id as f64))]));
            self.ask_recompile(t);
        }
        if self.selected == Some(node) {
            self.selected = None;
        }
        if self.highlight == Some(node) {
            self.highlight = None;
        }
        self.record(Change::Removed { element: e, parent, before }, format!("Removed {who}"));
        Ok(ok())
    }

    /// A DOM node and what is under it as an insert record names them (`LiveSite::apply`: existing nodes by id).
    fn node_json(dom: &Dom, live: &LiveSite, e: ElementId) -> Json {
        let el = &dom[e];
        let id = n(live.js_id(e).unwrap_or(-1) as f64);
        if el.is_text() {
            return obj(vec![("i", id), ("x", s(el.text.clone().unwrap_or_default()))]);
        }
        let attrs = el.attributes.iter().map(|(k, v)| (k.clone(), s(v.clone()))).collect();
        let mut fields = vec![("i", id), ("t", s(el.tag.clone())), ("a", Json::Object(attrs))];
        if let Some(raw) = &el.text {
            fields.push(("r", s(raw.clone())));
        }
        fields.push(("c", Json::Array(el.children.iter().map(|&c| Self::node_json(dom, live, c)).collect())));
        obj(fields)
    }

    fn undo(&mut self, t: &mut Target) -> Result<Json, String> {
        let Some((change, label)) = self.changes.pop() else { return Err("nothing to undo".into()) };
        let done = match &change {
            Change::Attribute { element, name, before } => self.write_attribute(t, *element, name, before.as_deref()),
            Change::Removed { element, parent, before } => {
                if t.scripts.is_some() {
                    self.call_helper(t, obj(vec![("op", s("restore")), ("key", s(NodeRef::Element(*element).name()))])).map(|_| ())
                } else if let Some(live) = t.live.as_mut() {
                    let node = Self::node_json(live.dom(), live, *element);
                    let mut record = vec![("o", s("insert")), ("p", n(live.js_id(*parent).unwrap_or(-1) as f64)), ("n", node)];
                    if let Some(b) = before.and_then(|b| live.js_id(b)) {
                        record.push(("b", n(b as f64)));
                    }
                    live.apply_json(&obj(record));
                    self.ask_recompile(t);
                    Ok(())
                } else {
                    Err("the page cannot be changed".into())
                }
            }
            Change::Edit { key, before } => {
                match before {
                    Some(b) => self.edits.insert(key.clone(), b.clone()),
                    None => self.edits.remove(key),
                };
                cascade::set_edits(&self.edits);
                self.ask_recompile(t);
                Ok(())
            }
        };
        if let Err(e) = done {
            self.changes.push((change, label));
            return Err(e);
        }
        self.event("changed", vec![("label", s(format!("Undid: {label}"))), ("count", n(self.changes.len() as f64))]);
        Ok(obj(vec![("undone", s(label))]))
    }

    /// The rule a request names, among those that match its node.
    fn rule_of(&mut self, t: &mut Target, e: ElementId, rule: &str) -> Result<MatchedRule, String> {
        let order: i32 = rule.parse().map_err(|_| format!("no rule {rule}"))?;
        let rules = t.view.page.live_mut().map(|l| l.matched_rules(e)).unwrap_or_default();
        rules.into_iter().find(|r| r.order == order).ok_or_else(|| "the rule no longer matches the element".to_string())
    }

    fn set_edit(&mut self, t: &mut Target, key: EditKey, edit: Option<DeclarationEdit>, label: String) {
        let before = match edit {
            Some(e) => self.edits.insert(key.clone(), e),
            None => self.edits.remove(&key),
        };
        cascade::set_edits(&self.edits);
        self.ask_recompile(t);
        self.record(Change::Edit { key, before }, label);
    }

    fn style_toggle(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        let NodeRef::Element(e) = Self::node_arg(r)? else { return Err("a core node has no rules".into()) };
        let rule = r.get("rule").and_then(Json::str).ok_or("no rule")?.to_string();
        let index = r.get("decl").and_then(Json::int).ok_or("no declaration")? as i32;
        let on = r.get("on").and_then(Json::boolean).unwrap_or(true);
        if rule == "inline" {
            let (_, _, before, _) = Self::element_info(t, e, "style")?;
            let mut decls = inline_declarations(before.as_deref().unwrap_or(""));
            let d = decls.get_mut(index as usize).ok_or("no such declaration")?;
            if d.disabled != on {
                return Ok(ok());
            }
            d.disabled = !on;
            let label = format!("{} {} in the style attribute", if on { "Switched on" } else { "Switched off" }, d.property);
            return self.set_attribute(t, NodeRef::Element(e), "style", Some(inline_text(&decls)), &label);
        }
        let matched = self.rule_of(t, e, &rule)?;
        let d = matched.declarations.iter().find(|d| d.index == index).ok_or("no such declaration")?;
        let key = EditKey { order: matched.order, selectors: matched.selectors.clone(), sheet: matched.sheet.clone(), index };
        let current = self.edits.get(&key).cloned();
        let label = format!("{} {} in {}", if on { "Switched on" } else { "Switched off" }, d.property, matched.selectors);
        match (on, current) {
            (false, Some(DeclarationEdit::Disabled)) | (true, None) | (true, Some(DeclarationEdit::Value(_))) => Ok(ok()),
            (false, _) => {
                self.set_edit(t, key, Some(DeclarationEdit::Disabled), label);
                Ok(ok())
            }
            (true, Some(DeclarationEdit::Disabled)) => {
                self.set_edit(t, key, None, label);
                Ok(ok())
            }
        }
    }

    fn style_set(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        let NodeRef::Element(e) = Self::node_arg(r)? else { return Err("a core node has no rules".into()) };
        let rule = r.get("rule").and_then(Json::str).ok_or("no rule")?.to_string();
        let index = r.get("decl").and_then(Json::int).unwrap_or(-1) as i32;
        let property = r.get("property").and_then(Json::str).ok_or("no property")?.trim().to_ascii_lowercase();
        let value = r.get("value").and_then(Json::str).unwrap_or("").trim().to_string();
        // An empty value takes the declaration out (as DevTools does when its value is cleared).
        let parsed = if value.is_empty() {
            None
        } else {
            css_parser::parse_declarations(&format!("{property}: {value}")).into_iter().next().filter(|d| d.property == property && !d.value.trim().is_empty())
        };
        if !value.is_empty() && parsed.is_none() {
            return Err(format!("{property}: {value} is not a declaration"));
        }
        if rule == "inline" {
            let (_, _, before, _) = Self::element_info(t, e, "style")?;
            let mut decls = inline_declarations(before.as_deref().unwrap_or(""));
            match (index, parsed) {
                (i, Some(d)) if i >= 0 && (i as usize) < decls.len() => {
                    decls[i as usize] = InlineDeclaration { property: d.property, value: d.value, important: d.important, disabled: false }
                }
                (i, None) if i >= 0 && (i as usize) < decls.len() => {
                    decls.remove(i as usize);
                }
                (_, Some(d)) => decls.push(InlineDeclaration { property: d.property, value: d.value, important: d.important, disabled: false }),
                (_, None) => return Ok(ok()),
            }
            let label = format!("Set {property} in the style attribute");
            return self.set_attribute(t, NodeRef::Element(e), "style", Some(inline_text(&decls)), &label);
        }
        let matched = self.rule_of(t, e, &rule)?;
        let index = if index >= 0 { index } else { matched.declarations.iter().map(|d| d.index + 1).max().unwrap_or(0) };
        let key = EditKey { order: matched.order, selectors: matched.selectors.clone(), sheet: matched.sheet.clone(), index };
        let edit = match parsed {
            Some(d) => DeclarationEdit::Value(Declaration { property: d.property, value: d.value, important: d.important }),
            None => DeclarationEdit::Disabled,
        };
        let label = format!("Set {property}: {value} in {}", matched.selectors);
        self.set_edit(t, key, Some(edit), label);
        Ok(obj(vec![("decl", n(index as f64))]))
    }

    // What painted a pixel.

    /// Every draw item of the last frame over a point of the view's space, the topmost first, with the node it was
    /// drawn for.
    fn paint_at(&mut self, t: &mut Target, x: f32, y: f32) -> Json {
        let Some(list) = t.list else { return obj(vec![("items", Json::Array(Vec::new()))]) };
        let hits = items_at(list, x, y);
        let view_id = t.view.inspect_id;
        let mut out = Vec::new();
        for (i, rect, depth) in hits.into_iter().take(24) {
            let item = &list.items[i];
            let (owner_view, owner) = list.owner_of(i);
            let mut fields = vec![
                ("index", n(i as f64)),
                ("kind", s(kind_name(item.kind))),
                ("rgba", s(rgba_hex(item.rgba))),
                ("rect", rect_json(rect)),
                ("layers", n(depth as f64)),
            ];
            if item.clip >= 0 {
                fields.push(("clip", rect_json(list.clips[item.clip as usize])));
            }
            if item.matrix != 0 {
                fields.push(("matrix", Json::Array(list.matrices[item.matrix as usize - 1].iter().map(|&v| n(v as f64)).collect())));
            }
            if item.radius > 0.0 {
                fields.push(("radius", n(item.radius as f64)));
            }
            if item.texture != 0 {
                fields.push(("texture", n(item.texture as f64)));
            }
            if owner_view == view_id
                && let Some(p) = owner
                && let Some(node) = self.node_for(t.view, p)
            {
                fields.push(("node", s(node.name())));
                if let NodeRef::Element(e) = node
                    && let Some(dom) = dom_of(&t.scripts, &t.live, t.view)
                    && e < dom.nodes.len()
                {
                    fields.push(("label", s(label_of(dom, e))));
                }
            } else if owner_view != view_id {
                fields.push(("label", s(if owner_view == 0 { "the host" } else { "another view" })));
            }
            out.push(obj(fields));
        }
        obj(vec![("x", n(x as f64)), ("y", n(y as f64)), ("items", Json::Array(out))])
    }

    fn stats(&mut self, t: &mut Target) -> Json {
        let mut kinds: BTreeMap<String, Json> = BTreeMap::new();
        let (mut items, mut layers, mut masks) = (0usize, 0usize, 0usize);
        let (mut clips, mut matrices) = (0usize, 0usize);
        if let Some(list) = t.list {
            items = list.items.len();
            clips = list.clips.len();
            matrices = list.matrices.len();
            let mut count: BTreeMap<&str, usize> = BTreeMap::new();
            for item in &list.items {
                *count.entry(kind_name(item.kind)).or_default() += 1;
                layers += (item.kind == ItemKind::LayerBegin) as usize;
                masks += (item.kind == ItemKind::LayerMask) as usize;
            }
            kinds = count.into_iter().map(|(k, v)| (k.to_string(), n(v as f64))).collect();
        }
        let dom_nodes = dom_of(&t.scripts, &t.live, t.view).map_or(0, |d| d.nodes.len());
        let mut fields = vec![
            ("frameMs", n(t.info.frame_ms)),
            ("fps", n(t.info.fps)),
            ("memoryMb", n(t.info.memory_mb)),
            ("frames", n(t.view.frames as f64)),
            ("pageNodes", n(t.view.page.nodes.len() as f64)),
            ("domNodes", n(dom_nodes as f64)),
            ("items", n(items as f64)),
            ("kinds", Json::Object(kinds)),
            ("layers", n(layers as f64)),
            ("masks", n(masks as f64)),
            ("clips", n(clips as f64)),
            ("matrices", n(matrices as f64)),
            ("changes", n(self.changes.len() as f64)),
            ("requests", n(self.net.len() as f64)),
        ];
        if let Some(performance) = t.info.performance.as_deref() {
            fields.push(("performance", performance.clone()));
        }
        obj(fields)
    }

    fn eval(&mut self, t: &mut Target, code: &str) -> Result<Json, String> {
        if t.scripts.is_none() {
            return Err("the page runs no scripts".into());
        }
        let mut message = vec![("op", s("eval")), ("code", s(code))];
        if let Some(NodeRef::Element(e)) = self.selected
            && let Ok((path, tag, _, _)) = Self::element_info(t, e, "")
        {
            message.push(("path", path_json(path)));
            message.push(("name", s(tag)));
        }
        let answer = self.call_helper(t, obj(message))?;
        Ok(obj(vec![("value", answer.get("value").cloned().unwrap_or(Json::Null)), ("type", answer.get("type").cloned().unwrap_or(Json::Null))]))
    }

    /// What a model needs to help with the selection, in one answer, kept small (docs/inspector.md, "Plugins and
    /// agents").
    /// What a search finds, in document order (`node.query {text, limit}`): a CSS selector's matches, or else (the text
    /// is no selector, or matches nothing) every element whose tag, attribute name or value contains the text, and every
    /// text node that contains it, ignoring case, as DevTools' search does. `{nodes: [{node, label}], count, how}`, `how`
    /// being "selector" or "text"; `count` counts them all, `nodes` lists the first `limit` (200).
    fn query(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        let text = r.get("text").or_else(|| r.get("selector")).and_then(Json::str).unwrap_or("").trim().to_string();
        let limit = r.get("limit").and_then(Json::int).unwrap_or(200).clamp(1, 1000) as usize;
        let dom = dom_of(&t.scripts, &t.live, t.view).ok_or("this page has no DOM to search")?;
        let mut found: Vec<ElementId> = Vec::new();
        let mut how = "selector";
        if text.is_empty() {
            return Ok(obj(vec![("nodes", Json::Array(Vec::new())), ("count", n(0.0)), ("how", s(how))]));
        }
        // The tree's nodes in document order (what the tree shows: no comments, doctypes or blank text).
        let mut order = Vec::new();
        let mut stack: Vec<ElementId> = dom[DOCUMENT].children.iter().rev().copied().collect();
        while let Some(e) = stack.pop() {
            if !shown_in_tree(dom, e) {
                continue;
            }
            order.push(e);
            stack.extend(dom[e].held().rev());
        }
        if let Ok(list) = selector::parse(&text, false) {
            for &e in order.iter().filter(|&&e| !dom[e].is_text()) {
                let mut unknown = None;
                if selector::match_list(dom, &list, e, &mut unknown) == selector::Match::Yes {
                    found.push(e);
                }
            }
        }
        if found.is_empty() {
            how = "text";
            let needle = text.trim_start_matches('<').trim_end_matches('>').to_lowercase();
            for &e in &order {
                let el = &dom[e];
                let hit = if el.is_text() {
                    el.text.as_deref().is_some_and(|x| x.to_lowercase().contains(&needle))
                } else {
                    el.local_name().contains(&needle)
                        || el.attributes.iter().any(|(k, v)| !k.starts_with("data-lily-") && (k.contains(&needle) || v.to_lowercase().contains(&needle)))
                };
                if hit && !needle.is_empty() {
                    found.push(e);
                }
            }
        }
        let nodes = found.iter().take(limit).map(|&e| obj(vec![("node", s(NodeRef::Element(e).name())), ("label", s(label_of(dom, e)))])).collect();
        Ok(obj(vec![("nodes", Json::Array(nodes)), ("count", n(found.len() as f64)), ("how", s(how))]))
    }

    fn context(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        let node = r.get("node").and_then(Json::str).and_then(NodeRef::parse).or(self.selected);
        let mut fields = vec![
            ("host", s(t.info.host.clone())),
            ("title", s(t.info.title.clone())),
            ("url", s(t.info.url.clone())),
            ("viewport", rect_json(t.view.bounds)),
            ("changes", Json::Array(self.change_labels().into_iter().map(s).collect())),
        ];
        if let Some((sc, _)) = t.scripts.as_ref() {
            let errors: Vec<Json> =
                sc.messages().iter().rev().filter(|(l, _)| l == "error" || l == "warn").take(8).map(|(l, x)| s(format!("{l}: {}", preview(x, 300)))).collect();
            fields.push(("console", Json::Array(errors)));
        }
        let Some(node) = node else {
            fields.push(("selection", Json::Null));
            return Ok(obj(fields));
        };
        let described = self.describe(t, node)?;
        fields.push(("selection", s(node.name())));
        if let NodeRef::Element(e) = node
            && let Some(dom) = dom_of(&t.scripts, &t.live, t.view)
        {
            fields.push(("html", s(outer_html(dom, e, 4000))));
            let line = |c: ElementId| format!("{} {}", NodeRef::Element(c).name(), label_of(dom, c));
            if let Some(p) = dom[e].parent {
                fields.push(("parent", s(line(p))));
            }
            fields.push(("children", Json::Array(dom[e].children.iter().filter(|&&c| shown_in_tree(dom, c)).take(30).map(|&c| s(line(c))).collect())));
        }
        // The rules, each declaration on a line, the overridden struck as `~~`, the switched off as `/* */`.
        if let Some(rules) = described.get("rules") {
            let text: Vec<Json> = rules
                .array()
                .iter()
                .map(|rule| {
                    let decls: Vec<String> = rule
                        .get("declarations")
                        .map(Json::array)
                        .unwrap_or(&[])
                        .iter()
                        .map(|d| {
                            let p = d.get("property").and_then(Json::str).unwrap_or("");
                            let v = d.get("value").and_then(Json::str).unwrap_or("");
                            let imp = if d.get("important").and_then(Json::boolean) == Some(true) { " !important" } else { "" };
                            let one = format!("{p}: {v}{imp};");
                            if d.get("disabled").and_then(Json::boolean) == Some(true) {
                                format!("/* {one} */")
                            } else if d.get("overridden").and_then(Json::boolean) == Some(true) {
                                format!("~~{one}~~")
                            } else {
                                one
                            }
                        })
                        .collect();
                    let sel = rule.get("selectors").and_then(Json::str).unwrap_or("");
                    let sheet = rule.get("sheet").and_then(Json::str).unwrap_or("");
                    s(format!("{sel} {{ {} }} /* {sheet}, rule {} */", decls.join(" "), rule.get("rule").and_then(Json::str).unwrap_or("")))
                })
                .collect();
            fields.push(("rules", Json::Array(text)));
        }
        for k in ["box", "layout", "computed", "label"] {
            if let Some(v) = described.get(k) {
                fields.push((k, v.clone()));
            }
        }
        Ok(obj(fields))
    }

    // Pick mode and the overlay.

    /// The pointer moved (`press`: pressed) over the page in pick mode: what is under it is highlighted (`hovered`), a
    /// press selects it (`picked`) and ends pick mode. True when the event is the inspector's, not the page's. The point
    /// is the window's, as `View::pointer` takes it: in the page's units once unzoomed (and unmagnified by a pinch), as
    /// the page's own events are.
    pub fn pick_pointer(&mut self, view: &View, x: f32, y: f32, press: bool) -> bool {
        if !self.pick {
            return false;
        }
        let (x, y) = view.page_point(x, y);
        let node = view.node_at(x, y).and_then(|p| self.node_for(view, p));
        self.quiet = false;
        if node != self.highlight {
            self.highlight = node;
            if let Some(node) = node {
                self.event("hovered", vec![("node", s(node.name()))]);
            }
        }
        if press {
            self.pick = false;
            self.quiet = true;
            if let Some(node) = node {
                if self.motion {
                    self.glide.pulse = Some(std::time::Instant::now());
                }
                self.selected = Some(node);
                self.event("picked", vec![("node", s(node.name())), ("x", n(x as f64)), ("y", n(y as f64))]);
            }
        }
        true
    }

    /// Draws the overlay over the view's frame (after it, in the same list): the page around the highlighted node dimmed a
    /// little, its margin, border, padding and content in DevTools' colours (the margin and padding hatched, as design
    /// tools draw spacing), its outline in the accent with a soft glow (round where its corners are), its flex or grid
    /// items' outlines dashed, and a tag with its name and size; the draw item `paint.highlight` named, outlined.
    pub fn draw_overlay(&mut self, view: &mut View, host: &mut dyn Host, list: &mut DrawList, dom: Option<&Dom>) {
        list.mark_owner(None);
        self.draw_paint_highlight(list);
        let Some((node, p, target, b)) = self.highlight.and_then(|node| {
            let p = self.page_node(view, node)?;
            let (r, b) = Self::drawn_box(view, p)?;
            Some((node, p, r, b))
        }) else {
            self.glide = Glide::default();
            return;
        };
        let now = std::time::Instant::now();
        let (r, alpha) = self.glide.at(target, now, self.motion);
        let radii: Corners = view.page.nodes[p].radii_in(f64::from(r.w), f64::from(r.h)).map(|v| v as f32);
        let layout = layout_name(view.page.nodes[p].style.display());
        // A flex or grid container's items (only when the boxes are drawn, not the quiet selection).
        let mut items = Vec::new();
        if layout.is_some() && !self.quiet_now() {
            for c in view.page.nodes[p].children.clone().into_iter().take(256) {
                if let Some((cr, _)) = Self::drawn_box(view, c) {
                    items.push(cr);
                }
            }
        }
        let name = match (node, dom) {
            (NodeRef::Element(e), Some(d)) if e < d.nodes.len() => label_of(d, e),
            _ => view.page.nodes[p].tag.as_deref().unwrap_or("box").to_string(),
        };
        let side = |v: [f64; 4]| v.map(|x| x as f32);
        let shown = ShownBox { target, r, alpha, radii, margin: side(b.margin), border: side(b.border), padding: side(b.padding), layout, items, name };
        self.paint_box(host, list, view.bounds, shown, now);
    }

    /// The draw item `paint.highlight` named, outlined.
    fn draw_paint_highlight(&self, list: &mut DrawList) {
        if let Some(r) = self.paint_highlight {
            list.rect(r, 0x00A2_FF33, 0.0, None);
            list.ring(r, 0x00A2_FFFF, 1.0, 0.0);
        }
    }

    /// Whether the highlight is drawn as the quiet selection (an outline), not with its boxes.
    fn quiet_now(&self) -> bool {
        self.quiet && !self.pick
    }

    /// Draws the highlighted box (a page's node, a document's): quietly outlined when it is the selection at rest; else
    /// the rest of `bounds` dimmed a little, its margin, border, padding and content in DevTools' colours (the margin and
    /// padding hatched, as design tools draw spacing), its outline in the accent with a soft glow (round where its corners
    /// are), its flex or grid items' outlines dashed, and a tag with its name and size.
    fn paint_box(&mut self, host: &mut dyn Host, list: &mut DrawList, bounds: Rect, shown: ShownBox, now: std::time::Instant) {
        let ShownBox { target, r, alpha, radii, margin: m, border: bd, padding: pd, layout, items, name } = shown;
        let (fresh, pulse) = (self.glide.fresh(now), self.glide.pulse(now));
        if self.quiet_now() {
            draw_selection(list, r, radii, alpha, fresh, pulse);
            return;
        }
        let margin = Rect::new(r.x - m[0], r.y - m[1], r.w + m[0] + m[2], r.h + m[1] + m[3]);
        let padding = Rect::new(r.x + bd[0], r.y + bd[1], (r.w - bd[0] - bd[2]).max(0.0), (r.h - bd[1] - bd[3]).max(0.0));
        let content = Rect::new(padding.x + pd[0], padding.y + pd[1], (padding.w - pd[0] - pd[2]).max(0.0), (padding.h - pd[1] - pd[3]).max(0.0));
        // The rest of the page a shade darker, so that the node stands out.
        spotlight(list, bounds, margin, faded(SCRIM, alpha));
        // DevTools' colours, lighter, the spacing hatched over them: margin orange, border yellow, padding green, content
        // blue. Inside the border box, its round corners cut them.
        band(list, margin, r, faded(MARGIN_TINT, alpha));
        hatch_band(list, margin, r, faded(MARGIN_LINE, alpha));
        let rounded = list.push_rounded_clip(r, radii, list.pixel_scale);
        band(list, r, padding, faded(BORDER_TINT, alpha));
        band(list, padding, content, faded(PADDING_TINT, alpha));
        hatch_band(list, padding, content, faded(PADDING_LINE, alpha));
        list.rect(content, faded(CONTENT_TINT, alpha), 0.0, None);
        list.pop_rounded_clip(rounded);
        // Its outline, glowing brighter and wider as it arrives.
        glow(list, r, radii, alpha * (0.8 + 0.8 * fresh), 6.0 + 5.0 * fresh);
        list.ring_corners(r, faded(ACCENT, alpha), 1.5, radii, list.pixel_scale);
        // A flex or grid container's items, dashed.
        for item in items {
            dashed_outline(list, item, faded(ITEM_LINE, alpha));
        }
        // The tag: its name, its size, and whether it lays its children out in a row or a grid.
        let size = format!("{} × {}", fmt_px(target.w), fmt_px(target.h));
        draw_tag(host, list, bounds, r, &name, &size, layout, alpha);
    }

    /// Whether the overlay is still moving (its host draws another frame).
    pub fn overlay_moving(&self) -> bool {
        self.motion && self.highlight.is_some() && self.glide.moving()
    }
}

/// The box the overlay shows: where it is going (`target`) and where it is drawn now on its way (`r`, faded in by
/// `alpha`), its corners there, its margin, border and padding (left, top, right, bottom), how it lays its children out
/// and their boxes, its name.
struct ShownBox {
    target: Rect,
    r: Rect,
    alpha: f32,
    radii: Corners,
    margin: [f32; 4],
    border: [f32; 4],
    padding: [f32; 4],
    layout: Option<&'static str>,
    items: Vec<Rect>,
    name: String,
}

/// `flex` or `grid` for a container that lays its children out so (the overlay's chip, its dashed items).
fn layout_name(display: u32) -> Option<&'static str> {
    match display {
        crate::style::DISPLAY_FLEX | crate::style::DISPLAY_INLINE_FLEX => Some("flex"),
        crate::style::DISPLAY_GRID | crate::style::DISPLAY_INLINE_GRID => Some("grid"),
        _ => None,
    }
}

/// The overlay's accent: the outline of the box it shows, the selection's, their glow.
const ACCENT: u32 = 0x4C8D_FFFF;
/// What dims the page around the box the overlay shows.
const SCRIM: u32 = 0x0A10_2026;
/// The box model as DevTools colours it (margin orange, border yellow, padding green, content blue), lighter, with the
/// lines that hatch the margin and the padding.
const MARGIN_TINT: u32 = 0xF6B2_6B4C;
const MARGIN_LINE: u32 = 0xE8913A99;
const BORDER_TINT: u32 = 0xFFD8_6699;
const PADDING_TINT: u32 = 0x7CC4_7A40;
const PADDING_LINE: u32 = 0x4FA8_4F99;
const CONTENT_TINT: u32 = 0x6FA8_DC6E;
/// A flex or grid container's items' dashed outlines.
const ITEM_LINE: u32 = 0xA855_F7CC;

/// A rectangle grown by `d` on every side (shrunk, for `d` below 0).
fn grown(r: Rect, d: f32) -> Rect {
    Rect::new(r.x - d, r.y - d, (r.w + 2.0 * d).max(0.0), (r.h + 2.0 * d).max(0.0))
}

/// The accent's light around a box (its corners `radii`), `reach` wide: rings a pixel wide whose light falls off
/// smoothly away from it (no step shows).
fn glow(list: &mut DrawList, r: Rect, radii: Corners, strength: f32, reach: f32) {
    let rings = reach.clamp(1.0, 16.0).round() as usize;
    for i in 0..rings {
        let d = i as f32 + 1.0;
        let a = 0.22 * strength * (1.0 - i as f32 / rings as f32).powi(2);
        list.ring_corners(grown(r, d), faded(ACCENT, a.min(1.0)), 1.0, radii.map(|v| v + d), list.pixel_scale);
    }
}

/// Everything in `bounds` but `hole`, in `rgba`: the page around the box the overlay shows, a shade darker.
fn spotlight(list: &mut DrawList, bounds: Rect, hole: Rect, rgba: u32) {
    // Its pieces meet on whole device pixels, where no two antialiased edges leave a seam.
    let s = list.pixel_scale.max(1.0);
    let snap = |v: f32| (v * s).round() / s;
    let (x0, y0, x1, y1) = (snap(hole.x), snap(hole.y), snap(hole.right()), snap(hole.bottom()));
    let hole = Rect::new(x0, y0, x1 - x0, y1 - y0).intersect(&bounds);
    if hole.is_empty() {
        list.rect(bounds, rgba, 0.0, None);
        return;
    }
    list.rect(Rect::new(bounds.x, bounds.y, bounds.w, hole.y - bounds.y), rgba, 0.0, None);
    list.rect(Rect::new(bounds.x, hole.bottom(), bounds.w, bounds.bottom() - hole.bottom()), rgba, 0.0, None);
    list.rect(Rect::new(bounds.x, hole.y, hole.x - bounds.x, hole.h), rgba, 0.0, None);
    list.rect(Rect::new(hole.right(), hole.y, bounds.right() - hole.right(), hole.h), rgba, 0.0, None);
}

/// Hatching: diagonal lines `HATCH_GAP` apart over `area`, fixed to the screen (a box gliding under them reveals them,
/// they do not crawl with it). At most `HATCH_MAX` lines.
fn hatch(list: &mut DrawList, area: Rect, rgba: u32) {
    if area.w < 1.0 || area.h < 1.0 || rgba & 0xFF == 0 {
        return;
    }
    const S: f32 = std::f32::consts::FRAC_1_SQRT_2;
    // The lines' own space is the screen turned 45°: across them `u`, along them `v`.
    let corners = [(area.x, area.y), (area.right(), area.y), (area.x, area.bottom()), (area.right(), area.bottom())];
    let u = corners.map(|(x, y)| (x + y) * S);
    let v = corners.map(|(x, y)| (y - x) * S);
    let (u0, u1) = (u.iter().copied().fold(f32::INFINITY, f32::min), u.iter().copied().fold(f32::NEG_INFINITY, f32::max));
    let (v0, v1) = (v.iter().copied().fold(f32::INFINITY, f32::min), v.iter().copied().fold(f32::NEG_INFINITY, f32::max));
    list.push_clip(area);
    list.push_matrix([S, S, -S, S, 0.0, 0.0]);
    let mut k = (u0 / HATCH_GAP).floor() * HATCH_GAP;
    let mut lines = 0;
    while k <= u1 && lines < HATCH_MAX {
        list.rect(Rect::new(k, v0, 1.0, v1 - v0), rgba, 0.0, None);
        k += HATCH_GAP;
        lines += 1;
    }
    list.pop_matrix();
    list.pop_clip();
}

const HATCH_GAP: f32 = 6.0;
const HATCH_MAX: usize = 1024;

/// The band between two rectangles, one inside the other, hatched (`hatch`, side by side).
fn hatch_band(list: &mut DrawList, outer: Rect, inner: Rect, rgba: u32) {
    for part in band_parts(outer, inner) {
        hatch(list, part, rgba);
    }
}

/// An outline in dashes where the renderer draws them, a fainter plain one elsewhere.
fn dashed_outline(list: &mut DrawList, r: Rect, rgba: u32) {
    if list.round_shapes {
        // Each side dashed (two bits a side from bit 4, 1: dashed), all four drawn.
        const DASHED: u32 = (1 << 4) | (1 << 6) | (1 << 8) | (1 << 10);
        list.shape(r, rgba, Shape { widths: [1.0; 4], ..Shape::default() }, DASHED);
    } else {
        list.ring(r, faded(rgba, 0.6), 1.0, 0.0);
    }
}

/// The selection at rest: a faint tint, the accent's outline and glow, and a handle at each corner, so the element stays
/// readable; a pick's ripple (`pulse`, how far it has run) runs out from it and flashes it.
fn draw_selection(list: &mut DrawList, r: Rect, radii: Corners, alpha: f32, fresh: f32, pulse: Option<f32>) {
    let scale = list.pixel_scale;
    list.rect_corners(r, faded(0x4C8D_FF14, alpha), radii, scale);
    if let Some(k) = pulse {
        let left = (1.0 - k).powi(2);
        list.rect_corners(r, faded(0x4C8D_FF40, alpha * left), radii, scale);
        for (delay, reach) in [(0.0f32, 24.0f32), (0.16, 12.0)] {
            let k = ((k - delay) / (1.0 - delay)).clamp(0.0, 1.0);
            if k <= 0.0 || k >= 1.0 {
                continue;
            }
            let d = 2.0 + reach * ease_out(k);
            list.ring_corners(grown(r, d), faded(ACCENT, alpha * 0.75 * (1.0 - k).powi(2)), 1.5 * (1.0 - k) + 0.75, radii.map(|v| v + d), scale);
        }
    }
    glow(list, r, radii, alpha * (0.7 + 0.8 * fresh), 6.0 + 5.0 * fresh);
    list.ring_corners(r, faded(ACCENT, alpha), 1.5, radii, scale);
    let k = 6.0;
    for (x, y) in [(r.x, r.y), (r.right(), r.y), (r.x, r.bottom()), (r.right(), r.bottom())] {
        let h = Rect::new(x - k / 2.0, y - k / 2.0, k, k);
        list.rect(grown(h, 1.0), faded(0x0000_0026, alpha), 2.5, None);
        list.rect(h, faded(0xFFFF_FFFF, alpha), 1.5, None);
        list.ring(h, faded(ACCENT, alpha), 1.25, 1.5);
    }
}

fn fmt_px(v: f32) -> String {
    let v = (v * 100.0).round() / 100.0;
    if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v}") }
}

/// The band between two rectangles, one inside the other.
fn band(list: &mut DrawList, outer: Rect, inner: Rect, rgba: u32) {
    for part in band_parts(outer, inner) {
        list.rect(part, rgba, 0.0, None);
    }
}

/// The band between two rectangles as four: its top and bottom across, its left and right between them.
fn band_parts(outer: Rect, inner: Rect) -> [Rect; 4] {
    let (l, t) = ((inner.x - outer.x).max(0.0), (inner.y - outer.y).max(0.0));
    let (r, b) = ((outer.right() - inner.right()).max(0.0), (outer.bottom() - inner.bottom()).max(0.0));
    let middle = (outer.h - t - b).max(0.0);
    [
        Rect::new(outer.x, outer.y, outer.w, t),
        Rect::new(outer.x, outer.bottom() - b, outer.w, b),
        Rect::new(outer.x, outer.y + t, l, middle),
        Rect::new(outer.right() - r, outer.y + t, r, middle),
    ]
}

/// The face the overlay's tag is written in, and its file: the platform's interface face.
fn tag_face() -> Option<(&'static str, &'static crate::truetype::TrueType)> {
    static FACE: std::sync::OnceLock<Option<(&'static str, crate::truetype::TrueType)>> = std::sync::OnceLock::new();
    let found = FACE.get_or_init(|| {
        const FILES: &[&str] = &[
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "C:/Windows/Fonts/segoeui.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ];
        FILES.iter().find_map(|&f| crate::truetype::TrueType::load(f).map(|t| (f, t)))
    });
    found.as_ref().map(|(f, t)| (*f, t))
}

const TAG_SIZE: f32 = 12.0;

/// A line of the tag's text from a pen at `x` on the baseline `baseline`; its width.
fn tag_text(host: &mut dyn Host, list: Option<&mut DrawList>, text: &str, x: f32, baseline: f32, rgba: u32) -> f32 {
    let Some((file, face)) = tag_face() else { return text.chars().count() as f32 * TAG_SIZE * 0.55 };
    let mut pen = x;
    let mut list = list;
    for c in text.chars() {
        let advance = face.advance(c as u32, f64::from(TAG_SIZE)).unwrap_or(f64::from(TAG_SIZE) * 0.5) as f32;
        if let Some(l) = list.as_deref_mut()
            && let Some(g) = host.glyph(file, TAG_SIZE, c as u32)
            && g.width > 0.0
            && g.height > 0.0
        {
            let r = Rect::new(host.snap(pen + g.bearing_x), host.snap(baseline - g.bearing_y), g.width, g.height);
            l.glyph(g.texture, r, g.uv, rgba);
        }
        pen += advance;
    }
    pen - x
}

/// The parts of a node's label with their colours, as DevTools colours them: the tag, `#id`, `.class`.
fn label_parts(name: &str) -> Vec<(String, u32)> {
    let mut parts: Vec<(String, u32)> = Vec::new();
    for c in name.chars() {
        let colour = match c {
            '#' if !parts.is_empty() => Some(0xFFB8_6BFF),
            '.' if !parts.is_empty() => Some(0x7DD3_FCFF),
            _ => None,
        };
        match (colour, parts.last_mut()) {
            (None, Some(last)) => last.0.push(c),
            (Some(colour), _) => parts.push((c.to_string(), colour)),
            (None, None) => parts.push((c.to_string(), 0xC4A7_FFFF)),
        }
    }
    parts
}

/// The tag over (or under) the highlighted box: a dark pill pointing at it, with an accent dot, the node's label (its tag,
/// id and classes in their colours), its size, and a chip saying `flex` or `grid` for a container that lays its children
/// out so. It follows the box as it glides, and rises into place as it fades in.
#[allow(clippy::too_many_arguments)]
fn draw_tag(host: &mut dyn Host, list: &mut DrawList, bounds: Rect, r: Rect, name: &str, size: &str, layout: Option<&str>, alpha: f32) {
    let name = preview(name, 60);
    let parts = label_parts(&name);
    let (pad, dot, gap, h, radius) = (10.0, 7.0, 8.0, 26.0, 8.0);
    let w1 = tag_text(host, None, &name, 0.0, 0.0, 0);
    let w2 = tag_text(host, None, size, 0.0, 0.0, 0);
    let chip_w = layout.map_or(0.0, |l| tag_text(host, None, l, 0.0, 0.0, 0) + 12.0);
    let w = pad + dot + gap + w1 + gap + 1.0 + gap + w2 + if chip_w > 0.0 { gap + chip_w } else { 0.0 } + pad;
    let mut x = r.x.max(bounds.x + 4.0);
    if x + w > bounds.right() - 4.0 {
        x = (bounds.right() - 4.0 - w).max(bounds.x + 4.0);
    }
    let notch = 9.0;
    let above = r.y - h - notch;
    let (y, points_down) = if above >= bounds.y + 2.0 {
        (above, true)
    } else if r.bottom() + notch + h <= bounds.bottom() {
        (r.bottom() + notch, false)
    } else {
        (bounds.y + 4.0, true)
    };
    // Rising into place (towards the box) as it fades in.
    let rise = (1.0 - alpha) * 6.0;
    let y = if points_down { y - rise } else { y + rise };
    let pill = Rect::new(x, y, w, h);
    let fill = faded(0x1418_1FF2, alpha);
    // Its shadow, softer away from it.
    for d in [10.0f32, 7.0, 5.0, 3.5, 2.0, 1.0] {
        let s = Rect::new(pill.x - d, pill.y - d + d * 0.5 + 1.0, pill.w + 2.0 * d, pill.h + 2.0 * d);
        list.rect(s, faded(0x0000_000A, alpha), radius + d, None);
    }
    // The notch that points at the box: a square turned 45°, half under the pill.
    let tip_x = (r.x + (r.w / 2.0).min(18.0)).clamp(pill.x + radius + 4.0, (pill.right() - radius - 4.0).max(pill.x + radius + 4.0));
    let tip_y = if points_down { pill.bottom() } else { pill.y };
    let k = 4.5;
    const S: f32 = std::f32::consts::FRAC_1_SQRT_2;
    list.push_matrix([S, S, -S, S, tip_x, tip_y]);
    list.rect(Rect::new(-k, -k, 2.0 * k, 2.0 * k), fill, 1.5, None);
    list.pop_matrix();
    list.rect(pill, fill, radius, None);
    // A sheen over its top half, and its edge.
    list.rect(Rect::new(pill.x + 1.0, pill.y + 1.0, pill.w - 2.0, h / 2.0 - 1.0), faded(0xFFFF_FF08, alpha), radius - 1.0, Some(2.0));
    list.ring(pill, faded(0xFFFF_FF1F, alpha), 1.0, radius);
    let baseline = (pill.y + h / 2.0 + TAG_SIZE * 0.35).round();
    // The accent dot, with its halo.
    let cy = pill.y + h / 2.0;
    let d = Rect::new(pill.x + pad, cy - dot / 2.0, dot, dot);
    list.rect(grown(d, 2.5), faded(0x4C8D_FF40, alpha), dot / 2.0 + 2.5, None);
    list.rect(d, faded(ACCENT, alpha), dot / 2.0, None);
    let mut pen = d.right() + gap;
    for (text, colour) in &parts {
        pen += tag_text(host, Some(list), text, pen, baseline, faded(*colour, alpha));
    }
    // A thin rule between the label and the size.
    let rule_x = (pill.x + pad + dot + gap + w1 + gap).round();
    list.rect(Rect::new(rule_x, pill.y + 7.0, 1.0, h - 14.0), faded(0xFFFF_FF24, alpha), 0.0, None);
    let size_x = rule_x + 1.0 + gap;
    let mut after = size_x;
    for (i, piece) in size.split(" × ").enumerate() {
        if i > 0 {
            after += tag_text(host, Some(list), " × ", after, baseline, faded(0x6B72_80FF, alpha));
        }
        after += tag_text(host, Some(list), piece, after, baseline, faded(0xC9CED8FF, alpha));
    }
    if let Some(l) = layout {
        let chip = Rect::new((after + gap).round(), pill.y + 5.0, chip_w, h - 10.0);
        list.rect(chip, faded(0xA855_F733, alpha), 4.0, None);
        list.ring(chip, faded(0xA855_F766, alpha), 1.0, 4.0);
        tag_text(host, Some(list), l, chip.x + 6.0, baseline, faded(0xD8B4_FEFF, alpha));
    }
}

/// The draw items of `list` over a point, the topmost first: (index, where it lands on screen, how many layers it is
/// in). An item drawn through a matrix lands where its rectangle's corners go; a clip cuts it.
pub fn items_at(list: &DrawList, x: f32, y: f32) -> Vec<(usize, Rect, usize)> {
    let mut depth = Vec::with_capacity(list.items.len());
    let mut open = 0usize;
    for item in &list.items {
        match item.kind {
            ItemKind::LayerBegin => {
                depth.push(open);
                open += 1;
            }
            ItemKind::LayerEnd => {
                open = open.saturating_sub(1);
                depth.push(open);
            }
            _ => depth.push(open),
        }
    }
    let mut out = Vec::new();
    for (i, item) in list.items.iter().enumerate().rev() {
        if item.kind.is_layer_mark() {
            continue;
        }
        let mut r = if item.matrix != 0 { list.drawn_bounds(item.matrix, item.rect) } else { item.rect };
        if item.clip >= 0
            && let Some(clip) = list.clips.get(item.clip as usize)
        {
            r = r.intersect(clip);
        }
        if r.contains(x, y) && !in_hole(list, i, x, y) {
            out.push((i, r, depth[i]));
        }
    }
    out
}

/// Whether a point of the screen falls in the hole of a ring or of a border's shape (what it does not paint).
fn in_hole(list: &DrawList, i: usize, x: f32, y: f32) -> bool {
    let item = &list.items[i];
    let r = item.rect;
    let hole = match item.kind {
        ItemKind::Ring => {
            let t = item.thickness;
            Rect::new(r.x + t, r.y + t, r.w - 2.0 * t, r.h - 2.0 * t)
        }
        ItemKind::Shape => {
            let Some(shape) = (item.texture as usize).checked_sub(1).and_then(|k| list.shapes.get(k)) else { return false };
            let [top, right, bottom, left] = shape.widths;
            if shape.widths == [0.0; 4] {
                return false;
            }
            Rect::new(r.x + left, r.y + top, r.w - left - right, r.h - top - bottom)
        }
        _ => return false,
    };
    // The point in the item's own space.
    let (mut lx, mut ly) = (x, y);
    if let Some(map) = list.tilt(item.matrix) {
        let Some(back) = crate::draw::undone(map) else { return false };
        let [u, v, near] = back.map(|row| row[0] * f64::from(x) + row[1] * f64::from(y) + row[2]);
        (lx, ly) = ((u / near) as f32, (v / near) as f32);
    } else if item.matrix != 0
        && let Some(m) = list.matrices.get(item.matrix as usize - 1)
    {
        let det = m[0] * m[3] - m[1] * m[2];
        if det.abs() < 1e-6 {
            return false;
        }
        let (px, py) = (x - m[4], y - m[5]);
        (lx, ly) = ((m[3] * px - m[2] * py) / det, (m[0] * py - m[1] * px) / det);
    }
    hole.contains(lx, ly)
}

/// An element's markup, cut to `max` characters: what a model reads of the selection.
pub fn outer_html(dom: &Dom, e: ElementId, max: usize) -> String {
    fn write(dom: &Dom, e: ElementId, out: &mut String, max: usize) {
        if out.len() > max {
            return;
        }
        let el = &dom[e];
        if el.is_text() {
            out.push_str(&preview(el.text.as_deref().unwrap_or(""), 200));
            return;
        }
        if el.tag.starts_with('#') {
            return;
        }
        out.push('<');
        out.push_str(el.local_name());
        for (k, v) in &el.attributes {
            out.push_str(&format!(" {k}=\"{}\"", preview(v, 200).replace('"', "&quot;")));
        }
        out.push('>');
        if let Some(raw) = &el.text {
            out.push_str(&preview(raw, 400));
        }
        for c in el.held() {
            write(dom, c, out, max);
        }
        out.push_str(&format!("</{}>", el.local_name()));
    }
    let mut out = String::new();
    write(dom, e, &mut out, max);
    if out.chars().count() > max {
        out = out.chars().take(max).collect::<String>() + "…";
    }
    out
}

/// The UI's files (`native/lilyframe-host/inspector/`), carried packed in the library: a host writes them to a folder of its
/// own (`write_ui`) and opens `index.html` there as a page.
pub fn ui_files() -> &'static [(&'static str, String)] {
    static FILES: std::sync::OnceLock<Vec<(&str, String)>> = std::sync::OnceLock::new();
    FILES.get_or_init(|| {
        // (build.rs: their names and lengths, their texts end to end.)
        const NAMES: &[(&str, usize)] = include!(concat!(env!("OUT_DIR"), "/inspector.rs"));
        let length = NAMES.iter().map(|(_, n)| n).sum();
        let texts = lilyframe_compiler::zlib::inflate(include_bytes!(concat!(env!("OUT_DIR"), "/inspector.deflate")), length);
        let texts = String::from_utf8(texts.unwrap_or_default()).unwrap_or_default();
        let mut at = 0;
        NAMES
            .iter()
            .map(|&(name, length)| {
                at += length;
                (name, texts.get(at - length..at).unwrap_or_default().to_owned())
            })
            .collect()
    })
}

/// One of them, by its place in `inspector/`.
pub fn ui_file(name: &str) -> &'static str {
    ui_files().iter().find(|(n, _)| *n == name).map_or("", |(_, text)| text)
}

/// Whether it is the UI's own: the panels that come with it (`plugins/`) are written apart, the inspected page's helpers
/// (`page-world/`) not at all.
fn of_the_ui(name: &str) -> bool {
    !name.contains('/')
}

/// The folders `LILY_INSPECTOR_PLUGINS` names (separated by the platform's path separator): more panels, each `*.js`.
pub fn plugin_dirs() -> Vec<std::path::PathBuf> {
    std::env::var_os("LILY_INSPECTOR_PLUGINS").map(|d| std::env::split_paths(&d).collect()).unwrap_or_default()
}

/// Writes the UI's files to `folder` (made if missing), with `plugins.js`: the panels that come with it, then the
/// `*.js` files of `plugin_dirs` in name order, each run apart so that one that fails leaves the others. The page then
/// opens as any site's (`ViewPages::open_page`).
pub fn write_ui(folder: &std::path::Path, plugin_dirs: &[std::path::PathBuf]) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for (name, text) in ui_files().iter().filter(|(name, _)| of_the_ui(name)) {
        let path = folder.join(name);
        // Unchanged files are left as they are (a running inspector's page is not disturbed).
        if std::fs::read_to_string(&path).ok().as_ref() != Some(text) {
            std::fs::write(path, text)?;
        }
    }
    let mut plugins: Vec<(String, String)> =
        ui_files().iter().filter_map(|(name, text)| Some((name.strip_prefix("plugins/")?.to_owned(), text.clone()))).collect();
    for dir in plugin_dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "js")).collect();
        files.sort();
        for f in files {
            if let Ok(text) = std::fs::read_to_string(&f)
                && text.len() <= 1 << 20
            {
                plugins.push((f.to_string_lossy().into_owned(), text));
            }
        }
    }
    std::fs::write(folder.join("plugins.js"), plugins_script(&plugins))
}

/// The panels' files as one script, each in a function of its own whose failure is reported, not thrown.
pub fn plugins_script(plugins: &[(String, String)]) -> String {
    let mut out = String::from("// Written by the host: the inspector's panels (docs/inspector.md).\n");
    for (name, text) in plugins {
        out.push_str(&format!(
            "try {{ (function () {{\n{text}\n}})(); }} catch (e) {{ console.error('inspector plugin ' + {} + ' failed: ' + (e && e.message || e)); }}\n",
            json::quote(name)
        ));
    }
    out
}

#[cfg(test)]
#[path = "inspect_tests.rs"]
mod tests;
