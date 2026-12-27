//! What an animation gives its element 30 % of the way between two values of a property (`compiler::between`), as Chromium
//! 152 computes it (`data/animated_values.txt`: the property, its two values, the element's other declarations, what
//! `getComputedStyle` said of `animation: x 10s linear -3s paused`, 24 December 2026; then the longhand read here of a
//! shorthand, and its value before the layout where Chromium gave the one used: `width: calc(15% + 7px)`, not 196.594px).

use lilyframe_compiler::html::ElementId;
use lilyframe_compiler::motion::{css_value_in, fields_of};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage, Moment};

const PAIRS: &str = include_str!("data/animated_values.txt");

/// A page with an element for each of `pairs` (a property, its two values, other declarations), its animation at rest
/// 30 % of the way, and each element with its node.
fn page(pairs: &[[&str; 4]]) -> (CompiledPage, Vec<(ElementId, NodeId)>) {
    let mut css = String::new();
    let mut body = String::new();
    for (i, [property, from, to, other]) in pairs.iter().enumerate() {
        css.push_str(&format!(
            "@keyframes k{i} {{ from {{ {property}: {from} }} to {{ {property}: {to} }} }} #e{i} {{ animation: k{i} 10s linear -3s paused; color: rgb(10, 20, 30); width: 200px; height: 100px; {other} }}\n"
        ));
        body.push_str(&format!("<div id=e{i}>x</div>"));
    }
    let html = format!("<!doctype html><meta charset=utf-8><style>{css}</style><body>{body}");
    let p = compile(&html, CompileOptions { viewport_width: 1280.0, viewport_height: 720.0, states: true, best_effort: true, keep_compilation: true, ..Default::default() });
    let named = |i: usize| {
        let name = format!("e{i}");
        let node = p.tree.descendants_and_self(p.root.expect("a page")).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(&name)).expect("its box");
        (p.element_of_node(node).expect("its element"), node)
    };
    let elements = (0..pairs.len()).map(named).collect();
    (p, elements)
}

/// The numbers of a value, and the value without them.
fn numbers(value: &str) -> (String, Vec<f64>) {
    let (mut text, mut all, mut rest) = (String::new(), Vec::new(), value);
    while let Some(c) = rest.chars().next() {
        let starts = |s: &str| s.starts_with(|c: char| c.is_ascii_digit()) || s.starts_with('.');
        let signed = c == '-' && starts(&rest[1..]);
        let end = usize::from(signed) + rest[usize::from(signed)..].find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len() - usize::from(signed));
        let end = match rest[end..].strip_prefix("e-").map(|power| power.len() - power.trim_start_matches(|c: char| c.is_ascii_digit()).len()) {
            Some(digits) if digits > 0 && (signed || starts(rest)) => end + 2 + digits,
            _ => end,
        };
        if (signed || starts(rest)) && let Ok(n) = rest[..end].parse::<f64>() {
            text.push('#');
            all.push(n);
            rest = &rest[end..];
        } else {
            text.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    (text, all)
}

fn near(a: &str, b: &str) -> bool {
    let ((a, x), (b, y)) = (numbers(a), numbers(b));
    a == b && x.len() == y.len() && x.iter().zip(&y).all(|(x, y)| (x - y).abs() <= f64::max(0.02, x.abs() * 1e-3))
}

/// Those that are not as Chromium's yet, by their property and first value; one that comes right fails until it is taken off.
const LEFT: &[(&str, &str, &str)] = &[
    ("clip-path", "circle(closest-side)", "the first until halfway here and there: Chromium leaves out the size a circle has anyway"),
    ("background-image", "conic-gradient(from 0deg, red, blue)", "the same: it leaves out `from 0deg`"),
    ("height", "0px", "to `auto`, by `interpolate-size`"),
];

#[test]
fn values_on_the_way_are_chromiums() {
    let rows: Vec<Vec<&str>> = PAIRS.lines().map(|l| l.split('\t').collect()).collect();
    let pairs: Vec<[&str; 4]> = rows.iter().map(|r| [r[0], r[1], r[2], r[3]]).collect();
    let (mut p, elements) = page(&pairs);
    let mut wrong = Vec::new();
    for (row, &(element, node)) in rows.iter().zip(&elements) {
        let [property, expected] = [row[5], row[6]];
        let animations = p.tree[node].motion.as_ref().and_then(|m| m.animations.clone()).unwrap_or_default();
        let given: Vec<(String, String)> = animations.iter().flat_map(|a| &a.discrete).filter(|d| d.told().is_none()).filter_map(|d| Some((d.property.clone(), d.at(0.3, None)?))).collect();
        p.animate_declarations(vec![Moment { node, animations: given.clone(), ..Default::default() }]);
        // (A matrix's percentages are of the box: 200 by 100 there.)
        let size = (property == "transform").then_some([200.0, 100.0]);
        let moves = |a: &&lilyframe_compiler::motion::Animation| a.fields & fields_of(property) != 0 && !given.iter().any(|(p, _)| p == property);
        let moved = animations.iter().filter(moves).find_map(|a| css_value_in(property, &a.at(0.3), a.transform_over(0.3, false, None).as_ref(), size));
        // (What scripts alone are told of, `Discrete::told`.)
        let told = animations.iter().flat_map(|a| &a.discrete).find(|d| d.told() == Some(property)).and_then(|d| d.at(0.3, None));
        let value = told.or(moved).unwrap_or_else(|| {
            p.resolved_style(element, None, None, Some(property)).and_then(|mut all| all.pop()).map_or("(none)".into(), |(_, value)| value)
        });
        let left = LEFT.iter().any(|l| l.0 == row[0] && l.1 == row[1]) && (row[0] != "height" || row[2] == "auto");
        if near(&value, expected) == left {
            wrong.push(format!("{}: {} -> {} ({})\n    Chromium {expected}\n    here     {value}", row[0], row[1], row[2], row[3]));
        }
    }
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
}
