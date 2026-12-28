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

/// What has nothing between its values moves halfway where its transition is `allow-discrete` (CSS Transitions 2 §3): told
/// with what the host is to call it; not without that, not a property no transition is of, and what has values between them
/// as ever.
#[test]
fn a_value_with_nothing_between_flips_halfway_where_its_transition_lets_it() {
    use lilyframe_compiler::motion::FLIPS;
    let changes = |css: &str| {
        let mut p = page(css, "");
        let (_, over) = found(&p, "");
        assert!(p.take_changes().is_empty());
        p.apply_states(Some(over), None, None, false);
        // (What its host has something to show of.)
        let moves = |c: &lilyframe_compiler::compiler::Change| c.property.starts_with(FLIPS) || between(&c.property, &c.before, &c.after, 0.5).is_some();
        let mut all: Vec<String> = p.take_changes().into_iter().filter(moves).map(|c| format!("{} {} > {}", c.property, c.before, c.after)).collect();
        all.sort();
        all
    };
    let flips = |name: &str, spec: &str| format!("{FLIPS}{name}{FLIPS}{spec}");
    assert_eq!(changes("#c { transition: 1s allow-discrete; text-align: left } #c:hover { text-align: center }"), [format!("{} left > center", flips("text-align", "all"))]);
    assert_eq!(
        changes("#c { transition: overflow 1s allow-discrete; overflow: hidden } #c:hover { overflow: scroll }"),
        [format!("{} hidden > scroll", flips("overflow-x", "overflow")), format!("{} hidden > scroll", flips("overflow-y", "overflow"))]
    );
    for none in [
        "#c { transition: 1s; text-align: left } #c:hover { text-align: center }",
        "#c { transition: 0s allow-discrete; text-align: left } #c:hover { text-align: center }",
        "#c { transition: color 1s allow-discrete; text-align: left } #c:hover { text-align: center }",
        "#c { transition: 1s allow-discrete; writing-mode: horizontal-tb } #c:hover { writing-mode: vertical-rl }",
        "#c { transition: 1s allow-discrete; columns: auto } #c:hover { column-count: 1 }",
    ] {
        assert!(changes(none).is_empty(), "{none}: {:?}", changes(none));
    }
    assert_eq!(changes("#c { transition: 1s allow-discrete; filter: blur(1px) } #c:hover { filter: blur(3px) }"), ["filter blur(1px) > blur(3px)"]);
}

/// The first colour of a page in one of the notations with a space of their own, that a change brings: its transition starts
/// from the colour there was, on an element that holds no text too.
#[test]
fn a_transition_to_the_first_wide_color_of_a_page_starts_from_the_color_before() {
    let mut p = page("#c { color: rgb(0, 128, 0); transition: color 10s linear } #c b { display: block }", "<b></b>");
    let (element, _) = found(&p, "");
    p.restyle_attributes(&[(element, "style".into(), Some("color: oklch(0.7 0.2 50)".into()))]).expect("in place");
    let changes: Vec<_> = p.take_changes().into_iter().map(|c| c.before).collect();
    assert!(!changes.is_empty() && changes.iter().all(|before| !before.contains("0, 0, 0")), "{changes:?}");
    // One that no box says, once the page has another too.
    let mut p = page("#c { outline-color: rgb(0, 100, 0); transition: outline-color 10s linear } #c b { display: block }", "<b></b>");
    let (element, _) = found(&p, "");
    let (inner, _) = found(&p, "b");
    p.restyle_attributes(&[(inner, "style".into(), Some("color: lab(50 30 40)".into()))]).expect("in place");
    p.restyle_attributes(&[(element, "style".into(), Some("outline-color: oklch(0.7 0.2 50)".into()))]).expect("in place");
    let changes: Vec<_> = p.take_changes().into_iter().map(|c| (c.property, c.before)).collect();
    assert_eq!(changes, [("outline-color".to_string(), "rgb(0, 100, 0)".to_string())]);
}

/// A transition that flips, which a script's own style gives an element: from what it declared before, on a page without any.
#[test]
fn a_flip_that_a_script_brings_starts_from_what_was_there() {
    use lilyframe_compiler::motion::FLIPS;
    let mut p = page("#c { text-align: left }", "x");
    let (element, _) = found(&p, "");
    p.restyle_attributes(&[(element, "style".into(), Some("transition: 1s allow-discrete; text-align: center".into()))]).expect("in place");
    let changes: Vec<_> = p.take_changes().into_iter().filter(|c| c.property.starts_with(FLIPS) && c.property.contains("text-align")).map(|c| (c.before, c.after)).collect();
    assert_eq!(changes, [("left".to_string(), "center".to_string())]);
}

/// An element an inline svg draws has transitions too, in its svg's picture: what a script or a state changes of it is told as its
/// svg's, under its own name; what they give it at a moment is drawn over all of its own, and goes with them.
#[test]
fn what_an_inline_svg_draws_has_transitions() {
    use lilyframe_compiler::motion::{part_of, PART};
    let css = "#c rect { fill: rgb(1, 2, 3); cx: 0px; transition: fill 10s linear, transform 1s } #c circle { fill: rgb(9, 9, 9) } svg { display: block }";
    let mut p = page(css, "<svg width=20 height=20><g><rect width=10 height=10 /></g><circle r=5 /></svg>");
    let of = |p: &CompiledPage, tag: &str| (0..p.dom.nodes.len()).find(|&e| p.dom[e].tag.as_str() == tag).unwrap();
    let (rect, circle, svg) = (of(&p, "rect"), of(&p, "circle"), found(&p, "svg").1);
    let mut change = |p: &mut CompiledPage, element: ElementId, style: &str| {
        p.restyle_attributes(&[(element, "style".into(), Some(style.into()))]).expect("in place");
        p.take_changes().into_iter().map(|c| (c.node, c.property, c.before, c.after)).collect::<Vec<_>>()
    };
    let fill = format!("{PART}{rect}{PART}fill");
    assert_eq!(part_of(&fill), Some((rect, "fill")));
    let told = change(&mut p, rect, "fill: oklch(0.7 0.1 200)");
    assert_eq!(told, [(svg, fill.clone(), "rgb(1, 2, 3)".to_string(), "oklch(0.7 0.1 200)".to_string())]);
    assert_eq!(p.transitions_in_svg(rect).map(|specs| specs.len()), Some(2));
    assert_eq!(change(&mut p, circle, "fill: red"), [], "without a transition, at once");
    let read = |address: &str| [("%28", "("), ("%29", ")"), ("%2C", ","), ("%20", " "), ("%3A", ":"), ("%3B", ";")].iter().fold(address.to_string(), |text, (from, to)| text.replace(from, to));
    let picture = |p: &CompiledPage| p.tree[svg].image.as_ref().map(|i| read(&i.address)).unwrap_or_default();
    let moment = |p: &mut CompiledPage, transitions: Vec<(String, String)>| p.animate_declarations(vec![Moment { node: svg, transitions, ..Default::default() }]);
    moment(&mut p, vec![(fill, "rgb(50, 60, 70)".into())]);
    assert!(picture(&p).contains(";fill:rgb(50, 60, 70)"), "{}", picture(&p));
    assert_eq!(p.resolved_style(rect, None, None, Some("fill")).unwrap()[0].1, "rgb(50, 60, 70)");
    assert_eq!(p.take_changes().len(), 0, "a moment is no change");
    moment(&mut p, Vec::new());
    assert!(!picture(&p).contains("rgb(50"), "{}", picture(&p));
    let told = change(&mut p, rect, "fill: oklch(0.7 0.1 200); transform: rotate(90deg)");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].1.ends_with("transform"));
}

/// What a transition is of and flips, where a name or a list hides it (Edge 159): not what an old name that is a property of its
/// own names, nor an animation's own steps; the images of a shorthand and a border's thickness, though no line shows it yet.
#[test]
fn what_flips_is_what_the_transition_names() {
    use lilyframe_compiler::motion::FLIPS;
    let changed = |style: &str, to: &str| {
        let mut p = page(&format!("#c {{ {style} }}"), "x");
        let (element, _) = found(&p, "");
        p.restyle_attributes(&[(element, "style".into(), Some(to.into()))]).expect("in place");
        p.take_changes().into_iter().map(|c| (c.property.strip_prefix(FLIPS).and_then(|p| p.split_once(FLIPS)).map_or(c.property.clone(), |(name, _)| format!("{name} flips")), c.before, c.after)).collect::<Vec<_>>()
    };
    let one = |name: &str, before: &str, after: &str| vec![(name.to_string(), before.to_string(), after.to_string())];
    assert_eq!(changed("math-depth: 1", "transition: math-depth 1s allow-discrete; math-depth: 6"), one("math-depth flips", "1", "6"));
    assert_eq!(changed("math-depth: 1", "transition: math-depth 1s; math-depth: 6"), []);
    assert_eq!(changed("box-decoration-break: clone", "transition: -webkit-box-decoration-break 1s allow-discrete; box-decoration-break: slice"), []);
    assert_eq!(changed("box-sizing: border-box", "transition: -webkit-box-sizing 1s allow-discrete; box-sizing: content-box"), one("box-sizing flips", "border-box", "content-box"));
    let border = changed("border-top: red", "transition: border-top 1s allow-discrete; border-top: thick double red");
    assert_eq!(border, [("border-top-width".into(), "3px".into(), "5px".into()), ("border-top-style flips".to_string(), "none".to_string(), "double".to_string())]);
    let background = changed("background: 0", "transition: background 1s allow-discrete; background: linear-gradient(red, blue), linear-gradient(red, blue)");
    assert!(background.iter().any(|(name, before, _)| name == "background-image flips" && before == "none"), "{background:?}");
    assert_eq!(between("background-size", "auto", "auto, auto", 0.25).as_deref(), Some("auto, auto"));
    assert_eq!(between("math-depth", "0", "8", 0.25).as_deref(), Some("2"), "an animation's");
}

/// What an element's declarations changed is all that is asked of its styles (`told_otherwise`): the same is told as when every value
/// is, which the first change of a thread asks.
#[test]
fn a_change_tells_as_much_as_every_value_does() {
    let changed = |style: &str, to: &str| {
        let mut p = page(&format!("#c {{ {style} }}"), "x");
        let (element, _) = found(&p, "");
        p.restyle_attributes(&[(element, "style".into(), Some(format!("transition: all 1s allow-discrete; {to}")))]).expect("in place");
        p.take_changes().into_iter().map(|c| (c.property, c.before, c.after)).collect::<Vec<_>>()
    };
    for (style, to) in [
        ("color: red", "color: blue; width: 20px"),
        ("width: 10px; opacity: .2", "width: 20px; opacity: 1; height: 5px"),
        ("display: block", "display: flex; color: red"),
        ("position: static; display: inline", "position: absolute"),
        ("overflow-x: hidden", "overflow: scroll"),
        ("border: 3px none red", "border: 5px solid blue"),
        ("outline: 3px none red", "outline-style: solid"),
        ("--a: 3px; padding-left: var(--a)", "--a: 9px; float: left"),
        ("font-size: 10px; column-gap: 2em", "font-size: 20px"),
        ("background: red", "background: url(a.png) no-repeat"),
        ("margin-inline: 4px auto", "margin-inline: auto 4px; direction: rtl"),
        ("text-align: left; white-space: nowrap", "text-align: right; white-space: pre-wrap"),
        ("grid-template-columns: 1fr 2fr", "grid-template-columns: none; grid-auto-flow: dense"),
        ("fill: currentcolor; caret-color: auto", "color: green; caret-color: red"),
        ("mask-image: none", "mask: linear-gradient(red, blue)"),
        ("white-space-collapse: preserve", "text-wrap-mode: nowrap; font-variant-caps: small-caps"),
        ("text-decoration-line: underline; text-decoration-style: wavy", "text-decoration-line: none; place-items: center; row-gap: normal"),
        ("overflow-y: scroll; scroll-snap-type: x", "overflow-y: visible; container-type: size; contain: paint"),
        ("list-style: square; font: 12px serif", "list-style-position: inside; font: italic 12px serif"),
        ("all: initial", "visibility: hidden; z-index: 3; cursor: help"),
    ] {
        // (On a thread of its own: which names there are is learnt once a thread.)
        let [every, some] = std::thread::scope(|s| s.spawn(|| [changed(style, to), changed(style, to)]).join().expect("told"));
        assert_eq!(every, some, "{style} -> {to}");
    }
}

/// A transition's places are of as many layers as its list, before its pictures are there.
#[test]
fn a_background_has_a_layer_for_each_of_the_places_a_transition_gives() {
    let mut p = page("#c { background: 0 }", "x");
    let (element, node) = found(&p, "");
    let given = [("background-image", "none"), ("background-position-x", "0%, 0%")].map(|(name, value)| (name.to_string(), value.to_string())).to_vec();
    p.animate_declarations(vec![Moment { node, transitions: given, ..Default::default() }]);
    assert_eq!(p.resolved_style(element, None, None, Some("background-image")).unwrap()[0].1, "none, none");
    p.animate_declarations(vec![Moment { node, ..Default::default() }]);
    assert_eq!(p.resolved_style(element, None, None, Some("background-image")).unwrap()[0].1, "none");
}

/// The elements an inline svg's picture draws, named in the order its markup has them: what the pointer finds there is one of them.
/// Hovered, it is styled so in the picture.
#[test]
fn a_shape_of_a_drawing_is_an_element_of_the_page() {
    let mut p = page(
        ".r { fill: gold } .r:hover { fill: red } g:hover .in { stroke: blue }",
        "<svg width=100 height=100><title>t</title><script>1</script><g><rect class='r in' width=9 height=9 /></g><g style='display: none'><path d='M0 0'/></g><use href=#e /></svg><svg><defs><circle id=e r=4 /></defs></svg>",
    );
    let (svg, node) = found(&p, "svg");
    let order = p.drawn_in_svg(node);
    let tags: Vec<String> = order.iter().map(|&e| p.dom[e].tag.clone()).collect();
    // (The `<defs>` of what it uses from another svg.)
    assert_eq!(tags, ["svg", "svg", "circle", "title", "g", "rect", "use"]);
    let picture = |p: &CompiledPage| p.tree[node].image.as_ref().map(|i| i.address.to_string()).unwrap_or_default();
    let markup = |p: &CompiledPage| String::from_utf8(lilyframe_compiler::site::read_image(&picture(p)).unwrap()).unwrap();
    assert_eq!(markup(&p).matches('<').count() - markup(&p).matches("</").count(), order.len());
    let rect = order[5];
    assert!(markup(&p).contains("fill:gold"));
    p.apply_states_drawn(Some(node), None, None, false, [Some(rect), None]);
    assert!(markup(&p).contains("fill:red") && markup(&p).contains("stroke:blue"), "{}", markup(&p));
    p.apply_states_drawn(Some(node), None, None, false, [Some(svg), None]);
    assert!(markup(&p).contains("fill:gold") && !markup(&p).contains("stroke:blue"));
}

/// A `random()` is drawn once for an element and a place of its style: styled again, it is the same.
#[test]
fn a_random_width_stays_what_it_was() {
    let mut p = page("#c { width: random(10px, 5000px); height: random(fixed .5, 10px, 50px) } .x { color: red }", "x");
    let (element, node) = found(&p, "");
    let width = p.tree[node].style.width;
    assert!((10.0..=5000.0).contains(&width.value), "{width:?}");
    assert_eq!(p.tree[node].style.height.value, 30.0);
    p.restyle_attributes(&[(element, "class".into(), Some("x".into()))]).expect("in place");
    assert_eq!(p.tree[node].style.width, width);
}
