//! What an animation gives its element of the properties its host does not move by itself (`motion::fields_of`): the
//! computed value each keyframe gives them, as text (`resolved.rs`), which the host moves (`between.rs`) and gives back
//! for each moment as declarations of the cascade's animations origin (`Compilation::animate_declarations`).

use super::build::{keyframe_easing, Animated};
use super::Compilation;
use crate::computed::{wide, Computed};
use crate::css_parser::Declaration;
use crate::html::ElementId;
use crate::node::NodeId;
use crate::motion::{css_number, fields_of, field, ignored_in_keyframes, Animation, Discrete, Easing, TOLD};
use std::collections::HashSet;
use std::rc::Rc;

/// What the animations and the transitions of an element give it at a moment (`CompiledPage::animate_declarations`).
#[derive(Debug, Clone, Default)]
pub struct Moment {
    /// Its node, one of its text leaves or its pseudo-element's box.
    pub node: NodeId,
    /// Each a property and its value; none: none any more.
    pub animations: Vec<(String, String)>,
    pub transitions: Vec<(String, String)>,
}

/// Whose declarations an animation gives: an element's own (0), its `::before`'s or its `::after`'s.
pub(crate) type Moved = (ElementId, u8);

/// `Moved` of a pseudo-element, named without its colons; None for one no animation gives declarations.
pub(super) fn moved(element: ElementId, pseudo: Option<&str>) -> Option<Moved> {
    match pseudo {
        None => Some((element, 0)),
        Some("before") => Some((element, 1)),
        Some("after") => Some((element, 2)),
        _ => None,
    }
}

/// A keyframe as its animation gives it: its offset, its easing, its declarations.
pub(super) type Key = (f64, Easing, Vec<Declaration>);

/// The shorthands `longhands` splits, without a prefix.
pub(super) const SHORTHANDS: &[&str] = &[
    "background",
    "border",
    "border-bottom",
    "border-color",
    "border-image",
    "border-left",
    "border-radius",
    "border-right",
    "border-style",
    "border-top",
    "column-rule",
    "columns",
    "flex",
    "flex-flow",
    "grid-area",
    "grid-column",
    "grid-row",
    "grid-template",
    "list-style",
    "mask",
    "offset",
    "outline",
    "overflow",
    "overscroll-behavior",
    "place-content",
    "place-items",
    "place-self",
    "scroll-margin",
    "scroll-padding",
    "text-decoration",
    "text-emphasis",
    "text-stroke",
    "text-wrap",
];

/// The longhands a property of a keyframe sets, of those the host does not move by itself; the property when it is one.
pub fn longhands(property: &str) -> Vec<&str> {
    let list: &[&str] = match property {
        "background" => &[
            "background-image", "background-position", "background-size", "background-repeat", "background-origin", "background-clip",
            "background-attachment", "background-color",
        ],
        "mask" => &["mask-image", "mask-position", "mask-size", "mask-repeat", "mask-origin", "mask-clip", "mask-composite"],
        "border" => &[
            "border-top-style", "border-right-style", "border-bottom-style", "border-left-style", "border-top-color", "border-right-color",
            "border-bottom-color", "border-left-color",
        ],
        "border-color" => &["border-top-color", "border-right-color", "border-bottom-color", "border-left-color"],
        "border-style" => &["border-top-style", "border-right-style", "border-bottom-style", "border-left-style"],
        "border-top" => &["border-top-style", "border-top-color"],
        "border-right" => &["border-right-style", "border-right-color"],
        "border-bottom" => &["border-bottom-style", "border-bottom-color"],
        "border-left" => &["border-left-style", "border-left-color"],
        "border-image" => &["border-image-source", "border-image-slice", "border-image-width", "border-image-outset", "border-image-repeat"],
        "border-radius" => &["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"],
        "offset" => &["offset-position", "offset-path", "offset-distance", "offset-rotate", "offset-anchor"],
        "outline" => &["outline-color", "outline-style", "outline-width"],
        "flex" => &["flex-grow", "flex-shrink", "flex-basis"],
        "flex-flow" => &["flex-direction", "flex-wrap"],
        "columns" => &["column-width", "column-count"],
        "column-rule" => &["column-rule-width", "column-rule-style", "column-rule-color"],
        "text-decoration" => &["text-decoration-line", "text-decoration-color", "text-decoration-style", "text-decoration-thickness"],
        "text-emphasis" => &["text-emphasis-style", "text-emphasis-color"],
        "-webkit-text-stroke" => &["-webkit-text-stroke-width", "-webkit-text-stroke-color"],
        "text-wrap" => &["text-wrap-mode", "text-wrap-style"],
        "list-style" => &["list-style-type", "list-style-position", "list-style-image"],
        "scroll-margin" => &["scroll-margin-top", "scroll-margin-right", "scroll-margin-bottom", "scroll-margin-left"],
        "scroll-padding" => &["scroll-padding-top", "scroll-padding-right", "scroll-padding-bottom", "scroll-padding-left"],
        "overscroll-behavior" => &["overscroll-behavior-x", "overscroll-behavior-y"],
        "overflow" => &["overflow-x", "overflow-y"],
        "place-content" => &["align-content", "justify-content"],
        "place-items" => &["align-items", "justify-items"],
        "place-self" => &["align-self", "justify-self"],
        "grid-template" => &["grid-template-rows", "grid-template-columns", "grid-template-areas"],
        "grid-row" => &["grid-row-start", "grid-row-end"],
        "grid-column" => &["grid-column-start", "grid-column-end"],
        "grid-area" => &["grid-row-start", "grid-column-start", "grid-row-end", "grid-column-end"],
        _ => return vec![property],
    };
    list.to_vec()
}

/// The property a keyframe's declaration is of, in the element's writing mode and by its standard name: the two of a
/// shorthand of two logical sides (`margin-inline`), with their values.
fn physical(d: &Declaration, c: &Computed) -> Vec<Declaration> {
    let named = |property: &str, value: &str| {
        let standard = property.strip_prefix("-webkit-").filter(|p| super::between::moves(p) || p.starts_with("mask") || matches!(*p, "box-shadow" | "border-radius"));
        let property = crate::values::logical_to_physical_in(standard.unwrap_or(property), &c.writing_mode, &c.direction);
        Declaration { property, value: value.to_string(), important: d.important }
    };
    let sides = matches!(
        d.property.as_str(),
        "margin-inline" | "margin-block" | "padding-inline" | "padding-block" | "inset-inline" | "inset-block" | "scroll-margin-inline"
            | "scroll-margin-block" | "scroll-padding-inline" | "scroll-padding-block"
    );
    if sides && !super::apply::has_substitution(&d.value) {
        let words = super::resolved::words(&d.value);
        if let [first, .., last] | [first @ last] = words[..] {
            return vec![named(&format!("{}-start", d.property), first), named(&format!("{}-end", d.property), last)];
        }
    }
    vec![named(&d.property, &d.value)]
}

impl Compilation {
    /// A keyframe's declarations as the longhands' owner takes them (`physical`), `font` and the logical borders split.
    pub(super) fn keyframe_declarations(&mut self, declarations: &[Declaration], c: &Computed) -> Vec<Declaration> {
        let plain = |d: &Declaration| d.property.starts_with("--") || d.property == "animation-timing-function";
        let shared = declarations.iter().cloned().map(Rc::new).collect();
        let split = self.expand_shared(shared, &mut HashSet::new());
        split.iter().flat_map(|d| if plain(d) { vec![Declaration::clone(d)] } else { physical(d, c) }).collect()
    }

    /// The properties of an animation's keyframes its host does not move by itself (`corners`: nor their radii), with
    /// the computed value each keyframe gives them; those they leave as the element has them left out. `neutral`: the
    /// easing of the first keyframe when none is at 0. (`apart`: nor the colours of these fields,
    /// `colours_apart`; `sizes`: nor these, `keyword_sizes`.)
    #[allow(clippy::too_many_arguments)]
    pub(super) fn moving_values(&mut self, of: Animated, before: &Computed, parent: &Computed, is_root: bool, keys: &[Key], neutral: &Easing, corners: bool, apart: u32, sizes: &[String]) -> Vec<Discrete> {
        let handled = |name: &str| !is_told(name) && fields_of(name) & !apart != field::NONE && !(corners && is_corner(name)) && !sizes.iter().any(|size| size == name) || name == super::compute::FONT_RESET;
        let mut names: Vec<&str> = Vec::new();
        for (_, _, declarations) in keys {
            for d in declarations.iter().filter(|d| !d.property.starts_with("--") && !ignored_in_keyframes(&d.property)) {
                for name in longhands(&d.property) {
                    if !handled(name) && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
        if names.is_empty() {
            return Vec::new();
        }
        // (Its own values as they are without any animation's of the moment, which are in `before`.)
        let given = moved(of.element, of.pseudo).and_then(|key| self.animated.remove(&key));
        let own = if given.is_some() { self.computed_unmoved(&of, before, parent, is_root) } else { before.clone() };
        let values: Vec<Option<String>> = names.iter().map(|name| self.value_in(&of, &own, parent, name)).collect();
        let mut out: Vec<Discrete> = names
            .iter()
            .zip(&values)
            .map(|(name, value)| Discrete { property: name.to_string(), keys: Vec::new(), own: value.clone() })
            .collect();
        for (offset, easing, declarations) in keys {
            let list: Vec<Rc<Declaration>> = declarations.iter().filter(|d| !d.property.starts_with("--")).cloned().map(Rc::new).collect();
            if list.is_empty() {
                continue;
            }
            let mut c = own.clone();
            self.apply_declarations(&mut c, parent, &list, &mut HashSet::new(), &mut HashSet::new(), is_root);
            self.keyframe = Some(list);
            for (i, name) in names.iter().enumerate() {
                let Some(d) = declarations.iter().rev().find(|d| longhands(&d.property).contains(name)) else { continue };
                // (A property the table does not know: as it is written, changing halfway.)
                let value = self.value_in(&of, &c, parent, name).unwrap_or_else(|| d.value.clone());
                out[i].keys.push((*offset, easing.clone(), Some(value)));
            }
            self.keyframe = None;
        }
        if let (Some(key), Some(given)) = (moved(of.element, of.pseudo), given) {
            self.animated.insert(key, given);
        }
        for d in &mut out {
            d.close(neutral);
        }
        out.retain(|d| d.keys.iter().any(|k| k.2.is_some() && k.2 != d.own));
        for d in out.iter_mut().filter(|d| is_told(&d.property)) {
            d.property.insert(0, TOLD);
        }
        out
    }

    /// A longhand's computed value in some values of an element, as `getComputedStyle` writes it before the layout.
    pub(super) fn value_in(&mut self, of: &Animated, c: &Computed, parent: &Computed, name: &str) -> Option<String> {
        let table = if c.zoom == 1.0 {
            self.resolved_table(of.element, of.pseudo, c, parent, None, Some(name))
        } else {
            self.resolved_table(of.element, of.pseudo, &c.unzoomed(), parent, None, Some(name))
        };
        let value = table.into_iter().next().map(|(_, value)| value)?;
        // (Its own zoom, not its ancestors' with it: `resolved_style`.)
        Some(if name == "zoom" { css_number((f64::from(c.zoom) / f64::from(parent.zoom) * 1e6).round() / 1e6) } else { value })
    }

    /// An element's computed values from its own declarations alone, whatever its animations give it.
    pub(super) fn computed_unmoved(&mut self, of: &Animated, before: &Computed, parent: &Computed, is_root: bool) -> Computed {
        let list = self.declared_list(of.element, of.pseudo);
        let mut c = Computed::inherit(parent);
        self.apply_declarations(&mut c, parent, &list, &mut HashSet::new(), &mut HashSet::new(), is_root);
        c.parent_display = before.parent_display.clone();
        c
    }

    /// Whether an element is hidden by a moment of its own animations alone: they go on, as in a browser (CSS Display 4
    /// §2.9), and show it again.
    pub(super) fn hidden_by_moment(&self, element: ElementId) -> bool {
        self.animated.get(&(element, 0)).is_some_and(|list| list.iter().any(|d| d.property == "display" && d.value == "none"))
    }

    /// The animations an element was last compiled with, for a restyle that only gives it the declarations of another
    /// moment (`animate_declarations`): its keyframes are what they were.
    pub(super) fn animations_kept(&mut self, of: &Animated) -> Option<Vec<Animation>> {
        if !self.moment.contains(&of.element) {
            return None;
        }
        let kept = self.moving.get(&moved(of.element, of.pseudo)?)?;
        self.uses_viewport |= kept.1;
        Some(kept.0.clone())
    }

    /// Keeps the animations of an element that move by declarations (`animations_kept`).
    pub(super) fn keep_animations(&mut self, of: &Animated, animations: Option<&Vec<Animation>>) {
        let Some(key) = moved(of.element, of.pseudo) else { return };
        match animations.filter(|all| self.options.states && all.iter().any(|a| !a.discrete.is_empty())) {
            Some(all) => {
                self.moving.insert(key, (all.clone(), self.uses_viewport));
            }
            None => {
                self.moving.remove(&key);
            }
        }
    }

    /// Nothing kept of an element's moments: it goes, or its box does.
    pub(super) fn forget_moments(&mut self, element: ElementId) {
        self.drawn_by_svg.remove(&element);
        self.base_selects.remove(&element);
        self.displayed.remove(&element);
        self.untold_colours.remove(&element);
        if !self.registered_was.is_empty() {
            (0..3).for_each(|which| drop(self.registered_was.remove(&(element, which))));
        }
        if self.animated.is_empty() && self.moving.is_empty() && self.moving_over.is_empty() && self.movable_of.is_empty() && self.pseudo_moves.is_empty() {
            return;
        }
        for which in 0..3 {
            self.animated.remove(&(element, which));
            self.moving.remove(&(element, which));
            self.moving_over.remove(&(element, which));
            self.movable_of.remove(&(element, which));
            self.pseudo_moves.remove(&(element, which));
        }
    }

    /// Whose box a node of an element is, as `Moved` says it: its own, its `::before`'s or its `::after`'s.
    pub(super) fn pseudo_of_node(&self, element: ElementId, node: NodeId) -> u8 {
        let mut at = Some(node);
        while let Some(n) = at.filter(|n| self.element_of.get(n) != Some(element)) {
            match self.tree[n].name.as_deref() {
                Some("::before") => return 1,
                Some("::after") => return 2,
                _ => at = self.tree[n].parent,
            }
        }
        0
    }

    /// Whether an animation's keyframes, or the element's own values, give its corners more than pixels (a percentage, a
    /// radius across and another down), which the host does not move by itself.
    pub(super) fn uneven_radii(&mut self, of: Animated, before: &Computed, parent: &Computed, is_root: bool, keys: &[Key]) -> bool {
        if !keys.iter().any(|k| k.2.iter().any(|d| is_corner(&d.property))) {
            return false;
        }
        let keys: Vec<Key> = keys.iter().map(|k| (k.0, k.1.clone(), k.2.iter().filter(|d| is_corner(&d.property)).cloned().collect())).collect();
        let found = self.moving_values(of, before, parent, is_root, &keys, &Easing::linear(), true, field::NONE, &[]);
        found.iter().any(|d| d.own.iter().chain(d.keys.iter().filter_map(|k| k.2.as_ref())).any(|v| v.contains(['%', ' '])))
    }
}

impl Compilation {
    /// The sizes of an animation's keyframes that go between a keyword and a length, where the element says so
    /// (`interpolate-size`) or a `calc-size()` does.
    pub(super) fn keyword_sizes(&mut self, of: Animated, before: &Computed, parent: &Computed, is_root: bool, keys: &[Key]) -> Vec<String> {
        use super::between::{is_sizing, keyword_size};
        if !self.sizes_page || !keys.iter().any(|k| k.2.iter().any(|d| is_sizing(&d.property))) {
            return Vec::new();
        }
        let mut names: Vec<String> = keys.iter().flat_map(|k| &k.2).filter(|d| is_sizing(&d.property)).map(|d| d.property.clone()).collect();
        names.sort_unstable();
        names.dedup();
        let sizing: Vec<Key> = keys.iter().map(|k| (k.0, k.1.clone(), k.2.iter().filter(|d| is_sizing(&d.property)).cloned().collect())).collect();
        let tracks = self.moving_values(of, before, parent, is_root, &sizing, &Easing::linear(), false, field::NONE, &names);
        let allowed = self.told(of.element, of.pseudo, "interpolate-size", true, before).as_deref() == Some("allow-keywords");
        names.retain(|name| {
            let Some(track) = tracks.iter().find(|track| track.property == *name) else { return false };
            let values: Vec<&str> = track.keys.iter().filter_map(|k| k.2.as_deref().or(track.own.as_deref())).collect();
            values.iter().any(|v| keyword_size(v).is_some()) && (allowed || values.iter().any(|v| v.starts_with("calc-size(")))
        });
        names
    }

    /// The colour of the text (`field`'s) where these keyframes give one and something in the element may inherit it: its host
    /// would move the element's own texts alone. By declarations, what is in the element is computed again with it.
    pub(super) fn colour_handed_down(&self, of: &Animated, keys: &[Key]) -> u32 {
        let given = keys.iter().flat_map(|k| &k.2).any(|d| d.property == "color");
        let holds = || self.dom.elements(of.element).next().is_some() || self.pseudo_of.get(&of.element).is_some_and(|p| p.iter().next().is_some());
        if given && of.pseudo.is_none() && holds() { field::TEXT_RGBA } else { field::NONE }
    }

    /// The colours of an animation's keyframes its host does not move by itself (`field`'s): it mixes those of the old
    /// notations, and has one for the whole of a solid border.
    pub(super) fn colours_apart(&mut self, before: &Computed, parent: &Computed, is_root: bool, keys: &[Key]) -> u32 {
        const COLOURS: u32 = field::RGBA | field::TEXT_RGBA | field::BORDER_RGBA;
        let given = keys.iter().flat_map(|k| &k.2).filter(|d| !d.property.starts_with("--")).fold(0, |all, d| all | fields_of(&d.property)) & COLOURS;
        if given == 0 || given & field::BORDER_RGBA == 0 && before.wide == 0 && !keys.iter().flat_map(|k| &k.2).any(|d| d.value.contains('(')) {
            return field::NONE;
        }
        let mut names: Vec<&str> = keys.iter().flat_map(|k| &k.2).flat_map(|d| longhands(&d.property)).filter(|name| is_side_colour(name)).collect();
        names.sort_unstable();
        names.dedup();
        let mut apart = apart(before, &names);
        for (_, _, declarations) in keys {
            let list: Vec<Rc<Declaration>> = declarations.iter().filter(|d| fields_of(&d.property) & COLOURS != 0 || d.property.starts_with("border")).cloned().map(Rc::new).collect();
            if !list.is_empty() {
                let mut c = before.clone();
                self.apply_declarations(&mut c, parent, &list, &mut HashSet::new(), &mut HashSet::new(), is_root);
                apart |= self::apart(&c, &names);
            }
        }
        apart & given
    }
}

/// The colours of some values (`field`'s) that are not of the old notations, or not those of the whole border (`sides`:
/// its sides asked about).
pub(super) fn apart(c: &Computed, sides: &[&str]) -> u32 {
    let mut fields = field::NONE;
    if c.wide & wide::TEXT != 0 {
        fields |= field::TEXT_RGBA;
    }
    if c.wide & wide::FILL != 0 {
        fields |= field::RGBA;
    }
    if c.wide & wide::SIDES != 0 || sides.iter().any(|name| !of_whole_border(c, name)) {
        fields |= field::BORDER_RGBA;
    }
    fields
}

/// Whether a side's colour is that of the whole border as the host draws it: one solid line around, in one colour.
pub(super) fn of_whole_border(c: &Computed, name: &str) -> bool {
    let sides = [
        ("border-top-color", c.styled_top && c.border_top > 0.0, &c.border_style_top, c.border_color_top),
        ("border-right-color", c.styled_right && c.border_right > 0.0, &c.border_style_right, c.border_color_right),
        ("border-bottom-color", c.styled_bottom && c.border_bottom > 0.0, &c.border_style_bottom, c.border_color_bottom),
        ("border-left-color", c.styled_left && c.border_left > 0.0, &c.border_style_left, c.border_color_left),
    ];
    let colour = |own: Option<u32>| own.unwrap_or(c.color);
    let Some(drawn) = sides.iter().find(|s| s.1).map(|s| colour(s.3)) else { return false };
    sides.iter().all(|s| if s.1 { s.2.as_str() == "solid" && colour(s.3) == drawn } else { s.0 != name || colour(s.3) == drawn })
}

/// Whether the host moves a property by itself in what it is part of (the place along a path, of a transformation), and
/// knows not what it is: scripts are told what is between its values (`motion::TOLD`).
pub(super) fn is_told(property: &str) -> bool {
    matches!(property, "offset-anchor" | "offset-distance" | "offset-path" | "offset-position" | "offset-rotate" | "transform-origin")
}

/// Whether a property is a colour the host moves by itself, but for some (`apart`).
pub(super) fn is_colour(property: &str) -> bool {
    matches!(property, "color" | "background-color") || is_side_colour(property)
}

/// Whether a property is the colour of one side of a border.
pub(super) fn is_side_colour(property: &str) -> bool {
    matches!(property, "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color")
}

/// Whether a property gives corners their radii.
pub(super) fn is_corner(property: &str) -> bool {
    property == "border-radius" || CORNERS.contains(&property)
}

const CORNERS: [&str; 4] = ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"];

/// A @keyframes rule's keyframes, with their easings (`easing`: the animation's).
pub(super) fn keys_of(by_offset: &[(f64, Vec<Declaration>)], easing: &Easing) -> Vec<Key> {
    by_offset.iter().map(|(offset, declarations)| (*offset, keyframe_easing(declarations, easing.clone()), declarations.clone())).collect()
}
