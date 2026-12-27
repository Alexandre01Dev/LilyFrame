//! The boxes of a view transition (CSS View Transitions 1): elements the host puts beside the page's under the root element,
//! in a tree of their own (`html::VIEW_TRANSITION_TREE`), which the page's rules reach as parts of the root element
//! (`selector::view_transition_part`). What the browser's own sheet gives them, which is another for each transition, is
//! written on them by the host (`GIVEN`, `FROM`).

use super::Compilation;
use crate::cascade::Cascaded;
use crate::css_parser::{parse_declarations, Declaration};
use crate::html::{ElementId, VIEW_TRANSITION_TREE};

/// The attribute with what the browser gives a box, as declarations.
pub const GIVEN: &str = "-lilyframe-given";
/// A group's, with the values it has at the start of its own animation: those of what the page showed before.
pub const FROM: &str = "-lilyframe-from";

/// What the browser's sheet gives a box of each kind, whatever it shows (CSS View Transitions 1, §4): a group, the box of two
/// pictures, a picture. (Each goes on as the box it is in does.)
pub const GROUP: &str = "display: block; position: absolute; top: 0; left: 0; animation-duration: 0.25s; animation-fill-mode: both";
pub const PAIR: &str = "display: block; position: absolute; inset: 0; animation-duration: inherit; animation-delay: inherit; \
    animation-fill-mode: inherit; animation-timing-function: inherit; animation-iteration-count: inherit; animation-direction: inherit; \
    animation-play-state: inherit";
pub const PICTURE: &str = "display: block; position: absolute; inset-block-start: 0; inline-size: 100%; block-size: auto; overflow: visible; \
    animation-duration: inherit; animation-delay: inherit; animation-fill-mode: inherit; animation-timing-function: inherit; \
    animation-iteration-count: inherit; animation-direction: inherit; animation-play-state: inherit";

/// What a box there is none of (`::view-transition-old(gone)`) would have, for what asks its style.
pub(super) fn of_none(pseudo: &str) -> Option<Vec<Declaration>> {
    let given = match pseudo.split('(').next()? {
        "view-transition" => "display: block; position: absolute; inset: 0",
        "view-transition-group" => GROUP,
        "view-transition-image-pair" | "view-transition-old" | "view-transition-new" => {
            let own = if pseudo.starts_with("view-transition-image-pair") { PAIR } else { PICTURE };
            // (From a group's.)
            return Some(parse_declarations(&format!("{}; animation-duration: 0.25s; animation-fill-mode: both", own.split("; animation").next()?)));
        }
        _ => return None,
    };
    Some(parse_declarations(given))
}

/// The animation of a group: its name, before the group's.
pub const GROUP_ANIMATION: &str = "-ua-view-transition-group-anim-";
const LIGHTER: &str = "-ua-mix-blend-mode-plus-lighter";

/// The rules of an `@keyframes`: each its offsets and its declarations.
type Rules = Vec<(String, Vec<Declaration>)>;

impl Compilation {
    /// What the browser gives a box of a view transition, under the page's own declarations (all of them: `declarations`).
    pub(super) fn view_transition_hints(&self, element: ElementId, declarations: &[Cascaded], hints: &mut Vec<Declaration>) {
        let Some(given) = self.dom[element].attr(GIVEN) else { return };
        hints.extend(parse_declarations(given));
        // (What an animation of the browser's gives from its start to its end: no page's animation in its place.)
        let animated = |d: &Cascaded| matches!(d.declaration.property.as_str(), "animation" | "animation-name");
        if given.contains(LIGHTER) && !declarations.iter().any(animated) {
            hints.push(Declaration { property: "mix-blend-mode".into(), value: "plus-lighter".into(), important: false });
        }
    }

    /// An `@keyframes` of the browser's own, one of a view transition's.
    pub(super) fn browsers_keyframes(&self, name: &str) -> Option<Rules> {
        let only = |offset: &str, declarations: &str| Some(vec![(offset.to_string(), parse_declarations(declarations))]);
        match name {
            "-ua-view-transition-fade-out" => only("to", "opacity: 0"),
            "-ua-view-transition-fade-in" => only("from", "opacity: 0"),
            // (Given to its box as it is: `view_transition_hints`.)
            LIGHTER => only("from, to", ""),
            _ => {
                let of = name.strip_prefix(GROUP_ANIMATION)?;
                let root = self.root_element?;
                let boxes = self.dom[root].children.iter().rev().find(|&&c| self.dom[c].tree == VIEW_TRANSITION_TREE)?;
                let named = |id: &&ElementId| self.dom[**id].attr("name") == Some(of);
                only("from", self.dom[*boxes].children.iter().find(named).and_then(|&group| self.dom[group].attr(FROM))?)
            }
        }
    }

    /// The rules of the `@keyframes` of this name.
    pub(super) fn keyframes_named(&self, name: &str) -> Option<Rules> {
        self.cascade.keyframes.get(name).cloned().or_else(|| name.starts_with("-ua-").then(|| self.browsers_keyframes(name)).flatten())
    }
}

/// What an element has for a transition of its page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Named {
    pub name: String,
    pub classes: String,
    /// What its group takes of its style, as declarations, its `backdrop-filter` apart: the group's own animation moves it.
    pub style: String,
    pub backdrop: String,
}

impl super::CompiledPage {
    /// The elements a transition may show apart, in the order of the tree: the root element, and those with a
    /// `view-transition-name`.
    pub fn view_transitions(&self) -> Vec<(ElementId, crate::node::NodeId)> {
        let Some(c) = self.compilation.as_ref() else { return Vec::new() };
        let mut found: Vec<_> = c.root_element.and_then(|root| Some((root, c.node_of.get(&root)?))).into_iter().collect();
        for (node, one) in self.tree.nodes.iter().enumerate().filter(|(_, n)| n.transitions) {
            // (One in the page, not of what a change took out of it.)
            let placed = one.parent.is_some_and(|parent| self.tree[parent].children.contains(&node));
            found.extend(c.element_of.get(&node).filter(|&e| placed && Some(e) != c.root_element).map(|e| (e, node)));
        }
        found
    }

    /// What one of them is shown by; None for one of no name.
    pub fn view_transition_of(&mut self, element: ElementId) -> Option<Named> {
        let mut read = |property: &str| {
            let told = self.resolved_style(element, None, None, Some(property)).unwrap_or_default();
            told.into_iter().find(|(name, _)| *name == property).map(|(_, value)| value).unwrap_or_default()
        };
        let name = match read("view-transition-name") {
            name if name.is_empty() || name == "none" => return None,
            // (Its own, which no other element has.)
            name if name == "match-element" => format!("-ua-match-element-{element}"),
            name => name,
        };
        let classes = Some(read("view-transition-class")).filter(|c| c != "none").unwrap_or_default();
        let mut style = String::new();
        for (property, initial) in
            [("writing-mode", "horizontal-tb"), ("direction", "ltr"), ("text-orientation", "mixed"), ("mix-blend-mode", "normal"), ("color-scheme", "normal")]
        {
            let value = read(property);
            if !value.is_empty() && value != initial {
                style.push_str(&format!("{property}: {value}; "));
            }
        }
        let backdrop = Some(read("backdrop-filter")).filter(|b| !b.is_empty()).unwrap_or_else(|| "none".into());
        Some(Named { name, classes, style, backdrop })
    }
}
