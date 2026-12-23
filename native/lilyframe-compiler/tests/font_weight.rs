//! A text's face among its family's weights: as CSS Fonts 4 matches them, and as DirectWrite does (Edge on Windows).
//! The C# host's FontWeightTests (497f28bf), case for case.
use lilyframe_compiler::compiler::{compile, CompileOptions, WeightMatching};
use std::collections::HashSet;

fn face(html: &str, faces: &[&str], installed: &[&str], matching: WeightMatching) -> Option<String> {
    let set = |names: &[&str]| -> HashSet<String> { names.iter().map(|s| s.to_string()).collect() };
    let page = compile(
        html,
        CompileOptions {
            best_effort: true,
            font_faces: Some(set(faces)),
            installed_families: Some(set(installed)),
            weight_matching: matching,
            ..CompileOptions::default()
        },
    );
    let t = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some("t")).expect("the paragraph");
    let text = page.tree.nodes.iter().find(|n| n.parent == Some(t) && n.text.is_some()).expect("its text");
    // (On macOS the system font stands in for these: its instance at the text's optical size, "segoe ui @opsz17", is
    // the same face.)
    let face = text.text_style.face.clone()?;
    Some(face.split(" @").next().unwrap().to_string())
}

#[test]
fn a_weight_takes_the_face_css_matching_picks() {
    for (weight, expected) in [
        (300, "segoe ui light"),
        (350, "segoe ui light"),
        (100, "segoe ui light"),
        (400, "segoe ui"),
        (500, "segoe ui"),
        (600, "segoe ui semibold"),
        (700, "segoe ui bold"),
        (800, "segoe ui bold"),
    ] {
        let html = format!("<!DOCTYPE html><body><p id=\"t\" style=\"font-family: system-ui; font-weight: {weight}\">Display</p></body>");
        let faces = ["segoe ui", "segoe ui light", "segoe ui semibold", "segoe ui bold", "times new roman"];
        assert_eq!(face(&html, &faces, &["segoe ui", "times new roman"], WeightMatching::Css).as_deref(), Some(expected), "{weight}");
    }
}

// Edge 158 on Windows, measured on Segoe UI's faces (Light 300, Semilight 350, Regular, Semibold 600, Bold 700, Black 900).
#[test]
fn on_windows_a_weight_takes_the_face_direct_write_picks() {
    for (weight, expected) in [
        (1, "segoe ui light"),
        (325, "segoe ui light"),
        (375, "segoe ui semilight"),
        (450, "segoe ui"),
        (475, "segoe ui"),
        (500, "segoe ui semibold"),
        (525, "segoe ui semibold"),
        (650, "segoe ui bold"),
        (750, "segoe ui bold"),
        (800, "segoe ui black"),
        (1000, "segoe ui black"),
    ] {
        let html = format!("<!DOCTYPE html><body><p id=\"t\" style=\"font-family: 'Segoe UI'; font-weight: {weight}\">Display</p></body>");
        let faces = ["segoe ui", "segoe ui light", "segoe ui semilight", "segoe ui semibold", "segoe ui bold", "segoe ui black"];
        assert_eq!(face(&html, &faces, &["segoe ui"], WeightMatching::DirectWrite).as_deref(), Some(expected), "{weight}");
    }
}

// Chromium 152 on macOS, whose fonts say so: "Arial Black" is a family, not Arial's black; Avenir's is its own.
#[test]
#[cfg(target_os = "macos")]
fn on_a_mac_a_family_named_as_a_weight_is_not_the_shorter_one_s() {
    let faces = ["arial", "arial bold", "arial black", "avenir", "avenir black"];
    for (family, weight, expected) in [
        ("Arial", 800, "arial bold"),
        ("Arial", 900, "arial bold"),
        ("Arial Black", 400, "arial black"),
        ("Arial Black", 900, "arial black"),
        ("Avenir", 900, "avenir black"),
    ] {
        let html = format!("<!DOCTYPE html><body><p id=\"t\" style=\"font-family: '{family}'; font-weight: {weight}\">Display</p></body>");
        assert_eq!(face(&html, &faces, &["arial", "arial black", "avenir"], WeightMatching::Css).as_deref(), Some(expected), "{family} {weight}");
    }
}
