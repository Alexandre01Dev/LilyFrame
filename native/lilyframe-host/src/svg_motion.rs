//! The CSS animations of an inline svg's elements, played on its markup: the svg is drawn as an SVG image, which runs
//! none, so the compiler writes each animated element's animations in a `data-lily-motion` attribute right after its
//! style (lilyframe-compiler's compute/svg_motion.rs gives the format), and `at` writes their values of a moment at
//! the end of that style, where they win over the page's rules and the element's attributes as an animation's do
//! (CSS Cascading 4 §6.1). The image store draws the svg again as the moment changes (images.rs, `svg_image`).
//!
//! The values interpolate as CSS Animations 1 has them, property by property: each keyframe that names a property
//! is one of its keyframes, its value under the animation those of the implicit 0% and 100% (§3); between two, the
//! earlier one's easing. A number or a length of the same unit (opacity, stroke-width, stroke-dashoffset) moves
//! linearly, an opacity clipped to 0..1 as it is used; a colour in premultiplied sRGB (CSS Color 4 §12.3); a dash
//! list as SVG 2 has it (§13.5.4: both repeated to their lowest common length, each length moving); anything else
//! switches halfway (discrete). Several animations of one property: the last one in animation-name wins.
//!
//! What it does not do: an element added later by a script starts its animations with the page's. (The transitions of
//! an inline svg's elements are not played here: the view runs them, by declarations of the moment that the compiler
//! writes in the markup, `motion::part_of`.)

use crate::json::Json;
use lilyframe_compiler::compiler::svg_values;
use lilyframe_compiler::motion::{Animation, Direction, Easing, Fill};

const ATTRIBUTE: &str = " data-lily-motion=\"";

/// Whether an svg's markup has animations to play.
pub fn is_moving(markup: &str) -> bool {
    markup.contains(ATTRIBUTE)
}

/// The markup at `time` milliseconds after the page's animations started: each animated element's values of that
/// moment at the end of its style, its motion attribute left out; and whether any of them still changes after it.
pub fn at(markup: &str, time: f64) -> (String, bool) {
    let mut out = String::with_capacity(markup.len() + 64);
    let mut running = false;
    let mut rest = markup;
    while let Some(start) = rest.find(ATTRIBUTE) {
        let value_start = start + ATTRIBUTE.len();
        let Some(length) = rest[value_start..].find('"') else { break };
        let before = &rest[..start];
        let motion = html_decode(&rest[value_start..value_start + length]);
        let (values, moving) = values_at(&motion, time);
        running |= moving;
        // The style the compiler wrote right before: its closing quote, where the values go.
        if !values.is_empty() && before.ends_with('"') {
            out.push_str(&before[..before.len() - 1]);
            for (property, value) in &values {
                out.push(';');
                out.push_str(property);
                out.push(':');
                out.push_str(&html_encode(value));
            }
            out.push('"');
        } else {
            out.push_str(before);
        }
        rest = &rest[value_start + length + 1..];
    }
    out.push_str(rest);
    (out, running)
}

/// Moments of a moving markup that show how far its animations take it: enough of them over the longest cycle, and its
/// first ones. What it draws past its box is measured there (`Images::svg_overflow`).
pub fn moments(markup: &str) -> Vec<f64> {
    const STEPS: usize = 48;
    let mut longest = 0.0f64;
    let mut rest = markup;
    while let Some(start) = rest.find(ATTRIBUTE) {
        rest = &rest[start + ATTRIBUTE.len()..];
        let Some(end) = rest.find('"') else { break };
        let json = crate::json::parse(&html_decode(&rest[..end]));
        for timing in json.iter().flat_map(|j| j.array()).filter_map(timing) {
            // (Two cycles where they go back and forth.)
            let cycles = if matches!(timing.direction, Direction::Alternate | Direction::AlternateReverse) { 2.0 } else { 1.0 };
            longest = longest.max(timing.delay.max(0.0) + timing.duration * timing.iterations.min(cycles));
        }
        rest = &rest[end..];
    }
    if !(longest > 0.0 && longest.is_finite()) {
        return vec![0.0];
    }
    (0..=STEPS).map(|i| longest * i as f64 / STEPS as f64).collect()
}

/// The values of one element's animations at `time`, in the order its style takes them (a later one wins), and
/// whether one of them still changes after it.
fn values_at(motion: &str, time: f64) -> (Vec<(String, String)>, bool) {
    let mut values: Vec<(String, String)> = Vec::new();
    let mut running = false;
    let Some(json) = crate::json::parse(motion) else { return (values, false) };
    for animation in json.array() {
        let Some(timing) = timing(animation) else { continue };
        let paused = animation.get("p").and_then(Json::num) == Some(1.0);
        // (A paused one stays at its start: the page's animations start with its first frame.)
        let local = if paused { 0.0 } else { time };
        let sampled = timing.sample(local, true);
        running |= !paused && sampled.phase != lilyframe_compiler::motion::Phase::After;
        let Some(progress) = sampled.progress else { continue };
        let easing = animation.get("e").and_then(Json::str).unwrap_or("ease");
        for (property, under) in animation.get("b").map(Json::array).unwrap_or(&[]).iter().filter_map(pair) {
            let keys = keyframes(animation, &property, &under, easing);
            if let Some(value) = between(&property, &keys, progress, sampled.before) {
                values.retain(|v| v.0 != property);
                values.push((property, value));
            }
        }
    }
    (values, running)
}

/// An animation's timing, as an element's CSS animation has it (its easing in its keyframes).
fn timing(animation: &Json) -> Option<Animation> {
    let duration = animation.get("d")?.num()?;
    let iterations = animation.get("n").and_then(Json::num).unwrap_or(1.0);
    Some(Animation {
        name: String::new(),
        frames: Vec::new(),
        duration,
        delay: animation.get("l").and_then(Json::num).unwrap_or(0.0),
        iterations: if iterations < 0.0 { f64::INFINITY } else { iterations },
        direction: match animation.get("r").and_then(Json::num).unwrap_or(0.0) as i64 {
            1 => Direction::Reverse,
            2 => Direction::Alternate,
            3 => Direction::AlternateReverse,
            _ => Direction::Normal,
        },
        fill: match animation.get("f").and_then(Json::num).unwrap_or(0.0) as i64 {
            1 => Fill::Forwards,
            2 => Fill::Backwards,
            3 => Fill::Both,
            _ => Fill::None,
        },
        paused: false,
        fields: 0,
        lengths: None,
        iteration_start: 0.0,
        end_delay: 0.0,
        easing: Easing::linear(),
        discrete: Vec::new(),
        gaps: Vec::new(),
        along: None,
    })
}

/// A `[property, value]` pair.
fn pair(json: &Json) -> Option<(String, String)> {
    let a = json.array();
    Some((a.first()?.str()?.to_string(), a.get(1)?.str()?.to_string()))
}

/// One property's keyframes (offset, the easing to the next, value): those of the animation's keyframes that name it,
/// with its value under the animation at 0% and 100% where none does (eased by the animation's timing function).
fn keyframes(animation: &Json, property: &str, under: &str, easing: &str) -> Vec<(f64, String, String)> {
    let mut keys: Vec<(f64, String, String)> = Vec::new();
    for frame in animation.get("k").map(Json::array).unwrap_or(&[]) {
        let f = frame.array();
        let (Some(offset), Some(frame_easing)) = (f.first().and_then(Json::num), f.get(1).and_then(Json::str)) else { continue };
        let named = f.get(2).map(Json::array).unwrap_or(&[]).iter().filter_map(pair).filter(|p| p.0 == property).last();
        if let Some((_, value)) = named {
            keys.push((offset, frame_easing.to_string(), value));
        }
    }
    if keys.first().is_none_or(|k| k.0 > 0.0) {
        keys.insert(0, (0.0, easing.to_string(), under.to_string()));
    }
    if keys.last().is_none_or(|k| k.0 < 1.0) {
        keys.push((1.0, easing.to_string(), under.to_string()));
    }
    keys
}

/// A property's value at a directed progress through its keyframes.
fn between(property: &str, keys: &[(f64, String, String)], progress: f64, before: bool) -> Option<String> {
    let first = keys.first()?;
    if keys.len() < 2 || progress <= first.0 {
        return Some(first.2.clone());
    }
    for i in 1..keys.len() {
        let (a, b) = (&keys[i - 1], &keys[i]);
        if progress <= b.0 || i == keys.len() - 1 {
            let span = b.0 - a.0;
            let t = if span > 0.0 { ((progress - a.0) / span).clamp(0.0, 1.0) } else { 1.0 };
            let eased = Easing::parse(&a.1).unwrap_or_else(Easing::ease).at_flagged(t, before);
            return Some(interpolate(property, &a.2, &b.2, eased));
        }
    }
    Some(keys[keys.len() - 1].2.clone())
}

/// A value between two of a property's (`p` from 0 to 1, eased).
pub fn interpolate(property: &str, from: &str, to: &str, p: f64) -> String {
    let discrete = || if p < 0.5 { from.to_string() } else { to.to_string() };
    if svg_values::OWN_PROPERTIES.contains(&property) {
        return svg_values::between(property, from, to, p).unwrap_or_else(discrete);
    }
    match property {
        "fill" | "stroke" | "stop-color" => {
            let (Some(a), Some(b)) = (color(from), color(to)) else { return discrete() };
            lilyframe_compiler::motion::css_color(lilyframe_compiler::motion::mix(a, b, p))
        }
        "stroke-dasharray" => dashes(from, to, p).unwrap_or_else(discrete),
        "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" => match (number(from), number(to)) {
            (Some(a), Some(b)) => format_number((a + (b - a) * p).clamp(0.0, 1.0)),
            _ => discrete(),
        },
        "stroke-width" | "stroke-dashoffset" | "stroke-miterlimit" | "font-size" | "letter-spacing" => {
            match (length(from), length(to)) {
                (Some((a, ua)), Some((b, ub))) if ua == ub => format!("{}{ua}", format_number(a + (b - a) * p)),
                _ => discrete(),
            }
        }
        _ => discrete(),
    }
}

/// A colour's value (lower case), none and the paint servers not one.
fn color(value: &str) -> Option<u32> {
    lilyframe_compiler::css_color::color(&value.trim().to_ascii_lowercase())
}

/// A number, or a percentage as its fraction (an opacity's).
fn number(value: &str) -> Option<f64> {
    let v = value.trim();
    match v.strip_suffix('%') {
        Some(p) => lilyframe_compiler::number::parse_double(p.trim()).map(|n| n / 100.0),
        None => lilyframe_compiler::number::parse_double(v),
    }
}

/// A length: its number and its unit (none for a number: SVG's user units, pixels).
fn length(value: &str) -> Option<(f64, String)> {
    let v = value.trim();
    let end = v.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))).unwrap_or(v.len());
    // (An exponent's e is a unit's first letter where no digit follows: `1em`.)
    let end = if end > 0 && v[..end].ends_with(['e', 'E']) && !v[end..].starts_with(|c: char| c.is_ascii_digit()) { end - 1 } else { end };
    let n = lilyframe_compiler::number::parse_double(&v[..end])?;
    let unit = v[end..].trim().to_ascii_lowercase();
    let unit = if unit == "px" { String::new() } else { unit };
    Some((n, unit))
}

/// Two dash lists between (SVG 2 §13.5.4): each repeated to their lowest common length, then length by length; None
/// where one is none or not a list of lengths of the same units (discrete then).
fn dashes(from: &str, to: &str, p: f64) -> Option<String> {
    let list = |v: &str| -> Option<Vec<(f64, String)>> {
        let items: Vec<&str> = v.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()).collect();
        if items.is_empty() || items.iter().any(|i| i.eq_ignore_ascii_case("none")) {
            return None;
        }
        let mut lengths = items.iter().map(|i| length(i)).collect::<Option<Vec<_>>>()?;
        // An odd count is repeated to make it even (§13.5.2).
        if lengths.len() % 2 == 1 {
            lengths.extend(lengths.clone());
        }
        Some(lengths)
    };
    let (a, b) = (list(from)?, list(to)?);
    let lcm = a.len() / gcd(a.len(), b.len()) * b.len();
    let mut out: Vec<String> = Vec::with_capacity(lcm);
    for i in 0..lcm {
        let ((x, ux), (y, uy)) = (&a[i % a.len()], &b[i % b.len()]);
        if ux != uy {
            return None;
        }
        out.push(format!("{}{ux}", format_number(x + (y - x) * p)));
    }
    Some(out.join(" "))
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// A number as CSS writes it: no exponent, at most 4 decimals, no trailing zeros.
fn format_number(n: f64) -> String {
    let text = format!("{:.4}", if n.abs() < 1e-9 { 0.0 } else { n });
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_string() } else { text.to_string() }
}

/// An attribute's value as the compiler encodes it (`html_encode`), decoded.
fn html_decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|&e| e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "amp" => Some('&'),
            "apos" => Some('\''),
            _ => entity.strip_prefix('#').and_then(|n| n.parse::<u32>().ok()).and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A value written in an attribute.
fn html_encode(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kassina's mascot sticks its tongue out (its `@keyframes ktongue`), as the compiler writes it.
    const TONGUE: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0\" style=\"stroke-dasharray:26;stroke-dashoffset:26\" \
        data-lily-motion=\"[{&quot;d&quot;:5000,&quot;l&quot;:0,&quot;n&quot;:-1,&quot;r&quot;:0,&quot;f&quot;:0,&quot;p&quot;:0,\
        &quot;e&quot;:&quot;ease-in-out&quot;,&quot;k&quot;:[[0,&quot;ease-in-out&quot;,[[&quot;stroke-dashoffset&quot;,&quot;26&quot;],\
        [&quot;opacity&quot;,&quot;0&quot;]]],[0.62,&quot;ease-in-out&quot;,[[&quot;stroke-dashoffset&quot;,&quot;26&quot;],\
        [&quot;opacity&quot;,&quot;0&quot;]]],[0.66,&quot;ease-in-out&quot;,[[&quot;stroke-dashoffset&quot;,&quot;0&quot;],\
        [&quot;opacity&quot;,&quot;1&quot;]]],[0.72,&quot;ease-in-out&quot;,[[&quot;stroke-dashoffset&quot;,&quot;0&quot;],\
        [&quot;opacity&quot;,&quot;1&quot;]]],[0.78,&quot;ease-in-out&quot;,[[&quot;stroke-dashoffset&quot;,&quot;26&quot;],\
        [&quot;opacity&quot;,&quot;0&quot;]]],[1,&quot;ease-in-out&quot;,[[&quot;stroke-dashoffset&quot;,&quot;26&quot;],\
        [&quot;opacity&quot;,&quot;0&quot;]]]],&quot;b&quot;:[[&quot;stroke-dashoffset&quot;,&quot;26&quot;],[&quot;opacity&quot;,&quot;1&quot;]]}]\"/></svg>";

    fn style_of(markup: &str) -> &str {
        let start = markup.find("style=\"").unwrap() + 7;
        &markup[start..start + markup[start..].find('"').unwrap()]
    }

    #[test]
    fn the_tongue_is_out_at_seventy_percent_and_in_at_rest() {
        assert!(is_moving(TONGUE));
        // 3.5 s of 5 s: 70 %, between the 66 % and 72 % keyframes, out.
        let (out, running) = at(TONGUE, 3500.0);
        assert!(running);
        assert!(!out.contains("data-lily-motion"), "{out}");
        assert_eq!(style_of(&out), "stroke-dasharray:26;stroke-dashoffset:26;stroke-dashoffset:0;opacity:1");
        // At 1 s (20 %): in and hidden. The next cycle (6 s) the same as 1 s.
        assert_eq!(style_of(&at(TONGUE, 1000.0).0), "stroke-dasharray:26;stroke-dashoffset:26;stroke-dashoffset:26;opacity:0");
        assert_eq!(at(TONGUE, 6000.0).0, at(TONGUE, 1000.0).0);
        // Half way from 62 % to 66 % (3.2 s), eased in and out: 13, the opacity a half.
        assert_eq!(style_of(&at(TONGUE, 3200.0).0), "stroke-dasharray:26;stroke-dashoffset:26;stroke-dashoffset:13;opacity:0.5");
    }

    /// A part turned by an animation is, at each moment, where its keyframes and its origin put it.
    #[test]
    fn a_part_is_moved_by_its_animation() {
        let turning = "<svg><g style=\"transform-origin:50% 50%\" data-lily-motion=\"[{&quot;d&quot;:1000,&quot;l&quot;:0,&quot;n&quot;:-1,&quot;r&quot;:0,\
            &quot;f&quot;:0,&quot;p&quot;:0,&quot;e&quot;:&quot;linear&quot;,&quot;k&quot;:[[1,&quot;linear&quot;,[[&quot;transform&quot;,&quot;rotate(360deg)&quot;]]]],\
            &quot;b&quot;:[[&quot;transform&quot;,&quot;none&quot;]]}]\"/></svg>";
        assert_eq!(style_of(&at(turning, 250.0).0), "transform-origin:50% 50%;transform:rotate(90deg)");
        assert_eq!(style_of(&at(turning, 1500.0).0), "transform-origin:50% 50%;transform:rotate(180deg)");
        let moments = moments(turning);
        assert_eq!((moments.len(), moments[0], moments[48]), (49, 0.0, 1000.0));
        assert_eq!(super::moments("<svg/>"), [0.0]);
    }

    #[test]
    fn values_interpolate_by_their_kind() {
        assert_eq!(interpolate("opacity", "0", "1", 0.25), "0.25");
        assert_eq!(interpolate("opacity", "0", "1", 1.5), "1");
        assert_eq!(interpolate("stroke-width", "2px", "4", 0.5), "3");
        assert_eq!(interpolate("stroke-width", "1em", "3em", 0.5), "2em");
        // Units that differ: discrete, halfway.
        assert_eq!(interpolate("stroke-width", "1em", "3px", 0.4), "1em");
        assert_eq!(interpolate("stroke-width", "1em", "3px", 0.5), "3px");
        assert_eq!(interpolate("fill", "#ff0000", "#0000ff", 0.5), "rgb(128, 0, 128)");
        assert_eq!(interpolate("fill", "none", "#0000ff", 0.6), "#0000ff");
        // Dash lists to their lowest common length (2 and 4: 4).
        assert_eq!(interpolate("stroke-dasharray", "4 2", "0 0 8 8", 0.5), "2 1 6 5");
        // An odd list doubled first (3 → 6, with 2: 6).
        assert_eq!(interpolate("stroke-dasharray", "1,2,3", "3 3", 0.5), "2 2.5 3 2 2.5 3");
        assert_eq!(interpolate("stroke-linecap", "butt", "round", 0.49), "butt");
    }

    #[test]
    fn a_finite_animation_stops_and_its_fill_holds() {
        let once = "<path style=\"x\" data-lily-motion=\"[{&quot;d&quot;:1000,&quot;l&quot;:500,&quot;n&quot;:1,&quot;r&quot;:0,\
            &quot;f&quot;:1,&quot;p&quot;:0,&quot;e&quot;:&quot;linear&quot;,&quot;k&quot;:[[1,&quot;linear&quot;,\
            [[&quot;opacity&quot;,&quot;0&quot;]]]],&quot;b&quot;:[[&quot;opacity&quot;,&quot;1&quot;]]}]\"/>";
        // Before its delay, without a backwards fill: nothing; the style as written.
        let (before, running) = at(once, 100.0);
        assert!(running);
        assert_eq!(style_of(&before), "x");
        assert_eq!(style_of(&at(once, 1000.0).0), "x;opacity:0.5");
        // Ended, filled forwards: its last value, and nothing changes any more.
        let (after, running) = at(once, 5000.0);
        assert!(!running);
        assert_eq!(style_of(&after), "x;opacity:0");
    }
}
