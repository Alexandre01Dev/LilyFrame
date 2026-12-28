//! What a declaration says whatever the element it is applied to, read once in a pass: a page applies each of its
//! declarations to dozens of elements, and each time its property was looked for in some 400 names, and its value put in
//! lower case, searched for functions and checked again.

use super::apply::has_substitution;
use super::{Compilation, IGNORED};
use crate::computed::CustomValue;
use crate::css_parser::Declaration;
use crate::validity::{is_valid, WIDE_KEYWORDS};
use std::collections::HashSet;
use std::rc::Rc;

/// When a declaration is applied, among the others of its element (`Compilation::apply_declarations_pass`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(super) enum Turn {
    Custom,
    Zoom,
    /// The writing-mode and the direction: what the logical properties map in.
    Mode,
    ColorScheme,
    Color,
    MathStyle,
    MathShift,
    MathDepth,
    FontFamily,
    /// Which of the family's faces, and how large its glyphs are: a length in `ex` or `ch` is of it.
    FontFace,
    FontSize,
    LineHeight,
    /// The font shorthand, whole for its `var()`.
    Font,
    Content,
    Rest,
}

impl Turn {
    /// Those applied before the others, each one's declarations before the next's.
    pub(super) const FIRST: [Turn; 7] =
        [Turn::Color, Turn::MathStyle, Turn::MathShift, Turn::MathDepth, Turn::FontFamily, Turn::FontFace, Turn::FontSize];

    fn of(property: &str) -> Turn {
        match property {
            _ if property.starts_with("--") => Turn::Custom,
            "zoom" => Turn::Zoom,
            "writing-mode" | "direction" | "text-orientation" => Turn::Mode,
            "color-scheme" => Turn::ColorScheme,
            "color" => Turn::Color,
            "math-style" => Turn::MathStyle,
            "math-shift" => Turn::MathShift,
            "math-depth" => Turn::MathDepth,
            "font-family" => Turn::FontFamily,
            "font-weight" | "font-style" | super::compute::FONT_RESET => Turn::FontFace,
            _ if super::compute::FONT_RESET_PROPERTIES.contains(&property) => Turn::FontFace,
            "font-size" => Turn::FontSize,
            "line-height" => Turn::LineHeight,
            "font" => Turn::Font,
            "content" => Turn::Content,
            _ => Turn::Rest,
        }
    }

    pub(super) const fn bit(self) -> u16 {
        1 << self as u8
    }
}

/// Beside the turns' bits (`Facts::bits`): it takes its parent's value by name, of a property that is not inherited
/// (`padding: inherit`).
pub(super) const TAKES: u16 = 1 << 15;
const _: () = assert!(Turn::Rest as u8 == 14);

/// Whether a declaration does. (A `var()` may give the word from its fallback alone, a custom property's own `inherit`
/// being that property's.)
fn takes(property: &str, value: &str) -> bool {
    const WORD: &str = "inherit";
    let named = value.eq_ignore_ascii_case(WORD) || has_substitution(value) && value.to_ascii_lowercase().contains(WORD);
    named && crate::supported::known(property) && !super::INHERITED.contains(&property) && !matches!(property, "color" | "cursor" | "visibility" | "list-style-type" | "list-style-position" | "list-style-image")
}

/// What `apply` asks of a property's name.
#[derive(Clone, Copy, Debug)]
pub(super) struct Traits {
    /// One of those `apply` treats on their own, before the others.
    pub apart: bool,
    pub paint: bool,
    pub ignored: bool,
    /// Its value may hold a colour.
    pub colors: bool,
}

impl Traits {
    pub(super) fn of(property: &str) -> Traits {
        Traits {
            apart: is_apart(property),
            paint: super::paint::PAINT.contains(&property),
            ignored: IGNORED.contains(&property),
            colors: super::apply::takes_colors(property),
        }
    }
}

fn is_apart(property: &str) -> bool {
    kept_as_written(property)
        || property.starts_with("overscroll-behavior")
        || matches!(
            property,
            "app-region" | "-webkit-app-region" | "-lilyframe-inert" | "-lilyframe-shade" | "pointer-events" | "font" | "quotes" | "hyphenate-character" | super::compute::FONT_RESET | "counter-reset"
                | "counter-increment" | "counter-set" | "window-border" | "window-border-inactive" | "window-radius" | "scroll-marker-group"
        )
}

/// The inherited properties kept as they are written: what an inline svg's pictures take from the boxes around them
/// (`inline_svg`: an icon's `fill: currentColor` is often on the span that holds it), and which of the font's glyphs are
/// drawn (`compute::face_of`).
pub(super) fn kept_as_written(property: &str) -> bool {
    super::compute::SVG_INHERITED.contains(&property)
        || matches!(property, "font-feature-settings" | "font-variant-numeric" | "font-variant-ligatures" | "font-variant-alternates" | "font-variant-caps" | "font-variant")
}

/// A declaration's value, when it is the same for every element.
pub(super) enum Says {
    /// It depends on the element, or the declaration is dropped: read for each (`Compilation::apply`).
    Unsure,
    /// Nothing the compiler reads.
    Nothing,
    /// What is drawn: its value in lower case, and as written where that is not the same.
    Paint(Box<str>, Option<Box<str>>),
    /// A valid value, the same; and whether it has no unit but px and %, and no function: its lengths are resolved.
    Value(Box<str>, Option<Box<str>>, bool),
}

pub(super) struct Facts {
    pub turn: Turn,
    /// Its turn's, and `TAKES`.
    pub bits: u16,
    /// A custom property's name, and its value when it is the declaration's as written.
    pub custom: Option<(Rc<str>, CustomValue)>,
    /// None for a property that is another in the element's writing mode, or by another name.
    pub traits: Option<Traits>,
    pub says: Says,
    /// Its value is none of its property's (`grammar`): the browser drops it, and the one before it stays.
    pub refused: bool,
}

impl Facts {
    pub(super) fn of(d: &Declaration) -> Facts {
        let property = d.property.as_str();
        let turn = Turn::of(property);
        let value = d.value.trim();
        if turn == Turn::Custom {
            let as_written = !["initial", "inherit", "unset"].iter().any(|w| value.eq_ignore_ascii_case(w)) && !super::apply::reads_attribute(value);
            return Facts { turn, bits: turn.bit(), custom: as_written.then(|| (property.into(), CustomValue::new(value))), traits: None, says: Says::Unsure, refused: false };
        }
        let refused = refused(property, value);
        let bits = turn.bit() | if takes(property, value) { TAKES } else { 0 };
        if property == "word-wrap" || crate::values::logical_to_physical(property) != property {
            return Facts { turn, bits, custom: None, traits: None, says: Says::Unsure, refused };
        }
        let traits = Traits::of(property);
        let says = if traits.apart { Says::Unsure } else { says(property, value, traits) };
        Facts { turn, bits, custom: None, traits: Some(traits), says, refused }
    }
}

/// Whether a declaration's value, nothing to substitute in it, is none of its property's.
pub(super) fn refused(property: &str, value: &str) -> bool {
    // (A place among siblings is a number to a grammar.)
    let lower = super::lower_invariant(value);
    // (The browser's sheet's own word, in no grammar: a table's borders lost their colour, and were grey.)
    if lower == super::paint::TEXT_COLOR {
        return false;
    }
    (!has_substitution(value) || super::siblings_counted(&lower).is_some()) && crate::grammar::keeps(property, &lower) == Some(false)
}

fn says(property: &str, value: &str, traits: Traits) -> Says {
    if traits.ignored && !traits.paint {
        return Says::Nothing;
    }
    // (`Compilation::apply_offset` reads these.)
    if property.starts_with("offset") {
        return Says::Unsure;
    }
    let lower = super::apply::lower_value(property, value);
    // (light-dark(), image-set(), currentcolor in a function, the system colours of a dark element.)
    let functions = value.contains('(');
    if functions && (has_substitution(value) || ["light-dark(", "image-set(", "currentcolor", "gradient("].iter().any(|f| lower.contains(f)))
        || traits.colors && super::apply::dark_system_colors(&lower).is_some()
    {
        return Says::Unsure;
    }
    let cased = (lower != value).then(|| Box::from(value));
    if traits.paint {
        return Says::Paint(lower.into(), cased);
    }
    if lower.contains("anchor") || crate::anchor::names_one(property) || property == "display" && lower.starts_with("-webkit-") || !is_valid(property, &lower) {
        return Says::Unsure;
    }
    let mut relative = functions || WIDE_KEYWORDS.contains(&lower.as_str());
    crate::values::replace_unit_numbers(&lower, &mut |_, _| {
        relative = true;
        None
    });
    Says::Value(lower.into(), cased, !relative)
}

/// Past so many declarations, those read are let go.
const MOST: usize = 16_384;

impl Compilation {
    /// `compute::expand`, each shorthand split once in a pass (its longhands the same declarations for every element,
    /// whose facts are then read once as well).
    pub(super) fn expand_shared(&mut self, mut list: Vec<Rc<Declaration>>, sink: &mut HashSet<String>) -> Vec<Rc<Declaration>> {
        let splits = |d: &Rc<Declaration>| d.property == "font" || d.property.starts_with("border-inline") || d.property.starts_with("border-block");
        let mut i = 0;
        while let Some(at) = list[i..].iter().position(splits).map(|at| i + at) {
            let address = Rc::as_ptr(&list[at]) as usize;
            let known = self.matched.as_ref().and_then(|pass| pass.split.get(&address)).map(|(_, longhands)| longhands.clone());
            let longhands = known.unwrap_or_else(|| {
                let (mut unsupported, mut warnings) = (HashSet::new(), HashSet::new());
                let longhands: Rc<[Rc<Declaration>]> = super::compute::expand([list[at].clone()], &mut unsupported, &mut warnings).into();
                if let Some(pass) = &mut self.matched
                    && unsupported.is_empty()
                    && warnings.is_empty()
                    && pass.split.len() < MOST
                {
                    pass.split.insert(address, (list[at].clone(), longhands.clone()));
                }
                sink.extend(unsupported);
                self.warnings.extend(warnings);
                longhands
            });
            i = at + longhands.len();
            list.splice(at..=at, longhands.iter().cloned());
        }
        list
    }

    /// What `d` says, read once in a pass (`start_matched`).
    pub(super) fn facts_of(&mut self, d: &Rc<Declaration>) -> Rc<Facts> {
        let quirks = self.quirks;
        let read = |d: &Declaration| Rc::new(quirky(quirks, d).map_or_else(|| Facts::of(d), |quirky| Facts::of(&quirky)));
        let Some(pass) = &mut self.matched else { return read(d) };
        if pass.facts.len() >= MOST {
            pass.facts.clear();
        }
        // (By its address, which stays its own while the table holds it.)
        pass.facts.entry(Rc::as_ptr(d) as usize).or_insert_with(|| (d.clone(), read(d))).1.clone()
    }
}

/// `d` as a page in quirks mode has it, when that is not as written (`quirks::value`).
pub(super) fn quirky(quirks: bool, d: &Declaration) -> Option<Declaration> {
    let value = if quirks { crate::quirks::value(&d.property, &d.value)? } else { return None };
    Some(Declaration { property: d.property.clone(), value, important: d.important })
}
