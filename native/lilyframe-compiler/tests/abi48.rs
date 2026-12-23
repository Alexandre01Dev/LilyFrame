//! Document ABI 48 as the compilers write it (native/lilyframe-compiler/PORT.md, "Written: document ABI 48"; the C#
//! host's Abi48Tests, the same cases): text-align-last, overflow-y, collapsed table tracks, safe alignment, content
//! baselines, flex-line-count and initial-letter, in free bits of existing words; what Edge 158 refuses ignored, nothing
//! refused any more; restyles equal to fresh compiles.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::record::{prop, record};
use lilyframe_compiler::ui::*;
use std::collections::HashMap;

#[path = "support/nodes.rs"]
mod nodes;
use nodes::{named, node};

fn options(width: f64) -> CompileOptions {
    CompileOptions { viewport_width: width, viewport_height: 600.0, states: true, best_effort: false, ..CompileOptions::default() }
}

fn html(css: &str, body: &str) -> String {
    format!("<!doctype html><html><head><style>body {{ margin: 0; font: 16px Arial }} {css}</style></head><body>{body}</body></html>")
}

fn page(css: &str, body: &str) -> CompiledPage {
    compile(&html(css, body), options(800.0))
}

/// The first text leaf under a node.
fn text_of<'a>(p: &'a CompiledPage, name: &str) -> &'a Node {
    let at = p.tree.descendants_and_self(named(p, name)).into_iter().find(|&n| p.tree[n].text.is_some()).expect("a text");
    &p.tree[at]
}

fn shape(p: &CompiledPage) -> String {
    let mut out = String::new();
    let mut stack = vec![(p.root.unwrap(), 0usize)];
    while let Some((n, depth)) = stack.pop() {
        let node = &p.tree[n];
        out += &format!("{}{:?}|{:?}|{:?}\n", " ".repeat(depth), node.name, node.text, *node.style);
        for &c in node.children.iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    out
}

fn compiled(p: &CompiledPage) {
    assert!(p.unsupported.is_empty(), "refused: {:?}", p.unsupported);
}

/// text_align's bits 8 to 11.
fn last(n: &Node) -> u32 {
    n.style.text_align.0 >> 8
}

#[test]
fn text_align_last_goes_in_text_aligns_bits_8_to_11() {
    let p = page(
        "#s { text-align-last: start } #e { text-align-last: end } #l { text-align-last: left } #r { text-align-last: right }
         #c { text-align-last: center } #j { text-align: justify; text-align-last: justify } #a { text-align-last: auto }
         .rtl { direction: rtl } #bad { text-align-last: center } #bad > div { text-align-last: match-parent }
         #bad > p { text-align-last: start end } #bad > span { text-align-last: foo } #i { text-align-last: initial }",
        "<div id=s>s</div><div id=e>e</div><div id=l>l</div><div id=r>r</div><div id=c>c<p id=c1>c1</p></div><div id=j>j</div>
         <div id=a>a</div><div class=rtl><div id=rl style='text-align-last: left'>rl</div><div id=rr style='text-align-last: right'>rr</div></div>
         <div id=bad><div id=b1>b1</div><p id=b2>b2</p><span id=b3>b3</span><div id=i>i</div></div>",
    );
    compiled(&p);
    for (name, value) in [("s", 1), ("e", 2), ("l", 1), ("r", 2), ("c", 3), ("j", 4), ("a", 0), ("rl", 2), ("rr", 1)] {
        assert_eq!(last(node(&p, name)), value, "#{name}");
        // The text leaves and the container alike; text-align stays in the low byte.
        assert_eq!(last(text_of(&p, name)), value, "#{name}'s text");
    }
    assert_eq!(node(&p, "j").style.text_align.0 & 0xff, UiTextAlign::Justify.0);
    // Inherited.
    assert_eq!(last(node(&p, "c1")), 3);
    // match-parent (behind a flag in Edge 158), two keywords, an unknown one: ignored, the parent's kept.
    for name in ["b1", "b2", "b3"] {
        assert_eq!(last(node(&p, name)), 3, "#{name}");
    }
    assert!(p.warnings.iter().any(|w| w.contains("text-align-last: match-parent")), "{:?}", p.warnings);
    // initial is auto.
    assert_eq!(last(node(&p, "i")), 0);
}

fn axes(n: &Node) -> (UiOverflow, UiOverflow) {
    lot48::overflow_axes(n.style.overflow)
}

#[test]
fn overflow_axes_are_the_computed_pair() {
    use UiOverflow as O;
    let p = page(
        "div { width: 50px; height: 50px }
         #vh { overflow-x: visible; overflow-y: hidden } #hv { overflow-x: hidden } #cs { overflow-x: clip; overflow-y: scroll }
         #ac { overflow: auto clip } #cv { overflow-x: clip } #vc { overflow-y: clip } #sa { overflow: scroll auto }
         #o { overflow-y: overlay } #oo { overflow: overlay } #hh { overflow: hidden } #bad { overflow: hidden; overflow-x: sideways }
         #ta { overflow: auto } #th { overflow-x: hidden } #thh { overflow: hidden } #thc { overflow: hidden clip } #tc { overflow-x: clip }",
        "<div id=vh></div><div id=hv></div><div id=cs></div><div id=ac></div><div id=cv></div><div id=vc></div><div id=sa></div>
         <div id=o></div><div id=oo></div><div id=hh></div><div id=bad></div>
         <table id=ta><tr><td>a</td></tr></table><table id=th><tr><td>a</td></tr></table><table id=thh><tr><td>a</td></tr></table>
         <table id=thc><tr><td>a</td></tr></table><table id=tc><tr><td>a</td></tr></table>",
    );
    compiled(&p);
    let cases = [
        // visible beside a scrolling axis is auto (Blink's StyleAdjuster::AdjustOverflow).
        ("vh", (O::Auto, O::Hidden)),
        ("hv", (O::Hidden, O::Auto)),
        // clip beside one stays clip (SingleAxisScrollContainers).
        ("cs", (O::Clip, O::Scroll)),
        ("ac", (O::Auto, O::Clip)),
        // clip and visible stay as they are.
        ("cv", (O::Clip, O::Visible)),
        ("vc", (O::Visible, O::Clip)),
        ("sa", (O::Scroll, O::Auto)),
        // overlay is auto.
        ("o", (O::Auto, O::Auto)),
        ("oo", (O::Auto, O::Auto)),
        ("hh", (O::Hidden, O::Hidden)),
        ("bad", (O::Hidden, O::Hidden)),
        // A table takes hidden and visible only; a conflicting pair is visible on both.
        ("ta", (O::Visible, O::Visible)),
        ("th", (O::Visible, O::Visible)),
        ("thh", (O::Hidden, O::Hidden)),
        ("thc", (O::Visible, O::Visible)),
        ("tc", (O::Clip, O::Visible)),
    ];
    for (name, pair) in cases {
        assert_eq!(axes(node(&p, name)), pair, "#{name}");
    }
    // The word: overflow-x in the low byte, overflow-y plus one in bits 8 to 11 when it differs.
    assert_eq!(node(&p, "vh").style.overflow.0, 3 | 2 << 8);
    assert_eq!(node(&p, "cv").style.overflow.0, 4 | 1 << 8);
    assert_eq!(node(&p, "hh").style.overflow.0, 1);
}

#[test]
fn the_viewport_takes_each_axis_of_the_root_or_the_body() {
    let viewport = |css: &str| {
        let p = page(css, "<div>x</div>");
        compiled(&p);
        let html = node(&p, "html").style.overflow;
        let body = node(&p, "body").style.overflow;
        (lot48::overflow_axes(p.viewport.as_ref().unwrap().overflow), html, body)
    };
    use UiOverflow as O;
    // html's computed (hidden, auto): the viewport's, html visible.
    assert_eq!(viewport("html { overflow-x: hidden }"), ((O::Hidden, O::Auto), O::Visible, O::Visible));
    // html visible on both axes: the body's, clip as hidden and visible as auto on each axis.
    assert_eq!(viewport("body { overflow-x: clip }"), ((O::Hidden, O::Auto), O::Visible, O::Visible));
    assert_eq!(viewport("body { overflow: scroll hidden }"), ((O::Scroll, O::Hidden), O::Visible, O::Visible));
    assert_eq!(viewport(""), ((O::Auto, O::Auto), O::Visible, O::Visible));
}

fn collapsed(n: &Node) -> bool {
    n.style.table_layout.0 & UiTableLayout::TrackCollapsed.0 != 0
}

#[test]
fn visibility_collapse_marks_table_tracks_and_hides_the_rest() {
    let p = page(
        ".c { visibility: collapse } #v { visibility: visible } #f { table-layout: fixed }",
        "<table id=f><colgroup id=cg class=c><col id=c1></colgroup><col id=c2 class=c>
           <tbody id=g class=c><tr id=r1><td id=d1>a</td></tr><tr id=r2 style='visibility: visible'><td>b</td></tr></tbody>
           <tbody id=g2><tr id=r3 class=c><td id=d3>c</td></tr><tr id=r4><td>d</td></tr></tbody></table>
         <div id=div class=c>e</div><span id=span class=c>f</span>
         <table><tr><td id=cell class=c>g</td></tr></table>
         <table><tr id=abs class=c style='position: absolute'><td>h</td></tr></table>",
    );
    compiled(&p);
    // The tracks whose computed visibility is collapse: a group and what inherits it, a column, a row.
    for name in ["cg", "c1", "c2", "g", "r1", "r3"] {
        assert!(collapsed(node(&p, name)), "#{name}");
    }
    for name in ["r2", "g2", "r4", "f"] {
        assert!(!collapsed(node(&p, name)), "#{name}");
    }
    // table-layout stays in the low bits.
    assert_eq!(node(&p, "f").style.table_layout.0 & 0xff, UiTableLayout::Fixed.0);
    // A cell, a block, an inline box, a blockified row: hidden, no bit (the core refuses it there).
    for name in ["d1", "d3", "div", "span", "cell", "abs"] {
        assert!(!collapsed(node(&p, name)), "#{name}");
    }
    assert_eq!(text_of(&p, "div").text_style.rgba & 0xFF, 0, "collapse hides as hidden does");
}

/// Document ABI 50: a `border-style: hidden` side is marked in `table_layout`'s bits 12 to 15 (it wins the conflicts of
/// collapsed borders), its width 0; the table layout's own bits stay.
#[test]
fn hidden_border_sides_are_marked_in_table_layout() {
    let p = page(
        "table { border-collapse: collapse; table-layout: fixed } td { border: 5px solid }
         #h { border: 10px hidden } #t { border-top-style: hidden } #l { border-left: 3px hidden; border-right-style: dotted }",
        "<table id=f><tr id=r style='border-bottom: 2px hidden'><td id=h>a</td><td id=t>b</td><td id=l>c</td><td id=s>d</td></tr></table>",
    );
    compiled(&p);
    let sides = |name: &str| node(&p, name).style.table_layout.0 & border_hidden::ALL;
    assert_eq!(sides("h"), border_hidden::ALL);
    assert_eq!(sides("t"), border_hidden::TOP);
    assert_eq!(sides("l"), border_hidden::LEFT);
    assert_eq!(sides("r"), border_hidden::BOTTOM);
    assert_eq!(sides("s"), 0);
    assert_eq!(sides("f"), 0);
    assert_eq!(node(&p, "f").style.table_layout.0 & 0xff, UiTableLayout::Fixed.0);
    // A hidden side has no width.
    assert_eq!(node(&p, "h").style.border.top, 0.0);
    assert_eq!(node(&p, "l").style.border.left, 0.0);
    assert_eq!(node(&p, "t").style.border.left, 5.0);
}

#[test]
fn safe_is_or_ed_into_the_four_alignments() {
    let safe = UiAlign::Safe.0;
    let p = page(
        ".f { display: flex; flex-wrap: wrap }
         #a { align-items: safe center; align-content: safe flex-end; justify-content: safe center }
         #b { align-items: unsafe center; align-content: unsafe end; justify-content: unsafe flex-start }
         #c > div { align-self: safe end } #c > p { align-self: safe self-start }
         #d { justify-content: safe left } #e { justify-content: safe right }
         #x { align-items: safe; align-content: safe stretch; justify-content: safe space-between }
         #y { align-items: safe left; align-self: safe auto; justify-content: safe }
         .o { align-content: unsafe end } #p { place-content: unsafe center }
         #z { place-content: safe center } #w { place-items: safe center } #w > div { place-self: unsafe end safe start }",
        "<div class=f id=a>a</div><div class=f id=b>b</div><div class=f id=c><div id=c1>c</div><p id=c2>p</p></div>
         <div class=f id=d>d</div><div class=f id=e>e</div><div class=f id=x><div id=x1>x</div></div><div class=f id=y><div id=y1>y</div></div>
         <div class=f id=z>z</div><div class=f id=w><div id=w1>w</div></div><div class=f id=n>n</div>
         <div class=o id=o>o</div><div id=p>p</div><div class=o id=q style='align-content: safe end'>q</div>",
    );
    compiled(&p);
    let s = |name: &str| *node(&p, name).style;
    assert_eq!(s("a").align_items.0, UiAlign::Center.0 | safe);
    assert_eq!(s("a").align_content.0, UiAlignContent::FlexEnd.0 | safe);
    assert_eq!(s("a").justify_content.0, UiJustifyContent::Center.0 | safe);
    // unsafe is the default: no bit.
    assert_eq!(s("b").align_items, UiAlign::Center);
    assert_eq!(s("b").align_content, UiAlignContent::FlexEnd);
    assert_eq!(s("b").justify_content, UiJustifyContent::FlexStart);
    // (But for the content of a block, which is safe unless it says otherwise.)
    assert_eq!(s("o").align_content.0, UiAlignContent::FlexEnd.0 | UiAlign::Unsafe.0);
    assert_eq!(s("p").align_content.0, UiAlignContent::Center.0 | UiAlign::Unsafe.0);
    assert_eq!(s("q").align_content.0, UiAlignContent::FlexEnd.0 | safe);
    assert_eq!(s("c1").align_self.0, UiAlign::FlexEnd.0 | safe);
    assert_eq!(s("c2").align_self.0, UiAlign::FlexStart.0 | safe);
    // left and right on justify-content, safe kept.
    assert_eq!(s("d").justify_content.0, UiJustifyContent::FlexStart.0 | safe);
    assert_eq!(s("e").justify_content.0, UiJustifyContent::FlexEnd.0 | safe);
    // safe alone, before stretch, a distribution, left on align-items, auto: invalid, ignored (Edge 158).
    assert_eq!(s("x").align_items, s("n").align_items);
    assert_eq!(s("x").align_content, s("n").align_content);
    assert_eq!(s("x").justify_content, s("n").justify_content);
    assert_eq!(s("y").align_items, s("n").align_items);
    assert_eq!(s("y1").align_self, UiAlign::Auto);
    for w in ["align-items: safe", "align-content: safe stretch", "justify-content: safe space-between", "align-items: safe left", "align-self: safe auto"] {
        assert!(p.warnings.iter().any(|x| x.contains(w)), "{w}: {:?}", p.warnings);
    }
    // The shorthands take safe with its keyword.
    assert_eq!(s("z").align_content.0, UiAlignContent::Center.0 | safe);
    assert_eq!(s("z").justify_content.0, UiJustifyContent::Center.0 | safe);
    assert_eq!(s("w").align_items.0, UiAlign::Center.0 | safe);
    assert_eq!(s("w").justify_items, UiJustify(UiJustify::Center.0 | UiJustify::Safe.0));
    assert_eq!(s("w1").align_self, UiAlign::FlexEnd);
    assert_eq!(s("w1").justify_self, UiJustify(UiJustify::Start.0 | UiJustify::Safe.0));
}

#[test]
fn content_baselines_are_align_contents_first_baseline_only() {
    let p = page(
        ".f { display: flex; flex-wrap: wrap } #a { align-content: baseline } #b { align-content: first baseline }
         #c { align-content: last baseline } #d { justify-content: baseline } #e { justify-content: last baseline }
         #g { display: grid; place-content: baseline } #h { place-content: first baseline center } #i { align-content: safe baseline }",
        "<div class=f id=a>a</div><div class=f id=b>b</div><div class=f id=c>c</div><div class=f id=d>d</div><div class=f id=e>e</div>
         <div id=g>g</div><div class=f id=h>h</div><div class=f id=i>i</div>",
    );
    compiled(&p);
    let s = |name: &str| *node(&p, name).style;
    assert_eq!(s("a").align_content, UiAlignContent::Baseline);
    assert_eq!(s("b").align_content, UiAlignContent::Baseline);
    // last baseline on align-content, any baseline on justify-content, safe before one: invalid in Blink 158.
    assert_eq!(s("c").align_content, UiAlignContent::Stretch);
    assert_eq!(s("d").justify_content, UiJustifyContent::FlexStart);
    assert_eq!(s("e").justify_content, UiJustifyContent::FlexStart);
    assert_eq!(s("i").align_content, UiAlignContent::Stretch);
    // place-content: a baseline alone is align-content's, justify-content start.
    assert_eq!(s("g").align_content, UiAlignContent::Baseline);
    assert_eq!(s("g").justify_content, UiJustifyContent::FlexStart);
    assert_eq!(s("h").align_content, UiAlignContent::Baseline);
    assert_eq!(s("h").justify_content, UiJustifyContent::Center);
}

#[test]
fn flex_line_count_goes_above_flex_wrap() {
    let p = page(
        ".f { display: flex; flex-wrap: balance } #a { flex-line-count: 3 } #b { flex-line-count: 1 } #c { flex-line-count: 0 }
         #d { flex-line-count: 2.5 } #e { flex-line-count: -2 } #g { flex-line-count: 99999999 } #h { flex-line-count: +7 }
         #i > div { flex-line-count: inherit } #j { flex-line-count: 4; flex-line-count: initial } #k { flex-line-count: 2; flex-wrap: wrap-reverse }",
        "<div class=f id=a><div id=a1>a</div></div><div class=f id=b>b</div><div class=f id=c>c</div><div class=f id=d>d</div>
         <div class=f id=e>e</div><div class=f id=g>g</div><div class=f id=h>h</div><div id=i style='flex-line-count: 5'><div id=i1>i</div></div>
         <div class=f id=j>j</div><div class=f id=k><div id=k1 style='align-self: start'>k</div></div>",
    );
    compiled(&p);
    let wrap = |name: &str| node(&p, name).style.wrap.0;
    assert_eq!(wrap("a"), UiFlexWrap::Balance.0 | 3 << 16);
    // Not inherited.
    assert_eq!(wrap("a1"), 0);
    // 1 is the initial value, written as 0; 0, a fraction, a negative: invalid.
    for name in ["b", "c", "d", "e", "j"] {
        assert_eq!(wrap(name), UiFlexWrap::Balance.0, "#{name}");
    }
    assert_eq!(wrap("g"), UiFlexWrap::Balance.0 | 65535 << 16);
    assert_eq!(wrap("h"), UiFlexWrap::Balance.0 | 7 << 16);
    assert_eq!(wrap("i1"), 5 << 16);
    // flex-wrap keeps its own reading: an item's start flipped by its container's wrap-reverse.
    assert_eq!(wrap("k"), UiFlexWrap::WrapReverse.0 | 2 << 16);
    assert_eq!(node(&p, "k1").style.align_self, UiAlign::FlexEnd);
}

/// float_side's bits 8 to 23 and 24 to 31 of a ::first-letter.
fn letter(p: &CompiledPage, name: &str) -> (u32, u32, u32) {
    let at = p.tree.descendants_and_self(named(p, name)).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("::first-letter")).expect("a letter");
    let side = p.tree[at].style.float.0;
    (side & 0xff, side >> 8 & 0xffff, side >> 24)
}

#[test]
fn initial_letter_goes_on_a_first_letter_that_does_not_float() {
    let p = page(
        "p::first-letter { color: red } #a::first-letter { initial-letter: 3 } #b::first-letter { initial-letter: drop 2.5 }
         #c::first-letter { initial-letter: raise 3 } #d::first-letter { initial-letter: 3 2 } #e::first-letter { initial-letter: 2.5 }
         #f::first-letter { initial-letter: 4 raise } #g::first-letter { initial-letter: 0.5 } #h::first-letter { initial-letter: 3 0 }
         #i::first-letter { initial-letter: 3; float: left } #j { initial-letter: 3 } #k::first-letter { initial-letter: 3; initial-letter: normal }
         #l::first-letter { initial-letter: 2 2.5 } #m::first-letter { initial-letter: 1e1 }",
        "<p id=a>Alpha</p><p id=b>Beta</p><p id=c>Gamma</p><p id=d>Delta</p><p id=e>Eps</p><p id=f>Zeta</p><p id=g>Eta</p><p id=h>Theta</p>
         <p id=i>Iota</p><p id=j>Kappa</p><p id=k>Lambda</p><p id=l>Mu</p><p id=m>Nu</p>",
    );
    compiled(&p);
    // (Laid out as a float.)
    assert_eq!(letter(&p, "a"), (UiFloat::Left.0, 192, 3));
    // drop: the lines it is on (Chromium 152); raise: 1; an integer: itself.
    assert_eq!(letter(&p, "b"), (UiFloat::Left.0, 160, 3));
    assert_eq!(letter(&p, "c"), (UiFloat::Left.0, 192, 1));
    assert_eq!(letter(&p, "d"), (UiFloat::Left.0, 192, 2));
    assert_eq!(letter(&p, "e"), (UiFloat::Left.0, 160, 3));
    assert_eq!(letter(&p, "f"), (UiFloat::Left.0, 256, 1));
    assert_eq!(letter(&p, "m"), (UiFloat::Left.0, 640, 10));
    // A size under 1, a sink of 0 or not an integer: invalid; normal: none.
    for name in ["g", "h", "k", "l"] {
        assert_eq!(letter(&p, name), (0, 0, 0), "#{name}");
    }
    // A floated letter does not take it.
    assert_eq!(letter(&p, "i"), (UiFloat::Left.0, 0, 0));
    // On an element, nothing: an initial letter is a ::first-letter's.
    assert_eq!(node(&p, "j").style.float, UiFloat::None);
}

/// Whatever its lines, a letter is no larger than Chromium's largest font, and what places it is a number.
#[test]
fn an_initial_letter_has_a_largest_size() {
    for lines in ["#p { line-height: 100000px }", "#p { line-height: 1e30px }", "#p { line-height: 1e30 }", "#p { font-size: 1e30px }", "#p { font-size: 1e300px; line-height: 1e300 }", "#p { font-size: 0 }"] {
        for size in ["3", "1000 1", "1000 255"] {
            let p = page(&format!("{lines} #p::first-letter {{ initial-letter: {size} }}"), "<p id=p>Hello</p>");
            let at = p.tree.descendants_and_self(named(&p, "p")).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("::first-letter")).unwrap();
            let (style, text) = (&p.tree[at].style, &p.tree[p.tree[at].children[0]].text_style);
            assert!(f64::from(text.font_size) <= 10_000.0, "{lines} {size}: {}", text.font_size);
            let placed = [style.margin.top.value, style.width.value, style.text_indent.value, text.line_height as _];
            assert!(placed.iter().all(|v| v.is_finite()), "{lines} {size}: {placed:?}");
        }
    }
}

/// The letter's capitals go from the cap height of its first line to the baseline of its last, its own font-size and
/// line-height left aside (Chromium 152, WPT css-inline `initial-letter-drop-initial`: 80 px beside 20 px lines of 24, in a
/// font whose capitals are 0.8 em).
#[test]
fn an_initial_letter_is_as_tall_as_its_lines() {
    // (The leaves told their faces, which the letter is measured by.)
    let faces = CompileOptions { font_faces: Some(["times new roman".to_string()].into_iter().collect()), ..options(800.0) };
    let source = html(
        "p { font: 20px/24px serif } p::first-letter { font-size: 100px; line-height: 50px } #a::first-letter { initial-letter: 3 }
         #b::first-letter { initial-letter: 3 raise; margin-top: 5px } #c::first-letter { initial-letter: 2 3 }
         #d { direction: rtl } #d::first-letter { initial-letter: 3 } #e { writing-mode: vertical-rl } #e::first-letter { initial-letter: 3 }
         #f::first-letter { initial-letter: 2.5 2 } #g::first-letter, #i::first-letter { padding: 3px 5px 7px 9px; border: 2px solid; margin: 1px 6px 11px 16px }
         #g::first-letter { initial-letter: 3 } #i::first-letter { initial-letter: 2 3 }",
        "<p id=a>Alpha</p><p id=b>Beta</p><p id=c>Gamma</p><p id=d>Delta</p><p id=e>Eps</p><p id=f>Fi</p><p id=g>Gi</p><p id=i>Ii</p>",
    );
    let p = compile(&source, faces);
    compiled(&p);
    let letter = |name: &str| {
        let at = p.tree.descendants_and_self(named(&p, name)).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("::first-letter")).unwrap();
        let text = &p.tree[p.tree[at].children[0]];
        let style = &text.text_style;
        (*p.tree[at].style, style.font_size, style.line_height, style.face.clone().unwrap_or_default())
    };
    let (a, size, line, face) = letter("a");
    // The machine's own font, or those of no font.
    use lilyframe_compiler::site;
    let capitals = site::cap_height(&face).filter(|&c| c > 0.0).unwrap_or(0.8);
    let content = |size: f64| site::content_area(&face, size).unwrap_or((size * 0.8, size * 0.2));
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-3, "{a} {b}");
    let scale = lilyframe_truetype::screen_scale();
    let baseline_in = |line: f64, (over, under): (f64, f64)| ((line - over - under) / 2.0 * scale).floor() / scale + over;
    let baseline = baseline_in(24.0, content(20.0));
    near(size * capitals, 2.0 * 24.0 + 20.0 * capitals);
    // The box of a letter: from its outlines' top (its line as high as puts it there) to their bottom, or its font's.
    let box_of = |text: &str, size: f64| match site::ink(&face, text, size) {
        Some([_, bottom, _, top]) => {
            let line = 2.0 * top - content(size).0 + content(size).1;
            let over = baseline_in(line, content(size));
            assert!((over - top).abs() <= 1.0, "{text} {over} {top}");
            (line, over, -bottom)
        }
        None => (content(size).0 + content(size).1, content(size).0, content(size).1),
    };
    near(line * size, box_of("A", size).0);
    // Its baseline that of the third line.
    let top = |text: &str| 2.0 * 24.0 + baseline - box_of(text, size).1;
    near(a.margin.top.value.into(), top("A"));
    assert_eq!(UiFloat(a.float.0 & 0xff), UiFloat::Left);
    // Raised: its line two lines lower, itself where it was, but for its margin.
    let (b, raised, ..) = letter("b");
    assert_eq!(raised, size);
    near(b.margin.top.value.into(), top("B") + 5.0);
    // Two lines tall and sunk by three: its box ends with the third.
    let (c, smaller, ..) = letter("c");
    near(smaller * capitals, 24.0 + 20.0 * capitals);
    let sunk = |text: &str| 3.0 * 24.0 - box_of(text, smaller).1 - box_of(text, smaller).2;
    near(c.margin.top.value.into(), sunk("G"));
    // Two lines and a half: its capitals start where the first line's do, not on the baseline of a third.
    let (f, half, ..) = letter("f");
    near(half * capitals, 1.5 * 24.0 + 20.0 * capitals);
    near(f.margin.top.value.into(), 1.5 * 24.0 + baseline - box_of("F", half).1);
    // Its padding and border are above its capitals, or in what ends with the last line.
    near(letter("g").0.margin.top.value.into(), top("G") + 1.0 - (3.0 + 2.0));
    near(letter("i").0.margin.top.value.into(), sunk("I") + 1.0 - (7.0 + 2.0) - (3.0 + 2.0));
    assert_eq!(UiFloat(letter("d").0.float.0 & 0xff), UiFloat::Right);
    // Vertical lines centre what is on them: its box is centred on the three it is on.
    let e = letter("e").0;
    assert_eq!(e.margin.top, UiLength::Points(0.0));
    near(e.margin.right.value.into(), (3.0 * 24.0 - box_of("E", size).1 - box_of("E", size).2) / 2.0);
    // As wide as its outlines, from its start at the least, whatever the font has beside them (Chromium 152: H in Arial
    // 48.88 wide where its advance is 62.84); along its lines.
    for (style, text, size, turned) in [(a, "A", size, false), (letter("d").0, "D", size, false), (e, "E", size, true), (f, "F", half, false)] {
        let (width, across) = if turned { (style.height, style.width) } else { (style.width, style.height) };
        let Some([left, _, right, _]) = site::ink(&face, text, size) else {
            assert_eq!((width, across, style.text_indent), (UiLength::Auto, UiLength::Auto, UiLength::Zero), "{text}");
            continue;
        };
        near(across.value.into(), box_of(text, size).1 + box_of(text, size).2);
        near(style.text_indent.value.into(), -left.max(0.0));
        assert!((0.0..1.0 / 64.0 + 1e-4).contains(&(f64::from(width.value) - (right - left.max(0.0)))), "{text} {left} {right} {width:?}");
    }
}

/// `::first-letter`, `::first-line` and `::marker` take the properties their specification gives them, the others leave
/// them alone (CSS Pseudo-Elements 4 §2.1.1, §2.3.2, §4.2; Chromium 152: a first letter has physical paddings alone).
#[test]
fn these_pseudo_elements_take_a_few_properties() {
    let of = |rules: &str| {
        let p = page(rules, "<p id=p>Hello <b>all</b></p><ul><li id=i>item</li></ul>");
        compiled(&p);
        p.tree.descendants_and_self(p.root.unwrap()).into_iter().map(|n| record(&p.tree, n, &HashMap::new())).collect::<Vec<_>>()
    };
    let refused = "display: block; position: absolute; white-space: pre; filter: blur(3px); z-index: 4; width: 30px; overflow: hidden; top: 3px";
    for (pseudo, taken, more) in [
        ("first-letter", "padding-left: 3px; margin-block-start: 4px; border: 2px solid; float: left; color: red", "padding-block: 30px; padding-inline-start: 7px; cursor: wait"),
        ("first-line", "background: red; font-size: 30px; letter-spacing: 2px", "padding: 3px; border: 2px solid; margin: 3px; float: left; text-emphasis: dot; dominant-baseline: middle"),
        ("marker", "color: red; font-size: 30px", "padding: 3px; margin: 9px; background: blue; opacity: 0.5; vertical-align: top; float: left"),
    ] {
        let plain = of(&format!("::{pseudo} {{ {taken} }}"));
        assert_ne!(plain, of(""), "{pseudo}");
        assert_eq!(plain, of(&format!("::{pseudo} {{ {taken}; {refused}; {more} }}")), "{pseudo}");
        assert_eq!(of(""), of(&format!("::{pseudo} {{ {refused}; {more} }}")), "{pseudo}");
    }
}

#[test]
fn the_record_carries_the_new_bits() {
    let p = page(
        "#t { overflow-x: hidden; text-align-last: center; display: flex; flex-wrap: balance; flex-line-count: 2; align-items: safe end }",
        "<div id=t>t</div>",
    );
    compiled(&p);
    let at = named(&p, "t");
    let bytes = record(&p.tree, at, &HashMap::new());
    let count = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
    let mut i = 2;
    let mut style = None;
    for _ in 0..count {
        let tag = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        let length = i32::from_le_bytes(bytes[i + 2..i + 6].try_into().unwrap()) as usize;
        if tag == prop::STYLE {
            style = Some(bytes[i + 6..i + 6 + length].to_vec());
        }
        i += 6 + length;
    }
    let style = style.expect("a style");
    assert_eq!(style.len(), 976);
    let word = |offset: usize| u32::from_le_bytes(style[offset..offset + 4].try_into().unwrap());
    let s = &p.tree[at].style;
    let offset = |field: &str| lilyframe_compiler::ui::STYLE_FIELDS.iter().find(|(n, _)| *n == field).unwrap().1;
    assert_eq!(word(offset("overflow")), s.overflow.0);
    assert_eq!(word(offset("overflow")), 1 | 4 << 8);
    assert_eq!(word(offset("text_align")) >> 8, 3);
    assert_eq!(word(offset("wrap")), 3 | 2 << 16);
    assert_eq!(word(offset("align_items")), UiAlign::FlexEnd.0 | UiAlign::Safe.0);
}

#[test]
fn nothing_of_the_lot_is_refused_any_more() {
    let p = page(
        "#a { overflow-x: hidden; overflow-y: visible } #b { visibility: collapse } #c { align-items: safe center }
         #d { align-content: baseline } #e { text-align-last: justify } #f { flex-line-count: 2 }",
        "<div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div><div id=e>e</div><div id=f>f</div>",
    );
    compiled(&p);
}

#[test]
fn restyles_patch_the_new_bits_as_fresh_compiles_write_them() {
    const CSS: &str = "#h { width: 100px; height: 40px } #h:hover { overflow-x: hidden; text-align-last: end; display: flex;
        flex-wrap: balance; flex-line-count: 3; align-items: safe center; justify-content: safe end; align-content: baseline }
        #t:hover { visibility: collapse }
        @media (max-width: 600px) { #w { overflow-y: clip; text-align-last: center } }";
    const BODY: &str = "<div id=h>h</div><table><tbody><tr id=t><td>t</td></tr></tbody></table><div id=w>w</div>";
    let mut p = compile(&html(CSS, BODY), options(800.0));
    compiled(&p);
    for (target, hovered) in [("h", "#h:hover"), ("t", "#t:hover")] {
        let at = named(&p, target);
        p.apply_states(Some(at), None, None, false);
        let fresh = compile(&html(&CSS.replace(hovered, &format!("#{target}")), BODY), options(800.0));
        assert_eq!(shape(&p), shape(&fresh), "{target}");
        p.apply_states(None, None, None, false);
        assert_eq!(shape(&p), shape(&compile(&html(CSS, BODY), options(800.0))), "{target} left");
    }
    for width in [500.0, 800.0, 500.0] {
        p.resize(width, 600.0);
        assert_eq!(shape(&p), shape(&compile(&html(CSS, BODY), options(width))), "at {width}");
    }
    assert_eq!(lot48::overflow_axes(node(&p, "w").style.overflow), (UiOverflow::Visible, UiOverflow::Clip));
    assert_eq!(last(node(&p, "w")), 3);
}
