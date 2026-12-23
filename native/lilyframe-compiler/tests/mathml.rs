//! MathML Core (document ABI 42): math elements as MathML boxes with their layouts (the C# host's MathMLTests,
//! lf-lily-mathml 784065a2 to 6b85a640).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::math_font::MathFont;
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::{UiDisplay, UiMathKind};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

const CAMBRIA: &str = "C:\\Windows\\Fonts\\cambria.ttc";

fn test_page() -> String {
    let root = std::env::var("LILY_TESTS").unwrap_or_else(|_| "C:\\Users\\Alexandre\\RiderProjects\\lf-wt\\lily-tests".into());
    format!("{root}\\mathml\\index.html")
}

/// Cambria Math, as Edge 158 takes it for font-family: math on Windows.
fn with_math_font() -> CompileOptions {
    CompileOptions {
        best_effort: true,
        math_font: Some(Rc::new(|face: &str| {
            (face == "cambria math" && std::path::Path::new(CAMBRIA).exists()).then(|| MathFont::load(&format!("{CAMBRIA}#1"))).flatten()
        })),
        ..CompileOptions::default()
    }
}

/// Cambria Math, and texts measured half an em a character (what the inline stretching needs to know widths).
fn with_math_font_and_widths() -> CompileOptions {
    CompileOptions { text_width: Some(Rc::new(|_: &str, size: f64, text: &str| Some(text.chars().count() as f64 * size / 2.0))), ..with_math_font() }
}

fn has_math_font() -> bool {
    MathFont::load(&format!("{CAMBRIA}#1")).is_some()
}

fn id(page: &CompiledPage, name: &str) -> NodeId {
    page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no #{name}"))
}

#[test]
fn the_test_page_compiles_to_a_tree_of_distinct_nodes() {
    let Ok(html) = std::fs::read_to_string(test_page()) else { return };
    let page = compile(&html, CompileOptions { best_effort: true, ..CompileOptions::default() });
    let mut seen = HashSet::new();
    fn walk(page: &CompiledPage, node: NodeId, parent: Option<NodeId>, path: &str, seen: &mut HashSet<NodeId>) {
        assert!(seen.insert(node), "{path} appears twice");
        assert_eq!(page.tree[node].parent, parent, "{path}: its parent");
        assert!(!(page.tree[node].text.is_some() && !page.tree[node].children.is_empty()), "{path}: a text with children");
        for (i, &child) in page.tree[node].children.iter().enumerate() {
            let c = &page.tree[child];
            let name = c.name.as_deref().or(c.tag.as_deref()).unwrap_or("#");
            walk(page, child, Some(node), &format!("{path}/{i}:{name}"), seen);
        }
    }
    let root = page.root.expect("compiled");
    walk(&page, root, None, "root", &mut seen);
    assert!(seen.len() > 300, "{} nodes", seen.len());
}

/// The CSS-wide `initial` is `normal`, and a depth of 0 (Chromium 152, WPT css-fonts
/// `math-script-level-auto-and-math-style-004`).
#[test]
fn the_initial_values_of_math_are_told() {
    let html = r#"<!DOCTYPE html><div style="font-size: 100px; math-style: compact; math-depth: 2"><div style="math-style: initial">
        <div id="a" style="font-size: math; math-depth: auto-add">a</div></div><div id="b" style="font-size: math; math-depth: initial">b</div>
        <div id="c" style="font-size: math; math-depth: auto-add">c</div></div>"#;
    let page = compile(html, CompileOptions { best_effort: true, ..CompileOptions::default() });
    let size = |text: &str| page.tree.nodes.iter().find(|n| n.text.as_deref() == Some(text)).expect(text).text_style.font_size;
    assert_eq!(size("a"), 100.0);
    assert!(size("b") > 100.0 && size("c") < 100.0, "{} {}", size("b"), size("c"));
}

#[test]
fn an_infix_operator_is_spaced_as_blink_rounds_the_em() {
    // 5/18 em on the font size in whole pixels, truncated to a 64th (Edge 158: 3.875 at 14.4px, 4.4375 at 16px).
    for (size, space) in [(14.4, 3.875), (16.0, 4.4375), (18.0, 5.0), (10.0, 2.765625)] {
        let page = compile(
            &format!(
                "<!DOCTYPE html><html><body><p style=\"font-size: {size}px\"><math><mi>a</mi><mo id=\"o\">=</mo><mi>b</mi></math></p></body></html>"
            ),
            with_math_font(),
        );
        if !has_math_font() {
            return;
        }
        let margin = page.tree[id(&page, "o")].style.margin;
        assert!((margin.left.value - space).abs() < 1e-6, "{size}px: lspace {}", margin.left.value);
        assert!((margin.right.value - space).abs() < 1e-6, "{size}px: rspace {}", margin.right.value);
    }
}

#[test]
fn a_fraction_is_a_math_box_with_a_bar() {
    let page = compile(
        "<!DOCTYPE html><html><body><p><math id=\"m\"><mfrac id=\"f\"><mi id=\"a\">a</mi><mn id=\"b\">2</mn></mfrac></math></p></body></html>",
        with_math_font(),
    );
    if !has_math_font() {
        return;
    }
    let (math, fraction) = (id(&page, "m"), id(&page, "f"));
    assert_eq!(page.tree[math].style.display, UiDisplay::InlineMath);
    assert_eq!(page.tree[fraction].style.display, UiDisplay::Math);
    assert_eq!(page.tree[fraction].math.as_ref().map(|m| m.kind), Some(UiMathKind::Fraction));
    assert_eq!(page.tree[fraction].children.len(), 3);
    let bar = page.tree[fraction].children[2];
    assert_eq!(page.tree[bar].math.as_ref().map(|m| m.kind), Some(UiMathKind::Bar));
    // A single-letter mi in its italic form (math-auto).
    let a = id(&page, "a");
    assert_eq!(page.tree[a].math.as_ref().map(|m| m.kind), Some(UiMathKind::Token));
    assert_eq!(page.tree[a].children.len(), 1);
    assert_eq!(page.tree[page.tree[a].children[0]].text.as_deref(), Some("\u{1D44E}"));
}

#[test]
fn cambria_maths_table_reads_as_the_c_sharp_reads_it() {
    let Some(font) = MathFont::load(&format!("{CAMBRIA}#1")) else { return };
    use lilyframe_compiler::math_font::MathConstant as M;
    assert_eq!(font.units_per_em, 2048);
    assert!(font.x_height > 0);
    assert!(font.get(M::AxisHeight) > 0 && font.get(M::FractionRuleThickness) > 0);
    assert_eq!(font.get(M::ScriptPercentScaleDown), 73);
    // The radical sign stretches through bigger variants, as wide as its widest one at least.
    let surd = font.glyph(0x221A);
    assert_ne!(surd, 0);
    let (variants, _) = font.construction(surd, false);
    assert!(variants.len() > 1);
    assert!(font.preferred_width(surd) >= font.advance(surd));
    // Cambria (face 0 of the collection) has no MATH table.
    assert!(MathFont::load(&format!("{CAMBRIA}#0")).is_none());
}

#[test]
fn cambria_maths_assemblies_read_as_blink_reads_them() {
    let Some(font) = MathFont::load(&format!("{CAMBRIA}#1")) else { return };
    use lilyframe_compiler::math_font::GlyphPart;
    assert_eq!(font.min_connector_overlap(), 200);
    // A parenthesis: its bottom, an extender, its top (bottom to top).
    let paren = font.assembly(font.glyph('(' as u32), false).expect("an assembly");
    assert_eq!(
        paren.parts,
        [
            GlyphPart { glyph: 1737, start: 0, end: 300, full: 4733, extender: false },
            GlyphPart { glyph: 1736, start: 2500, end: 2500, full: 2501, extender: true },
            GlyphPart { glyph: 1735, start: 300, end: 0, full: 4733, extender: false },
        ]
    );
    // An arrow stretches in the inline axis only (left to right); a sum has no assembly.
    let arrow = font.glyph(0x2192);
    assert_eq!(font.assembly(arrow, true).map(|a| a.parts.len()), Some(3));
    assert!(font.assembly(arrow, false).is_none());
    assert!(font.assembly(font.glyph(0x2211), false).is_none());
}

/// A column of `rows` numbers, between `open` and `close` (MathML).
fn fenced_column(open: &str, close: &str, rows: usize) -> String {
    let cells: String = (1..=rows).map(|n| format!("<mtr><mtd><mn>{n}</mn></mtd></mtr>")).collect();
    format!(
        "<!DOCTYPE html><html><body><p style=\"font-size: 18px\"><math><mrow><mo id=\"open\">{open}</mo><mtable>{cells}</mtable><mo>{close}</mo></mrow></math></p></body></html>"
    )
}

#[test]
fn a_fence_past_its_largest_variant_is_assembled_as_blink_assembles_it() {
    let page = compile(&fenced_column("(", ")", 8), with_math_font());
    if !has_math_font() {
        return;
    }
    let open = id(&page, "open");
    let children = &page.tree[open].children;
    // The bottom glyph in the operator's text, then five extenders and the top, boxes no wide that its layout places.
    assert_eq!(children.len(), 7);
    assert_eq!(page.tree[children[0]].text.as_deref(), Some("\u{1006C9}"));
    let parts: Vec<_> = children[1..].iter().map(|&p| &page.tree[p]).collect();
    let texts: Vec<_> = parts.iter().map(|p| page.tree[p.children[0]].text.clone().unwrap()).collect();
    assert_eq!(texts, ["\u{1006C8}", "\u{1006C8}", "\u{1006C8}", "\u{1006C8}", "\u{1006C8}", "\u{1006C7}"]);
    for part in &parts {
        assert_eq!(part.name.as_deref(), Some("#part"));
        assert_eq!(part.style.width.value, 0.0);
    }
    // Back over the bottom glyph's width (1553 units at 18px, rounded up to 64ths), and back again after the top.
    assert_eq!(parts[0].style.margin.left.value, -13.65625);
    assert!(parts[1..].iter().all(|p| p.style.margin.left.value == 0.0));
    assert_eq!(parts[5].style.margin.right.value, 13.65625);
    // Each glyph higher than the one before; the whole is centred on the math axis, as tall as Blink makes it.
    let raises: Vec<f32> = parts.iter().map(|p| p.math.as_ref().unwrap().get(5)).collect();
    assert!(raises.windows(2).all(|w| w[0] < w[1]), "{raises:?}");
    let token = page.tree[open].math.as_ref().unwrap();
    let height = token.get(0) + token.get(1);
    assert!((height - 177.28).abs() < 0.5, "{height}");
    // As wide as the widest of its variants and parts (Edge 158).
    assert!((token.get(4) - 1553.0 * 18.0 / 2048.0).abs() < 1e-4);
}

#[test]
fn a_fence_its_variants_reach_is_not_assembled() {
    let page = compile(&fenced_column("(", ")", 3), with_math_font());
    if !has_math_font() {
        return;
    }
    let open = id(&page, "open");
    assert_eq!(page.tree[open].children.len(), 1);
    assert!(page.tree[page.tree[open].children[0]].text.as_deref().is_some_and(|t| t.chars().all(|c| c as u32 >= 0x100000)));
}

/// A page of one formula at 22px.
fn formula(math: &str) -> String {
    format!("<!DOCTYPE html><html><body><p style=\"font-size: 22px\"><math>{math}</math></p></body></html>")
}

const ROW: &str = "<mrow><mi>x</mi><mo>+</mo><mi>y</mi><mo>+</mo><mi>z</mi><mo>+</mo><mi>w</mi><mo>+</mo><mi>u</mi></mrow>";

#[test]
fn an_arrow_over_a_row_stretches_along_it() {
    let page = compile(&formula(&format!("<mover>{ROW}<mo id=\"arrow\">→</mo></mover>")), with_math_font_and_widths());
    if !has_math_font() {
        return;
    }
    let arrow = id(&page, "arrow");
    let children = &page.tree[arrow].children;
    // Its left end, extenders, its head: left to right, boxes no wide placed by margins in whole 64ths.
    assert!(children.len() > 3, "{} glyphs", children.len());
    assert_eq!(page.tree[children[0]].text.as_deref(), Some("\u{101231}"));
    let parts: Vec<_> = children[1..].iter().map(|&p| &page.tree[p]).collect();
    let last = parts.len() - 1;
    for (i, part) in parts.iter().enumerate() {
        let text = page.tree[part.children[0]].text.clone().unwrap();
        assert_eq!(text, if i == last { "\u{10122E}" } else { "\u{1006DB}" });
        assert_eq!(part.style.width.value, 0.0);
        assert_eq!(part.math.as_ref().unwrap().get(5), 0.0, "on the baseline");
        let margin = part.style.margin.left.value * 64.0;
        assert_eq!(margin, margin.round(), "a whole 64th");
    }
    // The assembly reaches across the row: its width is the last part's margin-right past the first glyph's start.
    let reach: f64 = parts.iter().map(|p| p.style.margin.left.value).sum::<f64>() + parts[last].style.margin.right.value;
    assert!(reach > 60.0, "{reach}");
}

#[test]
fn an_arrow_that_does_not_stretch_stays_its_character() {
    let page = compile(&formula(&format!("<mover>{ROW}<mo id=\"arrow\" stretchy=\"false\">→</mo></mover>")), with_math_font_and_widths());
    if !has_math_font() {
        return;
    }
    let arrow = id(&page, "arrow");
    assert_eq!(page.tree[arrow].children.len(), 1);
    assert_eq!(page.tree[page.tree[arrow].children[0]].text.as_deref(), Some("→"));
}

#[test]
fn a_label_over_a_stretched_arrow_is_a_stretch_stack() {
    use lilyframe_compiler::math_font::MathConstant as M;
    use lilyframe_compiler::ui::math_flags as F;
    let page = compile(&formula("<mover id=\"stack\"><mo>→</mo><mtext>long label</mtext></mover>"), with_math_font_and_widths());
    let Some(font) = MathFont::load(&format!("{CAMBRIA}#1")) else { return };
    let math = page.tree[id(&page, "stack")].math.as_deref().copied().unwrap();
    assert_eq!(math.flags & (F::UNDER_LIMIT | F::OVER_LIMIT | F::LARGE_OP_BASE), F::UNDER_LIMIT | F::OVER_LIMIT);
    let k = 22.0 / font.units_per_em as f64;
    assert_eq!(math.get(3), (font.get(M::StretchStackTopShiftUp) as f64 * k) as f32);
    assert_eq!(math.get(4), (font.get(M::StretchStackGapAboveMin) as f64 * k) as f32);
}

#[test]
fn a_radical_uses_the_ink_of_the_selected_font_size() {
    if !has_math_font() {
        return;
    }
    // Cambria Math has embedded bitmaps at 16 px and outlines at 18 px.
    // The operator widths are resolved separately by the layout engine.
    for (size, ascent, sign_ascent, sign_descent, preferred) in [
        (16, 10.0, 15.0, 1.0, 12.0),
        (18, 12.137695, 16.576172, 0.7470703, 13.816406),
    ] {
        let page = compile(
            &format!("<!doctype html><html><body style='font-size:{size}px'><math>
                <msqrt><mi>x</mi><mo>+</mo><mn id='number'>9</mn></msqrt><mo>=</mo><mn>4</mn>
                </math></body></html>"),
            with_math_font(),
        );
        let sign = page.tree[id(&page, "#radical")].math.as_ref().unwrap();
        let value = page.tree[id(&page, "number")].math.as_ref().unwrap();
        assert!((value.get(0) - ascent).abs() < 1e-5, "{size}px: number {}", value.get(0));
        assert!((sign.get(0) - sign_ascent).abs() < 1e-5, "{size}px: sign {}", sign.get(0));
        assert!((sign.get(1) - sign_descent).abs() < 1e-5, "{size}px: depth {}", sign.get(1));
        assert!((sign.get(4) - preferred).abs() < 1e-5, "{size}px: width {}", sign.get(4));
    }
}

#[test]
fn a_radical_over_a_tall_base_is_assembled() {
    let cells: String = (1..=6).map(|n| format!("<mtr><mtd><mn>{n}</mn></mtd></mtr>")).collect();
    let page = compile(
        &format!("<!DOCTYPE html><html><body><p style=\"font-size: 18px\"><math><msqrt id=\"r\"><mtable>{cells}</mtable></msqrt></math></p></body></html>"),
        with_math_font(),
    );
    if !has_math_font() {
        return;
    }
    let sign = id(&page, "#radical");
    let children = &page.tree[sign].children;
    assert!(children.len() > 2, "{} glyphs", children.len());
    // Its bottom (the check) first, its top (the hook to the overbar) last.
    assert_eq!(page.tree[children[0]].text.as_deref(), Some("\u{1006E3}"));
    let top = &page.tree[*children.last().unwrap()];
    assert_eq!(page.tree[top.children[0]].text.as_deref(), Some("\u{101208}"));
    assert_eq!(page.tree[sign].math.as_ref().map(|m| m.kind), Some(UiMathKind::Surd));
}

// Security (rule 6b of LILYFRAME_STATUS.md): a font's MATH table is untrusted data (a page can give math its own font).

/// Cambria Math's bytes, its parenthesis extender's record (glyph 1736, connectors 2500, full advance 2501, extender)
/// given another full advance.
fn cambria_with_paren_extender(full: u16) -> Option<Vec<u8>> {
    let mut data = std::fs::read(CAMBRIA).ok()?;
    let record = [0x06, 0xC8, 0x09, 0xC4, 0x09, 0xC4, 0x09, 0xC5, 0x00, 0x01];
    let at = data.windows(record.len()).position(|w| w == record)?;
    data[at + 6..at + 8].copy_from_slice(&full.to_be_bytes());
    Some(data)
}

fn with_font_data(data: Vec<u8>) -> CompileOptions {
    let font = MathFont::from_data(data, 1);
    CompileOptions {
        best_effort: true,
        math_font: Some(Rc::new(move |face: &str| if face == "cambria math" { font.clone() } else { None })),
        text_width: Some(Rc::new(|_: &str, size: f64, text: &str| Some(text.chars().count() as f64 * size / 2.0))),
        ..CompileOptions::default()
    }
}

#[test]
fn an_extender_barely_longer_than_the_overlap_stops_at_the_glyph_cap() {
    // A unit past minConnectorOverlap: Blink would repeat it tens of thousands of times; here it stops at 1024 glyphs.
    let Some(data) = cambria_with_paren_extender(201) else { return };
    let page = compile(&fenced_column("(", ")", 8), with_font_data(data));
    let open = id(&page, "open");
    let glyphs = page.tree[open].children.len();
    assert!(glyphs > 100 && glyphs <= 1024, "{glyphs} glyphs");
}

#[test]
fn an_extender_no_longer_than_the_overlap_is_refused() {
    // Nothing left of it once overlapped: Blink refuses the assembly, the largest variant is taken.
    let Some(data) = cambria_with_paren_extender(200) else { return };
    let page = compile(&fenced_column("(", ")", 8), with_font_data(data));
    assert_eq!(page.tree[id(&page, "open")].children.len(), 1);
}

/// The same pseudo-random numbers as the C# test (xorshift32).
fn xorshift(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

#[test]
fn hostile_math_tables_do_not_break_the_compiler() {
    let Ok(cambria) = std::fs::read(CAMBRIA) else { return };
    // Face 1's MATH table: where its bytes are.
    let be32 = |at: usize| u32::from_be_bytes(cambria[at..at + 4].try_into().unwrap()) as usize;
    let face = be32(12 + 4);
    let tables = u16::from_be_bytes([cambria[face + 4], cambria[face + 5]]) as usize;
    let record = (0..tables).map(|i| face + 12 + 16 * i).find(|&r| &cambria[r..r + 4] == b"MATH").expect("a MATH table");
    let (math, length) = (be32(record + 8), be32(record + 12));
    let cells: String = (1..=8).map(|n| format!("<mtr><mtd><mn>{n}</mn></mtd></mtr>")).collect();
    let page = formula(&format!(
        "<mrow><mo>(</mo><mtable>{cells}</mtable><mo>)</mo></mrow><msqrt><mtable>{cells}</mtable></msqrt><mover>{ROW}<mo>→</mo></mover>\
         <munder>{ROW}<mo>⏟</mo></munder><mstyle displaystyle=\"true\"><munderover><mo>∑</mo><mi>i</mi><mi>n</mi></munderover></mstyle>"
    ));
    let mut state = 0x6C69_6C79u32;
    for round in 0..48 {
        let mut data = cambria.clone();
        for _ in 0..24 {
            let at = math + xorshift(&mut state) as usize % length;
            data[at] = xorshift(&mut state) as u8;
        }
        // One round in four, the MATH table cut: moved to the file's end (its record pointing there) and cut there, so
        // that the tables after it in the file (cmap, head, hhea) still read and the font still loads.
        if round % 4 == 3 {
            let cut = data[math..math + xorshift(&mut state) as usize % length].to_vec();
            let end = data.len() as u32;
            data.extend_from_slice(&cut);
            data[record + 8..record + 12].copy_from_slice(&end.to_be_bytes());
            assert!(MathFont::from_data(data.clone(), 1).is_some(), "round {round}: the font still loads");
        }
        let compiled = compile(&page, with_font_data(data));
        assert_finite_and_bounded(&compiled, &format!("round {round}"));
    }
}

/// No node of more than an assembly's glyphs, nothing infinite or NaN in a layout or a margin.
fn assert_finite_and_bounded(page: &CompiledPage, what: &str) {
    for node in &page.tree.nodes {
        assert!(node.children.len() <= 1024, "{what}: a node of {} children", node.children.len());
        if let Some(math) = node.math.as_deref() {
            assert!(math.parameters().iter().all(|p| p.is_finite()), "{what}: {math:?}");
        }
        let margin = node.style.margin;
        assert!([margin.left, margin.right].iter().all(|m| m.value.is_finite()), "{what}: margins {margin:?}");
    }
}

/// Cambria Math's bytes with `patch` applied at the first place `pattern` is found (None without the font or the place).
fn cambria_patched(pattern: &[u8], offset: isize, patch: &[u8]) -> Option<Vec<u8>> {
    let mut data = std::fs::read(CAMBRIA).ok()?;
    let at = data.windows(pattern.len()).position(|w| w == pattern)? as isize + offset;
    data[at as usize..at as usize + patch.len()].copy_from_slice(patch);
    Some(data)
}

/// Face 1's table `tag`: its offset in the collection.
fn cambria_table(data: &[u8], tag: &[u8; 4]) -> usize {
    let be32 = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let face = be32(12 + 4);
    let tables = u16::from_be_bytes([data[face + 4], data[face + 5]]) as usize;
    let record = (0..tables).map(|i| face + 12 + 16 * i).find(|&r| &data[r..r + 4] == tag).expect("the table");
    be32(record + 8)
}

/// The parenthesis assembly's first part record (glyph 1737, connectors 0 and 300, full advance 4733, not an extender).
const PAREN_BOTTOM: [u8; 10] = [0x06, 0xC9, 0x00, 0x00, 0x01, 0x2C, 0x12, 0x7D, 0x00, 0x00];

#[test]
fn giant_targets_stay_within_the_page_budget() {
    // Security audit E1: operators stretched to ten million pixels, with Cambria Math itself.
    if !has_math_font() {
        return;
    }
    let mut math = String::new();
    for _ in 0..100 {
        math += "<msqrt><mspace height=\"10000000px\" width=\"1px\"></mspace></msqrt>";
        math += "<mrow><mo>(</mo><mspace height=\"10000000px\" width=\"1px\"></mspace><mo>)</mo></mrow>";
        math += "<mover><mspace width=\"10000000px\" height=\"1px\"></mspace><mo>→</mo></mover>";
    }
    let start = std::time::Instant::now();
    let page = compile(&formula(&math), with_math_font_and_widths());
    let elapsed = start.elapsed();
    let parts = page.tree.nodes.iter().filter(|n| n.name.as_deref() == Some("#part")).count();
    assert!(parts > 1000 && parts <= 16384, "{parts} glyph boxes");
    assert!(page.tree.nodes.len() < 40_000, "{} nodes", page.tree.nodes.len());
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn forged_assemblies_stay_within_the_glyph_cap() {
    // 65,535 parts claimed (the records past the three real ones are whatever follows them in the table).
    if let Some(data) = cambria_patched(&PAREN_BOTTOM, -2, &[0xFF, 0xFF]) {
        let page = compile(&fenced_column("(", ")", 8), with_font_data(data));
        assert!(page.tree[id(&page, "open")].children.len() <= 1024);
    }
    // Extenders only, minConnectorOverlap 200: Blink's unsigned count wraps and repeats them to its cap at any size.
    let mut extenders = PAREN_BOTTOM.to_vec();
    extenders[9] = 1;
    if let Some(mut data) = cambria_patched(&PAREN_BOTTOM, 0, &extenders) {
        let top = [0x06, 0xC7, 0x01, 0x2C, 0x00, 0x00, 0x12, 0x7D, 0x00, 0x00];
        let at = data.windows(10).position(|w| w == top).expect("the top part");
        data[at + 9] = 1;
        let page = compile(&fenced_column("(", ")", 2), with_font_data(data));
        assert!(page.tree[id(&page, "open")].children.len() <= 1024);
    }
    // More non-extenders than an assembly may have glyphs (1,099 and one extender): refused, the largest variant.
    if let Some(data) = paren_with_non_extenders(1099) {
        let page = compile(&fenced_column("(", ")", 8), with_font_data(data));
        assert_eq!(page.tree[id(&page, "open")].children.len(), 1);
        assert_finite_and_bounded(&page, "non-extenders");
    }
    // The parenthesis's assembly offset (its MathGlyphConstruction: offset, 8 variants, the first 4666 of 1898): past the
    // table (0xFFFF), and aliased onto its own variant records (4).
    let construction = [0x00, 0x08, 0x12, 0x3A, 0x07, 0x6A];
    for offset in [0xFFFFu16, 4] {
        if let Some(data) = cambria_patched(&construction, -2, &offset.to_be_bytes()) {
            let page = compile(&fenced_column("(", ")", 8), with_font_data(data));
            assert_finite_and_bounded(&page, &format!("assembly offset {offset}"));
        }
    }
}

#[test]
fn a_row_of_fences_under_one_tall_space_stays_within_the_page_budget() {
    // The counter-audit's realistic worst case with Cambria Math: 150 fences stretched to one ten-million-pixel space.
    if !has_math_font() {
        return;
    }
    let math = format!("<mrow><mspace height=\"10000000px\" width=\"1px\"></mspace>{}</mrow>", "<mo>(</mo>".repeat(150));
    let start = std::time::Instant::now();
    let page = compile(&formula(&math), with_math_font_and_widths());
    let parts = page.tree.nodes.iter().filter(|n| n.name.as_deref() == Some("#part")).count();
    assert!(parts > 1000 && parts <= 16384, "{parts} glyph boxes");
    assert!(page.tree.nodes.len() < 35_000, "{} nodes", page.tree.nodes.len());
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    assert_finite_and_bounded(&page, "150 fences");
}

#[test]
fn forged_tables_read_nothing_rather_than_panic() {
    let Ok(cambria) = std::fs::read(CAMBRIA) else { return };
    // unitsPerEm 0: not a math font.
    let mut zero = cambria.clone();
    let head = cambria_table(&zero, b"head");
    zero[head + 18..head + 20].copy_from_slice(&[0, 0]);
    assert!(MathFont::from_data(zero, 1).is_none());
    // MathVariants past the table: nothing stretches, the page compiles.
    let mut far = cambria.clone();
    let math = cambria_table(&far, b"MATH");
    far[math + 8..math + 10].copy_from_slice(&[0xFF, 0xF0]);
    let font = MathFont::from_data(far.clone(), 1).expect("its constants still read");
    assert!(font.assembly(font.glyph('(' as u32), false).is_none() && font.construction(font.glyph('(' as u32), false).0.is_empty());
    let page = compile(&fenced_column("(", ")", 8), with_font_data(far));
    assert_eq!(page.tree[id(&page, "open")].children.len(), 1);
}

/// The parenthesis's MathGlyphConstruction after its assembly offset: 8 variants, the first 4666 of 1898.
const PAREN_CONSTRUCTION: [u8; 6] = [0x00, 0x08, 0x12, 0x3A, 0x07, 0x6A];

/// Cambria Math, its parenthesis given 65,535 variants (the records past the real 8 are whatever follows them, zeros
/// appended so that they are all in the data), and options that give the font to the page.
fn paren_with_65535_variants() -> Option<(Arc<MathFont>, CompileOptions)> {
    let mut data = cambria_patched(&PAREN_CONSTRUCTION, 0, &[0xFF, 0xFF])?;
    data.resize(data.len() + 4 * 65536, 0);
    let font = MathFont::from_data(data, 1).expect("the font loads");
    let shared = font.clone();
    let options = CompileOptions {
        best_effort: true,
        math_font: Some(Rc::new(move |face: &str| (face == "cambria math").then(|| shared.clone()))),
        text_width: Some(Rc::new(|_: &str, size: f64, text: &str| Some(text.chars().count() as f64 * size / 2.0))),
        ..CompileOptions::default()
    };
    Some((font, options))
}

#[test]
fn a_construction_of_65535_variants_is_read_once_for_a_thousand_fences() {
    // Security audit F1: each fence read its construction again, each variant's outline box, and its widest advance.
    let Some((font, options)) = paren_with_65535_variants() else { return };
    let paren = font.glyph('(' as u32);
    assert_eq!(font.construction(paren, false).0.len(), 65535);
    let math = format!("<mrow><mspace height=\"400px\" width=\"1px\"></mspace>{}</mrow>", "<mo>(</mo>".repeat(1000));
    let start = std::time::Instant::now();
    let page = compile(&formula(&math), options);
    let elapsed = start.elapsed();
    assert_finite_and_bounded(&page, "1000 fences");
    // Read once in each axis (the inline one to know it has no assembly there), not once a fence.
    assert!(elapsed.as_millis() < 3000, "{elapsed:?}");
    let cached = font.stretchy_cached();
    assert!((65535..3 * 65535).contains(&cached), "{cached} variants and parts cached");
}

#[test]
fn bisected_variants_find_what_a_scan_finds() {
    use lilyframe_compiler::math_font::{StretchVariant, Stretchy};
    let mut state = 0x7661_7269u32;
    for round in 0..2000 {
        let count = xorshift(&mut state) as usize % 40;
        let mut reach = i32::MIN;
        let variants: Vec<StretchVariant> = (0..count)
            .map(|i| {
                // Some empty (0), some smaller than those before, as a forged table gives them.
                let extent = if xorshift(&mut state) % 5 == 0 { 0 } else { (xorshift(&mut state) % 70_000) as i32 - 2_000 };
                reach = i32::max(reach, extent);
                StretchVariant { glyph: i as u32, extent, reach }
            })
            .collect();
        let stretchy = Stretchy { variants, assembly: None, widest: 0 };
        let ks = [22.0 / 2048.0, 1.0, 1e-300, 1e300, 0.0, -0.5, f64::INFINITY, f64::NAN];
        let k = ks[round % ks.len()];
        for _ in 0..8 {
            let target = (xorshift(&mut state) % 80_000) as f64 * if k.is_finite() && k > 0.0 { k } else { 1.0 } - 1_000.0;
            let scan = stretchy.variants.iter().position(|v| v.extent as f64 * k >= target);
            assert_eq!(stretchy.first_reaching(k, target), scan, "round {round}: k {k}, target {target}");
        }
        assert_eq!(stretchy.first_reaching(1.0, f64::NAN), None);
    }
}

#[test]
fn hostile_mathml_compiles() {
    if !has_math_font() {
        return;
    }
    // Deep nesting, on a stack as large as the C# host compiles on (OnLargeStack, 256 MB): compiler-rs recurses by
    // element whatever the element (400 nested divs overflow a 1 MB main thread too; reported apart, not MathML's).
    let deep = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let deep = format!("{}<mi>x</mi>{}", "<mrow>".repeat(400), "</mrow>".repeat(400));
            compile(&formula(&deep), with_math_font_and_widths()).root.is_some()
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(deep);
    // Extreme attributes.
    let extreme = "<mspace width=\"1e308px\" height=\"-1e308px\" depth=\"1e400px\"></mspace>\
        <mfrac linethickness=\"1e308px\"><mi>a</mi><mi>b</mi></mfrac><mstyle scriptlevel=\"2147483647\"><mi>c</mi></mstyle>\
        <mpadded width=\"1e308px\" voffset=\"-1e308px\" lspace=\"1e308px\"><mi>d</mi></mpadded>\
        <mrow><mo lspace=\"1e308em\" rspace=\"-1e308em\">(</mo><mspace height=\"1e308px\"></mspace><mo>)</mo></mrow>\
        <mover><mspace width=\"1e308px\"></mspace><mo>→</mo></mover><mi mathsize=\"1e309%\">e</mi>";
    let page = compile(&formula(extreme), with_math_font_and_widths());
    let parts = page.tree.nodes.iter().filter(|n| n.name.as_deref() == Some("#part")).count();
    assert!(parts <= 16384, "{parts}");
}

/// Cambria Math with the parenthesis's assembly made of `non_extenders` copies of its bottom, each with connectors of
/// 300 at both ends (an assembly Blink takes: no connector shorter than the least overlap), and one extender: written
/// after the file's end (where it overwrites nothing of the MATH table), the parenthesis's MathGlyphConstruction
/// pointing there (its 16-bit offset reaches it).
fn paren_with_non_extenders(non_extenders: usize) -> Option<Vec<u8>> {
    let mut data = std::fs::read(CAMBRIA).ok()?;
    let construction = data.windows(6).position(|w| w == [0x00, 0x08, 0x12, 0x3A, 0x07, 0x6A])? - 2;
    let offset = u16::try_from(data.len() - construction).ok()?;
    data[construction..construction + 2].copy_from_slice(&offset.to_be_bytes());
    data.extend_from_slice(&[0, 0, 0, 0]);
    data.extend_from_slice(&((non_extenders + 1) as u16).to_be_bytes());
    for _ in 0..non_extenders {
        data.extend_from_slice(&[0x06, 0xC9, 0x01, 0x2C, 0x01, 0x2C, 0x12, 0x7D, 0x00, 0x00]);
    }
    data.extend_from_slice(&[0x06, 0xC8, 0x09, 0xC4, 0x09, 0xC4, 0x09, 0xC5, 0x00, 0x01]);
    Some(data)
}

#[test]
fn an_assembly_of_exactly_as_many_non_extenders_as_its_cap_is_kept_and_one_more_is_refused() {
    // 1,024 non-extenders and an extender: 1,024 glyphs, the cap itself (no room for a repetition).
    if let Some(data) = paren_with_non_extenders(1024) {
        let page = compile(&fenced_column("(", ")", 8), with_font_data(data));
        assert_eq!(page.tree[id(&page, "open")].children.len(), 1024);
    }
    // 1,025: refused, the largest variant.
    if let Some(data) = paren_with_non_extenders(1025) {
        let page = compile(&fenced_column("(", ")", 8), with_font_data(data));
        assert_eq!(page.tree[id(&page, "open")].children.len(), 1);
    }
}

#[test]
fn documents_sharing_a_budget_share_its_glyphs_and_take_their_share_anew_when_compiled_again() {
    // Security audit R1: a page and its frames share one budget.
    use lilyframe_compiler::compiler::MathBudget;
    if !has_math_font() {
        return;
    }
    let page = formula(&format!("<mrow><mspace height=\"10000000px\" width=\"1px\"></mspace>{}</mrow>", "<mo>(</mo>".repeat(150)));
    let budget = MathBudget::new();
    let (a, b) = (budget.key(), budget.key());
    let options = |key: u64| CompileOptions { math_budget: Some((budget.clone(), key)), ..with_math_font_and_widths() };
    let parts = |page: &CompiledPage| page.tree.nodes.iter().filter(|n| n.name.as_deref() == Some("#part")).count();
    let first = parts(&compile(&page, options(a)));
    assert!(first > 1000, "{first}");
    let second = parts(&compile(&page, options(b)));
    assert!(first + second <= 16384, "{first} + {second}");
    assert_eq!(budget.left(budget.key()), 0, "nothing left for a third document");
    // Compiled again, a document takes its share anew, not on top of what it held.
    assert_eq!(parts(&compile(&page, options(a))), first);
    // A document gone gives its share back: the first one's, all of it to the second.
    assert_eq!(budget.left(b), 0);
    budget.release(a);
    assert_eq!(budget.left(b), 16384);
}


/// Blocks of fences, each stretched to an assembly of 1 024 glyphs (4 096 a block of four, the page's whole budget one of
/// sixteen), hidden by their class; each formula in a span of class f.
fn formula_blocks(count: usize, fences: usize, class: &str, style: &str) -> String {
    let block = format!("<math><mrow><mspace height=\"20000px\" width=\"1px\"></mspace>{}</mrow></math>", "<mo>(</mo>".repeat(fences));
    let blocks: String = (0..count).map(|i| format!("<div id=\"b{i}\" class=\"{class}\"><span class=\"f\">{block}</span></div>")).collect();
    format!("<!DOCTYPE html><html><head><style>.hide {{ display: none }} {style}</style></head><body style=\"font-size: 22px\">{blocks}</body></html>")
}

/// The assembly parts in the page's tree (those a pass built and did not keep are not).
fn parts_in_tree(page: &CompiledPage) -> usize {
    page.tree.descendants_and_self(page.root.unwrap()).into_iter().filter(|&n| page.tree[n].name.as_deref() == Some("#part")).count()
}

/// Compiled with its states and kept, sharing `budget` under `key`.
fn sharing(budget: &Rc<lilyframe_compiler::compiler::MathBudget>, key: u64) -> CompileOptions {
    CompileOptions { states: true, keep_compilation: true, math_budget: Some((budget.clone(), key)), ..with_math_font() }
}

/// Each hidden block shown in turn (its class taken away, the page compiled in place); what another document of the
/// page may then take, after each.
fn reveal_one_by_one(page: &mut CompiledPage, count: usize, left: impl Fn() -> u32, others: usize) -> Vec<u32> {
    let mut lefts = vec![left()];
    for i in 0..count {
        let block = page.dom.find_by_id(lilyframe_compiler::html::DOCUMENT, &format!("b{i}")).unwrap();
        page.restyle_attributes(&[(block, "class".into(), None)]).expect("compiled in place");
        assert!(others + parts_in_tree(page) <= 16384, "block {i}: {} parts", others + parts_in_tree(page));
        lefts.push(left());
    }
    lefts
}

#[test]
fn hidden_formulas_shown_one_by_one_hold_no_more_than_the_page_s_budget() {
    // Security audit R1-b: each restyling pass started again from the whole budget and told the page nothing, so six
    // blocks shown one after the other held 6 × 4 096 glyphs. Now each pass takes what the elements it does not build
    // again leave, and the page's budget is told what the document holds after it.
    use lilyframe_compiler::compiler::MathBudget;
    if !has_math_font() {
        return;
    }
    let budget = MathBudget::new();
    let key = budget.key();
    let mut page = compile(&formula_blocks(6, 4, "hide", ""), sharing(&budget, key));
    let other = budget.key();
    let lefts = reveal_one_by_one(&mut page, 6, || budget.left(other), 0);
    assert_eq!(lefts, [16384, 12288, 8192, 4096, 0, 0, 0]);
    assert_eq!(parts_in_tree(&page), 4 * 4 * 1023);
}

#[test]
fn hidden_formulas_shown_one_by_one_in_a_frame_share_its_page_s_budget() {
    // The same in a frame: what its page holds stays the page's, what the frame shows takes what the page leaves.
    use lilyframe_compiler::compiler::MathBudget;
    if !has_math_font() {
        return;
    }
    let budget = MathBudget::new();
    let (page_key, frame_key) = (budget.key(), budget.key());
    let page = compile(&formula_blocks(1, 4, "", ""), sharing(&budget, page_key));
    assert_eq!(parts_in_tree(&page), 4 * 1023);
    let mut frame = compile(&formula_blocks(6, 4, "hide", ""), sharing(&budget, frame_key));
    let lefts = reveal_one_by_one(&mut frame, 6, || budget.left(page_key), parts_in_tree(&page));
    // What the page may take: all but what the frame holds (three blocks, all the page leaves it).
    assert_eq!(lefts, [16384, 12288, 8192, 4096, 4096, 4096, 4096]);
    assert_eq!(budget.left(frame_key), 12288);
    // The frame gone, its share back to the page.
    budget.release(frame_key);
    assert_eq!(budget.left(page_key), 16384);
}

#[test]
fn a_hover_that_restructures_formulas_neither_exceeds_the_page_s_budget_nor_wears_it_out() {
    // A block hovered gets a ::before (its boxes built again and put in the tree) and its formula another colour: built
    // again, it takes what the other blocks leave. Under the budget, not more; hovered again and again, not less.
    use lilyframe_compiler::compiler::MathBudget;
    if !has_math_font() {
        return;
    }
    let budget = MathBudget::new();
    let key = budget.key();
    let style = "div:hover::before { content: \"*\" } div:hover math { color: red }";
    let mut page = compile(&formula_blocks(6, 4, "", style), sharing(&budget, key));
    page.set_restructures(true);
    let held = 4 * 4 * 1023;
    assert_eq!(parts_in_tree(&page), held, "four blocks stretched, the page's budget all taken");
    let block = |page: &CompiledPage, i: usize| {
        page.tree.descendants_and_self(page.root.unwrap()).into_iter().find(|&n| page.tree[n].name.as_deref() == Some(&format!("b{i}"))).unwrap()
    };
    let restructured = page.restructured();
    for round in 0..3 {
        for i in [5, 0, 4, 1, 3, 2] {
            let n = block(&page, i);
            page.apply_states(Some(n), None, None, false);
            assert_eq!(parts_in_tree(&page), held, "round {round}, block {i} hovered");
            assert_eq!(budget.left(budget.key()), 0);
        }
    }
    assert!(page.restructured() > restructured, "the hovers restructured");
    page.apply_states(None, None, None, false);
    assert_eq!(parts_in_tree(&page), held);
    assert_eq!(16384 - budget.left(budget.key()), 16384);
}

#[test]
fn a_formula_shown_then_hidden_gives_its_glyphs_back_to_the_next_one() {
    // Security audit R1-c: a formula shown then hidden by display: none kept its glyphs (its element still had a node,
    // no longer in the tree): the next one shown had no assembly, and the page's budget stayed spent.
    use lilyframe_compiler::compiler::MathBudget;
    if !has_math_font() {
        return;
    }
    let budget = MathBudget::new();
    let key = budget.key();
    let mut page = compile(&formula_blocks(6, 16, "hide", ""), sharing(&budget, key));
    let other = budget.key();
    let set_class = |page: &mut CompiledPage, i: usize, class: Option<&str>| {
        let block = page.dom.find_by_id(lilyframe_compiler::html::DOCUMENT, &format!("b{i}")).unwrap();
        page.restyle_attributes(&[(block, "class".into(), class.map(str::to_string))]).expect("compiled in place");
    };
    for i in 0..6 {
        set_class(&mut page, i, None);
        assert_eq!(parts_in_tree(&page), 16 * 1023, "b{i} shown: its assemblies, the page's whole budget");
        assert_eq!(budget.left(other), 0, "b{i} shown");
        set_class(&mut page, i, Some("hide"));
        assert_eq!(parts_in_tree(&page), 0, "b{i} hidden");
        assert_eq!(budget.left(other), 16384, "b{i} hidden: its glyphs back");
    }
}

#[test]
fn formulas_a_hover_shows_take_the_page_s_budget_in_turn() {
    // The same for formulas a :hover shows: each block hovered gets its assemblies, all the budget back once none is.
    use lilyframe_compiler::compiler::MathBudget;
    if !has_math_font() {
        return;
    }
    let budget = MathBudget::new();
    let key = budget.key();
    let mut page = compile(&formula_blocks(6, 16, "", ".f { display: none } div:hover .f { display: inline }"), sharing(&budget, key));
    page.set_restructures(true);
    let other = budget.key();
    assert_eq!(parts_in_tree(&page), 0);
    let block = |page: &CompiledPage, i: usize| {
        page.tree.descendants_and_self(page.root.unwrap()).into_iter().find(|&n| page.tree[n].name.as_deref() == Some(&format!("b{i}"))).unwrap()
    };
    for round in 0..3 {
        for i in 0..6 {
            let n = block(&page, i);
            page.apply_states(Some(n), None, None, false);
            assert_eq!(parts_in_tree(&page), 16 * 1023, "round {round}, b{i} hovered");
            assert_eq!(budget.left(other), 0);
        }
    }
    page.apply_states(None, None, None, false);
    assert_eq!(parts_in_tree(&page), 0);
    assert_eq!(budget.left(other), 16384, "none hovered: the whole budget back");
}

#[test]
fn a_formula_hidden_by_a_pass_that_keeps_its_boxes_still_counts_what_they_hold() {
    // Without restructuring (the bundle writer's passes), a formula a hover hides is only taken out of the layout: its
    // parts stay in the tree, and what the page's budget is told still covers them.
    use lilyframe_compiler::compiler::MathBudget;
    if !has_math_font() {
        return;
    }
    let budget = MathBudget::new();
    let key = budget.key();
    let mut page = compile(&formula_blocks(2, 16, "", "div:hover .f { display: none }"), sharing(&budget, key));
    page.set_restructures(false);
    let other = budget.key();
    assert_eq!(parts_in_tree(&page), 16 * 1023, "the first block takes the whole budget");
    let b0 = page.tree.descendants_and_self(page.root.unwrap()).into_iter().find(|&n| page.tree[n].name.as_deref() == Some("b0")).unwrap();
    for round in 0..3 {
        page.apply_states(Some(b0), None, None, false);
        assert_eq!(parts_in_tree(&page), 16 * 1023, "round {round}, hidden: its boxes kept");
        assert_eq!(budget.left(other), 0, "round {round}, hidden: still counted");
        page.apply_states(None, None, None, false);
        assert_eq!(parts_in_tree(&page), 16 * 1023, "round {round}, shown again");
        assert_eq!(budget.left(other), 0, "round {round}, shown again");
    }
}

/// `math` on what is no element of MathML is `flow` (MathML Core §3.1), an outer type beside it or not, on either side.
#[test]
fn a_math_display_outside_mathml_is_its_flow() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>#p::before { content: 'b'; display: block math } #p::after { content: 'a'; display: math }</style></head><body>\
         <div id=a style=\"display: math\"></div><div id=b style=\"display: math inline\"></div><div id=c style=\"display: math block\"></div>\
         <div id=d style=\"display: grid inline\"></div><div id=e style=\"display: flow-root block\"></div><div id=f style=\"display: inline block\"></div>\
         <p id=p></p></body></html>",
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    );
    let display = |name: &str| page.tree[id(&page, name)].style.display;
    let shown: Vec<UiDisplay> = "abcdef".chars().map(|name| display(&name.to_string())).collect();
    use UiDisplay as D;
    assert_eq!(shown, [D::Inline, D::Inline, D::Block, D::InlineGrid, D::FlowRoot, D::Block]);
    let made: Vec<UiDisplay> = page.tree[id(&page, "p")].children.iter().map(|&n| page.tree[n].style.display).collect();
    assert_eq!(made, [D::Block, D::Inline]);
}
