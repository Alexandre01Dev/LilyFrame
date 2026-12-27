//! `appearance: base-select` (HTML Standard §15.5.16, "the select element: drop-down box"; CSS Forms 1 §3): a drop-down
//! list drawn as a box of its page, its chosen option's text and an arrow in it, and its options as the page writes them
//! in a box over it (`::picker(select)`) while its scripts say it is open (`Element::picker`). What the browser's sheet
//! gives them is told apart, by the value of `appearance` (`:base-select` in Chromium's): given here under the page's own
//! declarations, as presentational hints are. Measured on Edge 159.

use super::Compilation;
use crate::cascade::Cascaded;
use crate::computed::Computed;
use crate::css_parser::Declaration;
use crate::html::ElementId;
use crate::node::NodeId;
use crate::selector;
use crate::ui::{UiDisplay, UiStyle};
use std::collections::HashSet;
use std::rc::Rc;

type Sheet = &'static [(&'static str, &'static str)];

const SELECT: Sheet = &[
    ("display", "inline-flex"), ("box-sizing", "border-box"), ("align-items", "normal"), ("gap", "0.5em"), ("padding", "0.25em 0.5em"),
    ("border", "1px solid currentcolor"), ("border-radius", "0.5em"), ("background-color", "transparent"), ("overflow", "visible"), ("opacity", "1"),
    ("user-select", "none"), ("min-inline-size", "calc-size(auto, max(size, 24px))"), ("min-block-size", "calc-size(auto, max(size, 24px, 1lh))"),
];

/// What a control does not inherit from what is around it, and these do.
const INHERITED: Sheet = &[
    ("color", "inherit"), ("font", "inherit"), ("letter-spacing", "inherit"), ("word-spacing", "inherit"), ("text-transform", "inherit"),
    ("text-indent", "inherit"), ("text-shadow", "inherit"), ("text-align", "inherit"), ("white-space", "inherit"), ("cursor", "inherit"),
];

const OPTION: Sheet = &[
    ("display", "flex"), ("align-items", "center"), ("gap", "0.5em"), ("min-inline-size", "24px"), ("min-block-size", "max(24px, 1lh)"),
    ("padding", "0 0.5em"), ("white-space", "nowrap"), ("cursor", "inherit"),
];

/// A group: its label in a row of its own over its options (`base_select_label`).
const GROUP: Sheet = &[("white-space", "inherit"), ("min-inline-size", "0"), ("min-block-size", "0")];

const ICON: Sheet = &[("display", "block"), ("margin-inline-start", "auto"), ("content", "counter(fake-counter-name, disclosure-open)")];

const CHECKMARK: Sheet = &[("display", "block"), ("content", "\"\u{2713}\" / \"\"")];

const PICKER: Sheet = &[
    ("display", "block"), ("position", "fixed"), ("box-sizing", "border-box"), ("width", "fit-content"), ("height", "fit-content"), ("margin", "0"),
    ("padding", "0"), ("border", "1px solid"), ("color", "CanvasText"), ("background-color", "Canvas"), ("overflow", "auto"), ("min-block-size", "1lh"), ("max-block-size", "stretch"),
];

const DISABLED: &str = "color-mix(in oklab, currentcolor 50%, transparent)";

fn say(sheet: Sheet, out: &mut Vec<Declaration>) {
    out.extend(sheet.iter().map(|&(property, value)| Declaration { property: property.into(), value: value.into(), important: false }));
}

fn one(property: &str, value: String) -> Declaration {
    Declaration { property: property.into(), value, important: false }
}

/// Whether a property goes from a box to those in it, of those a page gives a picker.
fn inherits(property: &str) -> bool {
    property.starts_with("--")
        || property.starts_with("font")
        || matches!(
            property,
            "color" | "line-height" | "letter-spacing" | "word-spacing" | "text-align" | "text-transform" | "text-indent" | "text-shadow" | "white-space" | "cursor"
                | "visibility" | "direction" | "accent-color" | "color-scheme" | "user-select"
        )
}

impl Compilation {
    /// What the browser gives a drop-down list whose page says `appearance: base-select` (`declarations`: all of its own),
    /// and what is in one, under the page's own declarations (`hints`).
    pub(super) fn base_select_hints(&mut self, element: ElementId, declarations: &[Cascaded], hints: &mut Vec<Declaration>) {
        let tag = self.dom[element].tag.as_str();
        let shade = || declarations.iter().rev().find(|d| d.declaration.property == "-lilyframe-shade").map(|d| d.declaration.value.trim().to_string());
        let shaded = |hints: &mut Vec<Declaration>| {
            hints.extend(shade().map(|part| one("background-color", format!("color-mix(in oklab, currentcolor {part}, transparent)"))));
        };
        if tag == "select" {
            let said = declarations.iter().rev().map(|d| &d.declaration).find(|d| matches!(d.property.as_str(), "appearance" | "-webkit-appearance"));
            if said.is_none_or(|d| !d.value.trim().eq_ignore_ascii_case("base-select")) || super::build::is_list_box(&self.dom, element) {
                self.base_selects.remove(&element);
                return;
            }
            self.base_selects.insert(element);
            say(INHERITED, hints);
            say(SELECT, hints);
            shaded(hints);
            if selector::disabled(&self.dom, element) {
                hints.push(one("color", DISABLED.into()));
            }
            return;
        }
        if self.base_selects.is_empty() || !matches!(tag, "option" | "optgroup" | "button" | "hr" | "legend" | "div") {
            return;
        }
        let (option, button) = (tag == "option", tag == "button");
        if tag == "optgroup" {
            say(GROUP, hints);
        }
        let Some(select) = self.base_select_of(element) else { return };
        if self.dom[element].parent == Some(select) {
            if button {
                say(INHERITED, hints);
                hints.push(one("display", "contents".into()));
                return;
            }
            // (Its values are the list's, not its picker's it is in: what that one gives it.)
            hints.push(one("color", "CanvasText".into()));
            let open = self.dom[select].picker.is_some();
            let all = self.parts_given(select);
            let given = all.iter().filter(|(name, d)| (name == "picker" || open && name == "picker:popover-open") && inherits(&d.declaration.property));
            hints.extend(given.map(|(_, d)| Declaration::clone(&d.declaration)));
        }
        if option {
            say(OPTION, hints);
            shaded(hints);
            if selector::disabled(&self.dom, element) {
                // (Of the colour its picker gives, which no element around it has.)
                let given = hints.iter().rev().find(|d| d.property == "color" && !d.value.trim().eq_ignore_ascii_case("inherit")).map(|d| d.value.clone());
                hints.push(one("color", given.map_or(DISABLED.into(), |given| DISABLED.replace("currentcolor", &given))));
            }
        }
    }

    /// The list drawn by its page an element is in, a few levels up (an option's group, a box around both).
    pub(super) fn base_select_of(&self, element: ElementId) -> Option<ElementId> {
        if self.base_selects.is_empty() {
            return None;
        }
        std::iter::successors(self.dom[element].parent, |&p| self.dom[p].parent).take(6).find(|p| self.base_selects.contains(p))
    }

    /// The child of such a list that is shown in it, its first when it is a button (HTML: "the select's button").
    pub(super) fn base_select_button(&self, select: ElementId) -> Option<ElementId> {
        self.dom.elements(select).next().filter(|&child| self.dom[child].tag == "button")
    }

    /// Whether an element is a child of such a list that goes in its picker.
    pub(super) fn base_select_holds(&self, element: ElementId) -> bool {
        self.dom[element].parent.is_some_and(|p| self.base_selects.contains(&p) && self.base_select_button(p) != Some(element))
    }

    /// Whether an element is in a list drawn by its page that is not open: it is not rendered.
    pub(super) fn in_closed_picker(&self, element: ElementId) -> bool {
        self.dom[element].parent.is_some_and(|p| self.base_selects.contains(&p) && self.dom[p].picker.is_none() && self.base_select_button(p) != Some(element))
    }

    /// The page's rules for the parts of an element, asked again where the pass that found them is over.
    fn parts_given(&mut self, element: ElementId) -> crate::cascade::OfPseudo {
        if let Some(all) = self.pseudo_of.get(&element) {
            return all.clone();
        }
        let inline = self.dom[element].attr("style");
        self.cascade.cascade_shared(&self.dom, element, inline).1
    }

    /// The declarations of a part of such a list, of an option of it: the browser's, then the page's.
    pub(super) fn base_select_part(&mut self, element: ElementId, which: &str) -> Option<Vec<Rc<Declaration>>> {
        let mut all = Vec::new();
        let parts = self.parts_given(element);
        let open = self.dom[element].picker.as_deref();
        match which {
            "picker-icon" => say(ICON, &mut all),
            "checkmark" => {
                say(CHECKMARK, &mut all);
                if !selector::option_chosen(&self.dom, element) {
                    all.push(one("visibility", "hidden".into()));
                }
            }
            "picker" => {
                say(PICKER, &mut all);
                match open {
                    Some(p) => all.extend(p.place.iter().map(|(property, value)| one(property, format!("{value}px")))),
                    None => all.push(one("display", "none".into())),
                }
            }
            _ => return None,
        }
        let mut all: Vec<Rc<Declaration>> = all.into_iter().map(Rc::new).collect();
        all.extend(parts.iter().filter(|(name, _)| name == which || open.is_some() && which == "picker" && name == "picker:popover-open").map(|(_, d)| d.declaration.clone()));
        Some(all)
    }

    /// The row of a group's label, over its options; None where it has none, or a `<legend>` in its place.
    pub(super) fn base_select_label(&mut self, group: ElementId, c: &Computed) -> Option<NodeId> {
        let label = self.dom[group].attr("label").map(crate::values::collapse).filter(|label| !label.is_empty())?;
        if self.dom.elements(group).any(|e| self.dom[e].tag == "legend") {
            return None;
        }
        let mut p = Computed::inherit(c);
        p.display = "block".into();
        p.style.padding.left = crate::ui::UiLength::Points(c.font_size * 0.5);
        p.style.padding.right = p.style.padding.left;
        let node = self.pseudo_box("optgroup-label", &mut p, c, &mut HashSet::new(), &mut HashSet::new());
        let node = self.tree.add_node(node);
        let leaf = self.text_leaf(&label, &p);
        self.tree.add(node, &[leaf]);
        Some(node)
    }

    /// The box of one of these parts, with its content; None where the page shows none.
    pub(super) fn base_select_box(&mut self, element: ElementId, which: &str, c: &Computed, own: &mut HashSet<String>, paint: &mut HashSet<String>) -> Option<NodeId> {
        let declarations = self.base_select_part(element, which)?;
        let content = declarations.iter().rev().find(|d| d.property == "content").map(|d| d.value.trim().to_string());
        (self.current_element, self.of_pseudo) = (Some(element), true);
        let (mut sink, mut not_drawn) = (HashSet::new(), HashSet::new());
        let mut p = Computed::inherit(c);
        let expanded = self.expand_shared(declarations, &mut sink);
        let before = std::mem::replace(&mut self.uses_viewport, false);
        self.apply_declarations(&mut p, c, &expanded, &mut sink, &mut not_drawn, false);
        if self.uses_viewport && self.options.states {
            self.viewport_elements.insert(element);
        }
        self.uses_viewport |= before;
        self.follow_scheme(element, &p);
        if p.display == "none" {
            return None;
        }
        let picker = which == "picker";
        if picker {
            super::compute::layered_position(&mut p);
            p.z_index = Some(i32::MAX);
            p.parent_display = Some("block".into());
        }
        let mut node = self.pseudo_box(which, &mut p, c, &mut sink, &mut not_drawn);
        if picker {
            node.top_layer = super::build::layer_of_order(self.dom[element].picker.as_deref()?.order);
            let mut style: UiStyle = *node.style;
            super::finish::layered_insets(&mut style, None);
            node.style = style.into();
        }
        let node = self.tree.add_node(node);
        if let Some(value) = content.filter(|_| !picker).and_then(|value| self.shown_content(value, &p)) {
            let mut images = Vec::new();
            let text = self.content(element, &p, &value, &mut sink, Some(&mut images)).unwrap_or_default();
            self.add_generated_content(node, &text, &images, which, &p, &mut sink);
        }
        own.extend(sink.iter().map(|reason| format!("{reason} (::{which})")));
        paint.extend(not_drawn);
        Some(node)
    }

    /// What such a list shows, of its `children` built: its button, or its chosen option's text, then its arrow; the others
    /// in its picker, open, or not rendered.
    pub(super) fn base_select_boxes(&mut self, element: ElementId, c: &Computed, children: &mut Vec<NodeId>) {
        let (mut own, mut paint) = (HashSet::new(), HashSet::new());
        let button = self.base_select_button(element).is_some();
        let generated = |it: &Self, n: NodeId, name: &str| it.tree[n].tag.is_none() && it.tree[n].name.as_deref() == Some(name);
        let (mut shown, mut held, mut after) = (Vec::new(), Vec::new(), None);
        for n in children.drain(..) {
            if generated(self, n, "::before") {
                shown.push(n);
            } else if generated(self, n, "::after") {
                after = Some(n);
            } else if button && shown.iter().all(|&n| generated(self, n, "::before")) && self.tree[n].tag.as_deref() == Some("button") {
                shown.push(n);
            } else {
                held.push(n);
            }
        }
        if !button {
            let options = super::build::option_texts(&self.dom, element);
            let at = super::build::selected_option(&self.dom, element).max(0) as usize;
            let text = options.get(at.min(options.len().saturating_sub(1))).filter(|text| !text.is_empty()).cloned().unwrap_or_else(|| "\u{200B}".into());
            shown.push(self.text_leaf(&text, &Computed { selectable: false, ..c.clone() }));
        }
        shown.extend(self.base_select_box(element, "picker-icon", c, &mut own, &mut paint));
        shown.extend(after);
        let picker = if self.dom[element].picker.is_some() { self.base_select_box(element, "picker", c, &mut own, &mut paint) } else { None };
        match picker {
            Some(picker) => {
                self.tree.add(picker, &held);
                shown.push(picker);
            }
            None => {
                for &n in &held {
                    self.tree[n].style.display = UiDisplay::None;
                }
                shown.extend(held);
            }
        }
        self.unsupported.extend(own);
        self.not_drawn.extend(paint);
        *children = shown;
    }
}
