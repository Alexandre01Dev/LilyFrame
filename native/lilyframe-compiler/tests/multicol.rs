//! Multi-column layout as the hosts send it (document ABI 44; the C# host's MulticolTests, the same cases): a container's
//! count, width, fill and rule, a child's span and breaks, `column-gap: normal` as 1em in a container, the values the
//! browser drops, values out of the core's domain bounded, the bundle's MULTICOL record, restyles equal to fresh
//! compiles.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::*;

#[path = "support/nodes.rs"]
mod nodes;
use nodes::{named, node};

fn options(width: f64) -> CompileOptions {
    CompileOptions { viewport_width: width, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() }
}

fn html(css: &str, body: &str) -> String {
    format!("<!doctype html><html><head><style>body {{ margin: 0; font: 16px Arial; color: rgb(0, 0, 255) }} {css}</style></head><body>{body}</body></html>")
}

fn page(css: &str, body: &str) -> CompiledPage {
    compile(&html(css, body), options(800.0))
}

fn multicol(p: &CompiledPage, name: &str) -> UiMulticol {
    node(p, name).multicol.as_deref().copied().unwrap_or_default()
}

fn shape(p: &CompiledPage) -> String {
    let mut out = String::new();
    let mut stack = vec![(p.root.unwrap(), 0usize)];
    while let Some((n, depth)) = stack.pop() {
        let node = &p.tree[n];
        out += &format!("{}{:?}|{:?}|{:?}|{:?}\n", " ".repeat(depth), node.name, node.text, *node.style, node.multicol);
        for &c in node.children.iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    out
}

#[test]
fn a_containers_count_width_fill_and_rule_are_sent() {
    let p = page(
        "#a { columns: 3 } #b { columns: 12em auto } #c { column-count: 2; column-width: 100px; column-fill: auto; height: 200px }
         #d { columns: 2; column-rule: 2px dashed rgb(255, 0, 0) } #e { columns: 2; column-rule: thick solid } #f { columns: 2; column-rule-style: inset; column-rule-color: rgb(0, 128, 0) }
         #g { columns: 2; column-rule: 4px none red } #h { column-count: 70000 } #i { columns: auto 0 }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div><div id=e>e</div><div id=f>f</div><div id=g>g</div><div id=h>h</div><div id=i>i</div>",
    );
    assert_eq!((multicol(&p, "a").column_count, multicol(&p, "a").column_width), (3, 0.0));
    assert_eq!((multicol(&p, "b").column_count, multicol(&p, "b").column_width), (0, 192.0));
    let c = multicol(&p, "c");
    assert_eq!((c.column_count, c.column_width, c.flags), (2, 100.0, multicol_flags::FILL_AUTO));
    let d = multicol(&p, "d");
    assert_eq!((d.rule_width, d.rule_style, d.rule_rgba), (2.0, 3, 0xFF0000FF));
    // thick is 5 px; the colour left out is currentcolor (the text's).
    let e = multicol(&p, "e");
    assert_eq!((e.rule_width, e.rule_style, e.rule_rgba), (5.0, 4, 0x0000FFFF));
    // column-rule-width's initial value, medium: 3 px.
    let f = multicol(&p, "f");
    assert_eq!((f.rule_width, f.rule_style, f.rule_rgba), (3.0, 8, 0x008000FF));
    // A rule of style none has no width nor colour.
    let g = multicol(&p, "g");
    assert_eq!((g.rule_width, g.rule_style, g.rule_rgba), (0.0, 0, 0));
    // A count past 16 bits is 65535 (Blink keeps it in 16 bits).
    assert_eq!(multicol(&p, "h").column_count, 65535);
    // columns: auto 0 is a width of 0: no container here (the core's 0 is auto).
    assert!(node(&p, "i").multicol.is_none());
    assert!(p.unsupported.iter().all(|u| !u.contains("column")), "{:?}", p.unsupported);
}

#[test]
fn column_gap_normal_is_1em_in_a_container_only() {
    let p = page(
        "#a { columns: 2; font-size: 20px } #b { columns: 2; column-gap: 10px } #c { columns: 2; column-gap: normal; font-size: 8px }
         #d { display: flex; columns: 2 } #d2 { display: flex } #e { columns: 2; gap: 4px 6px } #f { column-gap: normal }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div><div id=d2>d2</div><div id=e>e</div><div id=f>f</div>",
    );
    assert_eq!(node(&p, "a").style.column_gap, UiLength::Points(20.0));
    assert_eq!(node(&p, "b").style.column_gap, UiLength::Points(10.0));
    assert_eq!(node(&p, "c").style.column_gap, UiLength::Points(8.0));
    // A flex container is no multi-column container: normal stays the core's normal (none).
    assert_eq!(node(&p, "d").style.column_gap, node(&p, "d2").style.column_gap);
    assert_eq!(node(&p, "e").style.column_gap, UiLength::Points(6.0));
    assert_eq!(node(&p, "f").style.column_gap, UiLength::Auto);
    // `row-gap`, between the rows of its columns, as well (Edge 159, probed: 224 cases; not compared with Chromium 152).
    let rows = |id: &str| node(&p, id).style.row_gap;
    assert_eq!([rows("a"), rows("b"), rows("c")], [20.0, 16.0, 8.0].map(UiLength::Points));
    assert_eq!(rows("e"), UiLength::Points(4.0));
    assert_eq!((rows("d"), rows("f")), (rows("d2"), UiLength::Auto));
}

#[test]
fn a_childs_span_and_breaks_are_sent_on_it() {
    let p = page(
        "#m { columns: 2 } #s { column-span: all } #v { break-inside: avoid } #w { break-inside: avoid-column } #x { break-before: column }
         #y { break-after: page } #z { page-break-before: always; page-break-inside: avoid } #n { break-inside: avoid-page; break-before: left }
         #a { break-before: avoid; break-after: avoid-column } #b { page-break-after: avoid } #c { break-before: avoid; break-before: column }
         #e { break-before: avoid-page; break-after: avoid; break-after: auto }",
        "<div id=m><p id=s>s</p><p id=v>v</p><p id=w>w</p><p id=x>x</p><p id=y>y</p><p id=z>z</p><p id=n>n</p><p id=a>a</p><p id=b>b</p>
         <p id=c>c</p><p id=e>e</p></div>",
    );
    use multicol_flags as f;
    assert_eq!(multicol(&p, "s").flags, f::SPAN_ALL);
    assert_eq!(multicol(&p, "v").flags, f::AVOID_BREAK_INSIDE);
    assert_eq!(multicol(&p, "w").flags, f::AVOID_BREAK_INSIDE);
    assert_eq!(multicol(&p, "x").flags, f::BREAK_BEFORE);
    assert_eq!(multicol(&p, "y").flags, f::BREAK_AFTER);
    assert_eq!(multicol(&p, "z").flags, f::BREAK_BEFORE | f::AVOID_BREAK_INSIDE);
    // Breaks to avoid between columns (document ABI 50), the last value winning over a forced one.
    assert_eq!(multicol(&p, "a").flags, f::AVOID_BREAK_BEFORE | f::AVOID_BREAK_AFTER);
    assert_eq!(multicol(&p, "b").flags, f::AVOID_BREAK_AFTER);
    assert_eq!(multicol(&p, "c").flags, f::BREAK_BEFORE);
    // What breaks no column: nothing (avoid-page between columns, a value replaced by auto).
    assert!(node(&p, "n").multicol.is_none());
    assert!(node(&p, "e").multicol.is_none());
    // Not inherited: the container's children get nothing of its count.
    assert_eq!(multicol(&p, "s").column_count, 0);
}

/// `box-decoration-break: clone` (and its `-webkit-` name) is sent on the box (CSS Fragmentation 3 §5.4), `slice` and
/// what the browser drops are not, nor does a child inherit it.
#[test]
fn a_boxs_clone_decoration_is_sent_on_it() {
    let p = page(
        "#c { box-decoration-break: clone } #k { -webkit-box-decoration-break: clone } #s { box-decoration-break: clone; box-decoration-break: slice }
         #x { box-decoration-break: repeat } #a { box-decoration-break: clone; break-inside: avoid }",
        "<div id=c><p id=i>i</p></div><div id=k>k</div><div id=s>s</div><div id=x>x</div><div id=a>a</div>",
    );
    use multicol_flags as f;
    assert_eq!(multicol(&p, "c").flags, f::DECORATION_CLONE);
    assert_eq!(multicol(&p, "k").flags, f::DECORATION_CLONE);
    assert_eq!(multicol(&p, "a").flags, f::DECORATION_CLONE | f::AVOID_BREAK_INSIDE);
    assert!(node(&p, "s").multicol.is_none());
    assert!(node(&p, "x").multicol.is_none());
    assert!(node(&p, "i").multicol.is_none());
}

#[test]
fn values_the_browser_drops_are_dropped_and_huge_ones_bounded() {
    let p = page(
        "#a { column-count: 0 } #b { column-count: 2.5 } #c { column-count: -1 } #d { column-width: 50% } #e { column-width: -10px }
         #f { columns: 2 3 } #g { columns: 10px 20px } #h { column-fill: sometimes } #i { column-span: 2 }
         #j { column-width: 1e300px } #k { columns: 2; column-rule-width: 1e300px; column-rule-style: solid } #l { columns: 2; column-rule: -2px solid }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div><div id=e>e</div><div id=f>f</div><div id=g>g</div><div id=h>h</div><div id=i>i</div><div id=j>j</div><div id=k>k</div><div id=l>l</div>",
    );
    for id in ["a", "b", "c", "d", "e", "f", "g", "h", "i"] {
        assert!(node(&p, id).multicol.is_none(), "#{id}");
    }
    for bad in ["column-count: 0", "column-count: 2.5", "column-width: 50%", "columns: 2 3", "columns: 10px 20px", "column-fill: sometimes"] {
        assert!(p.warnings.iter().any(|w| w.ends_with(bad)), "{bad}: {:?}", p.warnings);
    }
    // Finite but past the core's bound (1e9 points): 1e9, one column all the same.
    assert_eq!(multicol(&p, "j").column_width, 1e9);
    assert_eq!(multicol(&p, "k").rule_width, 1e9);
    // A negative rule width is dropped with its shorthand: no rule.
    assert_eq!(multicol(&p, "l").rule_style, 0);
    for id in ["j", "k"] {
        let m = multicol(&p, id);
        assert!(m.column_width.is_finite() && m.rule_width.is_finite() && m.column_width <= 1e9 && m.rule_width <= 1e9);
    }
}

#[test]
fn the_bundle_carries_the_record_as_the_core_takes_it() {
    let p = page("#m { columns: 3 100px; column-rule: 2px dotted rgb(1, 2, 3); column-fill: auto }", "<div id=m><p id=c style='break-after: column'>c</p></div>");
    let index: std::collections::HashMap<NodeId, i32> = p.tree.descendants_and_self(p.root.unwrap()).into_iter().enumerate().map(|(i, n)| (n, i as i32)).collect();
    let bytes = lilyframe_compiler::record::record(&p.tree, named(&p, "m"), &index);
    // The MULTICOL prop (51): 32 bytes, lf_ui_multicol's.
    let mut want = Vec::new();
    want.extend_from_slice(&3u32.to_le_bytes());
    want.extend_from_slice(&multicol_flags::FILL_AUTO.to_le_bytes());
    want.extend_from_slice(&100f64.to_le_bytes());
    want.extend_from_slice(&2f64.to_le_bytes());
    want.extend_from_slice(&0x010203FFu32.to_le_bytes());
    want.extend_from_slice(&2u32.to_le_bytes());
    let mut tagged = 51u16.to_le_bytes().to_vec();
    tagged.extend_from_slice(&32u32.to_le_bytes());
    tagged.extend_from_slice(&want);
    assert!(bytes.windows(tagged.len()).any(|w| w == tagged.as_slice()), "the MULTICOL prop");
    assert_eq!(multicol(&p, "c").flags, multicol_flags::BREAK_AFTER);
}

/// CSS Multi-column 2 (document ABI 50), as Chromium 152 parses it (WPT css-multicol `parsing/columns-computed`,
/// `column-height-012`): `column-height` a length (no percentage), a container alone; `column-wrap`; `columns` with
/// `/ <column-height>`, which it resets when left out. The bundle carries the height after the 32 bytes before it.
#[test]
fn a_column_height_and_wrap_are_sent() {
    let p = page(
        "#a { column-height: 40px } #b { columns: 2 / 2.5em; column-wrap: nowrap } #c { columns: 10px 2 / auto }
         #d { column-height: 40px; columns: 3 } #e { columns: 2; column-wrap: wrap } #f { columns: 2; column-height: 10% }
         #g { columns: / 100px } #h { columns: 2 / } #i { columns: 2 / 3px 4px } #j { columns: 2; column-wrap: sometimes }
         #k { columns: 2; column-wrap: wrap } #k2 { column-wrap: inherit; column-height: inherit; columns: 2 }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div><div id=e>e</div><div id=f>f</div><div id=g>g</div>
         <div id=h>h</div><div id=i>i</div><div id=j>j</div><div id=k><div id=k2>k2</div></div>",
    );
    use multicol_flags as f;
    let a = multicol(&p, "a");
    assert_eq!((a.column_count, a.column_width, a.column_height, a.flags), (0, 0.0, 40.0, 0));
    // A container: column-gap normal is 1em.
    assert_eq!(node(&p, "a").style.column_gap, UiLength::Points(16.0));
    let b = multicol(&p, "b");
    assert_eq!((b.column_count, b.column_height, b.flags), (2, 40.0, f::WRAP_NOWRAP));
    let c = multicol(&p, "c");
    assert_eq!((c.column_count, c.column_width, c.column_height), (2, 10.0, 0.0));
    // The shorthand resets the height.
    assert_eq!(multicol(&p, "d").column_height, 0.0);
    assert_eq!(multicol(&p, "e").flags, f::WRAP_WRAP);
    for bad in ["column-height: 10%", "column-wrap: sometimes"] {
        assert!(p.warnings.iter().any(|w| w.ends_with(bad)), "{bad}: {:?}", p.warnings);
    }
    for id in ["f", "g", "h", "i", "j"] {
        assert_eq!((multicol(&p, id).column_height, multicol(&p, id).flags), (0.0, 0), "#{id}");
    }
    // A slash with nothing before it or after it, or two heights: the declaration is dropped, no container.
    for id in ["g", "h", "i"] {
        assert!(node(&p, id).multicol.is_none(), "#{id}");
    }
    // Inherited only when asked: wrap, and no height.
    assert_eq!((multicol(&p, "k2").flags, multicol(&p, "k2").column_height), (f::WRAP_WRAP, 0.0));
    let index: std::collections::HashMap<NodeId, i32> = p.tree.descendants_and_self(p.root.unwrap()).into_iter().enumerate().map(|(i, n)| (n, i as i32)).collect();
    let bytes = lilyframe_compiler::record::record(&p.tree, named(&p, "b"), &index);
    let mut tagged = 51u16.to_le_bytes().to_vec();
    tagged.extend_from_slice(&40u32.to_le_bytes());
    tagged.extend_from_slice(&2u32.to_le_bytes());
    tagged.extend_from_slice(&f::WRAP_NOWRAP.to_le_bytes());
    tagged.extend_from_slice(&0f64.to_le_bytes());
    let at = bytes.windows(tagged.len()).position(|w| w == tagged.as_slice()).expect("the MULTICOL prop, 40 bytes");
    assert_eq!(bytes[at + tagged.len() + 16..at + tagged.len() + 24], 40f64.to_le_bytes());
}

const STATES: &str = "#m { columns: 3; column-rule: 1px solid } #m:hover { columns: 2 200px; column-rule-color: rgb(255, 0, 0) }
    @media (max-width: 600px) { #m { columns: 1; column-gap: 2em } #p { break-inside: avoid } }";
const STATES_BODY: &str = "<div id=m><p id=p>one</p><p>two</p></div>";

#[test]
fn a_restyle_gives_the_page_compiled_in_that_state_or_at_that_width() {
    let mut p = compile(&html(STATES, STATES_BODY), options(800.0));
    let m = named(&p, "m");
    p.apply_states(Some(m), None, None, false);
    assert_eq!(shape(&p), shape(&compile(&html(&STATES.replace("#m:hover", "#m"), STATES_BODY), options(800.0))));
    assert_eq!(multicol(&p, "m").column_width, 200.0);
    p.apply_states(None, None, None, false);
    for width in [500.0, 800.0, 500.0] {
        p.resize(width, 600.0);
        assert_eq!(shape(&p), shape(&compile(&html(STATES, STATES_BODY), options(width))), "at {width}");
    }
    assert_eq!(multicol(&p, "m").column_count, 1);
    assert_eq!(node(&p, "m").style.column_gap, UiLength::Points(32.0));
    assert_eq!(multicol(&p, "p").flags, multicol_flags::AVOID_BREAK_INSIDE);
}

/// `lf_ui_multicol` where the core's C header lays it out.
#[test]
fn the_record_is_laid_out_as_the_c_header_says() {
    let header = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../lilyframe-ui/include/lilyframe_ui.h")).unwrap();
    // Since document ABI 50 the core's record is 40 bytes, column_height at 32; the bundle carries it after the first
    // 32 when it is not auto (`a_column_height_and_wrap_are_sent`).
    assert!(header.contains("} lf_ui_multicol;           /* size 40 */"));
    assert!(header.contains("double column_height;   /* offset 32"));
    assert_eq!(core::mem::size_of::<UiMulticol>(), 40);
    assert_eq!(core::mem::offset_of!(UiMulticol, column_height), 32);
    assert_eq!(core::mem::offset_of!(UiMulticol, column_width), 8);
    assert_eq!(core::mem::offset_of!(UiMulticol, rule_width), 16);
    assert_eq!(core::mem::offset_of!(UiMulticol, rule_rgba), 24);
    assert_eq!(core::mem::offset_of!(UiMulticol, rule_style), 28);
    for (define, value) in [
        ("LF_UI_MULTICOL_FILL_AUTO (1u << 0)", multicol_flags::FILL_AUTO),
        ("LF_UI_MULTICOL_SPAN_ALL (1u << 1)", multicol_flags::SPAN_ALL),
        ("LF_UI_MULTICOL_AVOID_BREAK_INSIDE (1u << 2)", multicol_flags::AVOID_BREAK_INSIDE),
        ("LF_UI_MULTICOL_BREAK_BEFORE (1u << 3)", multicol_flags::BREAK_BEFORE),
        ("LF_UI_MULTICOL_BREAK_AFTER (1u << 4)", multicol_flags::BREAK_AFTER),
        ("LF_UI_MULTICOL_WRAP_NOWRAP (1u << 5)", multicol_flags::WRAP_NOWRAP),
        ("LF_UI_MULTICOL_WRAP_WRAP (1u << 6)", multicol_flags::WRAP_WRAP),
        ("LF_UI_MULTICOL_AVOID_BREAK_BEFORE (1u << 7)", multicol_flags::AVOID_BREAK_BEFORE),
        ("LF_UI_MULTICOL_AVOID_BREAK_AFTER (1u << 8)", multicol_flags::AVOID_BREAK_AFTER),
        ("LF_UI_MULTICOL_DECORATION_CLONE (1u << 9)", multicol_flags::DECORATION_CLONE),
    ] {
        assert!(header.contains(&format!("#define {define}")), "{define} {value}");
    }
    assert!(header.contains("#define LF_UI_MULTICOL_MAX_COUNT 65535u"));
    assert_eq!(UiMulticol::MAX_COUNT, 65535);
    for (name, style) in [("NONE", 0), ("HIDDEN", 1), ("DOTTED", 2), ("DASHED", 3), ("SOLID", 4), ("DOUBLE", 5), ("GROOVE", 6), ("RIDGE", 7), ("INSET", 8), ("OUTSET", 9)] {
        assert!(header.contains(&format!("#define LF_UI_RULE_{name} {style}u")), "{name}");
        assert_eq!(column_rule::of(&name.to_lowercase()), Some(style));
    }
}

#[test]
fn a_rules_width_is_rounded_as_a_line_width() {
    // Security audit N2: a width under a pixel is a pixel, others whole pixels rounded down (Blink's ClampLineWidth).
    let p = page(
        "#a { columns: 2; column-rule: 1e-30px dotted red } #b { columns: 2; column-rule: 0.01px dashed red } #c { columns: 2; column-rule: 2.5px solid red }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div>",
    );
    assert_eq!(multicol(&p, "a").rule_width, 1.0);
    assert_eq!(multicol(&p, "b").rule_width, 1.0);
    assert_eq!(multicol(&p, "c").rule_width, 2.0);
}

/// A `column-height` of 0 is a height, not `auto` (Edge 159; WPT css-multicol `column-height-021`): the least the record tells
/// from none, in `columns` too, inherited too.
#[test]
fn a_column_height_of_zero_is_no_auto() {
    let p = compile(
        "<!DOCTYPE html><div id=a style='columns: 2 / 0'><p id=b style='column-height: inherit'></p></div><div id=c style='column-height: 0px'></div><div id=d style='columns: 2 / auto'></div>",
        CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() },
    );
    let height = |name: &str| p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(name)).unwrap().multicol.as_deref().map(|m| m.column_height);
    let least = Some(1.0 / 1024.0);
    assert_eq!([height("a"), height("b"), height("c"), height("d")], [least, least, least, Some(0.0)]);
}

/// What stands for a `column-height` of 0 in the record is told by no computed value.
#[test]
fn what_a_column_height_of_zero_is_sent_as_is_not_told() {
    let mut p = compile(
        "<!DOCTYPE html><div id=a style='columns: 2 / 0; column-height: 0'>a</div>",
        CompileOptions { best_effort: true, states: true, keep_compilation: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() },
    );
    let a = p.dom.find_by_id(lilyframe_compiler::html::DOCUMENT, "a").unwrap();
    let told = p.resolved_style(a, None, None, None).unwrap();
    assert!(told.iter().any(|(name, value)| *name == "column-count" && value == "2"));
    assert!(told.iter().all(|(_, value)| !value.contains("0.0009") && !value.contains("9.765")), "{told:?}");
    assert!(told.iter().any(|(name, value)| *name == "column-height" && value == "0px"), "{told:?}");
}

/// The computed values of a container's columns, as Edge 159 tells them.
#[test]
fn a_containers_column_values_are_told() {
    let mut p = compile(
        "<!DOCTYPE html><div id=a></div><div id=b style='column-height: 50px; column-wrap: wrap; column-fill: auto; column-span: all'></div><div id=c style='zoom: 2; column-height: 0; column-wrap: nowrap'></div><div id=d style='font-size: 10px; column-height: 2em'></div><div id=e style='column-height: 7px; columns: 3'></div>",
        CompileOptions { best_effort: true, states: true, keep_compilation: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() },
    );
    let mut told = |id: &str| {
        let node = p.dom.find_by_id(lilyframe_compiler::html::DOCUMENT, id).unwrap();
        let all = p.resolved_style(node, None, None, None).unwrap();
        ["column-height", "column-wrap", "column-fill", "column-span"].map(|name| all.iter().find(|(n, _)| *n == name).unwrap().1.to_string()).join(" ")
    };
    assert_eq!(told("a"), "auto auto balance none");
    assert_eq!(told("b"), "50px wrap auto all");
    assert_eq!(told("c"), "0px nowrap balance none");
    assert_eq!(told("d"), "20px auto balance none");
    assert_eq!(told("e"), "auto auto balance none");
}
