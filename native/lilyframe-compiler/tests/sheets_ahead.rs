//! The style sheets a page from the web links and the scripts it runs are asked of the authority on its addresses at the
//! same time (`files_ahead`), each answer then taken in turn, as a browser's preload scanner does. Before, each sheet
//! was asked after the answer to the one before it: Discord's 275 took 28 s of a white window. Sheets first; not an
//! alternate one, not a script no browser of modules runs, not data, not a template's; nothing twice.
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
fn a_page_from_the_webs_sheets_and_scripts_are_asked_at_once() {
    set_scheme_files(files);
    set_scheme_files_ahead(ahead);
    let folder = std::env::temp_dir().join(format!("lilyframe-sheets-ahead-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let site = folder.join("https").join("app.test");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(
        site.join("index.html"),
        "<!DOCTYPE html><html><head><script src=/first.js></script><link rel=stylesheet href=/a.css?v=1>\
         <link rel='alternate stylesheet' href=/other.css><link rel=icon href=/i.png>\
         <link rel='Stylesheet' href=https://cdn.test/b.css><link rel=stylesheet href=c.css>\
         <script nomodule src=/old.js></script><script type=text/template src=/no.js></script></head>\
         <body><template><link rel=stylesheet href=/in.css><style>@import '/in2.css'</style><script src=/in.js></script></template>\
         <p>a</p><script defer src=https://cdn.test/d.js></script><script type=module src=m.js></script></body></html>",
    )
    .unwrap();
    let root = full_path(&site.to_string_lossy());
    set_scheme_site(&root, "https://app.test");
    let mut options = desktop_options(800.0, 600.0);
    options.scripting = true;
    compile_site(&site.to_string_lossy(), "index.html", options).unwrap();
    let asked = ASKED.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(&folder);
    let first_read = asked.iter().position(|a| a.starts_with("file ")).expect("the sheets were read");
    assert_eq!(
        asked[..first_read],
        [
            "ahead https://app.test/a.css?v=1",
            "ahead https://cdn.test/b.css",
            "ahead https://app.test/c.css",
            "ahead https://app.test/first.js",
            "ahead https://cdn.test/d.js",
            "ahead module\nhttps://app.test/m.js"
        ],
        "all of them asked, the sheets first, before any sheet is read: {asked:?}"
    );
    for sheet in ["https://app.test/a.css?v=1", "https://cdn.test/b.css", "https://app.test/c.css"] {
        assert!(asked.contains(&format!("file {sheet}")), "{sheet} read: {asked:?}");
    }
    assert!(!asked.iter().any(|a| a.contains("other.css") || a.contains("old.js") || a.contains("no.js") || a.contains("/in")), "{asked:?}");
}
