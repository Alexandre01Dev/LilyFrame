//! What CSS makes around a scroll container and for what it holds (CSS Overflow 5 §2 and §3): the buttons
//! (`::scroll-button()`) and the group of markers (`::scroll-marker-group`) are boxes beside its own, in its parent's
//! box; the markers (`::scroll-marker`) of what scrolls in it are in the group.

use super::compute::expand;
use super::Compilation;
use crate::computed::context::{CONTAIN_LAYOUT, CONTAIN_STYLE};
use crate::computed::Computed;
use crate::css_parser::{Declaration, parse_declarations};
use crate::html::ElementId;
use crate::node::NodeId;
use crate::ui::*;
use std::collections::HashSet;
use std::rc::Rc;

/// `scroll-marker-group`: the group before the scroll container's box, or after it.
pub(crate) const GROUP_BEFORE: u8 = 1;
pub(crate) const GROUP_AFTER: u8 = 2;

/// The browser's style of a `::scroll-button()`: a button's.
const BUTTON: &str = "display: inline-block; box-sizing: border-box; padding: 1px 6px; border: 2px outset light-dark(#000000, #ffffff); \
    background-color: light-dark(#f0f0f0, #6b6b6b); color: light-dark(#000000, #ffffff); font: 13.333px Arial; letter-spacing: normal; \
    word-spacing: normal; line-height: normal; text-transform: none; text-indent: 0; text-shadow: none; text-align: center; cursor: default";

/// The browser's style of a `::scroll-marker-group`, and what no page changes of it: what is in it does not size it.
const GROUP: &str = "display: block";
const GROUP_KEEPS: &str = "contain: layout size";

/// The buttons in the order of their boxes, and whether each scrolls back: with nothing to scroll back to at first, it is
/// disabled.
const BUTTONS: [(&str, bool); 4] = [("block-start", true), ("inline-start", true), ("inline-end", false), ("block-end", false)];

/// An element being built, for the markers and the boxes beside it.
pub(crate) struct Scope {
    element: ElementId,
    /// Out of flow, in the containing block of an absolute box or of a fixed one.
    absolute: bool,
    fixed: bool,
    /// Whether its box contains the absolute, and the fixed, boxes in it.
    holds_absolute: bool,
    holds_fixed: bool,
    /// Whether the viewport takes the overflow of the body in it.
    passes_overflow: bool,
    group: Option<Group>,
    buttons: Vec<NodeId>,
    boxed: bool,
}

struct Group {
    node: NodeId,
    display: crate::atom::Atom,
    after: bool,
    /// Whether it takes the markers of what is in the element: not that of a body whose overflow the viewport takes.
    takes: bool,
    /// A marker is in it: the first is the current one while nothing has scrolled.
    marked: bool,
}

/// The boxes beside an element's, in the order of the tree.
#[derive(Default)]
pub(crate) struct Beside {
    pub(super) before: Vec<NodeId>,
    pub(super) after: Vec<NodeId>,
}

/// Whether a box is contained (`contain`, a size container): the viewport does not take the overflow of its page's.
fn contained(c: &Computed) -> bool {
    c.paint_contained || c.style.contain != UiContain::None || c.container_type != 0 || c.context_reasons & (CONTAIN_LAYOUT | CONTAIN_STYLE) != 0
}

impl Compilation {
    /// An element entered, its box `node` not in its parent's yet: its marker in the group of the scroll container around
    /// it, its own buttons and group. `inside`: it is not rendered.
    pub(super) fn enter_scroll_parts(&mut self, element: ElementId, c: &Computed, inside: bool, own: &mut HashSet<String>, paint: &mut HashSet<String>) {
        if !self.cascade.has_scroll_parts() {
            return;
        }
        if inside {
            return;
        }
        let boxed = c.display != "contents";
        let fixed = c.is_fixed;
        let absolute = !fixed && c.style.position == UiPosition::Absolute;
        if boxed {
            self.scroll_marker(element, c, (absolute, fixed), own, paint);
        }
        let root = Some(element) == self.root_element;
        let transformed = c.motion.as_ref().is_some_and(|m| m.transform.is_some() || m.translate.is_some() || m.rotate.is_some() || m.scale.is_some());
        let held = super::finish::held_by(c, &c.style, root);
        let holds_fixed = root || transformed || held.has(UiContain::HoldsFixed);
        let mut scope = Scope {
            element,
            absolute,
            fixed,
            holds_absolute: boxed && (holds_fixed || held.has(UiContain::HoldsAbsolutes) || c.style.position != UiPosition::Static),
            holds_fixed: boxed && holds_fixed,
            passes_overflow: root && c.overflow_x == "visible" && c.overflow_y == "visible" && !contained(c),
            group: None,
            buttons: Vec::new(),
            boxed,
        };
        if self.pseudo_of.get(&element).is_some_and(|all| all.iter().any(|p| p.0.starts_with("scroll-button("))) {
            for (side, back) in BUTTONS {
                scope.buttons.extend(self.scroll_button(element, c, side, back, own, paint));
            }
        }
        if c.scroll_marker_group != 0 && boxed && self.has_group(element, c) {
            let group = |name: &str| name == "scroll-marker-group";
            if let Some((mut p, _)) = self.scroll_part(element, c, &group, [GROUP, GROUP_KEEPS], c.parent_display.clone(), own, paint) {
                let display = p.display.clone();
                let node = self.scroll_box("scroll-marker-group", &mut p, c, own, paint);
                let takes = !self.gives_overflow(element, c);
                scope.group = Some(Group { node, display, after: c.scroll_marker_group == GROUP_AFTER, takes, marked: false });
            }
        }
        self.scroll_scopes.push(scope);
    }

    /// The element built: the boxes beside its own, for its parent to take with it (`beside`); those of the root element
    /// are in its box.
    pub(super) fn leave_scroll_parts(&mut self, element: ElementId, node: NodeId) {
        if self.scroll_scopes.last().is_none_or(|scope| scope.element != element) {
            if !self.beside_of.is_empty() {
                self.beside_of.remove(&element);
            }
            return;
        }
        let scope = self.scroll_scopes.pop().unwrap();
        let mut beside = Beside::default();
        // (Blink puts those of an element without a box of its own before what it holds.)
        if scope.boxed {
            beside.after = scope.buttons;
        } else {
            beside.before = scope.buttons;
        }
        match scope.group {
            Some(group) if group.after => beside.after.push(group.node),
            Some(group) => beside.before.insert(0, group.node),
            None => {}
        }
        if beside.before.is_empty() && beside.after.is_empty() {
            self.beside_of.remove(&element);
            return;
        }
        if Some(element) != self.root_element {
            self.beside_of.insert(element);
            self.beside.insert(node, beside);
            return;
        }
        for n in beside.before.into_iter().rev() {
            self.tree[n].parent = Some(node);
            self.tree[node].children.insert(0, n);
        }
        self.tree.add(node, &beside.after);
    }

    /// Whether `element` has a group of markers: the root element always, for the viewport, and one whose own overflow
    /// scrolls, a body too when the viewport takes it (Chromium 152, probed; WPT css-overflow
    /// `scroll-marker-group-body-overflow-propagation-001`).
    fn has_group(&self, element: ElementId, c: &Computed) -> bool {
        let scrolls = |overflow: &str| matches!(overflow, "auto" | "scroll" | "hidden" | "overlay");
        Some(element) == self.root_element
            || (scrolls(&c.overflow_x) || scrolls(&c.overflow_y)) && !matches!(c.display.as_str(), "inline" | "contents")
    }

    /// Whether the viewport takes the overflow of `element`: the body's, when the root element's is visible (CSS
    /// Overflow 3 §3.3).
    fn gives_overflow(&self, element: ElementId, c: &Computed) -> bool {
        let root = self.scroll_scopes.last().filter(|scope| scope.passes_overflow && self.dom[element].parent == Some(scope.element));
        let first_body = |root: ElementId| self.dom.elements(root).find(|&e| self.dom[e].tag == "body") == Some(element);
        root.is_some_and(|root| first_body(root.element) && !contained(c))
    }

    /// The marker of an element in the group of the nearest scroll container that has one and that it scrolls in.
    fn scroll_marker(&mut self, element: ElementId, c: &Computed, (mut absolute, mut fixed): (bool, bool), own: &mut HashSet<String>, paint: &mut HashSet<String>) {
        if !self.pseudo_of.get(&element).is_some_and(|all| all.iter().any(|p| p.0 == "scroll-marker")) {
            return;
        }
        let mut at = None;
        for (i, scope) in self.scroll_scopes.iter().enumerate().rev() {
            if fixed && !scope.holds_fixed || absolute && !scope.holds_absolute {
                continue;
            }
            if scope.group.as_ref().is_some_and(|group| group.takes) {
                at = Some(i);
                break;
            }
            (absolute, fixed) = (scope.absolute, scope.fixed);
        }
        let Some(at) = at else { return };
        let group = self.scroll_scopes[at].group.as_ref().unwrap();
        let (display, box_of, first) = (group.display.clone(), group.node, !group.marked);
        let named = |name: &str| name == "scroll-marker" || first && name == "scroll-marker:target-current";
        let Some((mut p, Some(content))) = self.scroll_part(element, c, &named, ["", ""], Some(display), own, paint) else { return };
        let node = self.scroll_box("scroll-marker", &mut p, c, own, paint);
        self.scroll_content(node, element, "scroll-marker", &p, &content, own);
        self.tree.add(box_of, &[node]);
        self.scroll_scopes[at].group.as_mut().unwrap().marked = true;
    }

    /// The button that scrolls to `side`, by the rules for it, for the way it is in the element's writing mode and for all.
    fn scroll_button(&mut self, element: ElementId, c: &Computed, side: &str, back: bool, own: &mut HashSet<String>, paint: &mut HashSet<String>) -> Option<NodeId> {
        let physical = match crate::values::logical_to_physical_in(&format!("inset-{side}"), &c.writing_mode, &c.direction).as_str() {
            "top" => "up",
            "bottom" => "down",
            "left" => "left",
            _ => "right",
        };
        let state = if back { ":disabled" } else { ":enabled" };
        let named = |name: &str| {
            let Some((to, of)) = name.strip_prefix("scroll-button(").and_then(|rest| rest.split_once(')')) else { return false };
            (to == "*" || to == side || to == physical) && (of.is_empty() || of == state)
        };
        let (mut p, content) = self.scroll_part(element, c, &named, [BUTTON, ""], c.parent_display.clone(), own, paint)?;
        let content = content?;
        let node = self.scroll_box("scroll-button", &mut p, c, own, paint);
        self.scroll_content(node, element, "scroll-button", &p, &content, own);
        Some(node)
    }

    /// The values of the pseudo-element of `element` the rules `named` tells are for, between the browser's `defaults` and
    /// what they do not change, in a box of `around`'s display, with its `content` (None: it makes no box); None when it
    /// is not displayed.
    #[allow(clippy::too_many_arguments)]
    fn scroll_part(
        &mut self,
        element: ElementId,
        c: &Computed,
        named: &dyn Fn(&str) -> bool,
        [defaults, keeps]: [&'static str; 2],
        around: Option<crate::atom::Atom>,
        own: &mut HashSet<String>,
        paint: &mut HashSet<String>,
    ) -> Option<(Computed, Option<String>)> {
        let mut declarations: Vec<Rc<Declaration>> = parse_declarations(defaults).into_iter().map(Rc::new).collect();
        declarations.extend(self.pseudo_of.get(&element).into_iter().flat_map(|all| all.iter()).filter(|p| named(&p.0)).map(|p| p.1.declaration.clone()));
        let content = declarations.iter().rev().find(|d| d.property == "content" && super::pseudo::content_valid(&d.value)).map(|d| d.value.trim().to_string());
        declarations.extend(parse_declarations(keeps).into_iter().map(Rc::new));
        (self.current_element, self.of_pseudo) = (Some(element), true);
        let mut p = Computed::inherit(c);
        p.parent_display = around;
        let expanded = expand(declarations, own, &mut self.warnings);
        // (Its lengths in viewport units are its element's, as `generated`'s.)
        let before = std::mem::replace(&mut self.uses_viewport, false);
        self.apply_declarations(&mut p, c, &expanded, own, paint, false);
        if self.uses_viewport && self.options.states {
            self.viewport_elements.insert(element);
        }
        self.uses_viewport |= before;
        self.follow_scheme(element, &p);
        if p.display == "none" {
            return None;
        }
        let content = content.and_then(|value| self.shown_content(value, &p));
        Some((p, content))
    }

    fn scroll_box(&mut self, which: &str, p: &mut Computed, c: &Computed, own: &mut HashSet<String>, paint: &mut HashSet<String>) -> NodeId {
        let node = self.pseudo_box(which, p, c, own, paint);
        self.tree.add_node(node)
    }

    /// The text and the images `content` puts in the box, counted at its element's place.
    fn scroll_content(&mut self, node: NodeId, element: ElementId, which: &str, p: &Computed, content: &str, own: &mut HashSet<String>) {
        self.apply_counters(element, None, p);
        let mut images = super::pseudo::ContentPictures::new();
        let text = self.content(element, p, content, own, Some(&mut images));
        self.add_generated_content(node, &text.unwrap_or_default(), &images, which, p, own);
    }

    /// Whether an element a change leaves as it is, is built again all the same: it has boxes beside its own, or it is in a
    /// scroll container whose markers are made again.
    pub(super) fn makes_scroll_parts(&self, element: ElementId) -> bool {
        self.beside_of.contains(&element) || self.scroll_scopes.iter().any(|scope| scope.group.is_some())
    }

    /// The element whose box holds the boxes beside `element`'s, or beside those of the outermost around it that has some:
    /// it is built again with what changes in them.
    pub(super) fn beside_owner(&self, element: ElementId) -> Option<ElementId> {
        if self.beside_of.is_empty() {
            return None;
        }
        let mut owner = None;
        let mut at = Some(element);
        while let Some(e) = at {
            at = self.dom[e].parent;
            if self.beside_of.contains(&e) {
                owner = at;
            }
        }
        owner.and_then(|e| self.with_node(e))
    }
}
