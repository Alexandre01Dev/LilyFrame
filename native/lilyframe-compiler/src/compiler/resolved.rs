//! `getComputedStyle`'s resolved values (CSSOM §9): an element's or a pseudo-element's properties as Chromium writes
//! them, `rgb()` colours, lengths in px, keywords; the used value where the layout decides one (`UsedBox`: sizes,
//! margins, paddings, insets, a transformation's matrix). Most come from the computed values the compiler keeps
//! (`Computed`); what it does not keep (`resize`, `will-change`, an alignment keyword...) from the declarations that win
//! in the element's cascade. Longhands only: the bridge writes the shorthands from them (03-html.js, `resolvedStyle`).

use super::compute::expand;
use super::{lower_invariant, transform, Compilation};
use crate::computed::{context, Computed, LineHeightKind};
use crate::css_parser::Declaration;
use crate::html::{ElementId, DOCUMENT};
use crate::motion::{css_color, css_length, css_number, top_level, Easing, StepPosition};
use crate::node::{GridLine, Shadow, CURSOR_NAMES};
use crate::ui::*;
use crate::validity::WIDE_KEYWORDS;
use std::collections::HashSet;
use std::rc::Rc;

/// An element's box as laid out, what the used values are read from. Edges are left, top, right, bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    (&["grid-template-columns"], "none"),
    (&["grid-template-rows"], "none"),
    (&["grid-template-areas"], "none"),
    (&["grid-auto-columns"], "auto"),
    (&["grid-auto-rows"], "auto"),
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
    (&["text-box-trim"], "none"),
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
    (&["offset-path"], "none"),
    (&["offset-distance"], "0px"),
    (&["offset-position"], "normal"),
    (&["offset-rotate"], "auto"),
    (&["offset-anchor"], "auto"),
    (&["overflow-clip-margin"], "0px"),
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
    ("-webkit-text-stroke-width", "-webkit-text-stroke", 0, "0px"),
    ("-webkit-text-stroke-color", "-webkit-text-stroke", 1, "currentcolor"),
    ("column-rule-width", "column-rule", 0, "3px"),
    ("column-rule-style", "column-rule", 1, "none"),
    ("column-rule-color", "column-rule", 2, "currentcolor"),
];

/// The same, inherited: the nearest ancestor's that declares one. (`fill` and `stroke` are presentation attributes too.)
const INHERITED_AS_DECLARED: &[(&[&str], &str)] = &[
    (&["hyphens"], "manual"),
    (&["hyphenate-limit-chars"], "auto"),
    (&["text-box-edge"], "auto"),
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

const BLENDS: [&str; 16] = [
    "normal", "multiply", "screen", "overlay", "darken", "lighten", "color-dodge", "color-burn", "hard-light", "soft-light",
    "difference", "exclusion", "hue", "saturation", "color", "luminosity",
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
            told
        })
        .map(Option::unwrap_or_default)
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
    fn with_resolved<T>(&mut self, element: ElementId, pseudo: Option<&str>, f: impl FnOnce(&mut Self, &Computed, &Computed) -> T) -> Option<Option<T>> {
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
        let held = (self.uses_viewport, self.current_element, self.root_font_size, std::mem::take(&mut self.warnings));
        let (mut sink, mut not_drawn) = (HashSet::new(), HashSet::new());
        for &e in absent.iter().rev() {
            if let Some(parent) = self.inherited_from(e) {
                self.compute(e, &parent, &mut sink, &mut not_drawn);
            }
        }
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
        (self.uses_viewport, self.current_element, self.root_font_size, self.warnings) = held;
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
                | "highlight" | "target-text" | "spelling-error" | "grammar-error" | "details-content"
        ) || name.starts_with("-webkit-");
        if !known {
            return None;
        }
        let mut p = Computed::inherit(c);
        if name == "marker" {
            // The browser's own rule for it (Chromium's html.css).
            p.white_space = "pre".into();
            p.display = "inline-block".into();
            Rc::make_mut(&mut p.text_other).remove("text-transform");
        }
        let list = self.declared_list(element, Some(name));
        self.apply_declarations(&mut p, c, &list, &mut HashSet::new(), &mut HashSet::new(), false);
        Some(p)
    }

    /// The element's declarations (or its pseudo-element's) in the order they apply, shorthands of `font` and of the
    /// logical borders split: what `compute` applies.
    pub(super) fn declared_list(&mut self, element: ElementId, pseudo: Option<&str>) -> Vec<Rc<Declaration>> {
        let inline = if self.dom[element].is_foreign() { None } else { self.dom[element].attr("style") };
        let (own, of_pseudo) = self.cascade.cascade_shared(&self.dom, element, inline);
        let ordered: Vec<Rc<Declaration>> = match pseudo {
            Some(name) => of_pseudo.iter().filter(|(which, _)| which == name).map(|(_, d)| d.declaration.clone()).collect(),
            None => {
                let at = own.iter().position(|d| !d.source.starts_with("the browser's defaults")).unwrap_or(own.len());
                let mut ordered: Vec<Rc<Declaration>> = own.iter().map(|d| d.declaration.clone()).collect();
                let hints = own.hinted(self.hints(element));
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
    fn declared(&mut self, list: &[Rc<Declaration>], names: &[&str], c: &Computed) -> Option<(usize, String)> {
        let d = list.iter().rev().find(|d| names.contains(&d.property.as_str()))?;
        let which = names.iter().position(|n| *n == d.property)?;
        let value = if super::apply::has_substitution(&d.value) { self.substitute(&d.value, &c.custom, 0)? } else { d.value.clone() };
        let value = value.trim();
        (!value.is_empty() && !WIDE_KEYWORDS.contains(&lower_invariant(value).as_str())).then(|| (which, value.to_string()))
    }

    /// A declared value written as a computed one: its lengths in px, its colours `rgb()`, its spaces and commas as
    /// Chromium's.
    fn tidy_declared(&mut self, value: &str, c: &Computed) -> String {
        let rem = self.root_font_size;
        let resolved = if value.contains("url(") { value.to_string() } else { self.resolve_units(value, c.font_size, rem, c) };
        tidy(&crate::values::resolve_math(&resolved), c.color)
    }

    #[allow(clippy::cognitive_complexity)]
    pub(super) fn resolved_table(&mut self, element: ElementId, pseudo: Option<&str>, c: &Computed, parent: &Computed, used: Option<&UsedBox>, only: Option<&str>) -> Vec<(&'static str, String)> {
        let mut out: Vec<(&'static str, String)> = Vec::with_capacity(if only.is_some() { 1 } else { 240 });
        // The declarations, read only for what the computed values do not keep.
        let mut list: Option<Vec<Rc<Declaration>>> = None;
        macro_rules! put {
            ($name:expr, $value:expr) => {
                if only.is_none_or(|o| o == $name) {
                    let value: String = $value;
                    out.push(($name, value));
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
        let around = if parent.display == "contents" { parent.parent_display.as_ref().unwrap_or(&parent.display) } else { &parent.display };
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
                "inline-math" => "math",
                "block-math" => "block math",
                other => other,
            }
            .to_string()
        });
        put!("position", c.position.to_string());
        put!("float", if out_of_flow { "none" } else { match s.float { UiFloat::Left => "left", UiFloat::Right => "right", _ => "none" } }.into());
        put!("clear", match s.clear { UiClear::Left => "left", UiClear::Right => "right", UiClear::Both => "both", _ => "none" }.into());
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
        put!("container-type", match c.container_type { 1 => "inline-size", 2 => "size", _ => "normal" }.into());
        put!("container-name", c.container_names.as_ref().map_or("none".into(), |n| n.join(" ")));
        put!("color-scheme", match c.color_scheme & 7 {
            1 => "light",
            2 => "dark",
            3 => "light dark",
            5 => "only light",
            6 => "only dark",
            7 => "only light dark",
            _ => "normal",
        }.into());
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
        let layers = images.len().max(1);
        let each = |list: &Option<Vec<String>>, one: &str, write: &dyn Fn(&str) -> String| -> String {
            let list: &[String] = list.as_deref().unwrap_or(&[]);
            (0..layers).map(|i| write(if list.is_empty() { one } else { &list[i % list.len()] })).collect::<Vec<_>>().join(", ")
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
        for (x, xp, y, yp, name) in [
            (c.radii.top_left, c.radii_percent.top_left, c.radii_y.top_left, c.radii_y_percent.top_left, "border-top-left-radius"),
            (c.radii.top_right, c.radii_percent.top_right, c.radii_y.top_right, c.radii_y_percent.top_right, "border-top-right-radius"),
            (c.radii.bottom_right, c.radii_percent.bottom_right, c.radii_y.bottom_right, c.radii_y_percent.bottom_right, "border-bottom-right-radius"),
            (c.radii.bottom_left, c.radii_percent.bottom_left, c.radii_y.bottom_left, c.radii_y_percent.bottom_left, "border-bottom-left-radius"),
        ] {
            put!(name, {
                let (x, y) = (points_and_percent(x, xp), points_and_percent(y, yp));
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
        let each = |list: &str, f: fn(&str) -> String| super::paint::split_top_level(list, ',').iter().map(|v| f(v.trim())).collect::<Vec<_>>().join(", ");
        put!("mask-size", c.mask_size.as_deref().map_or("auto".into(), |l| each(l, fill_size)));
        put!("mask-position", c.mask_position.as_deref().map_or("0% 0%".into(), |l| each(l, place)));
        put!("mask-repeat", c.mask_repeat.as_deref().map_or("repeat".into(), |l| each(l, fill_repeat)));
        put!("mask-origin", c.mask_origin.as_deref().map_or("border-box".into(), |l| each(l, str::to_string)));
        put!("mask-clip", c.mask_clip.as_deref().map_or("border-box".into(), |l| each(l, str::to_string)));
        put!("mask-composite", c.mask_composite.as_deref().map_or("add".into(), |l| each(l, str::to_string)));

        // Text.
        let other = |name: &str, initial: &str| c.text_other.get(name).cloned().unwrap_or_else(|| initial.to_string());
        put!("font-size", px(c.font_size));
        put!("font-family", self.family_as_written(&c.font_family));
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
        put!("text-decoration-line", {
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
                let given = words(&v).into_iter().find(|w| w.eq_ignore_ascii_case("from-font") || w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w.starts_with("calc("));
                given.map_or_else(|| "auto".into(), |w| self.tidy_declared(w, c))
            }
            None => "auto".into(),
        });
        put!("text-underline-offset", tidy(&other("text-underline-offset", "auto"), c.color));
        put!("hyphenate-character", c.text_other.get("hyphenate-character").map_or_else(|| "auto".into(), |string| quoted(&unquoted(string))));
        put!("text-emphasis-style", other("text-emphasis-style", "none"));
        put!("text-emphasis-color", color(c.text_other.get("text-emphasis-color").and_then(|v| super::paint::try_color(v)).flatten()));
        put!("text-emphasis-position", match other("text-emphasis-position", "over") {
            position if position.ends_with(" right") => position[..position.len() - 6].into(),
            position => position,
        });
        put!("text-overflow", if c.text_overflow_ellipsis { "ellipsis" } else { "clip" }.into());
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
        put!("unicode-bidi", match declared!(&["unicode-bidi"]) { Some((_, v)) => lower_invariant(&v), None => "normal".into() });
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
        put!("list-style-image", c.list_style_image.as_deref().map_or("none".into(), |u| format!("url({})", quoted(u))));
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
            Some((_, v)) => ratio(&v),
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
                Some((0, v)) => lower_invariant(v.strip_prefix("first ").unwrap_or(&v)),
                Some((_, v)) => {
                    let groups = crate::validity::alignment_groups(&lower_invariant(&v)).unwrap_or_default();
                    if second { groups.last().cloned() } else { groups.first().cloned() }.unwrap_or_else(|| initial.into())
                }
            });
        }
        put!("grid-auto-flow", match (c.grid_flow.has(UiGridFlow::Column), c.grid_flow.has(UiGridFlow::Dense)) {
            (false, false) => "row",
            (true, false) => "column",
            (false, true) => "row dense",
            (true, true) => "column dense",
        }.into());
        put!("grid-row-start", grid_line(&c.grid_row_start));
        put!("grid-row-end", grid_line(&c.grid_row_end));
        put!("grid-column-start", grid_line(&c.grid_column_start));
        put!("grid-column-end", grid_line(&c.grid_column_end));
        put!("column-count", if c.column_count == 0 { "auto".into() } else { c.column_count.to_string() });
        put!("column-width", if c.column_width == 0.0 { "auto".into() } else { px(c.column_width) });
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
            let given = declared!(&["perspective-origin"]).map(|(_, v)| v);
            match transform::transform_origin(given.as_deref(), &transform::compiled_length) {
                Some((x, y)) if used.is_some() => format!("{} {}", px(x.points + x.fraction * width), px(y.points + y.fraction * height)),
                Some((x, y)) => format!("{} {}", points_and_percent(x.points, x.fraction * 100.0), points_and_percent(y.points, y.fraction * 100.0)),
                None if used.is_some() => format!("{} {}", px(width / 2.0), px(height / 2.0)),
                None => "50% 50%".into(),
            }
        });
        let written = |value: Option<&String>| value.map_or("none".into(), |v| tidy(v, c.color));
        put!("translate", written(motion.and_then(|m| m.translate.as_ref())));
        put!("rotate", as_computed("rotate", written(motion.and_then(|m| m.rotate.as_ref())), c.color));
        put!("scale", written(motion.and_then(|m| m.scale.as_ref())));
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
        put!("animation-name", several(animations.map(|a| &a.names), "none", &same));
        put!("animation-duration", several(animations.map(|a| &a.durations), "0s", &time));
        put!("animation-timing-function", several(animations.map(|a| &a.easings), "ease", &easing));
        put!("animation-delay", several(animations.map(|a| &a.delays), "0s", &time));
        put!("animation-iteration-count", several(animations.map(|a| &a.iterations), "1", &same));
        put!("animation-direction", several(animations.map(|a| &a.directions), "normal", &same));
        put!("animation-fill-mode", several(animations.map(|a| &a.fills), "none", &same));
        put!("animation-play-state", several(animations.map(|a| &a.states), "running", &same));

        put!("content", {
            let given = declared!(&["content"]).map(|(_, v)| content(&v, c.color));
            given.unwrap_or_else(|| if matches!(pseudo, Some("before" | "after")) { "none" } else { "normal" }.into())
        });
        for (names, initial) in OWN {
            put!(names[0], match declared!(names) {
                Some((_, v)) => as_computed(names[0], self.tidy_declared(&v, c), c.color),
                None if area && names[0] == "resize" => "both".into(),
                None => initial.to_string(),
            });
        }
        for &(name, short, at, initial) in PARTS {
            put!(name, {
                let value = match declared!(&[name, short]) {
                    Some((0, v)) => v,
                    Some((_, v)) => {
                        let parts = words(&v);
                        // (A side left out is the opposite's, a left the right's, all the first's.)
                        let part = parts.get(at).or_else(|| parts.get(at.saturating_sub(2))).or(parts.first());
                        part.map_or_else(|| initial.to_string(), |p| p.to_string())
                    }
                    None => initial.to_string(),
                };
                as_computed(name, self.tidy_declared(&value, c), c.color)
            });
        }
        for (names, initial) in INHERITED_AS_DECLARED {
            put!(names[0], match self.nearest_declared(element, pseudo, names, c) {
                Some((_, v)) => as_computed(names[0], self.tidy_declared(&v, c), c.color),
                None => initial.to_string(),
            });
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
            put!("font-variant", if every.is_empty() { "normal".into() } else { every.join(" ") });
        }
        for (name, initial) in [("border-image-source", "none"), ("border-image-slice", "100%"), ("border-image-width", "1"), ("border-image-outset", "0"), ("border-image-repeat", "stretch")] {
            put!(name, match declared!(&[name, "border-image"]) {
                Some((0, v)) => self.tidy_declared(&v, c),
                Some((_, v)) => border_image_part(name, &v).map_or_else(|| initial.to_string(), |v| self.tidy_declared(&v, c)),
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
            _ if pseudo.is_some() => None,
            "textarea" => Some("auto"),
            "input" => (!["range", "checkbox", "radio"].contains(&lower_invariant(node.attr("type").unwrap_or("text")).as_str())).then_some("clip"),
            "img" | "canvas" | "video" | "iframe" | "object" | "embed" | "select" => Some("clip"),
            _ => None,
        }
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
    fn family_as_written(&self, families: &str) -> String {
        let written = self.family_names.get(families).map(String::as_str).unwrap_or(if families == "times new roman" { "Times New Roman" } else { families });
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
        _ => css_length(length).unwrap_or_else(|| auto.into()),
    }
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
        "absolute" | "fixed" => u.insets.map_or_else(|| size_of(given, "auto"), |at| px(at[i])),
        "relative" => {
            let of = u.container[i % 2];
            let length = |l: &UiLength| match l.unit {
                UiLengthUnit::Points => Some(l.value),
                UiLengthUnit::Percent => Some(l.value / 100.0 * of),
                UiLengthUnit::Calc => Some(l.value + l.calc_percent() as f64 / 100.0 * of),
                _ => None,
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
    let parts = value.split_whitespace().map(length).collect::<Vec<_>>();
    match parts.as_slice() {
        [w, h] if w == "auto" && h == "auto" => w.clone(),
        [w] if !matches!(w.as_str(), "auto" | "cover" | "contain") => format!("{w} auto"),
        _ => parts.join(" "),
    }
}

/// What a `border-image` gives one of its longhands: the picture, the numbers before its first slash (the slice), after
/// it (the width) and after its second (the outset), the words of the repeat.
fn border_image_part(name: &str, value: &str) -> Option<String> {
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
            w if w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w == "auto" || w.starts_with("calc(") => 1 + slashes.min(2),
            _ => 0,
        };
        parts[at].push(word);
    }
    let at = ["border-image-source", "border-image-slice", "border-image-width", "border-image-outset", "border-image-repeat"].iter().position(|n| *n == name)?;
    (!parts[at].is_empty()).then(|| parts[at].join(" "))
}

fn fill_repeat(value: &str) -> String {
    match value.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["repeat", "no-repeat"] => "repeat-x".into(),
        ["no-repeat", "repeat"] => "repeat-y".into(),
        [a, b] if a == b => a.to_string(),
        other => other.join(" "),
    }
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

fn ratio(value: &str) -> String {
    let text = lower_invariant(value).replace('/', " / ");
    let words: Vec<&str> = text.split_whitespace().collect();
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

fn easing(value: &str) -> String {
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
fn identifier(name: &str) -> bool {
    let start = name.strip_prefix('-').unwrap_or(name);
    start.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_' || (c == '-' && name.len() > 1) || !c.is_ascii())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii())
}

/// A CSS string: double quotes, its quotes and backslashes escaped.
fn quoted(text: &str) -> String {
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

fn unquoted(text: &str) -> String {
    let mut out = String::new();
    super::pseudo::read_string(text, 0, &mut out);
    out
}

/// A value's words, its strings and its functions whole; a comma and a slash are words.
pub(super) fn words(value: &str) -> Vec<&str> {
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
/// as it is.
fn tidy(value: &str, color: u32) -> String {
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
                name => match super::paint::try_color(&lower) {
                    Some(c) => out.push_str(&css_color(c.unwrap_or(color))),
                    None => out.push_str(&format!("{name}({})", tidy(inner, color))),
                },
            }
            continue;
        }
        if let Some(c) = super::paint::try_color(&lower) {
            out.push_str(&css_color(c.unwrap_or(color)));
            continue;
        }
        let digits = lower.len() - lower.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '+' | '-')).len();
        match crate::number::parse_double(&lower[..digits]) {
            Some(n) if digits > 0 => {
                let unit = &lower[digits..];
                match unit {
                    "ms" => out.push_str(&format!("{}s", css_number(n / 1000.0))),
                    "" | "%" => out.push_str(&format!("{}{unit}", css_number(n))),
                    _ if unit.bytes().all(|b| b.is_ascii_lowercase()) => out.push_str(&format!("{}{unit}", css_number(n))),
                    _ => out.push_str(word),
                }
            }
            _ => out.push_str(word),
        }
    }
    out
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
            match word.find('(').filter(|_| word.ends_with(')') && !word.starts_with(['"', '\'']) && !word.starts_with("url(") && !word.starts_with("calc(")) {
                Some(open) => out.push_str(&format!("{}({})", &word[..open], each(&word[open + 1..word.len() - 1], f))),
                None => out.push_str(&f(word).unwrap_or_else(|| word.to_string())),
            }
        }
        out
    }
    let degrees = |w: &str| crate::registered::angle(w).filter(|_| w != "0").map(|a| format!("{}deg", css_number(a)));
    match property {
        "clip" | "clip-path" | "shape-outside" | "perspective" | "overflow-clip-margin" | "-webkit-text-stroke-width"
        | "grid-template-columns" | "grid-template-rows" | "grid-auto-columns" | "grid-auto-rows" => {
            each(&value, &|w| (w == "0").then(|| "0px".into()))
        }
        "column-rule-width" => each(&value, &|w| crate::values::border_width(w).map(|v| px(super::build::line_width(v)))),
        name if name.starts_with("scroll-margin") || name.starts_with("scroll-padding") => each(&value, &|w| (w == "0").then(|| "0px".into())),
        "stroke-width" | "stroke-dashoffset" | "stroke-dasharray" => each(&value, &|w| number(w).map(px)),
        "rotate" => each(&value, &degrees),
        "text-rendering" => lower_invariant(&value),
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
                    _ => match inner.strip_suffix('%').and_then(crate::number::parse_double) {
                        Some(p) => css_number(p / 100.0),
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

    /// Each declaration's longhands as Chromium 152's getComputedStyle writes them (`resolved_chromium.tsv`: the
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
