//! What Edge 159 answers of the properties' values, of selectors, of rules and of animations, asked of it one by one (the
//! control site: `controle-css`).

use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, DomChanges, Moment, compile};
use lilyframe_compiler::html::{DOCUMENT, ElementId};

fn page(html: &str) -> CompiledPage {
    let options = CompileOptions { best_effort: true, states: true, keep_compilation: true, viewport_width: 1264.0, viewport_height: 775.0, ..CompileOptions::default() };
    let mut page = compile(html, options);
    page.set_restructures(true);
    page
}

fn told(page: &mut CompiledPage, element: ElementId, name: &str) -> Option<String> {
    page.resolved_style(element, None, None, Some(name)).unwrap().into_iter().find(|(n, _)| *n == name).map(|t| t.1)
}

fn of(page: &CompiledPage, id: &str) -> ElementId {
    page.dom.find_by_id(DOCUMENT, id).unwrap()
}

/// Each line of `edge_values.txt`: a property, a declaration before it, a value and what Edge computes of both (what the
/// first alone gives, where it refuses the value).
#[test]
fn values_are_taken_and_computed_as_edge_does() {
    let lines: Vec<Vec<&str>> = include_str!("data/edge_values.txt").lines().map(|l| l.split('\t').collect()).collect();
    let mut wrong = Vec::new();
    for all in lines.chunks(500) {
        let mut html = String::from(
            "<!DOCTYPE html><style>@function --double(--v) { result: calc(var(--v) * 2); }*{box-sizing:border-box}#g{position:absolute;width:400px;height:300px;container-type:size;\
             font:20px/1.5 \"Segoe UI\";color:rgb(10,20,30);--l:12px;--n:2;--c:rgb(1, 2, 3);--vide:;text-align:left}#g>div{position:absolute;left:0;top:0;width:400px;height:300px}</style><div id=g>",
        );
        for (i, c) in all.iter().enumerate() {
            let style = format!("{}{}:{}", c[1], c[0], c[2]).replace('&', "&amp;").replace('"', "&quot;");
            html += &format!("<div><div id=e{i} data-l=7px data-n=3 data-c=texte style=\"{style}\">x</div></div>");
        }
        let mut page = page(&(html + "</div>"));
        for (i, c) in all.iter().enumerate() {
            let element = of(&page, &format!("e{i}"));
            let here = told(&mut page, element, c[0]).unwrap_or_else(|| "(none)".into());
            if here != c[3] {
                wrong.push(format!("{}{}: {}\n    Edge {}\n    here {here}", c[1], c[0], c[2], c[3]));
            }
        }
    }
    assert!(lines.len() > 2000 && wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), lines.len(), wrong.join("\n"));
}

const GREEN: &str = "{ color: rgb(0, 128, 0) }";

/// Whether `rule` reaches the element `a` of `body`.
fn reaches(rule: &str, body: &str) -> bool {
    let mut page = page(&format!("<!DOCTYPE html><style>{rule}</style>{body}"));
    let element = of(&page, "a");
    told(&mut page, element, "color").as_deref() == Some("rgb(0, 128, 0)")
}

#[test]
fn a_selector_matches_what_it_does_in_edge() {
    let mut wrong = Vec::new();
    for (selector, body, matches) in [
        ("input:indeterminate", "<input type=radio name=g id=a><input type=radio name=g>", true),
        ("input:indeterminate", "<input type=radio name=g id=a><input type=radio name=g checked>", false),
        ("input:indeterminate", "<form><input type=radio name=g id=a></form><input type=radio name=g checked>", true),
        ("input:default", "<input type=checkbox id=a checked>", true),
        ("button:default", "<form><button type=button>x</button><button id=a>x</button><button>x</button></form>", true),
        ("button:default", "<form><button>x</button><button id=a>x</button></form>", false),
        ("input:invalid", "<input id=a pattern='[0-9]+' value=ab>", true),
        ("input:valid", "<input id=a pattern='[0-9]+' value=12>", true),
        ("input:invalid", "<input id=a type=number min=1 max=5 value=9>", true),
        ("input:invalid", "<input id=a type=url value=no>", true),
        ("input:valid", "<input id=a type=url value='https://a.test/'>", true),
        ("input:invalid", "<input id=a required readonly>", false),
        ("form:invalid", "<form id=a><input required></form>", true),
        ("form:valid", "<form id=a><input required value=x></form>", true),
        ("fieldset:invalid", "<fieldset id=a><input type=email value=no></fieldset>", true),
        ("select:invalid", "<select id=a required><option value=''>-<option>x</select>", true),
        ("input:in-range", "<input id=a type=number min=1 max=5 value=3>", true),
        ("input:out-of-range", "<input id=a type=number min=1 max=5 value=9>", true),
        ("input:out-of-range", "<input id=a type=date min=2026-01-01 value=2025-12-31>", true),
        ("input:out-of-range", "<input id=a type=number value=9>", false),
        // (One name alone.)
        ("i:lang(fr)", "<p lang=fr-CA><i id=a>x</i></p>", true),
        ("i:lang(de, fr)", "<p lang=fr><i id=a>x</i></p>", false),
        ("i:lang('fr')", "<p lang=fr><i id=a>x</i></p>", false),
        ("i:dir(rtl)", "<p dir=auto>1 <i id=a>\u{5d0}</i> a</p>", true),
        ("i:dir(rtl)", "<p dir=auto>a <i id=a>\u{5d0}</i></p>", false),
        ("[type=text]", "<input id=a type=TEXT>", true),
        ("[data-x=text]", "<input id=a data-x=TEXT>", false),
        ("#\\31 x + i", "<i id=1x>x</i><i id=a>x</i>", true),
    ] {
        if reaches(&format!("{selector} {GREEN}"), body) != matches {
            wrong.push(format!("{selector} of {body}: not {matches}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_condition_answers_as_in_edge() {
    let mut wrong = Vec::new();
    for (condition, holds) in [
        ("@media not (nonsense)", false),
        ("@media (nonsense) or (width > 1px)", true),
        ("@media not (width < 1px)", true),
        ("@media (overflow-block: scroll)", true),
        ("@media (inverted-colors: none)", false),
        ("@supports (width: 1px !important)", true),
        ("@supports (field-sizing: content)", true),
    ] {
        if reaches(&format!("{condition} {{ #a {GREEN} }}"), "<i id=a>x</i>") != holds {
            wrong.push(format!("{condition}: not {holds}"));
        }
    }
    let inside = |style: &str| format!("<div style='container: o / size; width: 300px; height: 300px'><div style='{style}'><i id=a>x</i></div></div>");
    for (query, style, holds) in [
        // The nearest one that can say it.
        ("(height > 10px)", "container-type: inline-size; width: 200px", true),
        ("(height > 10px) and (width > 250px)", "container-type: inline-size; width: 200px", true),
        ("(width > 250px)", "container-type: inline-size; width: 200px", false),
        ("n", "container-name: n", true),
        ("m", "container-name: n", false),
        ("style(--x: 1)", "--x: 1", true),
        ("style(--x: 2)", "--x: 1", false),
        ("not style(--x: 2)", "--x: 1", true),
        ("style(--x)", "--x: 1", true),
        ("style(--X: A)", "--X: A", true),
        ("style(--X: a)", "--X: A", false),
        ("style(--x > 0)", "--x: 1", true),
        ("style((--x: 1) or (--y: 2))", "--x: 1", true),
        ("n style(--x: 1)", "--x: 1; container-name: n", true),
        ("n style(--x: 1)", "--x: 1", false),
        ("style(--x: 1) and (width > 1px)", "--x: 1; container-type: inline-size; width: 200px", true),
        ("style(--width: 1)", "--width: 1", true),
    ] {
        if reaches(&format!("@container {query} {{ #a {GREEN} }}"), &inside(style)) != holds {
            wrong.push(format!("@container {query} in {style}: not {holds}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An attribute changed as a script changes it, its page compiled again where that reaches.
fn change(page: &mut CompiledPage, element: ElementId, name: &str, value: Option<&str>) {
    let before = page.dom[element].attr(name).map(str::to_string);
    match value {
        Some(value) => page.dom[element].set_attr(name, value.to_string()),
        None => {
            page.dom[element].remove_attr(name);
        }
    }
    let mut changes = DomChanges::default();
    changes.attributes.insert(element);
    changes.previous.insert(element, vec![(name.to_string(), before)]);
    page.restructure(&changes).unwrap();
}

#[test]
fn what_a_change_turns_elsewhere_is_drawn_again() {
    let colour = |page: &mut CompiledPage, id: &str| {
        let element = of(page, id);
        told(page, element, "color").unwrap()
    };
    let (green, black) = ("rgb(0, 128, 0)", "rgb(0, 0, 0)");
    // A container's custom property, asked by what it holds.
    let mut p = page(&format!("<!DOCTYPE html><style>@container style(--x: 1) {{ #a {GREEN} }}</style><div id=c style='--x: 2'><p><i id=a>x</i></p></div>"));
    assert_eq!(colour(&mut p, "a"), black);
    let c = of(&p, "c");
    change(&mut p, c, "style", Some("--x: 1"));
    // (The nearest container is the paragraph, which inherits it.)
    assert_eq!(colour(&mut p, "a"), green);
    change(&mut p, c, "style", Some("--x: 3"));
    assert_eq!(colour(&mut p, "a"), black);
    // A field's form, and what follows it.
    let mut p = page(&format!("<!DOCTYPE html><style>form:invalid + i {GREEN}</style><form><input id=f required></form><i id=a>x</i>"));
    assert_eq!(colour(&mut p, "a"), green);
    let f = of(&p, "f");
    change(&mut p, f, "value", Some("x"));
    assert_eq!(colour(&mut p, "a"), black);
    // The other radio buttons of a group.
    let mut p = page(&format!("<!DOCTYPE html><style>input:indeterminate + i {GREEN}</style><input type=radio name=g><i id=a>x</i><p><input type=radio name=g id=r></p>"));
    assert_eq!(colour(&mut p, "a"), green);
    let r = of(&p, "r");
    change(&mut p, r, "checked", Some(""));
    assert_eq!(colour(&mut p, "a"), black);
}

/// What an animation gives `property` at a quarter of its way.
fn at_a_quarter(css: &str, body: &str, id: &str, property: &str) -> String {
    let mut page = page(&format!("<!DOCTYPE html><style>{css}</style>{body}"));
    let element = of(&page, id);
    let mut moments = Vec::new();
    for node in page.tree.descendants_and_self(page.root.unwrap()) {
        let animations = page.tree[node].motion.as_ref().and_then(|m| m.animations.clone()).unwrap_or_default();
        let given: Vec<(String, String)> = animations.iter().flat_map(|a| &a.discrete).filter_map(|d| Some((d.property.clone(), d.at(0.25, None)?))).collect();
        if !given.is_empty() {
            moments.push(Moment { node, animations: given, ..Default::default() });
        }
    }
    page.animate_declarations(moments);
    told(&mut page, element, property).unwrap()
}

#[test]
fn a_registered_property_moves_what_reads_it() {
    let moved = |syntax: &str, from: &str, to: &str, css: &str, property: &str| {
        let rules = format!("@property --p {{ syntax: '{syntax}'; inherits: true; initial-value: {from} }} @keyframes m {{ to {{ --p: {to} }} }} #o {{ animation: m 1s linear }}");
        [
            // Of the element itself, and of one in it.
            at_a_quarter(&format!("{rules} #o {{ {css} }}"), "<div id=o>x</div>", "o", property),
            at_a_quarter(&format!("{rules} #a {{ {css} }}"), "<div id=o><div id=a>x</div></div>", "a", property),
        ]
    };
    for (syntax, from, to, css, property, is) in [
        ("<angle>", "0deg", "80deg", "background-image: conic-gradient(from var(--p), red, blue)", "background-image", "conic-gradient(from 20deg, rgb(255, 0, 0), rgb(0, 0, 255))"),
        ("<integer>", "0", "10", "counter-reset: n var(--p)", "counter-reset", "n 3"),
        ("<percentage>", "0%", "80%", "background: linear-gradient(red var(--p), blue)", "background-image", "linear-gradient(rgb(255, 0, 0) 20%, rgb(0, 0, 255))"),
        ("<color>", "rgb(0, 0, 0)", "rgb(200, 100, 40)", "background-image: linear-gradient(var(--p), blue)", "background-image", "linear-gradient(rgb(50, 25, 10), rgb(0, 0, 255))"),
        ("<length>+", "0px 4px", "40px 8px", "background-size: var(--p)", "background-size", "10px 5px"),
    ] {
        assert_eq!(moved(syntax, from, to, css, property), [is, is], "{syntax} {css}");
    }
}

#[test]
fn a_parents_opacity_is_inherited_when_asked() {
    let mut p = page("<!DOCTYPE html><div style='opacity: .5'><i id=a style='opacity: inherit'>x</i><i id=b>x</i></div>");
    let (a, b) = (of(&p, "a"), of(&p, "b"));
    assert_eq!([told(&mut p, a, "opacity"), told(&mut p, b, "opacity")], [Some("0.5".into()), Some("1".into())]);
}

/// Six digits at most, a `stroke-dasharray`'s commas, an `inset()`'s sides said once: what is computed. (What a script
/// reads back of what it wrote is the bridge's: `lilyframe-jsbridge/src/tests/shorthands.rs`.)
#[test]
fn values_are_written_as_edge_writes_them() {
    let mut wrong = Vec::new();
    for (property, value, computed) in [
        ("stroke-dasharray", "0px 1010px", "0px, 1010px"),
        ("stroke-dasharray", "0 0.25 0 0.75", "0px, 0.25px, 0px, 0.75px"),
        ("stroke-dasharray", "1px, 2px 3px", "1px, 2px, 3px"),
        ("stroke-dasharray", "328.234375px 1e-3 1000000.5", "328.234px, 0.001px, 1e+06px"),
        ("clip-path", "inset(240px 328.234375px 167.890625px 328.234375px)", "inset(240px 328.234px 167.891px)"),
        ("clip-path", "inset(1px 1px 1px 1px)", "inset(1px)"),
        ("clip-path", "inset(1px 2px 3px 2px round 4px 4px 4px 4px)", "inset(1px 2px 3px round 4px)"),
        ("clip-path", "inset(1px 2px 3px 4px round 1px 2px 1px 2px / 3px 3px)", "inset(1px 2px 3px 4px round 1px 2px / 3px)"),
        ("clip-path", "inset(1px round 0px)", "inset(1px)"),
        ("clip-path", "circle(328.234375px at 100.123456px 200.987654px)", "circle(328.234px at 100.123px 200.988px)"),
        ("clip-path", "polygon(0px 328.234375px, 100.1234567% 0px)", "polygon(0px 328.234px, 100.123% 0px)"),
        ("offset-path", "inset(1px 2px 1px 2px)", "inset(1px 2px)"),
        ("background-position", "328.234375px 12.3456789%", "328.234px 12.3457%"),
        ("border-top-left-radius", "328.234375px 12.3456789%", "328.234px 12.3457%"),
        ("grid-template-columns", "328.234375px 1.23456789fr", "328.234px 1.23457fr"),
        ("rotate", "12.3456789deg", "12.3457deg"),
        ("scale", "1.23456789", "1.23457"),
        ("filter", "blur(328.234375px)", "blur(328.234px)"),
        ("transition-duration", "1.23456789s", "1.23457s"),
        ("aspect-ratio", "1.23456789 / 2", "1.23457 / 2"),
        ("scroll-margin-top", "328.234375px", "328.234px"),
        ("opacity", "0.123456789", "0.123457"),
        // What is no number is left.
        ("z-index", "2147483647", "2147483647"),
        ("content", "\"1.23456789\"", "\"1.23456789\""),
        ("font-family", "\"a 1.23456789\"", "\"a 1.23456789\""),
        ("--x", "328.234375px", "328.234375px"),
    ] {
        let before = if property == "content" { "::before" } else { "" };
        let mut p = page(&format!("<!DOCTYPE html><style>#a {{ position: relative }} #a{before} {{ {property}: {value} }}</style><div id=a>x</div>"));
        let a = of(&p, "a");
        let here = match property {
            "content" => p.resolved_style(a, Some("before"), None, Some(property)).unwrap().pop().map(|t| t.1),
            "--x" => p.resolved_custom(a, None, property),
            _ => told(&mut p, a, property),
        };
        if here.as_deref() != Some(computed) {
            wrong.push(format!("{property}: {value}: computed {here:?}, Edge {computed}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Values this engine draws right and told otherwise (the control page's last holes, 27 December 2026).
#[test]
fn the_last_values_are_told_as_edge_does() {
    let mut wrong = Vec::new();
    for (css, property, is) in [
        ("cx: calc(2 * 3)", "cx", "calc(6px)"),
        ("baseline-shift: calc(5 / 2)", "baseline-shift", "calc(2.5px)"),
        ("stroke-width: calc(2 * 3)", "stroke-width", "calc(6px)"),
        ("stroke-dasharray: calc(2 * 3)", "stroke-dasharray", "calc(6px)"),
        ("cx: calc(2px * 3)", "cx", "6px"),
        ("min-inline-size: calc-size(10px, size * 2)", "min-width", "calc-size(10px, 2 * size)"),
        ("max-block-size: calc-size(10px, size * 2)", "max-height", "calc-size(10px, 2 * size)"),
        ("-webkit-background-size: calc(12px * sibling-index())", "background-size", "12px 12px"),
        ("column-height: calc(12px * sibling-index())", "column-height", "12px"),
        ("column-rule: repeat(2, 10px)", "column-rule-style", "repeat(2, none)"),
        ("column-rule: repeat(2, 10px)", "column-rule-color", "repeat(2, rgb(10, 20, 30))"),
        ("row-rule: repeat(2, 10px solid red)", "row-rule", "repeat(2, 10px solid rgb(255, 0, 0))"),
        ("row-rule: repeat(auto, 10px solid red)", "row-rule", "repeat(auto, 10px solid rgb(255, 0, 0))"),
        ("row-rule: repeat(2, solid)", "row-rule", "repeat(2, 3px solid rgb(10, 20, 30))"),
        ("row-rule: repeat(2, 10px), 3px solid blue", "row-rule", "repeat(2, 10px rgb(10, 20, 30)), 3px solid rgb(0, 0, 255)"),
        ("row-rule: repeat(2, 10px)", "row-rule", "repeat(2, 10px rgb(10, 20, 30))"),
        ("rule: repeat(2, 10px)", "rule", "repeat(2, 10px rgb(10, 20, 30))"),
        ("timeline-trigger-active-range: auto 10px", "timeline-trigger-active-range", "normal 10px"),
        ("timeline-trigger-active-range: 10px auto", "timeline-trigger-active-range", "10px"),
        ("timeline-trigger-active-range: normal normal", "timeline-trigger-active-range", "normal normal"),
        ("timeline-trigger-active-range: normal", "timeline-trigger-active-range", "normal"),
        ("timeline-trigger-active-range: 10px 20%", "timeline-trigger-active-range", "10px 20%"),
        ("timeline-trigger-active-range: 10px 10px", "timeline-trigger-active-range", "10px 10px"),
        ("timeline-trigger-active-range: contain", "timeline-trigger-active-range", "contain"),
        ("timeline-trigger-active-range: auto auto", "timeline-trigger-active-range", "auto"),
        ("--vide: ; timeline-trigger: var(--vide)", "timeline-trigger", ""),
        ("timeline-trigger: initial", "timeline-trigger", "none"),
        ("-webkit-text-decorations-in-effect: underline", "-webkit-text-decorations-in-effect", "none"),
        ("text-decoration: underline", "-webkit-text-decorations-in-effect", "underline"),
        ("display: math", "display", "inline"),
        ("display: block math", "display", "block"),
    ] {
        let mut p = page(&format!("<!DOCTYPE html><style>#a {{ font-size: 20px; color: rgb(10, 20, 30); {css} }}</style><div id=a>x</div>"));
        let a = of(&p, "a");
        let here = told(&mut p, a, property);
        if here.as_deref() != Some(is) {
            wrong.push(format!("{css}: {property} {here:?}, Edge {is}"));
        }
    }
    let mut p = page("<!DOCTYPE html><div style='text-decoration: underline'><span id=a>x</span><span id=b style='display: inline-block'>x</span></div>");
    let said = ["a", "b"].map(|id| of(&p, id)).map(|e| told(&mut p, e, "-webkit-text-decorations-in-effect").unwrap_or_default());
    if said != ["underline", "none"] {
        wrong.push(format!("the lines around: {said:?}"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The parts of a shorthand, each where Edge puts it.
#[test]
fn a_shorthand_gives_its_parts_as_edge_does() {
    let mut wrong = Vec::new();
    for (css, property, is) in [
        // A negative time waits; `auto` lasts nothing; `none` is the fill first, and a second one the name.
        ("animation: -1s x", "animation-delay", "-1s"),
        ("animation: -1s x", "animation-duration", "0s"),
        ("animation: -1s 2s x", "animation-duration", "2s"),
        ("animation: auto none", "animation-name", "none"),
        ("animation: auto x", "animation-name", "x"),
        ("animation: none both", "animation-name", "both"),
        ("transition: -1s", "transition-delay", "-1s"),
        ("transition: normal normal", "transition-property", "normal"),
        ("place-content: baseline", "justify-content", "start"),
        ("place-content: baseline", "align-content", "baseline"),
        ("place-content: center", "justify-content", "center"),
        ("list-style: linear-gradient(red, blue)", "list-style-type", "disc"),
        ("list-style: linear-gradient(red, blue) square", "list-style-type", "square"),
        ("text-decoration: underline max(1px, .1em)", "text-decoration-thickness", "2px"),
        ("text-decoration: -12px", "text-decoration-thickness", "-12px"),
        ("outline: 5px auto -webkit-focus-ring-color", "outline-color", "rgb(16, 16, 16)"),
        ("color: rgb(10, 20, 30); fill: color-mix(in srgb, currentcolor 50%, transparent)", "fill", "color(srgb 0.0392157 0.0784314 0.117647 / 0.5)"),
    ] {
        let mut p = page(&format!("<!DOCTYPE html><style>#a {{ font-size: 20px; {css} }}</style><div id=a>x</div>"));
        let a = of(&p, "a");
        let here = told(&mut p, a, property);
        if here.as_deref() != Some(is) {
            wrong.push(format!("{css}: {property} {here:?}, Edge {is}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A corner that is the least of a length and a share of the box: facebook.com's cards, round but where they are as wide as
/// the window.
#[test]
fn a_radius_may_be_the_least_of_a_length_and_a_percentage() {
    let radius = |css: &str, around: &str| {
        let p = page(&format!("<!DOCTYPE html><style>#a {{ {css} }}</style><div style='{around}'><div id=a>x</div></div>"));
        p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap().style.radii.top_left
    };
    let card = "border-radius: max(0px, min(8px, calc((100vw - 4px - 100%) * 9999)))";
    assert_eq!(radius(&format!("width: 300px; {card}"), ""), 8.0);
    assert_eq!(radius(card, "width: 680px"), 8.0);
    assert_eq!(radius(card, "max-width: 680px"), 8.0);
    assert_eq!(radius(card, ""), 0.0);
    assert_eq!(radius("width: 300px; border-radius: min(50%, 12px)", ""), 12.0);
    assert_eq!(radius("width: 10px; border-radius: min(50%, 12px)", ""), 5.0);
}

/// The thickness a `text-decoration` gives its lines is drawn, and taken away by one that says none.
#[test]
fn a_text_decorations_thickness_is_drawn() {
    let thick = |css: &str| {
        let p = page(&format!("<!DOCTYPE html><style>#a {{ font-size: 20px; {css} }}</style><div id=a>x</div>"));
        p.tree.nodes.iter().find_map(|n| n.text.as_ref().map(|_| n.text_style.decoration_thickness)).flatten()
    };
    assert_eq!(thick("text-decoration: underline 3px red"), Some(3.0));
    assert_eq!(thick("text-decoration: underline 10%"), Some(2.0));
    assert_eq!(thick("text-decoration: underline max(1px, .2em)"), Some(4.0));
    assert_eq!(thick("text-decoration: underline"), None);
    assert_eq!(thick("text-decoration-thickness: 3px; text-decoration: underline"), None);
    assert_eq!(thick("text-decoration: underline; text-decoration-thickness: 3px"), Some(3.0));
}

/// `border-area` in the `background` shorthand is the box it is cut at, no place of its picture.
#[test]
fn border_area_in_the_background_shorthand_is_no_place() {
    let mut p = page("<!DOCTYPE html><div id=a style='background: linear-gradient(red, blue) border-area'></div><div id=b style='background: 3px 4px red border-area'></div>");
    let (a, b) = (of(&p, "a"), of(&p, "b"));
    let mut say = |e, name| told(&mut p, e, name).unwrap_or_default();
    assert_eq!([say(a, "background-position"), say(a, "background-clip"), say(a, "background-origin")], ["0% 0%", "border-area", "border-box"]);
    assert_eq!([say(b, "background-position"), say(b, "background-clip")], ["3px 4px", "border-area"]);
}
