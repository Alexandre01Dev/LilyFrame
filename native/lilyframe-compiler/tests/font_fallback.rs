//! Font fallback by character (`CompileOptions::font_fallback`): a text its face lacks characters of becomes leaves of
//! runs in an anonymous inline box, each in the face that draws it; CSS's generic families and the standard font follow
//! the element's language, as Edge 158 picks them on Windows (the C# host's FontFallbackTests, e85a4016).
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::fallback::{self, FallbackRequest, FallbackRun};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

fn set(names: &[&str]) -> HashSet<String> {
    names.iter().map(|s| s.to_string()).collect()
}

fn page(html: &str, asked: &Rc<RefCell<Vec<FallbackRequest>>>, answer: impl Fn(&FallbackRequest) -> Vec<FallbackRun> + 'static) -> CompiledPage {
    let log = asked.clone();
    compile(
        html,
        CompileOptions {
            best_effort: true,
            font_faces: Some(set(&["arial", "arial bold", "times new roman", "segoe ui symbol", "yu gothic", "yu gothic bold", "microsoft yahei", "georgia"])),
            installed_families: Some(set(&["arial", "times new roman", "segoe ui symbol", "yu gothic", "microsoft yahei", "georgia"])),
            font_fallback: Some(Rc::new(move |request: &FallbackRequest| {
                log.borrow_mut().push(request.clone());
                answer(request)
            })),
            ..CompileOptions::default()
        },
    )
}

fn texts(page: &CompiledPage) -> Vec<(String, String)> {
    page.tree.nodes.iter().filter_map(|n| n.text.as_ref().map(|t| (t.clone(), n.text_style.face.clone().unwrap_or_default()))).collect()
}

fn run(length: usize, family: Option<&str>) -> FallbackRun {
    FallbackRun { length, family: family.map(str::to_string) }
}

#[test]
fn a_text_its_face_lacks_characters_of_becomes_runs_in_an_inline_box_of_no_font() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let page = page(
        "<!DOCTYPE html><html><head><style>p { font: 16px Georgia, Arial, serif; }</style></head><body><p>✦ a</p><p>plain ascii</p></body></html>",
        &asked,
        |r| vec![run(1, Some("Segoe UI Symbol")), run(r.text.encode_utf16().count() - 1, None)],
    );
    // Only the text with a character beyond printable ASCII is asked about, with the rest of its group.
    let asked = asked.borrow();
    assert_eq!(asked.len(), 1);
    let r = &asked[0];
    assert_eq!((r.text.as_str(), r.face.as_str(), r.first_family.as_str()), ("✦ a", "georgia", "georgia"));
    assert_eq!(r.families, vec!["arial".to_string(), "times new roman".to_string()]);
    assert_eq!((r.weight, r.italic, r.monospace, r.locale.as_str()), (400, false, false, ""));
    let runs = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some("#text-runs")).expect("a run box");
    assert!(page.tree[runs].strut.is_none());
    let children: Vec<(String, String)> = page.tree[runs]
        .children
        .iter()
        .map(|&c| (page.tree[c].text.clone().unwrap(), page.tree[c].text_style.face.clone().unwrap()))
        .collect();
    assert_eq!(children, vec![("✦".to_string(), "segoe ui symbol".to_string()), (" a".to_string(), "georgia".to_string())]);
    assert!(texts(&page).contains(&("plain ascii".to_string(), "georgia".to_string())));
}

/// A letter and the accents on it are drawn in one font (Chromium 152, WPT css-counter-styles `counter-armenian-range`): in
/// the text's own when the letter's has not the accents, whatever font has them.
#[test]
fn a_letter_and_its_accents_are_in_one_font() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let runs = |text: &str, family: &'static str| {
        let html = format!("<!DOCTYPE html><html><body><p style=\"font: 16px Georgia\">{text}</p></body></html>");
        // (Each accent from another font than its letter's.)
        let page = page(&html, &asked, move |r| r.text.chars().map(|c| run(c.len_utf16(), if c == '\u{302}' { Some("Yu Gothic") } else { Some(family) })).collect());
        texts(&page)
    };
    let of = |parts: &[(&str, &str)]| parts.iter().map(|(text, face)| (text.to_string(), face.to_string())).collect::<Vec<_>>();
    // A font this machine has not: nothing says it has the accent.
    assert_eq!(runs("\u{531}\u{302}\u{532}", "Segoe UI Symbol"), of(&[("\u{531}\u{302}", "georgia"), ("\u{532}", "segoe ui symbol")]));
    // Cyrillic letters, Latin and Greek ones may be one character with theirs.
    assert_eq!(runs("\u{434}\u{302}", "Segoe UI Symbol"), of(&[("\u{434}", "segoe ui symbol"), ("\u{302}", "yu gothic")]));
    // (Arial has it, where this machine has Arial.)
    if lilyframe_compiler::site::face_file("arial").is_some() {
        assert_eq!(runs("\u{5D0}\u{302}", "Arial"), of(&[("\u{5D0}\u{302}", "arial")]));
    }
}

#[test]
fn a_fallback_run_takes_its_familys_face_for_the_texts_weight() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let page = page("<!DOCTYPE html><html><body><b style=\"font-family: Arial\">x 日本</b></body></html>", &asked, |_| vec![run(2, None), run(2, Some("Yu Gothic"))]);
    assert_eq!(asked.borrow()[0].weight, 700);
    assert!(texts(&page).contains(&("日本".to_string(), "yu gothic bold".to_string())));
    // A family the host has no face of keeps the text's own.
    let page = page_with_unknown(&asked);
    assert!(texts(&page).contains(&("x ✦".to_string(), "arial".to_string())));
}

fn page_with_unknown(asked: &Rc<RefCell<Vec<FallbackRequest>>>) -> CompiledPage {
    page("<!DOCTYPE html><html><body><p style=\"font-family: Arial\">x ✦</p></body></html>", asked, |_| vec![run(2, None), run(1, Some("Webdings"))])
}

/// In quotes a generic family's name is a font's own: a list goes on past it, to its next family or the standard font
/// (Chromium 152, WPT css-fonts `quoted-generic-ignored`).
#[test]
fn a_generic_family_in_quotes_is_none() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    for (list, face) in [
        ("sans-serif, Georgia", "arial"),
        ("'sans-serif', Georgia", "georgia"),
        ("'Sans-Serif', 'monospace', serif, Georgia", "times new roman"),
        ("'sans-serif'", "times new roman"),
        ("'arial'", "arial"),
    ] {
        let page = page(&format!("<!DOCTYPE html><p style=\"font-family: {list}\">a</p>"), &asked, |_| Vec::new());
        assert_eq!(texts(&page), [("a".to_string(), face.to_string())], "{list}");
    }
}

#[test]
fn generic_families_and_the_standard_font_follow_the_elements_language() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let page = page(
        "<!DOCTYPE html><html lang=\"ja\"><body>\n<p style=\"font-family: sans-serif\">テキスト</p><p style=\"font-family: Nothing, Arial\">ラテン ✦</p>\n\
         <p lang=\"zh-CN\" style=\"font-family: sans-serif\">中文</p><p lang=\"fr\" style=\"font-family: sans-serif\">é</p>\n</body></html>",
        &asked,
        |r| vec![run(r.text.encode_utf16().count(), None)],
    );
    let t = texts(&page);
    assert!(t.contains(&("テキスト".to_string(), "yu gothic".to_string())));
    assert!(t.contains(&("中文".to_string(), "microsoft yahei".to_string())));
    assert!(t.contains(&("é".to_string(), "arial".to_string())));
    let asked = asked.borrow();
    let latin = asked.iter().find(|r| r.text == "ラテン ✦").expect("asked");
    assert_eq!((latin.locale.as_str(), latin.face.as_str()), ("ja", "arial"));
    assert_eq!(latin.families, vec!["yu gothic".to_string()]);
}

#[test]
fn the_scripts_and_generic_tables_are_edges() {
    assert_eq!(
        [fallback::script_of(Some("ja-JP")), fallback::script_of(Some("zh")), fallback::script_of(Some("zh-TW")), fallback::script_of(Some("zh-Hant-HK")), fallback::script_of(Some("ko")), fallback::script_of(Some("en"))],
        ["Jpan", "Hans", "Hant", "Hant", "Kore", ""]
    );
    assert_eq!([fallback::generic("monospace", "Jpan"), fallback::generic("monospace", "Hans"), fallback::generic("monospace", "")], [Some("ms gothic"), Some("nsimsun"), Some("consolas")]);
    assert_eq!((fallback::generic("serif", "Hans"), fallback::standard("")), (Some("simsun"), "times new roman"));
    assert_eq!(fallback::generic("arial", ""), None);
}

#[test]
fn a_collections_face_is_named_by_its_index() {
    assert_eq!(lilyframe_compiler::truetype::split_face("C:/fonts/msyh.ttc#1"), ("C:/fonts/msyh.ttc".to_string(), 1));
    assert_eq!(lilyframe_compiler::truetype::split_face("C:/fonts/arial.ttf"), ("C:/fonts/arial.ttf".to_string(), 0));
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let gothic = format!("{windows}\\Fonts\\msgothic.ttc");
    if std::path::Path::new(&gothic).exists() {
        let faces = lilyframe_compiler::site::collection_faces(&gothic);
        assert!(faces.contains(&("ms gothic".to_string(), 0)) && faces.contains(&("ms pgothic".to_string(), 2)), "{faces:?}");
        assert!(lilyframe_compiler::truetype::TrueType::load(&format!("{gothic}#2")).expect("MS PGothic").has(0x2460));
    }
}

#[test]
fn a_text_of_characters_its_face_is_known_to_have_is_not_asked_about_again() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let star = |r: &FallbackRequest| match r.text.encode_utf16().position(|u| u == 0x2726) {
        Some(at) => vec![run(at, None), run(1, Some("Segoe UI Symbol")), run(r.text.encode_utf16().count() - at - 1, None)],
        None => vec![run(r.text.encode_utf16().count(), None)],
    };
    let page = page(
        "<!DOCTYPE html><html><head><style>p { font-family: Georgia }</style></head><body><p>café</p><p>é</p><p>é ✦</p><p>“é”</p><p>é\u{301}</p></body></html>",
        &asked,
        star,
    );
    let texts = texts(&page);
    for (text, face) in [("café", "georgia"), ("é", "georgia"), ("é ", "georgia"), ("✦", "segoe ui symbol"), ("“é”", "georgia"), ("é\u{301}", "georgia")] {
        assert!(texts.contains(&(text.to_string(), face.to_string())), "{text} in {face}: {texts:?}");
    }
    // (Where the face has a file here: one that has none may have one later, and is asked about each time.)
    if lilyframe_compiler::site::face_file("georgia").is_some() {
        let asked: Vec<String> = asked.borrow().iter().map(|r| r.text.clone()).collect();
        assert_eq!(asked, ["café", "é ✦", "“é”", "é\u{301}"]);
    }
}

/// A font the machine lacks is drawn in the one it has under its other name, before the list's next family (Edge 159 on
/// Windows: `Helvetica, Verdana` is in Arial, `Times, Verdana` in Times New Roman); one with no other name is passed over.
#[test]
fn a_font_the_machine_lacks_is_drawn_under_its_other_name() {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let face = |list: &str| {
        let html = format!("<!DOCTYPE html><html><body><p style='font: 16px {list}'>text</p></body></html>");
        texts(&page(&html, &asked, |_| Vec::new())).remove(0).1
    };
    assert_eq!(face("Helvetica, Georgia"), "arial");
    assert_eq!(face("\"helvetica\", Georgia"), "arial");
    assert_eq!(face("Times, Georgia"), "times new roman");
    assert_eq!(face("Helvetica Neue, Georgia"), "georgia");
    assert_eq!(face("Georgia, Helvetica"), "georgia");
}
