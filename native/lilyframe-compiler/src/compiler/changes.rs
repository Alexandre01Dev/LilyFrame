//! What a change of the page (a state, a class, a script's style) gives a property its host does not move by itself
//! (`motion::fields_of`), where a transition of the element names it (CSS Transitions 1 §3): its computed value before
//! and after, as text (`resolved.rs`), which the host moves (`between.rs`) and gives back for each moment as
//! declarations of the cascade's transitions origin (`CompiledPage::animate_declarations`).

use super::moments::{apart, is_colour, is_side_colour, longhands, Moved};
use super::Compilation;
use crate::computed::{wide, Computed};
use crate::css_parser::Declaration;
use crate::motion::{fields_of, field, TransitionSpec, FLIPS, TOLD};
use crate::html::ElementId;
use crate::node::{NodeId, Tree};
use std::borrow::Cow;
use std::rc::Rc;

/// The declarations of an element (or of its pseudo-element) that give it a property a transition may move so, lowest
/// precedence first; shared by all that match the same rules.
pub(crate) type Movable = Rc<[Rc<Declaration>]>;

/// What a page has that makes a transition move more by declarations than in the others: 1 for colours that are not of the
/// old notations, 2 for sizes between a keyword and a length; and, of an element, 4 for transitions of its own (`TRANSITS`).
pub(crate) type PageMoves = u8;

/// An element with transitions: the colours of its border's sides are then looked at one by one. (Kept for each box with a
/// border, they took 6 % of a page's compilation, and their memory.)
const TRANSITS: PageMoves = 4;

/// An element with a transition that is `allow-discrete`: any of its values may change halfway.
const FLIPPING: PageMoves = 8;

/// The most elements whose colours one change of the page moves by declarations: each of their moments styles them again.
const MOST_COLOURS: usize = 64;

/// The most changes kept for a host that does not take them.
const MOST_CHANGES: usize = 65_536;

/// One property of an element's node, or of its pseudo-element's, that a change gave another value.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub node: NodeId,
    pub property: String,
    pub before: String,
    pub after: String,
}

/// A property without its prefix, where the standard one is what it means.
fn standard(property: &str) -> &str {
    property.strip_prefix("-webkit-").filter(|p| super::between::moves(p) || *p == "mask").unwrap_or(property)
}

/// The longhands a declaration gives, of those a transition may move so among others.
fn given_by(property: &str) -> Vec<&str> {
    match property {
        "font" => vec!["font-weight", "font-style", "font-stretch"],
        "background" => vec!["background-position-x", "background-position-y", "background-size", "background-color"],
        "background-position" => vec!["background-position-x", "background-position-y"],
        _ => match taken_apart(property) {
            Some(all) => all.iter().map(|name| crate::values::logical_to_physical(name)).collect(),
            None => longhands(standard(property)),
        },
    }
}

/// `given_by`, in the writing mode of `c`: a logical property's are the physical ones it is there.
fn given_in<'a>(property: &'a str, c: &Computed) -> Vec<Cow<'a, str>> {
    match names_of(property, c) {
        Some(names) => names.iter().flat_map(|name| given_by(name)).map(|name| Cow::Owned(name.to_string())).collect(),
        None => given_by(property).into_iter().map(Cow::Borrowed).collect(),
    }
}

/// The properties a list of declarations gives, each with the one that gives it, in their order.
fn split<'a>(list: &'a Option<Movable>, c: &Computed) -> Vec<(Cow<'a, str>, &'a Rc<Declaration>)> {
    list.iter().flat_map(|list| list.iter()).flat_map(|d| given_in(&d.property, c).into_iter().map(move |name| (name, d))).collect()
}

/// The logical properties of which a transition moves something by declarations, for what a page declares to be kept (`is_movable`).
const LOGICAL: [&str; 22] = [
    "border-block", "border-inline", "border-block-start", "border-block-end", "border-inline-start", "border-inline-end", "border-block-color", "border-inline-color",
    "border-block-start-color", "border-block-end-color", "border-inline-start-color", "border-inline-end-color", "border-start-start-radius", "border-start-end-radius",
    "border-end-start-radius", "border-end-end-radius", "inline-size", "block-size", "min-inline-size", "min-block-size", "max-inline-size", "max-block-size",
];

/// The longhands of a shorthand no other place takes apart for what moves it: of `corner-shape`, of the rules in gaps, of
/// `interest-delay`; and a corner's shape by its logical name.
fn taken_apart(property: &str) -> Option<&'static [&'static str]> {
    // (Asked of every declaration: few begin so.)
    if !matches!(property.as_bytes().first(), Some(b'c' | b'r' | b'i')) {
        return None;
    }
    let apart = property.starts_with("corner-") || property.starts_with("rule") || property.starts_with("row-rule") || property.starts_with("column-rule-") || property == "interest-delay";
    if !apart {
        return None;
    }
    super::written::longhands(property).or_else(|| match property {
        "corner-start-start-shape" => Some(&["corner-top-left-shape"]),
        "corner-start-end-shape" => Some(&["corner-top-right-shape"]),
        "corner-end-start-shape" => Some(&["corner-bottom-left-shape"]),
        "corner-end-end-shape" => Some(&["corner-bottom-right-shape"]),
        _ => None,
    })
}

/// Those shorthands (`taken_apart`), but some of as many letters.
const TAKEN_APART: [&str; 32] = [
    "corner-shape", "corner-top-shape", "corner-right-shape", "corner-bottom-shape", "corner-left-shape", "corner-block-start-shape", "corner-block-end-shape",
    "corner-inline-start-shape", "corner-inline-end-shape", "corner-start-start-shape", "corner-start-end-shape", "corner-end-start-shape", "corner-end-end-shape",
    "rule", "rule-width", "rule-color", "rule-inset", "rule-inset-cap", "rule-inset-junction", "rule-inset-start", "rule-inset-end", "row-rule", "row-rule-inset",
    "row-rule-inset-cap", "row-rule-inset-junction", "row-rule-inset-start", "row-rule-inset-end", "column-rule-inset", "column-rule-inset-cap",
    "column-rule-inset-junction", "column-rule-inset-start", "column-rule-inset-end",
];

/// Whether a transition of a longhand goes by the declarations of the moment: it has values between two, and the host
/// has no field to move it by (nor its own transition of it: a grid's tracks).
fn goes_by_declarations(name: &str, page: PageMoves) -> bool {
    if matches!(name, "color" | "background-color") {
        return page & 1 != 0;
    }
    if super::between::is_sizing(name) {
        return page & 2 != 0;
    }
    if is_side_colour(name) || name == "outline-color" {
        return page & TRANSITS != 0;
    }
    super::between::moves(name)
        // (An animation's keyframes have depths between them, a transition none: Edge 159.)
        && name != "math-depth"
        && (fields_of(name) == field::NONE || super::moments::is_corner(name) || super::moments::is_told(name))
        && !matches!(name, "grid-template-columns" | "grid-template-rows" | "display" | "content-visibility")
}

/// Whether a declaration gives such a longhand (`Sheets::movable`). A background of one colour gives none to see.
pub(crate) fn is_movable(d: &Declaration, page: PageMoves) -> bool {
    if page & FLIPPING != 0 {
        return true;
    }
    // (Asked of every declaration of a page's rules, and few give one: their names' first letters and lengths first.)
    static NAMES: std::sync::LazyLock<[u32; 26]> = std::sync::LazyLock::new(|| {
        let mut names = [0; 26];
        for name in super::between::moving_names().chain(super::moments::SHORTHANDS.iter().copied()).chain(TAKEN_APART).chain(LOGICAL).chain(["font", "interest-delay"]) {
            if LOGICAL.contains(&name) || given_by(name).iter().any(|name| goes_by_declarations(name, 7)) {
                names[usize::from(name.as_bytes()[0] - b'a')] |= 1 << name.len().min(31);
            }
        }
        names
    });
    let name = d.property.strip_prefix("-webkit-").unwrap_or(&d.property);
    let first = name.as_bytes().first().map_or(26, |b| usize::from(b.wrapping_sub(b'a')));
    if NAMES.get(first).is_none_or(|lengths| lengths & 1 << name.len().min(31) == 0) || page & 1 == 0 && name == "background" && !d.value.contains('(') {
        return false;
    }
    // (Those most boxes have, told by the page alone.)
    match name {
        "color" | "background-color" | "width" | "height" | "min-width" | "min-height" | "max-width" | "max-height" => return goes_by_declarations(name, page),
        "border" | "border-color" | "border-top" | "border-right" | "border-bottom" | "border-left" if page & TRANSITS == 0 => return false,
        _ => {}
    }
    // (A logical one: what it is depends on its element.)
    if LOGICAL.contains(&&*d.property) {
        return page & if d.property.contains("size") { 2 } else { TRANSITS } != 0 || d.property.ends_with("-radius") || d.value.contains("calc-size(");
    }
    given_by(&d.property).iter().any(|name| goes_by_declarations(name, page))
}

/// Whether a style or a sheet has a transition that flips what has nothing between its values.
pub(crate) fn brings_flips(css: &str) -> bool {
    css.contains("allow-discrete")
}

/// Those of some declarations a transition may move by the moment's; None without any.
pub(crate) fn movable<'a>(declarations: impl Iterator<Item = &'a Rc<Declaration>> + Clone, page: PageMoves) -> Option<Movable> {
    let transition = |d: &&Rc<Declaration>| d.property.starts_with("transition") || d.property.starts_with("-webkit-transition");
    let mut page = if declarations.clone().any(|d| transition(&d)) { page | TRANSITS } else { page };
    if page & TRANSITS != 0 && declarations.clone().filter(transition).any(|d| d.value.contains("allow-discrete") || super::apply::has_substitution(&d.value)) {
        page |= FLIPPING;
    }
    let found: Vec<Rc<Declaration>> = declarations.filter(|d| is_movable(d, page)).cloned().collect();
    (!found.is_empty()).then(|| found.into())
}

/// Whether a transition is of this longhand: its own, its shorthand's or every property's.
pub fn covers(spec: &TransitionSpec, name: &str) -> bool {
    let property = standard(&spec.property);
    // (A border's thickness goes with its line: `HOLDS`; of a logical side, whichever it is there.)
    let thickness = || name.starts_with("border-") && name.ends_with("-width") && property.starts_with("border") && {
        let held = |whole: &str| HOLDS.iter().filter(|(of, _)| *of == whole).any(|(_, held)| held.split(' ').any(|one| one == name));
        held(property) || (property.contains("-block") || property.contains("-inline")) && !property.ends_with("-color") && !property.ends_with("-style")
    };
    spec.covers(name) || property == name || given_by(&spec.property).contains(&name) || thickness()
}

/// Whether a declared value computes otherwise with what surrounds it: another font, custom property. (`currentcolor`
/// stays one: no transition of `fill: currentcolor` starts with one of its colour, Chromium 152.)
fn is_relative(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    super::apply::has_substitution(value)
        || ["em", "ex", "ch", "ic", "lh", "cap"].iter().any(|unit| {
            lower.match_indices(unit).any(|(at, _)| at > 0 && lower.as_bytes()[at - 1].is_ascii_digit())
        })
        || matches!(lower.as_str(), "inherit" | "unset" | "bolder" | "lighter")
}

/// The inherited properties a transition moves so that two styles have otherwise.
fn inherited_otherwise<'a>(a: &'a Computed, b: &'a Computed) -> Vec<&'a str> {
    let mut found: Vec<&str> = Vec::new();
    if !Rc::ptr_eq(&a.text_other, &b.text_other) {
        for name in a.text_other.keys().chain(b.text_other.keys()) {
            if a.text_other.get(name) != b.text_other.get(name) && goes_by_declarations(name, 0) && !found.contains(&&**name) {
                found.push(name);
            }
        }
    }
    for (name, same) in [
        ("font-weight", a.font_weight == b.font_weight),
        ("text-shadow", a.text_shadows == b.text_shadows),
        ("border-spacing", (a.border_spacing_x, a.border_spacing_y) == (b.border_spacing_x, b.border_spacing_y)),
        ("caret-color", a.caret_color == b.caret_color),
        ("color", a.color == b.color || (a.wide | b.wide) & wide::TEXT == 0),
    ] {
        if !same {
            found.push(name);
        }
    }
    found
}

/// An element's transitions.
fn specs_of(m: &crate::computed::ComputedMotion, c: &Computed) -> Option<Vec<TransitionSpec>> {
    let specs = TransitionSpec::of(m.transition_properties.as_deref(), m.transition_durations.as_deref(), m.transition_easings.as_deref(), m.transition_delays.as_deref());
    specs.map(|specs| by_what_moves(specs, c))
}

/// Transitions by the names of what they move, in the writing mode of `c`: one of a logical property, or of a shorthand that no
/// other place takes apart, as one of each it is of (CSS Transitions 1 §2.1).
pub(super) fn by_what_moves(specs: Vec<TransitionSpec>, c: &Computed) -> Vec<TransitionSpec> {
    if specs.iter().all(|spec| names_of(&spec.property, c).is_none()) {
        return specs;
    }
    let each = |spec: TransitionSpec| match names_of(&spec.property, c) {
        Some(names) => names.into_iter().map(|property| TransitionSpec { property, ..spec.clone() }).collect(),
        None => vec![spec],
    };
    specs.into_iter().flat_map(each).collect()
}

/// What a transition of `property` is of, where that is said by other names than its own.
fn names_of(property: &str, c: &Computed) -> Option<Vec<String>> {
    let named = crate::old_names::standard(property).unwrap_or(property);
    let physical = |name: &str| crate::values::logical_to_physical_in(name, &c.writing_mode, &c.direction);
    // (Most names have none of these.)
    let of_others = || matches!(named, "position-try" | "scroll-timeline" | "view-timeline" | "marker" | "text-box" | "white-space").then(|| super::written::longhands(named)).flatten();
    if let Some(all) = taken_apart(named).or_else(of_others) {
        return Some(all.iter().map(|name| physical(name)).collect());
    }
    if !(named.contains("-inline") || named.contains("-block") || named.contains("inline-size") || named.contains("block-size") || named.contains("-start-") || named.contains("-end-")) || named.starts_with("--") {
        return (named != property).then(|| vec![named.to_string()]);
    }
    let one = physical(named);
    if one != named {
        return Some(vec![one]);
    }
    // (Of two sides: `margin-inline`, `border-block-color`, `inset-block`.)
    let (at, axis) = ["-inline", "-block"].iter().find_map(|axis| named.find(axis).map(|at| (at, *axis)))?;
    let (before, after) = (&named[..at], &named[at + axis.len()..]);
    if !(after.is_empty() || matches!(after, "-width" | "-style" | "-color")) {
        return None;
    }
    let sides: Vec<String> = ["-start", "-end"].iter().map(|end| physical(&format!("{before}{axis}{end}{after}"))).collect();
    sides.iter().all(|side| !side.contains(axis)).then_some(sides)
}

/// Whether one of an element's transitions is of `display`, `allow-discrete` and longer than nothing.
fn transitions_display(m: &crate::computed::ComputedMotion) -> bool {
    let Some(discrete) = m.transition_discrete.as_ref().filter(|d| d.contains(&true)) else { return false };
    let all = ["all".to_string()];
    let properties = m.transition_properties.as_deref().unwrap_or(&all);
    let Some(at) = properties.iter().rposition(|p| p == "display" || p == "all") else { return false };
    let time = |list: &Option<Vec<String>>| list.as_ref().filter(|l| !l.is_empty()).and_then(|l| crate::motion::time(&l[at % l.len()])).unwrap_or(0.0);
    discrete[at % discrete.len()] && time(&m.transition_durations).max(0.0) + time(&m.transition_delays) > 0.0
}

/// What shorthands hold beside those `given_by` splits, and the logical names of two sides.
const HOLDS: &[(&str, &str)] = &[
    ("background", "background-image background-repeat background-attachment background-origin background-clip"),
    ("border", "border-top-width border-right-width border-bottom-width border-left-width border-image-source border-image-slice border-image-width border-image-outset border-image-repeat"),
    ("border-top", "border-top-width"),
    ("border-right", "border-right-width"),
    ("border-bottom", "border-bottom-width"),
    ("border-left", "border-left-width"),
    ("border-width", "border-top-width border-right-width border-bottom-width border-left-width"),
    ("border-block", "border-block-start-width border-block-start-style border-block-start-color border-block-end-width border-block-end-style border-block-end-color"),
    ("border-inline", "border-inline-start-width border-inline-start-style border-inline-start-color border-inline-end-width border-inline-end-style border-inline-end-color"),
    ("border-block-start", "border-block-start-width border-block-start-style border-block-start-color"),
    ("border-block-end", "border-block-end-width border-block-end-style border-block-end-color"),
    ("border-inline-start", "border-inline-start-width border-inline-start-style border-inline-start-color"),
    ("border-inline-end", "border-inline-end-width border-inline-end-style border-inline-end-color"),
    ("margin", "margin-top margin-right margin-bottom margin-left"),
    ("padding", "padding-top padding-right padding-bottom padding-left"),
    ("inset", "top right bottom left"),
    ("gap", "row-gap column-gap"),
    ("grid-gap", "row-gap column-gap"),
    ("grid", "grid-template-rows grid-template-columns grid-template-areas grid-auto-rows grid-auto-columns grid-auto-flow"),
    ("columns", "column-height"),
    ("container", "container-name container-type"),
    ("contain-intrinsic-size", "contain-intrinsic-width contain-intrinsic-height"),
    ("font", "font-family font-size font-size-adjust font-kerning font-variant-ligatures font-variant-caps font-variant-alternates font-variant-numeric font-variant-east-asian font-variant-position font-variant-emoji font-feature-settings font-variation-settings font-language-override font-optical-sizing line-height"),
    ("font-variant", "font-variant-ligatures font-variant-caps font-variant-alternates font-variant-numeric font-variant-east-asian font-variant-position font-variant-emoji"),
    ("font-synthesis", "font-synthesis-weight font-synthesis-style font-synthesis-small-caps"),
    ("mask", "mask-mode"),
    ("position-try", "position-try-order position-try-fallbacks"),
    ("text-box", "text-box-trim text-box-edge"),
    ("text-spacing", "text-autospace text-spacing-trim"),
    ("white-space", "white-space-collapse text-wrap-mode"),
    ("corner-shape", "corner-top-left-shape corner-top-right-shape corner-bottom-right-shape corner-bottom-left-shape"),
    ("-webkit-text-stroke", "-webkit-text-stroke-width -webkit-text-stroke-color"),
    ("-webkit-mask-box-image", "-webkit-mask-box-image-source -webkit-mask-box-image-slice -webkit-mask-box-image-width -webkit-mask-box-image-outset -webkit-mask-box-image-repeat"),
];

/// Whether a transition of `property` is of the longhand `name`, in the writing mode of `c`.
fn is_of(property: &str, name: &str, c: &Computed) -> bool {
    // (An old name that is a property of its own, which none has: its transition moves nothing, Edge 159.)
    if property == "-webkit-box-decoration-break" {
        return false;
    }
    if property == "all" || standard(property) == name || given_by(property).contains(&name) {
        return true;
    }
    let is = |one: &str| one == name || crate::values::logical_to_physical_in(one, &c.writing_mode, &c.direction) == name;
    let sides = || {
        // (`margin-inline`, `border-block-style`, `inset-block`.)
        let (at, axis) = ["-inline", "-block"].iter().find_map(|axis| property.find(axis).map(|at| (at, *axis)))?;
        let (before, after) = (&property[..at], &property[at + axis.len()..]);
        (after.is_empty() || matches!(after, "-width" | "-style" | "-color")).then(|| ["-start", "-end"].iter().any(|end| is(&format!("{before}{axis}{end}{after}"))))
    };
    let gap = |list: &str| property.strip_prefix("rule").is_some_and(|rest| ["column-rule", "row-rule"].iter().any(|axis| name == format!("{axis}{rest}{list}")));
    let of_rule = property.contains("rule") && {
        let held = |own: &str| name.strip_prefix(own).is_some_and(|rest| match rest {
            _ if property.contains("inset") => rest.starts_with('-'),
            "-width" | "-style" | "-color" => property == own || property == "rule",
            _ => false,
        });
        gap("") || held(property) || property.strip_prefix("rule").is_some_and(|rest| held(&format!("column-rule{rest}")) || held(&format!("row-rule{rest}")))
    };
    is(property) || HOLDS.iter().filter(|(whole, _)| *whole == property).any(|(_, held)| held.split(' ').any(is)) || sides() == Some(true) || of_rule
}

/// The properties no transition is of (each says so where it is defined: Edge 159).
fn stays(name: &str) -> bool {
    ["animation", "transition", "scroll-timeline", "view-timeline", "timeline-", "container", "trigger-", "counter-", "-webkit-box-"].iter().any(|start| name.starts_with(start))
        || matches!(
            name,
            "direction" | "writing-mode" | "unicode-bidi" | "text-orientation" | "text-combine-upright" | "will-change" | "contain" | "interpolate-size"
                | "-webkit-locale" | "-webkit-text-decorations-in-effect" | "-webkit-ruby-position" | "-webkit-tap-highlight-color" | "-webkit-text-security"
                | "-webkit-user-drag" | "-webkit-user-modify"
        )
}

/// What the transitions of an element an inline svg draws move, beside its geometry.
const MOVED_IN_SVG: [&str; 11] = [
    "fill", "stroke", "stop-color", "opacity", "fill-opacity", "stroke-opacity", "stop-opacity", "stroke-width", "stroke-dashoffset", "stroke-dasharray", "stroke-miterlimit",
];

/// A `text-decoration-inset` as what is between it and another is found from: `auto` is a twentieth of the text's size (Edge 159).
fn inset_of_text(value: String, c: &Computed) -> String {
    if value == "auto" { format!("{}px", crate::motion::css_number(c.font_size / 20.0 / f64::from(c.zoom))) } else { value }
}

/// Two values Edge 159 takes for one another as it looks for what changed: it compares the numbers they are kept as.
fn taken_alike(name: &str, a: &str, b: &str) -> bool {
    let pair = |x: &str, y: &str| a == x && b == y || a == y && b == x;
    match name {
        "column-count" => pair("auto", "1"),
        "column-width" | "column-height" => pair("auto", "0px"),
        "background-size" | "mask-size" => pair("auto", "contain") || pair("auto auto", "contain"),
        "baseline-shift" => pair("baseline", "sub") || pair("0px", "sub"),
        _ => false,
    }
}

thread_local! {
    /// The names a style is told by (`resolved_table`), and those of them each property is of: found once, in a page's usual
    /// writing mode.
    static TOLD_NAMES: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
    static TOLD_OF: std::cell::RefCell<std::collections::HashMap<String, Rc<[&'static str]>>> = std::cell::RefCell::default();
}

/// The told names a property gives, in the writing mode of `c`.
fn told_of(property: &str, c: &Computed) -> Rc<[&'static str]> {
    let usual = c.writing_mode == "horizontal-tb" && c.direction == "ltr";
    if usual && let Some(known) = TOLD_OF.with(|of| of.borrow().get(property).cloned()) {
        return known;
    }
    let mut names: Vec<String> = names_of(property, c).unwrap_or_default();
    names.push(property.to_string());
    let of_one = |name: &str| names.iter().any(|of| is_of(of, name, c));
    // (A shorthand told with the longhands that say it: `white-space`.)
    let found: Rc<[&'static str]> = TOLD_NAMES
        .with(|all| all.borrow().iter().copied().filter(|name| of_one(name) || super::written::longhands(name).is_some_and(|all| all.iter().any(|one| of_one(one)))).collect());
    if usual {
        TOLD_OF.with(|of| of.borrow_mut().insert(property.to_string(), found.clone()));
    }
    found
}

/// Whether two declared values have values between them whatever they compute to: two colours, two numbers of one unit. None for
/// what is not declared, where the value it has then is known to be one too: a colour's, an opacity's.
fn moves_on(name: &str, was: Option<&str>, now: Option<&str>) -> bool {
    let unit = |value: &str| {
        let number = |c: char| c.is_ascii_digit() || matches!(c, '-' | '.');
        let unit = value.trim_start_matches(number);
        (value.starts_with(number) && unit.len() <= 4 && unit.bytes().all(|b| b.is_ascii_alphabetic() || b == b'%')).then(|| unit.to_string())
    };
    if is_colour(name) || name == "outline-color" {
        // (`auto`, a CSS-wide keyword and `currentcolor` are asked of.)
        let colour = |value: &str| {
            let word = value.starts_with(|c: char| c.is_ascii_alphabetic()) && !value.contains('(');
            value.starts_with('#') || value.starts_with("rgb") || word && super::paint::try_color(value).is_some_and(|c| c.is_some())
        };
        return [was, now].into_iter().flatten().all(colour);
    }
    let moves = |was: &str, now: &str| unit(was).is_some_and(|a| unit(now) == Some(a));
    match (was, now) {
        (Some(was), Some(now)) => fields_of(name) != field::NONE && !super::moments::is_told(name) && moves(was, now),
        (Some(one), None) | (None, Some(one)) => name == "opacity" && moves(one, "1"),
        _ => false,
    }
}

impl Compilation {
    /// The names whose values a change of an element's own declarations may have changed, of those a transition that flips is of
    /// (`covered`); None for all of them.
    fn told_otherwise<'d>(&self, (was, now): (&'d Movable, &'d Movable), (before, parent_before): (&Computed, &Computed), (c, parent): (&Computed, &Computed), covered: impl Fn(&str) -> bool) -> Option<Vec<&'static str>> {
        let turned = (before.writing_mode != c.writing_mode) || (before.direction != c.direction) || before.zoom != c.zoom;
        if turned || !std::ptr::eq(parent_before, parent) && parent_before != parent || TOLD_NAMES.with(|all| all.borrow().is_empty()) {
            return None;
        }
        let same = |a: &Rc<Declaration>, b: &Rc<Declaration>| Rc::ptr_eq(a, b) || a.property == b.property && a.value == b.value && a.important == b.important;
        // (Written the same as far as they go from each end: a rule more, or one in place of another.)
        let start = was.iter().zip(now.iter()).take_while(|(a, b)| same(a, b)).count();
        let end = was[start..].iter().rev().zip(now[start..].iter().rev()).take_while(|(a, b)| same(a, b)).count();
        let every = (was, now);
        let (was, now) = (&was[start..was.len() - end], &now[start..now.len() - end]);
        let mut names: Vec<&'static str> = Vec::new();
        let mut custom = false;
        let mut add = |property: &str, but: &dyn Fn(&str) -> bool| {
            for &name in told_of(property, c).iter() {
                if !names.contains(&name) && !stays(name) && !but(name) && covered(name) {
                    names.push(name);
                }
            }
        };
        for d in was.iter().chain(now) {
            if d.property == "all" || matches!(d.property.as_str(), "appearance" | "-webkit-appearance") {
                return None;
            }
            custom |= d.property.starts_with("--");
            // (What it said before and what it says now, no shorthand after them saying it otherwise, and nothing to ask of them.)
            let last = |list: &'d Movable| -> Option<Option<&'d str>> {
                let Some(at) = list.iter().rposition(|o| o.property == d.property) else { return Some(None) };
                let hidden = list[at + 1..].iter().any(|o| o.property != d.property && told_of(&o.property, c).iter().any(|name| **name == *d.property));
                (!hidden).then(|| Some(&*list[at].value))
            };
            let said = last(every.0).zip(last(every.1));
            add(&d.property, &|name| *name == *d.property && said.is_some_and(|(before, after)| moves_on(name, before, after)));
            // What is told by others: a box's kind by its place, a scroll by the other axis, a thickness by its line.
            match d.property.as_str() {
                "position" | "float" => add("display", &|_| false),
                "overflow" | "overflow-x" | "overflow-y" => add("overflow", &|_| false),
                "outline-style" => add("outline-width", &|_| false),
                p if p.starts_with("border") && p.ends_with("-style") => add("border-width", &|_| false),
                p if p.contains("rule") && p.ends_with("-style") => add("column-rule-width", &|_| false),
                _ => {}
            }
        }
        // What computes with something that changed: a length of the font, a `var()`.
        let font = before.font_size != c.font_size || before.font_family != c.font_family || before.font_weight != c.font_weight;
        if custom || font {
            for d in every.1.iter().filter(|d| is_relative(&d.value)) {
                add(&d.property, &|_| false);
            }
        }
        Some(names)
    }

    /// The values of an element a change of the page gave it, `was` and `now` all it declared before and declares, that have
    /// nothing between them and whose transition is `allow-discrete` (CSS Transitions 2 §3): the first is shown until
    /// halfway. (One from or to `display: none` is held where the box is: `hold_display`.)
    fn flipped(&mut self, of: Moved, was: Option<&Movable>, now: Option<&Movable>, (before, parent_before): (&Computed, &Computed), (c, parent): (&Computed, &Computed), m: &crate::computed::ComputedMotion) {
        let Some(discrete) = m.transition_discrete.as_ref().filter(|d| d.contains(&true)) else { return };
        let all = ["all".to_string()];
        let properties = m.transition_properties.as_deref().unwrap_or(&all);
        let time = |list: &Option<Vec<String>>, at: usize| list.as_ref().filter(|l| !l.is_empty()).and_then(|l| crate::motion::time(&l[at % l.len()])).unwrap_or(0.0);
        let runs = |at: usize| discrete[at % discrete.len()] && time(&m.transition_durations, at).max(0.0) + time(&m.transition_delays, at) > 0.0;
        if !(0..properties.len()).any(|at| runs(at) && !stays(crate::old_names::standard(&properties[at]).unwrap_or(&properties[at]))) {
            return;
        }
        // (By the names of what they are of, each with its place among them.)
        let named: Vec<(String, usize)> = properties.iter().enumerate().filter(|(_, p)| *p != "-webkit-box-decoration-break").flat_map(|(at, p)| names_of(p, c).unwrap_or_else(|| vec![p.clone()]).into_iter().map(move |p| (p, at))).collect();
        let covering = |name: &str| named.iter().rposition(|(p, _)| is_of(p, name, c)).filter(|&k| runs(named[k].1));
        let empty: Movable = Rc::from([]);
        let (was, now) = (was.unwrap_or(&empty), now.unwrap_or(&empty));
        if Rc::ptr_eq(was, now) || was.iter().map(|d| (&d.property, &d.value)).eq(now.iter().map(|d| (&d.property, &d.value))) {
            return;
        }
        let tag = self.dom[of.0].tag.clone();
        let animated = super::build::Animated { element: of.0, pseudo: [None, Some("before"), Some("after")][usize::from(of.1)], tag: &tag };
        let moving = self.moving_over.remove(&of);
        let still = moving.is_some().then(|| self.computed_unmoved(&animated, c, parent, Some(of.0) == self.root_element));
        let after = still.as_ref().unwrap_or(c);
        let mut names = self.told_otherwise((was, now), (before, parent_before), (after, parent), |name| covering(name).is_some());
        if let Some(names) = &mut names {
            for d in moving.iter().flatten() {
                let told = told_of(&d.property, after);
                names.extend(told.iter().copied().filter(|name| *name == d.property));
            }
            // (In the order they are told in, all of them.)
            *names = TOLD_NAMES.with(|all| all.borrow().iter().copied().filter(|name| names.contains(name)).collect());
            if names.is_empty() {
                if let Some(moving) = moving {
                    self.moving_over.insert(of, moving);
                }
                return;
            }
            // (Past so many, the whole costs less.)
            const MOST: usize = 24;
            if names.len() > MOST {
                names.clear();
            }
        }
        let names = names.filter(|names| !names.is_empty());
        let mut now_told = self.told_as(&animated, after, parent, names.as_deref());
        self.listed = Some((of, was.clone()));
        let mut was_told = self.told_as(&animated, before, parent_before, names.as_deref());
        self.listed = None;
        if names.is_none() {
            TOLD_NAMES.with(|all| {
                if all.borrow().is_empty() {
                    *all.borrow_mut() = now_told.iter().map(|(name, _)| *name).collect();
                }
            });
        }
        super::resolved::write_last(&mut now_told);
        super::resolved::write_last(&mut was_told);
        let axes = ["overflow-x", "overflow-y"].map(|axis| now_told.iter().find(|(name, _)| *name == axis).map(|(_, value)| value.clone()).unwrap_or_default());
        // (A border's thickness is what it is without a line too, though it is told as none: it moves with one that comes.)
        let sides = |c: &Computed| {
            let none = |style: &str| matches!(style, "none" | "hidden");
            [(c.border_top, none(&c.border_style_top)), (c.border_right, none(&c.border_style_right)), (c.border_bottom, none(&c.border_style_bottom)), (c.border_left, none(&c.border_style_left))]
                .map(|(width, none)| (super::build::line_width(width) / f64::from(c.zoom), none))
        };
        let unlined = |name: &str| -> Option<[String; 2]> {
            let at = ["border-top-width", "border-right-width", "border-bottom-width", "border-left-width"].iter().position(|side| *side == name)?;
            let ((from, a), (to, b)) = (sides(before)[at], sides(after)[at]);
            (a || b).then(|| [from, to].map(|width| format!("{}px", crate::motion::css_number(width))))
        };
        for (name, now_shown) in now_told {
            let Some(spec) = covering(name) else { continue };
            if let Some([from, to]) = unlined(name) {
                if from != to {
                    self.changes.push((of, name.to_string(), from, to));
                }
                continue;
            }
            if stays(name) || self.changes.len() >= MOST_CHANGES {
                continue;
            }
            let given = moving.as_ref().and_then(|list| list.iter().find(|d| d.property == name));
            let auto = |c: &Computed| match name {
                "caret-color" => c.caret_color.is_none(),
                "min-width" => c.style.min_width.unit == crate::ui::UiLengthUnit::Auto,
                "min-height" => c.style.min_height.unit == crate::ui::UiLengthUnit::Auto,
                _ => false,
            };
            let autos = [auto(before), auto(after)];
            if autos == [true; 2] {
                continue;
            }
            let Some(mut was_shown) = given.map(|d| d.value.clone()).or_else(|| was_told.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone())) else { continue };
            if (was_shown == now_shown && autos == [false; 2] || taken_alike(name, &was_shown, &now_shown)) && given.is_none() {
                continue;
            }
            let mut now_shown = now_shown;
            match name {
                // (The other axis scrolls already: this one does too.)
                "overflow-x" | "overflow-y" => {
                    let (other, scrolls) = if name == "overflow-x" { ("overflow-y", &axes[1]) } else { ("overflow-x", &axes[0]) };
                    if was_shown == "visible" && covering(other).is_none() && !matches!(scrolls.as_str(), "visible" | "clip") {
                        was_shown = "auto".into();
                    }
                }
                // (A box alone shapes nothing meanwhile, Edge 159.)
                "shape-outside" => {
                    for value in [&mut was_shown, &mut now_shown] {
                        if !value.contains('(') {
                            *value = "none".into();
                        }
                    }
                }
                "text-decoration-inset" => (was_shown, now_shown) = (inset_of_text(was_shown, before), inset_of_text(now_shown, after)),
                "display" if was_shown == "none" || now_shown == "none" => continue,
                _ => {}
            }
            // (What has values between: it moves as it does without.)
            let fields = fields_of(name);
            let between = match name {
                "visibility" => was_shown == "visible" || now_shown == "visible",
                "box-shadow" => super::between::shadows_alike(&was_shown, &now_shown),
                _ if super::between::is_sizing(name) && [&was_shown, &now_shown].iter().any(|v| super::between::keyword_size(v).is_some()) => {
                    self.told(of.0, animated.pseudo, "interpolate-size", true, after).as_deref() == Some("allow-keywords")
                        && super::between::between(name, &was_shown, &now_shown, 0.5).is_some()
                }
                _ if autos != [false; 2] || name == "math-depth" => false,
                _ if fields & (field::TRANSFORM | field::OPACITY) != 0 && !super::moments::is_told(name) => true,
                _ => super::between::alike(name, &was_shown, &now_shown),
            };
            if between && name != "content-visibility" {
                continue;
            }
            let property = if between { name.to_string() } else { format!("{FLIPS}{name}{FLIPS}{}", named[spec].0) };
            self.changes.push((of, property, was_shown, now_shown));
        }
        if let Some(moving) = moving {
            self.moving_over.insert(of, moving);
        }
    }

    /// An element's values as they are told, or those of some names.
    fn told_as(&mut self, of: &super::build::Animated, c: &Computed, parent: &Computed, names: Option<&[&'static str]>) -> Vec<(&'static str, String)> {
        match names {
            Some(names) => names.iter().flat_map(|name| self.resolved_table(of.element, of.pseudo, c, parent, None, Some(name))).collect(),
            None => self.resolved_table(of.element, of.pseudo, c, parent, None, None),
        }
    }

    /// What the page has that its transitions move by declarations (`PageMoves`).
    pub(super) fn page_moves(&self) -> PageMoves {
        PageMoves::from(self.wide_page) | PageMoves::from(self.sizes_page) << 1 | if self.flips_page { FLIPPING } else { 0 }
    }

    /// The elements whose `style` a script gave its first colour of the new notations, or its first transition that flips: all
    /// they declared before is kept, which a page without any did not ask, for their transitions to start from.
    pub(super) fn note_styles_before(&mut self, changes: &super::DomChanges) {
        if !self.options.states || !self.holds_visibility {
            return;
        }
        for (&element, previous) in &changes.previous {
            let Some((_, before)) = previous.iter().find(|(name, _)| name == "style") else { continue };
            let Some(now) = self.dom[element].attr("style") else { continue };
            let first = |has: fn(&str) -> bool| has(now) && !before.as_deref().is_some_and(has);
            let brings = first(brings_flips) || first(crate::css_color::is_wide);
            if !brings || !self.node_of.contains_key(&element) || self.dom[element].is_foreign() && before.is_none() {
                continue;
            }
            let (own, _) = self.cascade.cascade_shared(&self.dom, element, before.as_deref());
            let all: Movable = own.iter().map(|d| d.declaration.clone()).collect();
            self.movable_of.insert((element, 0), all);
        }
    }

    /// An element that a change hides (`display: none`) where a transition of `display` is `allow-discrete` (CSS Transitions
    /// 2 §3.1, CSS Display 4 §2.9): shown as it was until its host says the transition is over, the change told (`take_changes`).
    /// One shown again meanwhile is told so too.
    pub(super) fn hold_display(&mut self, element: ElementId, tag: &str, c: &mut Computed, parent: &Computed) {
        let of = (element, 0);
        if self.momentary {
            return;
        }
        if !c.motion.as_deref().is_some_and(transitions_display) {
            self.displayed.remove(&element);
            return;
        }
        let held = self.moving_over.get(&of).is_some_and(|list| list.iter().any(|d| d.property == "display"));
        let now = if held {
            let animated = super::build::Animated { element, pseudo: None, tag };
            self.computed_unmoved(&animated, c, parent, Some(element) == self.root_element).display
        } else {
            c.display.clone()
        };
        let before = self.displayed.insert(element, now.clone());
        let Some(before) = before.filter(|before| *before != now && self.pass.is_some() && self.holds_visibility && self.changes.len() < MOST_CHANGES) else { return };
        if now == "none" {
            self.changes.push((of, "display".into(), before.to_string(), "none".into()));
            self.moving_over.entry(of).or_default().push(Declaration { property: "display".into(), value: before.to_string(), important: false });
            c.display = before;
        } else if held {
            self.changes.push((of, "display".into(), "none".into(), now.to_string()));
        }
    }

    /// The registered custom properties a transition of an element moves (CSS Properties and Values API 1 §6.2) that a
    /// change gave another value: those its transitions name, and with `all` those it declares.
    fn registered_changed(&mut self, of: Moved, shown: bool, c: &Computed, parent: &Computed, moves: Option<&crate::computed::ComputedMotion>) {
        if self.momentary {
            return;
        }
        let Some(specs) = moves.and_then(|m| specs_of(m, c)).filter(|specs| specs.iter().any(|s| s.property == "all" || s.property.starts_with("--"))) else {
            self.registered_was.remove(&of);
            return;
        };
        let runs = self.moving_over.get(&of).is_some_and(|list| list.iter().any(|d| d.property.starts_with("--")));
        let tag = self.dom[of.0].tag.clone();
        let animated = super::build::Animated { element: of.0, pseudo: [None, Some("before"), Some("after")][usize::from(of.1)], tag: &tag };
        let still = runs.then(|| self.computed_unmoved(&animated, c, parent, Some(of.0) == self.root_element));
        let c = still.as_ref().unwrap_or(c);
        let own = if specs.iter().any(|s| s.property == "all") && !Rc::ptr_eq(&c.custom, &parent.custom) { c.custom.declared().map(|n| n.to_string()).collect() } else { Vec::new() };
        let was = self.registered_was.remove(&of);
        let named = specs.iter().map(|s| s.property.clone()).filter(|p| p.starts_with("--"));
        let mut now: Vec<(String, String)> = Vec::new();
        for name in named.chain(own).chain(was.iter().flatten().map(|(name, _)| name.clone())) {
            if now.iter().any(|(n, _)| *n == name) {
                continue;
            }
            let Some(r) = self.cascade.registered.get(&name).filter(|r| r.syntax.0.is_some()) else { continue };
            let value = c.custom.get(&name).map(str::to_string).or_else(|| r.initial.clone());
            now.extend(value.map(|value| (name, value.trim().to_string())));
        }
        if let Some(was) = &was
            && shown
            && self.pass.is_some()
            && self.holds_visibility
            && !self.placed_anew.contains(&of.0)
        {
            for (name, after) in &now {
                let Some(r) = self.cascade.registered.get(name).cloned() else { continue };
                let before = was.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()).or_else(|| {
                    let above = r.inherits.then(|| parent.custom.get(name).map(str::to_string)).flatten();
                    above.or_else(|| r.initial.clone())
                });
                let Some(before) = before.filter(|before| before != after && self.changes.len() < MOST_CHANGES) else { continue };
                let property = if self.draws_custom(&animated, name, r.inherits) { name.clone() } else { format!("{TOLD}{name}") };
                let [before, after] = [&before, after].map(|value| crate::registered::moving(&r.syntax, value));
                self.changes.push((of, property, before, after));
            }
        }
        self.registered_was.insert(of, now);
    }

    /// Whether something drawn reads a custom property of an element: its own declarations, or what is under it.
    fn draws_custom(&mut self, of: &super::build::Animated, name: &str, inherits: bool) -> bool {
        let reads = |list: &[Declaration]| list.iter().any(|d| d.value.contains(name));
        let own = match of.pseudo {
            // (Looked for here, at a change: kept for each element, no two with such a transition would share their values.)
            None => self.declared_list(of.element, None).iter().any(|d| !d.property.starts_with("--") && super::apply::has_substitution(&d.value) && d.value.contains(name)),
            Some(which) => reads(&self.pseudo_dependents(of.element, which).0),
        };
        let holds = || of.pseudo.is_none() && (self.dom.elements(of.element).next().is_some() || self.pseudo_of.get(&of.element).is_some_and(|p| p.iter().next().is_some()));
        own || inherits && holds() && self.cascade.times_read(name) > 0
    }

    /// An element's values computed again (`c`; `which`: its own, 0, its `::before`'s, 1, or its `::after`'s, 2), the
    /// declarations it has now of what a transition may move (`now`): what changed since it was last computed, kept for
    /// the host (`take_changes`) when its transitions name it. Nothing on its first style (§3: no before-change style; one
    /// put elsewhere is as new, `placed_anew`),
    /// nor out of the layout (`shown`: before and now), nor for what a moment of the host's animations and transitions changes.
    pub(super) fn values_changed(&mut self, of: Moved, now: Option<Movable>, shown: bool, c: &Computed, parent: &Computed) {
        let was = match &now {
            Some(list) => self.movable_of.insert(of, list.clone()),
            None if self.movable_of.is_empty() => None,
            None => self.movable_of.remove(&of),
        };
        let moves = c.motion.as_deref().filter(|m| m.transition_durations.is_some() || m.transition_delays.is_some());
        if !self.cascade.registered.is_empty() {
            self.registered_changed(of, shown, c, parent, moves);
        }
        if of.1 != 0 && moves.is_some() {
            self.pseudo_moves.insert(of);
        } else if of.1 != 0 && !self.pseudo_moves.is_empty() {
            self.pseudo_moves.remove(&of);
        }
        if !shown || self.placed_anew.contains(&of.0) || !self.holds_visibility || self.momentary || self.pass.is_none() || self.changes.len() >= MOST_CHANGES {
            return;
        }
        self.colour_redrawn(of, c, parent);
        let Some(m) = moves else { return };
        let Some(specs) = specs_of(m, c) else { return };
        // (All that an element declares is kept where a transition flips something, for `flipped`: the others move some of it alone.)
        let page = self.page_moves() & !FLIPPING | TRANSITS;
        let flips = m.transition_discrete.as_ref().is_some_and(|d| d.contains(&true));
        let moving = |list: &Option<Movable>| -> Option<Movable> {
            let kept: Vec<Rc<Declaration>> = list.iter().flat_map(|list| list.iter()).filter(|d| is_movable(d, page)).cloned().collect();
            (!kept.is_empty()).then(|| kept.into())
        };
        let whole = (was.clone(), now.clone());
        let (was, now) = if self.flips_page { (moving(&was), moving(&now)) } else { (was, now) };
        // (Those its values of before are made of.)
        let given = if flips { whole.clone() } else { (was.clone(), now.clone()) };
        let (element, which) = of;
        let pass = self.pass.as_mut().expect("a change");
        let kept = pass.before.remove(&element);
        let was_kept = kept.is_some();
        // (Its values of before not kept (`keeps_values`): those of now, with its declarations of before and what its
        // parent gave it then.)
        let above = if which == 0 { self.dom[element].parent.and_then(|p| self.pass.as_ref()?.before.get(&p).cloned()) } else { None };
        let own_before = match kept {
            Some(before) => before,
            // (Without a box before: `display: none`, no transition of it starts.)
            None if self.node_of.get(&element).is_none_or(|n| self.tree[n].style.display == crate::ui::UiDisplay::None) => return,
            None if which == 0 => self.values_of_before(element, c, given.0.as_ref(), given.1.as_ref(), above.as_ref().unwrap_or(parent), parent),
            None => match self.computed.get(&element) {
                Some(own) => Computed::clone(own),
                None => return,
            },
        };
        if own_before.display != "none" && c.display != "none" {
            if which == 0 {
                let above = above.as_ref().unwrap_or(parent);
                if flips {
                    self.flipped(of, whole.0.as_ref(), whole.1.as_ref(), (&own_before, above), (c, parent), m);
                }
                self.compare_values(of, was, now, (&own_before, above), (c, parent), &specs);
            } else if self.pseudo_node(of).is_some() {
                // (Its values before: its element's then, under what it declared of these.)
                let mut before = Computed::inherit(&own_before);
                let list: Vec<Rc<Declaration>> = given.0.iter().flat_map(|list| list.iter().cloned()).collect();
                let list = self.expand_shared(list, &mut Default::default());
                self.apply_declarations(&mut before, &own_before, &list, &mut Default::default(), &mut Default::default(), false);
                if flips {
                    self.flipped(of, whole.0.as_ref(), whole.1.as_ref(), (&before, &own_before), (c, parent), m);
                }
                self.compare_values(of, was, now, (&before, &own_before), (c, parent), &specs);
            }
        }
        if was_kept {
            self.pass.as_mut().expect("a change").before.insert(element, own_before);
        }
    }

    /// Whether an element draws its text's colour in what its host moves by no transition: an svg's picture, an outline, a
    /// shadow. (One that holds other elements would have them computed again with it: not those.)
    pub(super) fn redraws_text_colour(&self, element: ElementId, c: &Computed) -> bool {
        let named = |value: &str| value.to_ascii_lowercase().contains("currentcolor");
        if self.dom[element].tag == "svg" {
            let gives = |e: ElementId| ["fill", "stroke", "color", "stop-color", "flood-color", "lighting-color", "style"].iter().any(|name| self.dom[e].attr(name).is_some_and(named));
            return ["fill", "stroke"].iter().any(|name| c.text_other.get(*name).is_some_and(|value| named(value))) || self.dom.descendants_and_self(element).into_iter().any(gives);
        }
        let shadow = |all: Option<&[crate::node::Shadow]>| all.is_some_and(|all| all.iter().any(|s| s.rgba.is_none()));
        let outline = c.outline_color.is_none() && !matches!(c.outline_style.as_str(), "none" | "hidden") && (c.outline_width > 0.0 || c.outline_style == "auto");
        (outline || shadow(c.box_shadows.as_deref()) || shadow(c.text_shadows.as_deref().map(Vec::as_slice))) && self.dom.elements(element).next().is_none()
    }

    /// The colour of such an element, its own or its parent's, changed where a transition moves it: told as one of those that go
    /// by declarations, the element alone computed again at each moment. (On a page of wide colours they all do; many at once
    /// change at once, as `compare_values` has it.)
    fn colour_redrawn(&mut self, of: Moved, c: &Computed, parent: &Computed) {
        if of.1 != 0 || self.wide_page || self.colours_declared >= MOST_COLOURS || c.color_moved_by().is_none() || !self.redraws_text_colour(of.0, c) {
            return;
        }
        let was = self.pass.as_ref().and_then(|pass| pass.before.get(&of.0)).map(|before| crate::motion::css_color(before.color)).or_else(|| self.drawn_colour(of, "color"));
        let Some(was) = was else { return };
        // The after-change style has no transition's value of the moment (§3).
        let moving = self.moving_over.remove(&of);
        let runs = moving.as_ref().is_some_and(|list| list.iter().any(|d| d.property == "color"));
        let now = if runs {
            let tag = self.dom[of.0].tag.clone();
            let animated = super::build::Animated { element: of.0, pseudo: None, tag: &tag };
            self.computed_unmoved(&animated, c, parent, Some(of.0) == self.root_element).color
        } else {
            c.color
        };
        if let Some(moving) = moving {
            self.moving_over.insert(of, moving);
        }
        let now = crate::motion::css_color(now);
        if was != now || runs {
            self.colours_declared += 1;
            self.changes.push((of, "color".into(), was, now));
        }
    }

    /// What the transitions of the elements `svg` draws give them at this moment, each under its element's name (`PART`), those
    /// that have nothing more left as they are; whether that is new.
    pub(super) fn move_in_svg(&mut self, svg: ElementId, parts: Vec<(String, String)>) -> bool {
        if parts.is_empty() && !self.moved_in_svg.contains_key(&svg) {
            return false;
        }
        let mut lists: std::collections::BTreeMap<ElementId, Vec<Declaration>> = Default::default();
        for (property, value) in &parts {
            if let Some((element, name)) = crate::motion::part_of(property) {
                lists.entry(element).or_default().push(Declaration { property: name.to_string(), value: value.clone(), important: false });
            }
        }
        let mut otherwise = false;
        for gone in self.moved_in_svg.remove(&svg).unwrap_or_default() {
            otherwise |= !lists.contains_key(&gone) && self.moving_over.remove(&(gone, 0)).is_some();
        }
        if !lists.is_empty() {
            self.moved_in_svg.insert(svg, lists.keys().copied().collect());
        }
        for (element, list) in lists {
            if self.moving_over.get(&(element, 0)) != Some(&list) {
                self.moving_over.insert((element, 0), list);
                otherwise = true;
            }
        }
        otherwise
    }

    /// An element an inline svg draws (`svg`) that has transitions, as it is drawn now: what changed of what they move told as a
    /// change of its svg's (`PART`). `own`: its own geometry, as the svg's picture has it.
    pub(super) fn changed_in_svg(&mut self, element: ElementId, svg: ElementId, own: Vec<(String, String)>) {
        if self.momentary {
            return;
        }
        let moving = self.moving_over.remove(&(element, 0));
        let state = crate::selector::state();
        let found = self.with_resolved(element, None, |it, c, parent| {
            let specs = c.motion.as_deref().and_then(|m| specs_of(m, c))?;
            let covered = |name: &str| specs.iter().any(|s| covers(s, name));
            let mut values: Vec<(String, String)> = own.into_iter().filter(|(name, _)| covered(name)).collect();
            if MOVED_IN_SVG.iter().any(|name| covered(name)) {
                let table = it.resolved_table(element, None, c, parent, None, None);
                values.extend(table.into_iter().filter(|(name, _)| MOVED_IN_SVG.contains(name) && covered(name)).map(|(name, value)| (name.to_string(), value)));
            }
            Some((values, specs))
        });
        crate::selector::set_state(state);
        if let Some(moving) = moving {
            self.moving_over.insert((element, 0), moving);
        }
        let Some(Some(Some((values, specs)))) = found else {
            self.drawn_by_svg.remove(&element);
            return;
        };
        let was = self.drawn_by_svg.insert(element, (values.clone(), specs));
        if self.pass.is_none() || !self.holds_visibility {
            return;
        }
        for (name, value) in values {
            let Some((_, before)) = was.iter().flat_map(|(was, _)| was).find(|(other, _)| *other == name) else { continue };
            if *before != value && self.changes.len() < MOST_CHANGES && super::between::between_in_svg(&name, before, &value, 0.5).is_some() {
                self.changes.push(((svg, 0), format!("{0}{element}{0}{name}", crate::motion::PART), before.clone(), value));
            }
        }
    }

    /// Whether the values of an element are kept once drawn (`trim`), for a change to know those of before: where a
    /// declaration of what a transition moves computes with others of them (a length of its font, a custom property), or
    /// any of them may change halfway (`flipped`).
    pub(super) fn keeps_values(&self, element: crate::html::ElementId) -> bool {
        !self.movable_of.is_empty()
            && [0, 1, 2].iter().any(|&which| self.movable_of.get(&(element, which)).is_some_and(|list| list.iter().any(|d| is_relative(&d.value) || d.value.contains("allow-discrete"))))
    }

    /// An element's values of before a change that were not kept, for what a transition moves: its values of now (`c`),
    /// with its declarations of before (`was`) for those of now, and what it inherited then (`above`) of what changed.
    fn values_of_before(&mut self, element: crate::html::ElementId, c: &Computed, was: Option<&Movable>, now: Option<&Movable>, above: &Computed, parent: &Computed) -> Computed {
        let mut before = c.clone();
        // (All of them where a transition may be of any.)
        let every = now.is_some_and(|list| list.iter().any(|d| d.property.contains("transition") && brings_flips(&d.value)));
        let mut names: Vec<&str> = now.iter().flat_map(|list| list.iter()).flat_map(|d| given_by(&d.property)).filter(|name| every || goes_by_declarations(name, self.page_moves() | TRANSITS)).collect();
        let logical: Vec<Cow<str>> = now.iter().flat_map(|list| list.iter()).filter(|d| names_of(&d.property, c).is_some()).flat_map(|d| given_in(&d.property, c)).collect();
        names.extend(logical.iter().map(|name| &**name).filter(|name| every || goes_by_declarations(name, self.page_moves() | TRANSITS)));
        names.extend(inherited_otherwise(above, parent));
        let mut list: Vec<Rc<Declaration>> = Vec::with_capacity(names.len());
        for name in names {
            let known = !matches!(name, "color" | "background-color") && !is_side_colour(name) || was.is_some_and(|was| was.iter().any(|d| given_by(&d.property).contains(&name)));
            let value = if known { None } else { self.drawn_colour((element, 0), name) }.unwrap_or_else(|| "unset".into());
            list.push(Rc::new(Declaration { property: name.to_string(), value, important: false }));
        }
        list.extend(was.iter().flat_map(|list| list.iter().cloned()));
        let list = self.expand_shared(list, &mut Default::default());
        self.apply_declarations(&mut before, above, &list, &mut Default::default(), &mut Default::default(), false);
        before
    }

    /// The properties of an element that its declarations of before (`was`) and of now give, and those it inherits
    /// otherwise, compared where a transition is of them: its values, and those they are of (its parent's), of before
    /// and of now.
    fn compare_values(&mut self, of: Moved, was: Option<Movable>, now: Option<Movable>, before: (&Computed, &Computed), after: (&Computed, &Computed), specs: &[TransitionSpec]) {
        let ((before, parent_before), (c, parent)) = (before, after);
        // (What each declaration gives, split once.)
        let (was, now) = (split(&was, c), split(&now, c));
        let of_list = |list: &[(Cow<str>, &Rc<Declaration>)], name: &str| -> Option<Rc<Declaration>> { list.iter().rev().find(|(given, _)| given == name).map(|(_, d)| Rc::clone(d)) };
        let mut names: Vec<&str> = Vec::new();
        for name in was.iter().chain(&now).map(|(name, _)| &**name) {
            if goes_by_declarations(name, self.page_moves() | TRANSITS) && !names.contains(&name) && specs.iter().any(|s| covers(s, name)) {
                names.push(name);
            }
        }
        // What it inherits: its parent's changed.
        let mut inherited = inherited_otherwise(before, c);
        inherited.retain(|name| !names.contains(name) && specs.iter().any(|s| covers(s, name)));
        let own = names.len();
        names.extend(inherited);
        // (`auto`, the text's colour, is no colour to come from.)
        if before.caret_color.is_none() || c.caret_color.is_none() {
            names.retain(|name| *name != "caret-color");
        }
        // (The host moves the colours by itself, but some: `apart`; not a transition of one side of a border.)
        if names.iter().any(|name| is_colour(name)) {
            let sides: Vec<&str> = names.iter().copied().filter(|name| is_side_colour(name)).collect();
            let mut fields = apart(before, &sides) | apart(c, &sides);
            let of_side = |s: &TransitionSpec| s.property.starts_with("border-") && given_by(&s.property).iter().filter(|name| is_side_colour(name)).count() == 1;
            if !sides.is_empty() && specs.iter().any(of_side) {
                fields |= field::BORDER_RGBA;
            }
            // (Many at once, a page that goes dark: its host moves them, each in the old way, and no frame is late.)
            if fields != field::NONE && self.colours_declared >= MOST_COLOURS {
                fields = field::NONE;
            }
            names.retain(|name| !is_colour(name) || fields_of(name) & fields != 0);
            self.colours_declared += usize::from(names.iter().any(|name| is_colour(name)));
        }
        // (An outline's too, where one is drawn before and after, in the old notations.)
        if names.contains(&"outline-color") {
            let drawn = |c: &Computed| !matches!(c.outline_style.as_str(), "none" | "hidden") && (c.outline_width > 0.0 || c.outline_style == "auto");
            let wide = |list| of_list(list, "outline-color").is_some_and(|d| crate::css_color::is_wide(&d.value));
            if drawn(before) && drawn(c) && !wide(&was) && !wide(&now) {
                names.retain(|name| *name != "outline-color");
            }
        }
        if names.is_empty() {
            return;
        }
        // The after-change style has no transition's value of the moment (§3).
        let moving = self.moving_over.remove(&of);
        let tag = self.dom[of.0].tag.clone();
        let animated = super::build::Animated { element: of.0, pseudo: [None, Some("before"), Some("after")][usize::from(of.1)], tag: &tag };
        let still = moving.is_some().then(|| self.computed_unmoved(&animated, c, parent, Some(of.0) == self.root_element));
        let after = still.as_ref().unwrap_or(c);
        for (i, name) in names.into_iter().enumerate() {
            let runs = moving.as_ref().is_some_and(|list| list.iter().any(|d| d.property == name));
            let (old, new) = (of_list(&was, name), of_list(&now, name));
            let same = i < own
                && match (&old, &new) {
                    (Some(a), Some(b)) => (Rc::ptr_eq(a, b) || a.property == b.property && a.value == b.value) && !is_relative(&a.value),
                    _ => false,
                };
            if same && !runs {
                continue;
            }
            // (One that flips is told already, `flipped`.)
            if self.changes.iter().rev().take_while(|c| c.0 == of).any(|c| c.1.strip_prefix(FLIPS).and_then(|p| p.split_once(FLIPS)).is_some_and(|(flips, _)| flips == name)) {
                continue;
            }
            let value = match old {
                Some(d) => Rc::new(Declaration { important: false, ..Declaration::clone(&d) }),
                None => {
                    // (An svg's own attribute; what it inherited, kept as text or not.)
                    let drawn = of.1 == 0 && super::compute::SVG_INHERITED.contains(&name) && tag != "html";
                    let attribute = self.dom[of.0].attr(name).filter(|_| drawn).map(str::to_string);
                    let value = attribute.or_else(|| before.text_other.get(name).cloned()).unwrap_or_else(|| "unset".into());
                    Rc::new(Declaration { property: name.to_string(), value, important: false })
                }
            };
            let was_shown = match moving.as_ref().and_then(|list| list.iter().find(|d| d.property == name)) {
                Some(d) => Some(d.value.clone()),
                None => {
                    self.last_word = Some((of, value));
                    let was_shown = self.value_in(&animated, before, parent_before, name);
                    self.last_word = None;
                    was_shown
                }
            };
            let (Some(was_shown), Some(now_shown)) = (was_shown, self.value_in(&animated, after, parent, name)) else { continue };
            // (Two lengths are the host's; a keyword's size moves where the page says so, or by a calculation of it.)
            if super::between::is_sizing(name) {
                let keywords = [&was_shown, &now_shown].map(|value| super::between::keyword_size(value).is_some());
                let written = was_shown.starts_with("calc-size(") || now_shown.starts_with("calc-size(");
                if keywords == [false; 2] && !written || !written && self.told(of.0, animated.pseudo, "interpolate-size", true, after).as_deref() != Some("allow-keywords") {
                    continue;
                }
            }
            let (was_shown, now_shown) = if name == "text-decoration-inset" { (inset_of_text(was_shown, before), inset_of_text(now_shown, after)) } else { (was_shown, now_shown) };
            // (One size of a list that goes to `auto`: the list has nothing between.)
            if matches!(name, "background-size" | "mask-size") && !super::between::alike(name, &was_shown, &now_shown) {
                continue;
            }
            // (A corner of pixels is moved by the host.)
            if super::moments::is_corner(name) && !was_shown.contains(['%', ' ']) && !now_shown.contains(['%', ' ']) {
                continue;
            }
            if was_shown != now_shown || runs {
                let property = if super::moments::is_told(name) { format!("{TOLD}{name}") } else { name.to_string() };
                self.changes.push((of, property, was_shown, now_shown));
            }
        }
        if let Some(moving) = moving {
            self.moving_over.insert(of, moving);
        }
    }

    /// An element's text's colour, its background's or a side's of its border, as it was last drawn: for the first change that
    /// gives the page a colour in the new notations, or the element its transitions, whose declarations of before were not
    /// kept (`is_movable`).
    fn drawn_colour(&self, of: Moved, name: &str) -> Option<String> {
        let node = &self.tree[self.node_of_moved(of)?];
        if is_side_colour(name) {
            let Some(sides) = node.border_sides.as_deref() else { return Some(crate::motion::css_color(node.style.border_rgba)) };
            let side = match name {
                "border-top-color" => &sides.top,
                "border-right-color" => &sides.right,
                "border-bottom-color" => &sides.bottom,
                _ => &sides.left,
            };
            return Some(crate::motion::css_color(if side.css_style.is_some() { side.css_rgba } else { side.rgba }));
        }
        let rgba = if name == "color" {
            let text = node.children.iter().find(|&&n| self.tree[n].text.is_some()).map(|&n| self.tree[n].text_style.rgba);
            text.or_else(|| self.untold_colours.get(&of.0).copied().filter(|_| of.1 == 0))?
        } else {
            node.style.rgba
        };
        Some(crate::motion::css_color(if rgba == super::build::FILL_MARKER { 0 } else { rgba }))
    }

    /// What the changes since the last time gave the properties a transition moves by declarations, by node.
    fn take_changes(&mut self) -> Vec<Change> {
        let taken = std::mem::take(&mut self.changes);
        self.colours_declared = 0;
        taken
            .into_iter()
            .filter_map(|(of, property, before, after)| Some(Change { node: self.node_of_moved(of)?, property, before, after }))
            .collect()
    }

    /// The box of an element, or of its `::before` or `::after`.
    fn node_of_moved(&self, of: Moved) -> Option<NodeId> {
        if of.1 == 0 { self.node_of.get(&of.0) } else { self.pseudo_node(of) }
    }

    fn pseudo_node(&self, of: Moved) -> Option<NodeId> {
        let name = if of.1 == 1 { "::before" } else { "::after" };
        let held = |tree: &Tree, n: NodeId| tree[n].children.iter().copied().find(|&child| tree[child].name.as_deref() == Some(name) && !self.element_of.contains_key(&child));
        let own = self.node_of.get(&of.0)?;
        // (In an anonymous box around the inline ones, perhaps.)
        held(&self.tree, own).or_else(|| {
            let around = self.tree[own].children.iter().copied().filter(|n| !self.element_of.contains_key(n) && self.tree[*n].name.as_deref().is_none_or(|n| !n.starts_with("::")));
            around.into_iter().find_map(|n| held(&self.tree, n))
        })
    }
}

impl super::CompiledPage {
    /// The transitions of an element an inline svg draws (`motion::part_of`), as it was last drawn.
    pub fn transitions_in_svg(&self, element: ElementId) -> Option<Vec<TransitionSpec>> {
        self.compilation.as_ref()?.drawn_by_svg.get(&element).map(|(_, specs)| specs.clone())
    }

    /// What the page's changes since the last call gave the properties a host moves by declarations
    /// (`animate_declarations`), where a transition of their element names them: for its host to start or turn back a
    /// transition of each (`between`).
    pub fn take_changes(&mut self) -> Vec<Change> {
        if self.compilation.as_ref().is_none_or(|c| c.changes.is_empty()) {
            return Vec::new();
        }
        self.with_compilation("changes", |c| c.take_changes()).unwrap_or_default()
    }
}
