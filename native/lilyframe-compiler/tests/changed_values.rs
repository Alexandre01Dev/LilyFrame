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

/// The colours a host does not move by itself: one side's of a border, a border's that is not one solid line, those not of
/// the old notations (mixed in Oklab, `data/animated_values.txt`). It has the others.
#[test]
fn a_colour_is_moved_by_declarations_where_its_host_has_no_field_for_it() {
    let started = |css: &str| {
        let mut p = page(css, "");
        let (_, over) = found(&p, "");
        p.apply_states(Some(over), None, None, false);
        let mut all: Vec<String> = p.take_changes().into_iter().map(|c| format!("{} {} {}", c.property, c.before, c.after)).collect();
        all.sort();
        all
    };
    let (red, blue) = ("rgb(255, 0, 0)", "rgb(0, 0, 255)");
    let none: [String; 0] = [];
    // The whole border, by the host; one side of it, or a transition of one side.
    assert_eq!(started("#c { transition: border-color 1s; border: 1px solid red } #c:hover { border-color: blue }"), none);
    assert_eq!(started("#c { transition: border-color 1s; border-bottom: 1px solid red } #c:hover { border-bottom-color: blue }"), none);
    assert_eq!(started("#c { transition: border-color 1s; border: 1px solid red } #c:hover { border-top-color: blue }"), [format!("border-top-color {red} {blue}")]);
    assert_eq!(started("#c { transition: border-top-color 1s; border: 1px solid red } #c:hover { border-color: blue }"), [format!("border-top-color {red} {blue}")]);
    let dashed = started("#c { transition: border-color 1s; border: 1px dashed red } #c:hover { border-color: blue }");
    assert_eq!(dashed, ["bottom", "left", "right", "top"].map(|side| format!("border-{side}-color {red} {blue}")));
    // The text's and the background's, once one end is of the new notations.
    assert_eq!(started("#c { transition: all 1s; color: red; background: red } #c:hover { color: blue; background: blue }"), none);
    assert_eq!(started("#c { transition: all 1s; color: red; background: red } #c:hover { color: oklch(0.5 0.1 120); background: blue }"), [format!("color {red} oklch(0.5 0.1 120)")]);
    assert_eq!(started("#c { transition: background 1s; background: oklch(0.5 0.1 120) } #c:hover { background: blue }"), [format!("background-color oklch(0.5 0.1 120) {blue}")]);
}

/// A script that gives a page its first colour of the new notations: what it goes from is what was drawn.
#[test]
fn the_first_colour_of_the_new_notations_starts_from_what_was_drawn() {
    let mut p = page("#c { transition: all 1s; color: red; background-color: lime }", "");
    let (element, _) = found(&p, "");
    p.dom[element].set_attr("style", "color: oklch(0.5 0.1 120); background-color: oklch(0.5 0.1 120)".into());
    let mut changes = lilyframe_compiler::compiler::DomChanges::default();
    changes.attributes.insert(element);
    changes.note_previous(element, "style", None);
    p.restructure(&changes).expect("a change");
    let mut told: Vec<_> = p.take_changes().into_iter().map(|c| (c.property, c.before)).collect();
    told.sort();
    assert_eq!(told, [("background-color".to_string(), "rgb(0, 255, 0)".to_string()), ("color".to_string(), "rgb(255, 0, 0)".to_string())]);
}

/// A page that changes the colours of many elements at once has them moved by its host.
#[test]
fn a_page_that_goes_dark_moves_no_colour_by_declarations() {
    let mut p = page("i { transition: color 1s; color: oklch(0.5 0.1 120) } #c:hover i { color: oklch(0.8 0.1 120) }", &"<i>x</i>".repeat(200));
    let (_, over) = found(&p, "");
    p.apply_states(Some(over), None, None, false);
    assert_eq!(p.take_changes().len(), 64);
}

/// A registered custom property a transition names, or `all` where the element declares it (CSS Properties and Values API
/// 1 §6.2): moved from its value of before to that of now, drawn where something reads it, told to scripts alone (its
/// name after `TOLD`) where nothing does. One that is not registered changes at once.
#[test]
fn a_registered_custom_property_transitions() {
    let started = |css: &str| {
        let typed = "@property --c { syntax: '<color>'; inherits: false; initial-value: red } @property --l { syntax: '<length>'; inherits: true; initial-value: 1px }";
        let mut p = page(&format!("{typed} {css}"), "<i>x</i>");
        let (_, over) = found(&p, "");
        p.apply_states(Some(over), None, None, false);
        p.take_changes().into_iter().map(|c| format!("{} {} {}", c.property, c.before, c.after)).collect::<Vec<_>>()
    };
    let none: [String; 0] = [];
    let (red, lime) = ("rgb(255, 0, 0)", "rgb(0, 255, 0)");
    let read = started("#c { --c: red; background: var(--c); transition: --c 1s } #c:hover { --c: lime }");
    assert_eq!(read.iter().filter(|c| c.starts_with("--c")).collect::<Vec<_>>(), [&format!("--c {red} {lime}")]);
    assert_eq!(started("#c { --c: red; transition: --c 1s } #c:hover { --c: lime }"), [format!("\u{2}--c {red} {lime}")]);
    // From its initial value; of `all`; read by an element under it.
    assert_eq!(started("#c { transition: --c 1s } #c:hover { --c: lime }"), [format!("\u{2}--c {red} {lime}")]);
    assert_eq!(started("#c { --l: 2px; transition: all 1s } #c:hover { --l: 4px } i { margin-left: var(--l) }"), ["--l 2px 4px"]);
    // An `<integer>` is whole on its way, the nearest, away from 0 halfway.
    let whole = |from: &str, to: &str, p: f64| between("--n", &format!("\u{3}{from}"), &format!("\u{3}{to}"), p);
    assert_eq!([whole("0", "10", 0.25), whole("0", "-10", 0.25), whole("0 4", "-10 9", 0.25)].map(Option::unwrap), ["3", "-3", "-3 5"]);
    assert_eq!(between("--n", "0", "10", 0.25).as_deref(), Some("2.5"));
    // Not named, not registered, the same.
    assert_eq!(started("#c { --c: red; transition: color 1s } #c:hover { --c: lime }"), none);
    assert_eq!(started("#c { --z: red; transition: --z 1s } #c:hover { --z: lime }"), none);
    assert_eq!(started("#c { --c: red; transition: --c 1s } #c:hover { --c: rgb(255 0 0) }"), none);
}

/// `display` turned to `none` where its transition is `allow-discrete` (CSS Transitions 2 §3.1): the box stays as it was
/// while the host moves it, and goes when the host says so.
#[test]
fn an_element_hides_when_its_transition_of_display_is_over() {
    let shown = |p: &CompiledPage| {
        let nodes = p.tree.descendants_and_self(p.root.expect("a page"));
        nodes.into_iter().find(|&n| p.tree[n].name.as_deref() == Some("c")).is_some_and(|n| p.tree[n].style.display != lilyframe_compiler::ui::UiDisplay::None)
    };
    let hidden = |css: &str| {
        let mut p = page(css, "");
        let (_, over) = found(&p, "");
        p.apply_states(Some(over), None, None, false);
        let changes: Vec<_> = p.take_changes().into_iter().map(|c| (c.property, c.before, c.after)).collect();
        (p, over, changes)
    };
    let (mut p, over, changes) = hidden("#c { display: flex; transition: opacity 1s, display 1s allow-discrete } #c:hover { display: none; opacity: 0 }");
    assert_eq!(changes, [("display".to_string(), "flex".to_string(), "none".to_string())]);
    assert!(shown(&p), "shown until its transition is over");
    p.animate_declarations(vec![Moment { node: over, transitions: vec![("display".into(), "flex".into())], ..Default::default() }]);
    assert!(shown(&p));
    p.animate_declarations(vec![Moment { node: over, ..Default::default() }]);
    assert!(!shown(&p), "hidden once it is");
    // At once without `allow-discrete`, without a duration, or where another property is named.
    for css in ["transition: display 1s", "transition: display 0s allow-discrete", "transition: opacity 1s allow-discrete"] {
        let (p, _, changes) = hidden(&format!("#c {{ {css} }} #c:hover {{ display: none }}"));
        assert!(changes.is_empty() && !shown(&p), "{css}: {changes:?}");
    }
}

/// An animation that hides its element goes on, and may show it again: its element keeps it while it is hidden by nothing
/// else.
#[test]
fn an_animation_that_hides_its_element_goes_on() {
    let mut p = page("#c { animation: gone 1s both } @keyframes gone { to { display: none } }", "");
    let (_, node) = found(&p, "");
    let animated = |p: &CompiledPage| {
        let nodes = p.tree.descendants_and_self(p.root.expect("a page"));
        let node = nodes.into_iter().find(|&n| p.tree[n].name.as_deref() == Some("c")).expect("its node");
        (p.tree[node].style.display == lilyframe_compiler::ui::UiDisplay::None, p.tree[node].motion.as_ref().and_then(|m| m.animations.as_ref()).map_or(0, Vec::len))
    };
    assert_eq!(animated(&p), (false, 1));
    p.animate_declarations(vec![Moment { node, animations: vec![("display".into(), "none".into())], ..Default::default() }]);
    assert_eq!(animated(&p), (true, 1), "hidden, its animation kept");
    p.animate_declarations(vec![Moment { node, ..Default::default() }]);
    assert_eq!(animated(&p), (false, 1), "shown again");
}

/// Between a size keyword and a length (CSS Values 5 §10.4), where `interpolate-size: allow-keywords` or a `calc-size()`
/// says so: a `calc-size()` of the keyword; not otherwise, nor between two keywords.
#[test]
fn a_size_moves_between_a_keyword_and_a_length_where_its_page_says_so() {
    let started = |css: &str| {
        let mut p = page(css, "");
        let (_, over) = found(&p, "");
        p.apply_states(Some(over), None, None, false);
        p.take_changes().into_iter().map(|c| format!("{} {} {}", c.property, c.before, c.after)).collect::<Vec<_>>()
    };
    let none: [String; 0] = [];
    let to_auto = "#c { height: 0; transition: height 1s } #c:hover { height: auto }";
    assert_eq!(started(to_auto), none);
    assert_eq!(started(&format!(":root {{ interpolate-size: allow-keywords }} {to_auto}")), ["height 0px auto"]);
    assert_eq!(started("#c { height: 0; transition: height 1s } #c:hover { height: calc-size(auto, size) }"), ["height 0px calc-size(auto, size)"]);
    assert_eq!(started(":root { interpolate-size: allow-keywords } #c { width: 10px; transition: all 1s } #c:hover { width: 20px }"), none, "the host's");
    assert_eq!(started(":root { interpolate-size: allow-keywords } #c { width: min-content; transition: all 1s } #c:hover { width: max-content }").iter().filter(|c| c.starts_with("width")).filter(|c| {
        let ends: Vec<&str> = c.split(' ').skip(1).collect();
        between("width", ends[0], ends[1], 0.5).is_some()
    }).count(), 0);
    let half = |from: &str, to: &str| between("height", from, to, 0.5);
    assert_eq!(half("0px", "auto").as_deref(), Some("calc-size(auto, size * 0.5 + 0px)"));
    assert_eq!(half("auto", "40px").as_deref(), Some("calc-size(auto, size * 0.5 + 20px)"));
    assert_eq!(half("fit-content", "50%").as_deref(), Some("calc-size(fit-content, size * 0.5 + 0px + 25%)"));
    assert_eq!(half("calc-size(auto, size * 0.5 + 10px)", "auto").as_deref(), Some("calc-size(auto, size * 0.75 + 5px)"));
    assert_eq!(half("auto", "min-content"), None);
}

/// The colour of one side of a border, of an element that gets its transition with the change: from what was drawn.
#[test]
fn a_side_starts_from_what_was_drawn_where_its_transition_comes_with_it() {
    let started = |css: &str| {
        let mut p = page(css, "");
        let (_, over) = found(&p, "");
        p.apply_states(Some(over), None, None, false);
        p.take_changes().into_iter().map(|c| format!("{} {} {}", c.property, c.before, c.after)).collect::<Vec<_>>()
    };
    let moved = "border-top-color rgb(255, 0, 0) rgb(0, 0, 255)";
    assert_eq!(started("#c { border: 2px solid lime; border-top-color: red; transition: border-top-color 1s } #c:hover { border-top-color: blue }"), [moved]);
    assert_eq!(started("#c { border: 2px solid lime; border-top-color: red } #c:hover { border-top-color: blue; transition: border-top-color 1s }"), [moved]);
    assert_eq!(started("#c { border: 2px solid red } #c:hover { border-top-color: blue; transition: border-top-color 1s }"), [moved]);
}
