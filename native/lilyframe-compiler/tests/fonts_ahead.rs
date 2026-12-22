//! A page's @font-face fonts are looked for when a text is set in them, as a browser loads them: one no text uses is
//! never asked for. Those a page from the web draws with are asked of the authority on its addresses (an Electron app's
//! main process, which fetches them) at the same time: the ones it preloads with its other files, and with the first a
//! text needs, the other weights of its family a page writes in (`resolve_ahead`). Before, every font was fetched and
//! decoded before the page was laid out: Discord's sign-in page waited for its 48, four of which it draws with. A file
//! of the site's own disk is never asked ahead.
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
fn a_page_from_the_web_asks_for_the_fonts_it_draws_with() {
    set_scheme_files(files);
    set_scheme_files_ahead(ahead);
    let folder = std::env::temp_dir().join(format!("lilyframe-fonts-ahead-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let site = folder.join("https").join("app.test");
    std::fs::create_dir_all(site.join("media")).unwrap();
    std::fs::write(site.join("media").join("own.ttf"), b"not a font").unwrap();
    std::fs::write(
        site.join("index.html"),
        "<!DOCTYPE html><html><head><link rel=preload as=font href=/fonts/first.woff2><style>\n\
         @font-face { font-family: A; font-weight: 400; src: url(/fonts/a4.woff2) format('woff2'), url(/fonts/a4.woff) format('woff'); }\n\
         @font-face { font-family: A; font-weight: 700; src: url('fonts/a7.woff2?v=2') format('woff2'); }\n\
         @font-face { font-family: A; font-weight: 900; src: url(/fonts/a9.woff2) format('woff2'); }\n\
         @font-face { font-family: A; font-weight: 400; font-style: italic; src: url(/fonts/ai.woff2) format('woff2'); }\n\
         @font-face { font-family: B; src: url(https://cdn.test/b.woff2) format('woff2'); }\n\
         @font-face { font-family: C; src: url(https://cdn.test/c.woff2) format('woff2'); }\n\
         @font-face { font-family: Own; src: url(file:///nowhere/own.ttf), url(media/own.ttf); }\n\
         .a { font-family: A } .b { font-family: B } .c { font-family: C } .o { font-family: Own }\n\
         </style></head><body><p class=a>a</p><p class=c>c</p><p class=o>o</p></body></html>",
    )
    .unwrap();
    let root = full_path(&site.to_string_lossy());
    set_scheme_site(&root, "https://app.test");
    compile_site(&site.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let asked = ASKED.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(
        asked,
        [
            "ahead https://app.test/fonts/first.woff2",
            "ahead https://app.test/fonts/a4.woff2",
            "ahead https://app.test/fonts/a7.woff2?v=2",
            "file https://app.test/fonts/a4.woff2",
            "file https://app.test/fonts/a4.woff",
            "file https://cdn.test/c.woff2",
            // (Its own copy of a file is asked for as it is read, never ahead.)
            "file https://app.test/media/own.ttf",
        ],
        "the fonts the texts are set in, each asked once"
    );
}
