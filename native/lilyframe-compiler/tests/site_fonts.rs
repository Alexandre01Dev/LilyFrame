//! A site's own fonts (@font-face): a WOFF 1.0 source is decoded to its sfnt in the cache and that file is the face's
//! (measured, given to the host and to a bundle's FACE section); its address may be a `file:` URL into the site
//! escaped as VS Code's `CSS.escape` writes it; a source that does not decode gives way to the next one; a WOFF 2.0
//! (KaTeX's, when it is on this machine) measures as its TrueType file does.
use lilyframe_compiler::site::{compile_site, desktop_options, face_file, text_width};

/// A TrueType file packed as a WOFF 1.0 whose tables are all stored (compressed length = original length).
fn stored_woff(sfnt: &[u8]) -> Vec<u8> {
    let be16 = |at: usize| u16::from_be_bytes([sfnt[at], sfnt[at + 1]]) as usize;
    let be32 = |at: usize| u32::from_be_bytes(sfnt[at..at + 4].try_into().unwrap()) as usize;
    let count = be16(4);
    let mut tables: Vec<(usize, usize, usize, usize)> = (0..count).map(|i| (be32(12 + 16 * i), be32(12 + 16 * i + 4), be32(12 + 16 * i + 8), be32(12 + 16 * i + 12))).collect();
    tables.sort_by_key(|t| t.0);
    let mut data = Vec::new();
    let mut directory = Vec::new();
    for &(tag, checksum, offset, length) in &tables {
        let at = 44 + 20 * count + data.len();
        for v in [tag, at, length, length, checksum] {
            directory.extend_from_slice(&(v as u32).to_be_bytes());
        }
        data.extend_from_slice(&sfnt[offset..offset + length]);
        data.resize((data.len() + 3) & !3, 0);
    }
    let mut out = b"wOFF".to_vec();
    out.extend_from_slice(&sfnt[0..4]);
    out.extend_from_slice(&((44 + directory.len() + data.len()) as u32).to_be_bytes());
    out.extend_from_slice(&(count as u16).to_be_bytes());
    out.extend_from_slice(&[0; 2 + 4 + 4 + 20]);
    out.extend_from_slice(&directory);
    out.extend_from_slice(&data);
    out
}

/// `CSS.escape` for an address: every ASCII character but letters, digits, `-` and `_` escaped.
fn css_escape(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii() && !c.is_ascii_alphanumeric() && c != '-' && c != '_' { format!("\\{c}") } else { c.to_string() }).collect()
}

#[test]
fn a_file_url_names_its_path() {
    use lilyframe_compiler::site::file_url_path;
    // The C# WoffTests.AFileUrlNamesItsPath, case for case.
    assert_eq!(file_url_path("file:///c:/Users/x%20y/a.woff").as_deref(), Some("C:/Users/x y/a.woff"));
    assert_eq!(file_url_path("FILE:///C:/a.woff?v=1#f").as_deref(), Some("C:/a.woff"));
    assert_eq!(file_url_path("file://localhost/D:/a.woff").as_deref(), Some("D:/a.woff"));
    assert_eq!(file_url_path("file://server/share/a.woff"), None);
    assert_eq!(file_url_path("http://example.com/a.woff"), None);
}

#[test]
fn a_woff_source_is_drawn_from_its_decoded_sfnt() {
    let arial = r"C:\Windows\Fonts\arial.ttf";
    let Ok(sfnt) = std::fs::read(arial) else { return };
    let _cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let folder = std::env::temp_dir().join(format!("lilyframe-site-fonts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("fonts")).unwrap();
    let woff = stored_woff(&sfnt);
    std::fs::write(folder.join("fonts").join("icons.woff"), &woff).unwrap();
    std::fs::write(folder.join("fonts").join("icons.woff2"), b"wOF2 not read").unwrap();
    // An .eot (Font Awesome's first source): never a face, whatever "opentype" its format names.
    std::fs::write(folder.join("fonts").join("icons.eot"), [0x10u8, 0x20, 0, 0, 1, 0, 2, 0]).unwrap();
    let root = folder.to_string_lossy().replace('\\', "/");
    // VS Code's address: its drive in lower case, every character escaped.
    let url = format!("file:///{}{}/fonts/icons.woff", root[..1].to_ascii_lowercase(), &root[1..]);
    let html = format!(
        "<!DOCTYPE html><html><head><style>\n\
         @font-face {{ src: url('fonts/icons.eot?#iefix') format('embedded-opentype'), url('fonts/icons.woff2') format('woff2'), url('{}') format('woff'); font-family: 'Lily Icons'; font-weight: normal; font-style: normal; }}\n\
         @font-face {{ font-family: Plain; src: url(fonts/icons.woff); }}\n\
         .i {{ font-family: 'Lily Icons', serif; font-size: 16px; }}\n\
         .p {{ font-family: Plain; font-size: 16px; }}\n\
         </style></head><body><span class=\"i\" id=\"t\">Wide</span><span class=\"p\" id=\"u\">Wide</span></body></html>",
        css_escape(&url)
    );
    std::fs::write(folder.join("index.html"), html).unwrap();
    // SAFETY: the tests that set it hold CACHE.
    unsafe { std::env::set_var("LILYFRAME_CACHE", folder.join("cache")) };
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    for (id, face) in [("t", "lily icons"), ("u", "plain")] {
        let span = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect("the span");
        let text = page.tree.nodes.iter().find(|n| n.parent == Some(span) && n.text.is_some()).expect("its text");
        assert_eq!(text.text_style.face.as_deref(), Some(face), "{id}");
        let file = face_file(face).expect("a face file");
        assert!(file.to_ascii_lowercase().starts_with(&folder.join("cache").join("fonts").to_string_lossy().to_ascii_lowercase()), "{file}");
        assert!(file.ends_with(".ttf"), "{file}");
        assert_eq!(std::fs::read(&file).unwrap().len() as u64, lilyframe_compiler::woff::sfnt_length(&woff).unwrap());
        assert_eq!(text_width(face, 16.0, "Wide"), text_width("arial", 16.0, "Wide"));
    }
    unsafe { std::env::remove_var("LILYFRAME_CACHE") };
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_woff2_source_measures_as_its_truetype_file() {
    let katex = r"C:\Users\Alexandre\RiderProjects\VsCompiled\node_modules\katex\dist\fonts";
    let (Ok(woff2), Ok(ttf)) = (std::fs::read(format!(r"{katex}\KaTeX_Main-Regular.woff2")), std::fs::read(format!(r"{katex}\KaTeX_Main-Regular.ttf"))) else {
        return;
    };
    let _cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let folder = std::env::temp_dir().join(format!("lilyframe-site-woff2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("fonts")).unwrap();
    std::fs::write(folder.join("fonts").join("main.woff2"), &woff2).unwrap();
    std::fs::write(folder.join("fonts").join("main.ttf"), &ttf).unwrap();
    std::fs::write(
        folder.join("index.html"),
        "<!DOCTYPE html><html><head><style>\n\
         @font-face { font-family: KaTeX_Main; src: url(fonts/main.woff2) format('woff2'), url(fonts/missing.woff) format('woff'); }\n\
         @font-face { font-family: KaTeX_TTF; src: url(fonts/main.ttf) format('truetype'); }\n\
         .w { font-family: KaTeX_Main; font-size: 16px; } .t { font-family: KaTeX_TTF; font-size: 16px; }\n\
         </style></head><body><span class=\"w\" id=\"w\">Integral of x</span><span class=\"t\" id=\"t\">Integral of x</span></body></html>",
    )
    .unwrap();
    // SAFETY: the tests that set it hold CACHE.
    unsafe { std::env::set_var("LILYFRAME_CACHE", folder.join("cache")) };
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    for (id, face) in [("w", "katex_main"), ("t", "katex_ttf")] {
        let span = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect("the span");
        let text = page.tree.nodes.iter().find(|n| n.parent == Some(span) && n.text.is_some()).expect("its text");
        assert_eq!(text.text_style.face.as_deref(), Some(face), "{id}");
    }
    let file = face_file("katex_main").expect("the WOFF 2.0's sfnt");
    assert!(file.ends_with(&lilyframe_compiler::woff::cache_name(&woff2)), "{file}");
    assert_eq!(std::fs::read(&file).unwrap(), lilyframe_compiler::woff2::to_sfnt(&woff2).unwrap());
    for text in ["Integral of x", "AVAWAY fi", "0123456789"] {
        assert_eq!(text_width("katex_main", 16.0, text), text_width("katex_ttf", 16.0, text), "{text}");
    }
    unsafe { std::env::remove_var("LILYFRAME_CACHE") };
    let _ = std::fs::remove_dir_all(&folder);
}

/// Held by the tests that set LILYFRAME_CACHE (the process's environment).
static CACHE: std::sync::Mutex<()> = std::sync::Mutex::new(());
