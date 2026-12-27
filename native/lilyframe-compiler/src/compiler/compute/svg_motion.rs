//! The CSS animations (CSS Animations 1) of an inline svg's elements that move their SVG properties: the svg is drawn as
//! an image (`inline_svg`), which cannot run them, so its markup carries them for the host to play, each moment's values
//! written in the element's style (lilyframe-host's svg_motion.rs). Kassina's mascot sticks its tongue out so
//! (`stroke-dashoffset` and `opacity` in `@keyframes ktongue`).

use super::svg_values::{self, Units};
use super::{replace_current_color, resolved, PageValues, SVG_PAGE_PROPERTIES};
use crate::cascade::Cascaded;
use crate::html::ElementId;
use crate::motion::{AnimationLists, Direction, Easing, Fill};
use std::collections::HashMap;

impl super::super::Compilation {
    /// The animations of an inline svg's element that move SVG properties, as JSON, one entry an animation in the order
    /// its animation-name gives them: `{"d": duration (ms), "l": delay (ms), "n": iterations (-1: infinite), "r":
    /// direction (0 normal, 1 reverse, 2 alternate, 3 alternate-reverse), "f": fill mode (0 none, 1 forwards, 2
    /// backwards, 3 both), "p": paused (0, 1), "e": its easing, "k": its keyframes by offset, [offset, easing,
    /// [[property, value]…]], "b": the value under it of each property it moves, [[property, value]…] (its implicit first
    /// and last keyframes', and the element's when it has no effect)}`. None when none moves an SVG property.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn svg_motion(
        &mut self,
        e: ElementId,
        cascaded: &[Cascaded],
        custom: PageValues,
        color: &str,
        page_styles: &HashMap<ElementId, String>,
        svg: ElementId,
        root_page: &str,
        units: Units,
    ) -> Option<String> {
        let lists = animation_lists(cascaded, custom)?;
        let mut out: Vec<String> = Vec::new();
        for (i, name) in lists.names.iter().enumerate() {
            if name == "none" {
                continue;
            }
            let Some(rules) = self.cascade.keyframes.get(name).cloned() else { continue };
            let timing = lists.timing(i);
            let easing = easing_text(if lists.easings.is_empty() { "ease" } else { &lists.easings[i % lists.easings.len()] }, "ease");
            let mut moved: Vec<&str> = Vec::new();
            let mut frames: Vec<String> = Vec::new();
            for (offset, declarations) in super::super::build::keyframes_by_offset(&rules) {
                let mut frame_easing = easing.clone();
                let mut values: Vec<String> = Vec::new();
                for d in &declarations {
                    if d.property == "animation-timing-function" {
                        frame_easing = easing_text(&d.value, &frame_easing);
                    } else if let Some(&property) = SVG_PAGE_PROPERTIES.iter().find(|p| **p == d.property) {
                        values.push(format!("[{},{}]", json_text(property), json_text(&svg_value(&d.value, custom, color))));
                        if !moved.contains(&property) {
                            moved.push(property);
                        }
                    } else if let Some(&property) = svg_values::OWN_PROPERTIES.iter().find(|p| **p == d.property)
                        && svg_values::is_of(property, &self.dom[e].tag)
                        && let Some(value) = self.svg_own_value(property, &resolved(d.value.trim(), custom), units)
                    {
                        values.push(format!("[{},{}]", json_text(property), json_text(&value)));
                        if !moved.contains(&property) {
                            moved.push(property);
                        }
                    }
                }
                frames.push(format!("[{offset},{},[{}]]", json_text(&frame_easing), values.join(",")));
            }
            if moved.is_empty() {
                continue;
            }
            let mut under: Vec<String> = Vec::new();
            for p in &moved {
                let value = if svg_values::OWN_PROPERTIES.contains(p) {
                    self.svg_own_under(e, p, page_styles, custom, units)
                } else {
                    self.svg_under(e, p, page_styles, svg, root_page, custom, color)
                };
                under.push(format!("[{},{}]", json_text(p), json_text(&value)));
            }
            let direction = match timing.direction {
                Direction::Normal => 0,
                Direction::Reverse => 1,
                Direction::Alternate => 2,
                Direction::AlternateReverse => 3,
            };
            let fill = match timing.fill {
                Fill::None => 0,
                Fill::Forwards => 1,
                Fill::Backwards => 2,
                Fill::Both => 3,
            };
            let iterations = if timing.iterations.is_infinite() { -1.0 } else { timing.iterations };
            out.push(format!(
                "{{\"d\":{},\"l\":{},\"n\":{iterations},\"r\":{direction},\"f\":{fill},\"p\":{},\"e\":{},\"k\":[{}],\"b\":[{}]}}",
                timing.duration,
                timing.delay,
                u8::from(timing.paused),
                json_text(&easing),
                frames.join(","),
                under.join(",")
            ));
        }
        (!out.is_empty()).then(|| format!("[{}]", out.join(",")))
    }

    /// The value of one of the element's own properties (`OWN_PROPERTIES`) with no animation: its own style's, the page's
    /// rules', its attribute's in CSS's syntax, else the initial one.
    fn svg_own_under(&mut self, e: ElementId, property: &str, page_styles: &HashMap<ElementId, String>, custom: PageValues, units: Units) -> String {
        if let Some(own) = self.dom[e].attr("style").and_then(|s| last_declaration(s, property))
            && let Some(value) = self.svg_own_value(property, &resolved(&own, custom), units)
        {
            return value;
        }
        let page = page_styles.get(&e).and_then(|s| last_declaration(s, property));
        page.or_else(|| self.dom[e].attr(property).and_then(|v| svg_values::of_attribute(property, &resolved(v, custom))))
            .unwrap_or_else(|| svg_values::initial(property).to_string())
    }

    /// An SVG property's value on an inline svg's element with no animation, as its image draws it: its own style, the
    /// page's rules, then its attribute; an inherited property's from its parent's, up to the svg (the page's rules on
    /// it, then its attributes); else the property's initial value.
    #[allow(clippy::too_many_arguments)]
    fn svg_under(
        &self,
        e: ElementId,
        property: &str,
        page_styles: &HashMap<ElementId, String>,
        svg: ElementId,
        root_page: &str,
        custom: PageValues,
        color: &str,
    ) -> String {
        let inherited = !matches!(property, "opacity" | "stop-color" | "stop-opacity" | "display");
        let mut at = Some(e);
        while let Some(x) = at {
            if x == svg {
                if let Some(v) = last_declaration(root_page, property).or_else(|| self.dom[x].attr(property).map(str::to_string)) {
                    return svg_value(&v, custom.of(x), color);
                }
                break;
            }
            let own = self.dom[x].attr("style").and_then(|s| last_declaration(s, property));
            let page = page_styles.get(&x).and_then(|s| last_declaration(s, property));
            if let Some(v) = own.or(page).or_else(|| self.dom[x].attr(property).map(str::to_string)) {
                return svg_value(&v, custom.of(x), color);
            }
            if !inherited {
                break;
            }
            at = self.dom[x].parent;
        }
        initial(property).to_string()
    }
}

/// The animation lists the cascade leaves on an element (`apply`'s `animation` and its longhands), their custom
/// properties and math resolved; None without any.
fn animation_lists(cascaded: &[Cascaded], custom: PageValues) -> Option<AnimationLists> {
    let mut lists: Option<AnimationLists> = None;
    for d in cascaded {
        let property = d.declaration.property.as_str();
        if !property.starts_with("animation") {
            continue;
        }
        let value = &*crate::values::resolve_math(&resolved(d.declaration.value.trim(), custom));
        match property {
            "animation" if value.eq_ignore_ascii_case("none") => lists = None,
            "animation" => {
                // (A shorthand that is not valid is dropped: the earlier one stays.)
                if let Some(read) = AnimationLists::shorthand(value) {
                    lists = Some(read);
                }
            }
            "animation-name" | "animation-duration" | "animation-timing-function" | "animation-delay" | "animation-iteration-count"
            | "animation-direction" | "animation-fill-mode" | "animation-play-state" => {
                let list = crate::motion::list(value);
                let had = lists.get_or_insert_with(Default::default);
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
            }
            _ => {}
        }
    }
    lists
}

/// An easing as written when it is one, else `otherwise`.
fn easing_text(value: &str, otherwise: &str) -> String {
    let value = value.trim();
    if Easing::parse(value).is_some() { value.to_string() } else { otherwise.to_string() }
}

/// An SVG property's initial value (SVG 2, CSS Masking 1).
fn initial(property: &str) -> &'static str {
    match property {
        "fill" | "stop-color" => "black",
        "stroke" | "stroke-dasharray" => "none",
        "stroke-width" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "opacity" => "1",
        "stroke-dashoffset" => "0",
        "stroke-miterlimit" => "4",
        "stroke-linecap" => "butt",
        "stroke-linejoin" => "miter",
        "fill-rule" | "clip-rule" => "nonzero",
        "display" => "inline",
        "visibility" => "visible",
        _ => "",
    }
}

/// An SVG property's value as an inline svg's markup writes it: the page's custom properties and math resolved,
/// currentColor the element's colour.
fn svg_value(value: &str, custom: PageValues, color: &str) -> String {
    replace_current_color(&crate::values::resolve_math(&resolved(value.trim(), custom)), color).into_owned()
}

/// The last value of `property` among a style attribute's declarations.
pub(super) fn last_declaration(style: &str, property: &str) -> Option<String> {
    // (Not those of an `if()`.)
    let parts = |text: &str| crate::motion::top_level(text, ';').into_iter().map(str::to_string).collect::<Vec<_>>();
    parts(style)
        .iter()
        .filter_map(|d| d.split_once(':'))
        .filter(|(p, _)| p.trim().eq_ignore_ascii_case(property))
        .map(|(_, v)| v.trim().trim_end_matches("!important").trim().to_string())
        .next_back()
}

/// A text as a JSON string.
fn json_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
