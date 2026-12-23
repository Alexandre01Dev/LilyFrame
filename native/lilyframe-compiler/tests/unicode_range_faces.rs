//! A family split in unicode-range subsets (Google Fonts' latin, latin-ext, cyrillic... rules, one @font-face each, the
//! latin one last): each character is drawn in the rule whose range holds it and whose file has it, as Chromium's
//! segmented font face does. Before, the first rule declared was the whole family: Google Fonts' cyrillic-ext subset of
//! Inter, which has no Latin letter, and every text set in Inter was drawn as boxes (LilyFrame Studio and Kassina in
//! FrogLight, 10/12/2026).
use lilyframe_compiler::cascade::{range_covers, unicode_range};
use lilyframe_compiler::site::{compile_site, desktop_options, face_file, is_subset_face, text_width};
use lilyframe_compiler::truetype::TrueType;

#[test]
fn unicode_range_reads_ranges_single_code_points_and_wildcards() {
    assert_eq!(unicode_range("U+0000-00FF, U+0131, U+4??"), Some(vec![(0, 0xFF), (0x131, 0x131), (0x400, 0x4FF)]));
    assert_eq!(unicode_range("u+1F00-1FFF"), Some(vec![(0x1F00, 0x1FFF)]));
    assert_eq!(unicode_range("U+00FF-0000"), None, "a range backwards is invalid");
    assert_eq!(unicode_range("latin"), None);
    assert!(range_covers(&[], 0x10FFFF), "no range: every character");
    assert!(range_covers(&[(0, 0xFF)], 'a' as u32) && !range_covers(&[(0x400, 0x45F)], 'a' as u32));
}

/// A family whose ranges leave out the space draws its characters and is not its list's first font, whose face the texts
/// and the lines have (WPT css-fonts `font-face-unicode-range-2`).
#[test]
fn a_family_without_the_space_is_not_the_first_font() {
    let fonts = std::path::Path::new("/System/Library/Fonts/Supplemental");
    let folder = std::env::temp_dir().join(format!("lilyframe-spaceless-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for (from, to) in [("Times New Roman.ttf", "base.ttf"), ("Courier New.ttf", "marks.ttf")] {
        if std::fs::copy(fonts.join(from), folder.join(to)).is_err() {
            eprintln!("no {from} on this machine: not tested");
            return;
        }
    }
    let html = "<!DOCTYPE html><style>@font-face { font-family: Base; src: url(base.ttf) } @font-face { font-family: Marks; src: url(marks.ttf); unicode-range: U+26, U+30-39 }\n\
        @font-face { font-family: Spaced; src: url(marks.ttf); unicode-range: U+20-39 } p { font-family: Marks, Base } #c { font-family: Spaced, Base } #d { font-family: Marks }</style>\n\
        <p id=a>R &amp;22 D</p><p id=b>RD</p><p id=c>R 2</p><p id=d>2 R</p>";
    std::fs::write(folder.join("index.html"), html).unwrap();
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let runs = |id: &str| -> Vec<(String, String)> {
        let node = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        let texts = page.tree.descendants_and_self(node).into_iter().filter(|&n| page.tree[n].text.is_some());
        texts.map(|n| (page.tree[n].text.clone().unwrap(), page.tree[n].text_style.face.clone().unwrap_or_default())).collect()
    };
    let strut = |id: &str| page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).and_then(|n| n.strut.as_ref()).map(|s| s.face.clone().unwrap_or_default());
    let of = |all: &[(&str, &str)]| all.iter().map(|&(t, f)| (t.to_string(), f.to_string())).collect::<Vec<_>>();
    assert_eq!(runs("a"), of(&[("R ", "base"), ("&22", "marks"), (" D", "base")]));
    assert_eq!(runs("b"), of(&[("RD", "base")]));
    assert_eq!(runs("c"), of(&[("R", "base"), (" 2", "spaced")]));
    // (With no other family, the standard font.)
    let d = runs("d");
    assert_eq!((d.len(), d[0].1.as_str(), d[1].0.as_str()), (2, "marks", " R"));
    assert!(d[1].1 != "marks", "{d:?}");
    assert_eq!((strut("a").as_deref(), strut("c").as_deref()), (Some("base"), Some("spaced")));
    let _ = std::fs::remove_dir_all(&folder);
}

/// A font of the page's own without a space: its words are apart all the same, by the space of the next font that has one
/// (Chromium 152, WPT css-fonts `font-variation-settings-descriptor-01`, whose subset of Inter has letters alone).
#[test]
fn a_font_without_a_space_takes_the_next_one_s() {
    let Ok(mut font) = std::fs::read("/System/Library/Fonts/Supplemental/Courier New.ttf") else {
        eprintln!("no Courier New on this machine: not tested");
        return;
    };
    // Its character map made one of `a` to `z` alone (format 12, over the table's beginning).
    let at = |font: &[u8], i: usize| u32::from_be_bytes(font[i..i + 4].try_into().unwrap()) as usize;
    let tables = u16::from_be_bytes([font[4], font[5]]) as usize;
    let map = (0..tables).map(|t| 12 + 16 * t).find(|&t| &font[t..t + 4] == b"cmap").map(|t| at(&font, t + 8)).unwrap();
    let words: Vec<u16> = [[0, 1, 3, 10], [0, 12, 12, 0], [0, 28, 0, 0], [0, 1, 0, 0x61], [0, 0x7A, 0, 68]].concat();
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    font[map..map + bytes.len()].copy_from_slice(&bytes);
    let folder = std::env::temp_dir().join(format!("lilyframe-no-space-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("letters.ttf"), &font).unwrap();
    let html = "<!DOCTYPE html><style>@font-face { font-family: Letters; src: url(letters.ttf) } p { font: 16px Letters, Arial }</style><p id=a>ab cd e</p><p id=b>ab</p>";
    std::fs::write(folder.join("index.html"), html).unwrap();
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let runs = |id: &str| -> Vec<(String, String)> {
        let node = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        let texts = page.tree.descendants_and_self(node).into_iter().filter(|&n| page.tree[n].text.is_some());
        texts.map(|n| (page.tree[n].text.clone().unwrap(), page.tree[n].text_style.face.clone().unwrap_or_default())).collect()
    };
    let of = |all: &[(&str, &str)]| all.iter().map(|&(t, f)| (t.to_string(), f.to_string())).collect::<Vec<_>>();
    assert_eq!(runs("a"), of(&[("ab", "letters"), (" ", "arial"), ("cd", "letters"), (" ", "arial"), ("e", "letters")]));
    assert_eq!(runs("b"), of(&[("ab", "letters")]));
    let _ = std::fs::remove_dir_all(&folder);
}

/// What a page's font lacks is drawn in the next of its list that has it, one of the page's own as well as one of the
/// platform (WPT css-fonts `font-size-adjust-012`): in its subset, or in the size `font-size-adjust` gives it.
#[test]
fn a_page_s_second_font_draws_what_its_first_lacks() {
    let fonts = std::path::Path::new("/System/Library/Fonts/Supplemental");
    let folder = std::env::temp_dir().join(format!("lilyframe-listed-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/inter-opsz-latin.woff2"), folder.join("latin.woff2")).unwrap();
    for (from, to) in [("Times New Roman.ttf", "times.ttf"), ("Courier New.ttf", "courier.ttf")] {
        if std::fs::copy(fonts.join(from), folder.join(to)).is_err() {
            eprintln!("no {from} on this machine: not tested");
            return;
        }
    }
    let html = "<!DOCTYPE html><style>@font-face { font-family: Latin; src: url(latin.woff2) } @font-face { font-family: Wide; src: url(times.ttf) }\n\
        @font-face { font-family: Cut; src: url(times.ttf); unicode-range: U+20-7F } @font-face { font-family: Cut; src: url(courier.ttf); unicode-range: U+400-42F }\n\
        p { font-family: Latin, Wide; font-optical-sizing: none } #b { font-family: Latin, Cut, Wide } #c { font-family: Latin, Arial, Wide } #e { font-size-adjust: calc(0.3 * 3) }</style>\n\
        <p id=a>a \u{416}\u{301}\u{436} b</p><p id=b>a\u{416}\u{436}</p><p id=c>a\u{416}</p><p id=d>ab</p><p id=e>a\u{416}</p>";
    std::fs::write(folder.join("index.html"), html).unwrap();
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let runs = |id: &str| -> Vec<(String, String)> {
        let node = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        let texts = page.tree.descendants_and_self(node).into_iter().filter(|&n| page.tree[n].text.is_some());
        texts.map(|n| (page.tree[n].text.clone().unwrap(), page.tree[n].text_style.face.clone().unwrap_or_default())).collect()
    };
    let of = |all: &[(&str, &str)]| all.iter().map(|&(t, f)| (t.to_string(), f.to_string())).collect::<Vec<_>>();
    assert_eq!(runs("a"), of(&[("a ", "latin"), ("\u{416}\u{301}\u{436}", "wide"), (" b", "latin")]));
    let b = runs("b");
    assert_eq!((b.len(), b[0].1.as_str(), b[2].1.as_str()), (3, "latin", "wide"), "{b:?}");
    assert!(is_subset_face(&b[1].1) || b[1].1 == "cut", "{b:?}");
    assert!(runs("c").iter().all(|(_, face)| face != "wide"), "a font of the platform listed before it: {:?}", runs("c"));
    assert_eq!(runs("d"), of(&[("ab", "latin")]));
    let e = runs("e");
    assert!(e.len() == 2 && e[0].1 != "latin" && e[1].1 != "wide" && e[1].1.starts_with("wide"), "{e:?}");
    let _ = std::fs::remove_dir_all(&folder);
}

/// A font of this machine with no Latin `a` and a character Arial lacks, and that character: what a subset without
/// Latin stands for. None on a machine without one (the test then passes, saying so).
fn font_without_latin(arial: &TrueType) -> Option<(String, char)> {
    for file in [r"C:\Windows\Fonts\segmdl2.ttf", r"C:\Windows\Fonts\SegoeIcons.ttf", r"C:\Windows\Fonts\holomdl2.ttf"] {
        let Some(font) = TrueType::load(file) else { continue };
        if font.has('a' as u32) {
            continue;
        }
        if let Some(c) = (0xE000u32..0xF900).filter_map(char::from_u32).find(|&c| font.has(c as u32) && !arial.has(c as u32)) {
            return Some((file.to_string(), c));
        }
    }
    None
}

#[test]
fn a_family_split_in_unicode_range_subsets_draws_latin_from_its_latin_rule() {
    let arial_file = r"C:\Windows\Fonts\arial.ttf";
    let Some(arial) = TrueType::load(arial_file) else { return };
    let Some((other_file, other_char)) = font_without_latin(&arial) else {
        eprintln!("no font without Latin on this machine: not tested");
        return;
    };
    let folder = std::env::temp_dir().join(format!("lilyframe-unicode-range-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("polices")).unwrap();
    std::fs::copy(arial_file, folder.join("polices").join("latin.ttf")).unwrap();
    std::fs::copy(&other_file, folder.join("polices").join("pua.ttf")).unwrap();
    // As Google Fonts writes them: the subset without Latin first, the latin one last; and a second family the other
    // way round, which must not change which rule draws Latin.
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>\n\
         @font-face {{ font-family: 'Split'; font-weight: 100 900; src: url(polices/pua.ttf) format('truetype'); unicode-range: U+E000-F8FF; }}\n\
         @font-face {{ font-family: 'Split'; font-weight: 100 900; src: url(polices/latin.ttf) format('truetype'); unicode-range: U+0000-00FF, U+0131, U+2000-206F; }}\n\
         @font-face {{ font-family: 'Turned'; src: url(polices/latin.ttf) format('truetype'); unicode-range: U+0000-00FF; }}\n\
         @font-face {{ font-family: 'Turned'; src: url(polices/pua.ttf) format('truetype'); unicode-range: U+E000-F8FF; }}\n\
         .s {{ font-family: 'Split', serif; font-size: 16px; }} .t {{ font-family: 'Turned', serif; font-size: 16px; }}\n\
         </style></head><body><span class=\"s\" id=\"latin\">Wide</span><span class=\"s\" id=\"mixed\">a{other_char}b</span>\
         <span class=\"t\" id=\"turned\">Wide</span></body></html>"
    );
    std::fs::write(folder.join("index.html"), html).unwrap();
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let node = |id: &str| page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
    let leaves = |parent: usize| -> Vec<(String, Option<String>)> {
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
    // Latin text: the family's own face, its file the latin rule's (not the first rule declared, which has no `a`).
    assert_eq!(leaves(node("latin")), vec![("Wide".to_string(), Some("split".to_string()))]);
    assert!(face_file("split").unwrap().ends_with("latin.ttf"), "{:?}", face_file("split"));
    assert_eq!(text_width("split", 16.0, "Wide"), text_width("arial", 16.0, "Wide"));
    assert!(face_file("turned").unwrap().ends_with("latin.ttf"), "{:?}", face_file("turned"));
    assert_eq!(leaves(node("turned")), vec![("Wide".to_string(), Some("turned".to_string()))]);
    // A character of the other rule's range: drawn in that rule's face, the Latin around it in the family's own.
    let mixed = leaves(node("mixed"));
    assert_eq!(mixed.len(), 3, "{mixed:?}");
    assert_eq!(mixed[0], ("a".to_string(), Some("split".to_string())));
    assert_eq!(mixed[1].0, other_char.to_string());
    let subset = mixed[1].1.clone().expect("a face");
    assert!(is_subset_face(&subset), "{subset}");
    assert!(face_file(&subset).unwrap().ends_with("pua.ttf"));
    assert_eq!(mixed[2], ("b".to_string(), Some("split".to_string())));
    let _ = std::fs::remove_dir_all(&folder);
}
