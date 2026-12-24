//! Document ABIs 41 and 43 as the hosts send them (the C# host's AbiFortyOneFortyThreeTests, the same cases): calc() of
//! a length and a percentage, a text's overflow-wrap and word-break and an inline box's unicode-bidi (`text_flags`), a
//! transformation that is the identity, an outline's paint flag; values out of their domain refused without a panic,
//! restyles equal to fresh compiles, and the style record's layout against the core's C header.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::motion::interpolate_transform;
use lilyframe_compiler::node::{Node, NodeId};
use lilyframe_compiler::ui::*;

fn options(width: f64) -> CompileOptions {
    CompileOptions { viewport_width: width, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() }
}

fn page(css: &str, body: &str) -> CompiledPage {
    compile(&html(css, body), options(800.0))
}

fn html(css: &str, body: &str) -> String {
    format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>")
}

/// A node by its id (or tag), from the root (a restyle's arena keeps nodes it does not use).
fn named(p: &CompiledPage, name: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

fn node<'a>(p: &'a CompiledPage, name: &str) -> &'a Node {
    &p.tree[named(p, name)]
}

fn text<'a>(p: &'a CompiledPage, text: &str) -> &'a Node {
    let n = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].text.as_deref() == Some(text)).unwrap_or_else(|| panic!("no text {text:?}"));
    &p.tree[n]
}

/// The tree as compared: each node's name, text, style, text style, outline and children.
fn shape(p: &CompiledPage) -> String {
    let mut out = String::new();
    let mut stack = vec![(p.root.unwrap(), 0usize)];
    while let Some((n, depth)) = stack.pop() {
        let node = &p.tree[n];
        out += &format!("{}{:?}|{:?}|{:?}|{:?}|{:?}\n", " ".repeat(depth), node.name, node.text, *node.style, node.text_style, node.outline);
        for &c in node.children.iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    out
}

fn calc(px: f32, percent: f32) -> UiLength {
    UiLength::Calc(px, percent)
}

#[test]
fn calc_of_a_length_and_a_percentage_is_sent_as_one() {
    let p = page(
        "#a { width: calc(100% - 20px); height: calc(50% + 1em); min-width: calc(10% + 2px); max-width: calc(100% - 4px) }
         #b { margin: 0 calc(50% - 10px) 4px; padding: calc(1% + 1px) 0 }
         #c { position: relative; left: calc(10px - 5%); top: calc(-1 * (10% + 2px)) }
         #d { display: flex; gap: calc(10% + 4px) 2px } #e { flex: 1 1 calc(50% - 1em) } #f { flex-basis: calc(25% + 3px) }
         #g { margin-inline: calc(5% + 1px) auto }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d><div id=e>e</div><div id=f>f</div></div><div id=g>g</div>",
    );
    let a = *node(&p, "a").style;
    assert_eq!(a.width, calc(-20.0, 100.0));
    assert_eq!(a.height, calc(16.0, 50.0));
    assert_eq!(a.min_width, calc(2.0, 10.0));
    assert_eq!(a.max_width, calc(-4.0, 100.0));
    let b = *node(&p, "b").style;
    assert_eq!((b.margin.top, b.margin.right, b.margin.bottom, b.margin.left), (UiLength::Zero, calc(-10.0, 50.0), UiLength::Points(4.0), calc(-10.0, 50.0)));
    assert_eq!((b.padding.top, b.padding.right), (calc(1.0, 1.0), UiLength::Zero));
    let c = *node(&p, "c").style;
    assert_eq!((c.inset.left, c.inset.top), (calc(10.0, -5.0), calc(-2.0, -10.0)));
    let d = *node(&p, "d").style;
    assert_eq!((d.row_gap, d.column_gap), (calc(4.0, 10.0), UiLength::Points(2.0)));
    let e = *node(&p, "e").style;
    assert_eq!((e.grow, e.shrink, e.basis), (1.0, 1.0, calc(-16.0, 50.0)));
    assert_eq!(node(&p, "f").style.basis, calc(3.0, 25.0));
    assert_eq!((node(&p, "g").style.margin.left, node(&p, "g").style.margin.right), (calc(1.0, 5.0), UiLength::Auto));
    assert!(p.unsupported.is_empty(), "{:?}", p.unsupported);
    // The percentage's float bits in the reserved word, the pixels widened from a float (the core reads both as floats).
    assert_eq!(a.width.reserved, 100f32.to_bits());
    assert_eq!(calc(0.1, 33.3).value, 0.1f32 as f64);
    assert_eq!(calc(0.1, 33.3).calc_percent(), 33.3f32);
}

#[test]
fn calc_stays_refused_where_the_core_takes_none() {
    // contain-intrinsic-size takes no calc() of both (the core refuses it), nor does a min() of two percentages that
    // depends on what they are of reduce to one bounded sum: unsupported. (text-indent takes one: e5257bf3.)
    let p = page("p { text-indent: calc(10px + 5%) } span { vertical-align: calc(2px + 10%) } #m { width: min(90%, 100% - 20px) }", "<p>x <span>y</span></p><div id=m>m</div>");
    assert_eq!(node(&p, "p").style.text_indent, calc(10.0, 5.0));
    assert_eq!(node(&p, "m").style.width, UiLength::Auto);
    assert!(!p.unsupported.iter().any(|u| u.starts_with("text-indent")), "{:?}", p.unsupported);
    // (vertical-align's is of the line, whose height is known here.)
    assert!(!p.unsupported.iter().any(|u| u.starts_with("vertical-align")), "{:?}", p.unsupported);
    assert!(p.unsupported.iter().any(|u| u.starts_with("width: min(")), "{:?}", p.unsupported);
}

/// min(), max() and clamp() of a percentage and lengths (document ABI 51) wherever a calc() of both is taken, units as
/// lengths; what they are for bases from 0 to 2000 is what CSS math makes of them.
#[test]
fn min_max_and_clamp_of_a_length_and_a_percentage_are_sent_as_one() {
    let p = page(
        "#a { width: min(100% - 2rem, 75em); height: max(50%, 10px); max-width: clamp(100px, 50%, 20em) }
         #b { margin: 0 max(16px, (100% - 600px) / 2); padding: clamp(1rem, 5%, 3rem) min(5%, 24px) }
         #c { position: absolute; left: calc(-1 * min(10%, 40px)); right: calc(50% - min(50%, 300px)) }
         #d { display: flex; gap: min(2%, 1em) } #e { flex: 0 1 max(25%, 80px) }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d><div id=e>e</div></div>",
    );
    let a = *node(&p, "a").style;
    assert_eq!((a.width, a.height, a.max_width), (UiLength::Min(-32.0, 100.0, 1200.0), UiLength::Max(0.0, 50.0, 10.0), UiLength::Clamp(100.0, 50.0, 320.0)));
    let b = *node(&p, "b").style;
    assert_eq!((b.margin.left, b.margin.right, b.margin.top), (UiLength::Max(-300.0, 50.0, 16.0), UiLength::Max(-300.0, 50.0, 16.0), UiLength::Zero));
    assert_eq!((b.padding.top, b.padding.left), (UiLength::Clamp(16.0, 5.0, 48.0), UiLength::Min(0.0, 5.0, 24.0)));
    let c = *node(&p, "c").style;
    assert_eq!(c.inset.left, UiLength::Max(0.0, -10.0, -40.0));
    // Two percentages in one sum: `50% - min(50%, 300px)` is no bounded sum of one.
    assert_eq!(c.inset.right, UiLength::Auto);
    assert_eq!(p.unsupported.len(), 1, "{:?}", p.unsupported);
    assert_eq!(node(&p, "d").style.column_gap, UiLength::Min(0.0, 2.0, 16.0));
    assert_eq!(node(&p, "e").style.basis, UiLength::Max(0.0, 25.0, 80.0));
    // The percentage's float bits in the reserved word; the pixels' and the limit's in the value's halves.
    assert_eq!((a.width.unit, a.width.reserved), (UiLengthUnit::Min, 100f32.to_bits()));
    assert_eq!(a.width.value.to_bits(), u64::from(1200f32.to_bits()) << 32 | u64::from((-32f32).to_bits()));
    assert_eq!((a.width.bounds(), a.width.calc_percent()), (Some((-32.0, 1200.0)), 100.0));
    assert_eq!((calc(1.0, 2.0).bounds(), UiLength::Points(3.0).calc_percent()), (None, 0.0));
}

#[test]
fn grid_tracks_take_math_of_a_length_and_a_percentage() {
    let p = page(
        "#a { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 16rem), 1fr)) }
         #b { display: grid; grid-template-columns: [x] calc(50% - 1em) minmax(0, max(20%, 100px)) [y] fit-content(clamp(10px, 5%, 2em)); grid-auto-rows: min(10% + 4px, 40px) }
         #c { display: grid; grid-template-columns: min(90%, 100% - 20px) 1fr }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div>",
    );
    let grid = |id: &str| node(&p, id).grid.clone().unwrap_or_default();
    assert_eq!(grid("a").columns.as_deref(), Some("repeat(auto-fit, minmax(min(100% + 0px, 256px), 1fr))"));
    assert_eq!(
        grid("b").columns.as_deref(),
        Some("[x] calc(50% + -16px) minmax(0px, max(20% + 0px, 100px)) [y] fit-content(clamp(10px, 5%, 32px))")
    );
    assert_eq!(grid("b").auto_rows.as_deref(), Some("min(10% + 4px, 40px)"));
    assert_eq!(grid("c").columns, None);
    assert_eq!(p.unsupported.len(), 1, "{:?}", p.unsupported);
}

#[test]
fn calc_out_of_a_floats_domain_is_held_or_refused_without_a_panic() {
    // A part a float cannot hold (an overflow to an infinity, NaN from infinities taken away) is never sent. Added up, it is
    // the longest length or none, as Chromium 152 has it but for the sum of two opposite infinities (0 there, and the
    // rest: 5 %). Written as such, the declaration is refused, where Chromium has the longest too.
    let longest = UiLength::Points(33554428.0);
    for (value, width) in [
        ("calc(1e39px + 1%)", UiLength::Auto),
        ("calc(10px + 1e39%)", UiLength::Auto),
        ("calc(1e308px * 10 + 5%)", longest),
        ("calc(1e308px * 10 - 1e308px * 10 + 5%)", UiLength::Points(0.0)),
        ("calc(100% - 1e400px)", UiLength::Points(0.0)),
        ("calc(50% / 0 + 1px)", longest),
        ("calc((100% - 20px) * 1e300 * 1e300)", UiLength::Points(0.0)),
        ("min(100%, 1e39px)", UiLength::Auto),
        ("clamp(-1e39px, 5%, 10px)", UiLength::Auto),
        ("max(5% - 1e400px, 10px)", UiLength::Points(10.0)),
    ] {
        let p = page(&format!("#a {{ width: {value} }}"), "<div id=a>a</div>");
        let w = node(&p, "a").style.width;
        assert!(w.unit != UiLengthUnit::Calc || ((w.value as f32).is_finite() && w.calc_percent().is_finite()), "{value}: {w:?}");
        assert_eq!(w, width, "{value}");
    }
    // One a float holds is the longest a box can be.
    let p = page("#a { width: calc(3e38px + 1%) }", "<div id=a>a</div>");
    assert_eq!(node(&p, "a").style.width, calc(33554428.0, 1.0));
}

#[test]
fn a_texts_overflow_wrap_and_word_break_go_on_its_leaf() {
    let p = page(
        "#a { overflow-wrap: break-word } #b { word-wrap: break-word } #c { overflow-wrap: anywhere; word-break: break-all }
         #d { word-break: keep-all } #e { word-break: break-word } #f { word-wrap: break-word; overflow-wrap: normal }
         #g { overflow-wrap: normal; word-wrap: anywhere } #h { word-break: auto-phrase }",
        "<p id=a>aa</p><p id=b>bb</p><p id=c>cc <span>inherited</span></p><p id=d>dd</p><p id=e>ee</p><p id=f>ff</p><p id=g>gg</p><p id=h>hh</p>",
    );
    let flags = |t: &str| text(&p, t).style.text_flags;
    assert_eq!(flags("aa"), UiTextFlags::OverflowWrapBreakWord);
    // word-wrap is overflow-wrap's other name: the later of the two wins.
    assert_eq!(flags("bb"), UiTextFlags::OverflowWrapBreakWord);
    assert_eq!(flags("ff"), UiTextFlags::None);
    assert_eq!(flags("gg"), UiTextFlags::OverflowWrapAnywhere);
    assert_eq!(flags("cc "), UiTextFlags(UiTextFlags::OverflowWrapAnywhere.0 | UiTextFlags::WordBreakBreakAll.0));
    // Inherited.
    assert_eq!(flags("inherited"), flags("cc "));
    assert_eq!(flags("dd"), UiTextFlags::WordBreakKeepAll);
    assert_eq!(flags("ee"), UiTextFlags::WordBreakBreakWord);
    // A value the core has no bits for: normal, and said so; the boxes carry none of a text's bits.
    assert_eq!(flags("hh"), UiTextFlags::None);
    assert!(p.unsupported.iter().any(|u| u == "word-break: auto-phrase on text"), "{:?}", p.unsupported);
    assert!(!p.unsupported.iter().any(|u| u.starts_with("overflow-wrap") || u.starts_with("word-wrap") || u.starts_with("word-break: break")), "{:?}", p.unsupported);
    assert_eq!(node(&p, "a").style.text_flags, UiTextFlags::None);
}

#[test]
fn an_inline_boxs_unicode_bidi_goes_on_its_box_from_the_html_sheet_and_css() {
    let p = page(
        "#o { unicode-bidi: bidi-override } #e { unicode-bidi: embed } #p { unicode-bidi: -webkit-plaintext } .in { display: inline }
         #i { unicode-bidi: inherit } #bad { unicode-bidi: sideways }",
        "<p id=para><bdo dir=rtl id=bdo>ABC <span id=child>D</span></bdo> <bdi id=bdi>x</bdi> <span dir=rtl id=dir>y</span>
         <span dir=foo id=nodir>z</span> <span id=o>o</span> <span id=e>e<span id=i>i</span></span> <span id=p>p</span>
         <div class=in id=div>inline div</div> <canvas dir=rtl id=img></canvas> <span id=bad>bad</span> <output id=out>9</output></p>",
    );
    let bidi = |id: &str| node(&p, id).style.text_flags;
    assert_eq!(bidi("bdo"), UiTextFlags::UnicodeBidiIsolateOverride);
    // Not inherited.
    assert_eq!(bidi("child"), UiTextFlags::None);
    assert_eq!(bidi("bdi"), UiTextFlags::UnicodeBidiIsolate);
    assert_eq!(bidi("out"), UiTextFlags::UnicodeBidiIsolate);
    assert_eq!(bidi("dir"), UiTextFlags::UnicodeBidiIsolate);
    // An invalid dir is no isolate.
    assert_eq!(bidi("nodir"), UiTextFlags::None);
    assert_eq!(bidi("o"), UiTextFlags::UnicodeBidiBidiOverride);
    assert_eq!(bidi("e"), UiTextFlags::UnicodeBidiEmbed);
    assert_eq!(bidi("i"), UiTextFlags::UnicodeBidiEmbed);
    assert_eq!(bidi("p"), UiTextFlags::UnicodeBidiPlaintext);
    // A div made inline keeps the sheet's isolate; a block sends none (its lines are their own paragraph), nor does a
    // replaced element (an atomic box, a measured leaf that has no text fields).
    assert_eq!(bidi("div"), UiTextFlags::UnicodeBidiIsolate);
    assert_eq!(bidi("para"), UiTextFlags::None);
    assert_eq!(bidi("img"), UiTextFlags::None);
    // An invalid value is dropped as the browser drops it.
    assert_eq!(bidi("bad"), UiTextFlags::None);
    assert!(p.warnings.iter().any(|w| w.contains("unicode-bidi: sideways")), "{:?}", p.warnings);
    // Its text carries none of the box's bits.
    assert_eq!(text(&p, "ABC ").style.text_flags, UiTextFlags::None);
}

#[test]
fn an_inline_box_around_a_block_keeps_its_unicode_bidi() {
    // A block inside an inline box splits it (block-in-inline, laid out by the core): the box stays inline, its bidi
    // bits on it as on any inline box.
    let p = page("", "<span dir=rtl id=s>a<div>b</div></span>");
    assert_eq!(node(&p, "s").style.display, UiDisplay::Inline);
    assert_eq!(node(&p, "s").style.text_flags, UiTextFlags::UnicodeBidiIsolate);
}

#[test]
fn a_transformation_is_none_only_for_none() {
    let p = page(
        "#a { transform: scale(1) } #b { transform: translate(0) } #c { transform: rotate(0deg); transform-origin: 10px 20px }
         #d { transform: none } #e { scale: 1 } #f { translate: 0 0 } #g { transform: scale(2) } #h { rotate: none }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div><div id=e>e</div><div id=f>f</div><div id=g>g</div><div id=h>h</div>",
    );
    for id in ["a", "b", "c", "e", "f"] {
        assert_eq!(node(&p, id).style.transform, UiTransform::IDENTITY, "#{id}");
        assert!(!node(&p, id).style.transform.is_none(), "#{id}");
    }
    for id in ["d", "h"] {
        assert_eq!(node(&p, id).style.transform, UiTransform::default(), "#{id}");
    }
    assert_eq!(node(&p, "g").style.transform.a, 2.0);
    // Between two nones a transition has none; with a transformation at one end the identity stays one.
    let none = UiTransform::default();
    assert_eq!(interpolate_transform(&none, &none, 0.5), none);
    assert_eq!(interpolate_transform(&none, &UiTransform::IDENTITY, 0.5), UiTransform::IDENTITY);
    let scaled = UiTransform::new(2.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(interpolate_transform(&scaled, &none, 1.0), UiTransform::IDENTITY);
}

#[test]
fn an_outline_sets_the_paint_flag_of_its_box() {
    let p = page(
        "#a { outline: 2px solid red } #b { outline-style: auto } #c { outline: 0 solid red } #d { outline: 3px dashed; visibility: hidden }
         #e { outline: none } #f { outline-style: dotted } #g { outline-width: 4px }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div><div id=e>e</div><div id=f>f</div><div id=g>g</div>",
    );
    let flags = |id: &str| (node(&p, id).style.paint_flags, node(&p, id).outline.is_some());
    assert_eq!(flags("a"), (UiPaintFlags::Outline, true));
    assert_eq!(flags("b"), (UiPaintFlags::Outline, true));
    assert_eq!(flags("c"), (UiPaintFlags::None, false));
    assert_eq!(flags("d"), (UiPaintFlags::None, false));
    assert_eq!(flags("e"), (UiPaintFlags::None, false));
    // outline-style alone: medium (3 px).
    assert_eq!(flags("f"), (UiPaintFlags::Outline, true));
    // A width without a style draws none.
    assert_eq!(flags("g"), (UiPaintFlags::None, false));
    // Its text gets none.
    assert_eq!(text(&p, "a").style.paint_flags, UiPaintFlags::None);
}

#[test]
fn an_outlines_offset_and_width_stay_within_the_cores_coordinates() {
    // Security audit E1: an offset of 1e8 px made a ring of 400 million dots; both are bounded to LF_UI_MAX_COORDINATE.
    let p = page(
        "#a { outline: 1px dotted red; outline-offset: 1000000000000px } #b { outline: 1e12px dashed red; outline-offset: -1e12px }
         #c { outline: 2px dotted red; outline-offset: 100000px } #d { outline: 1px dotted red; outline-offset: 1e400px }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div>",
    );
    let outline = |id: &str| node(&p, id).outline.as_ref().map(|o| (o.width, o.offset));
    assert_eq!(outline("a"), Some((1.0, 1e9)));
    assert_eq!(outline("b"), Some((1e9, -1e9)));
    assert_eq!(outline("c"), Some((2.0, 1e5)));
    // An offset out of any double is refused: none.
    assert_eq!(outline("d"), Some((1.0, 0.0)));
}

#[test]
fn an_outlines_width_is_rounded_as_a_line_width() {
    // Security audit N2: a width under a pixel is a pixel, others whole pixels rounded down (Blink's ClampLineWidth).
    let p = page(
        "#a { outline: 1e-30px dotted red } #b { outline: 0.5px dashed red } #c { outline: 2.7px solid red } #d { outline: thin dotted red }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div>",
    );
    let width = |id: &str| node(&p, id).outline.as_ref().map(|o| o.width);
    assert_eq!(width("a"), Some(1.0));
    assert_eq!(width("b"), Some(1.0));
    assert_eq!(width("c"), Some(2.0));
    assert_eq!(width("d"), Some(1.0));
}

const STATES: &str = "#x:hover { outline: 2px solid blue; width: calc(50% - 4px); word-break: break-all; transform: scale(1) }
    #y:focus { outline: auto } #z:hover { unicode-bidi: bidi-override; overflow-wrap: anywhere }
    @media (max-width: 600px) { #x { margin: 0 calc(10% + 2px) } #z { unicode-bidi: isolate } #w { word-wrap: break-word } }";
const STATES_BODY: &str = "<div id=x>hover me</div><div id=y tabindex=0>focus me</div> <span id=z>zz</span><p id=w>ww</p>";

#[test]
fn a_restyle_gives_the_page_compiled_in_that_state_or_at_that_width() {
    let mut p = compile(&html(STATES, STATES_BODY), options(800.0));
    let (x, z) = (named(&p, "x"), named(&p, "z"));
    p.apply_states(Some(x), None, None, false);
    let hovered = compile(&html(&STATES.replace("#x:hover", "#x"), STATES_BODY), options(800.0));
    assert_eq!(shape(&p), shape(&hovered));
    assert_eq!(node(&p, "x").style.paint_flags, UiPaintFlags::Outline);
    assert_eq!(node(&p, "x").style.width, calc(-4.0, 50.0));
    assert_eq!(node(&p, "x").style.transform, UiTransform::IDENTITY);
    p.apply_states(Some(z), None, None, false);
    let z_hovered = compile(&html(&STATES.replace("#z:hover", "#z"), STATES_BODY), options(800.0));
    assert_eq!(shape(&p), shape(&z_hovered));
    assert_eq!(node(&p, "z").style.text_flags, UiTextFlags::UnicodeBidiBidiOverride);
    let y = named(&p, "y");
    p.apply_states(None, None, Some(y), false);
    let focused = compile(&html(&STATES.replace("#y:focus", "#y"), STATES_BODY), options(800.0));
    assert_eq!(shape(&p), shape(&focused));
    p.apply_states(None, None, None, false);
    assert_eq!(shape(&p), shape(&compile(&html(STATES, STATES_BODY), options(800.0))));
    for width in [500.0, 800.0, 500.0] {
        p.resize(width, 600.0);
        assert_eq!(shape(&p), shape(&compile(&html(STATES, STATES_BODY), options(width))), "at {width}");
    }
    assert_eq!(node(&p, "z").style.text_flags, UiTextFlags::UnicodeBidiIsolate);
    assert_eq!(text(&p, "ww").style.text_flags, UiTextFlags::OverflowWrapBreakWord);
    assert_eq!(node(&p, "x").style.margin.right, calc(2.0, 10.0));
}

/// The style record's members where the core's C header puts them (`/* offset N */` in `lf_ui_style`), and its size.
#[test]
fn the_style_record_is_laid_out_as_the_c_header_says() {
    let header = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../lilyframe-ui/include/lilyframe_ui.h")).unwrap();
    let start = header.find("typedef struct lf_ui_style {").unwrap();
    let end = start + header[start..].find("} lf_ui_style;").unwrap();
    let mut checked = 0;
    for line in header[start..end].lines().skip(1) {
        let Some(at) = line.find("/* offset ") else { continue };
        let declaration = line[..at].trim().trim_end_matches(';');
        let name = declaration.rsplit(' ').next().unwrap().split('[').next().unwrap();
        let offset: usize = line[at + 10..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
        // The generated record keeps the C# names: zindex for z_index, float for float_side.
        let rust = match name {
            "z_index_kind" => "zindex_kind",
            "z_index" => "zindex",
            "float_side" => "float",
            other => other,
        };
        let found = STYLE_FIELDS.iter().find(|(n, _)| *n == rust).unwrap_or_else(|| panic!("{name} is not in the record"));
        assert_eq!(found.1, offset, "{name}");
        checked += 1;
    }
    // Document ABI 45's orphans, widows, baseline_flags and radii_y among them (936 to 976): the whole record.
    assert!(checked >= 100, "{checked} members");
    assert_eq!(core::mem::size_of::<UiStyle>(), 976);
    assert!(header.contains("} lf_ui_style;                  /* size 976 */"));
    assert_eq!(core::mem::size_of::<UiLength>(), 16);
    assert!(header.contains("#define LF_UI_LENGTH_CALC 7u"));
    assert_eq!(UiLengthUnit::Calc.0, 7);
    assert!(header.contains("#define LF_UI_LENGTH_MIN 8u") && header.contains("#define LF_UI_LENGTH_MAX 9u"));
    assert!(header.contains("#define LF_UI_LENGTH_CLAMP 10u"));
    assert!(header.contains("#define LF_UI_LENGTH_SIZE 11u"));
    assert_eq!(UiLengthUnit::Size.0, 11);
    assert_eq!((UiLengthUnit::Min.0, UiLengthUnit::Max.0, UiLengthUnit::Clamp.0), (8, 9, 10));
    assert!(header.contains("#define LF_UI_PAINT_FLAG_OUTLINE (1u << 0)"));
    assert_eq!(UiPaintFlags::Outline.0, 1);
    assert!(header.contains("#define LF_UI_PAINT_FLAG_STACKING_CONTEXT (1u << 1)"));
    assert_eq!(UiPaintFlags::StackingContext.0, 2);
    for (define, value) in [
        ("LF_UI_BASELINE_IGNORES_OVERFLOW", UiBaselineFlags::IgnoresOverflow),
        ("LF_UI_BASELINE_EDGE_MARGIN", UiBaselineFlags::EdgeMargin),
        ("LF_UI_BASELINE_EDGE_BORDER", UiBaselineFlags::EdgeBorder),
        ("LF_UI_BASELINE_EDGE_CONTENT", UiBaselineFlags::EdgeContent),
        ("LF_UI_BASELINE_SOURCE_AUTO", UiBaselineFlags::SourceAuto),
        ("LF_UI_BASELINE_SOURCE_FIRST", UiBaselineFlags::SourceFirst),
        ("LF_UI_BASELINE_SOURCE_LAST", UiBaselineFlags::SourceLast),
    ] {
        assert!(header.contains(&format!("#define {define} {}u", value.0)), "{define}");
    }
    for (define, value) in [
        ("LF_UI_TEXT_FLAGS_OVERFLOW_WRAP_BREAK_WORD", UiTextFlags::OverflowWrapBreakWord),
        ("LF_UI_TEXT_FLAGS_OVERFLOW_WRAP_ANYWHERE", UiTextFlags::OverflowWrapAnywhere),
        ("LF_UI_TEXT_FLAGS_WORD_BREAK_BREAK_ALL", UiTextFlags::WordBreakBreakAll),
        ("LF_UI_TEXT_FLAGS_WORD_BREAK_KEEP_ALL", UiTextFlags::WordBreakKeepAll),
        ("LF_UI_TEXT_FLAGS_WORD_BREAK_BREAK_WORD", UiTextFlags::WordBreakBreakWord),
        ("LF_UI_TEXT_FLAGS_UNICODE_BIDI_EMBED", UiTextFlags::UnicodeBidiEmbed),
        ("LF_UI_TEXT_FLAGS_UNICODE_BIDI_ISOLATE", UiTextFlags::UnicodeBidiIsolate),
        ("LF_UI_TEXT_FLAGS_UNICODE_BIDI_BIDI_OVERRIDE", UiTextFlags::UnicodeBidiBidiOverride),
        ("LF_UI_TEXT_FLAGS_UNICODE_BIDI_ISOLATE_OVERRIDE", UiTextFlags::UnicodeBidiIsolateOverride),
        ("LF_UI_TEXT_FLAGS_UNICODE_BIDI_PLAINTEXT", UiTextFlags::UnicodeBidiPlaintext),
        ("LF_UI_TEXT_FLAGS_UNICODE_BIDI_PLAINTEXT_ALIGNED", UiTextFlags::UnicodeBidiPlaintextAligned),
    ] {
        assert!(header.contains(&format!("#define {define} {}u", value.0)), "{define}");
    }
}

/// The same layout from C: `tests/c/style_layout.c` (static asserts over `lilyframe_ui.h`: the record's size, the
/// members of ABIs 41 and 43 at their offsets, the units and flags the compilers send) compiled by the system's C
/// compiler, warnings as errors, and run. Skipped without one (`CC`, else `cc`); checked with MSVC /W4 /WX on Windows.
#[test]
fn the_style_record_is_laid_out_so_for_a_c_compiler_too() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = std::env::temp_dir().join(format!("lfc-style-layout-{}", std::process::id()));
    let compiler = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let Ok(status) = std::process::Command::new(&compiler)
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-I"])
        .arg(root.join("../lilyframe-ui/include"))
        .arg(root.join("tests/c/style_layout.c"))
        .arg("-o")
        .arg(&out)
        .status()
    else {
        eprintln!("no C compiler ({compiler}): skipped");
        return;
    };
    assert!(status.success(), "lilyframe_ui.h did not compile, or an offset differs from what the compilers write");
    assert!(std::process::Command::new(&out).status().expect("it runs").success());
    std::fs::remove_file(out).ok();
}
