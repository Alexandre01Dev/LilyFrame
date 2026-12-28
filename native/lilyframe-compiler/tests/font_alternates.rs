//! `font-variant-alternates` with the names a page gives a family's (@font-feature-values), and what the font shorthand
//! puts back.
use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::var_instance::alternate_settings;

#[test]
fn the_names_of_a_familys_alternates_are_its_features() {
    let values = |kind: &str, name: &str| match (kind, name) {
        ("styleset", "disambiguation") => Some(vec![2]),
        ("styleset", "both") => Some(vec![4, 11, 40]),
        ("character-variant", "tail") => Some(vec![5, 3]),
        ("character-variant", "one") => Some(vec![1]),
        ("swash", "flow") => Some(vec![2]),
        _ => None,
    };
    let of = |value: &str| alternate_settings(value, values);
    assert_eq!(of("styleset(disambiguation)"), "\"ss02\" 1");
    assert_eq!(of("styleset(both, Disambiguation) character-variant(tail,one)"), "\"ss04\" 1, \"ss11\" 1, \"ss02\" 1, \"cv05\" 3, \"cv01\" 1");
    assert_eq!(of("historical-forms swash( flow )"), "\"hist\" 1, \"swsh\" 2, \"cswh\" 2");
    // A name the family does not have, another kind's, a value cut short.
    for nothing in ["styleset(nobody)", "swash(disambiguation)", "styleset(", "normal", ""] {
        assert_eq!(of(nothing), "", "{nothing}");
    }
}

/// The names are read from the page's sheets, a rule for each family; nothing of it is a face.
#[test]
fn a_rule_of_names_is_no_face() {
    let page = compile(
        "<!DOCTYPE html><style>@font-feature-values Inter, \"Other One\" { @styleset { disambiguation: 2; bad: x } @character-variant { a: 1 2 } }\
         p { font: 16px Inter; font-variant-alternates: styleset(disambiguation) }</style><p>links</p>",
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    );
    assert!(page.elements.iter().all(|e| !e.unsupported.iter().any(|u| u.contains("alternates"))));
    assert!(page.tree.nodes.iter().any(|n| n.text.as_deref() == Some("links")));
}

/// `font` puts back the glyphs a text asks for (Chromium 143: `font-feature-settings` is `normal` after it).
#[test]
fn the_font_shorthand_puts_the_features_back() {
    let page = compile(
        "<!DOCTYPE html><style>div{font-variant-ligatures:none}.f{font:16px serif}.k{font:inherit}.l{font:16px serif;font-variant-ligatures:none}</style>\
         <div>a<p class=f>b</p><p class=k>c</p><p class=l>d</p></div>",
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    );
    let of = |text: &str| page.tree.nodes.iter().find(|n| n.text.as_deref() == Some(text)).unwrap().text_style.unligated;
    assert_eq!(["a", "b", "c", "d"].map(of), [true, false, true, true]);
}

/// By `font-variant` too, beside its other words, and of an installed font, which has none (Edge 159).
#[test]
fn alternates_are_taken_wherever_they_are_said() {
    let face = |css: &str| {
        let html = format!("<!DOCTYPE html><style>@font-feature-values Own, Arial {{ @styleset {{ a: 2 }} }} {css}</style><p>links</p>");
        let page = compile(&html, CompileOptions { best_effort: true, ..CompileOptions::default() });
        page.elements.iter().flat_map(|e| e.unsupported.clone()).collect::<Vec<_>>()
    };
    for said in ["font-variant-alternates: styleset(a)", "font-variant: styleset(a) small-caps", "font-variant: historical-forms"] {
        assert_eq!(face(&format!("p {{ font-family: Arial; {said} }}")), Vec::<String>::new(), "{said}");
    }
}
