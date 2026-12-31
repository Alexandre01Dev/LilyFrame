//! A declaration applied to the computed values (the C# `Apply`, `ApplyOne`, `Copy`, `Substitute`,
//! `ResolveUnits`, `FontSizeKind`, `GenericFamilyChange`, and `ApplyDeclarations` from the pseudo-elements file).

use super::facts::{kept_as_written, Facts, Says, Traits, Turn};
use super::{lower_invariant, Compilation, INHERITED, INVALID_PREFIX};
use crate::computed::{Computed, UNSAFE_CONTENT, CustomProperties, CustomValue, CustomValues, Taint, LineHeightKind, LOGICAL_CONTENT, RATIO_GIVEN, LOGICAL_ITEMS, LOGICAL_JUSTIFY, LOGICAL_SELF, SAFE_CONTENT, SAFE_ITEMS, SAFE_JUSTIFY, SAFE_SELF};
use crate::css_parser::Declaration;
use crate::node::GridLine;
use crate::number::parse_double;
use crate::ui::*;
use crate::validity::{is_valid, WIDE_KEYWORDS};
use crate::values::*;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// `int.TryParse(value, NumberStyles.AllowLeadingSign)`: a sign and digits, nothing else.
fn signed_int(value: &str) -> Option<i32> {
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    value.parse::<i32>().ok()
}

/// Whether ideographs stand upright on an element's lines: a vertical writing mode, unless its text is set sideways.
pub(super) fn vertical_text(c: &Computed) -> bool {
    c.writing_mode.starts_with("vertical-") && c.text_other.get("text-orientation").map(String::as_str) != Some("sideways")
}

/// Whether every character stands upright on its lines (`text-orientation: upright` in a vertical writing mode).
pub(super) fn upright_text(c: &Computed) -> bool {
    c.writing_mode.starts_with("vertical-") && c.text_other.get("text-orientation").map(String::as_str) == Some("upright")
}

/// The mark, among an element's inherited text values, of a font set upright by a writing mode the element lost
/// (`finish`: a table's row or column), which its descendants' `ch` reads until one gives its own.
pub(super) const UPRIGHT_FONT: &str = "upright font";

/// Whether an element's `ch` is an upright character's advance.
fn upright_font(c: &Computed) -> bool {
    upright_text(c) || c.text_other.contains_key(UPRIGHT_FONT)
}

/// Whether `(?<![a-z])(em|ex|ch|cap|ic|lh)\b` matches: a relative font size.
fn has_relative_unit(value: &str) -> bool {
    let b = value.as_bytes();
    for unit in ["em", "ex", "ch", "cap", "ic", "lh"] {
        let mut from = 0;
        while let Some(p) = value[from..].find(unit) {
            let at = from + p;
            let before_ok = at == 0 || !b[at - 1].is_ascii_lowercase();
            let end = at + unit.len();
            let after_ok = value[end..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            if before_ok && after_ok {
                return true;
            }
            from = at + 1;
        }
    }
    false
}

fn parse_window_radius(value: &str) -> Option<f32> {
    let trimmed = value.trim();
    if trimmed == "0" {
        return Some(0.0);
    }
    let raw = trimmed.strip_suffix("px").unwrap_or(trimmed).trim();
    let v = parse_double(raw)?;
    if v.is_finite() && v >= 0.0 {
        Some(v as f32)
    } else {
        None
    }
}

impl Compilation {
    pub(crate) fn apply_window_border_tokens(&mut self, custom: &CustomProperties) {
        let dark = self.cascade.media().dark;
        let pick_color = |dark_key: &str, light_key: &str| -> Option<u32> {
            let raw = if dark {
                custom.get(dark_key).or_else(|| custom.get(light_key))
            } else {
                custom.get(light_key)
            }?;
            super::paint::parse_color(&lower_invariant(raw.trim()))
        };
        if let Some(rgba) = pick_color("--lf-window-border-dark", "--lf-window-border") {
            self.root_window_border.active = Some(rgba);
        }
        if let Some(rgba) = pick_color("--lf-window-border-inactive-dark", "--lf-window-border-inactive") {
            self.root_window_border.inactive = Some(rgba);
        }
        if let Some(raw) = custom.get("--lf-window-radius")
            && let Some(r) = parse_window_radius(raw)
        {
            self.root_window_border.radius = Some(r);
        }
    }

    /// The declarations applied to the element's values (`apply`), in place: each was applied to a copy of all its values
    /// (157 of them, 50 strings), kept when it applied, some 60 copies an element of VS Code's page at each restyle,
    /// half of the time its values took. The values it started with are kept once instead, and the pass made again
    /// from them, each declaration on a copy as before, when one of them did not apply (its values may be half set).
    pub(crate) fn apply_declarations(
        &mut self,
        c: &mut Computed,
        parent: &Computed,
        list: &[Rc<Declaration>],
        sink: &mut HashSet<String>,
        not_drawn: &mut HashSet<String>,
        is_root_element: bool,
    ) {
        let held = (self.apply_in_place, self.apply_refused);
        let before = c.clone();
        (self.apply_in_place, self.apply_refused) = (true, false);
        self.apply_declarations_pass(c, parent, list, sink, not_drawn, is_root_element);
        let refused = self.apply_refused;
        (self.apply_in_place, self.apply_refused) = (false, false);
        // (What the first pass said of the declarations, the second says again: sets.)
        if refused {
            *c = before;
            self.apply_declarations_pass(c, parent, list, sink, not_drawn, is_root_element);
        }
        (self.apply_in_place, self.apply_refused) = held;
    }

    fn apply_declarations_pass(
        &mut self,
        c: &mut Computed,
        parent: &Computed,
        list: &[Rc<Declaration>],
        sink: &mut HashSet<String>,
        not_drawn: &mut HashSet<String>,
        is_root_element: bool,
    ) {
        // The root's declarations say the viewport's overscroll and window border again each time they are applied.
        if is_root_element {
            self.root_overscroll_y = super::Overscroll::Auto;
            self.root_window_border = super::WindowBorder::default();
        }
        // Custom properties inherit: unset is inherit; initial is the guaranteed-invalid value (none). The element's own
        // declarations are a layer over what it inherits (shared, not copied).
        let mut own: Option<CustomValues> = None;
        let initial = |r: &crate::registered::Registered| r.initial.as_deref().map(CustomValue::new);
        let mut facts: Vec<Rc<Facts>> = list.iter().map(|d| self.facts_of(d)).collect();
        // Those the browser drops are not there.
        let kept: Vec<Rc<Declaration>>;
        let list = if facts.iter().any(|f| f.refused) {
            for (d, _) in list.iter().zip(&facts).filter(|(_, f)| f.refused) {
                self.invalid(&d.property, &lower_invariant(d.value.trim()));
            }
            kept = list.iter().zip(&facts).filter(|(_, f)| !f.refused).map(|(d, _)| d.clone()).collect();
            facts.retain(|f| !f.refused);
            &kept
        } else {
            list
        };
        for (d, facts) in list.iter().zip(&facts).filter(|(_, f)| f.turn == Turn::Custom) {
            let own = own.get_or_insert_default();
            if let Some((name, value)) = &facts.custom {
                own.insert(name.clone(), Some(value.clone()));
                continue;
            }
            let value = d.value.trim();
            let registered = self.cascade.registered.get(&d.property).cloned();
            let now = match (lower_invariant(value).as_str(), &registered) {
                ("initial", None) => None,
                // (What it inherits, read through the layer: its value keeps the place it was declared at.)
                ("inherit" | "unset", None) => {
                    own.remove(d.property.as_str());
                    continue;
                }
                // A registered property (CSS Properties and Values API 1 §2): its initial value, or its parent's when it
                // inherits; its value computed once the element's font is (`registered_values`).
                ("initial", Some(r)) => initial(r),
                ("inherit", Some(_)) => parent.custom.value(&d.property).cloned(),
                ("unset", Some(r)) => if r.inherits { parent.custom.value(&d.property).cloned() } else { initial(r) },
                // (Its attr()s are of the element that declares it, not of those that inherit it.)
                _ if reads_attribute(value) => self.substitute_attributes(value),
                _ => Some(CustomValue::new(value)),
            };
            own.insert(d.property.as_str().into(), now);
        }
        // The registered properties the element does not declare: their initial value where they do not inherit, and at
        // the root (what every element then inherits). One that does not inherit is written only where the parent's
        // value is not already its initial one (under an element that set it): elsewhere the element shares its
        // parent's layer, as without registrations (VS Code's 4 such properties written on every element made each
        // element's values cost half again as much).
        if !self.cascade.registered.is_empty() {
            let all = self.cascade.registered_names();
            let away = if is_root_element { (0..all.len() as u32).collect() } else { parent.custom.away(all) };
            for (name, r) in away.iter().map(|&i| &all[i as usize]) {
                if !list.iter().any(|d| *d.property == **name) {
                    own.get_or_insert_default().insert(name.clone(), initial(r));
                }
            }
        }
        if let Some(own) = own.filter(|own| !own.is_empty()) {
            c.custom = self.custom_layer(&c.custom, own);
        }
        if is_root_element {
            self.apply_window_border_tokens(&c.custom);
        }
        // zoom before any length (CSS Viewport 1 §5): they are computed in the multiples of the element's, and what it
        // inherits, or copies with `inherit`, is its parent's computed in it.
        let rezoomed;
        let zooms = facts.iter().any(|f| f.turn == Turn::Zoom);
        let parent = match self.apply_zoom(c, parent, if zooms { list } else { &[] }, sink) {
            Some(scaled) => {
                rezoomed = scaled;
                &rezoomed
            }
            None => parent,
        };
        // A font shorthand with a var() (expand kept it whole): split now that the custom properties are known, in its
        // place, so that a longhand after it still wins (font: var(--body); font-size: 10px). Invalid at computed-value
        // time: unset (CSS Variables 1 §3).
        let split: Vec<Rc<Declaration>>;
        let list: &[Rc<Declaration>] = if facts.iter().any(|f| f.turn == Turn::Font) {
            let (mut out, mut read) = (Vec::with_capacity(list.len() + 8), Vec::with_capacity(list.len() + 8));
            for (d, f) in list.iter().zip(&facts) {
                if f.turn != Turn::Font {
                    out.push(d.clone());
                    read.push(f.clone());
                    continue;
                }
                for longhand in self.font_longhands_now(c, d, sink) {
                    read.push(Rc::new(Facts::of(&longhand)));
                    out.push(Rc::new(longhand));
                }
            }
            (split, facts) = (out, read);
            &split
        } else {
            list
        };
        // The writing mode before anything (the logical properties map in it), MathML's math-style, math-shift and
        // math-depth (font-size: math reads the depth), the family before the size, the size's change with the generic
        // family, then the line height.
        let present = facts.iter().fold(0, |all, f| all | f.bits);
        if present & super::facts::TAKES != 0 {
            c.takes = true;
            self.note_taken(list, &facts);
        }
        macro_rules! apply_turn {
            ($turn:expr) => {
                if present & $turn.bit() != 0 {
                    for (d, f) in list.iter().zip(&facts).filter(|(_, f)| f.turn == $turn) {
                        self.apply_known(c, parent, d, f, sink, not_drawn, is_root_element);
                    }
                }
            };
        }
        apply_turn!(Turn::Mode);
        // color-scheme before any colour: light-dark() reads it (CSS Color 5 §6.1).
        for (d, _) in list.iter().zip(&facts).filter(|(_, f)| f.turn == Turn::ColorScheme) {
            let value = if has_substitution(&d.value) { Some(self.substituted_for("color-scheme", &d.value, &c.custom)) } else { Some(d.value.clone()) };
            if let Some(scheme) = value.and_then(|v| color_scheme_of(&lower_invariant(v.trim()), parent, self.page_scheme)) {
                c.color_scheme = scheme;
            }
        }
        // `color` still CanvasText at the root (no rule gave one): resolved against its used colour scheme, before any rule
        // reads currentcolor. What is under it inherits the colour that gives (Edge 159: the text of a `color-scheme: dark`
        // in a light page stays black; Chromium 152 kept the word, and turned it white).
        if c.color_canvas_text && is_root_element {
            c.color = crate::computed::canvas_text(self.used_dark(c));
        }
        if is_root_element {
            self.root_dark = self.used_dark(c);
        }
        // (`color` with them: what the others say of currentcolor is the element's own, wherever its rule stands.)
        for first in Turn::FIRST {
            apply_turn!(first);
        }
        generic_family_change(c, parent);
        apply_turn!(Turn::LineHeight);
        self.registered_values(c, parent, list, is_root_element);
        self.content_declared = None;
        for (d, f) in list.iter().zip(&facts) {
            match f.turn {
                Turn::Content => self.content_declared = Some(Rc::clone(d)),
                // (The direction, whose turn is with the writing mode's.)
                Turn::Rest | Turn::ColorScheme | Turn::Font => self.apply_known(c, parent, d, f, sink, not_drawn, is_root_element),
                Turn::Mode if d.property == "direction" => self.apply_known(c, parent, d, f, sink, not_drawn, is_root_element),
                _ => {}
            }
        }
    }

    /// The element's effective zoom (`Computed::zoom`): its parent's times the last of its zoom declarations that
    /// holds (a number or a percentage, 0 and normal being 1, as Chromium's StyleBuilderConverter::ConvertZoom has
    /// them). Then its inherited lengths and the initial border widths (medium) in it; the parent as seen from it (what
    /// `inherit` copies) when the two zooms differ.
    fn apply_zoom(&mut self, c: &mut Computed, parent: &Computed, list: &[Rc<Declaration>], sink: &mut HashSet<String>) -> Option<Computed> {
        let mut own = None;
        for d in list.iter().filter(|d| d.property == "zoom") {
            let value = if has_substitution(&d.value) { self.substitute(&d.value, &c.custom, 0) } else { Some(d.value.clone()) };
            let value = crate::values::plain_math(&lower_invariant(value.as_deref().unwrap_or("unset").trim())).into_owned();
            if !is_valid("zoom", &value) {
                // (What a variable gave that is no zoom is none.)
                if has_substitution(&d.value) {
                    own = Some(1.0);
                }
                continue;
            }
            let number = value.strip_suffix('%').map_or_else(|| number(&value), |p| number(p).map(|p| p / 100.0));
            own = match (value.as_str(), number) {
                ("normal" | "initial" | "unset" | "revert" | "revert-layer" | "inherit", _) => Some(1.0),
                (_, Some(z)) if z >= 0.0 => Some(if z == 0.0 { 1.0 } else { z as f32 }),
                _ if has_substitution(&d.value) => Some(1.0),
                _ => {
                    sink.insert(format!("zoom: {value}"));
                    own
                }
            };
        }
        // (Within the bounds of Blink's SetEffectiveZoom: past them, what is made of it no longer is a number.)
        c.zoom = (parent.zoom * own.unwrap_or(1.0)).clamp(1e-6, 1e6);
        if c.zoom != 1.0 {
            let medium = 3.0 * c.zoom as f64;
            (c.border_left, c.border_top, c.border_right, c.border_bottom, c.outline_width) = (medium, medium, medium, medium, medium);
        }
        if c.zoom == parent.zoom {
            return None;
        }
        let r = c.zoom as f64 / parent.zoom as f64;
        c.rezoom_inherited(r);
        Some(parent.rezoomed(r))
    }

    /// A font shorthand's longhands with its var() substituted from the element's custom properties; invalid at
    /// computed-value time, unset's.
    fn font_longhands_now(&mut self, c: &Computed, d: &Declaration, sink: &mut HashSet<String>) -> Vec<Declaration> {
        let value = self.substitute(&d.value, &c.custom, 0).unwrap_or_else(|| "unset".into());
        super::compute::font_longhands(d, &value, sink, &mut self.warnings)
            .or_else(|| super::compute::font_longhands(d, "unset", sink, &mut self.warnings))
            .unwrap_or_default()
    }

    pub(crate) fn apply(&mut self, c: &mut Computed, parent: &Computed, d: &Declaration, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>, is_root_element: bool) {
        let quirky = super::facts::quirky(self.quirks, d);
        self.apply_known(c, parent, d, &Facts::of(quirky.as_ref().unwrap_or(d)), sink, not_drawn, is_root_element);
    }

    /// `apply`, what the declaration says already read.
    #[allow(clippy::too_many_arguments)]
    fn apply_known(&mut self, c: &mut Computed, parent: &Computed, d: &Declaration, facts: &Facts, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>, is_root_element: bool) {
        if facts.refused {
            self.invalid(&d.property, &lower_invariant(d.value.trim()));
            return;
        }
        match &facts.says {
            Says::Nothing => {}
            Says::Paint(value, cased) => self.apply_paint(c, parent, &d.property, value, cased.as_deref().unwrap_or(value), not_drawn),
            Says::Value(value, cased, resolved) => {
                if let Some(cased) = cased
                    && facts.turn == Turn::FontFamily
                    && !self.family_names.contains_key(&**value)
                {
                    self.family_names.insert(value.clone(), cased.to_string());
                }
                drop_anchor(c, &d.property);
                self.apply_valid(c, parent, &d.property, value, *resolved, sink, not_drawn, is_root_element);
            }
            Says::Unsure => self.apply_unsure(c, parent, d, facts.traits, sink, not_drawn, is_root_element),
        }
    }

    /// `apply` of a declaration that depends on the element, or that is dropped.
    #[allow(clippy::too_many_arguments)]
    fn apply_unsure(&mut self, c: &mut Computed, parent: &Computed, d: &Declaration, traits: Option<Traits>, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>, is_root_element: bool) {
        let mut property = match traits {
            Some(_) => d.property.clone(),
            None => crate::values::logical_to_physical_in(&d.property, &c.writing_mode, &c.direction),
        };
        // word-wrap is overflow-wrap's legacy name (CSS Text 3 §5.5): one property, the later declaration wins.
        if property == "word-wrap" {
            property = "overflow-wrap".to_string();
        }
        let traits = traits.unwrap_or_else(|| Traits::of(&property));
        if traits.apart && self.apply_apart(c, parent, d, &property, sink, not_drawn, is_root_element) {
            return;
        }
        if traits.ignored && !traits.paint {
            return;
        }
        self.font_now = c.font_size / f64::from(c.zoom);
        let mut value = d.value.trim().to_string();
        if let Some(quirky) = super::facts::quirky(self.quirks, d) {
            value = quirky.value;
        }
        let mut substituted = false;
        if has_substitution(&value) {
            // (A place among siblings is a number, not text to put there: where none is valid, the declaration is dropped, as
            // `@supports` says of it.)
            if siblings_counted(&lower_invariant(&value)).is_some_and(|counted| crate::cascade::refused_declaration(&d.property, &counted)) {
                self.invalid(&property, &value);
                return;
            }
            match self.substitute(&value, &c.custom, 0) {
                // Invalid at computed-value time: the property is unset.
                None => value = "unset".into(),
                // A CSS-wide keyword is a value alone: beside others (`var(--absent, unset) solid 1px`) invalid at
                // computed-value time too, the property unset whatever it is, a paint one as well (VsCompiled's panel
                // tabs drew a 1 px outline in currentColor that Edge does not draw).
                // Nor is nothing (a branch of an `if()` without a value) one of any property.
                Some(result) if result.is_empty() || wide_keyword_among_others(&result) => value = "unset".into(),
                Some(result) => {
                    value = result;
                    substituted = true;
                }
            }
        }
        if substituted && crate::random::has_random(&value) {
            value = crate::random::settled(&value, &property, self.current_element).unwrap_or_else(|| "unset".into());
            self.reads_attributes = true;
        }
        // light-dark(<light>, <dark>): the one the element's used colour scheme picks.
        let functions = value.contains('(').then(|| value.to_ascii_lowercase());
        if functions.as_ref().is_some_and(|v| v.contains("light-dark(")) {
            let dark = self.used_dark(c);
            if let Some(picked) = pick_light_dark(&value, dark) {
                value = picked;
            }
        }
        // image-set(): the picture of the screen's density, in its place.
        if functions.is_some_and(|v| v.contains("image-set(")) {
            value = self.pick_image_sets(&value);
        }
        // The system colours of a dark element (`color: canvastext` is `color_canvas_text`'s).
        if traits.colors
            && self.used_dark(c)
            && !(property == "color" && value.eq_ignore_ascii_case("canvastext"))
            && let Some(dark) = dark_system_colors(&value)
        {
            value = dark;
        }
        // currentcolor inside a colour function: the element's colour, its parent's in `color` itself.
        if let Some(filled) = with_current_color(&value, if property == "color" { parent.color } else { c.color }) {
            value = filled;
        }
        let mut cased = value;
        value = lower_value(&property, &cased);
        // (One the cascade did not resolve. A variable's: what the rules under its own gave, applied before it, stays. A
        // keyframe's: as `revert-layer` is there.)
        if value == "revert-rule" {
            if substituted {
                return;
            }
            value = "revert-layer".into();
            cased.clone_from(&value);
        }
        // (What a variable put there may be none of the property's values: it is then unset.)
        if substituted && super::facts::refused(&property, &value) {
            value = "unset".into();
            cased.clone_from(&value);
        }
        // A gradient CSS refuses: the declaration dropped, or unset when a variable was put in it.
        if value.contains("gradient(") && crate::gradient_grammar::refused(&value) {
            if !substituted {
                self.invalid(&property, &value);
                return;
            }
            value = "unset".into();
            cased.clone_from(&value);
        }
        if property == "font-family" && value != cased && !self.family_names.contains_key(value.as_str()) {
            self.family_names.insert(value.as_str().into(), cased.clone());
        }
        if traits.paint {
            self.apply_paint(c, parent, &property, &value, &cased, not_drawn);
            return;
        }
        if property.starts_with("text-emphasis") {
            self.apply_emphasis(c, parent, &property, &value, &cased);
            return;
        }
        if property.starts_with("-webkit-text-stroke") {
            self.apply_text_stroke(c, parent, &property, &value);
            return;
        }
        if property.starts_with("offset") {
            self.apply_offset(c, parent, &property, &value, &cased);
            return;
        }
        if property == "display" && (value == "-webkit-flex" || value == "-webkit-inline-flex") {
            value = value[8..].to_string();
        }
        // The shorthand of the four insets or margins, each its own when one reads an anchor.
        if matches!(property.as_str(), "inset" | "margin") && value.contains("anchor") {
            let sides = crate::values::words(&value);
            if (1..=4).contains(&sides.len()) {
                let side = |at: usize| sides.get(at).or_else(|| sides.get(at.wrapping_sub(2))).unwrap_or(&sides[0]).to_string();
                for (at, name) in ["top", "right", "bottom", "left"].into_iter().enumerate() {
                    let one = Declaration { property: if property == "margin" { format!("margin-{name}").into() } else { name.into() }, value: side(at), important: d.important };
                    self.apply_unsure(c, parent, &one, None, sink, not_drawn, is_root_element);
                }
                return;
            }
        }
        // The same of the two of an axis.
        if value.contains("anchor") && matches!(property.as_str(), "inset-block" | "inset-inline" | "margin-block" | "margin-inline") {
            let sides = crate::values::words(&value);
            if (1..=2).contains(&sides.len()) {
                for (at, end) in ["start", "end"].into_iter().enumerate() {
                    let one = Declaration { property: format!("{property}-{end}"), value: sides.get(at).unwrap_or(&sides[0]).to_string(), important: d.important };
                    self.apply_unsure(c, parent, &one, None, sink, not_drawn, is_root_element);
                }
                return;
            }
        }
        // The scopes it is in, and its own.
        if property == "anchor-scope" {
            let given = |c: &Computed, of: crate::html::ElementId| c.anchor_scopes.as_ref().and_then(|all| all.last()).filter(|own| own.of == of).map(|own| own.names.clone());
            let own = match value.as_str() {
                "inherit" => Some(self.current_element.and_then(|e| self.dom[e].parent).and_then(|above| given(parent, above))),
                wide if WIDE_KEYWORDS.contains(&wide) => Some(None),
                value => crate::anchor::scope(value),
            };
            if let (Some(own), Some(of)) = (own, self.current_element) {
                c.anchor_scopes = match own {
                    None => parent.anchor_scopes.clone(),
                    Some(names) => {
                        let mut scopes = parent.anchor_scopes.as_deref().cloned().unwrap_or_default();
                        scopes.push(crate::anchor::AnchorScope { names, of });
                        Some(Rc::new(scopes))
                    }
                };
            }
            return;
        }
        // (Its own properties' CSS-wide keywords: none of them is inherited. `revert`: no browser style sets one.)
        if crate::anchor::names_one(&property) && WIDE_KEYWORDS.contains(&value.as_str()) {
            let from = if value == "inherit" { parent.anchor.clone() } else { None };
            if c.anchor.is_some() || from.is_some() {
                crate::anchor::copy(&property, from.as_deref().unwrap_or(&crate::anchor::AnchorSpec::default()), Rc::make_mut(c.anchor.get_or_insert_default()));
            }
            return;
        }
        // Anchor positioning: kept as the element's spec; an inset or size read from an anchor compiles its fallback.
        let anchored = if crate::anchor::names_one(&property)
            || (value.contains("anchor") && crate::anchor::anchored_property(&property).is_some())
        {
            crate::anchor::declaration(&property, &value)
        } else {
            None
        };
        match anchored {
            Some(crate::anchor::Anchored::Names(names)) => {
                Rc::make_mut(c.anchor.get_or_insert_default()).names = names;
                return;
            }
            Some(crate::anchor::Anchored::Target(target)) => {
                Rc::make_mut(c.anchor.get_or_insert_default()).target = target;
                return;
            }
            Some(crate::anchor::Anchored::Order(order)) => {
                Rc::make_mut(c.anchor.get_or_insert_default()).order = order;
                return;
            }
            Some(crate::anchor::Anchored::Fallbacks(flips, order)) => {
                let spec = Rc::make_mut(c.anchor.get_or_insert_default());
                (spec.declared, spec.order) = (flips, order.unwrap_or(spec.order));
                return;
            }
            Some(crate::anchor::Anchored::Visibility(visibility)) => {
                Rc::make_mut(c.anchor.get_or_insert_default()).visibility = visibility;
                return;
            }
            Some(crate::anchor::Anchored::Area(area)) => {
                Rc::make_mut(c.anchor.get_or_insert_default()).area = area;
                return;
            }
            Some(crate::anchor::Anchored::Rule(rule, fallback)) => {
                let spec = Rc::make_mut(c.anchor.get_or_insert_default());
                spec.forget(&[rule.property]);
                spec.rules.push(rule);
                value = fallback;
            }
            Some(crate::anchor::Anchored::Formula(mut formula)) => {
                // (Its lengths in pixels: those of the element's font, its zoom.)
                let rem = if is_root_element { 16.0 } else { self.root_font_size };
                let lengths = self.resolve_units_lh(&value, c.font_size, rem, c, c);
                if lengths != value
                    && let Some(crate::anchor::Anchored::Formula(resolved)) = crate::anchor::declaration(&property, &lengths)
                {
                    formula = resolved;
                }
                let spec = Rc::make_mut(c.anchor.get_or_insert_default());
                spec.forget(&[formula.property]);
                spec.formulas.push(formula);
                value = crate::anchor::initial(&property).into();
            }
            Some(crate::anchor::Anchored::Invalid) => {
                drop_anchor(c, &property);
                value = crate::anchor::initial(&property).into();
            }
            None => drop_anchor(c, &property),
        }
        if !is_valid(&property, &value) {
            if substituted {
                value = "unset".into();
            } else {
                self.warnings.insert(format!("{INVALID_PREFIX}{}: {}", d.property, lower_invariant(d.value.trim())));
                return;
            }
        }
        self.apply_valid(c, parent, &property, &value, false, sink, not_drawn, is_root_element);
    }

    /// A valid value applied; `resolved`: it has no length but in px and %, and no function.
    #[allow(clippy::too_many_arguments)]
    fn apply_valid(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str, resolved: bool, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>, is_root_element: bool) {
        if matches!(property, "border" | "border-left" | "border-top" | "border-right" | "border-bottom") {
            self.border_shorthand_paint(c, parent, property, value, not_drawn);
            self.border_styles(c, parent, property, value);
        } else if matches!(property, "border-style" | "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style") {
            self.border_styles(c, parent, property, value);
        }
        let as_it_is = resolved && (c.zoom == 1.0 || self.units_resolved);
        if !as_it_is && WIDE_KEYWORDS.contains(&value) {
            if value == "revert" || value == "revert-layer" {
                sink.insert(format!("{property}: {value}"));
                return;
            }
            let inherit = value == "inherit" || (value == "unset" && INHERITED.contains(&property));
            let initial;
            let source = if inherit { parent } else {
                initial = Computed::initial_in(c.zoom);
                &initial
            };
            if !copy(c, source, property) {
                sink.insert(format!("{property}: {value}"));
            }
            return;
        }
        let units;
        let resolved: &str = if as_it_is {
            value
        } else {
            let reference = if property == "font-size" { parent.font_size } else { c.font_size };
            let rem = if is_root_element { 16.0 } else { self.root_font_size };
            let lined = if matches!(property, "font-size" | "line-height") { parent } else { &*c };
            // (The root's font size is found before its scrollbars are: of the whole viewport. Edge 159, probed.)
            let bars = self.viewport_bars;
            if is_root_element && property == "font-size" {
                self.viewport_bars = (0.0, 0.0);
            }
            let lengths = self.resolve_units_lh(value, reference, rem, c, lined);
            self.viewport_bars = bars;
            let math = if lengths.contains('%') && is_box_length(property) { resolve_box_math(&lengths) } else { resolve_math(&lengths) };
            // (Only what a math function gave: a negative length written as such is no valid declaration.)
            units = if math != lengths {
                let near = crate::validity::clamp_resolved_math(property, &math).or_else(|| crate::grammar::into_range(property, &math));
                near.unwrap_or(math)
            } else {
                math
            };
            &units
        };
        if self.apply_in_place {
            if self.apply_one_resolved(c, parent, property, resolved) {
                if property == "font-size" {
                    font_size_kind(c, parent, value);
                }
            } else {
                self.apply_refused = true;
            }
            return;
        }
        let mut attempt = c.clone();
        if self.apply_one_resolved(&mut attempt, parent, property, resolved) {
            if property == "font-size" {
                font_size_kind(&mut attempt, parent, value);
            }
            *c = attempt;
        } else {
            sink.insert(format!("{property}: {value}"));
            if self.options.best_effort {
                approximate(c, property, resolved);
            }
        }
    }

    /// The properties that take none of the path of the others; false when this one does all the same.
    #[allow(clippy::too_many_arguments)]
    fn apply_apart(&mut self, c: &mut Computed, parent: &Computed, d: &Declaration, property: &str, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>, is_root_element: bool) -> bool {
        // pointer-events (inherited): none keeps the box from the pointer (its children still may be its targets); the
        // SVG keywords other than none are auto for a box.
        // app-region (-webkit-app-region; not inherited): the boxes a press drags the window by, and those inside them it
        // does not (Chromium's draggable regions, for an app drawing its own title bar).
        if property == "app-region" || property == "-webkit-app-region" {
            c.app_region = match lower_invariant(d.value.trim()).as_str() {
                "drag" => crate::node::APP_REGION_DRAG,
                "no-drag" => crate::node::APP_REGION_NO_DRAG,
                "inherit" => parent.app_region,
                _ => 0,
            };
            return true;
        }
        // [ before | after ] || [ links | tabs ] (CSS Overflow 5 §3.1); what its markers are to a reader is not kept.
        if property == "scroll-marker-group" {
            use super::scroll_parts::{GROUP_AFTER, GROUP_BEFORE};
            c.scroll_marker_group = match lower_invariant(d.value.trim()).split_ascii_whitespace().find(|word| !matches!(*word, "links" | "tabs")) {
                Some("before") => GROUP_BEFORE,
                Some("after") => GROUP_AFTER,
                Some("inherit") => parent.scroll_marker_group,
                _ => 0,
            };
            return true;
        }
        // (The user agent sheet's own.)
        if property.starts_with("-lilyframe-") && matches!(property, "-lilyframe-inert" | "-lilyframe-shade") {
            // (What the pointer gives a list its page draws: `base_select_hints`.)
            if property == "-lilyframe-inert" {
                c.inert = d.value.trim() == "inert";
            }
            return true;
        }
        if property == "pointer-events" {
            c.pointer_none = match lower_invariant(d.value.trim()).as_str() {
                "none" => true,
                "inherit" | "unset" | "revert" | "revert-layer" => parent.pointer_none,
                _ => false,
            };
            return true;
        }
        // A font shorthand with a var() (expand kept it whole): its values substituted, then its longhands applied in its
        // place (CSS Variables 1 §3: a shorthand's pending substitution). Invalid at computed-value time: unset.
        if property == "font" {
            for longhand in self.font_longhands_now(c, d, sink) {
                self.apply(c, parent, &longhand, sink, not_drawn, is_root_element);
            }
            return true;
        }

        // Inherited: the marks of open-quote and close-quote (`pseudo::quote_mark`), and what a line broken at a soft hyphen
        // ends with (`build::text_leaf_split`), as written, auto not recorded.
        if matches!(property, "quotes" | "hyphenate-character") {
            let mut value = d.value.trim().to_string();
            if has_substitution(&value) {
                value = self.substituted_for(property, &value, &c.custom);
            }
            let kept = match lower_invariant(value.trim()).as_str() {
                "auto" | "initial" => None,
                "none" if property == "quotes" => Some("none".to_string()),
                "inherit" | "unset" | "revert" | "revert-layer" | "match-parent" => parent.text_other.get(property).cloned(),
                _ if property == "hyphenate-character" && crate::hyphenate::character(&value).is_none() => return true,
                _ if value.trim_start().starts_with(['"', '\'']) => Some(value),
                _ => return true,
            };
            if c.text_other.get(property) != kept.as_ref() {
                let map = Rc::make_mut(&mut c.text_other);
                match kept {
                    Some(kept) => map.insert(property.into(), kept),
                    None => map.remove(property),
                };
            }
            return true;
        }
        if property == super::compute::FONT_RESET {
            let inherits = d.value != "initial";
            for name in super::compute::FONT_RESET_PROPERTIES {
                let kept = if inherits { parent.text_other.get(name) } else { None };
                if c.text_other.get(name) != kept {
                    let kept = kept.cloned();
                    let map = Rc::make_mut(&mut c.text_other);
                    match kept {
                        Some(kept) => map.insert(name.to_string(), kept),
                        None => map.remove(name),
                    };
                }
            }
            return true;
        }
        if kept_as_written(property) {
            let mut value = d.value.trim().to_string();
            if has_substitution(&value) {
                value = self.substituted_for(property, &value, &c.custom).trim().to_string();
            }
            // (Of font-variant's other words, those of its ligatures are read too: `build::unligated`.)
            let name = if property == "font-variant" { "font-variant-numeric" } else { property };
            if property == "font-variant" {
                let lower = lower_invariant(&value);
                let caps = |w: &str| w.ends_with("-caps") || w == "unicase";
                let alternates = |w: &str| w.ends_with(')') || w == "historical-forms";
                for (name, takes) in [("font-variant-caps", &caps as &dyn Fn(&str) -> bool), ("font-variant-alternates", &alternates)] {
                    let own = match lower.as_str() {
                        "inherit" | "unset" | "revert" | "revert-layer" => parent.text_other.get(name).cloned(),
                        v => Some(crate::values::words(v).into_iter().filter(|w| takes(w)).collect::<Vec<_>>().join(" ")).filter(|own| !own.is_empty()),
                    };
                    if c.text_other.get(name) != own.as_ref() {
                        let map = Rc::make_mut(&mut c.text_other);
                        match own {
                            Some(own) => map.insert(name.to_string(), own),
                            None => map.remove(name),
                        };
                    }
                }
            }
            let kept = match lower_invariant(&value).as_str() {
                "inherit" | "unset" | "revert" | "revert-layer" => parent.text_other.get(name).cloned(),
                "" | "initial" | "normal" => None,
                _ => Some(value),
            };
            if c.text_other.get(name) != kept.as_ref() {
                let map = Rc::make_mut(&mut c.text_other);
                match kept {
                    Some(kept) => map.insert(name.to_string(), kept),
                    None => map.remove(name),
                };
            }
            return true;
        }
        if matches!(property, "counter-reset" | "counter-increment" | "counter-set") {
            let mut counter = d.value.trim().to_string();
            if has_substitution(&counter) {
                counter = self.substituted_for(property, &counter, &c.custom);
            }
            let kept = match lower_invariant(&counter).as_str() {
                "none" | "initial" | "unset" | "revert" | "revert-layer" => None,
                "inherit" => match property {
                    "counter-reset" => parent.counter_reset.clone(),
                    "counter-increment" => parent.counter_increment.clone(),
                    _ => parent.counter_set.clone(),
                },
                _ => Some(counter),
            };
            match property {
                "counter-reset" => c.counter_reset = kept,
                "counter-increment" => c.counter_increment = kept,
                _ => c.counter_set = kept,
            }
            return true;
        }
        // The root's overscroll-behavior on the y axis is the viewport's (its elastic band past an end); it moves no box.
        if is_root_element && matches!(property, "overscroll-behavior" | "overscroll-behavior-y" | "overscroll-behavior-block") {
            let mut value = d.value.trim().to_string();
            if has_substitution(&value) {
                value = self.substituted_for(property, &value, &c.custom);
            }
            if let Some(y) = super::Overscroll::parse_y(&value, property == "overscroll-behavior") {
                self.root_overscroll_y = y;
            }
            return true;
        }
        if is_root_element && matches!(property, "window-border" | "window-border-inactive" | "window-radius") {
            let mut value = d.value.trim().to_string();
            if has_substitution(&value) {
                value = self.substituted_for(property, &value, &c.custom);
            }
            let lower = lower_invariant(&value);
            match property {
                "window-border" => {
                    if let Some(rgba) = super::paint::parse_color(&lower) {
                        self.root_window_border.active = Some(rgba);
                    }
                }
                "window-border-inactive" => {
                    if let Some(rgba) = super::paint::parse_color(&lower) {
                        self.root_window_border.inactive = Some(rgba);
                    }
                }
                _ => {
                    if let Some(r) = parse_window_radius(&lower) {
                        self.root_window_border.radius = Some(r);
                    }
                }
            }
            return true;
        }
        false
    }

    /// `property`'s value with its substitutions done; `unset` when one cannot be, or when it is then none of the property's.
    fn substituted_for(&mut self, property: &str, value: &str, custom: &CustomProperties) -> String {
        self.substitute(value, custom, 0).filter(|value| !super::facts::refused(property, value.trim())).unwrap_or_else(|| "unset".into())
    }

    /// Replaces every `var(--name, fallback)`, `env(name, fallback)` and `attr(name, fallback)`; None when one cannot be
    /// (no value, no fallback, a cycle), or when an attribute's value would be in an address.
    pub(crate) fn substitute(&mut self, value: &str, custom: &CustomProperties, depth: i32) -> Option<String> {
        self.substitute_any(value, custom, depth, &mut Expansion::default()).and_then(for_property)
    }

    /// The custom properties of an element of an inline svg, which is not computed as one with a box is: what the cascade
    /// gives it (`declared`) over those of its parent (`inherited`), the same layer where it has none of its own.
    pub(super) fn custom_over(&mut self, element: crate::html::ElementId, inherited: &Rc<CustomProperties>, declared: &[crate::cascade::Cascaded]) -> Rc<CustomProperties> {
        let mut own = CustomValues::new();
        // (Those that do not inherit, where its parent has another value than their initial one.)
        if !self.cascade.registered.is_empty() {
            let all = self.cascade.registered_names();
            for (name, r) in inherited.away(all).iter().map(|&i| &all[i as usize]) {
                own.insert(name.clone(), r.initial.as_deref().map(CustomValue::new));
            }
        }
        let held = self.current_element.replace(element);
        for d in declared.iter().map(|d| &d.declaration).filter(|d| d.property.starts_with("--")) {
            let value = d.value.trim();
            let registered = self.cascade.registered.get(&d.property).cloned();
            let initial = || registered.as_ref().and_then(|r| r.initial.as_deref().map(CustomValue::new));
            let inherits = registered.as_ref().is_none_or(|r| r.inherits);
            let now = match lower_invariant(value).as_str() {
                "initial" => initial(),
                "inherit" | "unset" | "revert" | "revert-layer" if inherits => {
                    own.remove(d.property.as_str());
                    continue;
                }
                "inherit" => inherited.value(&d.property).cloned(),
                "unset" | "revert" | "revert-layer" => initial(),
                _ if reads_attribute(value) => self.substitute_attributes(value),
                _ => Some(CustomValue::new(value)),
            };
            own.insert(d.property.as_str().into(), now);
        }
        self.current_element = held;
        if own.is_empty() { inherited.clone() } else { self.custom_layer(inherited, own) }
    }

    /// A custom property's value as its element declares it, its `attr()`s replaced: they are of that element (its
    /// `var()`s are read in the layer it is declared in).
    fn substitute_attributes(&mut self, value: &str) -> Option<CustomValue> {
        let mut only = Expansion { attributes_only: true, ..Expansion::default() };
        let (text, taint) = self.substitute_any(value, &CustomProperties::default(), 0, &mut only)?;
        Some(CustomValue { text: text.into(), taint })
    }

    /// `substitute`, with what the value holds of the attributes.
    fn substitute_any(&mut self, value: &str, custom: &CustomProperties, depth: i32, x: &mut Expansion) -> Option<(String, Taint)> {
        let (area, width) = (self.options.titlebar_area, self.viewport_width);
        let (mut sized, mut attributes, mut siblings, mut follows_scheme, mut contained) = (false, false, false, false, false);
        let (dom, element, xhtml) = (&self.dom, self.current_element, self.options.xhtml);
        x.functions = self.cascade.functions.clone();
        let result = substitute_in(value, custom, depth, x, &mut |from| match from {
            Outside::Environment(name) => {
                let value = environment(name, area, width);
                sized |= value.is_some() && (name.starts_with("titlebar-area-") || name.starts_with("safe-area-"));
                value.map(|v| (v, Taint::Clean))
            }
            Outside::Attribute(reference) => {
                attributes = true;
                attribute_value(dom, element?, reference, xhtml)
            }
            Outside::Siblings(what) => {
                siblings = true;
                Some((crate::selector::among_siblings(dom, element?)?[what].to_string(), Taint::Clean))
            }
            other => {
                if let Outside::Media(query) = other {
                    sized = true;
                    follows_scheme |= query.contains("scheme");
                }
                contained |= matches!(other, Outside::Container(_));
                self.of_the_page(other)
            }
        });
        if follows_scheme && self.options.states {
            self.scheme_elements.extend(self.current_element);
        }
        self.reads_attributes |= attributes || siblings;
        if siblings {
            self.sibling_readers.extend(self.current_element);
        }
        // The title bar area's width follows the viewport's, the safe area turns with the screen, and a media query asks of
        // both: the element is restyled with the viewport.
        if sized {
            self.uses_viewport = true;
        }
        // (With its container too, as what is sized in its units.)
        if contained {
            self.uses_viewport = true;
            self.container_units.extend(self.current_element);
        }
        result
    }

    /// `substitute` for what is not restyled with the viewport (a selection's colours, scrollbars' parts).
    pub(crate) fn substitute_static(&self, value: &str, custom: &CustomProperties, depth: i32) -> Option<String> {
        self.substitute_static_any(value, custom, depth).and_then(for_property)
    }

    /// `substitute_static`, with what the value holds of the attributes.
    pub(super) fn substitute_static_any(&self, value: &str, custom: &CustomProperties, depth: i32) -> Option<(String, Taint)> {
        let (area, width) = (self.options.titlebar_area, self.viewport_width);
        let mut x = Expansion { functions: self.cascade.functions.clone(), ..Expansion::default() };
        substitute_in(value, custom, depth, &mut x, &mut |from| match from {
            Outside::Environment(name) => environment(name, area, width).map(|v| (v, Taint::Clean)),
            Outside::Attribute(_) => None,
            Outside::Siblings(what) => as_written(what),
            other => self.of_the_page(other),
        })
    }

    /// What the conditions of an `if()` and the types of a function's values ask of the page.
    fn of_the_page(&self, from: Outside) -> Option<(String, Taint)> {
        let pixels = |number: f64, unit: &str| match unit.to_ascii_lowercase().as_str() {
            "em" => Some(number * self.font_now),
            "rem" => Some(number * self.root_font_size),
            unit => self.cascade.media_unit(number, unit),
        };
        let told = match from {
            Outside::Media(query) => (self.cascade.evaluate(query) == Some(true)).then(String::new),
            Outside::Container(query) => {
                let element = self.current_element?;
                self.cascade.container_holds(&self.dom, element, self.of_pseudo, std::slice::from_ref(query)).then(String::new)
            }
            Outside::Length(number, unit) => pixels(number, unit).map(|px| format!("{}px", crate::values::format(px))),
            Outside::Typed(name, value) => self.cascade.registered.get(name).and_then(|r| {
                let lengths = crate::values::replace_unit_numbers(value, &mut |n, unit| Some(format!("{}px", crate::values::format(pixels(number(n)?, unit)?))));
                r.syntax.compute(&resolve_math(&lengths))
            }),
            Outside::Initial(name) => self.cascade.registered.get(name).and_then(|r| r.initial.clone()),
            _ => None,
        };
        told.map(|text| (text, Taint::Clean))
    }

    /// An element's custom properties: its own declarations over what it inherits, the same layer as before when they
    /// are the same over the same layer (an element restyled keeps it: what inherits from it compares equal at once).
    pub(crate) fn custom_layer(&mut self, inherited: &Rc<CustomProperties>, own: CustomValues) -> Rc<CustomProperties> {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::BuildHasher::build_hasher(&crate::fast::Seeded::default());
        (Rc::as_ptr(inherited) as usize).hash(&mut h);
        own.hash(&mut h);
        let key = h.finish();
        let over = |layer: &CustomProperties| match layer.inherited() {
            Some(i) => Rc::ptr_eq(i, CustomProperties::base(inherited)),
            None => inherited.is_empty(),
        };
        if let Some(found) = self.custom_layers.get(&key).and_then(|v| v.iter().find(|l| *l.own() == own && over(l))) {
            return found.clone();
        }
        // Layers no element has any more go with the table, now and then.
        if self.custom_layers.len() >= 4096 {
            self.custom_layers.clear();
        }
        let layer = Rc::new(CustomProperties::over(inherited, own));
        self.custom_layers.entry(key).or_default().push(layer.clone());
        layer
    }

    /// A length in viewport units: the element being computed depends on the viewport's size.
    fn viewport_px(&mut self, px: f64) -> f64 {
        self.uses_viewport = true;
        px
    }

    /// Relative and absolute units in pixels: em, rem, ex and ch (in Ahem), lh, viewport units, cm, in, pt…, in the
    /// multiples of the element's zoom (CSS Viewport 1 §5: `font_size` and the line height are already, `rem_size` is
    /// the root's font size out of the root's zoom).
    pub(crate) fn resolve_units(&mut self, value: &str, font_size: f64, rem_size: f64, c: &Computed) -> String {
        self.resolve_units_lh(value, font_size, rem_size, c, c)
    }

    /// [`Self::resolve_units`], `lh` the line height of `lined` (in font-size and line-height, the parent's: CSS
    /// Values 4 §6.1.1).
    fn resolve_units_lh(&mut self, value: &str, font_size: f64, rem_size: f64, c: &Computed, lined: &Computed) -> String {
        let zoom = c.zoom as f64;
        let scaled;
        let value = if zoom == 1.0 || self.units_resolved {
            value
        } else {
            scaled = scale_px(value, zoom);
            &scaled
        };
        if value.strip_suffix("px").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.'))) {
            return value.to_owned();
        }
        if !value.bytes().any(|b| b.is_ascii_digit()) {
            return value.to_owned();
        }
        let ahem = first_family(&c.font_family) == "ahem" && !c.text_other.contains_key("font-size-adjust");
        let (vw, vh) = (self.viewport_width, self.viewport_height);
        // Less the viewport's permanent scrollbars (CSS Values 4 §6.1.2).
        let (across, down) = self.viewport_bars;
        let shown = move |(w, h): (f64, f64)| ((w - across).max(0.0), (h - down).max(0.0));
        let face = std::cell::OnceCell::new();
        let metrics = self.options.font_metrics.clone();
        let math_font = self.options.math_font.clone();
        let root = self.root_text.clone();
        let mut uses = false;
        let mut by_container = false;
        let out = replace_unit_numbers(value, &mut |n, unit| {
            let n = parse_double(n)?;
            let face_of = || face.get_or_init(|| self.face_of(c)).clone();
            let px = match unit {
                "em" => Some(n * font_size),
                "rem" => Some(n * rem_size * zoom),
                "ex" if ahem => Some(n * font_size * 0.8),
                // The font's x-height, a math font's its own reader's (MathML Core's mtd padding is 0.5ex); half an em
                // where it says none (CSS Values 4 §6.1.1). A length in ex was dropped with any other font before
                // (sqlite.org's menu had no padding).
                "ex" => math_font
                    .as_ref()
                    .and_then(|m| m(&face_of()))
                    .filter(|m| m.x_height > 0)
                    .map(|m| m.x_height as f64 / m.units_per_em as f64)
                    .or_else(|| crate::site::x_height(&face_of()))
                    .or(Some(0.5))
                    .map(|x| n * font_size * x),
                "ch" if ahem => Some(n * font_size),
                "ch" if upright_font(c) => crate::site::upright(&face_of(), font_size).map(|(advance, _)| n * advance),
                "ch" => metrics.as_ref().and_then(|m| m(&face_of(), font_size)).map(|f| n * f.0),
                "lh" if lined.line_height_kind == LineHeightKind::Normal => {
                    // (The parent's, out of the element's zoom: its font's line spacing at its own size, rounded, then zoomed.)
                    let face = if std::ptr::eq(lined, c) { face_of() } else { self.face_of(lined) };
                    let r = (c.zoom / lined.zoom) as f64;
                    metrics.as_ref().and_then(|m| m(&face, lined.font_size / r)).map(|f| n * f.1 * r)
                }
                "lh" if lined.line_height_kind == LineHeightKind::Number => Some(n * lined.line_height * lined.font_size),
                "lh" if lined.line_height_kind == LineHeightKind::Length => Some(n * lined.line_height),
                "cap" if ahem => Some(n * font_size * 0.8),
                "cap" => Some(n * font_size * crate::site::cap_height(&face_of()).unwrap_or(0.8)),
                // Down a vertical line, where 水 stands upright, its advance is an em.
                "ic" if vertical_text(c) => Some(n * font_size),
                "ic" => Some(n * font_size * crate::site::water_advance(&face_of()).unwrap_or(1.0)),
                "rlh" | "rex" | "rch" | "rcap" | "ric" => {
                    let root = root.as_deref().unwrap_or(c);
                    let (face, size) = (self.face_of(root), root.font_size / root.zoom as f64);
                    let ahem = first_family(&root.font_family) == "ahem" && !root.text_other.contains_key("font-size-adjust");
                    let one = match unit {
                        "rlh" => match root.line_height_kind {
                            LineHeightKind::Normal => metrics.as_ref().and_then(|m| m(&face, size))?.1,
                            LineHeightKind::Number => root.line_height * size,
                            _ => root.line_height / root.zoom as f64,
                        },
                        "rch" if ahem => size,
                        "rch" if upright_text(root) => crate::site::upright(&face, size)?.0,
                        "rch" => metrics.as_ref().and_then(|m| m(&face, size))?.0,
                        "ric" if vertical_text(root) => size,
                        "ric" => size * crate::site::water_advance(&face).unwrap_or(1.0),
                        _ if ahem => size * 0.8,
                        "rcap" => size * crate::site::cap_height(&face).unwrap_or(0.8),
                        _ => size * crate::site::x_height(&face).unwrap_or(0.5),
                    };
                    Some(n * one * zoom)
                }
                "vw" | "svw" | "lvw" | "dvw" | "vi" | "svi" | "lvi" | "dvi" | "vb" | "svb" | "lvb" | "dvb" | "vh" | "svh"
                | "lvh" | "dvh" | "svmin" | "lvmin" | "dvmin" | "svmax" | "lvmax" | "dvmax" => {
                    // CSS Values 4 §6.1.2: the small, large or dynamic viewport (`CompileOptions::small_viewport`), the
                    // UA-default units of the large one; i and b as horizontal-tb has them.
                    uses = true;
                    let (w, h) = shown(match unit.as_bytes()[0] {
                        b's' => self.options.small_viewport.unwrap_or((vw, vh)),
                        b'd' => (vw, vh),
                        _ => self.options.large_viewport.unwrap_or((vw, vh)),
                    });
                    let axis = unit.trim_start_matches(['s', 'l', 'd']);
                    Some(zoom * n / 100.0 * match axis {
                        "vw" | "vi" => w,
                        "vh" | "vb" => h,
                        "vmin" => w.min(h),
                        _ => w.max(h),
                    })
                }
                "cqw" | "cqh" | "cqi" | "cqb" | "cqmin" | "cqmax" => {
                    // CSS Conditional 5 §3: a percentage of its nearest container's size (an inline-size one answers
                    // the width only), else of the small viewport's.
                    uses = true;
                    by_container = true;
                    let (w, h) = self.query_size(matches!(unit, "cqh" | "cqb" | "cqmin" | "cqmax"));
                    Some(n / 100.0 * match unit {
                        "cqw" | "cqi" => w,
                        "cqh" | "cqb" => h,
                        "cqmin" => w.min(h),
                        _ => w.max(h),
                    })
                }
                "vmin" | "vmax" => {
                    uses = true;
                    let (w, h) = shown(self.options.large_viewport.unwrap_or((vw, vh)));
                    Some(zoom * n / 100.0 * if unit == "vmin" { w.min(h) } else { w.max(h) })
                }
                "in" => Some(zoom * n * 96.0),
                "cm" => Some(zoom * n * 96.0 / 2.54),
                "mm" => Some(zoom * n * 96.0 / 25.4),
                "q" => Some(zoom * n * 96.0 / 101.6),
                "pt" => Some(zoom * n * 96.0 / 72.0),
                "pc" => Some(zoom * n * 16.0),
                _ => None,
            };
            px.map(|p| format!("{}px", format(p)))
        });
        if uses {
            self.viewport_px(0.0);
        }
        if by_container {
            self.container_units.extend(self.current_element);
        }
        out
    }

    /// `apply_one` of a value `resolve_units` gave: what resolves its units again leaves its px as they are.
    fn apply_one_resolved(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str) -> bool {
        let held = std::mem::replace(&mut self.units_resolved, true);
        let applied = self.apply_one(c, parent, property, value);
        self.units_resolved = held;
        applied
    }

    /// One declaration (lower case, units resolved) applied to the computed values; false when it cannot be compiled.
    pub(super) fn apply_one(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str) -> bool {
        let parts: Vec<&str> = value.split(' ').filter(|p| !p.is_empty()).collect();
        macro_rules! set {
            ($target:expr, $value:expr) => {
                match $value {
                    Some(v) => {
                        $target = v;
                        true
                    }
                    None => false,
                }
            };
        }
        match property {
            "display" if value == "-webkit-box" || value == "-webkit-inline-box" => {
                c.legacy_box.get_or_insert_default().display = Some(value == "-webkit-inline-box");
                if c.list_item {
                    c.list_item = false;
                }
                true
            }
            "-webkit-box-orient" | "-webkit-box-direction" | "-webkit-box-pack" | "-webkit-box-align" | "-webkit-box-flex"
            | "-webkit-box-ordinal-group" | "-webkit-line-clamp" => legacy_box(c, property, value),
            "display" => {
                // list-item beside an outer or an inner type (CSS Display 3 §2.3), in any order.
                let list_item = parts.len() > 1 && parts.contains(&"list-item");
                let value = if list_item {
                    let others: Vec<&str> = parts.iter().copied().filter(|p| *p != "list-item").collect();
                    let outer = others.iter().filter(|p| matches!(**p, "block" | "inline")).count();
                    let inner = others.iter().filter(|p| matches!(**p, "flow" | "flow-root")).count();
                    if others.len() + 1 != parts.len() || outer + inner != others.len() || outer > 1 || inner > 1 {
                        return false;
                    }
                    match (others.contains(&"inline"), others.contains(&"flow-root")) {
                        (true, true) => "inline-block",
                        (true, false) => "inline",
                        (false, true) => "flow-root",
                        (false, false) => "list-item",
                    }
                } else {
                    value
                };
                // The outer type first, whichever way it is written (`grid inline`).
                let turned;
                let value = match parts[..] {
                    [inner, outer @ ("block" | "inline")] if !list_item => {
                        turned = format!("{outer} {inner}");
                        &turned
                    }
                    _ => value,
                };
                let ok = matches!(
                    value,
                    "block" | "flex" | "none" | "inline" | "inline-block" | "inline-flex" | "list-item" | "flow-root" | "block flex"
                        | "block flow" | "inline flow" | "inline flex" | "block flow-root" | "inline flow-root" | "flow" | "table" | "inline-table" | "block table" | "inline table" | "table-row-group"
                        | "table-header-group" | "table-footer-group" | "table-row" | "table-cell" | "table-caption"
                        | "table-column" | "table-column-group" | "grid" | "inline-grid" | "block grid" | "inline grid"
                        | "contents"
                        // MathML Core §3.1 (document ABI 42).
                        | "math" | "inline math" | "block math"
                );
                let ruby = match value {
                    "ruby" | "block ruby" | "inline ruby" => super::ruby::CONTAINER,
                    "ruby-text" => super::ruby::TEXT,
                    _ => 0,
                };
                if !ok && ruby == 0 {
                    return false;
                }
                if c.ruby != ruby {
                    c.ruby = ruby;
                }
                c.display = match value {
                    "ruby" | "inline ruby" | "ruby-text" => "inline",
                    "block ruby" => "block",
                    "block grid" => "grid",
                    "inline grid" => "inline-grid",
                    "block table" => "table",
                    "inline table" => "inline-table",
                    "block flex" => "flex",
                    "block flow" | "flow" => "block",
                    "inline flow" => "inline",
                    "inline flex" => "inline-flex",
                    "block flow-root" => "flow-root",
                    "inline flow-root" => "inline-block",
                    "math" | "inline math" => "inline-math",
                    "block math" => "block-math",
                    v => v,
                }
                .into();
                if c.list_item != (list_item && value != "list-item") {
                    c.list_item = !c.list_item;
                }
                if let Some(legacy) = &mut c.legacy_box {
                    legacy.display = None;
                }
                true
            }
            "position" => {
                // sticky: in flow, kept inside its scrollport by its insets (document ABI 30).
                if !matches!(value, "static" | "relative" | "absolute" | "fixed" | "sticky") {
                    return false;
                }
                c.position = value.into();
                c.is_fixed = value == "fixed";
                true
            }
            "margin-trim" => {
                let s = &mut c.style;
                if value == "none" {
                    s.margin_trim = UiMarginTrim::None;
                    return true;
                }
                if parts.len() == 1 && (value == "block" || value == "inline") {
                    s.margin_trim = if value == "block" { UiMarginTrim::Block } else { UiMarginTrim::Inline };
                    return true;
                }
                let mut trim = UiMarginTrim::None;
                for part in &parts {
                    let side = match *part {
                        "block-start" => UiMarginTrim::BlockStart,
                        "block-end" => UiMarginTrim::BlockEnd,
                        "inline-start" => UiMarginTrim::InlineStart,
                        "inline-end" => UiMarginTrim::InlineEnd,
                        _ => UiMarginTrim::None,
                    };
                    if side == UiMarginTrim::None || trim.has(side) {
                        return false;
                    }
                    trim |= side;
                }
                s.margin_trim = trim;
                true
            }
            "box-sizing" => {
                c.style.box_sizing = if value == "border-box" { UiBoxSizing::BorderBox } else { UiBoxSizing::ContentBox };
                value == "border-box" || value == "content-box"
            }
            "flex-direction" => set!(c.style.direction, crate::values::flex_direction(value)),
            "flex-wrap" => set!(c.style.wrap, crate::values::flex_wrap(value)),
            "flex-flow" => {
                let Some(flow) = crate::values::flex_flow(value) else { return false };
                (c.style.direction, c.style.wrap) = flow;
                true
            }
            "justify-content" => {
                // CSS safe (document ABI 48, LF_UI_ALIGN_SAFE): or-ed in by finish; unsafe is the default.
                let (safe, value) = overflow_position(value);
                c.safe = if safe { c.safe | SAFE_JUSTIFY } else { c.safe & !SAFE_JUSTIFY };
                let r = match value {
                    "flex-start" | "flow-start" | "start" | "normal" | "left" | "stretch" => Some(UiJustifyContent::FlexStart),
                    "flex-end" | "flow-end" | "end" | "right" => Some(UiJustifyContent::FlexEnd),
                    "center" => Some(UiJustifyContent::Center),
                    "space-between" => Some(UiJustifyContent::SpaceBetween),
                    "space-around" => Some(UiJustifyContent::SpaceAround),
                    "space-evenly" => Some(UiJustifyContent::SpaceEvenly),
                    _ => None,
                };
                c.set_logical(LOGICAL_JUSTIFY, matches!(value, "start" | "end" | "left" | "right"));
                c.justify_keyword = Some(value.to_string());
                set!(c.style.justify_content, r)
            }
            "align-items" => {
                let (safe, value) = overflow_position(value);
                c.safe = if safe { c.safe | SAFE_ITEMS } else { c.safe & !SAFE_ITEMS };
                c.set_logical(LOGICAL_ITEMS, matches!(value, "start" | "end" | "self-start" | "self-end"));
                c.set_side(crate::computed::ALIGN_ITEMS_SIDE, matches!(value, "self-start" | "self-end"));
                set!(c.style.align_items, align(value, false))
            }
            "align-self" => {
                let given = value;
                let (safe, value) = overflow_position(value);
                let stays = given.starts_with("unsafe ");
                c.safe = c.safe & !(SAFE_SELF | crate::computed::UNSAFE_SELF)
                    | if safe { SAFE_SELF } else { 0 }
                    | if stays { crate::computed::UNSAFE_SELF } else { 0 };
                c.set_logical(LOGICAL_SELF, matches!(value, "start" | "end" | "self-start" | "self-end"));
                c.set_side(crate::computed::ALIGN_SELF_SIDE, matches!(value, "self-start" | "self-end"));
                c.set_side(crate::computed::ALIGN_ANCHOR_CENTER, value == "anchor-center");
                // (`anchor-center` is `center` without a default anchor: Chromium 152, WPT css-align
                // `abspos/align-self-static-position-008`.)
                set!(c.style.align_self, align(if value == "anchor-center" { "center" } else { value }, true))
            }
            "align-content" => {
                let stays = value.starts_with("unsafe ");
                let (safe, value) = overflow_position(value);
                c.safe = c.safe & !(SAFE_CONTENT | UNSAFE_CONTENT)
                    | if safe { SAFE_CONTENT } else { 0 }
                    | if stays { UNSAFE_CONTENT } else { 0 };
                let r = match value {
                    "flex-start" | "flow-start" | "start" => Some(UiAlignContent::FlexStart),
                    "flex-end" | "flow-end" | "end" => Some(UiAlignContent::FlexEnd),
                    "center" => Some(UiAlignContent::Center),
                    "stretch" | "normal" => Some(UiAlignContent::Stretch),
                    "space-between" => Some(UiAlignContent::SpaceBetween),
                    "space-around" => Some(UiAlignContent::SpaceAround),
                    "space-evenly" => Some(UiAlignContent::SpaceEvenly),
                    // Content baselines (document ABI 48): Blink 158 takes baseline and first baseline here, not last
                    // baseline (css_parsing_utils.cc, ConsumeContentDistributionOverflowPosition, ConsumeFirstBaseline).
                    "baseline" | "first baseline" => Some(UiAlignContent::Baseline),
                    _ => None,
                };
                c.set_logical(LOGICAL_CONTENT, value == "start" || value == "end");
                set!(c.style.align_content, r)
            }
            // Each of the two values one alignment, `safe center` or `last baseline` included (document ABI 48).
            "place-content" => {
                // Blink 158 (shorthands_custom.cc, PlaceContent::ParseShorthand): one value is both, but a baseline alone
                // is align-content's, justify-content then start.
                let Some(groups) = crate::validity::alignment_groups(value) else { return false };
                let first = groups[0].as_str();
                let last = match groups.len() {
                    1 if first == "baseline" || first == "first baseline" => "start",
                    _ => groups[groups.len() - 1].as_str(),
                };
                self.apply_one(c, parent, "align-content", first)
                    && self.apply_one(c, parent, "justify-content", if last == "stretch" { "normal" } else { last })
            }
            "place-items" => {
                let Some(groups) = crate::validity::alignment_groups(value) else { return false };
                self.apply_one(c, parent, "align-items", &groups[0]) && self.apply_one(c, parent, "justify-items", &groups[groups.len() - 1])
            }
            "place-self" => {
                let Some(groups) = crate::validity::alignment_groups(value) else { return false };
                self.apply_one(c, parent, "align-self", &groups[0]) && self.apply_one(c, parent, "justify-self", &groups[groups.len() - 1])
            }
            "justify-items" => {
                c.justify_items_side = side_of(value);
                c.set_side(crate::computed::JUSTIFY_ITEMS_SIDE, value.ends_with("self-start") || value.ends_with("self-end"));
                set!(c.style.justify_items, justify(value, false))
            }
            "justify-self" => {
                c.justify_self_side = side_of(value);
                let anchor_center = value.ends_with("anchor-center");
                c.set_side(crate::computed::JUSTIFY_SELF_SIDE, value.ends_with("self-start") || value.ends_with("self-end"));
                c.set_side(crate::computed::JUSTIFY_ANCHOR_CENTER, anchor_center);
                // (As `align-self`'s: WPT css-align `abspos/justify-self-static-position-001`.)
                let centered;
                let value = if anchor_center {
                    centered = format!("{}center", &value[..value.len() - "anchor-center".len()]);
                    centered.as_str()
                } else {
                    value
                };
                set!(c.style.justify_self, justify(value, true))
            }
            "order" => set!(c.style.order, signed_int(value)),
            "flex-grow" => set!(c.style.grow, flex_factor(value).filter(|&g| g >= 0.0)),
            "flex-shrink" => set!(c.style.shrink, flex_factor(value).filter(|&g| g >= 0.0)),
            // content is auto's; the size keywords pass (document ABI 23).
            // content: the item's max-content size (CSS Flexbox §7.2.3 as Chromium sizes it).
            "flex-basis" => set!(c.style.basis, basis(value)),
            // calc() keeps its spaces: a shorthand of lengths is split outside parentheses (document ABI 41).
            "flex" => flex(&length_parts(value), &mut c.style, basis),
            "width" => set!(c.style.width, size(value, true)),
            "height" => set!(c.style.height, size(value, true)),
            "min-width" => set!(c.style.min_width, size(value, true)),
            "min-height" => set!(c.style.min_height, size(value, true)),
            "max-width" => set!(c.style.max_width, if value == "none" { Some(UiLength::Auto) } else { size(value, false) }),
            "max-height" => set!(c.style.max_height, if value == "none" { Some(UiLength::Auto) } else { size(value, false) }),
            "aspect-ratio" => {
                c.set_logical(RATIO_GIVEN, true);
                set!(c.style.aspect_ratio, ratio(value))
            }
            "gap" | "grid-gap" => {
                let parts = length_parts(value);
                if parts.is_empty() || parts.len() > 2 {
                    return false;
                }
                let (Some(row), Some(column)) = (gap(parts[0]), gap(parts[parts.len() - 1])) else { return false };
                (c.style.row_gap, c.style.column_gap) = (row, column);
                c.column_gap_normal = parts[parts.len() - 1] == "normal";
                true
            }
            "row-gap" | "grid-row-gap" => set!(c.style.row_gap, gap(value)),
            "column-gap" | "grid-column-gap" => {
                c.column_gap_normal = value == "normal";
                set!(c.style.column_gap, gap(value))
            }
            "margin" => edges(&length_parts(value), true, &mut c.style.margin),
            "padding" => edges(&length_parts(value), false, &mut c.style.padding),
            "inset" => edges(&length_parts(value), true, &mut c.style.inset),
            "margin-left" => edge(value, true, &mut c.style.margin, 0),
            "margin-top" => edge(value, true, &mut c.style.margin, 1),
            "margin-right" => edge(value, true, &mut c.style.margin, 2),
            "margin-bottom" => edge(value, true, &mut c.style.margin, 3),
            "margin-inline" | "margin-block" | "padding-inline" | "padding-block" | "inset-inline" | "inset-block" => {
                let parts = length_parts(value);
                if parts.is_empty() || parts.len() > 2 {
                    return false;
                }
                // Start then end, as their longhands map in the element's writing mode.
                let first = crate::values::logical_to_physical_in(&format!("{property}-start"), &c.writing_mode, &c.direction);
                let second = crate::values::logical_to_physical_in(&format!("{property}-end"), &c.writing_mode, &c.direction);
                self.apply_one(c, parent, &first, parts[0]) && self.apply_one(c, parent, &second, parts[parts.len() - 1])
            }
            "padding-left" => edge(value, false, &mut c.style.padding, 0),
            "padding-top" => edge(value, false, &mut c.style.padding, 1),
            "padding-right" => edge(value, false, &mut c.style.padding, 2),
            "padding-bottom" => edge(value, false, &mut c.style.padding, 3),
            "left" => edge(value, true, &mut c.style.inset, 0),
            "top" => edge(value, true, &mut c.style.inset, 1),
            "right" => edge(value, true, &mut c.style.inset, 2),
            "bottom" => edge(value, true, &mut c.style.inset, 3),
            "border-width" => {
                let zoom = c.zoom as f64;
                let Some(w) = four(&parts, |p| zoomed_border_width(p, zoom)) else { return false };
                (c.border_top, c.border_right, c.border_bottom, c.border_left) = (w[0], w[1], w[2], w[3]);
                true
            }
            "border-style" => {
                let Some(st) = four(&parts, |p| border_style(p).map(|v| if v { 1.0 } else { 0.0 })) else { return false };
                (c.styled_top, c.styled_right, c.styled_bottom, c.styled_left) = (st[0] > 0.0, st[1] > 0.0, st[2] > 0.0, st[3] > 0.0);
                true
            }
            "border" | "border-left" | "border-top" | "border-right" | "border-bottom" => {
                // A width, a style and a colour in any order; the ones left out are reset (medium, none).
                // (Not the numbers of a colour, `rgb(0 0 0 / 10%)`.)
                let mut width = 3.0 * c.zoom as f64;
                let mut styled = false;
                for part in length_parts(value) {
                    if let Some(visible) = border_style(part) {
                        styled = visible;
                    } else if let Some(w) = zoomed_border_width(part, c.zoom as f64) {
                        width = w;
                    }
                }
                if property == "border" || property == "border-left" {
                    (c.border_left, c.styled_left) = (width, styled);
                }
                if property == "border" || property == "border-top" {
                    (c.border_top, c.styled_top) = (width, styled);
                }
                if property == "border" || property == "border-right" {
                    (c.border_right, c.styled_right) = (width, styled);
                }
                if property == "border" || property == "border-bottom" {
                    (c.border_bottom, c.styled_bottom) = (width, styled);
                }
                true
            }
            "border-left-width" | "border-top-width" | "border-right-width" | "border-bottom-width" => {
                let Some(w) = zoomed_border_width(value, c.zoom as f64) else { return false };
                match property.as_bytes()[7] {
                    b'l' => c.border_left = w,
                    b't' => c.border_top = w,
                    b'r' => c.border_right = w,
                    _ => c.border_bottom = w,
                }
                true
            }
            "border-left-style" | "border-top-style" | "border-right-style" | "border-bottom-style" => {
                let Some(visible) = border_style(value) else { return false };
                match property.as_bytes()[7] {
                    b'l' => c.styled_left = visible,
                    b't' => c.styled_top = visible,
                    b'r' => c.styled_right = visible,
                    _ => c.styled_bottom = visible,
                }
                true
            }
            "overflow" => {
                if parts.is_empty() || parts.len() > 2 || parts.iter().any(|p| !is_overflow(p)) {
                    return false;
                }
                c.overflow_x = parts[0].into();
                c.overflow_y = parts[parts.len() - 1].into();
                true
            }
            "overflow-x" => {
                c.overflow_x = value.into();
                is_overflow(value)
            }
            "overflow-y" => {
                c.overflow_y = value.into();
                is_overflow(value)
            }
            "scrollbar-width" => {
                c.scrollbar_keyword = value.into();
                matches!(value, "auto" | "none" | "thin")
            }
            "scrollbar-gutter" => {
                // `both-edges` before or after `stable`, in any case.
                let words: Vec<String> = value.split_whitespace().map(str::to_ascii_lowercase).collect();
                let gutter = match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
                    ["auto"] => 0,
                    ["stable"] => lot48::OVERFLOW_GUTTER_STABLE,
                    ["stable", "both-edges"] | ["both-edges", "stable"] => lot48::OVERFLOW_GUTTER_STABLE | lot48::OVERFLOW_GUTTER_BOTH_EDGES,
                    _ => return false,
                };
                c.scrollbar_gutter = gutter;
                true
            }
            // font-size: math (MathML Core §4.5): the parent's scaled by the change of math-depth.
            "font-size" if value == "math" => {
                c.font_size = parent.font_size * self.math_scale_between(parent, c);
                true
            }
            // (Ten thousand pixels at most: Chromium's kMaximumAllowedFontSize.)
            "font-size" => set!(c.font_size, font_size(value, parent.font_size).map(|size| size.min(10_000.0))),
            "math-depth" => super::mathml::math_depth_of(value, parent, c),
            "math-style" | "math-shift" => {
                if !matches!(value, "normal" | "compact") {
                    return false;
                }
                if property == "math-style" {
                    c.math_compact = value == "compact";
                } else {
                    c.math_shift_compact = value == "compact";
                }
                true
            }
            "line-height" => {
                if value == "normal" {
                    (c.line_height_kind, c.line_height) = (LineHeightKind::Normal, 0.0);
                    return true;
                }
                if let Some(multiple) = number(value).filter(|&m| m >= 0.0) {
                    (c.line_height_kind, c.line_height) = (LineHeightKind::Number, multiple);
                    return true;
                }
                if let Some(percent) = value.strip_suffix('%').and_then(number).filter(|&p| p >= 0.0) {
                    (c.line_height_kind, c.line_height) = (LineHeightKind::Length, percent / 100.0 * c.font_size);
                    return true;
                }
                let of_font = || value.contains('%').then(|| crate::values::math_pixels(value, c.font_size)).flatten();
                if let Some(p) = px(value).or_else(of_font).filter(|&p| p >= 0.0) {
                    (c.line_height_kind, c.line_height) = (LineHeightKind::Length, p);
                    return true;
                }
                false
            }
            "font-family" => {
                c.font_family = value.into();
                true
            }
            "font-weight" => {
                c.font_weight = match value {
                    "normal" => 400,
                    "bold" => 700,
                    "bolder" => {
                        if parent.font_weight < 350 {
                            400
                        } else if parent.font_weight < 550 {
                            700
                        } else {
                            900
                        }
                    }
                    "lighter" => {
                        if parent.font_weight < 550 {
                            100
                        } else if parent.font_weight < 750 {
                            400
                        } else {
                            700
                        }
                    }
                    // (The faces go by whole weights: a fraction is the nearest one.)
                    _ => number(value).filter(|w| (1.0..=1000.0).contains(w)).map_or(-1, |w| w.round() as i32),
                };
                c.font_weight > 0
            }
            "font-style" => {
                c.font_style = match value.strip_prefix("oblique ") {
                    None => value.into(),
                    // (Straight: `normal`, as Chromium has it.)
                    Some(angle) => match crate::registered::angle(angle.trim()) {
                        Some(0.0) => "normal".into(),
                        Some(degrees) if degrees.abs() <= 90.0 => format!("oblique {}deg", crate::motion::css_number(degrees)).into(),
                        _ => return false,
                    },
                };
                value == "normal" || value == "italic" || value.starts_with("oblique")
            }
            "font-stretch" => text(c, property, value, &["normal", "100%"]),
            "letter-spacing" => {
                if value == "normal" {
                    c.letter_spacing = 0.0;
                    return text(c, property, "0", &["0"]);
                }
                // (The least or the most of a share and a length: of the font's size, known here.)
                let pixels = (value.contains('%') && ["min(", "max(", "clamp("].iter().any(|f| value.contains(f)))
                    .then(|| crate::values::resolve_math(&super::paint::percents_of(value, c.font_size)));
                let value = pixels.as_deref().unwrap_or(value);
                let share = value.strip_suffix('%').filter(|_| !value.contains('(')).and_then(|share| share.parse::<f64>().ok());
                let parts = share.map(|share| (0.0, share)).or_else(|| px(value).map(|px| (px, 0.0))).or_else(|| crate::values::pixels_and_percent(value));
                let Some((px, share)) = parts else { return false };
                c.letter_spacing = px;
                text(c, property, &share.to_string(), &["0", "-0"])
            }
            "text-align" => {
                // -webkit-match-parent (Bootstrap's th): the parent's alignment, its start and end taken in the parent's
                // direction (Chromium's ComputedStyle::MatchParent).
                if value == "-webkit-match-parent" {
                    c.text_align = match parent.text_align.as_str() {
                        "start" => if parent.direction == "rtl" { "right" } else { "left" }.into(),
                        "end" => if parent.direction == "rtl" { "left" } else { "right" }.into(),
                        _ => parent.text_align.clone(),
                    };
                    return true;
                }
                if value.starts_with("-webkit-") && !matches!(value, "-webkit-center" | "-webkit-left" | "-webkit-right") {
                    return false;
                }
                c.text_align = value.into();
                true
            }
            "direction" => {
                // Laid out by the core (document ABI 27): every node carries it (text_direction, see finish).
                if !matches!(value, "ltr" | "rtl") {
                    return false;
                }
                c.direction = value.into();
                true
            }
            "writing-mode" => {
                // Laid out by the core (document ABI 25); the SVG 1.1 names as Chromium reads them.
                if c.text_other.contains_key(UPRIGHT_FONT) {
                    std::rc::Rc::make_mut(&mut c.text_other).remove(UPRIGHT_FONT);
                }
                c.writing_mode = match value {
                    "lr" | "lr-tb" | "rl" | "rl-tb" => "horizontal-tb".into(),
                    "tb-rl" | "tb" => "vertical-rl".into(),
                    _ => value.into(),
                };
                matches!(&*c.writing_mode, "horizontal-tb" | "vertical-rl" | "vertical-lr" | "sideways-rl" | "sideways-lr")
            }
            "white-space" => {
                let Some(read) = crate::validity::white_space(value) else { return false };
                c.white_space = read.into();
                true
            }
            // The longhands of `white-space`, which holds both (CSS Text 4 §3), and the shorthand of one of them and of
            // text-wrap-style (§6.1), which a wrapped line keeps.
            "white-space-collapse" => {
                let (_, unwrapped) = crate::validity::white_space_parts(&c.white_space);
                c.white_space = crate::validity::white_space_of(value, unwrapped).into();
                matches!(value, "collapse" | "preserve" | "preserve-breaks" | "break-spaces")
            }
            "text-wrap" | "text-wrap-mode" => {
                let (collapse, _) = crate::validity::white_space_parts(&c.white_space);
                let words = value.split_whitespace();
                c.white_space = crate::validity::white_space_of(collapse, words.clone().any(|word| word == "nowrap")).into();
                if property == "text-wrap" {
                    let style = words.clone().find(|word| matches!(*word, "balance" | "pretty" | "stable")).unwrap_or("auto");
                    text(c, "text-wrap-style", style, &["auto"]);
                }
                words.clone().all(|word| matches!(word, "wrap" | "nowrap" | "balance" | "pretty" | "stable" | "auto"))
            }
            "grid-template-columns" | "grid-template-rows" => {
                let tracks = if value == "none" { None } else { super::grid::tracks(value, false) };
                if value != "none" && tracks.is_none() {
                    return false;
                }
                if property == "grid-template-columns" {
                    c.grid_columns = tracks;
                } else {
                    c.grid_rows = tracks;
                }
                true
            }
            "grid-template-areas" => {
                c.grid_areas = if value == "none" { None } else { super::grid::areas(value) };
                value == "none" || c.grid_areas.is_some()
            }
            "grid-template" => {
                let Some((rows, columns, areas)) = super::grid::template(value) else { return false };
                (c.grid_rows, c.grid_columns, c.grid_areas) = (rows, columns, areas);
                true
            }
            "grid-auto-columns" | "grid-auto-rows" => {
                let Some(tracks) = super::grid::tracks(value, true) else { return false };
                if property == "grid-auto-columns" {
                    c.grid_auto_columns = Some(tracks);
                } else {
                    c.grid_auto_rows = Some(tracks);
                }
                true
            }
            "grid-auto-flow" => {
                let mut flow = UiGridFlow::Row;
                for part in &parts {
                    match *part {
                        "column" => flow |= UiGridFlow::Column,
                        "dense" => flow |= UiGridFlow::Dense,
                        "row" => {}
                        _ => return false,
                    }
                }
                c.grid_flow = flow;
                true
            }
            "grid-row-start" | "grid-row-end" | "grid-column-start" | "grid-column-end" => {
                let Some(line) = super::grid::line(value) else { return false };
                match property {
                    "grid-row-start" => c.grid_row_start = line,
                    "grid-row-end" => c.grid_row_end = line,
                    "grid-column-start" => c.grid_column_start = line,
                    _ => c.grid_column_end = line,
                }
                true
            }
            "grid-row" | "grid-column" => {
                let ends: Vec<&str> = value.split('/').collect();
                if ends.len() > 2 {
                    return false;
                }
                let Some(start) = super::grid::line(ends[0].trim()) else { return false };
                let mut end = super::grid::omitted(&start);
                if ends.len() == 2 {
                    let Some(given) = super::grid::line(ends[1].trim()) else { return false };
                    end = given;
                }
                if property == "grid-row" {
                    (c.grid_row_start, c.grid_row_end) = (start, end);
                } else {
                    (c.grid_column_start, c.grid_column_end) = (start, end);
                }
                true
            }
            "grid-area" => {
                let values: Vec<&str> = value.split('/').collect();
                if values.len() > 4 {
                    return false;
                }
                let lines: Vec<Option<GridLine>> = values.iter().map(|v| super::grid::line(v.trim())).collect();
                if lines.iter().any(Option::is_none) {
                    return false;
                }
                let lines: Vec<GridLine> = lines.into_iter().map(Option::unwrap).collect();
                let row_start = lines[0].clone();
                let column_start = if lines.len() > 1 { lines[1].clone() } else { super::grid::omitted(&row_start) };
                let row_end = if lines.len() > 2 { lines[2].clone() } else { super::grid::omitted(&row_start) };
                let column_end = if lines.len() > 3 { lines[3].clone() } else { super::grid::omitted(&column_start) };
                (c.grid_row_start, c.grid_column_start, c.grid_row_end, c.grid_column_end) = (row_start, column_start, row_end, column_end);
                true
            }
            "grid" => {
                if value == "none" {
                    (c.grid_rows, c.grid_columns, c.grid_areas, c.grid_auto_rows, c.grid_auto_columns, c.grid_flow) =
                        (None, None, None, None, None, UiGridFlow::Row);
                    return true;
                }
                let Some(g) = super::grid::shorthand(value) else { return false };
                (c.grid_rows, c.grid_columns, c.grid_areas, c.grid_auto_rows, c.grid_auto_columns, c.grid_flow) = g;
                true
            }
            "table-layout" => {
                c.style.table_layout = if value == "fixed" { UiTableLayout::Fixed } else { UiTableLayout::Auto };
                value == "auto" || value == "fixed"
            }
            "border-collapse" => {
                c.border_collapse = value == "collapse";
                value == "separate" || value == "collapse"
            }
            "caption-side" => {
                c.caption_bottom = value == "bottom" || value == "block-end";
                true
            }
            "border-spacing" => {
                let spacing: Vec<&str> = value.split(' ').filter(|p| !p.is_empty()).collect();
                if spacing.is_empty() || spacing.len() > 2 {
                    return false;
                }
                let Some(across) = px(spacing[0]).filter(|&a| a >= 0.0) else { return false };
                let mut down = across;
                if spacing.len() == 2 {
                    match px(spacing[1]).filter(|&d| d >= 0.0) {
                        Some(d) => down = d,
                        None => return false,
                    }
                }
                (c.border_spacing_x, c.border_spacing_y) = (across, down);
                true
            }
            "vertical-align" => {
                let keyword = match value {
                    "baseline" => Some(UiVerticalAlign::Baseline),
                    "sub" => Some(UiVerticalAlign::Sub),
                    "super" => Some(UiVerticalAlign::Super),
                    "text-top" => Some(UiVerticalAlign::TextTop),
                    "text-bottom" => Some(UiVerticalAlign::TextBottom),
                    "middle" => Some(UiVerticalAlign::Middle),
                    "top" => Some(UiVerticalAlign::Top),
                    "bottom" => Some(UiVerticalAlign::Bottom),
                    _ => None,
                };
                if let Some(a) = keyword {
                    c.style.set_vertical_align(a, 0.0);
                    return true;
                }
                if let Some(p) = value.strip_suffix('%').and_then(number) {
                    c.style.set_vertical_align(UiVerticalAlign::Percent, p);
                    return true;
                }
                if let Some(shift) = px(value) {
                    c.style.set_vertical_align(UiVerticalAlign::Length, shift);
                    return true;
                }
                // A calculation with a percentage: of the box's own line height (CSS 2.1 §10.8.1), known here.
                let line = |c: &Computed| match c.line_height_kind {
                    LineHeightKind::Number => c.line_height * c.font_size,
                    LineHeightKind::Length => c.line_height,
                    LineHeightKind::Normal => self.list_line_height(c),
                };
                if let Some(shift) = crate::values::calc_length(value).and_then(|sum| sum.resolve(line(c))) {
                    c.style.set_vertical_align(UiVerticalAlign::Length, shift);
                    return true;
                }
                false
            }
            // Inherited; auto and normal both kern (Edge 158), so only none is recorded (document ABI 39).
            "font-kerning" => text(c, property, value, &["auto", "normal"]),
            // Inherited: a variable font's opsz at the size (auto) or not, and its axes as given (`compute::face_of`).
            "font-optical-sizing" => text(c, property, value, &["auto"]),
            "font-variation-settings" => text(c, property, value, &["normal"]),
            // Inherited: how large its glyphs are for the font size, by one of the font's measures (`compute::face_of`).
            "font-size-adjust" => {
                let value = value.strip_prefix("ex-height").map_or(value, str::trim_start);
                (value == "none" || crate::var_instance::size_adjust(value).is_some()) && text(c, property, value, &["none"])
            }
            // Inherited: whether a bold or an italic the family lacks is made (`compute::weighted_face_of`), or a small
            // capital (`small_caps`).
            "font-synthesis-weight" | "font-synthesis-style" | "font-synthesis-small-caps" => text(c, property, value, &["auto"]),
            "font-synthesis" => {
                for (longhand, word) in [("font-synthesis-weight", "weight"), ("font-synthesis-style", "style"), ("font-synthesis-small-caps", "small-caps")] {
                    let kept = value.split_ascii_whitespace().any(|w| w == word);
                    text(c, longhand, if kept { "auto" } else { "none" }, &["auto"]);
                }
                true
            }
            // Inherited (document ABI 48, text_align's bits 8 to 11): the keyword as written, auto not recorded; left and
            // right are resolved with the direction where it is written (`build::text_align_of`).
            "text-align-last" => text(c, property, value, &["auto"]),
            "text-autospace" if matches!(value, "normal" | "no-autospace") => text(c, property, value, &["no-autospace"]),
            // Inherited: how a block container's lines are scaled to their room (`build::text_fit_of`), none not recorded.
            "text-fit" => text(c, property, value, &["none"]),
            "text-justify" if matches!(value, "auto" | "none" | "inter-word" | "inter-character" | "distribute") => text(c, property, value, &["auto"]),
            // Inherited: whether the system's font smoothing makes its strokes heavier (macOS), which auto and
            // subpixel-antialiased leave on (`build::unsmoothed`).
            "-webkit-font-smoothing" => text(c, property, value, &["auto", "subpixel-antialiased"]),
            // Inherited: how vertical lines set their characters (text_flags bits 16 and 17), mixed not recorded.
            "text-orientation" => text(c, property, value, &["mixed"]),
            // Inherited: the tab stops of a text that keeps its tabs (`build::tab_size_of`), 8 not recorded.
            "tab-size" => text(c, property, value, &["8"]),
            // Inherited: a text set across its vertical line (`combine.rs`), none not recorded.
            "text-combine-upright" => text(c, property, value, &["none"]),
            "-webkit-text-combine" => text(c, "text-combine-upright", if value == "horizontal" { "all" } else { "none" }, &["none"]),
            // Read for its natural size (`natural_size`).
            "image-orientation" => {
                if value == "none" || c.text_other.contains_key(property) {
                    text(c, property, value, &["from-image", "initial"]);
                }
                true
            }
            // Inherited: where words are hyphenated (`build`), manual (at the soft hyphens) not recorded.
            "hyphens" => text(c, property, value, &["manual"]),
            "hyphenate-limit-chars" if crate::hyphenate::limits(value).is_some() => text(c, property, value, &["auto"]),
            // Inherited: how a ruby's annotations stand by their bases (`ruby.rs`), the initial values not recorded.
            "ruby-align" if matches!(value, "start" | "center" | "space-between" | "space-around") => text(c, property, value, &["space-around"]),
            "ruby-position" if matches!(value, "over" | "under") => text(c, property, value, &["over"]),
            "ruby-overhang" if matches!(value, "auto" | "none" | "spaces") => text(c, property, value, &["auto"]),
            // Inherited: how far under the baseline an underline is drawn (`build::underline_offset_of`), auto not recorded.
            "text-underline-offset" => text(c, property, value, &["auto"]),
            // Its lines' thickness (`build::decoration_thickness_of`), auto not recorded: kept beside the
            // offset (not inherited in CSS, but the lines are the decorating box's, which its text reads: a percentage is
            // of that box's font size).
            "text-decoration-thickness" => {
                let done;
                let value = if value.contains('(') {
                    done = resolve_math(&self.resolve_units(value, c.font_size, self.root_font_size, c));
                    done.as_str()
                } else {
                    value
                };
                match super::build::font_length(value, c).filter(|_| value.contains('%')) {
                    Some(px) => text(c, property, &format!("{px}px"), &[]),
                    None => text(c, property, value, &["auto"]),
                }
            }
            // What the lines it draws lose at their ends (`text_stroke::inset_lines`), 0 not recorded.
            "text-decoration-inset" => {
                let value = if value.contains('(') { resolve_math(&self.resolve_units(value, c.font_size, self.root_font_size, c)) } else { value.to_string() };
                c.decoration_inset = match value.as_str() {
                    "inherit" => parent.decoration_inset.clone(),
                    "0" | "0px" => None,
                    wide if WIDE_KEYWORDS.contains(&wide) => None,
                    said => Some(said.into()),
                };
                true
            }
            "word-spacing" | "text-transform" | "text-indent" | "word-break" | "overflow-wrap" | "word-wrap" | "line-break"
            | "text-wrap-style" => {
                text(c, property, value, &["normal", "none", "0", "0px", "manual", "wrap", "collapse", "auto"])
            }
            "float" => {
                c.style.float = match value {
                    "left" => UiFloat::Left,
                    "right" => UiFloat::Right,
                    "inline-start" => if c.direction == "rtl" { UiFloat::Right } else { UiFloat::Left },
                    "inline-end" => if c.direction == "rtl" { UiFloat::Left } else { UiFloat::Right },
                    _ => UiFloat::None,
                };
                matches!(value, "none" | "left" | "right" | "inline-start" | "inline-end")
            }
            "clear" => {
                c.style.clear = match value {
                    "left" => UiClear::Left,
                    "right" => UiClear::Right,
                    "inline-start" => if c.direction == "rtl" { UiClear::Right } else { UiClear::Left },
                    "inline-end" => if c.direction == "rtl" { UiClear::Left } else { UiClear::Right },
                    "both" => UiClear::Both,
                    _ => UiClear::None,
                };
                matches!(value, "none" | "left" | "right" | "both" | "inline-start" | "inline-end")
            }
            "transform" => {
                // Folded with translate, rotate, scale and transform-origin into the core's transformation (document ABI
                // 36, see finish).
                if value != "none" && super::transform::functions(value, &super::transform::compiled_length).is_none() {
                    return false;
                }
                let value = super::transform::zoomed(value, c.zoom as f64);
                c.with_motion(|m| m.transform = (value != "none").then_some(value));
                true
            }
            "translate" | "rotate" | "scale" => {
                let value = &*self.bounded_to_pixels(value, c);
                let one = (value != "none").then_some(value);
                if let Some(one) = one {
                    let pick = |name: &str| (property == name).then_some(one);
                    if super::transform::of(None, pick("translate"), pick("rotate"), pick("scale"), None, &super::transform::compiled_length).is_none() {
                        return false;
                    }
                }
                let one = one.map(str::to_string);
                c.with_motion(|m| match property {
                    "translate" => m.translate = one,
                    "rotate" => m.rotate = one,
                    _ => m.scale = one,
                });
                true
            }
            "transform-origin" => {
                let value = &*self.bounded_to_pixels(value, c);
                if super::transform::transform_origin(Some(value), &super::transform::compiled_length).is_none() {
                    return false;
                }
                c.with_motion(|m| m.transform_origin = Some(value.to_string()));
                true
            }
            name if super::snap::is_snap(name) => super::snap::apply(c, name, value),
            "transform-box" => {
                let content = matches!(value, "content-box" | "fill-box");
                c.with_motion(|m| m.transform_box_content = content);
                matches!(value, "border-box" | "content-box" | "fill-box" | "stroke-box" | "view-box")
            }
            // The eye its children are seen from. Other than none, it makes a stacking context (document ABI 45).
            "perspective" => {
                use crate::computed::context::PERSPECTIVE;
                let eye = match super::transform::compiled_length(value) {
                    _ if value == "none" => None,
                    Some(d) if d.fraction == 0.0 && d.points >= 0.0 => Some(d.points),
                    _ => return false,
                };
                c.context_reasons = (c.context_reasons & !PERSPECTIVE) | if eye.is_some() { PERSPECTIVE } else { 0 };
                c.with_motion(|m| m.with_depth(|d| d.perspective = eye));
                true
            }
            "perspective-origin" => {
                // (A position: no z; from two sides, in shares of the box.)
                let sides = super::resolved::words(value).len() > 2;
                let value = if sides { super::resolved::place(value).into() } else { self.bounded_to_pixels(value, c) };
                let value = &*value;
                if super::transform::transform_origin(Some(value), &super::transform::compiled_length).is_none()
                {
                    return false;
                }
                c.with_motion(|m| m.with_depth(|d| d.origin = Some(value.to_string())));
                true
            }
            "backface-visibility" => {
                c.with_motion(|m| m.with_depth(|d| d.back_hidden = value == "hidden"));
                matches!(value, "visible" | "hidden")
            }
            // content-visibility: auto applies layout and paint containment, a stacking context on a box eligible for it
            // (document ABI 45; Blink's EffectiveContainment); hidden size containment too, and nothing it holds is shown.
            // (What an `auto` one holds is always laid out and drawn, as where it is near the viewport.)
            "content-visibility" => {
                use crate::computed::context::{CONTENT_HIDDEN, CONTENT_VISIBILITY};
                let reasons = match value {
                    "visible" => 0,
                    "auto" => CONTENT_VISIBILITY,
                    "hidden" => CONTENT_VISIBILITY | CONTENT_HIDDEN,
                    _ => return false,
                };
                c.context_reasons = (c.context_reasons & !(CONTENT_VISIBILITY | CONTENT_HIDDEN)) | reasons;
                true
            }
            "animation" => {
                // Run by the host's animation runner from the element's keyframes (see animations_of).
                if value == "none" {
                    c.with_motion(|m| m.animations = None);
                    return true;
                }
                let Some(lists) = crate::motion::AnimationLists::shorthand(value) else { return false };
                c.with_motion(|m| m.animations = Some(Rc::new(lists)));
                true
            }
            "animation-name" | "animation-duration" | "animation-timing-function" | "animation-delay" | "animation-iteration-count"
            | "animation-direction" | "animation-fill-mode" | "animation-play-state" => {
                let list = crate::motion::list(value);
                c.with_motion(|m| {
                    let had = Rc::make_mut(m.animations.get_or_insert_with(Default::default));
                    match property {
                        "animation-name" => had.names = list.iter().map(|n| n.trim_matches(['"', '\'']).to_string()).collect(),
                        "animation-duration" => had.durations = list,
                        "animation-timing-function" => had.easings = list,
                        "animation-delay" => had.delays = list,
                        "animation-iteration-count" => had.iterations = list,
                        "animation-direction" => had.directions = list,
                        "animation-fill-mode" => had.fills = list,
                        _ => had.states = list,
                    }
                });
                true
            }
            "contain" => {
                // Size containment (document ABI 29): size and strict in both axes, inline-size in the inline one; paint
                // containment (paint, content, strict) clips to the padding box; layout changes nothing drawn, style the
                // scope of the counters and quotations in it.
                let mut contain = UiContain::None;
                let mut paint_contained = false;
                // Layout or paint containment: a stacking context on a box eligible for it (document ABI 45).
                let (mut layout, mut style) = (false, false);
                for part in &parts {
                    match *part {
                        "none" if parts.len() == 1 => {}
                        "strict" => (contain, paint_contained, layout, style) = (UiContain::Size, true, true, true),
                        "content" => (paint_contained, layout, style) = (true, true, true),
                        "paint" => paint_contained = true,
                        "size" => contain |= UiContain::Size,
                        "inline-size" => contain |= UiContain::InlineSize,
                        "layout" => layout = true,
                        "style" => style = true,
                        _ => return false,
                    }
                }
                c.style.contain = contain;
                c.paint_contained = paint_contained;
                use crate::computed::context::{CONTAIN_LAYOUT, CONTAIN_STYLE, NO_BASELINE};
                let reasons = if layout || paint_contained { CONTAIN_LAYOUT } else { 0 }
                    | if layout { NO_BASELINE } else { 0 }
                    | if style { CONTAIN_STYLE } else { 0 };
                c.context_reasons = (c.context_reasons & !(CONTAIN_LAYOUT | CONTAIN_STYLE | NO_BASELINE)) | reasons;
                true
            }
            "field-sizing" => {
                let content = value == "content";
                if c.field_sizing != content {
                    c.field_sizing = content;
                }
                content || value == "fixed"
            }
            // Which of an inline-level box's baselines is on its line (CSS Inline 3 §4.2.1; not inherited).
            "baseline-source" => {
                c.style.baseline_flags = match value {
                    "auto" => UiBaselineFlags::SourceAuto,
                    "first" => UiBaselineFlags::SourceFirst,
                    "last" => UiBaselineFlags::SourceLast,
                    _ => return false,
                };
                true
            }
            "contain-intrinsic-size" | "contain-intrinsic-width" | "contain-intrinsic-height" => {
                // Points, or none (the core's auto) in each axis; "auto <length>" is the length (no size is remembered here).
                // Values Edge 158 does not take (from-element, the responsive iframes' proposal) leave the sizes alone.
                if parts.contains(&"from-element") {
                    return true;
                }
                let mut sizes = Vec::with_capacity(2);
                let mut rest = parts.as_slice();
                while let Some((&first, after)) = rest.split_first() {
                    let (size, after) = if first == "auto" {
                        let Some((&size, after)) = after.split_first() else { return false };
                        (size, after)
                    } else {
                        (first, after)
                    };
                    sizes.push(match crate::values::length(size, false) {
                        _ if size == "none" => UiLength::Auto,
                        Some(length) if length.unit == UiLengthUnit::Points && length.value >= 0.0 => length,
                        _ => return false,
                    });
                    rest = after;
                }
                let (width, height) = match sizes[..] {
                    [one] => (one, one),
                    [width, height] if property == "contain-intrinsic-size" => (width, height),
                    _ => return false,
                };
                if property != "contain-intrinsic-height" {
                    c.style.contain_intrinsic_width = width;
                }
                if property != "contain-intrinsic-width" {
                    c.style.contain_intrinsic_height = height;
                }
                true
            }
            "container-type" | "container-name" | "container" => {
                // CSS Conditional 5 §2: what makes an element a query container, and its names. `container` is
                // `<name>+ [/ <type>]?`. A container is size-contained as its type says (size, or inline-size), and
                // style-contained: no layout containment, so no stacking context (since the 2022 edition).
                let (names, ty) = match property {
                    "container-type" => (None, Some(value)),
                    "container-name" => (Some(value), None),
                    _ => match value.split_once('/') {
                        Some((n, t)) => (Some(n.trim()), Some(t.trim())),
                        None => (Some(value), Some("normal")),
                    },
                };
                if let Some(ty) = ty {
                    let Some(kind) = (match ty {
                        "normal" | "initial" | "unset" | "revert" | "revert-layer" | "inherit" => Some(0),
                        "inline-size" => Some(1),
                        "size" => Some(2),
                        _ => None,
                    }) else {
                        return false;
                    };
                    c.set_container(if ty == "inherit" { parent.container_type } else { kind });
                }
                if let Some(names) = names {
                    let words: Vec<String> = names.split_whitespace().map(str::to_string).collect();
                    if words.iter().any(|w| matches!(w.as_str(), "and" | "or" | "not" | "default")) {
                        return false;
                    }
                    c.container_names = match names {
                        "none" | "" | "initial" | "unset" | "revert" | "revert-layer" => None,
                        "inherit" => parent.container_names.clone(),
                        _ => Some(Rc::from(words)),
                    };
                }
                true
            }
            "zoom" | "box-decoration-break" => {
                matches!(value, "none" | "normal" | "visible" | "auto" | "1" | "100%" | "outside" | "slice")
            }
            _ => false,
        }
    }
}

/// CSS <overflow-position> before an alignment keyword: whether it is safe, and the keyword (unsafe is the default).
fn overflow_position(value: &str) -> (bool, &str) {
    match value.split_once(' ') {
        Some(("safe", rest)) => (true, rest.trim()),
        Some(("unsafe", rest)) => (false, rest.trim()),
        _ => (false, value),
    }
}

/// A property's value in lower case, but for what CSS tells capitals from small letters in: the tags of a font's axes and
/// features (`"FILL" 1, "GRAD" 0`), and the names a page makes (CSS Values 4 §4.2, <custom-ident> and <dashed-ident>):
/// `animation: fadeIn 1s` is of `@keyframes fadeIn`, not of `fadein`.
pub(super) fn lower_value(property: &str, value: &str) -> String {
    match property {
        "font-variation-settings" | "font-feature-settings" => lower_but_strings(value),
        // (Most values have none.)
        _ if !value.bytes().any(|b| b.is_ascii_uppercase()) && value.is_ascii() => value.to_string(),
        _ => match words_of(property) {
            Some(words) => lower_but_names(value, Some(words)),
            None if value.contains("--") => lower_but_names(value, None),
            None => lower_invariant(value),
        },
    }
}

/// The keywords of a property whose other words are names the page made; None for a property that takes none, but
/// dashed ones.
fn words_of(property: &str) -> Option<&'static [&'static str]> {
    Some(match property {
        "animation" => &[
            "none", "auto", "infinite", "normal", "reverse", "alternate", "alternate-reverse", "forwards", "backwards", "both", "running",
            "paused", "linear", "ease", "ease-in", "ease-out", "ease-in-out", "step-start", "step-end",
        ],
        "animation-name" | "container-name" => &["none"],
        "container" => &["none", "normal", "size", "inline-size", "scroll-state"],
        "grid" | "grid-template" | "grid-template-columns" | "grid-template-rows" | "grid-template-areas" | "grid-area" | "grid-row" | "grid-column"
        | "grid-row-start" | "grid-row-end" | "grid-column-start" | "grid-column-end" => {
            &["none", "auto", "span", "subgrid", "masonry", "auto-flow", "dense", "row", "column", "min-content", "max-content"]
        }
        _ => return None,
    })
}

/// A value in lower case but for the names in it: what begins with two hyphens and, when `words` says the property's
/// keywords, its strings, what is between square brackets (a grid's lines) and every other word that is none of them.
fn lower_but_names(value: &str, words: Option<&[&str]>) -> String {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '\\') || !c.is_ascii();
    let mut out = String::with_capacity(value.len());
    let mut lines = false;
    let mut rest = value;
    while let Some(c) = rest.chars().next() {
        let end = match c {
            '"' | '\'' => {
                // (Up to its own quote; an escaped one is not it.)
                let mut escaped = false;
                let close = rest[1..].find(|q| {
                    let ends = q == c && !escaped;
                    escaped = q == '\\' && !escaped;
                    ends
                });
                close.map_or(rest.len(), |at| at + 2)
            }
            _ if part(c) => rest.find(|c| !part(c)).unwrap_or(rest.len()),
            _ => {
                lines = c == '[' || lines && c != ']';
                c.len_utf8()
            }
        };
        let (word, after) = rest.split_at(end);
        // (A number and its unit: `1S`, `-5S`; `.5S` begins at its point.)
        let number = word.trim_start_matches('-').starts_with(|c: char| c.is_ascii_digit()) && !word.starts_with("--");
        let keyword = || WIDE_KEYWORDS.iter().chain(words.into_iter().flatten()).any(|k| k.eq_ignore_ascii_case(word));
        let name = word.starts_with("--") || words.is_some() && (c == '"' || c == '\'' || lines || !number && !after.starts_with('(') && !keyword());
        if name { out.push_str(word) } else { out.push_str(&lower_invariant(word)) }
        rest = after;
    }
    out
}

#[cfg(test)]
mod names_tests {
    use super::lower_value;

    #[test]
    fn a_name_the_page_made_keeps_its_capitals_and_keywords_do_not() {
        for (property, written, read) in [
            ("animation", "1S INFINITE Fade-In, spinOnce -.5S Ease-In-Out Both", "1s infinite Fade-In, spinOnce -.5s ease-in-out both"),
            ("animation", "slideUp 1s Cubic-Bezier(.1,.2,.3,1) 2E0s", "slideUp 1s cubic-bezier(.1,.2,.3,1) 2e0s"),
            ("animation-name", "\"Fade In\", NONE, Épanouir", "\"Fade In\", none, Épanouir"),
            ("animation-name", "\"A \\\" B\", C", "\"A \\\" B\", C"),
            ("animation-name", "\"never closed", "\"never closed"),
            ("container", "Side / Inline-Size", "Side / inline-size"),
            ("grid-area", "Main / SPAN 2 / AUTO", "Main / span 2 / auto"),
            ("grid-template-columns", "[Full-Start] MinMax(10PX, 1FR) [Full-End Auto]", "[Full-Start] minmax(10px, 1fr) [Full-End Auto]"),
            ("grid-template-areas", "\"Head Head\"", "\"Head Head\""),
            ("transition", "--mySize 1S EASE, Width 2s", "--mySize 1s ease, width 2s"),
            ("left", "ANCHOR(--Menu Right)", "anchor(--Menu right)"),
            ("display", "Inline-Block", "inline-block"),
        ] {
            assert_eq!(lower_value(property, written), read, "{property}: {written}");
        }
    }
}

/// A value in lower case but for what its quotes hold.
fn lower_but_strings(value: &str) -> String {
    let mut quote = None;
    value
        .chars()
        .map(|ch| {
            match quote {
                Some(open) if ch == open => quote = None,
                None if matches!(ch, '"' | '\'') => quote = Some(ch),
                _ => {}
            }
            if quote.is_none() { ch.to_ascii_lowercase() } else { ch }
        })
        .collect()
}

/// Records an inherited text property; text then refuses what is not its initial value.
fn text(c: &mut Computed, property: &str, value: &str, initial: &[&str]) -> bool {
    let map = Rc::make_mut(&mut c.text_other);
    if initial.contains(&value) {
        map.remove(property);
    } else {
        map.insert(property.to_string(), value.to_string());
    }
    true
}

/// The properties of a box's lengths, whose percentages are of its container.
fn is_box_length(property: &str) -> bool {
    matches!(property, "width" | "height" | "left" | "top" | "right" | "bottom" | "inset" | "flex" | "flex-basis" | "gap" | "row-gap" | "column-gap")
        || ["min-", "max-"].iter().any(|p| property.strip_prefix(p).is_some_and(|side| matches!(side, "width" | "height")))
        || property.starts_with("scroll-padding")
        || ["margin", "padding"].iter().any(|p| property.strip_prefix(p).is_some_and(|side| matches!(side, "" | "-left" | "-top" | "-right" | "-bottom")))
}

/// A later value of a property: the anchor an earlier one of it read is gone.
fn drop_anchor(c: &mut Computed, property: &str) {
    let Some(spec) = c.anchor.as_mut() else { return };
    let one;
    let properties: &[u8] = match property {
        "inset" => &[0, 1, 2, 3],
        "margin" => &[6, 7, 8, 9],
        _ => {
            let Some(p) = crate::anchor::anchored_property(property) else { return };
            one = [p];
            &one
        }
    };
    if spec.anchors(properties) {
        Rc::make_mut(spec).forget(properties);
    }
}

/// A font size's kind, from the value as written; a keyword's size in its family. One relative to its parent's is given
/// absolutely when that one is, a math function's always (Blink's `StyleBuilderConverterBase::ConvertFontSize`): `code
/// { font-size: 90% }` in a page of 14 px is 12.6 px, not 13/16 of that.
fn font_size_kind(c: &mut Computed, parent: &Computed, value: &str) {
    if let Some(k) = FONT_SIZE_KEYWORDS.iter().position(|w| *w == value) {
        let keyword = k as i32 + 1;
        c.font_size_keyword = keyword;
        c.font_size_absolute = false;
        c.font_size = keyword_font_size(keyword, is_monospace(&c.font_family)) * c.zoom as f64;
        return;
    }
    let relative = value == "smaller" || value == "larger" || !value.contains('(') && (value.contains('%') || has_relative_unit(value));
    c.font_size_keyword = 0;
    c.font_size_absolute = !relative || parent.font_size_absolute;
}

/// A change of generic family between monospace and another resizes what was not given absolutely, as Blink does.
fn generic_family_change(c: &mut Computed, parent: &Computed) {
    let monospace = is_monospace(&c.font_family);
    if monospace == is_monospace(&parent.font_family) || c.font_size_absolute {
        return;
    }
    c.font_size = if c.font_size_keyword > 0 {
        keyword_font_size(c.font_size_keyword, monospace) * c.zoom as f64
    } else {
        c.font_size * if monospace { 13.0 / 16.0 } else { 16.0 / 13.0 }
    };
}

/// A border width: a keyword's in the element's zoom (thin is 2px under zoom: 2), a length's already is.
fn zoomed_border_width(value: &str, zoom: f64) -> Option<f64> {
    border_width(value).map(|w| if matches!(value, "thin" | "medium" | "thick") { w * zoom } else { w })
}

/// Best effort: how a value the compiler refuses is laid out instead. A sticky box stays in flow.
fn approximate(c: &mut Computed, property: &str, value: &str) {
    if property == "position" && value == "sticky" {
        c.position = "static".into();
        c.is_fixed = false;
    }
}

pub fn first_family(families: &str) -> String {
    lower_invariant(families.split(',').next().unwrap_or("").trim().trim_matches(['"', '\'']))
}

/// Whether a value has a `var()`, an `env()`, an `attr()`, an `if()`, a `sibling-index()`, a `sibling-count()`, a `random()` or one
/// of the page's own functions to substitute.
pub fn has_substitution(value: &str) -> bool {
    if !value.contains('(') {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    lower.contains("var(") || lower.contains("env(") || lower.contains("attr(") || SIBLINGS.iter().any(|name| lower.contains(name)) || lower.contains("random(") || chooses_or_calls(&lower)
}

/// Whether a value, in lower case, has an `if()` or a function of the page's own.
pub(crate) fn chooses_or_calls(lower: &str) -> bool {
    lower.contains("if(") && function_at(lower, "if(", 0).is_some() || lower.contains("--") && own_function_at(lower, 0).is_some()
}

/// The functions of an element's place among its siblings (CSS Values 5 §9), as `selector::among_siblings` answers them.
/// A custom property holds them as they are written: they are of the element that uses it.
const SIBLINGS: [&str; 2] = ["sibling-index(", "sibling-count("];

fn as_written(sibling: usize) -> Option<(String, Taint)> {
    Some((format!("{})", SIBLINGS[sibling]), Taint::Clean))
}

/// `value`, a number in place of each of the `SIBLINGS` and its calculation in that of each `random()`: what it is valid as. None
/// without one, or with another function to substitute.
pub(crate) fn siblings_counted(value: &str) -> Option<String> {
    let random = value.contains("random(") && crate::random::has_random(value);
    if !random && !SIBLINGS.iter().any(|name| value.contains(name)) || ["var(", "env(", "attr("].iter().any(|name| value.contains(name)) || chooses_or_calls(value) {
        return None;
    }
    let mut rest = value;
    let mut out = String::with_capacity(value.len());
    // (One search for both: the one that is not there would be looked for to the end of the value each time.)
    while let Some(at) = rest.find("sibling-") {
        let (before, name) = rest.split_at(at);
        out.push_str(before);
        let Some(after) = SIBLINGS.iter().find_map(|function| name.strip_prefix(function)) else {
            let (start, after) = name.split_at("sibling-".len());
            out.push_str(start);
            rest = after;
            continue;
        };
        let after = after.trim_start();
        // (An argument is no use of them: the name stays, which no property takes.)
        let Some(after) = after.strip_prefix(')') else { return Some(String::new()) };
        out.push('1');
        rest = after;
    }
    out.push_str(rest);
    if random {
        out = crate::random::settled(&out, "", None).unwrap_or_default();
    }
    Some(out)
}

/// Whether a value has an `attr()` outside its strings.
pub(super) fn reads_attribute(value: &str) -> bool {
    value.contains('(') && function_at(&value.to_ascii_lowercase(), "attr(", 0).is_some()
}

/// What a substitution takes from outside the custom properties.
#[derive(Clone, Copy)]
pub(super) enum Outside<'a> {
    /// An `env()` variable's name, in lower case.
    Environment(&'a str),
    /// An `attr()`'s first argument: the attribute's name and its type.
    Attribute(&'a str),
    /// One of the `SIBLINGS`.
    Siblings(usize),
    /// A media query: something where it holds.
    Media(&'a str),
    /// What an @container rule asks (`cascade::container_condition`): something where it holds for the element.
    Container(&'a String),
    /// A length in one of its units: in pixels, where its size is known.
    Length(f64, &'a str),
    /// A value of the registered custom property of this name, computed; None for another, or a value of another type.
    Typed(&'a str, &'a str),
    /// The initial value of a custom property.
    Initial(&'a str),
    /// One of the page's functions, where they are not known (`Expansion::functions`).
    Function,
}

/// The value an `attr()` (CSS Values 5 §7.7) gives of its first argument: a string without a type, or with
/// `raw-string`; a number with a unit or `number`; a value of a `type()`'s syntax. None without the attribute, or when
/// it is not of that type: the fallback's.
fn attribute_value(dom: &crate::html::Dom, element: crate::html::ElementId, reference: &str, xhtml: bool) -> Option<(String, Taint)> {
    let (name, kind) = reference.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((reference, ""));
    let name = name.rsplit('|').next().unwrap_or(name);
    let e = &dom[element];
    // Case-sensitive but on an HTML element of an HTML page (Selectors 4 §6.3). The attributes are kept in lower case:
    // of those a foreign element has in camel case, MathML's one.
    let written = if !xhtml && !e.is_foreign() {
        true
    } else {
        (name.eq_ignore_ascii_case("definitionurl") && e.is_foreign()) == name.bytes().any(|b| b.is_ascii_uppercase())
    };
    let value = e.attr(name).filter(|_| written)?;
    let kind = kind.trim();
    let lower = kind.to_ascii_lowercase();
    if matches!(lower.as_str(), "" | "raw-string" | "string") {
        return Some((quoted(value), Taint::Attribute));
    }
    let value = value.trim();
    if let Some(syntax) = lower.strip_prefix("type(").and_then(|s| s.strip_suffix(')')) {
        let syntax = crate::registered::Syntax::parse(syntax)?;
        if !stands_alone(value) {
            return None;
        }
        // (A name with an escape is not read: it may be such a function's.)
        let taint = if holds_address(value) || value.contains('\\') { Taint::Address } else { Taint::Attribute };
        // (A relative length is one: each unit read as px, its value then as written.)
        let absolute = crate::values::replace_unit_numbers(value, &mut |n, _| Some(format!("{n}px")));
        let computed = syntax.compute(&absolute)?;
        return Some((if absolute == value { computed } else { value.to_string() }, taint));
    }
    let number = value.parse::<f64>().ok().filter(|n| n.is_finite() && value.ends_with(|c: char| c.is_ascii_digit()))?;
    let number = match lower.as_str() {
        "number" => crate::values::format(number),
        unit if unit == "%" || unit.bytes().all(|b| b.is_ascii_lowercase()) => format!("{}{unit}", crate::values::format(number)),
        _ => return None,
    };
    Some((number, Taint::Attribute))
}

/// Whether a text has a function that takes an address (any whose name ends as one's), in a string or not.
pub(super) fn holds_address(text: &str) -> bool {
    if !text.contains('(') {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    ADDRESS_FUNCTIONS.iter().any(|name| lower.match_indices(name).any(|(at, _)| lower.as_bytes().get(at + name.len()) == Some(&b'(')))
}

/// What a custom property's value holds of the attributes once its `var()`s are replaced, `taint` what they hold: its own
/// attributes were put in before them, so that an address among them may be made of those.
fn taint_of_declared(declared: &CustomValue, text: &str, taint: Taint) -> Taint {
    let around = declared.taint == Taint::Attribute && has_substitution(&declared.text) && holds_address(text);
    taint.max(if around { Taint::Address } else { declared.taint })
}

/// The functions that take an address (and `image-set()`, which chooses one), and what the prefixed ones end with.
const ADDRESS_FUNCTIONS: [&str; 4] = ["url", "src", "image", "image-set"];

/// Whether an attribute's text can be put in a value: its strings and brackets closed, and outside them no comment, `;`
/// or `!` (CSS Syntax 3, `<declaration-value>`). One with a `var()`, an `env()` or an `attr()` is refused: it would be
/// read where it is put.
fn stands_alone(text: &str) -> bool {
    let b = text.as_bytes();
    let (mut open, mut quote, mut i) = (Vec::new(), None, 0);
    while i < b.len() {
        match (quote, b[i]) {
            (_, b'\\') if i + 1 == b.len() => return false,
            (_, b'\\') => i += 1,
            (Some(_), b'\n' | b'\r' | b'\x0C') => return false,
            (Some(q), c) => {
                if c == q {
                    quote = None;
                }
            }
            (None, c @ (b'"' | b'\'')) => quote = Some(c),
            (None, b'(') => open.push(b')'),
            (None, b'[') => open.push(b']'),
            (None, b'{') => open.push(b'}'),
            (None, c @ (b')' | b']' | b'}')) => {
                if open.pop() != Some(c) {
                    return false;
                }
            }
            (None, b';' | b'!') if open.is_empty() => return false,
            (None, b'/') if b.get(i + 1) == Some(&b'*') => return false,
            _ => {}
        }
        i += 1;
    }
    quote.is_none() && open.is_empty() && !has_substitution(text)
}

/// The functions open at the end of a text that grows.
#[derive(Default)]
struct Enclosing {
    read: usize,
    quote: Option<u8>,
    /// Of each, what an attribute's value put in it is.
    open: Vec<Taint>,
}

impl Enclosing {
    /// What an attribute's value put after `text` is.
    fn at_end_of(&mut self, text: &str) -> Taint {
        let b = text.as_bytes();
        while self.read < b.len() {
            match (self.quote, b[self.read]) {
                (_, b'\\') => self.read += 1,
                (Some(q), c) => {
                    if c == q {
                        self.quote = None;
                    }
                }
                (None, c @ (b'"' | b'\'')) => self.quote = Some(c),
                (None, b'(') => {
                    let inside = self.inside(&b[..self.read]);
                    self.open.push(inside);
                }
                (None, b')') => {
                    self.open.pop();
                }
                _ => {}
            }
            self.read += 1;
        }
        // (In a string left open, whatever follows may close it.)
        if self.quote.is_some() { Taint::Address } else { self.open.last().copied().unwrap_or(Taint::Attribute) }
    }

    /// What it is in the function whose name `before` ends with: in a gradient a colour or a length; in any other
    /// (`calc()`, `type()`), what it is in the one around.
    fn inside(&self, before: &[u8]) -> Taint {
        let name = |c: &u8| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'\\' | 0x80..);
        let start = before.iter().rposition(|c| !name(c)).map_or(0, |p| p + 1);
        let name = String::from_utf8_lossy(&before[start..]).to_ascii_lowercase();
        if name.contains('\\') || ADDRESS_FUNCTIONS.iter().any(|f| name.ends_with(f)) {
            Taint::Address
        } else if name.ends_with("-gradient") {
            Taint::Attribute
        } else {
            self.open.last().copied().unwrap_or(Taint::Attribute)
        }
    }
}

/// A text as a CSS string.
fn quoted(text: &str) -> String {
    // (What looks for the addresses of a value reads its strings too: no `url(` is written in this one.)
    let hidden = holds_address(text);
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '(' if hidden => out.push_str("\\28 "),
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' | '\r' | '\x0C' => out.push_str(&format!("\\{:x} ", c as u32)),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// An `env()` variable (CSS Environment Variables 1): the safe area's insets as the host says them (crate::device, 0px
/// on a desktop and on a phone whose page does not lay out under the system's bars, as Chrome), no virtual keyboard
/// (its insets 0px), and the Window Controls Overlay's title bar area when the window has one (`area`, its width from
/// the viewport's); None for any other name (its fallback is used).
pub fn environment(name: &str, area: Option<super::TitlebarArea>, viewport_width: f64) -> Option<String> {
    match name {
        "safe-area-inset-top" | "safe-area-inset-right" | "safe-area-inset-bottom" | "safe-area-inset-left" | "safe-area-max-inset-top"
        | "safe-area-max-inset-right" | "safe-area-max-inset-bottom" | "safe-area-max-inset-left" => {
            let [top, right, bottom, left] = crate::device::get().safe_area;
            let px = match name.rsplit('-').next() {
                Some("top") => top,
                Some("right") => right,
                Some("bottom") => bottom,
                _ => left,
            };
            Some(format!("{}px", (px.max(0.0) * 64.0).round() / 64.0))
        }
        "keyboard-inset-top" | "keyboard-inset-right"
        | "keyboard-inset-bottom" | "keyboard-inset-left" | "keyboard-inset-width" | "keyboard-inset-height" => Some("0px".into()),
        "titlebar-area-x" | "titlebar-area-y" | "titlebar-area-width" | "titlebar-area-height" => {
            let a = area?;
            let px = match name {
                "titlebar-area-x" => a.x,
                "titlebar-area-y" => a.y,
                "titlebar-area-width" => (viewport_width - a.x - a.right).max(0.0),
                _ => a.height,
            };
            Some(format!("{px}px"))
        }
        _ => None,
    }
}

/// Whether `value` holds a CSS-wide keyword (inherit, initial, unset, revert, revert-layer) beside other tokens: as a
/// value substituted, invalid at computed-value time (CSS Variables 1 §3, CSS Cascade 5 §7.3: a CSS-wide keyword is a
/// whole value). The C# HtmlCssCompiler.WideKeywordAmongOthers.
pub(crate) fn wide_keyword_among_others(value: &str) -> bool {
    let lower = lower_invariant(value);
    let tokens: Vec<&str> = lower.split(|c: char| c.is_whitespace() || c == ',' || c == '/').filter(|t| !t.is_empty()).collect();
    tokens.len() > 1 && tokens.iter().any(|t| crate::validity::WIDE_KEYWORDS.contains(t))
}

/// The longest a value is once its `var()` are substituted, Blink's `kMaxVariableBytes` (css_variable_data.h, BSD: 2 MiB,
/// as Firefox): past it the value is invalid at computed-value time (CSS Values 5, long substitutions). Variables that
/// double at each level made 811 bytes of CSS take 9.8 s and 516 MB (audit of 2026-11-25, N2). The C#
/// HtmlCssCompiler.MaxVariableBytes.
pub const MAX_VARIABLE_BYTES: usize = 2 << 20;

/// How many bytes one compilation, or one restyling pass, substitutes for `var()` in all: past it a `var()` is invalid at
/// computed-value time. Each use expands its variables again (Blink computes a custom property once and shares it): a
/// variable of 1 MiB read by 1,000 sibling divs (12.6 KB of page) took 22 s, 1,000 declarations of one element 30 s (the
/// audit's counter-check of 2026-11-25, E-2). Counted in UTF-8 bytes as each level of an expansion produces them, a
/// value refused included: only what was given back was counted, so a value just past MAX_VARIABLE_BYTES expanded in
/// full at each use (13.5 s on 1,000 siblings), and 64 MiB of a shorthand's garbage parsed took 12.2 s (E-2-bis). 8 MiB,
/// far past what a page substitutes. The C# HtmlCssCompiler.MaxSubstitutedBytes.
pub const MAX_SUBSTITUTED_BYTES: usize = 8 << 20;

thread_local! {
    /// What the current compilation or restyling pass has substituted so far (`MAX_SUBSTITUTED_BYTES`).
    static SUBSTITUTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A compilation's or a restyling pass's start: its own `MAX_SUBSTITUTED_BYTES`.
pub(crate) fn start_substitutions() {
    SUBSTITUTED.with(|s| s.set(0));
}

/// What the current pass has substituted so far.
pub(crate) fn substituted() -> usize {
    SUBSTITUTED.with(|s| s.get())
}

/// `bytes` more produced by an expansion; true once the pass is past `MAX_SUBSTITUTED_BYTES`.
pub(crate) fn spend(bytes: usize) -> bool {
    SUBSTITUTED.with(|s| {
        let total = s.get().saturating_add(bytes);
        s.set(total);
        total > MAX_SUBSTITUTED_BYTES
    })
}

/// Replaces every `var(--name, fallback)` and `env(name, fallback)` (the variables of a window with no title bar
/// overlay), and each `attr()` by its fallback; None when one cannot be (no value, no fallback, a cycle, longer than `MAX_VARIABLE_BYTES`).
pub(super) fn substitute(value: &str, custom: &CustomProperties, functions: Option<&Rc<super::Functions>>, media: &dyn Fn(&str) -> bool) -> Option<String> {
    let mut x = Expansion { functions: functions.cloned(), ..Expansion::default() };
    substitute_in(value, custom, 0, &mut x, &mut |from| match from {
        Outside::Environment(name) => environment(name, None, 0.0).map(|v| (v, Taint::Clean)),
        Outside::Media(query) => media(query).then(Default::default),
        _ => None,
    })
    .and_then(for_property)
}

/// A substituted value as a property that is no custom one takes it: invalid at computed-value time with an attribute's
/// value in an address.
fn for_property((value, taint): (String, Taint)) -> Option<String> {
    (taint != Taint::Address).then_some(value)
}

/// A substituted value, a space between its tokens that touch: a custom property's are as the page wrote them.
fn separate(value: String) -> String {
    match crate::css_parser::separated(&value) {
        std::borrow::Cow::Borrowed(_) => value,
        std::borrow::Cow::Owned(apart) => apart,
    }
}

/// `text` after `result`, a space between when their tokens would make another one: a `var()`'s are its own (CSS
/// Variables 1 §3: `var(--a)var(--b)` of `or` and `ange` is no `orange`, `var(--n)px` of `10` no `10px`, `var(--f)(1)` of
/// `url` no function).
fn push_apart(result: &mut String, text: &str) {
    let goes_on = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '%' | '\\') || !c.is_ascii();
    if result.chars().next_back().is_some_and(|c| goes_on(c) && c != '%') && text.chars().next().is_some_and(|c| goes_on(c) || c == '(') {
        result.push(' ');
    }
    result.push_str(text);
}

/// The first `name` (`var(`, `env(`, `attr(`) in `lower` from `from` that is a function's name, not the end of another's
/// (`--my-env(` has no env()) nor in a string.
fn function_at(lower: &str, name: &str, mut from: usize) -> Option<usize> {
    let b = lower.as_bytes();
    // (Strings are passed over from where the search starts, outside of them.)
    let mut read = from;
    while let Some(p) = lower[from..].find(name) {
        let at = from + p;
        let mut string = None;
        while read < at {
            match string {
                Some(_) if b[read] == b'\\' => read += 1,
                Some(q) if b[read] == q => string = None,
                None if matches!(b[read], b'"' | b'\'') => string = Some(b[read]),
                _ => {}
            }
            read += 1;
        }
        if let Some(q) = string {
            while read < b.len() && b[read] != q {
                read += if b[read] == b'\\' { 2 } else { 1 };
            }
            read = (read + 1).min(b.len());
            while !lower.is_char_boundary(read) {
                read += 1;
            }
            from = read;
            continue;
        }
        if at == 0 || !matches!(b[at - 1], b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_') {
            return Some(at);
        }
        from = at + name.len();
    }
    None
}

/// `function_at` for the first function of the page's own (`--name(`: CSS Mixins 1), where its name starts.
fn own_function_at(lower: &str, mut from: usize) -> Option<usize> {
    let b = lower.as_bytes();
    while let Some(at) = function_at(lower, "--", from) {
        let name = b[at..].iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | 0x80..)).count();
        if name > 2 && b.get(at + name) == Some(&b'(') {
            return Some(at);
        }
        from = at + name;
    }
    None
}

/// Where the parenthesis `open` opens closes, those in a string apart.
pub(super) fn closing(b: &[u8], open: usize) -> Option<usize> {
    let (mut depth, mut quote, mut i) = (0, None, open);
    while i < b.len() {
        match (quote, b[i]) {
            (_, b'\\') => i += 1,
            (Some(q), c) => quote = quote.filter(|_| c != q),
            (None, c @ (b'"' | b'\'')) => quote = Some(c),
            (None, b'(') => depth += 1,
            (None, b')') => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// What a substitution takes from outside, and what it holds of the attributes.
pub(super) type Reader<'a> = dyn FnMut(Outside) -> Option<(String, Taint)> + 'a;

/// `substitute`, the environment's variables and the attributes from `env`, with what the value holds of the attributes;
/// None past `MAX_SUBSTITUTED_BYTES`.
fn substitute_in(value: &str, custom: &CustomProperties, depth: i32, x: &mut Expansion, env: &mut Reader) -> Option<(String, Taint)> {
    if SUBSTITUTED.with(|s| s.get()) >= MAX_SUBSTITUTED_BYTES {
        return None;
    }
    // Counted as it is produced, at each level (`expand`).
    let (value, taint) = expand(value, custom, depth, env, x)?;
    Some((separate(value), taint))
}

/// What one substitution keeps as it goes down the custom properties.
#[derive(Default)]
pub(super) struct Expansion {
    /// Each custom property expanded once at each depth (by name and depth: the same text then, as each depth is).
    expanded: HashMap<(Declared, i32), Option<(Rc<str>, Taint)>>,
    /// The custom properties being expanded, outermost first: one met again is a cycle.
    pub stack: Vec<Declared>,
    /// The custom property a cycle was found at, while the expansion unwinds back to it (CSS Variables 1 §2.3).
    pub cycle: Option<Declared>,
    /// Only the `attr()`s are replaced, those in a `var()`'s fallback with them.
    attributes_only: bool,
    /// The page's own functions, None without one (or where they are not known).
    pub functions: Option<Rc<super::Functions>>,
    /// The custom properties of the calls made so far.
    pub layers: Vec<Rc<CustomProperties>>,
}

/// A custom property where an element declares it: the layer's address, for the time of one substitution, and its name
/// (`.a { --x: var(--y) }` under `:root { --y: var(--x); --x: 1px }` is no cycle).
pub(super) type Declared = (*const CustomProperties, String);

/// `substitute_in`, each custom property expanded once at each depth, not once per reference: `--b: var(--c) var(--c)`
/// over 32 levels was expanded 2^32 times. A custom property whose value cannot be (it refers to one that has none and
/// no fallback) is invalid at computed-value time, and a `var()` of it takes its fallback. A custom property met again
/// while it is expanded is a cycle (CSS Variables 1 §2.3: `--a: var(--b); --b: var(--a)`): every custom property of the
/// cycle is invalid, their fallbacks inside the cycle not taken, and a `var()` of one from outside it takes its own
/// fallback. Cycles were only cut at a depth of 32 before, their fallbacks never taken.
pub(super) fn expand(value: &str, custom: &CustomProperties, depth: i32, env: &mut Reader, x: &mut Expansion) -> Option<(String, Taint)> {
    if depth > 32 {
        return None;
    }
    let b = value.as_bytes();
    let lower = value.to_ascii_lowercase();
    let mut result = String::new();
    let mut i = 0;
    // The next var(, env( and attr( ahead, each searched again only once passed: searched from each var() to the end of
    // the value for an env( that is not there, a value of 50 000 var() took 4.7 s instead of 20 ms (quadratic).
    const NAMES: [&str; 7] = ["var(", "env(", "attr(", SIBLINGS[0], SIBLINGS[1], "if(", OWN];
    const OWN: &str = "--";
    let find = |name: &str, from: usize| if name == OWN { own_function_at(&lower, from) } else { function_at(&lower, name, from) };
    let mut next = NAMES.map(|name| if x.attributes_only && name != "attr(" { None } else { find(name, 0) });
    let (mut taint, mut enclosing) = (Taint::Clean, Enclosing::default());
    let shared = |(text, taint): (String, Taint)| (Rc::<str>::from(text), taint);
    while i < b.len() {
        for (name, at) in NAMES.iter().zip(&mut next) {
            if at.is_some_and(|at| at < i) {
                *at = find(name, i);
            }
        }
        let Some((at, name)) = next.iter().zip(NAMES).filter_map(|(at, name)| at.map(|at| (at, name))).min() else {
            push_apart(&mut result, &value[i..]);
            if spend(value.len() - i) {
                return None;
            }
            break;
        };
        push_apart(&mut result, &value[i..at]);
        if spend(at - i) {
            return None;
        }
        let open = at + value[at..].find('(')?;
        let end = closing(b, open)?;
        let inside = &value[open + 1..end];
        let function = name;
        let comma = inside.find(',');
        let name = comma.map_or(inside, |k| &inside[..k]).trim();
        let fallback = comma.map(|k| inside[k + 1..].trim());
        let (piece, mut of): (Rc<str>, Taint) = if function == "env(" {
            let defined = env(Outside::Environment(&name.to_ascii_lowercase()));
            shared(expand(defined.as_ref().map(|d| d.0.as_str()).or(fallback)?, custom, depth + 1, env, x)?)
        } else if function == "attr(" {
            // (Without the attribute, a type and a fallback: an empty string.)
            match (env(Outside::Attribute(name)), fallback) {
                (Some(value), _) => shared(value),
                (None, Some(fallback)) => shared(expand(fallback, custom, depth + 1, env, x)?),
                (None, None) if !name.contains(|c: char| c.is_ascii_whitespace()) => (Rc::from("\"\""), Taint::Attribute),
                (None, None) => return None,
            }
        } else if let Some(sibling) = SIBLINGS.iter().position(|name| *name == function) {
            shared(env(Outside::Siblings(sibling)).filter(|_| inside.trim().is_empty())?)
        } else if function == "if(" {
            shared(super::conditional::chosen(inside, custom, depth, env, x)?)
        } else if function == OWN {
            shared(super::conditional::called(&value[at..open], inside, custom, depth, env, x)?)
        } else if let Some((own, layer)) = custom.find(name) {
            let declared: Declared = (std::ptr::from_ref(layer), name.to_string());
            if x.stack.contains(&declared) {
                // A cycle: unwound back to `name` without any fallback on the way.
                x.cycle = Some(declared);
                return None;
            }
            let key = (declared.clone(), depth + 1);
            let done = if let Some(done) = x.expanded.get(&key) {
                done.clone()
            } else {
                x.stack.push(declared.clone());
                let done = expand(&own.text, layer, depth + 1, env, x).map(|(text, taint)| {
                    let taint = taint_of_declared(own, &text, taint);
                    shared((text, taint))
                });
                x.stack.pop();
                x.expanded.insert(key, done.clone());
                done
            };
            match done {
                Some(done) => done,
                None => {
                    match &x.cycle {
                        // Still inside the cycle: this custom property is one of it, its fallback not taken.
                        Some(at) if *at != declared => return None,
                        // Back where the cycle started: the var() that reached it is outside, its fallback taken.
                        Some(_) => x.cycle = None,
                        None => {}
                    }
                    shared(expand(fallback?, custom, depth + 1, env, x)?)
                }
            }
        } else {
            shared(expand(fallback?, custom, depth + 1, env, x)?)
        };
        if of == Taint::Attribute {
            of = enclosing.at_end_of(&result);
        }
        taint = taint.max(of);
        push_apart(&mut result, &piece);
        if spend(piece.len()) || result.len() > MAX_VARIABLE_BYTES {
            return None;
        }
        i = end + 1;
    }
    (result.len() <= MAX_VARIABLE_BYTES).then(|| (result.trim().to_string(), taint))
}

/// justify-items' and justify-self's physical keyword, when the value ends with one.
fn side_of(value: &str) -> Option<&'static str> {
    if value.ends_with("left") {
        Some("left")
    } else if value.ends_with("right") {
        Some("right")
    } else {
        None
    }
}

/// A property of the flexible boxes of 2009 (`LegacyBox`); false for a value Chromium drops.
#[inline(never)]
fn legacy_box(c: &mut Computed, property: &str, value: &str) -> bool {
    let mut legacy = c.legacy_box.take().unwrap_or_default();
    let whole = || value.parse::<i32>().ok().filter(|&n| n > 0);
    let ok = match (property, value) {
        ("-webkit-box-orient", "horizontal" | "vertical" | "inline-axis" | "block-axis") => {
            legacy.vertical = matches!(value, "vertical" | "block-axis");
            true
        }
        ("-webkit-box-direction", "normal" | "reverse") => {
            legacy.reverse = value == "reverse";
            true
        }
        ("-webkit-box-pack" | "-webkit-box-align", "start" | "center" | "end") => {
            if property == "-webkit-box-pack" {
                legacy.pack = match value {
                    "start" => UiJustifyContent::FlexStart,
                    "center" => UiJustifyContent::Center,
                    _ => UiJustifyContent::FlexEnd,
                };
            } else {
                legacy.align = match value {
                    "start" => UiAlign::FlexStart,
                    "center" => UiAlign::Center,
                    _ => UiAlign::FlexEnd,
                };
            }
            true
        }
        ("-webkit-box-pack", "justify") => {
            legacy.pack = UiJustifyContent::SpaceBetween;
            true
        }
        ("-webkit-box-align", "stretch" | "baseline") => {
            legacy.align = if value == "stretch" { UiAlign::Stretch } else { UiAlign::Baseline };
            true
        }
        ("-webkit-box-flex", _) => flex_factor(value).map(|flex| legacy.flex = flex).is_some(),
        ("-webkit-box-ordinal-group", _) => whole().map(|group| legacy.group = group).is_some(),
        ("-webkit-line-clamp", "none") => {
            legacy.line_clamp = 0;
            true
        }
        ("-webkit-line-clamp", _) => whole().map(|lines| legacy.line_clamp = lines as u32).is_some(),
        _ => false,
    };
    c.legacy_box = (*legacy != crate::computed::LegacyBox::default()).then_some(legacy);
    ok
}

/// `copy` of a property `legacy_box` reads.
#[inline(never)]
fn copy_legacy_box(c: &mut Computed, source: &Computed, property: &str) {
    let from = source.legacy_box.as_deref().copied().unwrap_or_default();
    let mut legacy = c.legacy_box.take().unwrap_or_default();
    match property {
        "-webkit-box-orient" => legacy.vertical = from.vertical,
        "-webkit-box-direction" => legacy.reverse = from.reverse,
        "-webkit-box-pack" => legacy.pack = from.pack,
        "-webkit-box-align" => legacy.align = from.align,
        "-webkit-box-flex" => legacy.flex = from.flex,
        "-webkit-box-ordinal-group" => legacy.group = from.group,
        _ => legacy.line_clamp = from.line_clamp,
    }
    c.legacy_box = (*legacy != crate::computed::LegacyBox::default()).then_some(legacy);
}

/// A CSS-wide keyword's value copied from `source` (the parent's or the initial values); false when it cannot be.
pub fn copy(c: &mut Computed, source: &Computed, property: &str) -> bool {
    // Start then end, as their longhands map in the element's writing mode.
    if matches!(property, "margin-inline" | "margin-block" | "padding-inline" | "padding-block" | "inset-inline" | "inset-block") {
        let side = |end: &str| crate::values::logical_to_physical_in(&format!("{property}-{end}"), &c.writing_mode, &c.direction);
        let (start, end) = (side("start"), side("end"));
        return copy(c, source, &start) && copy(c, source, &end);
    }
    let longhands: &[&str] = match property {
        "place-content" => &["align-content", "justify-content"],
        "place-items" => &["align-items", "justify-items"],
        "place-self" => &["align-self", "justify-self"],
        "grid-row" => &["grid-row-start", "grid-row-end"],
        "grid-column" => &["grid-column-start", "grid-column-end"],
        "grid-area" => &["grid-row-start", "grid-row-end", "grid-column-start", "grid-column-end"],
        "grid-template" => &["grid-template-rows", "grid-template-columns", "grid-template-areas"],
        "grid" => &["grid-template", "grid-auto-rows", "grid-auto-columns", "grid-auto-flow"],
        "grid-gap" => &["gap"],
        "grid-row-gap" => &["row-gap"],
        "grid-column-gap" => &["column-gap"],
        "contain-intrinsic-size" => &["contain-intrinsic-width", "contain-intrinsic-height"],
        _ => &[],
    };
    if !longhands.is_empty() {
        return longhands.iter().all(|longhand| copy(c, source, longhand));
    }
    let from = *source.style;
    let s = &mut c.style;
    match property {
        "display" => {
            c.display = source.display.clone();
            if c.ruby != source.ruby {
                c.ruby = source.ruby;
            }
            if c.list_item != source.list_item {
                c.list_item = source.list_item;
            }
            let boxed = source.legacy_box.as_ref().and_then(|l| l.display);
            if boxed.is_some() || c.legacy_box.is_some() {
                c.legacy_box.get_or_insert_default().display = boxed;
            }
        }
        "position" => c.position = source.position.clone(),
        "box-sizing" => s.box_sizing = from.box_sizing,
        "margin-trim" => s.margin_trim = from.margin_trim,
        "baseline-source" => s.baseline_flags = from.baseline_flags,
        "field-sizing" => {
            if c.field_sizing != source.field_sizing {
                c.field_sizing = source.field_sizing;
            }
        }
        "vertical-align" => s.set_vertical_align(from.vertical_align, from.vertical_align_value),
        "flex-direction" => s.direction = from.direction,
        "flex-wrap" => s.wrap = from.wrap,
        "flex-flow" => (s.direction, s.wrap) = (from.direction, from.wrap),
        "justify-content" => {
            s.justify_content = from.justify_content;
            c.set_logical(LOGICAL_JUSTIFY, source.has(LOGICAL_JUSTIFY));
            c.safe = (c.safe & !SAFE_JUSTIFY) | (source.safe & SAFE_JUSTIFY);
        }
        "align-items" => {
            s.align_items = from.align_items;
            c.set_logical(LOGICAL_ITEMS, source.has(LOGICAL_ITEMS));
            c.set_side(crate::computed::ALIGN_ITEMS_SIDE, source.self_sides & crate::computed::ALIGN_ITEMS_SIDE != 0);
            c.safe = (c.safe & !SAFE_ITEMS) | (source.safe & SAFE_ITEMS);
        }
        "align-self" => {
            s.align_self = from.align_self;
            c.set_logical(LOGICAL_SELF, source.has(LOGICAL_SELF));
            c.set_side(crate::computed::ALIGN_SELF_SIDE, source.self_sides & crate::computed::ALIGN_SELF_SIDE != 0);
            c.set_side(crate::computed::ALIGN_ANCHOR_CENTER, source.self_sides & crate::computed::ALIGN_ANCHOR_CENTER != 0);
            let of_self = SAFE_SELF | crate::computed::UNSAFE_SELF;
            c.safe = (c.safe & !of_self) | (source.safe & of_self);
        }
        "align-content" => {
            s.align_content = from.align_content;
            c.set_logical(LOGICAL_CONTENT, source.has(LOGICAL_CONTENT));
            let of_content = SAFE_CONTENT | UNSAFE_CONTENT;
            c.safe = (c.safe & !of_content) | (source.safe & of_content);
        }
        "justify-items" => {
            s.justify_items = from.justify_items;
            c.justify_items_side = source.justify_items_side;
            c.set_side(crate::computed::JUSTIFY_ITEMS_SIDE, source.self_sides & crate::computed::JUSTIFY_ITEMS_SIDE != 0);
        }
        "justify-self" => {
            s.justify_self = from.justify_self;
            c.justify_self_side = source.justify_self_side;
            c.set_side(crate::computed::JUSTIFY_SELF_SIDE, source.self_sides & crate::computed::JUSTIFY_SELF_SIDE != 0);
            c.set_side(crate::computed::JUSTIFY_ANCHOR_CENTER, source.self_sides & crate::computed::JUSTIFY_ANCHOR_CENTER != 0);
        }
        "container" => return copy(c, source, "container-name") && copy(c, source, "container-type"),
        "container-name" => c.container_names = source.container_names.clone(),
        "container-type" => c.set_container(source.container_type),
        "contain-intrinsic-width" => s.contain_intrinsic_width = from.contain_intrinsic_width,
        "contain-intrinsic-height" => s.contain_intrinsic_height = from.contain_intrinsic_height,
        "-webkit-box-orient" | "-webkit-box-direction" | "-webkit-box-pack" | "-webkit-box-align" | "-webkit-box-flex"
        | "-webkit-box-ordinal-group" | "-webkit-line-clamp" => copy_legacy_box(c, source, property),
        "order" => s.order = from.order,
        "flex-grow" => s.grow = from.grow,
        "flex-shrink" => s.shrink = from.shrink,
        "flex-basis" => s.basis = from.basis,
        "flex" => (s.grow, s.shrink, s.basis) = (from.grow, from.shrink, from.basis),
        "width" => s.width = from.width,
        "height" => s.height = from.height,
        "min-width" => s.min_width = from.min_width,
        "min-height" => s.min_height = from.min_height,
        "max-width" => s.max_width = from.max_width,
        "max-height" => s.max_height = from.max_height,
        "aspect-ratio" => {
            s.aspect_ratio = from.aspect_ratio;
            c.set_logical(RATIO_GIVEN, true);
        }
        "gap" => {
            (s.row_gap, s.column_gap) = (from.row_gap, from.column_gap);
            c.column_gap_normal = source.column_gap_normal;
        }
        "row-gap" => s.row_gap = from.row_gap,
        "column-gap" => {
            s.column_gap = from.column_gap;
            c.column_gap_normal = source.column_gap_normal;
        }
        "margin" => s.margin = from.margin,
        "padding" => s.padding = from.padding,
        "inset" => s.inset = from.inset,
        "margin-left" => s.margin.left = from.margin.left,
        "margin-top" => s.margin.top = from.margin.top,
        "margin-right" => s.margin.right = from.margin.right,
        "margin-bottom" => s.margin.bottom = from.margin.bottom,
        "padding-left" => s.padding.left = from.padding.left,
        "padding-top" => s.padding.top = from.padding.top,
        "padding-right" => s.padding.right = from.padding.right,
        "padding-bottom" => s.padding.bottom = from.padding.bottom,
        "left" => s.inset.left = from.inset.left,
        "top" => s.inset.top = from.inset.top,
        "right" => s.inset.right = from.inset.right,
        "bottom" => s.inset.bottom = from.inset.bottom,
        "border-width" => {
            (c.border_left, c.border_top, c.border_right, c.border_bottom) = (source.border_left, source.border_top, source.border_right, source.border_bottom)
        }
        "border-style" => {
            (c.styled_left, c.styled_top, c.styled_right, c.styled_bottom) = (source.styled_left, source.styled_top, source.styled_right, source.styled_bottom)
        }
        "border" => return copy(c, source, "border-width") && copy(c, source, "border-style"),
        "border-left" | "border-left-width" | "border-left-style" => {
            if !property.ends_with("style") {
                c.border_left = source.border_left;
            }
            if !property.ends_with("width") {
                c.styled_left = source.styled_left;
            }
        }
        "border-top" | "border-top-width" | "border-top-style" => {
            if !property.ends_with("style") {
                c.border_top = source.border_top;
            }
            if !property.ends_with("width") {
                c.styled_top = source.styled_top;
            }
        }
        "border-right" | "border-right-width" | "border-right-style" => {
            if !property.ends_with("style") {
                c.border_right = source.border_right;
            }
            if !property.ends_with("width") {
                c.styled_right = source.styled_right;
            }
        }
        "border-bottom" | "border-bottom-width" | "border-bottom-style" => {
            if !property.ends_with("style") {
                c.border_bottom = source.border_bottom;
            }
            if !property.ends_with("width") {
                c.styled_bottom = source.styled_bottom;
            }
        }
        "overflow" => (c.overflow_x, c.overflow_y) = (source.overflow_x.clone(), source.overflow_y.clone()),
        "overflow-x" => c.overflow_x = source.overflow_x.clone(),
        "scrollbar-width" => c.scrollbar_keyword = source.scrollbar_keyword.clone(),
        "scrollbar-gutter" => c.scrollbar_gutter = source.scrollbar_gutter,
        "overflow-y" => c.overflow_y = source.overflow_y.clone(),
        "math-depth" => c.math_depth = source.math_depth,
        "math-style" => c.math_compact = source.math_compact,
        "math-shift" => c.math_shift_compact = source.math_shift_compact,
        "font-size" => (c.font_size, c.font_size_keyword, c.font_size_absolute) = (source.font_size, source.font_size_keyword, source.font_size_absolute),
        "line-height" => (c.line_height_kind, c.line_height) = (source.line_height_kind, source.line_height),
        "font-family" => c.font_family = source.font_family.clone(),
        "font-weight" => c.font_weight = source.font_weight,
        "font-style" => c.font_style = source.font_style.clone(),
        "letter-spacing" => {
            c.letter_spacing = source.letter_spacing;
            text(c, property, source.text_other.get(property).map_or("0", String::as_str), &["0"]);
        }
        "text-align" => c.text_align = source.text_align.clone(),
        "direction" => c.direction = source.direction.clone(),
        "writing-mode" => c.writing_mode = source.writing_mode.clone(),
        "white-space" => c.white_space = source.white_space.clone(),
        "white-space-collapse" | "text-wrap-mode" | "text-wrap" => {
            let (own, from) = (crate::validity::white_space_parts(&c.white_space), crate::validity::white_space_parts(&source.white_space));
            let (collapse, unwrapped) = if property == "white-space-collapse" { (from.0, own.1) } else { (own.0, from.1) };
            c.white_space = crate::validity::white_space_of(collapse, unwrapped).into();
            if property == "text-wrap" {
                let style = source.text_other.get("text-wrap-style").map_or("auto", String::as_str).to_string();
                text(c, "text-wrap-style", &style, &["auto"]);
            }
        }
        "table-layout" => s.table_layout = from.table_layout,
        "grid-template-columns" => c.grid_columns = source.grid_columns.clone(),
        "grid-template-rows" => c.grid_rows = source.grid_rows.clone(),
        "grid-template-areas" => c.grid_areas = source.grid_areas.clone(),
        "grid-auto-columns" => c.grid_auto_columns = source.grid_auto_columns.clone(),
        "grid-auto-rows" => c.grid_auto_rows = source.grid_auto_rows.clone(),
        "grid-auto-flow" => c.grid_flow = source.grid_flow,
        "grid-row-start" => c.grid_row_start = source.grid_row_start.clone(),
        "grid-row-end" => c.grid_row_end = source.grid_row_end.clone(),
        "grid-column-start" => c.grid_column_start = source.grid_column_start.clone(),
        "grid-column-end" => c.grid_column_end = source.grid_column_end.clone(),
        "border-collapse" => c.border_collapse = source.border_collapse,
        "border-spacing" => (c.border_spacing_x, c.border_spacing_y) = (source.border_spacing_x, source.border_spacing_y),
        "caption-side" => c.caption_bottom = source.caption_bottom,
        "float" => s.float = from.float,
        "clear" => s.clear = from.clear,
        "transform" | "translate" | "rotate" | "scale" | "transform-origin" => {
            let v = source.motion.as_ref().and_then(|m| match property {
                "transform" => m.transform.clone(),
                "translate" => m.translate.clone(),
                "rotate" => m.rotate.clone(),
                "scale" => m.scale.clone(),
                _ => m.transform_origin.clone(),
            });
            c.with_motion(|m| match property {
                "transform" => m.transform = v,
                "translate" => m.translate = v,
                "rotate" => m.rotate = v,
                "scale" => m.scale = v,
                _ => m.transform_origin = v,
            });
        }
        "perspective-origin" | "backface-visibility" => {
            let from = source.motion.as_ref().and_then(|m| m.depth.as_deref()).cloned().unwrap_or_default();
            c.with_motion(|m| {
                m.with_depth(|d| match property {
                    "perspective-origin" => d.origin = from.origin,
                    _ => d.back_hidden = from.back_hidden,
                })
            });
        }
        name if super::snap::is_snap(name) => return super::snap::copy(c, source, name),
        "transform-box" => {
            let content = source.motion.as_ref().is_some_and(|m| m.transform_box_content);
            c.with_motion(|m| m.transform_box_content = content);
        }
        "animation" => {
            let v = source.motion.as_ref().and_then(|m| m.animations.clone());
            c.with_motion(|m| m.animations = v);
        }
        // (One part of them alone: `animation-duration: inherit` takes no name.)
        "animation-name" | "animation-duration" | "animation-timing-function" | "animation-delay" | "animation-iteration-count"
        | "animation-direction" | "animation-fill-mode" | "animation-play-state" => {
            let given = source.motion.as_ref().and_then(|m| m.animations.as_ref());
            if given.is_none() && c.motion.as_ref().is_none_or(|m| m.animations.is_none()) {
                return true;
            }
            let given = given.map(|lists| crate::motion::AnimationLists::clone(lists)).unwrap_or_default();
            c.with_motion(|m| {
                let had = Rc::make_mut(m.animations.get_or_insert_with(Default::default));
                match property {
                    "animation-name" => had.names = given.names,
                    "animation-duration" => had.durations = given.durations,
                    "animation-timing-function" => had.easings = given.easings,
                    "animation-delay" => had.delays = given.delays,
                    "animation-iteration-count" => had.iterations = given.iterations,
                    "animation-direction" => had.directions = given.directions,
                    "animation-fill-mode" => had.fills = given.fills,
                    _ => had.states = given.states,
                }
            });
        }
        // Containment and perspective with their stacking contexts (document ABI 45; contain's wide keywords changed
        // nothing before).
        "contain" => {
            use crate::computed::context::{CONTAIN_LAYOUT, CONTAIN_STYLE, NO_BASELINE};
            const BITS: u32 = CONTAIN_LAYOUT | CONTAIN_STYLE | NO_BASELINE;
            s.contain = from.contain;
            c.paint_contained = source.paint_contained;
            c.context_reasons = (c.context_reasons & !BITS) | (source.context_reasons & BITS);
        }
        "perspective" | "content-visibility" => {
            use crate::computed::context::{CONTENT_HIDDEN, CONTENT_VISIBILITY, PERSPECTIVE};
            let bit = if property == "perspective" { PERSPECTIVE } else { CONTENT_VISIBILITY | CONTENT_HIDDEN };
            c.context_reasons = (c.context_reasons & !bit) | (source.context_reasons & bit);
            if property == "perspective" {
                let eye = source.motion.as_ref().and_then(|m| m.depth.as_ref()).and_then(|d| d.perspective);
                c.with_motion(|m| m.with_depth(|d| d.perspective = eye));
            }
        }
        "zoom" => {}
        "user-select" | "-webkit-user-select" => c.selectable = source.selectable,
        "font-synthesis" => {
            return ["font-synthesis-weight", "font-synthesis-style", "font-synthesis-small-caps"].iter().all(|p| copy(c, source, p));
        }
        _ => {
            if INHERITED.contains(&property) || property == "text-decoration-thickness" {
                let v = source.text_other.get(property).cloned();
                let map = Rc::make_mut(&mut c.text_other);
                match v {
                    Some(v) => {
                        map.insert(property.to_string(), v);
                    }
                    None => {
                        map.remove(property);
                    }
                }
                return true;
            }
            return false;
        }
    }
    true
}

/// `flex-basis`, alone or in `flex`.
fn basis(value: &str) -> Option<UiLength> {
    // (The core sizes no flex basis by a calc-size().)
    if value == "content" { Some(UiLength::MaxContent) } else { size(value, true).filter(|l| l.unit.0 <= UiLengthUnit::Clamp.0) }
}

/// A size (width, height, their minimum and maximum, flex-basis): a length or a percentage, calc() of both (document
/// ABI 41), or a size keyword (document ABI 23) and Chromium's prefixed aliases.
fn size(value: &str, allow_auto: bool) -> Option<UiLength> {
    match value {
        "min-content" | "-webkit-min-content" => Some(UiLength::MinContent),
        "max-content" | "-webkit-max-content" => Some(UiLength::MaxContent),
        "fit-content" | "-webkit-fit-content" => Some(UiLength::FitContent),
        "stretch" | "-webkit-fill-available" => Some(UiLength::Stretch),
        _ if value.starts_with("calc-size(") => crate::values::calc_size(value, allow_auto),
        _ => box_length(value, allow_auto),
    }
}

impl Compilation {
    /// Whether an element's used colour scheme is dark (CSS Color Adjust 1 §2.1): its color-scheme offers dark and the
    /// user prefers it, or offers dark alone; light otherwise (normal included).
    pub(crate) fn used_dark(&self, c: &Computed) -> bool {
        let (light, dark) = (c.color_scheme & 1 != 0, c.color_scheme & 2 != 0);
        dark && (!light || self.cascade.media().dark)
    }
}

/// color-scheme's value as `Computed::color_scheme` keeps it: normal (`page`, the schemes the page supports), or light
/// and dark in any order with only; an unknown word is kept out (a scheme of the future), a value of none of the two
/// known ones is normal. None: invalid.
pub(crate) fn color_scheme_of(value: &str, parent: &Computed, page: u8) -> Option<u8> {
    match value {
        "normal" | "initial" => return Some(page),
        "inherit" | "unset" | "revert" | "revert-layer" => return Some(parent.color_scheme),
        _ => {}
    }
    let mut scheme = 0u8;
    for word in value.split_whitespace() {
        match word {
            "light" => scheme |= 1,
            "dark" => scheme |= 2,
            "only" if scheme & 4 == 0 => scheme |= 4,
            "normal" | "only" => return None,
            _ => {}
        }
    }
    Some(if scheme & 3 == 0 { page } else { scheme })
}

/// Whether a property's value may hold a colour: elsewhere a system colour's word is a name (a transition's property, a
/// font's or a counter's).
pub(super) fn takes_colors(property: &str) -> bool {
    property.contains("color")
        || property.starts_with("border")
        || matches!(
            property,
            "background" | "background-image" | "outline" | "box-shadow" | "text-shadow" | "text-decoration" | "text-emphasis" | "column-rule"
                | "fill" | "stroke" | "filter" | "backdrop-filter" | "mask-image"
        )
}

/// The system colours that a dark used colour scheme changes (CSS Color 4 §6.2), as Chromium has them
/// (`LayoutTheme::DefaultSystemColor`, measured on 152); the others keep their one value.
fn dark_system_color(word: &str) -> Option<&'static str> {
    Some(match word {
        "canvas" | "activecaption" | "appworkspace" | "background" | "inactivecaption" | "infobackground" | "menu" | "scrollbar"
        | "window" => "#121212",
        "canvastext" | "buttontext" | "buttonborder" | "fieldtext" | "activeborder" | "captiontext" | "inactiveborder" | "infotext"
        | "menutext" | "threeddarkshadow" | "threedhighlight" | "threedlightshadow" | "threedshadow" | "windowframe"
        | "windowtext" => "#ffffff",
        "linktext" | "-webkit-link" => "#9e9eff",
        "visitedtext" => "#d0adf0",
        "-webkit-activelink" => "#ff9e9e",
        "buttonface" | "buttonhighlight" | "buttonshadow" | "threedface" => "#6b6b6b",
        "field" => "#3b3b3b",
        "selecteditem" => "#99c8ff",
        "selecteditemtext" => "#3b3b3b",
        _ => return None,
    })
}

/// `value` with its system colours as a dark element has them, those in a url() or a string left alone; None when it
/// has none.
pub(super) fn dark_system_colors(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'#' | b'\\') || b >= 0x80;
    let (mut out, mut kept, mut i) = (String::new(), 0, 0);
    while i < bytes.len() {
        if matches!(bytes[i], b'"' | b'\'') {
            let quote = bytes[i];
            i += 1;
            while i < bytes.len() && bytes[i] != quote {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
        } else if word(bytes[i]) {
            let start = i;
            while i < bytes.len() && word(bytes[i]) {
                i += 1;
            }
            let name = value[start..i].to_ascii_lowercase();
            if bytes.get(i) == Some(&b'(') {
                // An unquoted url()'s address is one token.
                if name == "url" && !value[i + 1..].trim_start().starts_with(['"', '\'']) {
                    i = value[i..].find(')').map_or(bytes.len(), |end| i + end);
                }
            } else if let Some(dark) = dark_system_color(&name) {
                out.push_str(&value[kept..start]);
                out.push_str(dark);
                kept = i;
            }
        } else {
            i += 1;
        }
    }
    (kept > 0).then(|| out + &value[kept..])
}

/// `value` with each light-dark(<light>, <dark>) replaced by the one `dark` picks (CSS Color 5 §6.1), innermost
/// first; None when one is not two values.
pub(crate) fn pick_light_dark(value: &str, dark: bool) -> Option<String> {
    let mut out = value.to_string();
    for _ in 0..64 {
        let lower = out.to_ascii_lowercase();
        let Some(start) = lower.rfind("light-dark(") else { return Some(out) };
        let open = start + "light-dark(".len();
        let mut depth = 1;
        let mut comma = None;
        let mut end = None;
        for (i, b) in out.bytes().enumerate().skip(open) {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                b',' if depth == 1 => {
                    if comma.is_some() {
                        return None;
                    }
                    comma = Some(i);
                }
                _ => {}
            }
        }
        let (comma, end) = (comma?, end?);
        let picked = if dark { &out[comma + 1..end] } else { &out[open..comma] };
        out = format!("{}{}{}", &out[..start], picked.trim(), &out[end + 1..]);
    }
    None
}

impl Compilation {
    /// A value of a registered property with the colours of its element's scheme, where its syntax has some: the side its
    /// `light-dark()` picks, the system colours of a dark element. A colour is computed where it is declared (CSS Properties
    /// and Values API 1 §2.4): what inherits it has that one, whatever its own scheme.
    pub(crate) fn in_scheme(&self, syntax: &crate::registered::Syntax, value: String, c: &Computed) -> String {
        if !syntax.has_colours() {
            return value;
        }
        let dark = self.used_dark(c);
        let value = if value.contains('(') { pick_light_dark(&value, dark).unwrap_or(value) } else { value };
        dark.then(|| dark_system_colors(&value)).flatten().unwrap_or(value)
    }

    /// The registered custom properties the element declares, computed (CSS Properties and Values API 1 §2.4): their
    /// var() substituted, their lengths made pixels at the element's font size, checked against their syntax; one that
    /// does not match is invalid at computed-value time (its parent's value where it inherits, else its initial one).
    fn registered_values(&mut self, c: &mut Computed, parent: &Computed, list: &[Rc<Declaration>], is_root_element: bool) {
        if self.cascade.registered.is_empty() {
            return;
        }
        let mut computed = CustomValues::new();
        self.font_now = c.font_size / f64::from(c.zoom);
        for d in list.iter().filter(|d| d.property.starts_with("--")) {
            let Some(r) = self.cascade.registered.get(&d.property).cloned() else { continue };
            if r.syntax.0.is_none() || WIDE_KEYWORDS.contains(&lower_invariant(d.value.trim()).as_str()) {
                continue;
            }
            let Some(value) = c.custom.value(&d.property).cloned() else { continue };
            // (An address with an attribute's value in it is of no type.)
            let (value, taint) = if has_substitution(&value.text) {
                match self.substitute_any(&value.text, &c.custom, 0, &mut Expansion::default()) {
                    Some((text, taint)) => {
                        let taint = taint_of_declared(&value, &text, taint);
                        (Some(text), taint)
                    }
                    None => (None, Taint::Clean),
                }
            } else {
                (Some(value.text.to_string()), value.taint)
            };
            let value = value.and_then(|value| for_property((value, taint)));
            let rem = if is_root_element { 16.0 } else { self.root_font_size };
            // (Out of the element's zoom, as Chromium keeps them: zoomed where a property uses them, and only there.)
            let unzoomed;
            let base = if c.zoom != 1.0 {
                unzoomed = c.unzoomed();
                &unzoomed
            } else {
                &*c
            };
            let value = value.map(|v| (v.contains('('), resolve_math(&self.resolve_units(&self.in_scheme(&r.syntax, v, base), base.font_size, rem, base))));
            let computed_of = |(calculated, v): (bool, String)| r.syntax.compute(&v).or_else(|| crate::registered::whole(&r.syntax, &v).filter(|_| calculated));
            let now = match value.and_then(computed_of) {
                Some(v) => Some(CustomValue { text: v.into(), taint }),
                None => parent.custom.value(&d.property).filter(|_| r.inherits).cloned().or_else(|| r.initial.as_deref().map(CustomValue::new)),
            };
            computed.insert(d.property.as_str().into(), now);
        }
        if !computed.is_empty() {
            c.custom = self.custom_layer_with(&c.custom, computed);
        }
    }

    /// An element's own layer with some of its values replaced: in the same layer, so that the values it declares beside
    /// them read the new ones.
    pub(crate) fn custom_layer_with(&mut self, layer: &Rc<CustomProperties>, values: CustomValues) -> Rc<CustomProperties> {
        let mut own = layer.own().clone();
        own.extend(values);
        let inherited = layer.inherited().cloned().unwrap_or_default();
        self.custom_layer(&inherited, own)
    }
}

/// A custom property's value, its `var()` replaced in the layer that declares it, for a layer made of several
/// (`CustomProperties::base`); as declared where it reads the environment, which has no place in the page and follows
/// the window. None when it cannot be (invalid at computed-value time).
pub fn computed_where_declared(value: &CustomValue, layer: &CustomProperties) -> Option<CustomValue> {
    if !has_substitution(&value.text) {
        return Some(value.clone());
    }
    let mut environment = false;
    let computed = substitute_in(&value.text, layer, 0, &mut Expansion::default(), &mut |from| {
        if let Outside::Siblings(what) = from {
            return as_written(what);
        }
        // (Nor are the page's functions and what its media queries answer known there.)
        environment = true;
        None
    });
    if environment {
        return Some(value.clone());
    }
    computed.map(|(text, taint)| {
        let taint = taint_of_declared(value, &text, taint);
        CustomValue { text: text.into(), taint }
    })
}

/// `value` with the currentcolor inside its colour functions (`color-mix(in oklab, currentcolor 20%, transparent)`,
/// Tailwind 4's `border-current/20`; the relative syntax's origin) written as `color`, 0xRRGGBBAA; None when it has none.
/// One outside them (a border's, a gradient's stop) stays the keyword, which follows the element's colour by itself.
fn with_current_color(value: &str, color: u32) -> Option<String> {
    const WORD: &str = "currentcolor";
    if !value.contains('(') {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    if !lower.contains(WORD) {
        return None;
    }
    let name = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    // Of each parenthesis open, whether it is a colour function's or inside one.
    let (mut open, mut out, mut kept, mut word) = (Vec::new(), String::new(), 0, 0);
    let bytes = lower.as_bytes();
    let mut quote = None;
    for (i, &b) in bytes.iter().enumerate() {
        if let Some(q) = quote {
            if b == q && bytes[i - 1] != b'\\' {
                quote = None;
            }
        } else if matches!(b, b'"' | b'\'') {
            quote = Some(b);
        } else if b == b'(' {
            let colors = matches!(&lower[word..i], "color-mix" | "color" | "alpha" | "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch");
            open.push(colors || open.last() == Some(&true));
        } else if b == b')' {
            open.pop();
        } else if !name(b) || i > 0 && name(bytes[i - 1]) {
            if !name(b) {
                word = i + 1;
            }
            continue;
        } else if open.last() == Some(&true) && lower[i..].starts_with(WORD) && !bytes.get(i + WORD.len()).is_some_and(|&b| name(b)) {
            out.push_str(&value[kept..i]);
            out.push_str(&format!("#{color:08x}"));
            kept = i + WORD.len();
        }
        word = if name(b) { i } else { i + 1 };
    }
    (kept > 0).then(|| out + &value[kept..])
}

#[cfg(test)]
mod tests {
    use super::with_current_color;

    #[test]
    fn currentcolor_in_a_colour_function_is_the_elements_colour() {
        let of = |v: &str| with_current_color(v, 0x0087FEFF);
        assert_eq!(of("color-mix(in oklch, currentColor 30%, transparent)").as_deref(), Some("color-mix(in oklch, #0087feff 30%, transparent)"));
        assert_eq!(
            of("1px solid rgb(from currentcolor r g b / .3), currentcolor").as_deref(),
            Some("1px solid rgb(from #0087feff r g b / .3), currentcolor")
        );
        assert_eq!(
            of("linear-gradient(currentcolor, color-mix(in srgb,red,currentcolor))").as_deref(),
            Some("linear-gradient(currentcolor, color-mix(in srgb,red,#0087feff))")
        );
        for unchanged in ["currentcolor", "linear-gradient(currentcolor, red)", "url(currentcolor)", "color-mix(in srgb, red, blue)", "drop-shadow(0 0 1px currentcolor)", "rgb(my-currentcolor)"] {
            assert_eq!(of(unchanged), None, "{unchanged}");
        }
    }
}
