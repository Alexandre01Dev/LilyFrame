//! A page from the web's @font-face fonts are asked of the authority on its addresses at the same time (an Electron
//! app's main process, which fetches them), each face's first source before any is read (`resolve_ahead`), each answer
//! then taken as the face is read (`scheme_file`). Before, each font was asked only when it was read, the next one
//! after its answer: Claude's sign-in page read its 38 fonts one at a time, its window white meanwhile. A file of the
//! site's own disk is never asked ahead.
use std::sync::Mutex;

use lilyframe_compiler::site::{compile_site, desktop_options, full_path, set_scheme_files, set_scheme_files_ahead, set_scheme_site};

/// What the authority was asked, in order: `ahead <address>` and `file <address>`.
static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn files(address: &str) -> Option<String> {
    ASKED.lock().unwrap().push(format!("file {address}"));
    None
}

fn ahead(address: &str) {
    ASKED.lock().unwrap().push(format!("ahead {address}"));
}

#[test]
fn a_page_from_the_webs_fonts_are_asked_at_once() {
    set_scheme_files(files);
    set_scheme_files_ahead(ahead);
    let folder = std::env::temp_dir().join(format!("lilyframe-fonts-ahead-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let site = folder.join("https").join("app.test");
    std::fs::create_dir_all(site.join("media")).unwrap();
    std::fs::write(site.join("media").join("own.ttf"), b"not a font").unwrap();
    std::fs::write(
        site.join("index.html"),
        "<!DOCTYPE html><html><head><style>\n\
         @font-face { font-family: A; src: url(/fonts/a.woff2) format('woff2'), url(/fonts/a.woff) format('woff'); }\n\
         @font-face { font-family: B; src: url('fonts/b.woff2?v=2') format('woff2'); }\n\
         @font-face { font-family: C; src: url(https://cdn.test/c.woff2) format('woff2'); }\n\
         @font-face { font-family: Own; src: url(file:///nowhere/own.ttf), url(media/own.ttf); }\n\
         .a { font-family: A } .b { font-family: B } .c { font-family: C } .o { font-family: Own }\n\
         </style></head><body><p class=a>a</p><p class=b>b</p><p class=c>c</p><p class=o>o</p></body></html>",
    )
    .unwrap();
    let root = full_path(&site.to_string_lossy());
    set_scheme_site(&root, "https://app.test");
    compile_site(&site.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let asked = ASKED.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(&folder);
    let first_read = asked.iter().position(|a| a.starts_with("file ")).expect("the fonts were read");
    let mut early: Vec<&str> = asked[..first_read].iter().map(String::as_str).collect();
    early.sort();
    assert_eq!(
        early,
        ["ahead https://app.test/fonts/a.woff2", "ahead https://app.test/fonts/b.woff2?v=2", "ahead https://cdn.test/c.woff2"],
        "each face's first source of the web asked before any font is read, none of the site's own disk: {asked:?}"
    );
    for font in ["https://app.test/fonts/a.woff2", "https://app.test/fonts/b.woff2?v=2", "https://cdn.test/c.woff2"] {
        assert!(asked.contains(&format!("file {font}")), "{font} read as its face is: {asked:?}");
    }
}
