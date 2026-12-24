//! A script that a `<template>` holds is asked of the authority on the page's addresses only once a script puts it in the
//! page, as in Chromium: the server counted `/in_page/script.js` asked for by a page that never used it. The texts read
//! from this disk are all kept, a bundle having no other copy of them.
use std::sync::Mutex;

use lilyframe_compiler::site::{full_path, set_scheme_files, set_scheme_files_ahead, set_scheme_site};
use lilyframe_host::live::LiveSite;

/// The addresses the authority was asked for, at once or ahead.
static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn files(address: &str) -> Option<String> {
    ASKED.lock().unwrap().push(address.to_owned());
    None
}

fn ahead(address: &str) {
    ASKED.lock().unwrap().push(address.to_owned());
}

#[test]
fn a_templates_script_is_not_asked_for() {
    let folder = std::env::temp_dir().join(format!("lilyframe-template-scripts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let site = folder.join("http").join("app.test");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(
        site.join("index.html"),
        "<!DOCTYPE html><html><body><template><script src=in.js></script><template><script src=in-two.js></script></template></template>\
         <p>a</p><script src=page.js></script></body></html>",
    )
    .unwrap();
    for name in ["in.js", "in-two.js", "page.js"] {
        std::fs::write(site.join(name), format!("// {name}")).unwrap();
    }
    let root = full_path(&site.to_string_lossy());
    let sources = || {
        let mut live = LiveSite::open(&root, "index.html", 400.0, 300.0).unwrap();
        let mut names: Vec<String> = live.compile().unwrap().dom.unwrap().sources.into_keys().collect();
        names.sort_unstable();
        names
    };
    let of_the_disk = sources();
    set_scheme_files(files);
    set_scheme_files_ahead(ahead);
    set_scheme_site(&root, "http://app.test");
    let of_an_authority = sources();
    let mut asked = ASKED.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(&folder);
    asked.sort_unstable();
    asked.dedup();
    assert_eq!(of_the_disk, ["in-two.js", "in.js", "page.js"]);
    assert_eq!(asked, ["http://app.test/page.js"], "the page's own script, and no template's");
    assert!(!of_an_authority.iter().any(|name| name.starts_with("in")), "{of_an_authority:?}");
}
