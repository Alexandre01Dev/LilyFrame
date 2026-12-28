//! The computed values of what the layout does not read (`resolved`): the properties Chromium has that nothing here
//! draws yet, or that others draw from their declarations. Told as they are declared, in Chromium's writing: a
//! shorthand's part for a longhand it gives, the longhands' together for a shorthand the bridge does not write.

use super::resolved::words;
use crate::motion::top_level;

/// The longhands: their names, their initial value, and whether they inherit.
pub(super) const LONGHANDS: &[(&str, &str, bool)] = &[
    ("app-region window-drag -webkit-text-combine -webkit-text-security marker-start marker-mid marker-end", "none", true),
    ("-webkit-border-horizontal-spacing -webkit-border-vertical-spacing", "0px", true),
    ("-webkit-box-reflect -webkit-mask-box-image-source anchor-name anchor-scope animation-trigger border-shape margin-trim overlay position-area position-try-fallbacks column-rule-style row-rule-style scroll-initial-target scroll-marker-group scroll-target-group scroll-timeline-name timeline-scope timeline-trigger-name trigger-scope view-timeline-name view-transition-class view-transition-scope", "none", false),
    ("-webkit-box-align -webkit-mask-box-image-repeat", "stretch", false),
    ("-webkit-box-direction animation-range-start animation-range-end column-rule-break row-rule-break column-rule-visibility-items row-rule-visibility-items interest-delay-start interest-delay-end position-anchor position-try-order reading-flow timeline-trigger-activation-range-start timeline-trigger-activation-range-end view-transition-group", "normal", false),
    ("-webkit-box-flex reading-order -webkit-mask-box-image-outset", "0", false),
    ("-webkit-box-ordinal-group flex-line-count", "1", false),
    ("-webkit-box-pack", "start", false),
    ("-webkit-line-break -webkit-locale caret-animation caret-shape color-rendering dominant-baseline font-synthesis-weight font-synthesis-style font-synthesis-small-caps interactivity ruby-overhang shape-rendering text-underline-position text-decoration-skip-ink forced-color-adjust", "auto", true),
    ("-webkit-mask-box-image-slice", "0 fill", false),
    ("-webkit-mask-box-image-width -webkit-user-drag alignment-baseline animation-timeline buffered-rendering frame-sizing page scroll-axis-lock timeline-trigger-active-range-start timeline-trigger-active-range-end timeline-trigger-source view-timeline-inset", "auto", false),
    ("-webkit-mask-position-x -webkit-mask-position-y", "0%", false),
    ("print-color-adjust", "economy", true),
    ("-webkit-text-decorations-in-effect", "none", false),
    ("-webkit-rtl-ordering", "logical", true),
    ("-webkit-ruby-position", "before", true),
    ("-webkit-user-modify", "read-only", true),
    ("baseline-shift text-decoration-inset column-rule-inset-cap-start column-rule-inset-cap-end column-rule-inset-junction-start column-rule-inset-junction-end row-rule-inset-cap-start row-rule-inset-cap-end row-rule-inset-junction-start row-rule-inset-junction-end", "0px", false),
    ("color-interpolation", "srgb", true),
    ("color-interpolation-filters", "linearrgb", true),
    ("corner-top-left-shape corner-top-right-shape corner-bottom-right-shape corner-bottom-left-shape", "superellipse(1)", false),
    ("dynamic-range-limit", "no-limit", true),
    ("font-language-override font-palette font-variant-alternates font-variant-east-asian font-variant-emoji font-variant-position speak text-spacing-trim", "normal", true),
    ("interpolate-size", "numeric-only", true),
    ("mask-mode", "match-source", false),
    ("mask-type", "luminance", false),
    // (Its initial value as Chromium 159 writes it.)
    ("position-visibility", "anchor-visible", false),
    ("column-rule-color row-rule-color", "currentcolor", false),
    ("column-rule-width row-rule-width", "3px", false),
    ("-webkit-text-stroke-width", "0px", true),
    ("-webkit-text-stroke-color", "currentcolor", true),
    ("grid-template-columns grid-template-rows grid-template-areas text-box-trim timeline-trigger", "none", false),
    ("grid-auto-columns grid-auto-rows", "auto", false),
    ("offset-path", "none", false),
    ("offset-distance", "0px", false),
    ("offset-position", "normal", false),
    ("offset-rotate", "auto 0deg", false),
    ("offset-anchor", "auto", false),
    ("text-box-edge", "auto", true),
    ("ruby-align", "space-around", true),
    ("ruby-position", "over", true),
    ("rule-overlap", "row-over-column", false),
    ("scroll-timeline-axis view-timeline-axis", "block", false),
    ("image-orientation", "from-image", true),
    ("transition-behavior", "normal", false),
    ("animation-composition", "replace", false),
    ("box-decoration-break", "slice", false),
];

/// The shorthands told from their longhands, those the bridge does not write itself.
pub(super) const SHORTHANDS: &str = "animation-range contain-intrinsic-size corner-shape corner-top-shape corner-right-shape corner-bottom-shape corner-left-shape corner-block-start-shape corner-block-end-shape corner-inline-start-shape corner-inline-end-shape corner-start-start-shape corner-start-end-shape corner-end-start-shape corner-end-end-shape font-synthesis grid grid-template interest-delay marker mask offset overflow-block overflow-inline position-try row-rule rule rule-width rule-style rule-color rule-break rule-visibility-items column-rule-inset row-rule-inset rule-inset column-rule-inset-cap column-rule-inset-junction row-rule-inset-cap row-rule-inset-junction rule-inset-cap rule-inset-junction column-rule-inset-start column-rule-inset-end row-rule-inset-start row-rule-inset-end rule-inset-start rule-inset-end scroll-timeline text-box text-emphasis timeline-trigger-activation-range timeline-trigger-active-range view-timeline -webkit-mask-box-image -webkit-border-image";

const CORNERS: [&str; 4] = ["corner-top-left-shape", "corner-top-right-shape", "corner-bottom-right-shape", "corner-bottom-left-shape"];

/// The corners a shorthand of `corner-shape`'s gives, in its order.
fn corners(name: &str) -> &'static [usize] {
    match name {
        "corner-shape" => &[0, 1, 2, 3],
        "corner-top-shape" | "corner-block-start-shape" => &[0, 1],
        "corner-right-shape" | "corner-inline-end-shape" => &[1, 2],
        "corner-bottom-shape" | "corner-block-end-shape" => &[3, 2],
        "corner-left-shape" | "corner-inline-start-shape" => &[0, 3],
        "corner-start-start-shape" => &[0],
        "corner-start-end-shape" => &[1],
        "corner-end-end-shape" => &[2],
        "corner-end-start-shape" => &[3],
        _ => &[],
    }
}

/// The longhands `rule-…`, `column-rule-…` and `row-rule-…` stand for: the axes, then what follows `rule`.
fn rule_of(name: &str) -> Option<(&'static [&'static str], &str)> {
    let (axes, rest): (&'static [&'static str], &str) = if let Some(rest) = name.strip_prefix("column-rule") {
        (&["column-rule"], rest)
    } else if let Some(rest) = name.strip_prefix("row-rule") {
        (&["row-rule"], rest)
    } else {
        (&["column-rule", "row-rule"], name.strip_prefix("rule")?)
    };
    (rest.is_empty() || rest.starts_with('-') && rest != "-overlap").then_some((axes, rest))
}

/// The four insets of a rule: of its caps, then of its junctions, at their start and their end.
const INSETS: [&str; 4] = ["-inset-cap-start", "-inset-cap-end", "-inset-junction-start", "-inset-junction-end"];

/// Those a shorthand gives, by what follows its `rule`.
fn insets(rest: &str) -> Option<&'static [usize]> {
    Some(match rest {
        "-inset" => &[0, 1, 2, 3],
        "-inset-cap" => &[0, 1],
        "-inset-junction" => &[2, 3],
        "-inset-start" => &[0, 2],
        "-inset-end" => &[1, 3],
        _ => return None,
    })
}

const RANGES: [&str; 3] = ["animation-range", "timeline-trigger-activation-range", "timeline-trigger-active-range"];

/// Whether a declaration of `short` may say something of `long`, another property.
pub(super) fn gives(short: &str, long: &str) -> bool {
    match short {
        _ if short.starts_with("corner-") => CORNERS.iter().position(|c| *c == long).is_some_and(|at| corners(short).contains(&at)),
        _ if long.contains("-rule") => match (rule_of(short), rule_of(long)) {
            (Some((axes, rest)), Some((axis, of))) => {
                let part = || matches!(of, "-width" | "-style" | "-color");
                axes.contains(&axis[0]) && (rest == of || rest.is_empty() && part() || insets(rest).is_some_and(|given| given.iter().any(|at| INSETS[*at] == of)))
            }
            _ => false,
        },
        "marker" | "interest-delay" | "scroll-timeline" | "view-timeline" | "position-try" | "font-synthesis" | "font-variant" | "-webkit-mask-box-image" => {
            long.starts_with(short) && long.as_bytes().get(short.len()) == Some(&b'-')
        }
        "grid" | "grid-template" => long.starts_with("grid-template-") || short == "grid" && long.starts_with("grid-auto-"),
        "mask" => long == "mask-mode",
        "text-box" => matches!(long, "text-box-trim" | "text-box-edge"),
        "-webkit-app-region" => long == "app-region",
        "-webkit-text-stroke" => matches!(long, "-webkit-text-stroke-width" | "-webkit-text-stroke-color"),
        "border-spacing" => long.starts_with("-webkit-border-") && long.ends_with("-spacing"),
        "offset" => matches!(long, "offset-position" | "offset-path" | "offset-distance" | "offset-rotate" | "offset-anchor"),
        _ => RANGES.contains(&short) && long.starts_with(short),
    }
}

/// What `value`, a declaration of the shorthand `short` in Chromium's writing, gives its longhand `long`; None for its
/// initial value, or for a shorthand that does not give it.
pub(super) fn part_of(short: &str, long: &str, value: &str) -> Option<String> {
    let all = words(value);
    let either = |of: &[&str], at: usize| of.get(at).or(of.first()).map(|w| w.to_string());
    if short.starts_with("corner-") {
        let (at, given) = (CORNERS.iter().position(|c| *c == long)?, corners(short));
        let place = given.iter().position(|c| *c == at)?;
        return all.get(place).or_else(|| all.get(place.wrapping_sub(2))).or(all.first()).map(|w| w.to_string());
    }
    if let (Some((_, rest)), Some((_, of))) = (rule_of(short), rule_of(long)) {
        if let Some(given) = insets(rest) {
            let place = given.iter().position(|at| INSETS[*at] == of)?;
            if rest == "-inset" {
                let halves: Vec<&[&str]> = all.split(|w| *w == "/").collect();
                return either(halves.get(place / 2).or(halves.first())?, place % 2);
            }
            return either(&all, if matches!(rest, "-inset-start" | "-inset-end") { 0 } else { place });
        }
        if !rest.is_empty() {
            return (rest == of).then(|| value.to_string());
        }
        // (One rule, or a list of them: each its width, style and colour.)
        let initial = match of {
            "-width" => "3px",
            "-style" => "none",
            "-color" => "",
            _ => return None,
        };
        let one = |line: &str| words(line).into_iter().find(|w| line_part(w) == of).unwrap_or(initial).to_string();
        let told: Vec<String> = top_level(value, ',')
            .iter()
            .map(|line| match repeated(line) {
                // (`repeat(2, 10px solid, 1px)`: each part of each is.)
                Some((times, lines)) => {
                    let of_each = |line: &str| Some(one(line)).filter(|w| !w.is_empty()).unwrap_or_else(|| "currentcolor".into());
                    format!("repeat({times}, {})", top_level(lines, ',').into_iter().map(of_each).collect::<Vec<_>>().join(", "))
                }
                None => one(line),
            })
            .collect();
        return told.iter().any(|w| !w.is_empty()).then(|| told.join(", "));
    }
    match short {
        "marker" | "-webkit-app-region" => Some(value.to_string()),
        "grid" | "grid-template" => grid_part(long, value),
        "text-box" => {
            let trim = all.iter().find(|w| w.starts_with("trim-") || **w == "none").map(|w| w.to_string());
            let edge: Vec<&str> = all.iter().copied().filter(|w| !w.starts_with("trim-") && !matches!(*w, "none" | "normal")).collect();
            match (long.ends_with("trim"), value) {
                (_, "normal") => None,
                // (An edge alone trims both.)
                (true, _) => trim.or_else(|| Some("trim-both".into())),
                (false, _) => (!edge.is_empty()).then(|| edge.join(" ")),
            }
        }
        "-webkit-text-stroke" => all.into_iter().find(|w| long.ends_with(line_part(w))).map(str::to_string),
        "interest-delay" => either(&all, usize::from(long.ends_with("end"))),
        "border-spacing" => either(&all, usize::from(long.contains("vertical"))),
        "scroll-timeline" | "view-timeline" => {
            let axis = |w: &&str| matches!(*w, "block" | "inline" | "x" | "y");
            let each = top_level(value, ',').into_iter().map(|one| {
                let one = words(one);
                let after = one.iter().skip(1);
                if long.ends_with("-name") {
                    one.first().map_or_else(String::new, |w| w.to_string())
                } else if long.ends_with("-axis") {
                    after.copied().find(|w| axis(w)).unwrap_or("block").to_string()
                } else {
                    let inset: Vec<&str> = after.copied().filter(|w| !axis(w)).collect();
                    if inset.is_empty() { "auto".into() } else { inset.join(" ") }
                }
            });
            Some(each.collect::<Vec<_>>().join(", "))
        }
        "position-try" => {
            let first = all.first()?;
            let ordered = first.starts_with("most-") || *first == "normal";
            match (long.ends_with("order"), ordered) {
                (true, true) => Some(first.to_string()),
                (true, false) => None,
                (false, true) => Some(value[first.len()..].trim().to_string()),
                (false, false) => Some(value.to_string()),
            }
        }
        "font-synthesis" => Some(if all.contains(&long.trim_start_matches("font-synthesis-")) { "auto" } else { "none" }.into()),
        "font-variant" => {
            let own: Vec<&str> = all
                .iter()
                .copied()
                .filter(|w| match long {
                    "font-variant-east-asian" => w.starts_with("jis") || matches!(*w, "simplified" | "traditional" | "full-width" | "proportional-width" | "ruby"),
                    "font-variant-position" => matches!(*w, "sub" | "super"),
                    "font-variant-emoji" => matches!(*w, "text" | "emoji" | "unicode"),
                    "font-variant-alternates" => *w == "historical-forms" || w.contains('('),
                    _ => false,
                })
                .collect();
            (!own.is_empty()).then(|| own.join(" "))
        }
        "offset" => offset_part(long, value),
        "mask" => {
            let mode = |layer: &str| words(layer).into_iter().find(|w| matches!(*w, "alpha" | "luminance")).unwrap_or("match-source").to_string();
            Some(top_level(value, ',').into_iter().map(mode).collect::<Vec<_>>().join(", "))
        }
        // (Its old name fills the middle where it says a slice.)
        "-webkit-mask-box-image" => {
            let part = super::resolved::border_image_part(&long.replace("-webkit-mask-box-image", "border-image"), value)?;
            Some(if long.ends_with("-slice") && !part.contains("fill") { format!("{part} fill") } else { part })
        }
        _ if RANGES.contains(&short) => {
            let each = top_level(value, ',').into_iter().map(|one| {
                let all = words(one);
                // (A trigger's: `normal normal` says its end; `normal` or a length alone leaves it.)
                let alone = short == "timeline-trigger-active-range" && matches!(all[..], [one] if one == "normal" || is_length(one));
                let (start, end) = if alone { (one.trim().to_string(), "auto".into()) } else { range(&all) };
                if long.ends_with("-end") { end } else { start }
            });
            Some(each.collect::<Vec<_>>().join(", "))
        }
        _ => None,
    }
}

/// What `offset` gives one of its longhands: a place, the path, how far along it and how turned, then the anchor.
fn offset_part(long: &str, value: &str) -> Option<String> {
    let sides = top_level(value, '/');
    if long == "offset-anchor" {
        return sides.get(1).map(|anchor| anchor.to_string());
    }
    let all = words(sides.first()?);
    let boxes = |w: &str| w.ends_with("-box");
    let path = |w: &str| w == "none" || boxes(w) || ["ray(", "path(", "url(", "circle(", "ellipse(", "inset(", "polygon(", "rect(", "xywh(", "shape("].iter().any(|f| w.starts_with(f));
    let from = all.iter().position(|w| path(w)).unwrap_or(all.len());
    let to = all.iter().rposition(|w| path(w)).map_or(from, |last| last + 1);
    let turned = |w: &&str| matches!(*w, "auto" | "reverse") || crate::registered::angle(w).is_some() && *w != "0";
    let told: Vec<&str> = match long {
        "offset-position" => all[..from].to_vec(),
        "offset-path" => all[from..to].to_vec(),
        "offset-distance" => all[to..].iter().copied().filter(|w| !turned(w)).collect(),
        _ => all[to..].iter().copied().filter(turned).collect(),
    };
    (!told.is_empty()).then(|| told.join(" "))
}

/// What `grid` or `grid-template` gives one of its longhands (CSS Grid 2 §7.4, §7.8).
fn grid_part(long: &str, value: &str) -> Option<String> {
    let (rows, columns) = match top_level(value, '/')[..] {
        [rows, columns] => (rows, columns),
        [one] => (one, ""),
        _ => return None,
    };
    let flows = |side: &str| words(side).contains(&"auto-flow");
    let string = |w: &&str| w.starts_with(['"', '\'']);
    let areas: Vec<&str> = words(rows).into_iter().filter(string).collect();
    let told = match long {
        "grid-template-areas" => areas.join(" "),
        "grid-auto-flow" => {
            let side = if flows(rows) { rows } else if flows(columns) { columns } else { return None };
            let dense = if words(side).contains(&"dense") { " dense" } else { "" };
            format!("{}{dense}", if flows(columns) { "column" } else { "row" })
        }
        "grid-auto-rows" | "grid-auto-columns" => {
            let side = if long.ends_with("rows") { rows } else { columns };
            if !flows(side) {
                return None;
            }
            words(side).into_iter().filter(|w| !matches!(*w, "auto-flow" | "dense")).collect::<Vec<_>>().join(" ")
        }
        "grid-template-columns" if !flows(columns) => columns.to_string(),
        "grid-template-rows" if areas.is_empty() && !flows(rows) => rows.to_string(),
        "grid-template-rows" if !areas.is_empty() => {
            // (Each string is a row, its height the size after it, or auto.)
            let mut out: Vec<&str> = Vec::new();
            let mut sized = true;
            for word in words(rows) {
                if string(&word) {
                    out.extend((!sized).then_some("auto"));
                    sized = false;
                } else if word.starts_with('[') {
                    out.push(word);
                } else {
                    out.push(word);
                    sized = true;
                }
            }
            out.extend((!sized).then_some("auto"));
            out.join(" ")
        }
        _ => return None,
    };
    (!told.is_empty()).then_some(told)
}

/// The properties of four sides, or of two of a kind, each side said once.
pub(super) fn is_minimal(property: &str) -> bool {
    matches!(property, "text-decoration-inset" | "view-timeline-inset") || property.starts_with("border-image-") || property.starts_with("-webkit-mask-box-image-")
}

/// `10px 10px` as `10px`; four sides as few as say them (`fill` last).
pub(super) fn minimal(all: &[&str]) -> String {
    let (last, mut sides): (Vec<&str>, Vec<&str>) = all.iter().partition(|w| **w == "fill");
    for (count, alike) in [(4, 1), (3, 0), (2, 0)] {
        if sides.len() == count && sides[count - 1] == sides[alike] {
            sides.pop();
        }
    }
    sides.extend(last);
    sides.join(" ")
}

/// How many times, and what, of a `repeat()`.
fn repeated(value: &str) -> Option<(&str, &str)> {
    let (times, what) = value.trim().strip_prefix("repeat(")?.strip_suffix(')')?.split_once(',')?;
    Some((times.trim(), what.trim()))
}

/// Which part of a line a word is.
fn line_part(word: &str) -> &'static str {
    match word {
        "none" | "hidden" | "dotted" | "dashed" | "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => "-style",
        "thin" | "medium" | "thick" => "-width",
        _ if is_length(word) => "-width",
        _ => "-color",
    }
}

fn is_length(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '+')) || ["calc(", "min(", "max(", "clamp("].iter().any(|f| word.starts_with(f))
}

/// The start and the end of `<range> <range>?`, each a word, a length or a word and a length. The end left out is the
/// start's word's, else normal.
fn range(all: &[&str]) -> (String, String) {
    let Some(first) = all.first() else { return Default::default() };
    let named = !is_length(first) && !matches!(*first, "normal" | "auto");
    let taken = if named && all.get(1).is_some_and(|w| is_length(w)) { 2 } else { 1 };
    let end = if all.len() > taken { all[taken..].join(" ") } else if named || *first == "auto" { first.to_string() } else { "normal".into() };
    (all[..taken].join(" "), end)
}

/// A longhand's value, as `tidy` leaves it, in Chromium's writing.
pub(super) fn written(name: &str, value: String) -> String {
    // (`auto` and `normal` say nothing of a trigger.)
    if name == "timeline-trigger" {
        let mut said: Vec<&str> = words(&value).into_iter().filter(|word| !matches!(*word, "auto" | "normal")).collect();
        if said == ["none"] {
            return String::new();
        }
        said.dedup_by(|a, b| a == b && *a == "none");
        return said.join(" ").replace(" ,", ",");
    }
    if name == "timeline-trigger-active-range" {
        return match words(&value)[..] {
            ["auto", "auto"] => "auto".into(),
            ["auto", end] if end != "," => format!("normal {end}"),
            [start, "auto"] => start.into(),
            _ => value,
        };
    }
    if name.starts_with("corner-") {
        let number = match value.as_str() {
            "round" => "1",
            "scoop" => "-1",
            "bevel" => "0",
            "notch" => "-infinity",
            "square" => "infinity",
            "squircle" => "2",
            _ => return value,
        };
        return format!("superellipse({number})");
    }
    value
}

fn pair(a: String, b: String) -> String {
    if a == b { a } else { format!("{a} {b}") }
}

/// `offset` from its longhands' values.
pub fn offset_of(of: &mut dyn FnMut(&str) -> String) -> String {
    together("offset", of)
}

/// A shorthand's value from its longhands', `of` telling each.
pub(super) fn together(name: &str, of: &mut dyn FnMut(&str) -> String) -> String {
    if name.starts_with("corner-") {
        let given: Vec<String> = corners(name).iter().map(|at| of(CORNERS[*at])).collect();
        return match &given[..] {
            [a, b, c, d] if d != b => format!("{a} {b} {c} {d}"),
            [a, b, c, _] if c != a => format!("{a} {b} {c}"),
            [a, b, ..] => pair(a.clone(), b.clone()),
            _ => given.concat(),
        };
    }
    if let Some((axes, rest)) = rule_of(name) {
        let each: Vec<String> = axes.iter().map(|axis| rule_together(axis, rest, of)).collect();
        return if each.iter().all(|one| *one == each[0]) { each[0].clone() } else { String::new() };
    }
    match name {
        "marker" => {
            let [a, b, c] = ["marker-start", "marker-mid", "marker-end"].map(&mut *of);
            if a == b && b == c { a } else { String::new() }
        }
        "contain-intrinsic-size" => pair(of("contain-intrinsic-width"), of("contain-intrinsic-height")),
        "interest-delay" => pair(of("interest-delay-start"), of("interest-delay-end")),
        "overflow-block" => of("overflow-y"),
        "overflow-inline" => of("overflow-x"),
        "text-emphasis" => format!("{} {}", of("text-emphasis-style"), of("text-emphasis-color")),
        "text-box" => match (of("text-box-trim"), of("text-box-edge")) {
            (trim, edge) if trim == "none" && edge == "auto" => "normal".into(),
            (trim, edge) if edge == "auto" => trim,
            (trim, edge) if trim == "trim-both" => edge,
            (trim, edge) => format!("{trim} {edge}"),
        },
        "font-synthesis" => {
            let kept: Vec<&str> = ["weight", "style", "small-caps"].into_iter().filter(|w| of(&format!("font-synthesis-{w}")) == "auto").collect();
            if kept.is_empty() { "none".into() } else { kept.join(" ") }
        }
        "position-try" => match (of("position-try-order"), of("position-try-fallbacks")) {
            (order, fallbacks) if order == "normal" => fallbacks,
            (order, fallbacks) => format!("{order} {fallbacks}"),
        },
        "scroll-timeline" | "view-timeline" => {
            let inset = if name == "view-timeline" { of("view-timeline-inset") } else { "auto".into() };
            let (names, axes) = (of(&format!("{name}-name")), of(&format!("{name}-axis")));
            let others = [(top_level(&axes, ','), "block"), (top_level(&inset, ','), "auto")];
            let line = |(i, one): (usize, &str)| {
                let more = others.iter().filter_map(|(list, initial)| list.get(i % list.len().max(1)).filter(|w| *w != initial));
                [one].into_iter().chain(more.copied()).collect::<Vec<_>>().join(" ")
            };
            top_level(&names, ',').into_iter().enumerate().map(line).collect::<Vec<_>>().join(", ")
        }
        "-webkit-mask-box-image" | "-webkit-border-image" => {
            let longhand = name.strip_prefix("-webkit-border").map_or(name, |_| "border-image");
            let [source, slice, width, outset, repeat] = ["source", "slice", "width", "outset", "repeat"].map(|part| of(&format!("{longhand}-{part}")));
            if source == "none" { source } else { format!("{source} {slice} / {width} / {outset} {repeat}") }
        }
        "offset" => {
            let [position, path, distance, rotate, anchor] = ["position", "path", "distance", "rotate", "anchor"].map(|part| of(&format!("offset-{part}")));
            let position = if position == "normal" { String::new() } else { position + " " };
            let anchor = if anchor == "auto" { String::new() } else { format!(" / {anchor}") };
            format!("{position}{path} {distance} {rotate}{anchor}")
        }
        "grid-template" => {
            let [rows, columns, areas] = ["grid-template-rows", "grid-template-columns", "grid-template-areas"].map(&mut *of);
            if areas == "none" {
                return if rows == "none" && columns == "none" { rows } else { format!("{rows} / {columns}") };
            }
            let sizes = words(&rows).into_iter().map(str::to_string).chain(std::iter::repeat("auto".into()));
            let each = words(&areas).into_iter().zip(sizes).map(|(area, size)| if size == "auto" { area.to_string() } else { format!("{area} {size}") });
            let rows = each.collect::<Vec<_>>().join(" ");
            if columns == "none" { rows } else { format!("{rows} / {columns}") }
        }
        "grid" => ["grid-template-rows", "grid-template-columns", "grid-template-areas", "grid-auto-flow", "grid-auto-rows", "grid-auto-columns"].map(&mut *of).join(" / "),
        "mask" => mask_together(of),
        "timeline-trigger-active-range" => {
            let (start, end) = (of("timeline-trigger-active-range-start"), of("timeline-trigger-active-range-end"));
            let ends = top_level(&end, ',');
            let one = |(i, start): (usize, &str)| match (start, ends.get(i % ends.len().max(1)).copied().unwrap_or("auto")) {
                (start, "auto") => start.to_string(),
                ("auto", end) => format!("normal {end}"),
                (start, end) if end == range(&words(start)).1 && end != "normal" => start.to_string(),
                (start, end) => format!("{start} {end}"),
            };
            top_level(&start, ',').into_iter().enumerate().map(one).collect::<Vec<_>>().join(", ")
        }
        _ if RANGES.contains(&name) => {
            let (start, end) = (of(&format!("{name}-start")), of(&format!("{name}-end")));
            let ends = top_level(&end, ',');
            let one = |(i, start): (usize, &str)| {
                let end = ends.get(i % ends.len().max(1)).copied().unwrap_or("normal");
                if end == range(&words(start)).1 { start.to_string() } else { format!("{start} {end}") }
            };
            top_level(&start, ',').into_iter().enumerate().map(one).collect::<Vec<_>>().join(", ")
        }
        _ => String::new(),
    }
}

/// `column-rule` or `row-rule` (`rest` empty), or one of the shorthands named after it.
fn rule_together(axis: &str, rest: &str, of: &mut dyn FnMut(&str) -> String) -> String {
    let mut inset = |at: usize| of(&format!("{axis}{}", INSETS[at]));
    match insets(rest) {
        Some(&[a, b]) => return pair(inset(a), inset(b)),
        Some(_) => {
            // (One where all four are, each of them else.)
            let [a, b, c, d] = [0, 1, 2, 3].map(inset);
            return if a == b && b == c && c == d { a } else { format!("{a} {b} / {c} {d}") };
        }
        None if !rest.is_empty() => return of(&format!("{axis}{rest}")),
        None => {}
    }
    let parts = ["-width", "-style", "-color"].map(|part| of(&format!("{axis}{part}")));
    let lists = parts.each_ref().map(|list| top_level(list, ','));
    let line = |i: usize| {
        let given: Vec<&str> = lists.iter().filter_map(|list| list.get(i % list.len().max(1)).copied()).collect();
        let said = |words: &mut dyn Iterator<Item = &str>| words.filter(|w| *w != "none").collect::<Vec<_>>().join(" ");
        // (A repeated one: the others are repeated with it.)
        match given.iter().find_map(|part| repeated(part)) {
            Some((times, _)) => format!("repeat({times}, {})", said(&mut given.iter().map(|part| repeated(part).map_or(*part, |(_, one)| one)))),
            None => said(&mut given.iter().copied()),
        }
    };
    (0..lists.iter().map(Vec::len).max().unwrap_or(0)).map(line).collect::<Vec<_>>().join(", ")
}

/// `mask`: each layer's picture, then what is not initial of the rest.
fn mask_together(of: &mut dyn FnMut(&str) -> String) -> String {
    let parts = ["mask-image", "mask-position", "mask-size", "mask-repeat", "mask-origin", "mask-clip", "mask-composite", "mask-mode"].map(&mut *of);
    let lists = parts.each_ref().map(|list| top_level(list, ','));
    let layer = |i: usize| {
        let [image, position, size, repeat, origin, clip, composite, mode] = lists.each_ref().map(|list| list.get(i % list.len().max(1)).copied().unwrap_or(""));
        let mut out: Vec<String> = Vec::new();
        out.extend((image != "none").then(|| image.to_string()));
        if position != "0% 0%" || size != "auto" {
            out.push(if size == "auto" { position.to_string() } else { format!("{position} / {size}") });
        }
        out.extend((repeat != "repeat").then(|| repeat.to_string()));
        if clip == "no-clip" && origin == "border-box" {
            out.push(clip.to_string());
        } else if origin != "border-box" || clip != "border-box" {
            out.push(origin.to_string());
            out.extend((clip != origin).then(|| clip.to_string()));
        }
        out.extend((composite != "add").then(|| composite.to_string()));
        out.extend((mode != "match-source").then(|| mode.to_string()));
        if out.is_empty() { image.to_string() } else { out.join(" ") }
    };
    (0..lists.iter().map(Vec::len).max().unwrap_or(1)).map(layer).collect::<Vec<_>>().join(", ")
}
