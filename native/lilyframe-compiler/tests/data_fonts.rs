//! Fonts written in the style sheet itself (`src: url(data:…;base64,…)`), as DreamNetwork's Camphor and python.org's icons
//! are: their comma is not one between two sources; and a face declared twice, whose last rule is the one drawn, the one
//! before it when the last does not load. Before, no data: URL ever loaded and the first of two rules was kept.
use lilyframe_compiler::site::{compile_site, desktop_options, face_file};

/// Two fonts of this machine, different files.
fn fonts() -> Option<(Vec<u8>, Vec<u8>)> {
    let first = |files: &[&str]| files.iter().find_map(|f| std::fs::read(f).ok());
    Some((
        first(&["/System/Library/Fonts/Supplemental/Arial.ttf", r"C:\Windows\Fonts\arial.ttf"])?,
        first(&["/System/Library/Fonts/Supplemental/Georgia.ttf", r"C:\Windows\Fonts\georgia.ttf"])?,
    ))
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let v = (0..3).fold(0u32, |v, i| v << 8 | u32::from(three.get(i).copied().unwrap_or(0)));
        for i in 0..4 {
            out.push(if i <= three.len() { DIGITS[(v >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

#[test]
fn a_font_in_a_data_url_is_drawn_and_the_last_rule_of_a_face_wins() {
    let Some((arial, georgia)) = fonts() else {
        eprintln!("neither font on this machine: not tested");
        return;
    };
    let folder = std::env::temp_dir().join(format!("lilyframe-data-fonts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    // SAFETY: the only test of this file.
    unsafe { std::env::set_var("LILYFRAME_CACHE", folder.join("cache")) };
    let (a, g) = (base64(&arial), base64(&georgia));
    // (Its slashes and pluses escaped, as DreamNetwork's sheet writes them.)
    let escaped = a.replace('/', "%2F").replace('+', "%2B").replace('=', "%3D");
    let html = format!(
        "<!DOCTYPE html><html><head><style>\n\
         @font-face {{ font-family: 'Plain'; src: url(data:font/ttf;base64,{a}) format('truetype'); }}\n\
         @font-face {{ font-family: 'Quoted'; src: url(missing.eot) format('embedded-opentype'), url(\"data:application/octet-stream;charset=utf-8;base64,{escaped}\"); }}\n\
         @font-face {{ font-family: 'Twice'; src: url(data:font/ttf;base64,{a}) format('truetype'); }}\n\
         @font-face {{ font-family: 'Twice'; src: url(data:font/ttf;base64,{g}) format('truetype'); }}\n\
         @font-face {{ font-family: 'Broken'; src: url(data:font/ttf;base64,{a}) format('truetype'); }}\n\
         @font-face {{ font-family: 'Broken'; src: url(data:font/ttf;base64,AAAA) format('truetype'); }}\n\
         #plain {{ font-family: Plain }} #quoted {{ font-family: Quoted }} #twice {{ font-family: Twice }} #broken {{ font-family: Broken }}\n\
         </style></head><body><p id=plain>Text</p><p id=quoted>Text</p><p id=twice>Text</p><p id=broken>Text</p></body></html>"
    );
    std::fs::write(folder.join("index.html"), html).unwrap();
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let drawn = |id: &str| -> Vec<u8> {
        let at = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        let inside = |mut i: usize| loop {
            match page.tree.nodes[i].parent {
                _ if i == at => return true,
                Some(parent) => i = parent,
                None => return false,
            }
        };
        let leaf = (0..page.tree.nodes.len()).find(|&i| inside(i) && page.tree.nodes[i].text.is_some()).expect(id);
        let face = page.tree.nodes[leaf].text_style.face.clone().unwrap_or_default();
        std::fs::read(face_file(&face).unwrap_or_else(|| panic!("{id}: no file for {face:?}"))).unwrap()
    };
    assert!(drawn("plain") == arial, "a data: URL without quotes");
    assert!(drawn("quoted") == arial, "a data: URL without format(), after a source that is not read");
    assert!(drawn("twice") == georgia, "the last rule");
    assert!(drawn("broken") == arial, "the rule before one that does not load");
    let _ = std::fs::remove_dir_all(&folder);
}
