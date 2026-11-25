//! MathML Core (document ABI 42): math elements as MathML boxes with their layouts (the C# host's MathMLTests,
//! lf-lily-mathml 784065a2 to 6b85a640).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::math_font::MathFont;
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::{UiDisplay, UiMathKind};
use std::collections::HashSet;
use std::rc::Rc;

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
