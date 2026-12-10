//! Kassina's empty pills (frogspawn-kassina-natif, natif-repro/5-pilules-vides, 10/12/2026): Inter declared as Google
//! Fonts and @fontsource-variable serve it, seven unicode-range subsets of one variable font (`font-weight: 100 900`),
//! cyrillic-ext first and latin last. Before, the first rule was the whole family, and the pills' labels (Inter 500 and
//! 600) were drawn in the cyrillic-ext subset, which has no Latin letter: boxes, or nothing. The same rules with the
//! latin one first drew them. Now the order of the rules does not change a label's face, file or width.
//! The subsets are Inter's as the Studio ships them (studio/src/polices, SIL OFL 1.1), the very files of Kassina's.
use lilyframe_compiler::site::{compile_site, desktop_options, face_file, text_width};

const POLICES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../studio/src/polices/");

/// Inter's subsets in the order Kassina's fonts.css declares them: (file in the Studio's polices, unicode-range).
const SUBSETS: &[(&str, &str)] = &[
    ("UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa2JL7SUc.woff2", "U+0460-052F, U+1C80-1C8A, U+20B4, U+2DE0-2DFF, U+A640-A69F, U+FE2E-FE2F"),
    ("UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa0ZL7SUc.woff2", "U+0301, U+0400-045F, U+0490-0491, U+04B0-04B1, U+2116"),
    ("UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa2ZL7SUc.woff2", "U+1F00-1FFF"),
    ("UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa1pL7SUc.woff2", "U+0370-0377, U+037A-037F, U+0384-038A, U+038C, U+038E-03A1, U+03A3-03FF"),
    (
        "UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa2pL7SUc.woff2",
        "U+0102-0103, U+0110-0111, U+0128-0129, U+0168-0169, U+01A0-01A1, U+01AF-01B0, U+0300-0301, U+0303-0304, U+0308-0309, U+0323, U+0329, U+1EA0-1EF9, U+20AB",
    ),
    (
        "UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa25L7SUc.woff2",
        "U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7, U+02DD-02FF, U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F, U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20C0, U+2113, U+2C60-2C7F, U+A720-A7FF",
    ),
    (
        "UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa1ZL7.woff2",
        "U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD",
    ),
];

/// The labels of Kassina's header and its filter pills, ASCII alone and with accents (which are in the latin subset).
const LABELS: &[&str] =
    &["Design", "Écosystème", "Flux, mode dev", "Spec et graphe", "Application et hôte", "Idées", "Kanban", "Worktrees gérés", "à relire", "37 % du plan"];

fn rules(family: &str, order: &[usize]) -> String {
    order
        .iter()
        .map(|&i| {
            let (file, range) = SUBSETS[i];
            format!("@font-face {{ font-family: '{family}'; font-style: normal; font-weight: 100 900; src: url(polices/{file}) format('woff2'); unicode-range: {range}; }}\n")
        })
        .collect()
}

#[test]
fn the_pills_labels_are_the_same_whichever_subset_is_declared_first() {
    let folder = std::env::temp_dir().join(format!("lilyframe-pill-subsets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("polices")).unwrap();
    for (file, _) in SUBSETS {
        std::fs::copy(format!("{POLICES}{file}"), folder.join("polices").join(file)).unwrap();
    }
    let kassina_order: Vec<usize> = (0..SUBSETS.len()).collect();
    let latin_first: Vec<usize> = std::iter::once(SUBSETS.len() - 1).chain(0..SUBSETS.len() - 1).collect();
    let mut body = String::new();
    for (i, label) in LABELS.iter().enumerate() {
        for (family, weight) in [("Kassina", 500), ("Kassina", 600), ("LatinFirst", 500), ("LatinFirst", 600)] {
            body.push_str(&format!(
                "<span class=\"pill\" id=\"{family}-{weight}-{i}\" style=\"font-family: '{family}', sans-serif; font-weight: {weight}\">{label}</span>"
            ));
        }
    }
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>\n{}{}\
         .pill {{ display: inline-block; font-size: 12px; padding: 2px 10px; border-radius: 999px; }}\n\
         </style></head><body>{body}</body></html>",
        rules("Kassina", &kassina_order),
        rules("LatinFirst", &latin_first)
    );
    std::fs::write(folder.join("index.html"), html).unwrap();
    // SAFETY: this test's process alone sets it (its own test binary).
    unsafe { std::env::set_var("LILYFRAME_CACHE", folder.join("cache")) };
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(1440.0, 900.0)).unwrap();
    let leaves = |id: &str| -> Vec<(String, Option<String>)> {
        let parent = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        let mut out = Vec::new();
        for (i, n) in page.tree.nodes.iter().enumerate() {
            if n.parent != Some(parent) {
                continue;
            }
            if let Some(text) = &n.text {
                out.push((text.to_string(), n.text_style.face.clone()));
            } else if n.name.as_deref() == Some("#text-runs") {
                for m in page.tree.nodes.iter().filter(|m| m.parent == Some(i)) {
                    out.push((m.text.as_deref().unwrap_or_default().to_string(), m.text_style.face.clone()));
                }
            }
        }
        out
    };
    let latin = SUBSETS[SUBSETS.len() - 1].0;
    for (i, label) in LABELS.iter().enumerate() {
        for weight in [500, 600] {
            let kassina = leaves(&format!("Kassina-{weight}-{i}"));
            let first = leaves(&format!("LatinFirst-{weight}-{i}"));
            // One run each: every character of a label is in the latin subset's range and file.
            assert_eq!(kassina.len(), 1, "{label} {weight}: {kassina:?}");
            assert_eq!(first.len(), 1, "{label} {weight}: {first:?}");
            assert_eq!(kassina[0].0, *label);
            let (face_k, face_f) = (kassina[0].1.clone().expect("a face"), first[0].1.clone().expect("a face"));
            let (file_k, file_f) = (face_file(&face_k).expect("a file"), face_file(&face_f).expect("a file"));
            // The same file (the latin subset, at the weight asked), whichever order: never the cyrillic-ext one.
            assert_eq!(file_k, file_f, "{label} {weight}: {face_k} {face_f}");
            assert!(!file_k.contains(SUBSETS[0].0), "{label} {weight}: drawn in cyrillic-ext ({file_k})");
            assert!(file_k.contains(latin) || file_k.contains("-wght"), "{label} {weight}: {file_k}");
            let (w_k, w_f) = (text_width(&face_k, 12.0, label).unwrap(), text_width(&face_f, 12.0, label).unwrap());
            assert!(w_k > 0.0 && (w_k - w_f).abs() < 1e-6, "{label} {weight}: {w_k} {w_f}");
        }
    }
    unsafe { std::env::remove_var("LILYFRAME_CACHE") };
    let _ = std::fs::remove_dir_all(&folder);
}
