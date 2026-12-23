//! Where a page's fonts are decoded, by what the answer to each says of storing it (`keep`): the cache every page shares,
//! or the page's own folder, and never the cache for a private page (a process of its own: it is a page of the web's).

use lilyframe_compiler::{held, keep, site, woff};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = std::fs::read_dir(folder).map_or_else(|_| Vec::new(), |d| d.flatten().map(|e| e.path()).collect());
    all.sort();
    all
}

#[test]
fn a_font_that_may_not_be_kept_is_decoded_in_its_pages_folder() {
    let base = std::env::temp_dir().join(format!("lilyframe-fonts-kept-{}", std::process::id()));
    let (caches, page) = (base.join("caches"), base.join("page"));
    std::fs::create_dir_all(&page).unwrap();
    // SAFETY: this process's only test, before anything reads it.
    unsafe { std::env::set_var("LILYFRAME_CACHE", &caches) };
    let shared = PathBuf::from(woff::cache_folder().unwrap());
    let own = page.join(".fonts");
    // (A TrueType font's head and some bytes of its own: written as it is.)
    let font = |n: u8| [&[0, 1, 0, 0][..], &[n; 60]].concat();
    let web = |name: &str, n: u8, keeps: Option<bool>| {
        let file = page.join(name).to_string_lossy().into_owned();
        held::hold(&file, Arc::new(font(n)), std::time::SystemTime::now());
        if let Some(keeps) = keeps {
            keep::answered(&format!("https://fonts.test/{name}#x"), &file, keeps);
        }
        file
    };
    let decoded = |file: Option<String>| {
        let file = PathBuf::from(file.expect("a font"));
        assert!(file.is_file());
        file.parent().unwrap().to_path_buf()
    };
    // A page of the disk: a font of its own bytes in the cache, as before.
    let bytes = |root: &str, n: u8| woff::font_in(&font(n), keep::font_folder(root, None).unwrap());
    assert_eq!(decoded(bytes("", 1)), shared);
    // One of the web: each by its answer, and by none when nothing was said.
    site::web_page();
    let folder = Some(page.to_string_lossy().into_owned());
    keep::set_page("site", keep::Page { private: false, folder: folder.clone() });
    assert_eq!(decoded(woff::font_file("site", &web("kept.ttf", 2, Some(true)))), shared);
    assert_eq!(keep::said("https://fonts.test/kept.ttf"), Some(true));
    assert_eq!(decoded(woff::font_file("site", &web("secret.ttf", 3, Some(false)))), own);
    assert_eq!(decoded(woff::font_file("site", &web("unsaid.ttf", 4, None))), own);
    assert_eq!(decoded(bytes("site", 5)), own, "its document's or its sheet's own bytes");
    // What is made of a font is beside it; of the machine's, in the cache.
    let made = |file: &Path| PathBuf::from(keep::instance_folder(&file.to_string_lossy()).unwrap());
    assert_eq!((made(&own.join("a.ttf")), made(&shared.join("a.ttf")), made(Path::new("/Library/Fonts/a.ttf"))), (own.clone(), shared.clone(), shared.clone()));
    // A private page, beside the other: nothing in the cache, whatever was said.
    keep::set_page("private", keep::Page { private: true, folder });
    let before = files(&shared);
    assert_eq!(before.len(), 2);
    let later = web("later.ttf", 6, Some(true));
    assert_eq!(decoded(woff::font_file("private", &later)), own);
    assert_eq!(decoded(bytes("private", 1)), own, "one that is in the cache already is not read there");
    assert_eq!(made(Path::new("/Library/Fonts/a.ttf")), own);
    assert_eq!(files(&shared), before);
    assert_eq!(decoded(woff::font_file("site", &later)), shared, "the other page keeps its own");
    std::fs::remove_dir_all(&base).unwrap();
}
