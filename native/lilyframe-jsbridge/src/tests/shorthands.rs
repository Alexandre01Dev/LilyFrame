//! What a script reads of a style: the shorthands a computed one is written with, and what an element's own gives back of
//! what was written in it, as Edge 159 has them (measured 26 December 2026).
use super::*;

/// The longhands of the element, a shorthand, and what it is.
const COMPUTED: &[(&[(&str, &str)], &str, &str)] = &[
    (&[("outline-width", "3px"), ("outline-style", "none"), ("outline-color", "rgb(1, 2, 3)")], "outline", "3px none rgb(1, 2, 3)"),
    (&[("column-rule-width", "3px"), ("column-rule-style", "none"), ("column-rule-color", "rgb(1, 2, 3)")], "column-rule", "3px rgb(1, 2, 3)"),
    (&[("column-rule-width", "1px"), ("column-rule-style", "solid"), ("column-rule-color", "red")], "column-rule", "1px solid red"),
    (&[("column-rule-width", "10px, 20px"), ("column-rule-style", "none, solid"), ("column-rule-color", "red")], "column-rule", "10px red, 20px solid red"),
    (&[("text-decoration-line", "none"), ("text-decoration-thickness", "auto"), ("text-decoration-style", "solid"), ("text-decoration-color", "red"), ("color", "red")], "text-decoration", "none"),
    (&[("text-decoration-line", "none"), ("text-decoration-thickness", "2px"), ("text-decoration-style", "wavy"), ("text-decoration-color", "blue"), ("color", "red")], "text-decoration", "2px wavy blue"),
    (&[("text-decoration-line", "underline"), ("text-decoration-thickness", "auto"), ("text-decoration-style", "solid"), ("text-decoration-color", "red"), ("color", "red")], "text-decoration", "underline"),
    (&[("column-width", "auto"), ("column-count", "2"), ("column-height", "auto")], "columns", "2"),
    (&[("column-width", "auto"), ("column-count", "auto"), ("column-height", "50px")], "columns", "auto / 50px"),
    (&[("column-width", "100px"), ("column-count", "2"), ("column-height", "50px")], "columns", "100px 2 / 50px"),
    // A grid line of a name is its end too; `span` is the word, not the start of one.
    (&[("grid-row-start", "span-all"), ("grid-row-end", "span-all")], "grid-row", "span-all"),
    (&[("grid-row-start", "span a"), ("grid-row-end", "a")], "grid-row", "span a / a"),
    (&[("grid-row-start", "1"), ("grid-row-end", "auto")], "grid-row", "1"),
];

/// A transition's and an animation's longhands, in their order, and the shorthand.
const TRANSITIONS: &[([&str; 5], &str)] = &[
    (["all", "0s", "ease", "0s", "normal"], "all"),
    (["all", "1s", "ease", "0s", "normal"], "1s"),
    (["all", "0s", "ease", "-1s", "normal"], "0s -1s"),
    (["color", "1s", "ease", "0s", "allow-discrete"], "color 1s allow-discrete"),
    (["all", "0s", "ease", "0s", "allow-discrete"], "allow-discrete"),
    (["color, width", "1s, 2s", "ease", "0s", "normal"], "color 1s, width 2s"),
];
const ANIMATIONS: &[([&str; 8], &str)] = &[
    (["none", "0s", "ease", "0s", "1", "normal", "none", "running"], "none"),
    (["none", "1s", "ease", "0s", "1", "normal", "none", "running"], "1s"),
    (["a", "1s", "ease", "2s", "1", "normal", "none", "running"], "1s 2s a"),
    (["a", "0s", "ease", "1s", "1", "normal", "none", "running"], "0s 1s a"),
    (["none", "0s", "ease", "0s", "infinite", "normal", "none", "running"], "infinite"),
    (["a, none", "1s, 0s", "ease", "0s", "1", "normal", "none", "running"], "1s a, none"),
    // One named as a word of another part: that part is said, or it would be read as it.
    (["both", "0s", "ease", "0s", "1", "normal", "none", "running"], "none both"),
    (["a", "1s", "linear", "0s", "2", "reverse", "both", "paused"], "1s linear 2 reverse both paused a"),
];

#[test]
fn a_computed_shorthand_is_written_as_edge_writes_it() {
    let mut wrong = Vec::new();
    let mut ask = |longhands: Vec<(&'static str, &'static str)>, name: &str, is: &str| {
        let mut w = World::new();
        w.host.computed.insert("5\t", [("display", "block")].into_iter().chain(longhands).collect());
        w.call("__lily_load", PAGE);
        w.call("__lily_run", "");
        let here = w.eval(&format!("getComputedStyle(document.getElementById('label')).getPropertyValue('{name}')"));
        if here != is {
            wrong.push(format!("{name}: {here}, Edge {is}"));
        }
    };
    for (longhands, name, is) in COMPUTED {
        ask(longhands.to_vec(), name, is);
    }
    for (values, is) in TRANSITIONS {
        let names = ["transition-property", "transition-duration", "transition-timing-function", "transition-delay", "transition-behavior"];
        ask(names.into_iter().zip(values.iter().copied()).collect(), "transition", is);
    }
    for (values, is) in ANIMATIONS {
        let names = ["animation-name", "animation-duration", "animation-timing-function", "animation-delay", "animation-iteration-count", "animation-direction", "animation-fill-mode", "animation-play-state"];
        ask(names.into_iter().zip(values.iter().copied()).collect(), "animation", is);
    }
    // By their old names, what those said.
    ask(vec![("text-orientation", "mixed")], "-webkit-text-orientation", "vertical-right");
    ask(vec![("break-after", "page")], "page-break-after", "always");
    ask(vec![("break-after", "page")], "break-after", "page");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What is written in an element's style, and what is read back of it.
const READ_BACK: &[(&str, &str, &str)] = &[
    ("stroke-dasharray", "0 0.25 0 0.75", "0, 0.25, 0, 0.75"),
    ("stroke-dasharray", "0px 1010px", "0px, 1010px"),
    ("stroke-dasharray", "1px, 2px 3px", "1px, 2px, 3px"),
    ("clip-path", "inset(240px 328.234px 167.891px 328.234px)", "inset(240px 328.234px 167.891px)"),
    ("clip-path", "inset(240px 328.234375px 167.890625px 328.234375px)", "inset(240px 328.234px 167.891px)"),
    ("clip-path", "inset(1px 2px 3px 4px round 1px 2px 1px 2px / 3px 3px)", "inset(1px 2px 3px 4px round 1px 2px / 3px)"),
    ("clip-path", "inset(1px round 0px)", "inset(1px)"),
    ("clip-path", "circle(328.234375px at 100.123456px 200.987654px)", "circle(328.234px at 100.123px 200.988px)"),
    ("transform", "translateX(328.234375px) rotate(12.3456789deg)", "translateX(328.234px) rotate(12.3457deg)"),
    ("margin-left", "1328.234375px", "1328.23px"),
    ("opacity", "0.123456789", "0.123457"),
    ("stroke-dashoffset", "1000000.5px", "1e+06px"),
    // What is no number of a value is left.
    ("content", "\"1.23456789\"", "\"1.23456789\""),
    ("background-image", "url(\"a1.23456789.png\")", "url(\"a1.23456789.png\")"),
    ("color", "#1e2345", "#1e2345"),
    ("z-index", "2147483647", "2147483647"),
    ("--x", "328.234375px", "328.234375px"),
    ("width", "calc(var(--x) + 1.23456789px)", "calc(var(--x) + 1.23456789px)"),
    // Bare numbers, for what takes one; what the engine draws, heard.
    ("stroke-width", "1.5", "1.5"),
    ("font-size-adjust", "0.5", "0.5"),
    ("border-image-width", "2", "2"),
    ("width", "5", ""),
    ("text-wrap-style", "balance", "balance"),
    ("offset-anchor", "10px 20px", "10px 20px"),
];

#[test]
fn an_elements_style_gives_back_what_edge_does() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let mut wrong = Vec::new();
    for (name, value, back) in READ_BACK {
        let quoted = value.replace('"', "\\\"");
        let here = w.eval(&format!("(() => {{ const s = document.createElement('i').style; s.setProperty('{name}', \"{quoted}\"); return s.getPropertyValue('{name}') }})()"));
        if here != *back {
            wrong.push(format!("{name}: {value}: {here}, Edge {back}"));
        }
    }
    // The page is drawn with what was written; the attribute says it as it is read back (Edge 159).
    let kept = w.eval("(() => { const e = document.createElement('i'); e.style.marginLeft = '1328.234375px'; return e.getAttribute('style') + '|' + e.style.cssText })()");
    assert_eq!(kept, "margin-left: 1328.23px;|margin-left: 1328.23px;");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `float`, a reserved word once, has two names in scripts: its own, as every property's, and `cssFloat` (CSSOM 1 §6.6.1). Read
/// and written by either (Chromium 152 and Safari's engine, 31 December 2026).
#[test]
fn a_style_s_float_is_read_and_written_by_its_own_name() {
    let mut w = World::new();
    w.host.computed.insert("5\t", vec![("display", "block"), ("float", "left")]);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("const e = document.getElementById('label'), s = e.style, read = getComputedStyle(e)");
    assert_eq!(w.eval("[read.float, read['float'], read.cssFloat].join()"), "left,left,left");
    assert_eq!(w.eval("s.float = 'right'; [s.cssText, s.float, s.cssFloat, e.getAttribute('style')].join('|')"), "float: right;|right|right|float: right;");
    assert_eq!(w.eval("s.cssFloat = 'left'; s.float"), "left");
    assert_eq!(w.eval("s.float = ''; '[' + s.cssText + ']' + s.float"), "[]");
    assert_eq!(w.eval("['float' in s, 'cssFloat' in s].join()"), "true,true");
}
