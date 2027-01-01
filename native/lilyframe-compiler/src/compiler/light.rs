//! What a script's animation changes at each frame: an element's own style, its transform or its opacity alone, or the
//! picture an `img` shows (its `src`: a slideshow, a film's frames, a game's sprites), of the size of the last. Its node is
//! given the new value without the element being built again: its rules, its box and what is in it stay what they were. A
//! page that moves 280 elements a frame spent 9 ms of each building them again, 2 of them here (a Froglet page's profile:
//! 43% of its time).
//!
//! Only where nothing else can follow from the change: the value the element's style had is the one its node draws (so no
//! rule, animation or transition is above it), the new one is of the same kind (a transformation stays one, an opacity
//! under 1 stays under 1: whether the box is a stacking context, a containing block or a layer does not change), and both
//! are read without the element's font, its zoom or a variable. Any other change is built as before
//! (`Compilation::build_changes`), and `LF_VERIFY_RESTYLE` checks both the same way.

use super::structure::DomChanges;
use super::transform::{compiled_length, primitives, Primitive};
use super::Compilation;
use crate::css_parser::{parse_declarations, Declaration};
use crate::html::ElementId;
use crate::node::NodeId;
use crate::number::parse_double;
use std::collections::HashMap;

/// The style an element was last given so, read: what it changes from at the next frame.
struct Known {
    text: String,
    declarations: Vec<Declaration>,
    transform: Option<Vec<Primitive>>,
    /// The last change that asked for it (`Moving::turn`).
    turn: u32,
}

/// The picture an `img` was last given so: what its `src` said, where it is drawn from, and its natural size.
struct Shown {
    source: String,
    address: String,
    size: ((f64, f64), f64),
    turn: u32,
}

/// What is known of the elements a script moves (`Known`, `Shown`), those not moved for a while let go.
#[derive(Default)]
pub(crate) struct Moving {
    known: HashMap<ElementId, Known>,
    shown: HashMap<ElementId, Shown>,
    turn: u32,
}

/// How many changes an element is known for once it stands still.
const TURNS: u32 = 256;

/// Whether an element says of its picture what the address of its `src` does not: its `content` is another picture, its
/// `image-orientation` is asked of each file.
pub(super) fn apart(c: &crate::computed::Computed) -> bool {
    c.content_image.is_some() || c.text_other.contains_key("image-orientation")
}

/// What a style's change gives an element's node.
struct Light {
    element: ElementId,
    node: NodeId,
    /// Its `transform`'s functions, and the value as its computed one is kept.
    transform: Option<(Vec<Primitive>, String)>,
    opacity: Option<f64>,
    /// Its style's declarations, when it changed.
    declarations: Option<Vec<Declaration>>,
    /// The picture it shows from now on.
    picture: Option<Shown>,
}

impl Compilation {
    /// The changes of `changes` made here, their nodes, and those left to build; None when there is none to make so.
    pub(super) fn take_light(&mut self, changes: &DomChanges) -> Option<(Vec<(ElementId, NodeId)>, DomChanges)> {
        if changes.sheets || changes.attributes.is_empty() || !self.base_selects.is_empty() {
            return None;
        }
        // (A selector naming the attribute, `[style*="none"]`, may match otherwise; a rule may be above the attribute.)
        let says = |name: &str| changes.previous.values().flatten().any(|(n, _)| n == name);
        let styles = says("style") && !self.cascade.names_attribute("style") && !self.cascade.forces_a_transform_or_an_opacity();
        let pictures = says("src") && !self.cascade.names_attribute("src");
        if !styles && !pictures {
            return None;
        }
        let light: Vec<Light> = changes.attributes.iter().filter_map(|&e| self.light(changes, e, styles, pictures)).collect();
        if light.is_empty() {
            return None;
        }
        let made: Vec<(ElementId, NodeId)> = light.iter().map(|l| (l.element, l.node)).collect();
        let left = if made.len() == changes.attributes.len() {
            DomChanges { parents: changes.parents.clone(), empty_before: changes.empty_before.clone(), ..DomChanges::default() }
        } else {
            let mut left = changes.clone();
            for (e, _) in &made {
                left.attributes.remove(e);
                left.previous.remove(e);
            }
            left
        };
        self.moved_by_script.turn = self.moved_by_script.turn.wrapping_add(1);
        for change in light {
            self.make_light(change);
        }
        let turn = self.moved_by_script.turn;
        if turn % TURNS == 0 {
            self.moved_by_script.known.retain(|_, known| turn.wrapping_sub(known.turn) < TURNS);
            self.moved_by_script.shown.retain(|_, shown| turn.wrapping_sub(shown.turn) < TURNS);
        }
        Some((made, left))
    }

    /// What the change gives an element's node, when that is all it does; `styles` and `pictures`, whether its style's and its
    /// `src`'s may be given so.
    fn light(&mut self, changes: &DomChanges, e: ElementId, styles: bool, pictures: bool) -> Option<Light> {
        let previous = changes.previous.get(&e)?;
        if previous.is_empty() || changes.parents.contains(&e) || Some(e) == self.root_element {
            return None;
        }
        let (mut style, mut source) = (None, None);
        for (name, before) in previous {
            match name.as_str() {
                "style" if styles => style = Some(before.as_deref()?),
                "src" if pictures => source = Some(before.as_deref()?),
                _ => return None,
            }
        }
        let mut change = match style {
            Some(before) => self.light_style(e, before)?,
            None => Light { element: e, node: self.node_of.get(&e)?, transform: None, opacity: None, declarations: None, picture: None },
        };
        if let Some(before) = source {
            change.picture = Some(self.light_picture(e, change.node, before)?);
        }
        Some(change)
    }

    /// The picture an `img` shows since its `src` changed from `before`: one of the last one's size, both there and the
    /// attribute alone saying which. Its box, what it does on its line and how the picture is laid in it stay what they were.
    fn light_picture(&mut self, e: ElementId, node: NodeId, before: &str) -> Option<Shown> {
        let element = &self.dom[e];
        // (Chosen among several, asked for in a way of its own, or that waits to be near the window: built.)
        if element.tag != "img"
            || ["srcset", "crossorigin", "loading"].iter().any(|name| element.has_attr(name))
            || element.parent.is_some_and(|p| self.dom[p].tag == "picture")
        {
            return None;
        }
        let (before, source) = (before.trim(), element.attr("src")?.trim().to_string());
        if before.is_empty() || source.is_empty() {
            return None;
        }
        let drawn = self.tree[node].image.as_ref().filter(|i| !i.is_background && i.under.is_none())?.address.clone();
        // (Its values are let go once it is built, having no element in it: what matters of them is kept.)
        if self.computed.get(&e).map_or_else(|| self.pictures_apart.contains(&e), |c| apart(c)) {
            return None;
        }
        let resolve = self.options.resolve_image.clone()?;
        let says = self.referrer.of_element(&self.dom, e);
        let size = match self.moved_by_script.shown.get(&e).filter(|shown| shown.source == before && shown.address == drawn) {
            Some(shown) => shown.size,
            None => {
                if crate::site::saying(says, || resolve(before)).as_ref() != Some(&drawn) {
                    return None;
                }
                crate::site::saying(says, || self.size_of_file(before))?
            }
        };
        // (Not there, or still to come: built, for what the box is meanwhile.)
        let address = crate::site::saying(says, || resolve(&source))?;
        let of_this = crate::site::saying(says, || self.size_of_file(&source));
        self.file_size = None;
        if of_this? != size || size.0.0 <= 0.0 || size.0.1 <= 0.0 {
            return None;
        }
        self.note_asked(&source);
        Some(Shown { source, address, size, turn: self.moved_by_script.turn })
    }

    /// The same of its style, which was `before`.
    fn light_style(&self, e: ElementId, before: &str) -> Option<Light> {
        let element = &self.dom[e];
        if matches!(element.tag.as_str(), "body" | "svg") {
            return None;
        }
        let node = self.node_of.get(&e)?;
        let drawn = &self.tree[node];
        // (Neither its place nor its opacity is what moves with its parent's colour.)
        let moves = drawn.motion.as_ref().is_some_and(|m| m.animations.is_some() || m.transitions.iter().flatten().any(|s| !s.is_of_a_colour_inherited()));
        if moves || drawn.transitions || drawn.filter.is_some() {
            return None;
        }
        // (The style it was given at the last frame is known; what its node draws is asked all the same.)
        let known = self.moved_by_script.known.get(&e).filter(|known| known.text == before);
        let read;
        let before = match known {
            Some(known) => &known.declarations,
            None => {
                read = parse_declarations(before);
                &read
            }
        };
        let now = parse_declarations(element.attr("style")?);
        if before.len() != now.len() {
            return None;
        }
        let mut change = Light { element: e, node, transform: None, opacity: None, declarations: None, picture: None };
        for (was, is) in before.iter().zip(&now) {
            if was.property != is.property || was.important != is.important {
                return None;
            }
            if was.value == is.value {
                continue;
            }
            // (Said once: another after it is above it.)
            if is.important || now.iter().filter(|d| d.property == is.property).count() != 1 {
                return None;
            }
            match is.property.as_str() {
                "transform" => {
                    let of_text;
                    let was = match known.and_then(|known| known.transform.as_ref()) {
                        Some(list) => list,
                        None => {
                            of_text = functions(was)?.0;
                            &of_text
                        }
                    };
                    let source = drawn.transform_source.as_deref()?;
                    if source.list.as_ref() != Some(was) {
                        return None;
                    }
                    // (One in shares of its box is of the box `transform-box` names: as the one before says, both in it.)
                    let (list, value) = functions(is)?;
                    if list.iter().any(Primitive::depends_on_size) && !was.iter().any(Primitive::depends_on_size) {
                        return None;
                    }
                    change.transform = Some((list, value));
                }
                "opacity" => {
                    let (was, is) = (faded(was)?, faded(is)?);
                    if drawn.group_opacity != Some(was) {
                        return None;
                    }
                    change.opacity = Some(is);
                }
                _ => return None,
            }
        }
        // (What `make_light` draws, and `transform_source_of` keeps.)
        if let Some((list, _)) = &change.transform {
            let mut source = drawn.transform_source.as_deref()?.clone();
            source.list = Some(list.clone());
            if source.matrix()?.to_ui().is_none() {
                return None;
            }
        }
        change.declarations = Some(now);
        Some(change)
    }

    fn make_light(&mut self, change: Light) {
        let turn = self.moved_by_script.turn;
        if let Some(shown) = change.picture {
            if let Some(image) = self.tree[change.node].image.as_deref_mut() {
                image.address.clone_from(&shown.address);
            }
            self.moved_by_script.shown.insert(change.element, Shown { turn, ..shown });
        }
        if let Some(declarations) = change.declarations
            && let Some(text) = self.dom[change.element].attr("style")
        {
            let transform = change.transform.as_ref().map(|(list, _)| list.clone());
            let known = Known { text: text.to_string(), declarations, transform, turn };
            self.moved_by_script.known.insert(change.element, known);
        }
        let node = &mut self.tree[change.node];
        if let Some(opacity) = change.opacity {
            node.group_opacity = Some(opacity);
        }
        if let Some((list, _)) = &change.transform
            && let Some(source) = node.transform_source.as_deref_mut()
        {
            source.list = Some(list.clone());
            if let Some(matrix) = source.matrix() {
                node.style.transform = matrix.to_ui();
            }
        }
        // (Its computed values, kept for its children's: what a script reads of it.)
        if let Some(kept) = self.computed.get_mut(&change.element) {
            let c = std::rc::Rc::make_mut(kept);
            if let Some(opacity) = change.opacity {
                c.opacity = opacity;
            }
            if let Some((_, value)) = change.transform {
                c.with_motion(|m| m.transform = Some(value));
            }
        }
    }
}

/// A `transform`'s functions, in the plane of the page or out of it, and its value as it is computed; None for one that is
/// not of functions alone, their lengths in pixels or percentages. (What the element says of depth, `Node::depth`, is its
/// style's other values': cards a script turned in depth were each built again at each frame, three quarters of it.)
fn functions(d: &Declaration) -> Option<(Vec<Primitive>, String)> {
    let value = d.value.trim().to_ascii_lowercase();
    if value == "none" || value.contains("var(") || value.contains("url(") {
        return None;
    }
    let list = primitives(&value, &compiled_length)?;
    (!list.is_empty()).then_some((list, value))
}

/// An `opacity` under 1.
fn faded(d: &Declaration) -> Option<f64> {
    let value = d.value.trim();
    let (number, share) = value.strip_suffix('%').map_or((value, 1.0), |n| (n, 100.0));
    let opacity = (parse_double(number).filter(|o| !o.is_nan())? / share).clamp(0.0, 1.0);
    (opacity < 1.0).then_some(opacity)
}
