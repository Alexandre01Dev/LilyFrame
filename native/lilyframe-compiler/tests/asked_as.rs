//! What each file a page names is asked for as (`site::asking`): by what asks for it, whatever its address ends with. It was by
//! the ending: a sheet at `/css?family=…` was asked for as nothing in particular, a script at `/collect.png` as a picture. What a
//! real server hears of it is unbound-electron's test/fixtures/request-kinds, beside Chromium 152.

use std::collections::BTreeSet;
use std::sync::Mutex;

use lilyframe_compiler::compiler::compile_dom;
use lilyframe_compiler::html;
use lilyframe_compiler::site::{asked_as, desktop_options, full_path, image_asked, set_scheme_files, set_scheme_files_ahead, set_scheme_site, site_options};

/// Each file asked for, by its name, and as what.
static ASKED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn ask(address: &str) {
    let name = image_asked(address).1.trim_start_matches("module\n").rsplit('/').next().unwrap();
    let what = if address.starts_with("image") { "image" } else { asked_as().map_or("nothing said", |what| what.word()) };
    ASKED.lock().unwrap().insert(format!("{name}: {what}"));
}

fn site() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("lilyframe-asked-as-{}", std::process::id())).join("https").join("app.test")
}

/// The site's files (its sheets), none for the others.
fn file(address: &str) -> Option<String> {
    ask(address);
    let file = site().join(address.rsplit('/').next().unwrap());
    file.is_file().then(|| file.to_string_lossy().into_owned())
}

#[test]
fn a_file_is_asked_for_as_what_asks_for_it() {
    std::fs::create_dir_all(site()).unwrap();
    set_scheme_files(file);
    set_scheme_files_ahead(ask);
    let root = full_path(&site().to_string_lossy());
    set_scheme_site(&root, "https://app.test");
    // (An ending of its own, another kind's, none.)
    for (style, script, font, film) in [(".css", ".js", ".woff2", ".mp4"), (".png", ".png", ".js", ".js"), ("", "", "", "")] {
        std::fs::write(site().join(format!("sheet{style}")), format!("@import '/imported{style}'; @font-face {{ font-family: f; src: url(/font{font}) }} p {{ font-family: f; background: url(/background{script}) }}")).unwrap();
        ASKED.lock().unwrap().clear();
        let page = format!(
            "<!doctype html><link rel=stylesheet href=/sheet{style}><style>@import '/other{style}';</style><link rel=preload as=font href=/early{font}>\
             <script src=/script{script}></script><script type=module src=/module{script}></script><p>x</p><img src=/picture{script}><video src=/film{film}></video><audio controls src=/sound{film}></audio>"
        );
        let (mut options, _) = site_options(&root, "index.html", desktop_options(800.0, 600.0));
        options.scripting = true;
        drop(compile_dom(html::parse_with(&page, false, true), options));
        let mut expected: Vec<String> = [
            ("sheet", style, "style"), ("imported", style, "style"), ("other", style, "style"), ("font", font, "font"), ("early", font, "font"), ("script", script, "script"),
            ("module", script, "script"), ("background", script, "image"), ("picture", script, "image"), ("film", film, "video"), ("sound", film, "audio"),
        ]
        .iter()
        .map(|(name, end, what)| format!("{name}{end}: {what}"))
        .collect();
        expected.sort();
        assert_eq!(ASKED.lock().unwrap().iter().cloned().collect::<Vec<_>>(), expected, "{style:?}");
        std::fs::remove_file(site().join(format!("sheet{style}"))).unwrap();
    }
}
