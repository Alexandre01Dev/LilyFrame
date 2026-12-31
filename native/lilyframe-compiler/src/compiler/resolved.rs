//! `getComputedStyle`'s resolved values (CSSOM §9): an element's or a pseudo-element's properties as Chromium writes
//! them, `rgb()` colours, lengths in px, keywords; the used value where the layout decides one (`UsedBox`: sizes,
//! margins, paddings, insets, a transformation's matrix). Most come from the computed values the compiler keeps
//! (`Computed`); what it does not keep (`resize`, `will-change`, an alignment keyword...) from the declarations that win
//! in the element's cascade. Longhands only: the bridge writes the shorthands from them (03-html.js, `resolvedStyle`).

use super::compute::expand;
use super::{lower_invariant, transform, Compilation};
use crate::computed::{context, wide, Computed, LineHeightKind};
use crate::css_parser::Declaration;
use crate::html::{ElementId, DOCUMENT};
use crate::motion::{css_color, css_length, css_number, top_level, Easing, StepPosition};
use crate::node::{GridLine, Shadow, CURSOR_NAMES};
use crate::ui::*;
use crate::validity::WIDE_KEYWORDS;
use std::collections::HashSet;
use std::rc::Rc;

/// An element's box as laid out, what the used values are read from. Edges are left, top, right, bottom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsedBox {
    /// The border box's width and height.
    pub size: [f64; 2],
    pub margin: [f64; 4],
    pub border: [f64; 4],
    pub padding: [f64; 4],
    /// The width of its vertical scrollbar and the height of its horizontal one.
    pub scrollbar: [f64; 2],
    /// A box in fragments on its lines (an inline element, not replaced): it has no width nor height of its own.
    pub inline: bool,
    /// An absolutely positioned or fixed box's distances from its containing block's edges.
    pub insets: Option<[f64; 4]>,
    /// The content box of the box around it, which a relatively positioned box's percentages are of.
    pub container: [f64; 2],
    /// A grid's columns, then its rows.
    pub tracks: Option<Box<[super::LaidTracks; 2]>>,
}

impl UsedBox {
    /// The box with all its lengths times `r`.
    fn scaled(&self, r: f64) -> UsedBox {
        let edges = |edges: [f64; 4]| edges.map(|v| v * r);
        UsedBox {
            size: self.size.map(|v| v * r),
            margin: edges(self.margin),
            border: edges(self.border),
            padding: edges(self.padding),
            scrollbar: self.scrollbar.map(|v| v * r),
            inline: self.inline,
            insets: self.insets.map(edges),
            container: self.container.map(|v| v * r),
            tracks: self.tracks.clone().map(|mut both| {
                both.iter_mut().flat_map(|axis| &mut axis.sizes).for_each(|size| *size *= r);
                both
            }),
        }
    }
}

/// Properties the layout does not read, taken as declared: their names (an alias after its standard name) and initial
/// value. Not inherited.
const OWN: &[(&[&str], &str)] = &[
    (&["will-change"], "auto"),
    (&["resize"], "none"),
    (&["touch-action"], "auto"),
    (&["scroll-behavior"], "auto"),
    (&["filter"], "none"),
    (&["backdrop-filter"], "none"),
    (&["clip-path"], "none"),
    (&["perspective"], "none"),
    (&["contain"], "none"),
    (&["content-visibility"], "visible"),
    (&["transform-style"], "flat"),
    (&["transform-box"], "view-box"),
    (&["backface-visibility", "-webkit-backface-visibility"], "visible"),
    (&["scroll-snap-type"], "none"),
    (&["scroll-snap-align"], "none"),
    (&["scroll-snap-stop"], "normal"),
    (&["overflow-anchor"], "auto"),
    (&["background-blend-mode"], "normal"),
    (&["view-transition-name"], "none"),
    (&["shape-outside"], "none"),
    (&["shape-margin"], "0px"),
    (&["shape-image-threshold"], "0"),
    (&["stop-color"], "rgb(0, 0, 0)"),
    (&["stop-opacity"], "1"),
    (&["flood-color"], "rgb(0, 0, 0)"),
    (&["flood-opacity"], "1"),
    (&["lighting-color"], "rgb(255, 255, 255)"),
    (&["vector-effect"], "none"),
    (&["break-before"], "auto"),
    (&["break-after"], "auto"),
    (&["break-inside"], "auto"),
    (&["counter-reset"], "none"),
    (&["counter-increment"], "none"),
    (&["counter-set"], "none"),
    (&["clip"], "auto"),
    (&["-webkit-box-orient"], "horizontal"),
    (&["object-view-box"], "none"),
    (&["overflow-clip-margin"], "0px"),
    (&["x"], "0px"),
    (&["y"], "0px"),
    (&["cx"], "0px"),
    (&["cy"], "0px"),
    (&["r"], "0px"),
    (&["rx"], "auto"),
    (&["ry"], "auto"),
    (&["d"], "none"),
];

/// Those a shorthand of one to four values gives, by their side (top, right, bottom, left) or their axis (x, y).
const PARTS: &[(&str, &str, usize, &str)] = &[
    ("overscroll-behavior-x", "overscroll-behavior", 0, "auto"),
    ("overscroll-behavior-y", "overscroll-behavior", 1, "auto"),
    ("scroll-margin-top", "scroll-margin", 0, "0px"),
    ("scroll-margin-right", "scroll-margin", 1, "0px"),
    ("scroll-margin-bottom", "scroll-margin", 2, "0px"),
    ("scroll-margin-left", "scroll-margin", 3, "0px"),
    ("scroll-padding-top", "scroll-padding", 0, "auto"),
    ("scroll-padding-right", "scroll-padding", 1, "auto"),
    ("scroll-padding-bottom", "scroll-padding", 2, "auto"),
    ("scroll-padding-left", "scroll-padding", 3, "auto"),
];

/// The same, inherited: the nearest ancestor's that declares one. (`fill` and `stroke` are presentation attributes too.)
const INHERITED_AS_DECLARED: &[(&[&str], &str)] = &[
    (&["hyphens"], "manual"),
    (&["hyphenate-limit-chars"], "auto"),
    (&["font-feature-settings"], "normal"),
    (&["-webkit-font-smoothing"], "auto"),
    (&["text-rendering"], "auto"),
    (&["image-rendering"], "auto"),
    (&["quotes"], "auto"),
    (&["tab-size"], "8"),
    (&["text-size-adjust", "-webkit-text-size-adjust"], "auto"),
    (&["empty-cells"], "show"),
    (&["scrollbar-color"], "auto"),
    (&["-webkit-tap-highlight-color"], "rgba(0, 0, 0, 0.18)"),
    (&["fill"], "rgb(0, 0, 0)"),
    (&["fill-opacity"], "1"),
    (&["fill-rule"], "nonzero"),
    (&["clip-rule"], "nonzero"),
    (&["stroke"], "none"),
    (&["stroke-width"], "1px"),
    (&["stroke-opacity"], "1"),
    (&["stroke-linecap"], "butt"),
    (&["stroke-linejoin"], "miter"),
    (&["stroke-miterlimit"], "4"),
    (&["stroke-dasharray"], "none"),
    (&["stroke-dashoffset"], "0px"),
    (&["text-anchor"], "start"),
    (&["paint-order"], "normal"),
];

/// font-variant's longhands and the words of the shorthand that are each one's.
const FONT_VARIANTS: [(&str, &[&str]); 3] = [
    ("font-variant-ligatures", &["none", "common-ligatures", "no-common-ligatures", "discretionary-ligatures", "no-discretionary-ligatures",
        "historical-ligatures", "no-historical-ligatures", "contextual", "no-contextual"]),
    ("font-variant-caps", &["small-caps", "all-small-caps", "petite-caps", "all-petite-caps", "unicase", "titling-caps"]),
    ("font-variant-numeric", &["lining-nums", "oldstyle-nums", "proportional-nums", "tabular-nums", "diagonal-fractions", "stacked-fractions",
        "ordinal", "slashed-zero"]),
];

const BLENDS: [&str; 17] = [
    "normal", "multiply", "screen", "overlay", "darken", "lighten", "color-dodge", "color-burn", "hard-light", "soft-light",
    "difference", "exclusion", "hue", "saturation", "color", "luminosity", "plus-lighter",
];

const GENERIC_FAMILIES: &[&str] = &[
    "serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui", "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded",
    "math", "emoji", "fangsong",
];

impl Compilation {
    /// The resolved values of an element (or of its pseudo-element `pseudo`, named without its colons), `used` its box
    /// if it has one; `only` one property of them, computed alone. None for an element out of the document; empty for a
    /// pseudo-element there is none of.
    pub(super) fn resolved_style(&mut self, element: ElementId, pseudo: Option<&str>, used: Option<&UsedBox>, only: Option<&str>) -> Option<Vec<(&'static str, String)>> {
        let pseudo = pseudo.map(|name| if name == "picker(select)" { "picker" } else { name });
        self.with_resolved(element, pseudo, |it, c, parent| {
            let mut told = if c.zoom == 1.0 {
                it.resolved_table(element, pseudo, c, parent, used, only)
            } else {
                // (Its lengths out of its zoom, those of its box too: CSS Viewport 1 §5; Edge 159 says 10px for a font size of
                // 10px whatever the zoom.)
                let r = 1.0 / f64::from(c.zoom);
                it.resolved_table(element, pseudo, &c.unzoomed(), parent, used.map(|used| used.scaled(r)).as_ref(), only)
            };
            // Its own zoom, not its ancestors' with it.
            if let Some((_, zoom)) = told.iter_mut().find(|(name, _)| *name == "zoom") {
                *zoom = css_number((f64::from(c.zoom) / f64::from(parent.zoom) * 1e6).round() / 1e6);
            }
            write_last(&mut told);
            told
        })
        .map(Option::unwrap_or_default)
    }

    /// Several properties of an element, each as `resolved_style` gives it (nothing for one there is none of): asked at once,
    /// which costs little more than one.
    pub(super) fn resolved_each(&mut self, element: ElementId, names: &[&str]) -> Option<Vec<String>> {
        self.with_resolved(element, None, |it, c, parent| {
            let unzoomed = (c.zoom != 1.0).then(|| c.unzoomed());
            let c = unzoomed.as_ref().unwrap_or(c);
            names.iter().map(|name| it.told_one(element, None, c, parent, name)).collect()
        })?
    }

    /// One property of an element (or of its pseudo-element) whose computed values are `c`, being built: as `resolved_style`
    /// gives it once it is.
    pub(super) fn resolved_one(&mut self, element: ElementId, pseudo: Option<&str>, c: &Computed, parent: &Computed, name: &str) -> String {
        let unzoomed = (c.zoom != 1.0).then(|| c.unzoomed());
        self.told_one(element, pseudo, unzoomed.as_ref().unwrap_or(c), parent, name)
    }

    fn told_one(&mut self, element: ElementId, pseudo: Option<&str>, c: &Computed, parent: &Computed, name: &str) -> String {
        let mut told = self.resolved_table(element, pseudo, c, parent, None, Some(name));
        write_last(&mut told);
        told.pop().map(|(_, value)| value).unwrap_or_default()
    }

    /// A custom property's computed value as the element (or its pseudo-element) has it, its `var()` replaced; None when
    /// it has none.
    pub(super) fn resolved_custom(&mut self, element: ElementId, pseudo: Option<&str>, name: &str) -> Option<String> {
        self.with_resolved(element, pseudo, |it, c, _| {
            let (value, layer) = c.custom.find(name)?;
            let value = if super::apply::has_substitution(&value.text) { it.substitute_static_any(&value.text, layer, 0)?.0 } else { value.text.to_string() };
            Some(value.trim().to_string())
        })??
    }

    /// `f` on the computed values of the element (or of its pseudo-element) and of what it inherits from. An element
    /// without computed values of its own (in a `display: none`, in the head) has them computed for the question, and
    /// nothing of it kept: the next restyle must find the page as it left it. Some(None) for no such pseudo-element.
    pub(super) fn with_resolved<T>(&mut self, element: ElementId, pseudo: Option<&str>, f: impl FnOnce(&mut Self, &Computed, &Computed) -> T) -> Option<Option<T>> {
        if !self.in_document(element) {
            return None;
        }
        super::states::set_states(self.page_state);
        super::apply::start_substitutions();
        let mut absent = Vec::new();
        let mut at = Some(element);
        while let Some(e) = at.filter(|e| *e != DOCUMENT && !self.computed.contains_key(e)) {
            absent.push(e);
            at = self.dom[e].parent;
        }
        let known: Vec<_> = absent
            .iter()
            .map(|e| {
                (
                    self.pseudo_of.contains_key(e),
                    self.viewport_elements.contains(e),
                    self.scheme_elements.contains(e),
                    self.var_dependents.contains_key(e),
                    self.cascade.containers.get(e).cloned(),
                )
            })
            .collect();
        let held = (self.uses_viewport, (self.current_element, self.of_pseudo), self.root_font_size, std::mem::take(&mut self.warnings));
        let (mut sink, mut not_drawn) = (HashSet::new(), HashSet::new());
        for &e in absent.iter().rev() {
            if let Some(parent) = self.inherited_from(e) {
                self.compute(e, &parent, &mut sink, &mut not_drawn);
            }
        }
        // (A pseudo-element's own container may be its element.)
        (self.current_element, self.of_pseudo) = (Some(element), pseudo.is_some());
        let out = match (self.computed.get(&element).cloned(), self.inherited_from(element)) {
            (Some(c), Some(parent)) => Some(match pseudo {
                None => Some(f(self, &c, &parent)),
                Some(name) => match self.pseudo_computed(element, name, &c) {
                    Some(p) => Some(f(self, &p, &c)),
                    None => None,
                },
            }),
            _ => None,
        };
        for (e, (pseudo_of, viewport, scheme, dependents, container)) in absent.iter().zip(known) {
            self.computed.remove(e);
            self.cascade.forget(*e);
            if !pseudo_of {
                self.pseudo_of.remove(e);
            }
            if !viewport {
                self.viewport_elements.remove(e);
            }
            if !scheme {
                self.scheme_elements.remove(e);
            }
            if !dependents {
                self.var_dependents.remove(e);
            }
            match container {
                Some(b) => {
                    self.cascade.containers.insert(*e, b);
                }
                None => {
                    self.cascade.containers.remove(e);
                }
            }
        }
        (self.uses_viewport, (self.current_element, self.of_pseudo), self.root_font_size, self.warnings) = held;
        super::states::set_states((None, None, None, false));
        out
    }

    /// The values an element inherits: its parent's, as its own were computed over.
    fn inherited_from(&self, element: ElementId) -> Option<Computed> {
        if Some(element) == self.root_element {
            return Some(self.root_parent.clone());
        }
        let parent = self.dom[element].parent?;
        if parent == DOCUMENT {
            return Some(Computed::initial());
        }
        Some(self.as_parent_computed(Computed::clone(self.computed.get(&parent)?)))
    }

    /// A pseudo-element's computed values, over its element's; None for a name that is no pseudo-element.
    fn pseudo_computed(&mut self, element: ElementId, name: &str, c: &Computed) -> Option<Computed> {
        let known = matches!(
            name,
            "before" | "after" | "marker" | "placeholder" | "selection" | "first-line" | "first-letter" | "backdrop" | "file-selector-button"
                | "highlight" | "target-text" | "spelling-error" | "grammar-error" | "details-content" | "picker" | "picker-icon" | "checkmark"
        ) || name.starts_with("-webkit-");
        let mut p = Computed::inherit(c);
        if let Some(given) = super::view_transition::of_none(name) {
            let mut given: Vec<_> = given.into_iter().map(Rc::new).collect();
            // (Of a group that is there, with no other in it.)
            let frame = self.dom[element].attr(super::view_transition::FRAME).filter(|_| name.starts_with("view-transition-group-children"));
            given.extend(frame.into_iter().flat_map(crate::css_parser::parse_declarations).map(Rc::new));
            self.apply_declarations(&mut p, c, &given, &mut HashSet::new(), &mut HashSet::new(), false);
            return Some(p);
        }
        if !known {
            return None;
        }
        if name == "marker" {
            // The browser's own rule for it (Chromium's html.css).
            p.white_space = "pre".into();
            p.display = "inline-block".into();
            Rc::make_mut(&mut p.text_other).remove("text-transform");
        }
        if matches!(name, "placeholder" | "-webkit-input-placeholder") {
            (p.color, p.color_canvas_text) = (super::build::PLACEHOLDER, false);
        }
        let list = self.declared_list(element, Some(name));
        self.apply_declarations(&mut p, c, &list, &mut HashSet::new(), &mut HashSet::new(), false);
        Some(p)
    }

    /// The element's declarations (or its pseudo-element's) in the order they apply, shorthands of `font` and of the
    /// logical borders split: what `compute` applies.
    pub(super) fn declared_list(&mut self, element: ElementId, pseudo: Option<&str>) -> Vec<Rc<Declaration>> {
        if let Some((_, list)) = self.listed.as_ref().filter(|(of, _)| super::moments::moved(element, pseudo) == Some(*of)) {
            let list = list.to_vec();
            return self.as_applied(list);
        }
        let inline = if self.dom[element].is_foreign() { None } else { self.dom[element].attr("style") };
        let (own, of_pseudo) = self.cascade.cascade_shared(&self.dom, element, inline);
        let ordered: Vec<Rc<Declaration>> = match pseudo {
            Some(name) if matches!(name, "picker" | "picker-icon" | "checkmark") => self.base_select_part(element, name).unwrap_or_default(),
            Some(name) => of_pseudo.iter().filter(|(which, _)| which == name).map(|(_, d)| d.declaration.clone()).collect(),
            None => {
                let at = own.iter().position(|d| !d.source.starts_with("the browser's defaults")).unwrap_or(own.len());
                let mut ordered: Vec<Rc<Declaration>> = own.iter().map(|d| d.declaration.clone()).collect();
                let mut hints = own.hinted(self.hints(element));
                self.base_select_hints(element, &own, &mut hints);
                ordered.splice(at..at, hints.into_iter().map(Rc::new));
                ordered
            }
        };
        // What its animations give it at this moment, or a keyframe of one: over its normal declarations, under its
        // important ones, as `compute` applies them.
        let mut ordered = ordered;
        let moment = super::moments::moved(element, pseudo).and_then(|key| self.animated.get(&key));
        let given = moment.into_iter().flatten().cloned().map(Rc::new).chain(self.keyframe.iter().flatten().cloned());
        let at = ordered.iter().position(|d| d.important).unwrap_or(ordered.len());
        ordered.splice(at..at, given.collect::<Vec<_>>());
        // Over all of them, one read as if it won (`changes.rs`), then what its transitions give it at this moment.
        if let Some(of) = super::moments::moved(element, pseudo) {
            ordered.extend(self.last_word.iter().filter(|(whose, _)| *whose == of).map(|(_, d)| d.clone()));
            ordered.extend(self.moving_over.get(&of).into_iter().flatten().cloned().map(Rc::new));
        }
        self.as_applied(ordered)
    }

    /// Declarations as `compute` applies them: the shorthands of `font` and of the logical borders split.
    fn as_applied(&mut self, ordered: Vec<Rc<Declaration>>) -> Vec<Rc<Declaration>> {
        // (`font` says font-variant too, which the text has no use for: small-caps or normal.)
        let mut with_variant = Vec::with_capacity(ordered.len());
        for d in ordered {
            let variant = (d.property == "font" && !super::apply::has_substitution(&d.value)).then(|| {
                let small = words(&d.value).iter().any(|w| w.eq_ignore_ascii_case("small-caps"));
                Rc::new(Declaration { property: "font-variant".into(), value: if small { "small-caps" } else { "normal" }.into(), ..(*d).clone() })
            });
            with_variant.push(d);
            with_variant.extend(variant);
        }
        expand(with_variant, &mut HashSet::new(), &mut self.warnings)
    }

    /// The last of `list`'s declarations of one of `names`: which it is and its value, `var()` substituted, trimmed.
    /// None without one, or when it says the initial value.
    pub(super) fn declared(&mut self, list: &[Rc<Declaration>], names: &[&str], c: &Computed) -> Option<(usize, String)> {
        self.font_now = c.font_size / f64::from(c.zoom);
        for d in list.iter().rev() {
            let Some(which) = names.iter().position(|n| *n == d.property) else { continue };
            let (put, substituted) = put_there(&d.value);
            let value = if put { self.substitute(&d.value, &c.custom, 0)? } else { d.value.clone() };
            let value = value.trim();
            if value.is_empty() || WIDE_KEYWORDS.contains(&lower_invariant(value).as_str()) {
                return None;
            }
            // (One the browser drops gives way to the one before it; a value put there by a `var()`, to the initial one.)
            if crate::cascade::refused_declaration(&d.property, value) {
                if substituted {
                    return None;
                }
                continue;
            }
            return Some((which, value.to_string()));
        }
        None
    }

    /// A declared value written as a computed one: its lengths in px, its colours `rgb()`, its spaces and commas as
    /// Chromium's.
    fn tidy_declared(&mut self, value: &str, c: &Computed) -> String {
        self.tidied(value, c, Some(c.color))
    }

    /// The same for `property`: its names left as they are, what a calculation gives brought to what it takes.
    fn tidy_of(&mut self, property: &str, value: &str, c: &Computed) -> String {
        let colored = property.contains("color") && property != "color-scheme"
            || matches!(property, "fill" | "stroke" | "filter" | "backdrop-filter" | "content" | "shape-outside" | "clip-path" | "-webkit-box-reflect")
            || property.contains("image");
        let value = self.tidied(value, c, colored.then_some(c.color));
        let mut value = crate::grammar::into_range(property, &value).unwrap_or(value);
        // (A mix of the text's own colour, known only now.)
        if colored && value.starts_with("color-mix(")
            && let Some(mixed) = crate::css_color::spelled(&value, c.color)
        {
            value = mixed;
        }
        // Four sides, or two of a kind, said once.
        if super::told::is_minimal(property) {
            value = super::told::minimal(&words(&value));
        }
        // (A zero is a length where no other number is one.)
        let zero = |word: &str| crate::grammar::takes(property, word) == Some(true);
        if words(&value).contains(&"0") && (zero("0px") && !zero("7") || property == "baseline-shift") {
            value = words(&value).into_iter().map(|w| if w == "0" { "0px" } else { w }).collect::<Vec<_>>().join(" ").replace(" ,", ",");
        }
        value
    }

    fn tidied(&mut self, value: &str, c: &Computed, color: Option<u32>) -> String {
        let rem = self.root_font_size;
        let picked = lower_invariant(value).contains("light-dark(").then(|| super::apply::pick_light_dark(value, self.used_dark(c))).flatten();
        let value = picked.as_deref().unwrap_or(value);
        let resolved = if value.contains("url(") { value.to_string() } else { self.resolve_units(value, c.font_size, rem, c) };
        tidy(&crate::values::resolve_math(&resolved), color)
    }

    /// The computed values of an element (or of its pseudo-element) as `getComputedStyle` writes them, or the one asked for.
    pub(super) fn resolved_table(&mut self, element: ElementId, pseudo: Option<&str>, c: &Computed, parent: &Computed, used: Option<&UsedBox>, only: Option<&str>) -> Vec<(&'static str, String)> {
        let mut out = self.told_table(element, pseudo, c, parent, used, only);
        for (name, value) in &mut out {
            if let Some(told) = self.told_apart(element, pseudo, name, value, c, used) {
                *value = told;
            }
        }
        if self.wide_page {
            for (name, value) in &mut out {
                if let Some(wide) = self.told_wide(element, pseudo, name, value, c) {
                    *value = wide;
                }
            }
        }
        out
    }

    /// What Edge 159 tells of a few properties where the values computed here say less: a calculation the layout keeps no
    /// more, a picture chosen among several, a name. None: what the table says.
    fn told_apart(&mut self, element: ElementId, pseudo: Option<&str>, name: &str, value: &str, c: &Computed, used: Option<&UsedBox>) -> Option<String> {
        // (Asked for each value of the table: by the names alone.)
        macro_rules! own {
            ($names:expr) => {{
                let list = self.declared_list(element, pseudo);
                self.declared(&list, $names, c).map(|(_, value)| value)
            }};
        }
        if let Some(laid) = used.and_then(|used| used.tracks.as_deref()) {
            match name {
                "grid-template-columns" => return Some(super::tracks::laid_tracks(value, &laid[0])),
                "grid-template-rows" => return Some(super::tracks::laid_tracks(value, &laid[1])),
                // (Its rows, then its columns, before the rest.)
                "grid" => {
                    let mut parts = crate::motion::top_level(value, '/').into_iter().map(|part| part.trim().to_string()).collect::<Vec<_>>();
                    if parts.len() > 2 {
                        (parts[0], parts[1]) = (super::tracks::laid_tracks(&parts[0], &laid[1]), super::tracks::laid_tracks(&parts[1], &laid[0]));
                    }
                    return Some(parts.join(" / "));
                }
                _ => {}
            }
        }
        let bounded = |value: &str| ["min(", "max(", "clamp("].iter().any(|f| value.contains(f)) && value.contains('%');
        match name {
            "cx" | "cy" | "r" | "rx" | "ry" | "x" | "y" | "baseline-shift" => without_unit(&own!(&[name])?, value),
            "stroke-dasharray" | "stroke-dashoffset" | "stroke-width" => {
                let given = self.nearest_declared(element, pseudo, &[name], c)?.1;
                without_unit(&given, value)
            }
            "-webkit-locale" => Some(self.locale(element, c)),
            // (The box of a view transition is in the window whatever the page's scroll, and said to be in what contains it.)
            "position" if self.dom[element].tree == crate::html::VIEW_TRANSITION_TREE && value == "fixed" => Some("absolute".into()),
            // (The browser's sheet's, where the page says nothing.)
            "view-transition-name" if Some(element) == self.root_element && pseudo.is_none() => own!(&[name]).is_none().then(|| "root".into()),
            // (What is drawn on its text, its own lines and those of what is around it: nothing sets it.)
            "-webkit-text-decorations-in-effect" => Some(self.lines_in_effect(element, pseudo)),
            "app-region" => (own!(&["app-region", "-webkit-app-region"])? == "none").then(|| "no-drag".into()),
            "unicode-bidi" if value == "normal" => {
                let mut at = element;
                while pseudo.is_none() {
                    let list = self.declared_list(at, None);
                    let last = list.iter().rev().find(|d| d.property == name)?;
                    if !last.value.trim().eq_ignore_ascii_case("inherit") {
                        return self.declared(&list, &[name], c).map(|(_, value)| as_computed(name, lower_invariant(&value), c.color));
                    }
                    at = self.dom[at].parent.filter(|&p| p != DOCUMENT)?;
                }
                None
            }
            "translate" => own!(&[name]).filter(|value| bounded(value)).map(|value| self.tidy_declared(&value, c)),
            "transform-origin" | "perspective-origin" => {
                let given = own!(&[name, if name == "transform-origin" { "-webkit-transform-origin" } else { "-webkit-perspective-origin" }]).filter(|value| bounded(value))?;
                let size = used.filter(|u| !u.inline)?.size;
                let given = self.tidy_declared(&given, c);
                let mut axis = 0;
                let words = words(&given).into_iter().map(|word| {
                    let of = size[axis.min(1)];
                    axis += 1;
                    if bounded(word) { crate::values::px(&crate::values::resolve_math(&super::paint::percents_of(word, of))).map_or_else(|| word.to_string(), px) } else { word.to_string() }
                });
                let (x, y) = transform::transform_origin(Some(&words.collect::<Vec<_>>().join(" ")), &transform::compiled_length)?;
                Some(format!("{} {}", px(x.points + x.fraction * size[0]), px(y.points + y.fraction * size[1])))
            }
            "letter-spacing" => {
                let given = self.nearest_declared(element, pseudo, &[name], c)?.1;
                given.contains('%').then_some(given).filter(|given| given.contains('(')).map(|given| self.tidy_declared(&given, c))
            }
            "vertical-align" => {
                let given = own!(&[name])?;
                (given.contains('%') && given.contains('(')).then(|| self.tidy_declared(&given, c))
            }
            "font-weight" => {
                let given = crate::values::plain_math(&self.nearest_declared(element, pseudo, &[name], c)?.1).into_owned();
                crate::number::parse_double(given.trim()).filter(|n| n.fract() != 0.0 && *n >= 1.0).map(css_number)
            }
            "font-kerning" | "line-break" if value == "auto" => (self.nearest_declared(element, pseudo, &[name], c)?.1.eq_ignore_ascii_case("normal")).then(|| "normal".into()),
            // (A tag of four letters at most: what an attribute brings may be none.)
            "font-language-override" => (value.starts_with('"') && value.chars().count() > 6).then(|| "normal".into()),
            "min-width" | "min-height" | "max-width" | "max-height" | "flex-basis" => {
                // (A size by the lines' directions says which it is.)
                let (axis, sides) = if name.ends_with("width") { ("width", ["inline-size", "block-size"]) } else { ("height", ["block-size", "inline-size"]) };
                let side = sides[usize::from(c.writing_mode != "horizontal-tb")];
                let of = [name, &match name { "flex-basis" => "flex".to_string(), _ => name.replace(axis, side) }];
                let given = lower_invariant(&own!(&of)?);
                let size = words(&given).into_iter().find(|word| word.starts_with("calc-size("))?;
                Some(calc_size_text(&self.tidy_declared(size, c)))
            }
            "background-image" | "mask-image" => {
                let names: &[&str] = if name == "mask-image" { &["mask-image", "-webkit-mask-image", "mask", "-webkit-mask"] } else { &["background-image", "background"] };
                let given = own!(names).filter(|value| value.contains("image-set("))?;
                let pictures: Vec<String> = super::paint::split_top_level(&given, ',').iter().map(|layer| {
                    let picture = words(layer).into_iter().find(|word| ["url(", "gradient(", "image-set(", "cross-fade("].iter().any(|f| word.contains(f))).unwrap_or("none").to_string();
                    self.tidy_declared(&picture, c)
                }).collect();
                Some(pictures.join(", "))
            }
            "transition-behavior" => {
                let discrete = c.motion.as_ref()?.transition_discrete.as_ref()?;
                Some(discrete.iter().map(|&one| if one { "allow-discrete" } else { "normal" }).collect::<Vec<_>>().join(", "))
            }
            "-webkit-mask-position-x" | "-webkit-mask-position-y" => {
                let layers = c.mask_image.as_deref().map_or(1, |m| super::paint::split_top_level(m, ',').len());
                let given = super::paint::split_top_level(value, ',');
                (given.len() > layers).then(|| given[..layers].join(", "))
            }
            "column-width" | "column-height" | "perspective" | "-webkit-text-stroke-width" | "tab-size" => endless(value),
            _ if name.starts_with("scroll-margin-") => endless(value),
            _ => None,
        }
    }

    /// The lines of the decorations an element's text is drawn with, `none` without any.
    fn lines_in_effect(&mut self, element: ElementId, pseudo: Option<&str>) -> String {
        let (mut at, mut pseudo) = (Some(element), pseudo);
        let mut lines = [false; 3];
        while let Some(e) = at.filter(|&e| e != DOCUMENT) {
            let c = if pseudo.is_some() { None } else { self.computed.get(&e).cloned() };
            let list = self.declared_list(e, pseudo);
            let of = c.as_deref().cloned().unwrap_or_else(Computed::initial);
            if let Some((_, value)) = self.declared(&list, &["text-decoration-line", "text-decoration", "-webkit-text-decoration"], &of) {
                for word in words(&lower_invariant(&value)) {
                    if let Some(i) = ["underline", "overline", "line-through"].iter().position(|line| *line == word) {
                        lines[i] = true;
                    }
                }
            }
            // (They go to no box out of the flow, nor into an inline block's.)
            if pseudo.is_none() && (matches!(of.position.as_str(), "absolute" | "fixed") || of.display.starts_with("inline-") || of.style.float != UiFloat::None) {
                break;
            }
            if pseudo.take().is_none() {
                at = self.dom[e].parent;
            }
        }
        let said: Vec<&str> = ["underline", "overline", "line-through"].into_iter().zip(lines).filter(|(_, on)| *on).map(|(line, _)| line).collect();
        if said.is_empty() { "none".into() } else { said.join(" ") }
    }

    /// The language Edge has an element's `-webkit-locale` say: its own, or the `lang` nearest above it.
    fn locale(&mut self, element: ElementId, c: &Computed) -> String {
        let mut at = element;
        loop {
            let list = self.declared_list(at, None);
            if let Some(last) = list.iter().rev().find(|d| d.property == "-webkit-locale") {
                match lower_invariant(last.value.trim()).as_str() {
                    "initial" => return "auto".into(),
                    "inherit" | "unset" | "revert" | "revert-layer" => {}
                    _ => {
                        if let Some((_, value)) = self.declared(&list, &["-webkit-locale"], c) {
                            return tidy(&value, None);
                        }
                    }
                }
            }
            if let Some(lang) = self.dom[at].attr("lang") {
                return if lang.is_empty() { "auto".into() } else { quoted(lang) };
            }
            match self.dom[at].parent.filter(|&p| p != DOCUMENT) {
                Some(parent) => at = parent,
                None => return "auto".into(),
            }
        }
    }

    /// A colour that is not of the old notations, as it is written (the table has the bytes it is drawn with): declared so
    /// for `name`, or the text's where it is `currentcolor`. None for the others, whose `value` stands.
    fn told_wide(&mut self, element: ElementId, pseudo: Option<&str>, name: &str, value: &str, c: &Computed) -> Option<String> {
        if name == "color" {
            return if c.wide & wide::TEXT != 0 { self.wide_text(element, pseudo, c) } else { None };
        }
        let shadows = matches!(name, "box-shadow" | "text-shadow");
        if !shadows && !name.contains("color") && !matches!(name, "fill" | "stroke") || crate::css_color::is_wide(value) && !value.contains("(from ") || matches!(name, "color-scheme" | "color-interpolation" | "color-rendering") {
            return None;
        }
        let list = self.declared_list(element, pseudo);
        let longhand = [name];
        let names: &[&str] = match name {
            "background-color" => &["background-color", "background"],
            "border-top-color" => &["border-top-color", "border-top", "border-color", "border"],
            "border-right-color" => &["border-right-color", "border-right", "border-color", "border"],
            "border-bottom-color" => &["border-bottom-color", "border-bottom", "border-color", "border"],
            "border-left-color" => &["border-left-color", "border-left", "border-color", "border"],
            "outline-color" => &["outline-color", "outline"],
            "text-decoration-color" => &["text-decoration-color", "-webkit-text-decoration-color", "text-decoration", "-webkit-text-decoration"],
            "text-emphasis-color" => &["text-emphasis-color", "-webkit-text-emphasis-color", "text-emphasis", "-webkit-text-emphasis"],
            "column-rule-color" => &["column-rule-color", "-webkit-column-rule-color", "column-rule", "-webkit-column-rule"],
            "-webkit-text-stroke-color" => &["-webkit-text-stroke-color", "-webkit-text-stroke"],
            "box-shadow" => &["box-shadow", "-webkit-box-shadow"],
            _ => &longhand,
        };
        let is_colour = |word: &&str| {
            let word = lower_invariant(word);
            // (One made of the text's own, `rgb(from currentcolor …)`, is a colour whatever that one is.)
            super::paint::try_color(&word).is_some() || word.contains('(') && word.contains("currentcolor") && super::paint::try_color(&word.replace("currentcolor", "black")).is_some()
        };
        let Some((which, declared)) = self.declared(&list, names, c) else {
            // (Nothing said: `currentcolor` where the text's colour is what is told.)
            return (c.wide & wide::TEXT != 0 && !shadows && value == css_color(c.color)).then(|| self.wide_text(element, pseudo, c)).flatten();
        };
        let picked = if lower_invariant(&declared).contains("light-dark(") { super::apply::pick_light_dark(&declared, self.used_dark(c)) } else { None };
        let declared = picked.unwrap_or(declared);
        if shadows {
            let given = super::paint::split_top_level(&declared, ',');
            let mut told: Vec<String> = super::paint::split_top_level(value, ',');
            let mut any = false;
            for (told, given) in told.iter_mut().zip(&given) {
                let wide = match words(given).into_iter().find(is_colour).map(lower_invariant).as_deref() {
                    Some(colour) if colour != "currentcolor" => crate::css_color::spelled(colour, c.color),
                    _ if c.wide & wide::TEXT != 0 => self.wide_text(element, pseudo, c),
                    _ => None,
                };
                if let (Some(wide), Some(end)) = (wide, told.find(')')) {
                    (*told, any) = (format!("{wide}{}", &told[end + 1..]), true);
                }
            }
            return any.then(|| told.join(", "));
        }
        let words = words(&declared);
        let mut colours = words.iter().copied().filter(|w| is_colour(w));
        let colour = if names[which] == "border-color" {
            let all: Vec<&str> = colours.collect();
            let side = ["border-top-color", "border-right-color", "border-bottom-color", "border-left-color"].iter().position(|side| *side == name)?;
            *match (side, all.len()) {
                (3, 4..) => all.get(3),
                (3 | 1, 2..) => all.get(1),
                (2, 3..) => all.get(2),
                _ => all.first(),
            }?
        } else {
            colours.next().unwrap_or("currentcolor")
        };
        let colour = lower_invariant(colour);
        if colour != "currentcolor" {
            return crate::css_color::spelled(&colour, c.color);
        }
        if c.wide & wide::TEXT == 0 || value != css_color(c.color) { None } else { self.wide_text(element, pseudo, c) }
    }

    /// The colour of a text that is not of the old notations, as it was written where it was given: on the element, or on
    /// one above it.
    fn wide_text(&mut self, element: ElementId, pseudo: Option<&str>, c: &Computed) -> Option<String> {
        let (mut at, mut pseudo, mut c) = (element, pseudo, std::borrow::Cow::Borrowed(c));
        loop {
            let list = self.declared_list(at, pseudo);
            if let Some((_, value)) = self.declared(&list, &["color"], &c) {
                let picked = if value.contains('(') { super::apply::pick_light_dark(&value, self.used_dark(&c)) } else { None };
                let value = lower_invariant(&picked.unwrap_or(value));
                if value != "currentcolor" {
                    // (`currentcolor` in it is what the element would inherit, not what it makes of it.)
                    let around = if pseudo.is_some() { Some(at) } else { self.dom[at].parent };
                    let colour = around.filter(|_| value.contains("currentcolor")).and_then(|p| self.computed.get(&p)).map_or(c.color, |p| p.color);
                    return crate::css_color::spelled(&value, colour);
                }
            }
            if pseudo.take().is_none() {
                at = self.dom[at].parent.filter(|&p| p != DOCUMENT)?;
            }
            c = std::borrow::Cow::Owned(Computed::clone(self.computed.get(&at)?));
        }
    }

    #[allow(clippy::cognitive_complexity)]
    fn told_table(&mut self, element: ElementId, pseudo: Option<&str>, c: &Computed, parent: &Computed, used: Option<&UsedBox>, only: Option<&str>) -> Vec<(&'static str, String)> {
        let mut out: Vec<(&'static str, String)> = Vec::with_capacity(if only.is_some() { 1 } else { 240 });
        // The declarations, read only for what the computed values do not keep.
        let mut list: Option<Vec<Rc<Declaration>>> = None;
        macro_rules! put {
            ($name:expr, $value:expr) => {
                if only.is_none_or(|o| o == $name) {
                    let value: String = $value;
                    out.push(($name, value));
                    if only.is_some() {
                        return out;
                    }
                }
            };
        }
        macro_rules! declared {
            ($names:expr) => {{
                if list.is_none() {
                    list = Some(self.declared_list(element, pseudo));
                }
                self.declared(list.as_ref().unwrap(), $names, c)
            }};
        }
        let s = &c.style;
        let color = |own: Option<u32>| css_color(own.unwrap_or(c.color));
        let root = pseudo.is_none() && self.dom[element].parent == Some(DOCUMENT);
        let out_of_flow = c.position == "absolute" || c.position == "fixed";
        let picked = pseudo.is_none() && !self.base_selects.is_empty() && self.base_select_holds(element);
        let around = if parent.display == "contents" || picked { if picked { c.parent_display.as_ref() } else { parent.parent_display.as_ref() }.unwrap_or(&parent.display) } else { &parent.display };
        let item = matches!(around.as_str(), "flex" | "inline-flex" | "grid" | "inline-grid") && !out_of_flow;
        let boxed = used.filter(|u| !u.inline);

        // The box's kind.
        put!("display", {
            let display = match c.legacy_box.as_deref() {
                Some(l) if l.display.is_some() && !l.clamps() => if l.display == Some(true) { "-webkit-inline-box" } else { "-webkit-box" },
                Some(l) if l.display == Some(false) && c.display == "block" => "flow-root",
                _ if c.ruby == super::ruby::TEXT => "ruby-text",
                _ if c.ruby != 0 => if c.display == "block" { "block ruby" } else { "ruby" },
                _ => c.display.as_str(),
            };
            let block = root || out_of_flow || item || s.float != UiFloat::None;
            match if block { blockified(display) } else { display } {
                // (`flow` on what is no element of MathML: `finish`.)
                "inline-math" | "block-math" if pseudo.is_some() || !super::mathml::is_math(&self.dom[element].tag) => {
                    if display == "block-math" { "block" } else { "inline" }
                }
                "inline-math" => "math",
                "block-math" => "block math",
                other => other,
            }
            .to_string()
        });
        put!("position", c.position.to_string());
        put!("float", if let Some(side) = declared!(&["float"]).map(|(_, v)| lower_invariant(&v)).filter(|v| !out_of_flow && v.starts_with("inline-")) { side } else { if out_of_flow { "none" } else { match s.float { UiFloat::Left => "left", UiFloat::Right => "right", _ => "none" } }.into() });
        let flowing = |v: Option<(usize, String)>| v.map(|(_, v)| lower_invariant(&v)).filter(|v| v.starts_with("inline-"));
        put!("clear", if let Some(side) = flowing(declared!(&["clear"])) { side } else { match s.clear { UiClear::Left => "left", UiClear::Right => "right", UiClear::Both => "both", _ => "none" }.into() });
        put!("visibility", if c.visible || c.skipped { "visible" } else if c.collapsed { "collapse" } else { "hidden" }.into());
        put!("opacity", css_number(c.opacity));
        put!("z-index", c.z_index.map_or("auto".into(), |z| z.to_string()));
        let (overflow_x, overflow_y) = match self.browsers_overflow(element, pseudo) {
            Some(clipped) if c.overflow_x == "visible" && c.overflow_y == "visible" => (clipped, clipped),
            _ => overflow_pair(&c.overflow_x, &c.overflow_y),
        };
        put!("overflow-x", overflow_x.into());
        put!("overflow-y", overflow_y.into());
        put!("box-sizing", if s.box_sizing == UiBoxSizing::BorderBox { "border-box" } else { "content-box" }.into());
        put!("zoom", "1".into());
        put!("math-depth", c.math_depth.to_string());
        put!("math-style", if c.math_compact { "compact" } else { "normal" }.into());
        put!("math-shift", if c.math_shift_compact { "compact" } else { "normal" }.into());
        put!("initial-letter", declared!(&["initial-letter"]).map_or_else(|| "normal".into(), |(_, v)| crate::values::plain_math(&lower_invariant(&v)).into_owned()));
        for (axis, name) in ["contain-intrinsic-width", "contain-intrinsic-height"].into_iter().enumerate() {
            let logical = ["contain-intrinsic-inline-size", "contain-intrinsic-block-size"]
                .into_iter()
                .find(|logical| crate::values::logical_to_physical_in(logical, &c.writing_mode, &c.direction) == name)
                .unwrap_or(name);
            put!(name, declared!(&[name, "contain-intrinsic-size", logical]).map_or_else(|| "none".into(), |(_, v)| intrinsic(&self.tidy_of(name, &v, c), axis)));
        }
        put!("isolation", if c.context_reasons & context::ISOLATION != 0 { "isolate" } else { "auto" }.into());
        put!("mix-blend-mode", BLENDS.get(c.mix_blend as usize).copied().unwrap_or("normal").into());
        put!("pointer-events", match declared!(&["pointer-events"]) {
            Some((_, v)) if !c.pointer_none => lower_invariant(&v),
            _ => if c.pointer_none { "none" } else { "auto" }.into(),
        });
        let typed_in = pseudo.is_none() && self.typed_in(element);
        put!("cursor", match &c.cursor {
            _ if typed_in && declared!(&["cursor"]).is_none() => "text".into(),
            None => "auto".into(),
            // (Its pictures by the addresses written, not by those the window loads them from.)
            Some(cursor) if !cursor.images.is_empty() => match self.nearest_declared(element, pseudo, &["cursor"], c) {
                Some((_, v)) => self.tidy_declared(&v, c),
                None => CURSOR_NAMES[cursor.keyword as usize].into(),
            },
            Some(cursor) => CURSOR_NAMES[cursor.keyword as usize].into(),
        });
        put!("appearance", c.appearance.to_string());
        put!("container-type", match declared!(&["container-type", "container"]) {
            // (The kinds that contain nothing.)
            Some((which, v)) if (which == 0 || v.contains('/')) && (v.contains("scroll-state") || v.contains("anchored")) => {
                lower_invariant(v.split_once('/').map_or(&*v, |(_, kind)| kind).trim())
            }
            _ => match c.container_type { 1 => "inline-size", 2 => "size", _ => "normal" }.into(),
        });
        put!("container-name", c.container_names.as_ref().map_or("none".into(), |n| n.join(" ")));
        let named = |v: &str| v.split_whitespace().any(|w| !matches!(w.to_ascii_lowercase().as_str(), "light" | "dark" | "only" | "normal"));
        put!("color-scheme", match c.color_scheme & 7 {
            _ if let Some((_, v)) = self.nearest_declared(element, pseudo, &["color-scheme"], c).filter(|(_, v)| named(v)) => tidy(&v, None),
            1 => "light".into(),
            2 => "dark".into(),
            3 => "light dark".into(),
            5 => "only light".into(),
            6 => "only dark".into(),
            7 => "only light dark".into(),
            _ => "normal".into(),
        });
        put!("scrollbar-width", c.scrollbar_keyword.to_string());
        put!("scrollbar-gutter", match c.scrollbar_gutter {
            0 => "auto",
            lot48::OVERFLOW_GUTTER_STABLE => "stable",
            _ => "stable both-edges",
        }.into());

        // Colours, backgrounds, borders.
        put!("color", css_color(c.color));
        put!("background-color", color(c.background));
        let mut images: Vec<String> = match (&c.background_layers, &c.background_url) {
            (Some(layers), _) => layers.clone(),
            (None, Some(url)) => vec![format!("url({})", quoted(url))],
            (None, None) => vec!["none".into()],
        };
        // (A shorthand's layer without an image is one: `linear-gradient(…), #abc` has two.)
        if only.is_none_or(|o| o.starts_with("background-"))
            && let Some((1, v)) = declared!(&["background-image", "background"])
        {
            images.resize(top_level(&v, ',').len().max(images.len()), "none".into());
        }
        // (A transition's list of places makes as many layers, before its pictures are there.)
        if let Some(over) = super::moments::moved(element, pseudo).and_then(|key| self.moving_over.get(&key)) {
            let most = over.iter().filter(|d| d.property.starts_with("background-position-")).map(|d| top_level(&d.value, ',').len()).max();
            images.resize(images.len().max(most.unwrap_or(0)), "none".into());
        }
        let layers = images.len().max(1);
        let moving = super::moments::moved(element, pseudo).is_some_and(|key| {
            self.animated.get(&key).into_iter().flatten().any(|d| d.property.starts_with("background-"))
        });
        let each = |list: &Option<Vec<String>>, one: &str, write: &dyn Fn(&str) -> String| -> String {
            // (As many as are declared, whatever pictures there are; one to a picture while an animation moves them.)
            let list: &[String] = list.as_deref().unwrap_or(&[]);
            let list = if moving { &list[..list.len().min(layers)] } else { list };
            if list.is_empty() { write(one) } else { list.iter().map(|v| write(v)).collect::<Vec<_>>().join(", ") }
        };
        put!("background-image", images.iter().map(|i| tidy(i.trim(), c.color)).collect::<Vec<_>>().join(", "));
        put!("background-size", each(&c.background_sizes, &c.background_size, &fill_size));
        put!("background-position", each(&c.background_positions, &c.background_position, &place));
        for (axis, name) in ["background-position-x", "background-position-y"].into_iter().enumerate() {
            put!(name, each(&c.background_positions, &c.background_position, &|value| words(&place(value)).get(axis).map_or_else(|| "0%".into(), ToString::to_string)));
        }
        put!("background-repeat", each(&c.background_repeats, &c.background_repeat, &fill_repeat));
        put!("background-origin", each(&c.background_origins, "padding-box", &|v| v.trim().to_string()));
        put!("background-clip", each(&c.background_clips, c.background_clip.as_deref().unwrap_or("border-box"), &|v| v.trim().to_string()));
        put!("background-attachment", {
            let given: Vec<String> = declared!(&["background-attachment", "background"])
                .map(|(_, v)| {
                    let of = |layer: &str| super::paint::tokens(&lower_invariant(layer)).into_iter().find(|t| matches!(t.as_str(), "fixed" | "local"));
                    top_level(&v, ',').into_iter().map(|l| of(l).unwrap_or_else(|| "scroll".into())).collect()
                })
                .unwrap_or_default();
            each(&(!given.is_empty()).then_some(given), "scroll", &|v| v.to_string())
        });
        for (width, style, rgba, [width_name, style_name, color_name]) in [
            (c.border_top, &c.border_style_top, c.border_color_top, ["border-top-width", "border-top-style", "border-top-color"]),
            (c.border_right, &c.border_style_right, c.border_color_right, ["border-right-width", "border-right-style", "border-right-color"]),
            (c.border_bottom, &c.border_style_bottom, c.border_color_bottom, ["border-bottom-width", "border-bottom-style", "border-bottom-color"]),
            (c.border_left, &c.border_style_left, c.border_color_left, ["border-left-width", "border-left-style", "border-left-color"]),
        ] {
            put!(width_name, px(if matches!(style.as_str(), "none" | "hidden") { 0.0 } else { super::build::line_width(width) }));
            put!(style_name, style.to_string());
            put!(color_name, color(rgba));
        }
        for (at, (x, xp, y, yp, name)) in [
            (c.radii.top_left, c.radii_percent.top_left, c.radii_y.top_left, c.radii_y_percent.top_left, "border-top-left-radius"),
            (c.radii.top_right, c.radii_percent.top_right, c.radii_y.top_right, c.radii_y_percent.top_right, "border-top-right-radius"),
            (c.radii.bottom_right, c.radii_percent.bottom_right, c.radii_y.bottom_right, c.radii_y_percent.bottom_right, "border-bottom-right-radius"),
            (c.radii.bottom_left, c.radii_percent.bottom_left, c.radii_y.bottom_left, c.radii_y_percent.bottom_left, "border-bottom-left-radius"),
        ].into_iter().enumerate() {
            put!(name, {
                let math = |at: usize| c.radii_math.as_ref().and_then(|math| math[at].as_ref()).map(|one| tidy(one, None));
                let (x, y) = (math(at).unwrap_or_else(|| points_and_percent(x, xp)), math(at + 4).unwrap_or_else(|| points_and_percent(y, yp)));
                if x == y { x } else { format!("{x} {y}") }
            });
        }
        put!("outline-style", c.outline_style.to_string());
        put!("outline-width", px(super::build::line_width(c.outline_width)));
        put!("outline-color", color(c.outline_color));
        put!("outline-offset", px(super::build::line_offset(c.outline_offset)));
        put!("box-shadow", shadows(c.box_shadows.as_deref(), c.color, true));
        put!("object-fit", c.object_fit.to_string());
        put!("object-position", place(&c.object_position));
        put!("mask-image", c.mask_image.as_deref().map_or("none".into(), |m| tidy(m, c.color)));
        // (As many layers as pictures, those that are `none` too: asked of what is declared, and only for a mask's.)
        let pictures = match c.mask_image.as_deref() {
            Some(m) => super::paint::split_top_level(m, ',').len(),
            None if only.is_none_or(|o| o.contains("mask")) => declared!(&["mask-image", "mask"]).map_or(1, |(_, v)| super::paint::split_top_level(&v, ',').len()),
            None => 1,
        };
        let each = |list: &str, f: fn(&str) -> String| {
            let list = super::paint::split_top_level(list, ',');
            (0..pictures).map(|i| f(list[i % list.len()].trim())).collect::<Vec<_>>().join(", ")
        };
        put!("mask-size", c.mask_size.as_deref().map_or("auto".into(), |l| each(l, fill_size)));
        put!("mask-position", c.mask_position.as_deref().map_or("0% 0%".into(), |l| each(l, place)));
        put!("mask-repeat", c.mask_repeat.as_deref().map_or("repeat".into(), |l| each(l, fill_repeat)));
        put!("mask-origin", c.mask_origin.as_deref().map_or("border-box".into(), |l| each(l, str::to_string)));
        put!("mask-clip", c.mask_clip.as_deref().map_or("border-box".into(), |l| each(l, str::to_string)));
        put!("mask-composite", if let Some((_, v)) = declared!(&["mask-composite", "mask"]).filter(|(which, v)| *which == 0 && !["add", "subtract", "intersect", "exclude"].contains(&v.as_str()) && !v.contains(',')) { lower_invariant(&v) } else { c.mask_composite.as_deref().map_or("add".into(), |l| each(l, str::to_string)) });

        // Text.
        let other = |name: &str, initial: &str| c.text_other.get(name).cloned().unwrap_or_else(|| initial.to_string());
        put!("font-size", px(c.font_size));
        // (As this element's own declaration has it: another's may be in other letters.)
        let own_family = self.nearest_declared(element, pseudo, &["font-family"], c).map(|(_, v)| v).filter(|v| lower_invariant(v) == *c.font_family);
        put!("font-family", self.family_as_written(&c.font_family, own_family.as_deref()));
        put!("font-weight", c.font_weight.to_string());
        put!("font-style", c.font_style.to_string());
        put!("font-stretch", match c.text_other.get("font-stretch").map(String::as_str) {
            Some("ultra-condensed") => "50%".into(),
            Some("extra-condensed") => "62.5%".into(),
            Some("condensed") => "75%".into(),
            Some("semi-condensed") => "87.5%".into(),
            Some("semi-expanded") => "112.5%".into(),
            Some("expanded") => "125%".into(),
            Some("extra-expanded") => "150%".into(),
            Some("ultra-expanded") => "200%".into(),
            Some(written) => written.to_string(),
            None => "100%".into(),
        });
        put!("font-kerning", other("font-kerning", "auto"));
        put!("font-optical-sizing", other("font-optical-sizing", "auto"));
        put!("font-variation-settings", other("font-variation-settings", "normal"));
        put!("font-size-adjust", self.size_adjust_of(c));
        put!("line-height", match c.line_height_kind {
            LineHeightKind::Normal => "normal".into(),
            LineHeightKind::Number => px(c.line_height * c.font_size),
            LineHeightKind::Length => px(c.line_height),
        });
        put!("letter-spacing", match c.text_other.get("letter-spacing") {
            Some(share) if c.letter_spacing == 0.0 => format!("{share}%"),
            Some(share) => format!("calc({share}% + {})", px(c.letter_spacing)),
            None if c.letter_spacing == 0.0 => "normal".into(),
            None => px(c.letter_spacing),
        });
        put!("word-spacing", tidy(&other("word-spacing", "0px"), c.color));
        put!("text-align", c.text_align.to_string());
        put!("text-combine-upright", other("text-combine-upright", "none"));
        put!("text-align-last", other("text-align-last", "auto"));
        put!("text-justify", other("text-justify", "auto"));
        put!("text-autospace", other("text-autospace", "no-autospace"));
        put!("text-fit", other("text-fit", "none"));
        put!("text-indent", tidy(&other("text-indent", "0px"), c.color));
        put!("text-transform", other("text-transform", "none"));
        put!("text-decoration-line", if let Some((_, v)) = declared!(&["text-decoration-line", "text-decoration"]).filter(|(_, v)| ["blink", "spelling-error", "grammar-error"].iter().any(|w| v.contains(w))) {
            // (Those nothing is drawn of.)
            words(&v).into_iter().filter(|w| crate::grammar::takes("text-decoration-line", w) == Some(true)).collect::<Vec<_>>().join(" ")
        } else {
            let lines: Vec<&str> = [(c.underline_own, "underline"), (c.overline_own, "overline"), (c.line_through_own, "line-through")]
                .iter()
                .filter(|l| l.0)
                .map(|l| l.1)
                .collect();
            if lines.is_empty() { "none".into() } else { lines.join(" ") }
        });
        put!("text-decoration-color", color(c.decoration_color));
        put!("text-decoration-style", c.decoration_style.clone().unwrap_or_else(|| "solid".into()));
        put!("text-decoration-thickness", match declared!(&["text-decoration-thickness", "text-decoration"]) {
            Some((0, v)) => self.tidy_declared(&v, c),
            Some((_, v)) => {
                let given = words(&v).into_iter().find(|w| super::paint::is_thickness(&lower_invariant(w)));
                given.map_or_else(|| "auto".into(), |w| self.tidy_declared(w, c))
            }
            None => "auto".into(),
        });
        put!("text-underline-offset", tidy(&other("text-underline-offset", "auto"), c.color));
        put!("hyphenate-character", c.text_other.get("hyphenate-character").map_or_else(|| "auto".into(), |string| quoted(&unquoted(string))));
        put!("text-emphasis-style", match other("text-emphasis-style", "none") {
            // (The mark a fill alone is of: a dot along a line, a sesame down one.)
            fill if matches!(fill.as_str(), "filled" | "open") => {
                let mark = if c.writing_mode.starts_with("horizontal") { "dot" } else { "sesame" };
                if fill == "open" { format!("open {mark}") } else { mark.into() }
            }
            style => style,
        });
        put!("text-emphasis-color", color(c.text_other.get("text-emphasis-color").and_then(|v| super::paint::try_color(v)).flatten()));
        put!("text-emphasis-position", match other("text-emphasis-position", "over") {
            position if position.ends_with(" right") => position[..position.len() - 6].into(),
            position => position,
        });
        put!("text-overflow", match declared!(&["text-overflow"]) {
            Some((_, v)) if v.starts_with(['"', '\'']) => tidy(&v, None),
            _ => if c.text_overflow_ellipsis { "ellipsis" } else { "clip" }.into(),
        });
        put!("text-shadow", shadows(c.text_shadows.as_ref().map(|s| s.as_slice()), c.color, false));
        let area = pseudo.is_none() && self.dom[element].tag == "textarea";
        put!("white-space", if area && declared!(&["white-space"]).is_none() { "pre-wrap".into() } else { c.white_space.to_string() });
        put!("white-space-collapse", match c.white_space.as_str() {
            "pre" | "pre-wrap" => "preserve",
            "pre-line" => "preserve-breaks",
            "break-spaces" => "break-spaces",
            _ => "collapse",
        }.into());
        put!("text-wrap-mode", if matches!(c.white_space.as_str(), "nowrap" | "pre") { "nowrap" } else { "wrap" }.into());
        put!("text-wrap-style", match c.text_other.get("text-wrap-style").map(String::as_str) {
            Some(style @ ("balance" | "pretty" | "stable")) => style.into(),
            _ => "auto".into(),
        });
        put!("word-break", other("word-break", "normal"));
        put!("overflow-wrap", if area && declared!(&["overflow-wrap", "word-wrap"]).is_none() { "break-word".into() } else { c.text_other.get("overflow-wrap").or_else(|| c.text_other.get("word-wrap")).cloned().unwrap_or_else(|| "normal".into()) });
        put!("line-break", other("line-break", "auto"));
        put!("text-orientation", match other("text-orientation", "mixed") { v if v == "sideways-right" => "sideways".into(), v => v });
        put!("direction", c.direction.to_string());
        put!("writing-mode", c.writing_mode.to_string());
        put!("unicode-bidi", match declared!(&["unicode-bidi"]) { Some((_, v)) => as_computed("unicode-bidi", lower_invariant(&v), c.color), None => "normal".into() });
        put!("field-sizing", if c.field_sizing { "content" } else { "fixed" }.into());
        put!("baseline-source", match s.baseline_flags {
            crate::ui::UiBaselineFlags::SourceFirst => "first",
            crate::ui::UiBaselineFlags::SourceLast => "last",
            _ => "auto",
        }.into());
        put!("vertical-align", match s.vertical_align {
            UiVerticalAlign::Sub => "sub".into(),
            UiVerticalAlign::Super => "super".into(),
            UiVerticalAlign::TextTop => "text-top".into(),
            UiVerticalAlign::TextBottom => "text-bottom".into(),
            UiVerticalAlign::Middle => "middle".into(),
            UiVerticalAlign::Top => "top".into(),
            UiVerticalAlign::Bottom => "bottom".into(),
            UiVerticalAlign::Length => px(s.vertical_align_value),
            UiVerticalAlign::Percent => format!("{}%", css_number(s.vertical_align_value)),
            _ => "baseline".into(),
        });
        put!("-webkit-text-fill-color", color(c.text_fill_color));
        put!("-webkit-line-clamp", c.legacy_box.as_ref().filter(|l| l.line_clamp > 0).map_or("none".into(), |l| l.line_clamp.to_string()));
        put!("caret-color", color(c.caret_color));
        put!("accent-color", c.accent_color.map_or("auto".into(), color));
        put!("orphans", if c.orphans == 0 { 2 } else { c.orphans }.to_string());
        put!("widows", if c.widows == 0 { 2 } else { c.widows }.to_string());
        put!("list-style-type", match c.list_style_type.as_str() {
            text if text.starts_with(['"', '\'']) => tidy(text, c.color),
            name => name.to_string(),
        });
        put!("list-style-position", if c.list_inside { "inside" } else { "outside" }.into());
        put!("list-style-image", match self.nearest_declared(element, pseudo, &["list-style-image", "list-style"], c) {
            // (Kept as an address alone: any other picture is as it is declared.)
            Some((_, v)) if v.contains("gradient(") || v.contains("image-set(") => {
                let image = words(&v).into_iter().find(|w| w.contains("gradient(") || w.contains("image-set(")).unwrap_or("none").to_string();
                self.tidy_declared(&image, c)
            }
            _ => c.list_style_image.as_deref().map_or("none".into(), |u| format!("url({})", quoted(u))),
        });
        put!("user-select", {
            // `auto` computes to its parent's none, all or text (CSS UI 4 §6.1).
            let kept = self.nearest_declared(element, pseudo, &["user-select", "-webkit-user-select"], c).map(|(_, v)| lower_invariant(&v));
            kept.unwrap_or_else(|| if c.selectable { "auto" } else { "none" }.into())
        });

        // Sizes and places.
        for (axis, name, length) in [(0, "width", &s.width), (1, "height", &s.height)] {
            put!(name, match boxed {
                Some(u) => px(content_size(u, axis, s.box_sizing == UiBoxSizing::BorderBox)),
                None => size_of(length, "auto"),
            });
        }
        let least = |length: &UiLength| if length.unit == UiLengthUnit::Auto && !item { "0px".to_string() } else { size_of(length, "auto") };
        put!("min-width", least(&s.min_width));
        put!("min-height", least(&s.min_height));
        put!("max-width", size_of(&s.max_width, "none"));
        put!("max-height", size_of(&s.max_height, "none"));
        let sides = |e: &UiEdgeLengths| [e.left, e.top, e.right, e.bottom];
        for (i, margin, padding, inset) in [(1, "margin-top", "padding-top", "top"), (2, "margin-right", "padding-right", "right"), (3, "margin-bottom", "padding-bottom", "bottom"), (0, "margin-left", "padding-left", "left")] {
            let edge = |given: UiLength, laid: Option<f64>| match laid {
                Some(v) if given.unit != UiLengthUnit::Points => px(v),
                _ => size_of(&given, "auto"),
            };
            put!(margin, edge(sides(&s.margin)[i], used.map(|u| u.margin[i])));
            put!(padding, edge(sides(&s.padding)[i], used.map(|u| u.padding[i])));
            put!(inset, inset_of(i, &sides(&s.inset), &c.position, used));
        }
        put!("aspect-ratio", match declared!(&["aspect-ratio"]) {
            Some((_, v)) => ratio(&crate::values::plain_math(&v)),
            None => self.attribute_ratio(element, pseudo).unwrap_or_else(|| "auto".into()),
        });

        // Flex, grid, columns, tables.
        put!("flex-direction", match s.direction {
            UiFlexDirection::RowReverse => "row-reverse",
            UiFlexDirection::Column => "column",
            UiFlexDirection::ColumnReverse => "column-reverse",
            _ => "row",
        }.into());
        put!("flex-wrap", match UiFlexWrap(s.wrap.0 & 0xff) { UiFlexWrap::Wrap => "wrap", UiFlexWrap::WrapReverse => "wrap-reverse", UiFlexWrap::Balance => "balance", UiFlexWrap::BalanceReverse => "wrap-reverse balance", _ => "nowrap" }.into());
        put!("flex-grow", css_number(s.grow));
        put!("flex-shrink", css_number(s.shrink));
        put!("flex-basis", match declared!(&["flex-basis", "flex"]) {
            Some((_, v)) if v.split_whitespace().next_back().is_some_and(|w| w.eq_ignore_ascii_case("content")) => "content".into(),
            // (`flex: 1`: none of its lengths, a percentage of nothing, Blink's `flex` shorthand.)
            Some((1, v)) if v.split_whitespace().all(|w| crate::number::parse_double(w).is_some()) && v.split_whitespace().count() < 3 => "0%".into(),
            _ => size_of(&s.basis, "auto"),
        });
        put!("order", s.order.to_string());
        put!("row-gap", size_of(&s.row_gap, "normal"));
        put!("column-gap", size_of(&s.column_gap, "normal"));
        for (name, both, initial, second) in [
            ("justify-content", "place-content", "normal", true),
            ("align-content", "place-content", "normal", false),
            ("justify-items", "place-items", "normal", true),
            ("align-items", "place-items", "normal", false),
            ("justify-self", "place-self", "auto", true),
            ("align-self", "place-self", "auto", false),
        ] {
            put!(name, match declared!(&[name, both]) {
                None => initial.into(),
                Some((0, v)) => alignment(&v),
                Some((_, v)) => {
                    let groups = crate::validity::alignment_groups(&lower_invariant(&v)).unwrap_or_default();
                    // (A baseline alone is the lines' own: `place-content` in `apply`.)
                    if both == "place-content" && second && groups.len() == 1 && groups[0].ends_with("baseline") {
                        "start".into()
                    } else {
                        if second { groups.last() } else { groups.first() }.map_or_else(|| initial.into(), |group| alignment(group))
                    }
                }
            });
        }
        // (`dense` alone, the rows' flow left out: Chromium.)
        put!("grid-auto-flow", match (c.grid_flow.has(UiGridFlow::Column), c.grid_flow.has(UiGridFlow::Dense)) {
            (false, false) => "row",
            (true, false) => "column",
            (false, true) => "dense",
            (true, true) => "column dense",
        }.into());
        put!("grid-row-start", grid_line(&c.grid_row_start));
        put!("grid-row-end", grid_line(&c.grid_row_end));
        put!("grid-column-start", grid_line(&c.grid_column_start));
        put!("grid-column-end", grid_line(&c.grid_column_end));
        put!("column-count", if c.column_count == 0 { "auto".into() } else { c.column_count.to_string() });
        put!("column-width", match declared!(&["column-width", "columns"]) {
            // (Kept at none for auto: a length of none is said as it is.)
            Some((_, v)) if c.column_width == 0.0 && words(&v).into_iter().any(|w| crate::grammar::takes("padding-top", &lower_invariant(w)) == Some(true)) => "0px".into(),
            _ if c.column_width == 0.0 => "auto".into(),
            _ => px(c.column_width),
        });
        put!("column-height", match c.column_height {
            0.0 => "auto".into(),
            // (What stands for a height of 0, at any zoom: `UiMulticol::LEAST_HEIGHT`.)
            height if height <= crate::ui::UiMulticol::LEAST_HEIGHT * f64::from(c.zoom).max(1.0) => "0px".into(),
            height => px(height),
        });
        let has = |bits: u32| c.multicol_flags & bits != 0;
        use crate::ui::multicol_flags as columns;
        put!("column-wrap", if has(columns::WRAP_WRAP) { "wrap" } else if has(columns::WRAP_NOWRAP) { "nowrap" } else { "auto" }.into());
        put!("column-fill", if has(columns::FILL_AUTO) { "auto" } else { "balance" }.into());
        put!("column-span", if has(columns::SPAN_ALL) { "all" } else { "none" }.into());
        put!("table-layout", if UiTableLayout(s.table_layout.0 & 0xff) == UiTableLayout::Fixed { "fixed" } else { "auto" }.into());
        put!("border-collapse", if c.border_collapse { "collapse" } else { "separate" }.into());
        // (In 64ths of the screen's pixels, as it is used: Edge 159 says 0.390625px for 0.4px.)
        let unit = |v: f64| {
            let screen = lilyframe_truetype::screen_scale();
            f64::from(((v * screen) as f32 * 64.0).trunc()) / 64.0 / screen
        };
        put!("border-spacing", pair(px(unit(c.border_spacing_x)), px(unit(c.border_spacing_y))));
        put!("caption-side", if c.caption_bottom { "bottom" } else { "top" }.into());

        // Transforms, transitions, animations.
        let motion = c.motion.as_deref();
        let [width, height] = boxed.map_or([0.0; 2], |u| u.size);
        put!("transform", match motion.and_then(|m| m.transform.as_deref()).and_then(|t| transform::functions_in_depth(t, &transform::compiled_length)) {
            None => "none".into(),
            Some(list) => {
                transform::matrix_text(list.at(width, height))
            }
        });
        put!("transform-origin", {
            let given = motion.and_then(|m| m.transform_origin.as_deref());
            let z = transform::origin_z(given, &transform::compiled_length);
            let deep = if z == 0.0 { String::new() } else { format!(" {}", px(z)) };
            match transform::transform_origin(given, &transform::compiled_length) {
                Some((x, y)) if used.is_some() => format!("{} {}{deep}", px(x.points + x.fraction * width), px(y.points + y.fraction * height)),
                Some((x, y)) => format!("{} {}{deep}", points_and_percent(x.points, x.fraction * 100.0), points_and_percent(y.points, y.fraction * 100.0)),
                None => "50% 50%".into(),
            }
        });
        put!("perspective-origin", {
            let given = declared!(&["perspective-origin"]).map(|(_, v)| self.tidy_declared(&v, c)).map(|v| if words(&v).len() > 2 { place(&v) } else { v });
            match transform::transform_origin(given.as_deref(), &transform::compiled_length) {
                Some((x, y)) if used.is_some() => format!("{} {}", px(x.points + x.fraction * width), px(y.points + y.fraction * height)),
                Some((x, y)) => format!("{} {}", points_and_percent(x.points, x.fraction * 100.0), points_and_percent(y.points, y.fraction * 100.0)),
                None if used.is_some() => format!("{} {}", px(width / 2.0), px(height / 2.0)),
                None => "50% 50%".into(),
            }
        });
        let written = |value: Option<&String>| value.map_or("none".into(), |v| tidy(v, c.color));
        put!("translate", as_computed("translate", written(motion.and_then(|m| m.translate.as_ref())), c.color));
        put!("rotate", as_computed("rotate", written(motion.and_then(|m| m.rotate.as_ref())), c.color));
        put!("scale", as_computed("scale", written(motion.and_then(|m| m.scale.as_ref())), c.color));
        let several = |list: Option<&Vec<String>>, initial: &str, write: &dyn Fn(&str) -> String| match list {
            Some(l) if !l.is_empty() => l.iter().map(|v| write(v)).collect::<Vec<_>>().join(", "),
            _ => initial.to_string(),
        };
        let same = |v: &str| v.to_string();
        put!("transition-property", several(motion.and_then(|m| m.transition_properties.as_ref()), "all", &same));
        put!("transition-duration", several(motion.and_then(|m| m.transition_durations.as_ref()), "0s", &time));
        put!("transition-timing-function", several(motion.and_then(|m| m.transition_easings.as_ref()), "ease", &easing));
        put!("transition-delay", several(motion.and_then(|m| m.transition_delays.as_ref()), "0s", &time));
        let animations = motion.and_then(|m| m.animations.as_ref());
        put!("animation-name", several(animations.map(|a| &a.names), "none", &|v| v.replace(' ', "\\ ")));
        put!("animation-duration", several(animations.map(|a| &a.durations), "0s", &time));
        put!("animation-timing-function", several(animations.map(|a| &a.easings), "ease", &easing));
        put!("animation-delay", several(animations.map(|a| &a.delays), "0s", &time));
        put!("animation-iteration-count", several(animations.map(|a| &a.iterations), "1", &|v| crate::number::parse_double(v).map_or_else(|| v.to_string(), css_number)));
        put!("animation-direction", several(animations.map(|a| &a.directions), "normal", &same));
        put!("animation-fill-mode", several(animations.map(|a| &a.fills), "none", &same));
        put!("animation-play-state", several(animations.map(|a| &a.states), "running", &same));

        put!("content", {
            let given = declared!(&["content"]).map(|(_, v)| content(&v, c.color)).filter(|v| v != "none" || pseudo.is_some());
            given.unwrap_or_else(|| if matches!(pseudo, Some("before" | "after")) { "none" } else { "normal" }.into())
        });
        for (names, initial) in OWN {
            put!(names[0], match declared!(names) {
                Some((_, v)) => as_computed(names[0], self.tidy_of(names[0], &v, c), c.color),
                None if area && names[0] == "resize" => "both".into(),
                None => initial.to_string(),
            });
        }
        for &(name, short, at, initial) in PARTS {
            put!(name, {
                // (Its logical name, and those of the axis's two sides or of the whole axis.)
                let logical: Vec<String> = ["-inline", "-block", "-inline-start", "-inline-end", "-block-start", "-block-end"]
                    .iter()
                    .map(|part| format!("{short}{part}"))
                    .collect();
                let physical = |logical: &str| crate::values::logical_to_physical_in(logical, &c.writing_mode, &c.direction) == name;
                let of = |logical: &&String| match logical.strip_suffix("-inline").or_else(|| logical.strip_suffix("-block")) {
                    Some(_) => physical(&format!("{logical}-start")) || physical(&format!("{logical}-end")) || physical(logical),
                    None => physical(logical),
                };
                let names: Vec<&str> = [name, short].into_iter().chain(logical.iter().filter(of).map(String::as_str)).collect();
                let value = match declared!(&names) {
                    Some((0, v)) => v,
                    Some((which @ 2.., v)) => {
                        let parts = words(&v);
                        let end = usize::from(physical(&format!("{}-end", names[which])));
                        parts.get(end).or(parts.first()).map_or_else(|| initial.to_string(), |p| p.to_string())
                    }
                    Some((_, v)) => {
                        let parts = words(&v);
                        // (A side left out is the opposite's, a left the right's, all the first's.)
                        let part = parts.get(at).or_else(|| parts.get(at.saturating_sub(2))).or(parts.first());
                        part.map_or_else(|| initial.to_string(), |p| p.to_string())
                    }
                    None => initial.to_string(),
                };
                as_computed(name, self.tidy_of(name, &value, c), c.color)
            });
        }
        for (names, initial) in INHERITED_AS_DECLARED {
            put!(names[0], match self.nearest_declared(element, pseudo, names, c) {
                Some((_, v)) => as_computed(names[0], self.tidy_of(names[0], &v, c), c.color),
                None => initial.to_string(),
            });
        }
        for &(names, initial, inherits) in super::told::LONGHANDS {
            for name in names.split(' ') {
                put!(name, self.told(element, pseudo, name, inherits, c).unwrap_or_else(|| if initial == "currentcolor" { css_color(c.color) } else { initial.to_string() }));
            }
        }
        // (Asked by their name alone: a list of the values has the longhands.)
        if let Some(asked) = only
            && out.is_empty()
            && let Some(name) = super::told::SHORTHANDS.split(' ').find(|name| *name == asked)
        {
            let told = super::told::together(name, &mut |longhand| {
                self.resolved_table(element, pseudo, c, parent, used, Some(longhand)).pop().map(|(name, value)| said_otherwise(name, &value).unwrap_or(value)).unwrap_or_default()
            });
            out.push((name, told));
            return out;
        }
        if only.is_none_or(|o| o.starts_with("font-variant")) {
            let mut every: Vec<String> = Vec::new();
            for (name, own) in FONT_VARIANTS {
                let given = self.nearest_declared(element, pseudo, &[name, "font-variant"], c).map(|(_, v)| lower_invariant(&v));
                // (A list's marker: the browser's own rule for it.)
                let given = given.or_else(|| (name == "font-variant-numeric" && pseudo == Some("marker")).then(|| "tabular-nums".into())).unwrap_or_default();
                let of: Vec<&str> = given.split_whitespace().filter(|w| own.contains(w)).collect();
                every.extend((!of.is_empty()).then(|| of.join(" ")));
                put!(name, if of.is_empty() { "normal".into() } else { of.join(" ") });
            }
            if only == Some("font-variant") {
                for name in ["font-variant-alternates", "font-variant-east-asian", "font-variant-position", "font-variant-emoji"] {
                    // (The alternates after the capitals, the others last.)
                    let at = if name == "font-variant-alternates" { usize::from(!every.is_empty() && every.len() > 1) } else { every.len() };
                    if let Some(own) = self.told(element, pseudo, name, true, c) {
                        every.insert(at.min(every.len()), own);
                    }
                }
            }
            put!("font-variant", if every.is_empty() { "normal".into() } else { every.join(" ") });
        }
        for (name, initial) in [("border-image-source", "none"), ("border-image-slice", "100%"), ("border-image-width", "1"), ("border-image-outset", "0"), ("border-image-repeat", "stretch")] {
            put!(name, match declared!(&[name, "border-image", "-webkit-border-image"]) {
                Some((0, v)) => self.tidy_of(name, &v, c),
                // (Its old name fills the middle where it says a slice.)
                Some((2, v)) if name == "border-image-slice" && border_image_part(name, &v).is_some_and(|v| !v.contains("fill")) => {
                    let sides = border_image_part(name, &v).unwrap_or_default();
                    self.tidy_of(name, &format!("{sides} fill"), c)
                }
                Some((_, v)) => border_image_part(name, &v).map_or_else(|| initial.to_string(), |v| self.tidy_of(name, &v, c)),
                None => initial.to_string(),
            });
        }
        out
    }

    /// A text field, whose pointer is the caret's.
    fn typed_in(&self, element: ElementId) -> bool {
        let node = &self.dom[element];
        let kind = lower_invariant(node.attr("type").unwrap_or("text"));
        let other = ["date", "datetime-local", "month", "week", "time", "file", "range", "color", "checkbox", "radio", "submit", "button", "reset", "image", "hidden"];
        node.tag == "textarea" || (node.tag == "input" && !other.contains(&kind.as_str()))
    }

    /// What the browser's own rules clip an element's `visible` content to (Chromium 152, measured by element).
    fn browsers_overflow(&self, element: ElementId, pseudo: Option<&str>) -> Option<&'static str> {
        let node = &self.dom[element];
        match node.tag.as_str() {
            _ if pseudo.is_some() || node.tree == crate::html::VIEW_TRANSITION_TREE => None,
            "textarea" => Some("auto"),
            "input" => (!["range", "checkbox", "radio"].contains(&lower_invariant(node.attr("type").unwrap_or("text")).as_str())).then_some("clip"),
            "img" | "canvas" | "video" | "iframe" | "object" | "embed" | "select" => Some("clip"),
            _ => None,
        }
    }

    /// The value of a longhand of `told::LONGHANDS`, from the declarations of it or of a shorthand that gives it; None for
    /// its initial one.
    pub(super) fn told(&mut self, element: ElementId, pseudo: Option<&str>, name: &str, inherits: bool, c: &Computed) -> Option<String> {
        self.font_now = c.font_size / f64::from(c.zoom);
        let mut at = Some((element, pseudo));
        while let Some((e, which)) = at.filter(|(e, _)| *e != DOCUMENT) {
            let mut up = inherits;
            for d in self.declared_list(e, which).iter().rev().filter(|d| d.property == name || super::told::gives(&d.property, name)) {
                let (put, substituted) = put_there(&d.value);
                let value = if put { self.substitute(&d.value, &c.custom, 0).unwrap_or_else(|| "unset".into()) } else { d.value.trim().to_string() };
                match lower_invariant(&value).as_str() {
                    "initial" => return None,
                    "inherit" => up = true,
                    // (Nothing at all is a list of no trigger.)
                    "" if put && name == "timeline-trigger" => return Some(String::new()),
                    "" | "unset" | "revert" | "revert-layer" => {}
                    _ if crate::cascade::refused_declaration(&d.property, &value) => {
                        if !substituted {
                            continue;
                        }
                    }
                    _ => {
                        let value = if d.property == name { value } else { super::told::part_of(&d.property, name, &self.tidied(&value, c, Some(c.color)))? };
                        let value = self.tidy_of(name, &value, c);
                        return Some(as_computed(name, super::told::written(name, value), c.color));
                    }
                }
                break;
            }
            if !up {
                return None;
            }
            at = if which.is_some() { Some((e, None)) } else { self.dom[e].parent.map(|p| (p, None)) };
        }
        None
    }

    /// An inherited property's declaration nearest above the element (its own first), or its SVG presentation attribute.
    fn nearest_declared(&mut self, element: ElementId, pseudo: Option<&str>, names: &[&str], c: &Computed) -> Option<(usize, String)> {
        let mut at = Some((element, pseudo));
        while let Some((e, which)) = at.filter(|(e, _)| *e != DOCUMENT) {
            let list = self.declared_list(e, which);
            // (`inherit`, `unset`: the parent's; `initial` ends the search.)
            if let Some(d) = list.iter().rev().find(|d| names.contains(&d.property.as_str())) {
                match lower_invariant(d.value.trim()).as_str() {
                    "inherit" | "unset" | "revert" | "revert-layer" => {}
                    _ => return self.declared(&list, names, c),
                }
            } else if which.is_none()
                && self.dom[e].tag != "html"
                && let Some(value) = self.dom[e].attr(names[0])
                && matches!(names[0], "fill" | "fill-opacity" | "fill-rule" | "clip-rule" | "text-anchor") | names[0].starts_with("stroke")
            {
                return Some((0, value.trim().to_string()));
            }
            at = if which.is_some() { Some((e, None)) } else { self.dom[e].parent.map(|p| (p, None)) };
        }
        None
    }

    /// The families of a font-family list as Chromium writes them: as the page wrote them, a name of one word as it is,
    /// another in double quotes.
    fn family_as_written(&self, families: &str, own: Option<&str>) -> String {
        let known = own.or_else(|| self.family_names.get(families).map(String::as_str));
        let written = known.unwrap_or(if families == "times new roman" { "Times New Roman" } else { families });
        top_level(written, ',')
            .into_iter()
            .map(|f| {
                let f = f.trim();
                let was_quoted = f.starts_with(['"', '\'']);
                let name = if was_quoted {
                    unquoted(f)
                } else {
                    let name = f.split_whitespace().collect::<Vec<_>>().join(" ");
                    if name.contains('\\') { unquoted(&format!("\"{name}\"")) } else { name }
                };
                let generic = GENERIC_FAMILIES.contains(&lower_invariant(&name).as_str());
                match (generic, was_quoted) {
                    (true, false) => lower_invariant(&name),
                    (false, _) if identifier(&name) => name,
                    _ => quoted(&name),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// `auto 20 / 10`: the ratio a picture's width and height attributes give it (HTML §15.4.3).
    fn attribute_ratio(&self, element: ElementId, pseudo: Option<&str>) -> Option<String> {
        let e = &self.dom[element];
        if pseudo.is_some() || !matches!(e.tag.as_str(), "img" | "canvas" | "video") {
            return None;
        }
        let side = |name: &str| e.attr(name).and_then(|v| v.trim().trim_end_matches("px").parse::<f64>().ok()).filter(|v| *v >= 0.0);
        Some(format!("auto {} / {}", css_number(side("width")?), css_number(side("height")?)))
    }
}

/// `value` with six digits at most in each of its numbers with a point, as Chromium writes any (`328.234375px`: 328.234px);
/// None where none has more. What is in a string, an address or a name is left as it is.
fn six_digits(value: &str) -> Option<String> {
    let b = value.as_bytes();
    // (Asked of every value told: nearly none has a long number.)
    let long = b.len() >= 8 && b.contains(&b'.') || b.windows(2).any(|w| w[0].is_ascii_digit() && w[1] | 32 == b'e');
    if !long {
        return None;
    }
    let mut out = String::new();
    let (mut i, mut copied) = (0, 0);
    while i < b.len() {
        match b[i] {
            quote @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != quote {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
            }
            c if c.is_ascii_alphabetic() || matches!(c, b'_' | b'#' | b'\\') || c >= 0x80 || c == b'-' && b.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic() || *n == b'-') => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'-' | b'_' | b'#' | b'\\') || b[i] >= 0x80) {
                    i += 1;
                }
                if b.get(i) == Some(&b'(') && value[start..i].eq_ignore_ascii_case("url") {
                    i = value[i..].find(')').map_or(b.len(), |end| i + end);
                }
            }
            c if c.is_ascii_digit() || c == b'.' => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                // (Its power of ten, not the unit after it: `2em`.)
                if matches!(b.get(i), Some(b'e' | b'E')) {
                    let sign = usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
                    if b.get(i + 1 + sign).is_some_and(u8::is_ascii_digit) {
                        i += 1 + sign;
                        i += b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
                    }
                }
                let number = &value[start..i];
                if (number.len() > 7 && number.contains('.') || number.contains(['e', 'E']))
                    && let Some(n) = crate::number::parse_double(number)
                {
                    let written = css_number(n);
                    if written != number {
                        out.push_str(&value[copied..start]);
                        out.push_str(&written);
                        copied = i;
                    }
                }
                // (Its unit is no name.)
                i += b[i..].iter().take_while(|c| c.is_ascii_alphabetic() || **c == b'%').count();
            }
            _ => i += 1,
        }
    }
    (copied > 0).then(|| out + &value[copied..])
}

/// Told values in a browser's own writing, the last thing done of them.
pub(super) fn write_last(told: &mut Vec<(&'static str, String)>) {
    // What is told as it was written is told with its calculations done, as any computed value is.
    for (name, value) in &mut *told {
        // (But for an svg's length of a number a calculation gives, `without_unit`.)
        if value.starts_with("calc(") && matches!(*name, "cx" | "cy" | "r" | "rx" | "ry" | "x" | "y" | "baseline-shift") || name.starts_with("stroke-") && value.contains("calc(") {
            continue;
        }
        if let std::borrow::Cow::Owned(done) = crate::values::plain_math(value) {
            *value = done;
        }
    }
    for (name, value) in &mut *told {
        if let Some(said) = said_otherwise(name, value) {
            *value = said;
        }
        if let Some(said) = six_digits(value) {
            *value = said;
        }
    }
}

/// What Edge 159 says otherwise than it was written, of the few properties whose value is kept as text: the shorter of two
/// ways, the word another one is of.
fn said_otherwise(name: &str, value: &str) -> Option<String> {
    let word = |from: &str, to: &str| (value == from).then(|| to.to_string());
    match name {
        "animation-duration" => word("auto", "0s"),
        "baseline-shift" => word("baseline", "0px"),
        "text-decoration-thickness" | "text-underline-offset" => word("0", "0px"),
        "color-scheme" => value.strip_prefix("only ").map(|scheme| format!("{scheme} only")),
        "justify-items" => word("legacy", "normal"),
        "overlay" => word("auto", "none"),
        "position-visibility" => word("anchors-visible", "anchor-visible"),
        "resize" => word("auto", "both"),
        "ruby-overhang" => word("none", "spaces"),
        "text-justify" => word("distribute", "inter-character"),
        "page-break-after" | "page-break-before" => word("page", "always"),
        "-webkit-column-break-after" | "-webkit-column-break-before" => word("column", "always"),
        "clip" if value.starts_with("rect(") && !value.contains(',') => Some(value.replace(' ', ", ")),
        "view-timeline-inset" if value.contains(" ,") => Some(value.replace(" ,", ",")),
        "font-size-adjust" | "initial-letter" if value.contains('+') => Some(value.replace('+', "")),
        "border-image-slice" | "-webkit-mask-box-image-slice" if value.contains('.') || value.contains('e') => {
            let whole = |w: &str| crate::number::parse_double(w).map_or_else(|| w.to_string(), |n| css_number((n + 0.5).floor()));
            Some(words(value).into_iter().map(whole).collect::<Vec<_>>().join(" "))
        }
        "hyphenate-limit-chars" => {
            let mut parts: Vec<String> = words(value).into_iter().map(|w| w.parse::<u32>().map_or_else(|_| w.to_string(), |n| n.min(255).to_string())).collect();
            while parts.len() > 1 && parts.last().is_some_and(|last| last == "auto") {
                parts.pop();
            }
            Some(parts.join(" "))
        }
        // (Turned by half a turn from where the path goes.)
        "offset-rotate" => value.strip_prefix("reverse ").and_then(|a| a.strip_suffix("deg")).and_then(crate::number::parse_double).map(|a| format!("auto {}deg", css_number(a + 180.0))),
        "scale" => match words(value)[..] {
            [x, y] if x == y => Some(x.to_string()),
            _ => None,
        },
        // By the tags' names.
        "font-variation-settings" if value.contains(',') => {
            let mut all: Vec<String> = super::paint::split_top_level(value, ',').iter().map(|one| one.trim().to_string()).collect();
            all.sort_unstable();
            Some(all.join(", "))
        }
        // What the others follow in anyway is left out.
        "paint-order" => {
            let given = words(value);
            let first = *given.first()?;
            let rest: Vec<&str> = ["fill", "stroke", "markers"].into_iter().filter(|w| *w != first).collect();
            (given.len() > 1 && given[1..] == rest[..given.len() - 1]).then(|| first.to_string())
        }
        "position-area" | "position-try-fallbacks" => {
            let across = |w: &str| ["left", "right"].iter().any(|s| w.ends_with(s)) || w.contains("x-");
            let down = |w: &str| ["top", "bottom"].iter().any(|s| w.ends_with(s)) || w.contains("y-");
            match words(value)[..] {
                ["center", "center"] => Some("center".into()),
                [y, x] if down(y) && across(x) => Some(format!("{x} {y}")),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a declared value has something to put in it, and whether that is more than a place among siblings: only then is
/// a value that is none of its property's unset, not dropped for the one before it.
fn put_there(value: &str) -> (bool, bool) {
    let put = super::apply::has_substitution(value);
    (put, put && super::apply::siblings_counted(&lower_invariant(value)).is_none())
}

fn px(v: f64) -> String {
    format!("{}px", css_number(v))
}

/// A box's content size on an axis as `width` and `height` give it: the border box's under `box-sizing: border-box`.
fn content_size(u: &UsedBox, axis: usize, border_box: bool) -> f64 {
    if border_box {
        return u.size[axis];
    }
    let edges = |e: &[f64; 4]| e[axis] + e[axis + 2];
    (u.size[axis] - edges(&u.border) - edges(&u.padding) - u.scrollbar[axis]).max(0.0)
}

/// A size as computed; `auto` the word for none given.
fn size_of(length: &UiLength, auto: &str) -> String {
    match length.unit {
        UiLengthUnit::Auto => auto.into(),
        UiLengthUnit::MinContent => "min-content".into(),
        UiLengthUnit::MaxContent => "max-content".into(),
        UiLengthUnit::FitContent => "fit-content".into(),
        UiLengthUnit::Stretch => "stretch".into(),
        UiLengthUnit::Calc => points_and_percent(length.value, length.calc_percent() as f64),
        unit if unit.0 & 0xFF == UiLengthUnit::Size.0 => calc_size_of(length),
        _ => css_length(length).unwrap_or_else(|| auto.into()),
    }
}

/// A `calc-size()` of a keyword, as this engine keeps it.
fn calc_size_of(length: &UiLength) -> String {
    let bits = length.value.to_bits();
    let [times, points] = [bits as u32, (bits >> 32) as u32].map(|bits| f64::from(f32::from_bits(bits)));
    let percent = f64::from(f32::from_bits(length.reserved));
    let keyword = ["auto", "min-content", "max-content", "fit-content", "stretch"][(length.unit.0 >> 8 & 0xF).min(4) as usize];
    let mut sum = if times == 1.0 { "size".to_string() } else { format!("size * {}", css_number(times)) };
    match length.unit.0 >> 12 & 0xF {
        0 => {
            if points != 0.0 {
                sum.push_str(&format!(" + {}", px(points)));
            }
            if percent != 0.0 {
                sum.push_str(&format!(" + {}%", css_number(percent)));
            }
        }
        bound => {
            let sum_points = if points == 0.0 { sum.clone() } else { format!("{sum} + {}", px(points)) };
            sum = format!("{}({sum_points}, {})", if bound == 1 { "min" } else { "max" }, px(percent));
        }
    }
    format!("calc-size({keyword}, {sum})")
}

/// A length of points and a percentage: either alone, or their `calc()`.
pub(super) fn points_and_percent(points: f64, percent: f64) -> String {
    if percent == 0.0 {
        return px(points);
    }
    if points == 0.0 {
        return format!("{}%", css_number(percent));
    }
    let percent = if percent as f32 == crate::values::NO_PERCENT { 0.0 } else { percent };
    format!("calc({}% {} {})", css_number(percent), if points < 0.0 { '-' } else { '+' }, px(points.abs()))
}

/// `top`, `right`, `bottom` or `left` (`i`: left, top, right, bottom): the distance used where the box is positioned,
/// what is computed elsewhere (CSSOM §9).
fn inset_of(i: usize, insets: &[UiLength; 4], position: &str, used: Option<&UsedBox>) -> String {
    let given = &insets[i];
    let Some(u) = used else { return size_of(given, "auto") };
    match position {
        // (One given in pixels is what it says, where the other side is what holds the box.)
        "absolute" | "fixed" if given.unit == UiLengthUnit::Points => px(given.value),
        "absolute" | "fixed" => u.insets.map_or_else(|| size_of(given, "auto"), |at| px(at[i])),
        "relative" => {
            let of = u.container[i % 2];
            let length = |l: &UiLength| match l.unit {
                UiLengthUnit::Points => Some(l.value),
                UiLengthUnit::Percent => Some(l.value / 100.0 * of),
                UiLengthUnit::Calc => Some(l.value + l.calc_percent() as f64 / 100.0 * of),
                _ => l.bounds().and_then(|_| l.resolve(of)),
            };
            px(length(given).or_else(|| length(&insets[(i + 2) % 4]).map(|v| -v)).unwrap_or(0.0))
        }
        _ => size_of(given, "auto"),
    }
}

/// The display an inline box takes where it is made a block (CSS Display 3 §2.7).
fn blockified(display: &str) -> &str {
    match display {
        "inline" | "inline-block" | "table-row-group" | "table-header-group" | "table-footer-group" | "table-row" | "table-cell" | "table-caption"
        | "table-column" | "table-column-group" => "block",
        "inline-flex" => "flex",
        "inline-grid" => "grid",
        "inline-table" => "table",
        "inline-math" => "block-math",
        "ruby" => "block ruby",
        "ruby-text" => "block",
        "-webkit-inline-box" => "-webkit-box",
        other => other,
    }
}

/// The two axes' overflow, `visible` and `clip` beside a scrolled axis as `auto` and `hidden` (CSS Overflow 3 §3.1).
fn overflow_pair<'a>(x: &'a str, y: &'a str) -> (&'a str, &'a str) {
    let still = |v: &str| matches!(v, "visible" | "clip");
    let beside = |v: &'a str, o: &str| match v {
        "overlay" => "auto",
        "visible" if !still(o) => "auto",
        "clip" if !still(o) => "hidden",
        v => v,
    };
    (beside(x, y), beside(y, x))
}

/// A `box-shadow` whose colours are known, as computed.
pub(crate) fn shadows_text(list: &[Shadow]) -> String {
    shadows(Some(list), 0, true)
}

fn shadows(list: Option<&[Shadow]>, color: u32, spread: bool) -> String {
    let one = |s: &Shadow| {
        let mut text = format!("{} {} {} {}", css_color(s.rgba.unwrap_or(color)), px(s.x), px(s.y), px(s.blur));
        if spread {
            text.push(' ');
            text.push_str(&px(s.spread));
        }
        if s.inset {
            text.push_str(" inset");
        }
        text
    };
    match list {
        Some(l) if !l.is_empty() => l.iter().map(one).collect::<Vec<_>>().join(", "),
        _ => "none".into(),
    }
}

/// Two values as one when they are the same.
fn pair(a: String, b: String) -> String {
    if a == b { a } else { format!("{a} {b}") }
}

/// One length of a background's or a mask's size or position, a zero in px.
fn length(word: &str) -> String {
    if word == "0" { "0px".into() } else { tidy(word, 0) }
}

fn fill_size(value: &str) -> String {
    let parts = words(value).into_iter().map(length).collect::<Vec<_>>();
    match parts.as_slice() {
        [w, h] if w == "auto" && h == "auto" => w.clone(),
        [w] if !matches!(w.as_str(), "auto" | "cover" | "contain") => format!("{w} auto"),
        _ => parts.join(" "),
    }
}

/// What a `border-image` gives one of its longhands: the picture, the numbers before its first slash (the slice), after
/// it (the width) and after its second (the outset), the words of the repeat.
pub(super) fn border_image_part(name: &str, value: &str) -> Option<String> {
    let mut slashes = 0;
    let mut parts: [Vec<&str>; 5] = Default::default();
    for word in words(value) {
        let at = match lower_invariant(word).as_str() {
            "/" => {
                slashes += 1;
                continue;
            }
            "stretch" | "repeat" | "round" | "space" => 4,
            "fill" => 1,
            w if w.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '+')) || w == "auto" || w.starts_with("calc(") => 1 + slashes.min(2),
            _ => 0,
        };
        parts[at].push(word);
    }
    let at = ["border-image-source", "border-image-slice", "border-image-width", "border-image-outset", "border-image-repeat"].iter().position(|n| *n == name)?;
    (!parts[at].is_empty()).then(|| parts[at].join(" "))
}

pub(super) fn fill_repeat(value: &str) -> String {
    match value.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["repeat", "no-repeat"] => "repeat-x".into(),
        ["no-repeat", "repeat"] => "repeat-y".into(),
        [a, b] if a == b => a.to_string(),
        other => other.join(" "),
    }
}

/// Numbers of an svg's lengths that a calculation gives, as Edge tells them: `calc(6px)` for `calc(2 * 3)`.
fn without_unit(given: &str, told: &str) -> Option<String> {
    let calculated = |word: &str| word.contains('(') && crate::number::parse_double(&crate::values::plain_math(word)).is_some();
    let given: Vec<&str> = words(given).into_iter().filter(|w| *w != ",").collect();
    if !given.iter().any(|word| calculated(word)) {
        return None;
    }
    let told: Vec<&str> = words(told).into_iter().filter(|w| *w != ",").collect();
    let one = |(word, told): (&&str, &&str)| if calculated(word) { format!("calc({told})") } else { told.to_string() };
    (told.len() == given.len()).then(|| given.iter().zip(&told).map(one).collect::<Vec<_>>().join(", "))
}

/// A length without end where Edge keeps it a number of its own, not of the layout's: the greatest there is.
fn endless(value: &str) -> Option<String> {
    value.contains("3.35544e+07px").then(|| value.replace("3.35544e+07px", "3.40282e+38px"))
}

/// A `calc-size()` as Edge tells it: a number before what it multiplies.
fn calc_size_text(value: &str) -> String {
    let words = words(value.strip_prefix("calc-size(").and_then(|v| v.strip_suffix(')')).unwrap_or(value));
    let mut words: Vec<&str> = words;
    let mut at = 1;
    while at + 1 < words.len() {
        if words[at] == "*" && crate::number::parse_double(words[at - 1]).is_none() && crate::number::parse_double(words[at + 1]).is_some() {
            words.swap(at - 1, at + 1);
        }
        at += 1;
    }
    format!("calc-size({})", words.join(" ").replace(" ,", ","))
}

/// A position: its keywords as percentages, the horizontal one first.
pub(super) fn place(value: &str) -> String {
    let parts = words(value);
    let percent = |p: &str| match p {
        "left" | "top" => "0%".to_string(),
        "center" => "50%".into(),
        "right" | "bottom" => "100%".into(),
        other => length(other),
    };
    match parts.as_slice() {
        [one @ ("top" | "bottom")] => format!("50% {}", percent(one)),
        [one] => format!("{} 50%", percent(one)),
        [y @ ("top" | "bottom"), x] | [y, x @ ("left" | "right")] => format!("{} {}", percent(x), percent(y)),
        [x, y] => format!("{} {}", percent(x), percent(y)),
        // Offsets from the named sides: from the end, `calc(100% - x)`.
        _ => {
            let mut axes: [Option<String>; 2] = [None, None];
            let mut at = 0;
            while at < parts.len() {
                let side = parts[at];
                let offset = parts.get(at + 1).filter(|p| !matches!(**p, "left" | "right" | "top" | "bottom" | "center"));
                at += 1 + offset.is_some() as usize;
                let value = match (side, offset) {
                    ("right" | "bottom", Some(offset)) => match offset.strip_suffix('%').and_then(crate::number::parse_double) {
                        Some(p) => format!("{}%", css_number(100.0 - p)),
                        None => format!("calc(100% - {})", tidy(offset, 0)),
                    },
                    (_, Some(offset)) => length(offset),
                    (side, None) => percent(side),
                };
                let axis = match side {
                    "left" | "right" => 0,
                    "top" | "bottom" => 1,
                    _ => axes[0].is_some() as usize,
                };
                axes[axis] = Some(value);
            }
            axes.map(|a| a.unwrap_or_else(|| "50%".into())).join(" ")
        }
    }
}

pub(super) fn ratio(value: &str) -> String {
    let text = lower_invariant(value);
    let words = words(&text);
    let numbers = words.iter().filter(|w| **w != "/" && **w != "auto").count();
    let one = |w: &&str| if matches!(*w, "/" | "auto") { w.to_string() } else { crate::number::parse_double(w).map_or_else(|| w.to_string(), css_number) };
    let mut out = words.iter().filter(|w| **w != "auto").map(one).collect::<Vec<_>>().join(" ");
    if numbers == 1 {
        out.push_str(" / 1");
    }
    match (words.contains(&"auto"), out.is_empty()) {
        (true, true) => "auto".into(),
        (true, false) => format!("auto {out}"),
        _ => out,
    }
}

/// An alignment as Chromium 159 writes it: `flow-start` for `flex-start`, `baseline` for the first one.
fn alignment(value: &str) -> String {
    let value = lower_invariant(value);
    value.strip_prefix("first ").unwrap_or(&value).replace("flex-start", "flow-start").replace("flex-end", "flow-end")
}

/// One axis of `contain-intrinsic-size` (both its longhand's one): `none` or a length, `auto` before it.
fn intrinsic(value: &str, axis: usize) -> String {
    let mut sides: Vec<String> = Vec::new();
    let mut auto = false;
    for word in words(value) {
        if word.eq_ignore_ascii_case("auto") {
            auto = true;
        } else {
            sides.push(format!("{}{word}", if std::mem::take(&mut auto) { "auto " } else { "" }));
        }
    }
    sides.get(axis).or(sides.first()).cloned().unwrap_or_else(|| "none".into())
}

fn grid_line(line: &GridLine) -> String {
    let mut parts = Vec::new();
    match line.kind {
        UiGridLineKind::Span => parts.push("span".to_string()),
        UiGridLineKind::Line => {}
        _ => return line.name.clone().unwrap_or_else(|| "auto".into()),
    }
    if line.integer != 0 && !(line.kind == UiGridLineKind::Span && line.integer == 1 && line.name.is_some()) {
        parts.push(line.integer.to_string());
    }
    parts.extend(line.name.clone());
    parts.join(" ")
}

fn time(value: &str) -> String {
    match crate::motion::time(value) {
        Some(ms) => format!("{}s", css_number(ms / 1000.0)),
        None => value.trim().to_string(),
    }
}

pub(super) fn easing(value: &str) -> String {
    let written = lower_invariant(value.trim());
    if matches!(written.as_str(), "linear" | "ease" | "ease-in" | "ease-out" | "ease-in-out") {
        return written;
    }
    match Easing::parse(&written) {
        Some(Easing::CubicBezier(a, b, c, d)) => format!("cubic-bezier({})", [a, b, c, d].map(css_number).join(", ")),
        Some(Easing::Steps(n, at)) => match at {
            StepPosition::JumpEnd => format!("steps({n})"),
            StepPosition::JumpStart => format!("steps({n}, start)"),
            StepPosition::JumpNone => format!("steps({n}, jump-none)"),
            StepPosition::JumpBoth => format!("steps({n}, jump-both)"),
        },
        Some(Easing::Linear(points)) => {
            format!("linear({})", points.iter().map(|(x, y)| format!("{} {}%", css_number(*y), css_number(x * 100.0))).collect::<Vec<_>>().join(", "))
        }
        None => written,
    }
}

/// `content` as computed: strings beside each other joined, their escapes read, in double quotes.
fn content(value: &str, color: u32) -> String {
    if matches!(lower_invariant(value).as_str(), "none" | "normal") {
        return lower_invariant(value);
    }
    let mut parts: Vec<(bool, String)> = Vec::new();
    for word in words(value) {
        let string = word.starts_with(['"', '\'']);
        let text = if string { unquoted(word) } else { tidy(word, color) };
        match parts.last_mut() {
            Some((true, before)) if string => before.push_str(&text),
            _ => parts.push((string, text)),
        }
    }
    parts.into_iter().map(|(string, t)| if string { quoted(&t) } else { t }).collect::<Vec<_>>().join(" ")
}

/// A CSS identifier, written without quotes.
pub(super) fn identifier(name: &str) -> bool {
    if name.starts_with("--") {
        return false;
    }
    let start = name.strip_prefix('-').unwrap_or(name);
    start.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_' || (c == '-' && name.len() > 1) || !c.is_ascii())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii())
}

/// A CSS string: double quotes, its quotes and backslashes escaped.
pub(super) fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            c if (c as u32) < 0x20 || c == '\u{7f}' => out.push_str(&format!("\\{:x} ", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(super) fn unquoted(text: &str) -> String {
    let mut out = String::new();
    super::pseudo::read_string(text, 0, &mut out);
    out
}

/// A value's words, its strings and its functions whole; a comma and a slash are words.
pub(crate) fn words(value: &str) -> Vec<&str> {
    let b = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        if matches!(b[i], b',' | b'/') {
            i += 1;
        } else {
            let mut depth = 0usize;
            while i < b.len() {
                match b[i] {
                    quote @ (b'"' | b'\'') => {
                        i += 1;
                        while i < b.len() && b[i] != quote {
                            i += if b[i] == b'\\' { 2 } else { 1 };
                        }
                        // (A string is a word of its own.)
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    b'(' => depth += 1,
                    b')' => depth = depth.saturating_sub(1),
                    c if depth == 0 && (c.is_ascii_whitespace() || matches!(c, b',' | b'/')) => break,
                    _ => {}
                }
                i += 1;
            }
        }
        i = i.min(b.len());
        while !value.is_char_boundary(i) {
            i += 1;
        }
        out.push(&value[start..i]);
    }
    out
}

/// A value as Chromium writes a computed one: colours `rgb()` (`currentcolor` being `color`), numbers and their units,
/// addresses and strings in double quotes, one space between words, one after a comma, around a slash. A `calc()` stays
/// as it is. Without a `color`, a colour's name is a name.
fn tidy(value: &str, color: impl Into<Option<u32>>) -> String {
    let color = color.into();
    let mut out = String::new();
    for word in words(value) {
        if word == "," {
            out.push(',');
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        if word.starts_with(['"', '\'']) {
            out.push_str(&quoted(&unquoted(word)));
            continue;
        }
        let lower = lower_invariant(word);
        if let Some(open) = word.find('(').filter(|_| word.ends_with(')')) {
            let inner = &word[open + 1..word.len() - 1];
            // (Its own lower case: a letter's may be longer or shorter than it, `Ⱥ` or the kelvin sign.)
            match lower_invariant(&word[..open]).as_str() {
                "url" => {
                    let address = inner.trim();
                    out.push_str(&format!("url({})", quoted(&if address.starts_with(['"', '\'']) { unquoted(address) } else { address.to_string() })));
                }
                "calc" | "min" | "max" | "clamp" | "attr" | "counter" | "counters" => out.push_str(word),
                // (Its centre is not said, nor a density in x.)
                name @ ("conic-gradient" | "repeating-conic-gradient") => {
                    out.push_str(&format!("{name}({})", tidy(&inner.replacen(" at 50% 50%", "", 1), color)));
                }
                name @ ("image-set" | "-webkit-image-set") => {
                    let inner = tidy(inner, color);
                    let dense = |w: &str| w.strip_suffix('x').filter(|n| crate::number::parse_double(n).is_some()).map(|n| format!("{n}dppx"));
                    let written: Vec<String> = words(&inner).into_iter().map(|w| dense(w).unwrap_or_else(|| w.to_string())).collect();
                    out.push_str(&format!("{name}({})", written.join(" ").replace(" ,", ",")));
                }
                name => match color.and_then(|own| Some((super::paint::try_color(&lower)?, own))) {
                    Some((c, own)) => out.push_str(&crate::css_color::spelled(&lower, own).unwrap_or_else(|| css_color(c.unwrap_or(own)))),
                    None => out.push_str(&format!("{name}({})", tidy(inner, color))),
                },
            }
            continue;
        }
        if let Some(own) = color
            && let Some(c) = super::paint::try_color(&lower)
        {
            out.push_str(&css_color(c.unwrap_or(own)));
            continue;
        }
        let digits = lower.len() - lower.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '+' | '-')).len();
        match crate::number::parse_double(&lower[..digits]) {
            Some(n) if digits > 0 => {
                let unit = &lower[digits..];
                match unit {
                    "ms" => out.push_str(&format!("{}s", css_number(n / 1000.0))),
                    "" => out.push_str(&css_number(n)),
                    _ if unit == "%" || unit.bytes().all(|b| b.is_ascii_lowercase()) => out.push_str(&format!("{}{unit}", css_number(n))),
                    _ => out.push_str(word),
                }
            }
            _ => out.push_str(word),
        }
    }
    out
}

/// `rect()` and `xywh()` as the `inset()` they are (CSS Shapes 1 §3.1, computed).
fn inset_shape(shape: &str) -> Option<String> {
    let (name, inside) = shape.strip_suffix(')')?.split_once('(')?;
    let (sides, round) = inside.split_once(" round ").map_or((inside, None), |(sides, round)| (sides, Some(round)));
    let sides = words(sides);
    let [a, b, c, d] = sides[..] else { return None };
    // (From the far side: what is left of the whole.)
    let far = |length: String| {
        let whole = crate::values::px(&length).map(|points| (points, 0.0));
        let share = || length.strip_suffix('%').and_then(crate::number::parse_double).map(|percent| (0.0, percent));
        let (points, percent) = whole.or_else(share).or_else(|| crate::values::pixels_and_percent(&length)).unwrap_or_default();
        points_and_percent(-points, 100.0 - percent)
    };
    let inset = match name {
        "rect" => {
            let near = |side: &str| if side == "auto" { "0px".to_string() } else { side.to_string() };
            let end = |side: &str| if side == "auto" { "0px".to_string() } else { far(side.to_string()) };
            [near(a), end(b), end(c), near(d)]
        }
        "xywh" => [b.to_string(), far(format!("calc({a} + {c})")), far(format!("calc({b} + {d})")), a.to_string()],
        _ => return None,
    };
    let round = round.map(|r| format!(" round {r}")).unwrap_or_default();
    Some(format!("inset({}{round})", super::told::minimal(&inset.each_ref().map(String::as_str))))
}

/// An `inset()` with its sides said once, and its corners (a `rect()`'s and an `xywh()`'s too), as Chromium writes both what
/// was written and what is computed: `inset(1px 2px 1px 2px round 4px 4px)` is `inset(1px 2px round 4px)`.
pub(super) fn inset_sides(shape: &str) -> Option<String> {
    let (name, inside) = shape.strip_suffix(')')?.split_once('(')?;
    if !matches!(name, "inset" | "rect" | "xywh") {
        return None;
    }
    let (sides, round) = inside.split_once(" round ").map_or((inside, None), |(sides, round)| (sides, Some(round)));
    let sides = if name == "inset" { super::told::minimal(&words(sides)) } else { sides.trim().to_string() };
    let Some(round) = round else { return Some(format!("{name}({sides})")) };
    let (across, down) = round.split_once('/').map_or((round, None), |(across, down)| (across, Some(super::told::minimal(&words(down)))));
    let across = super::told::minimal(&words(across));
    let round = match down.filter(|down| *down != across) {
        Some(down) => format!("{across} / {down}"),
        None => across,
    };
    // (Square corners are none.)
    Some(if matches!(round.as_str(), "0" | "0px") { format!("{name}({sides})") } else { format!("{name}({sides} round {round})") })
}

/// What a tidied value of `property` still has to have as Chromium's computed one: zero lengths in px, angles in deg,
/// a filter's percentages as numbers and its shadow's colour first, a counter's number, font features in their order.
fn as_computed(property: &str, value: String, color: u32) -> String {
    let number = |w: &str| crate::number::parse_double(w).filter(|_| w.ends_with(|c: char| c.is_ascii_digit()));
    // Each word that `f` writes otherwise, inside functions too.
    fn each(value: &str, f: &dyn Fn(&str) -> Option<String>) -> String {
        let mut out = String::new();
        for word in words(value) {
            if word == "," {
                out.push(',');
                continue;
            }
            if !out.is_empty() {
                out.push(' ');
            }
            match word.find('(').filter(|_| word.ends_with(')') && !word.starts_with(['"', '\'']) && !["url(", "calc(", "rgb(", "rgba("].iter().any(|f| word.starts_with(f))) {
                Some(open) => out.push_str(&format!("{}({})", &word[..open], each(&word[open + 1..word.len() - 1], f))),
                None => out.push_str(&f(word).unwrap_or_else(|| word.to_string())),
            }
        }
        out
    }
    let degrees = |w: &str| crate::registered::angle(w).filter(|_| w != "0").map(|a| format!("{}deg", css_number(a)));
    match property {
        "overflow-clip-margin" if value == "padding-box" => "0px".into(),
        "clip" | "perspective" | "overflow-clip-margin"
        | "grid-template-columns" | "grid-template-rows" | "grid-auto-columns" | "grid-auto-rows" => {
            each(&value, &|w| (w == "0").then(|| "0px".into()))
        }
        "column-rule-width" | "row-rule-width" => each(&value, &|w| crate::values::border_width(w).map(|v| px(super::build::line_width(v).min(65_535.0)))),
        // (Its keywords, in the text's own scale: Chromium's.)
        "-webkit-text-stroke-width" => each(&value, &|w| match w {
            "0" => Some("0px".into()),
            "thin" | "medium" | "thick" => crate::values::border_width(w).map(|v| px(v / 2.4)),
            _ => None,
        }),
        "text-size-adjust" if value == "none" => "100%".into(),
        "clip-path" | "offset-path" | "border-shape" | "object-view-box" | "shape-outside" => {
            let zeros = each(&value, &|w| (w == "0").then(|| "0px".into())).replace(" closest-side)", ")");
            let written: Vec<String> = words(&zeros).into_iter().map(|w| inset_shape(w).unwrap_or_else(|| w.to_string())).map(|w| inset_sides(&w).unwrap_or(w)).collect();
            match written.join(" ") {
                // (The box a shape is of by itself is not said.)
                one if property != "border-shape" && property != "object-view-box" && one.contains('(') => {
                    one.strip_suffix(if property == "shape-outside" { " margin-box" } else { " border-box" }).unwrap_or(&one).to_string()
                }
                one => one,
            }
        }
        name if name.starts_with("scroll-margin") || name.starts_with("scroll-padding") => each(&value, &|w| (w == "0").then(|| "0px".into())),
        "stroke-dasharray" => {
            let each = each(&value, &|w| number(w).map(px));
            words(&each).into_iter().filter(|w| *w != ",").collect::<Vec<_>>().join(", ")
        }
        "stroke-width" | "stroke-dashoffset" | "x" | "y" | "cx" | "cy" | "r" | "rx" | "ry" => each(&value, &|w| number(w).map(px)),
        "rotate" => each(&value, &degrees),
        "offset-rotate" => {
            let value = each(&value, &degrees);
            if value.contains("deg") { value } else { format!("{value} 0deg") }
        }
        "scale" => each(&value, &|w| w.strip_suffix('%').and_then(crate::number::parse_double).map(|p| css_number(p / 100.0))),
        "translate" => each(&value, &|w| (w == "0").then(|| "0px".into())),
        "scroll-marker-group" if value != "none" && !value.contains("tabs") && !value.contains("links") => format!("{value} links"),
        "scroll-snap-align" => match value.split_once(' ') {
            Some((a, b)) if a == b => a.to_string(),
            _ => value,
        },
        "-webkit-box-reflect" if value != "none" => match words(&value).len() {
            1 => format!("{value} 0px none"),
            2 => format!("{value} none"),
            _ => value,
        },
        "offset-position" | "offset-anchor" if !matches!(value.as_str(), "auto" | "normal") => place(&value),
        "fill-opacity" | "stroke-opacity" | "stop-opacity" | "flood-opacity" | "shape-image-threshold" => {
            let share = value.strip_suffix('%').and_then(crate::number::parse_double).map(|p| p / 100.0).or_else(|| crate::number::parse_double(&value));
            share.map_or(value, |n| css_number(n.clamp(0.0, 1.0)))
        }
        "baseline-shift" => each(&value, &|w| number(w).map(px)),
        "text-rendering" => lower_invariant(&value),
        // (Whole numbers: of the picture's pixels.)
        "border-image-slice" | "-webkit-mask-box-image-slice" => super::told::minimal(&words(&each(&value, &|w| number(w).map(|n| css_number((n + 0.5).floor()))))),
        "unicode-bidi" => value.strip_prefix("-webkit-").unwrap_or(&value).to_string(),
        "scroll-snap-type" => value.strip_suffix(" proximity").unwrap_or(&value).to_string(),
        "-webkit-mask-position-x" | "-webkit-mask-position-y" => each(&value, &|w| match w {
            "left" | "top" => Some("0%".into()),
            "center" => Some("50%".into()),
            "right" | "bottom" => Some("100%".into()),
            _ => None,
        }),
        "counter-reset" | "counter-increment" | "counter-set" if value != "none" => {
            let mut out: Vec<String> = Vec::new();
            let mut named = false;
            for word in words(&value) {
                let n = number(word);
                if named && n.is_none() {
                    out.push(if property == "counter-increment" { "1" } else { "0" }.into());
                }
                named = n.is_none();
                out.push(word.to_string());
            }
            if named {
                out.push(if property == "counter-increment" { "1" } else { "0" }.into());
            }
            out.join(" ")
        }
        "font-feature-settings" if value != "normal" => {
            let mut features: Vec<String> = top_level(&value, ',')
                .into_iter()
                .map(|f| match f.trim().rsplit_once(' ') {
                    Some((tag, "on" | "1")) => tag.to_string(),
                    Some((tag, "off")) => format!("{tag} 0"),
                    _ => f.trim().to_string(),
                })
                .collect();
            features.sort();
            features.join(", ")
        }
        "filter" | "backdrop-filter" => {
            let one = |word: &&str| -> String {
                let Some((name, inner)) = word.strip_suffix(')').and_then(|w| w.split_once('(')) else { return word.to_string() };
                // (What each is of nothing.)
                let inner = if inner.trim().is_empty() { match name { "blur" => "0px", "hue-rotate" => "0deg", _ => "1" } } else { inner };
                let inner = match name {
                    "blur" => each(inner, &|w| (w == "0").then(|| "0px".into())),
                    "hue-rotate" => each(inner, &|w| if w == "0" { Some("0deg".into()) } else { degrees(w) }),
                    "drop-shadow" => {
                        let (lengths, colors): (Vec<&str>, Vec<&str>) = words(inner).into_iter().partition(|w| w.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '.')) || w.starts_with("calc("));
                        let mut parts = vec![colors.first().map_or_else(|| css_color(color), |w| w.to_string())];
                        parts.extend(lengths.iter().map(|w| if *w == "0" { "0px".to_string() } else { w.to_string() }));
                        if lengths.len() == 2 {
                            parts.push("0px".into());
                        }
                        parts.join(" ")
                    }
                    "url" => inner.to_string(),
                    _ => match inner.strip_suffix('%').and_then(crate::number::parse_double).map(|p| p / 100.0).or_else(|| crate::number::parse_double(inner)) {
                        // (Whole at most, for those of a share.)
                        Some(n) if matches!(name, "grayscale" | "invert" | "opacity" | "sepia") => css_number(n.min(1.0)),
                        Some(n) => css_number(n),
                        None => inner.to_string(),
                    },
                };
                format!("{name}({inner})")
            };
            words(&value).iter().map(one).collect::<Vec<_>>().join(" ")
        }
        _ => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::{compile_dom, CompileOptions, CompiledPage};
    use crate::html;

    fn page(html: &str) -> CompiledPage {
        let options = CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, keep_compilation: true, best_effort: true, ..CompileOptions::default() };
        compile_dom(html::parse_with(html, false, true), options)
    }

    fn by_id(page: &CompiledPage, id: &str) -> ElementId {
        (0..page.dom.nodes.len()).find(|&e| page.dom.nodes.get(e).is_some_and(|n| n.attr("id") == Some(id))).unwrap_or_else(|| panic!("no #{id}"))
    }

    fn value(page: &mut CompiledPage, id: &str, pseudo: Option<&str>, used: Option<&UsedBox>, name: &str) -> String {
        let e = by_id(page, id);
        match name.starts_with("--") {
            true => page.resolved_custom(e, pseudo, name).unwrap_or_default(),
            false => page.resolved_style(e, pseudo, used, Some(name)).expect("in the document").pop().map_or(String::new(), |(_, v)| v),
        }
    }

    /// What an animation goes along that is not the clock is kept with it, as a script is told it of its element: that of its place
    /// in the lists, its element's zoom out of its lengths, a name in its own letters; and none for one of the clock's.
    #[test]
    fn an_animation_says_what_it_goes_along() {
        let mut p = page(
            "<style>@keyframes a { to { opacity: 0 } } @keyframes b { to { width: 9px } } i { display: block; animation: a 1s, b 2s }
               #one { animation-timeline: scroll(root); animation-range: 10px 40% }
               #two { --t: --MyLine; animation-timeline: var(--t), auto; animation-range: entry 25% cover 50%, normal }
               #three { zoom: 2; animation-timeline: auto, view(inline 10px 2em); animation-range-start: 3em }
               #four { animation-timeline: auto } #six { animation-timeline: none }
               #seven::before { content: ''; animation: a 1s; animation-timeline: scroll(self x) }</style>
             <i id=one>x</i><i id=two>x</i><i id=three>x</i><i id=four>x</i><i id=five>x</i><i id=six>x</i><p id=seven>x</p>",
        );
        let node = |p: &CompiledPage, id: &str| {
            let n = p.built.get(&by_id(p, id))?;
            p.tree[n].motion.as_ref().is_some_and(|m| m.animations.is_some()).then_some(n)
        };
        let mut told = Vec::new();
        for id in ["one", "two", "three", "four", "five", "six"] {
            let names = ["animation-timeline", "animation-range-start", "animation-range-end"];
            let lists = names.map(|name| crate::motion::top_level(&value(&mut p, id, None, None, name), ',').iter().map(|v| v.trim().to_string()).collect::<Vec<_>>());
            let Some(n) = node(&p, id) else { continue };
            for a in p.tree[n].motion.as_ref().unwrap().animations.as_ref().unwrap() {
                let place = usize::from(a.name == "b");
                let [timeline, from, to] = [0, 1, 2].map(|k| lists[k].get(place % lists[k].len().max(1)).cloned().filter(|v| !v.is_empty()));
                match &a.along {
                    Some(along) => {
                        assert_eq!((Some(&along.timeline), &along.from, &along.to), (timeline.as_ref(), &from.unwrap_or("normal".into()), &to.unwrap_or("normal".into())), "#{id} {}", a.name);
                        told.push(format!("{id} {} {}", a.name, along.timeline));
                    }
                    None => assert_eq!(timeline.unwrap_or("auto".into()), "auto", "#{id} {}", a.name),
                }
            }
        }
        assert_eq!(told, ["one a scroll(root)", "one b scroll(root)", "two a --MyLine", "three b view(inline 10px 32px)"]);
    }

    /// A custom property inherits as computed (CSS Variables 1 §3): its `var()` are those of the element that declares
    /// it, whatever an element under it declares; getPropertyValue gives the computed one.
    #[test]
    fn a_custom_property_reads_the_others_where_it_is_declared() {
        let deep = (0..20).map(|i| format!("<div style='--d{i}: {i}'>")).collect::<String>();
        let mut p = page(&format!(
            "<style>:root {{ --b: rgb(1, 2, 3); --a: var(--b); --n: 4; --u: calc(var(--n) * 2px); --bad: var(--none); --x: var(--y); --y: 1px;
                 --c: hsla(var(--v, 120), 50%, 50%, 1) }}
               .x {{ --b: rgb(9, 9, 9); --n: 9; --v: 240; --y: var(--x) }} .x p, #in {{ color: var(--a); width: var(--u); height: var(--y) }}
               #back {{ --a: 1px; --a: inherit; color: var(--a) }}</style>
             <div class=x id=x><p id=p>a</p><p id=back>b</p></div>{deep}<div class=x><b id=in style='display:block'>c</b></div>"
        ));
        for id in ["p", "in"] {
            assert_eq!(value(&mut p, id, None, None, "--a"), "rgb(1, 2, 3)", "{id}");
            assert_eq!(value(&mut p, id, None, None, "color"), "rgb(1, 2, 3)", "{id}");
            assert_eq!(value(&mut p, id, None, None, "width"), "8px", "{id}");
            // (No cycle: .x's --y reads the --x of the root, which reads the root's --y.)
            assert_eq!(value(&mut p, id, None, None, "height"), "1px", "{id}");
        }
        assert_eq!(value(&mut p, "x", None, None, "--c"), "hsla(120, 50%, 50%, 1)");
        assert_eq!(value(&mut p, "x", None, None, "--bad"), "");
        assert_eq!(value(&mut p, "back", None, None, "color"), "rgb(1, 2, 3)");
    }

    /// Each declaration's longhands as Chromium 152's getComputedStyle writes them, or 159's where it changed since (`resolved_chromium.tsv`: the
    /// declaration, the property, the value; on a div of 200 by 40 in the body).
    #[test]
    fn longhands_are_written_as_chromium_writes_them() {
        let mut wrong = Vec::new();
        let mut asked = 0;
        for line in include_str!("resolved_chromium.tsv").lines().filter(|l| !l.is_empty()) {
            let [declaration, property, expected] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let html = format!("<!doctype html><style>#x{{width:200px;height:40px}}</style><body><div id=x style='{}'>t</div>", declaration.replace('\'', "&#39;"));
            let got = value(&mut page(&html), "x", None, None, property);
            asked += 1;
            if got != expected {
                wrong.push(format!("{declaration} | {property}: {got:?}, Chromium {expected:?}"));
            }
        }
        assert!(wrong.is_empty(), "{} of {asked} differ:\n{}", wrong.len(), wrong.join("\n"));
    }

    /// A box's used values: its content's size, its margins, its insets, its transformation's matrix.
    #[test]
    fn used_values_come_from_the_box() {
        let mut p = page(
            "<!doctype html><body><div id=a style='width:50%;margin:0 auto;padding:1px 2px;border:3px solid;transform:translate(10px,50%)'></div>
             <div id=b style='box-sizing:border-box;width:50%;position:absolute;right:15px;overflow:auto'></div>
             <div id=c style='position:relative;left:10%;bottom:4px'></div><span id=d style='width:10px;margin-left:5px'>x</span>",
        );
        let a = UsedBox { size: [510.0, 58.0], margin: [237.0, 0.0, 237.0, 0.0], border: [3.0; 4], padding: [2.0, 1.0, 2.0, 1.0], container: [984.0, 700.0], ..UsedBox::default() };
        let ask = |p: &mut CompiledPage, id: &str, u: &UsedBox, name: &str| value(p, id, None, Some(u), name);
        for (name, expected) in [
            ("width", "500px"),
            ("height", "50px"),
            ("margin-left", "237px"),
            ("margin-top", "0px"),
            ("padding-left", "2px"),
            ("transform", "matrix(1, 0, 0, 1, 10, 29)"),
            ("transform-origin", "255px 29px"),
            ("perspective-origin", "255px 29px"),
            ("left", "auto"),
        ] {
            assert_eq!(ask(&mut p, "a", &a, name), expected, "{name}");
        }
        // The border box's under border-box; an absolute box's four distances.
        let b = UsedBox { size: [500.0, 40.0], scrollbar: [15.0, 0.0], insets: Some([485.0, 8.0, 15.0, 752.0]), ..UsedBox::default() };
        assert_eq!(["width", "left", "top", "right", "bottom"].map(|n| ask(&mut p, "b", &b, n)), ["500px", "485px", "8px", "15px", "752px"]);
        // A relative box's offsets, each the other's opposite.
        let c = UsedBox { size: [984.0, 0.0], container: [984.0, 700.0], ..UsedBox::default() };
        assert_eq!(["left", "right", "top", "bottom"].map(|n| ask(&mut p, "c", &c, n)), ["98.4px", "-98.4px", "-4px", "4px"]);
        // An inline box has no width of its own.
        let d = UsedBox { size: [20.0, 18.0], margin: [5.0, 0.0, 0.0, 0.0], inline: true, ..UsedBox::default() };
        assert_eq!(["width", "margin-left", "transform-origin"].map(|n| ask(&mut p, "d", &d, n)), ["10px", "5px", "0px 0px"]);
    }

    /// The browser's own rules a page reads without having written them (Chromium 152, by element), and an author's over them.
    #[test]
    fn fields_and_replaced_elements_have_the_browsers_values() {
        let mut p = page(
            "<!doctype html><style>.a{overflow:hidden;cursor:help;white-space:nowrap;resize:none}label{cursor:pointer}</style><body>
             <label><input id=i></label><input id=k type=checkbox><textarea id=t></textarea><textarea id=u class=a></textarea><img id=m><button id=b>x</button>",
        );
        let mut of = |id: &str| ["overflow-x", "cursor", "white-space", "overflow-wrap", "resize"].map(|n| value(&mut p, id, None, None, n)).join(" ");
        assert_eq!(of("i"), "clip text normal normal none");
        assert_eq!(of("t"), "auto text pre-wrap break-word both");
        assert_eq!(of("u"), "hidden help nowrap break-word none");
        assert_eq!(of("m"), "clip auto normal normal none");
        assert_eq!(of("k").split(' ').next(), Some("visible"));
        assert_eq!(of("b"), "visible default normal normal none");
    }

    /// A function's name is read whole, whatever the length of its lower case.
    #[test]
    fn a_function_s_name_may_be_of_any_script() {
        assert_eq!(tidy("Ⱥ(1px)", 0), "ⱥ(1px)");
        assert_eq!(tidy("\u{212A}\u{212A}(1px  2px)", 0), "kk(1px 2px)");
        assert_eq!(tidy("URL(Ⱥ.png)", 0), "url(\"Ⱥ.png\")");
    }

    /// An element without a box of its own (display none, in one, in the head) has its values all the same, a
    /// pseudo-element its own; an element taken out has none. Asking changes nothing of the page.
    #[test]
    fn what_has_no_box_is_resolved_and_the_page_left_as_it_was() {
        let html = "<!doctype html><html><head><style id=s>p{color:red;--k: 1px }#e{display:none;font-size:20px}#e i{color:green}
            #g::before{content:'a' \"\\201C\";color:#123456;position:absolute}#g::after{content:none}li::marker{color:blue}</style></head>
            <body><div id=e><i id=i>x</i></div><p id=g>g</p><ul><li id=l>x</li></ul>";
        let mut p = page(html);
        let kept = |p: &CompiledPage| (p.unsupported.clone(), format!("{:?}", p.tree));
        let before = kept(&p);
        let mut ask = |id: &str, pseudo: Option<&str>, name: &str| value(&mut p, id, pseudo, None, name);
        assert_eq!([ask("e", None, "display"), ask("i", None, "color"), ask("i", None, "font-size"), ask("i", None, "font-style")], ["none", "rgb(0, 128, 0)", "20px", "italic"]);
        assert_eq!([ask("s", None, "display"), ask("s", None, "color")], ["none", "rgb(0, 0, 0)"]);
        assert_eq!([ask("g", None, "--k"), ask("g", None, "--none"), ask("g", Some("before"), "--k")], ["1px", "", "1px"]);
        assert_eq!(["content", "color", "display"].map(|n| ask("g", Some("before"), n)), ["\"a\u{201c}\"", "rgb(18, 52, 86)", "block"]);
        assert_eq!([ask("g", Some("after"), "content"), ask("e", Some("before"), "content"), ask("g", None, "content")], ["none", "none", "normal"]);
        assert_eq!([ask("l", Some("marker"), "color"), ask("l", Some("nope"), "color")], ["rgb(0, 0, 255)", ""]);
        // (The whole table: each longhand once.)
        let e = by_id(&p, "i");
        let all = p.resolved_style(e, None, None, None).unwrap();
        assert!(all.len() > 200, "{}", all.len());
        assert_eq!(all.iter().map(|(n, _)| n).collect::<HashSet<_>>().len(), all.len());
        assert!(kept(&p) == before, "the page as it was");
        let c = p.compilation.as_ref().unwrap();
        assert!(!c.computed.contains_key(&e) && c.refused().is_none());
        assert_eq!(c.match_window.borrow().used, page(html).compilation.unwrap().match_window.borrow().used);
        p.dom.nodes[e].parent = None;
        assert_eq!(p.resolved_style(e, None, None, None), None);
    }
}
