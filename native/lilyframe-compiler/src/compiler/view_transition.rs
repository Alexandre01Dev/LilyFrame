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
/// A group's, with its element's borders (`Compilation::pseudo_computed`).
pub const FRAME: &str = "-lilyframe-frame";

/// What the browser's sheet gives a box of each kind, whatever it shows (CSS View Transitions 1, §4): a group, the box of two
/// pictures, a picture. (Each goes on as the box it is in does.)
pub const GROUP: &str = "display: block; position: absolute; top: 0; left: 0; animation-duration: 0.25s; animation-fill-mode: both";
pub const PAIR: &str = "display: block; position: absolute; inset: 0; animation-duration: inherit; animation-delay: inherit; \
    animation-fill-mode: inherit; animation-timing-function: inherit; animation-iteration-count: inherit; animation-direction: inherit; \
    animation-play-state: inherit";
pub const PICTURE: &str = "display: block; position: absolute; inset-block-start: 0; inline-size: 100%; block-size: auto; overflow: visible; \
    animation-duration: inherit; animation-delay: inherit; animation-fill-mode: inherit; animation-timing-function: inherit; \
    animation-iteration-count: inherit; animation-direction: inherit; animation-play-state: inherit";

/// The box of the groups in another's (`view-transition-group`, CSS View Transitions 2 §4): over what this one shows, its border
/// as wide as the element's own and clear, its corners the element's: what clips it clips as the element did.
pub const CHILDREN: &str = "display: block; position: absolute; inset: 0; border-style: solid; border-color: transparent; \
    animation-duration: inherit; animation-fill-mode: inherit; animation-play-state: inherit";

/// What a box there is none of (`::view-transition-old(gone)`) would have, for what asks its style.
pub(super) fn of_none(pseudo: &str) -> Option<Vec<Declaration>> {
    let given = match pseudo.split('(').next()? {
        "view-transition" => "display: block; position: absolute; inset: 0",
        "view-transition-group" => GROUP,
        "view-transition-group-children" => CHILDREN,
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
/// That of the box of the groups in it.
pub const CHILDREN_ANIMATION: &str = "-ua-view-transition-group-children-anim-";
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
                let (of, kind) = match name.strip_prefix(CHILDREN_ANIMATION) {
                    Some(of) => (of, "::view-transition-group-children("),
                    None => (name.strip_prefix(GROUP_ANIMATION)?, "::view-transition-group("),
                };
                let root = self.root_element?;
                let boxes = self.dom[root].children.iter().rev().find(|&&c| self.dom[c].tree == VIEW_TRANSITION_TREE)?;
                // (A group may be in another's.)
                let is_it = |id: &ElementId| self.dom[*id].attr("id").and_then(|id| id.strip_prefix(kind)).and_then(|id| id.strip_suffix(')')) == Some(of);
                let group = self.dom.descendants_and_self(*boxes).into_iter().find(is_it)?;
                only("from", self.dom[group].attr(FROM)?)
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
    /// Which group its own is in (`view-transition-group`); the widths of its borders, and its corners as declarations, for the
    /// box of the groups in it.
    pub group: String,
    pub borders: String,
    pub corners: String,
}

impl super::CompiledPage {
    /// The types of the transition a navigation from this page or to it has, None when it has none
    /// (`Cascade::navigation_transition`).
    pub fn navigation_transition(&self) -> Option<String> {
        self.compilation.as_ref()?.cascade.navigation_transition().map(str::to_string)
    }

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
        const STYLES: [(&str, &str); 5] =
            [("writing-mode", "horizontal-tb"), ("direction", "ltr"), ("text-orientation", "mixed"), ("mix-blend-mode", "normal"), ("color-scheme", "normal")];
        const CORNERS: [(&str, &str); 8] = [
            ("border-top-left-radius", "0px"), ("corner-top-left-shape", "superellipse(1)"), ("border-top-right-radius", "0px"), ("corner-top-right-shape", "superellipse(1)"),
            ("border-bottom-right-radius", "0px"), ("corner-bottom-right-shape", "superellipse(1)"), ("border-bottom-left-radius", "0px"), ("corner-bottom-left-shape", "superellipse(1)"),
        ];
        const OTHERS: [&str; 8] = [
            "view-transition-name", "view-transition-class", "backdrop-filter", "view-transition-group", "border-top-width", "border-right-width", "border-bottom-width", "border-left-width",
        ];
        let names: Vec<&str> = OTHERS.into_iter().chain(STYLES.iter().chain(&CORNERS).map(|(name, _)| *name)).collect();
        let mut told = self.resolved_each(element, &names)?.into_iter();
        let mut read = || told.next().unwrap_or_default();
        let name = match read() {
            name if name.is_empty() || name == "none" => return None,
            // (Its own, which no other element has.)
            name if name == "match-element" => format!("-ua-match-element-{element}"),
            name => name,
        };
        let classes = Some(read()).filter(|c| c != "none").unwrap_or_default();
        let backdrop = Some(read()).filter(|b| !b.is_empty()).unwrap_or_else(|| "none".into());
        let group = Some(read()).filter(|g| !g.is_empty()).unwrap_or_else(|| "normal".into());
        let borders = [read(), read(), read(), read()].join(" ");
        let mut style = String::new();
        for (property, initial) in STYLES {
            let value = read();
            if !value.is_empty() && value != initial {
                style.push_str(&format!("{property}: {value}; "));
            }
        }
        let mut corners = String::new();
        for (property, initial) in CORNERS {
            let value = read();
            if !value.is_empty() && value != initial {
                corners.push_str(&format!("; {property}: {value}"));
            }
        }
        Some(Named { name, classes, style, backdrop, group, borders, corners })
    }

    /// The name of the group each of these is in, by the elements it is in: one of their own places; None for the transition
    /// itself. (`normal` and `contain`: the nearest that is not itself `normal`; `nearest`: the nearest shown apart; a name: that
    /// one's, the transition itself where none around it has it, Edge 159.)
    pub fn containing_groups(&self, elements: &[(ElementId, &Named)]) -> Vec<Option<usize>> {
        if elements.iter().all(|(_, named)| named.group == "normal") {
            return vec![None; elements.len()];
        }
        let within = |(element, named): &(ElementId, &Named)| {
            let mut at = self.dom[*element].parent;
            while let Some(e) = at {
                at = self.dom[e].parent;
                let Some(k) = elements.iter().position(|(id, _)| *id == e) else { continue };
                let other = elements[k].1;
                match named.group.as_str() {
                    "nearest" => return Some(k),
                    "normal" | "contain" if other.group != "normal" => return Some(k),
                    name if name == other.name => return Some(k),
                    _ => {}
                }
            }
            None
        };
        elements.iter().map(within).collect()
    }
}
