//! The platform's fonts outside Windows (macOS's font folders, a Linux machine's), named as the Windows registry names
//! faces, and a site's own font found on macOS, where a site path built in Windows' form (`\Users\…`) names no file.
#![cfg(not(windows))]

use lilyframe_compiler::site::{
    add_font_file, add_linux_stand_ins, add_stand_ins, compile_site, default_font_file, desktop_options, face_file, platform_faces, read_font_folder,
};
use std::collections::HashMap;

/// A TrueType face's bytes reduced to what names it: an sfnt header and a name table whose full name (name 4, Windows
/// English record) is `full`.
fn named_face(full: &str) -> Vec<u8> {
    let text: Vec<u8> = full.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut name = Vec::new();
    for v in [0u16, 1, 18, 3, 1, 0x409, 4, text.len() as u16, 0] {
        name.extend_from_slice(&v.to_be_bytes());
    }
    name.extend_from_slice(&text);
    let mut font = 0x0001_0000u32.to_be_bytes().to_vec();
    for v in [1u16, 16, 0, 0] {
        font.extend_from_slice(&v.to_be_bytes());
    }
    font.extend_from_slice(b"name");
    for v in [0u32, 28, name.len() as u32] {
        font.extend_from_slice(&v.to_be_bytes());
    }
    font.extend_from_slice(&name);
    font
}

/// A collection of `faces` (each a `named_face`), their table offsets moved to count from the collection's start.
fn collection(faces: &[Vec<u8>]) -> Vec<u8> {
    let header = 12 + 4 * faces.len();
    let mut out = b"ttcf".to_vec();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&(faces.len() as u32).to_be_bytes());
    let mut at = header;
    for f in faces {
        out.extend_from_slice(&(at as u32).to_be_bytes());
        at += f.len();
    }
    let mut at = header;
    for f in faces {
        let mut face = f.clone();
        let offset = u32::from_be_bytes(face[20..24].try_into().unwrap()) + at as u32;
        face[20..24].copy_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&face);
        at += f.len();
    }
    out
}

fn temporary(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("lilyframe-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// The text node under the element named `id`, and the face it is set in.
fn face_of(page: &lilyframe_compiler::compiler::CompiledPage, id: &str) -> Option<String> {
    let element = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect("the element");
    let text = page.tree.nodes.iter().find(|n| n.parent == Some(element) && n.text.is_some()).expect("its text");
    text.text_style.face.clone()
}

#[test]
fn a_folders_fonts_are_named_by_their_full_names_the_first_folder_winning() {
    let first = temporary("fonts-first");
    let second = temporary("fonts-second");
    std::fs::write(first.join("Any Name.ttf"), named_face("Arial")).unwrap();
    std::fs::write(second.join("Arial.ttf"), named_face("Arial")).unwrap();
    std::fs::write(second.join("Arial Bold.ttf"), named_face("Arial Bold")).unwrap();
    std::fs::write(second.join("notes.txt"), "not a font").unwrap();
    std::fs::write(second.join("broken.ttf"), "not a font either").unwrap();
    // Helvetica's collection says "Oblique" for italic; Times' names its regular face "Times Roman".
    std::fs::write(second.join("Helvetica.ttc"), collection(&[named_face("Helvetica"), named_face("Helvetica Bold Oblique")])).unwrap();
    std::fs::write(second.join("Times.ttc"), collection(&[named_face("Times Roman"), named_face("Times Bold")])).unwrap();
    let mut faces = HashMap::new();
    for folder in [&first, &second] {
        read_font_folder(&folder.to_string_lossy(), &mut faces, 0);
    }
    let in_first = |name: &str| first.join(name).to_string_lossy().into_owned();
    let in_second = |name: &str| second.join(name).to_string_lossy().into_owned();
    assert_eq!(faces.get("arial"), Some(&in_first("Any Name.ttf")));
    assert_eq!(faces.get("arial bold"), Some(&in_second("Arial Bold.ttf")));
    assert_eq!(faces.get("helvetica"), Some(&format!("{}#0", in_second("Helvetica.ttc"))));
    assert_eq!(faces.get("helvetica bold oblique"), Some(&format!("{}#1", in_second("Helvetica.ttc"))));
    assert_eq!(faces.get("helvetica bold italic"), faces.get("helvetica bold oblique"));
    assert_eq!(faces.get("times"), Some(&format!("{}#0", in_second("Times.ttc"))));
    assert_eq!(faces.get("times bold"), Some(&format!("{}#1", in_second("Times.ttc"))));
    assert_eq!(faces.len(), 8, "{faces:?}");
    let _ = std::fs::remove_dir_all(&first);
    let _ = std::fs::remove_dir_all(&second);
}

#[test]
fn the_system_font_is_what_apple_system_names_and_stands_in_for_segoe_ui() {
    let folder = temporary("fonts-system");
    std::fs::write(folder.join("SFNS.ttf"), named_face("System Font")).unwrap();
    std::fs::write(folder.join("SFNSItalic.ttf"), named_face("System Font Regular Italic")).unwrap();
    std::fs::write(folder.join("Menlo.ttc"), collection(&[named_face("Menlo Regular"), named_face("Menlo Bold")])).unwrap();
    let mut faces = HashMap::new();
    read_font_folder(&folder.to_string_lossy(), &mut faces, 0);
    add_stand_ins(&mut faces);
    let sf = folder.join("SFNS.ttf").to_string_lossy().into_owned();
    for face in ["-apple-system", "blinkmacsystemfont", "system-ui", "segoe ui"] {
        assert_eq!(faces.get(face), Some(&sf), "{face}");
    }
    assert_eq!(faces.get("segoe ui italic"), faces.get("system-ui italic"));
    assert!(!faces.contains_key("system font"), "San Francisco's own names are not a family pages name");
    // Menlo's regular face is "Menlo Regular": " regular" dropped, as the registry names faces.
    assert!(faces.get("menlo").is_some_and(|f| f.ends_with("Menlo.ttc#0")));
    assert_eq!(faces.get("consolas"), faces.get("menlo"));
    assert_eq!(faces.get("consolas bold"), faces.get("menlo bold"));
    let _ = std::fs::remove_dir_all(&folder);
}

/// The faces of a folder that holds fonts of these full names, with those a Linux machine has stand in for others.
fn linux_faces(name: &str, fonts: &[&str]) -> HashMap<String, String> {
    let folder = temporary(name);
    for font in fonts {
        std::fs::write(folder.join(format!("{font}.ttf")), named_face(font)).unwrap();
    }
    let mut faces = HashMap::new();
    read_font_folder(&folder.to_string_lossy(), &mut faces, 0);
    add_linux_stand_ins(&mut faces);
    let _ = std::fs::remove_dir_all(&folder);
    faces.into_iter().map(|(face, file)| (face, file.rsplit('/').next().unwrap().trim_end_matches(".ttf").to_owned())).collect()
}

#[test]
fn a_linux_machines_fonts_stand_in_for_those_pages_name() {
    let faces = linux_faces(
        "fonts-linux",
        &["Liberation Sans", "Liberation Sans Bold", "Liberation Serif", "Liberation Serif Italic", "Liberation Mono", "DejaVu Sans", "DejaVu Sans Bold Oblique", "Carlito"],
    );
    let file = |face: &str| faces.get(face).map(String::as_str);
    assert_eq!((file("arial"), file("arial bold"), file("helvetica")), (Some("Liberation Sans"), Some("Liberation Sans Bold"), Some("Liberation Sans")));
    assert_eq!((file("times new roman"), file("times italic")), (Some("Liberation Serif"), Some("Liberation Serif Italic")));
    assert_eq!((file("courier new"), file("consolas")), (Some("Liberation Mono"), Some("Liberation Mono")));
    assert_eq!((file("system-ui"), file("system-ui bold italic")), (Some("DejaVu Sans"), Some("DejaVu Sans Bold Oblique")));
    assert_eq!(file("calibri"), Some("Carlito"));
    // One family gives all four styles: no bold italic of DejaVu's beside Liberation's regular.
    assert_eq!(file("arial bold italic"), None);
    // The page's next name is taken for these, as in a browser.
    assert_eq!((file("verdana"), file("menlo"), file("georgia")), (None, None, None));
}

#[test]
fn a_linux_machines_own_arial_is_kept_and_its_only_font_serves_every_page() {
    let faces = linux_faces("fonts-linux-arial", &["Arial", "Liberation Sans", "Liberation Sans Bold"]);
    assert_eq!(faces.get("arial").map(String::as_str), Some("Arial"));
    assert!(!faces.contains_key("arial bold"), "Liberation's bold is not Arial's");
    let faces = linux_faces("fonts-linux-one", &["Noto Sans"]);
    for face in ["arial", "times new roman", "courier new", "consolas", "system-ui"] {
        assert_eq!(faces.get(face).map(String::as_str), Some("Noto Sans"), "{face}");
    }
}

/// A device that holds an application and no font: its pages are set in the one they bring.
#[test]
fn a_page_with_no_font_named_is_set_in_the_machines_or_in_its_own() {
    let folder = temporary("fonts-default");
    std::fs::write(folder.join("own.ttf"), named_face("Own")).unwrap();
    std::fs::write(
        folder.join("index.html"),
        "<!DOCTYPE html><style>@font-face { font-family: \"lily own\"; src: url(own.ttf); } p { font-family: 'lily own' }</style><p>x</p>",
    )
    .unwrap();
    compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let file = default_font_file();
    match platform_faces().get("times new roman") {
        Some(machine) => assert_eq!(file.as_ref(), Some(machine)),
        None => assert!(file.is_some(), "neither the page's font nor the machine's"),
    }
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_file_that_is_not_a_font_adds_no_face() {
    let folder = temporary("fonts-none");
    std::fs::write(folder.join("empty.ttf"), []).unwrap();
    std::fs::write(folder.join("readme.otf"), "text").unwrap();
    let mut faces = HashMap::new();
    for name in ["empty.ttf", "readme.otf", "missing.ttf"] {
        add_font_file(&folder.join(name).to_string_lossy(), &mut faces);
    }
    assert!(faces.is_empty(), "{faces:?}");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_sites_truetype_font_is_found_where_the_platform_keeps_the_file() {
    // A TrueType face the machine has, copied into the site as VS Code's codicon.ttf is in its media folder. (By name: the
    // first of a HashMap was at times a variable one, San Francisco's, whose face is named with the weight it is set at.)
    let known = ["arial", "dejavu sans", "liberation sans"].iter().filter_map(|n| platform_faces().get(*n));
    // (Nor a variable one that stands in for Arial on a Linux machine: its table directory names `fvar`.)
    let fixed = |f: &String| std::fs::read(f).is_ok_and(|b| !b[..b.len().min(1024)].windows(4).any(|tag| tag == b"fvar"));
    let Some(source) = known.filter(|f| f.ends_with(".ttf") && fixed(f)).next().cloned() else { return };
    let folder = temporary("site-ttf");
    std::fs::create_dir_all(folder.join("media")).unwrap();
    std::fs::copy(&source, folder.join("media").join("icons.ttf")).unwrap();
    std::fs::write(
        folder.join("index.html"),
        "<!DOCTYPE html><html><head><style>\
         @font-face { font-family: \"lily site icons\"; src: url(\"media/icons.ttf\") format(\"truetype\"); }\
         .i { font: 16px/1 'lily site icons'; }</style></head><body><span class=\"i\" id=\"t\">x</span></body></html>",
    )
    .unwrap();
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    assert_eq!(face_of(&page, "t").as_deref(), Some("lily site icons"));
    let file = face_file("lily site icons").expect("the site's face has its file");
    assert!(std::path::Path::new(&file).is_file(), "{file}");
    let _ = std::fs::remove_dir_all(&folder);
}

#[cfg(target_os = "macos")]
#[test]
fn on_macos_the_generic_families_have_files_and_a_page_is_set_in_them() {
    for face in ["times", "helvetica", "courier", "system-ui", "-apple-system", "segoe ui", "arial", "times new roman"] {
        let file = platform_faces().get(face).unwrap_or_else(|| panic!("no file for {face}"));
        let path = file.rsplit_once('#').filter(|(_, i)| i.bytes().all(|b| b.is_ascii_digit())).map_or(file.as_str(), |(p, _)| p);
        assert!(std::path::Path::new(path).is_file(), "{face}: {file}");
    }
    let folder = temporary("mac-generic");
    std::fs::write(
        folder.join("index.html"),
        "<!DOCTYPE html><html><body>\
         <p id=\"a\" style=\"font-family: -apple-system, BlinkMacSystemFont, sans-serif\">a</p>\
         <p id=\"b\" style=\"font-family: sans-serif\">b</p>\
         <p id=\"c\" style=\"font-family: 'Segoe WPC', 'Segoe UI', sans-serif\">c</p>\
         <p id=\"d\">d</p>\
         <p id=\"e\" style=\"font-family: monospace\">e</p>\
         </body></html>",
    )
    .unwrap();
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    // The page's own font (no font-family) stays CSS's initial Times New Roman, which macOS has too.
    // (monospace is Menlo there, as Chromium 152 draws it.)
    for (id, face) in [("a", "system-ui"), ("b", "helvetica"), ("c", "segoe ui"), ("d", "times new roman"), ("e", "menlo")] {
        // (The system font's instance at the text's optical size, "system-ui @opsz17", is the same face.)
        let found = face_of(&page, id).expect("its face");
        assert_eq!(found.split(" @").next(), Some(face), "{id}");
    }
    let _ = std::fs::remove_dir_all(&folder);
}
