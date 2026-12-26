//! What a change of a page starts a transition of, among the properties a host moves by declarations of the moment
//! (`CompiledPage::take_changes`): from which value to which, and what it gives three seconds into ten, as Chromium 152
//! has it (`data/changed_values.txt`: the page's rules, what its box holds, what is read (the element, its pseudo-element,
//! the property), the properties `getAnimations` listed, the value `getComputedStyle` said as the change was made and at
//! 3 s of a linear transition of 10 s, 24 December 2026). The change is the pointer coming over the box.

use lilyframe_compiler::compiler::{between, compile, CompileOptions, CompiledPage, Moment};
use lilyframe_compiler::html::ElementId;
use lilyframe_compiler::node::NodeId;

const CHANGES: &str = include_str!("data/changed_values.txt");

fn page(css: &str, held: &str) -> CompiledPage {
    let html = format!("<!doctype html><meta charset=utf-8><style>{css}</style><body><div id=c>x{held}</div>");
    let mut p = compile(&html, CompileOptions { viewport_width: 1280.0, viewport_height: 720.0, states: true, best_effort: true, keep_compilation: true, ..Default::default() });
    p.set_restructures(true);
    p.set_holds_visibility(true);
    p
}

/// The element `read` names in the box, and its node.
fn found(p: &CompiledPage, read: &str) -> (ElementId, NodeId) {
    let nodes = p.tree.descendants_and_self(p.root.expect("a page"));
    let is = |n: &NodeId| {
        let node = &p.tree[*n];
        if read.is_empty() { node.name.as_deref() == Some("c") } else { node.tag.as_deref() == Some(read) }
    };
    let node = nodes.into_iter().find(is).expect("its box");
    (p.element_of_node(node).expect("its element"), node)
}

/// A value without the percentages of nothing Chromium writes where the other end of the transition has some.
fn plain(value: &str) -> String {
    let mut value = value.to_string();
    while let Some(at) = value.find("calc(0% + ") {
        let end = at + value[at..].find(')').expect("its end");
        value.replace_range(end..=end, "");
        value.replace_range(at..at + 10, "");
    }
    let value: String = value.split_inclusive([' ', '(', ')']).map(|w| if w.trim_end_matches([' ', ')']) == "0%" { w.replace("0%", "0px") } else { w.into() }).collect();
    value.replace("inset(0px 0px)", "inset(0px)")
}

/// The numbers of a value, and the value without them.
fn numbers(value: &str) -> (String, Vec<f64>) {
    let (mut text, mut all) = (String::new(), Vec::new());
    for word in value.split_inclusive([' ', '(', ')', ',', '%']) {
        let end = word.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '-')).unwrap_or(word.len());
        match word[..end].parse::<f64>() {
            Ok(n) => {
                all.push(n);
                text.push('#');
                text.push_str(&word[end..]);
            }
            Err(_) => text.push_str(word),
        }
    }
    (text, all)
}

fn near(a: &str, b: &str) -> bool {
    let ((a, x), (b, y)) = (numbers(&plain(a)), numbers(&plain(b)));
    a == b && x.len() == y.len() && x.iter().zip(&y).all(|(x, y)| (x - y).abs() <= f64::max(0.02, x.abs() * 1e-3))
}

/// Read otherwise than Chromium's: the host moves it, or the easing is not linear.
const APART: &[&str] = &["radius pixels", "easing past", "delay", "delay before", "decoration of color"];

#[test]
fn a_change_starts_what_chromium_starts() {
    let mut wrong = Vec::new();
    let mut read = 0;
    for row in CHANGES.lines().map(|l| l.split('\t').collect::<Vec<_>>()) {
        let [name, css, held, inside, pseudo, property, started, at_first, later] = row[..] else { panic!("{row:?}") };
        if APART.contains(&name) {
            continue;
        }
        read += 1;
        let mut p = page(css, held);
        let (_, over) = found(&p, "");
        assert!(p.take_changes().is_empty(), "{name}: a first style starts nothing");
        p.apply_states(Some(over), None, None, false);
        let changes = p.take_changes();
        let runs: Vec<_> = changes.iter().filter(|c| between(&c.property, &c.before, &c.after, 0.5).is_some()).collect();
        // (Chromium gives both axes of a mask's position and of a table's spacing apart.)
        let named = |c: &str| started.split(' ').any(|s| s == c || s.contains(&format!("{c}-x")) || c == "border-spacing" && s.contains("horizontal-spacing"));
        for c in runs.iter().filter(|c| !named(&c.property)) {
            wrong.push(format!("{name}: {} starts, from {} to {}", c.property, c.before, c.after));
        }
        let pseudo = pseudo.strip_prefix("::");
        for (progress, expected) in [(0.0, at_first), (0.3, later)] {
            let mut nodes: Vec<NodeId> = runs.iter().map(|c| c.node).collect();
            nodes.dedup();
            let moment = |node: NodeId| {
                let transitions = runs.iter().filter(|c| c.node == node).filter_map(|c| Some((c.property.clone(), between(&c.property, &c.before, &c.after, progress)?))).collect();
                Moment { node, transitions, ..Default::default() }
            };
            p.animate_declarations(nodes.into_iter().map(moment).collect());
            assert!(p.take_changes().is_empty(), "{name}: a moment of a transition is no change of the page");
            let (element, _) = found(&p, inside);
            let value = p.resolved_style(element, pseudo, None, Some(property)).and_then(|mut all| all.pop()).map_or("(none)".into(), |(_, value)| value);
            if !near(&value, expected) {
                wrong.push(format!("{name}: {property} at {progress}\n    Chromium {expected}\n    here     {value}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {read} differ:\n{}", wrong.len(), wrong.join("\n"));
}

/// Its values of before, whatever moment of a transition is drawn: turned back, it goes from where it is to where it
/// was; and what a transition gives wins over an important declaration.
#[test]
fn a_change_during_a_transition_starts_from_its_moment() {
    let mut p = page("#c { transition: all 10s linear; filter: blur(0px) !important } #c:hover { filter: blur(10px) !important }", "");
    let (element, over) = found(&p, "");
    let value = |p: &mut CompiledPage| p.resolved_style(element, None, None, Some("filter")).and_then(|mut all| all.pop()).map(|(_, value)| value);
    let one = |p: &mut CompiledPage| match &p.take_changes()[..] {
        [c] => (c.before.clone(), c.after.clone()),
        other => panic!("{other:?}"),
    };
    p.apply_states(Some(over), None, None, false);
    assert_eq!(one(&mut p), ("blur(0px)".into(), "blur(10px)".into()));
    p.animate_declarations(vec![Moment { node: over, transitions: vec![("filter".into(), "blur(5px)".into())], ..Default::default() }]);
    assert_eq!(value(&mut p).as_deref(), Some("blur(5px)"));
    p.apply_states(None, None, None, false);
    assert_eq!(one(&mut p), ("blur(5px)".into(), "blur(0px)".into()));
    assert_eq!(value(&mut p).as_deref(), Some("blur(5px)"), "drawn as it was until its host says");
    p.animate_declarations(vec![Moment { node: over, ..Default::default() }]);
    assert_eq!(value(&mut p).as_deref(), Some("blur(0px)"));
}
