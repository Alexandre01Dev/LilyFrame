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

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digit = |n: u32| DIGITS[n as usize & 63] as char;
    assert_eq!(bytes.len() % 3, 0, "no padding here");
    bytes.chunks(3).flat_map(|c| { let n = u32::from_be_bytes([0, c[0], c[1], c[2]]); [digit(n >> 18), digit(n >> 12), digit(n >> 6), digit(n)] }).collect()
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
    let font = |n: u8| [&[0, 1, 0, 0][..], &[n; 62]].concat();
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
    let bytes = |root: &str, n: u8| woff::font_in(&font(n), &keep::font_place(root, None).unwrap());
    assert_eq!(decoded(bytes("", 1)), shared);
    // One of the web: each by its answer, and by none when nothing was said.
    site::web_page();
    let folder = Some(page.to_string_lossy().into_owned());
    let site = keep::site_named(&"5a".repeat(16));
    assert_eq!(site, Some([0x5a; 16]));
    keep::set_page("site", keep::Page { private: false, folder: folder.clone(), site });
    assert_eq!(decoded(woff::font_file("site", &web("kept.ttf", 2, Some(true)))), shared);
    assert_eq!(keep::said("https://fonts.test/kept.ttf"), Some(true));
    assert_eq!(decoded(woff::font_file("site", &web("secret.ttf", 3, Some(false)))), own);
    assert_eq!(decoded(woff::font_file("site", &web("unsaid.ttf", 4, None))), own);
    assert_eq!(decoded(bytes("site", 5)), own, "its document's or its sheet's own bytes");
    // A data: font as the file that holds it: a sheet that may be kept, one that may not, one nothing is said of.
    let data = |n: u8| format!("data:font/ttf;base64,{}", base64(&font(n)));
    let sheet = |file: &str, n: u8| format!("/* {file} */ .a {{ color: red }} @Font-Face {{ font-family: F; src: url(a.eot), url(\"{}\") format('truetype') }}", data(n));
    let on_disk = |name: &str, text: String, keeps: Option<bool>| {
        let file = page.join(name).to_string_lossy().into_owned();
        std::fs::write(&file, text).unwrap();
        if let Some(keeps) = keeps {
            keep::answered(&format!("https://fonts.test/{name}"), &file, keeps);
        }
        file
    };
    let root = site::full_path(&page.to_string_lossy());
    keep::set_page(&root, keep::Page { private: false, folder: folder.clone(), site });
    let options = site::page_options(&root, &root, Default::default());
    for (name, n, keeps, place) in [("kept.css", 7, Some(true), &shared), ("secret.css", 8, Some(false), &own), ("unsaid.css", 9, None, &own)] {
        on_disk(name, sheet(name, n), keeps);
        assert!(options.load_stylesheet.as_ref().unwrap()(name).unwrap().contains("font-family: F"), "{name}");
        assert_eq!(&decoded(site::font_source(&root, &root, &data(n))), place, "{name}");
    }
    // (In a document's own rules too; one that a script writes is in no file.)
    keep::fonts_of(&on_disk("page.html", format!("<p>a@b</p><style>{}</style>", sheet("page", 10)), Some(true)), &format!("<style>{}</style>", sheet("page", 10)));
    assert_eq!(decoded(site::font_source(&root, &root, &data(10))), shared);
    assert_eq!(decoded(site::font_source(&root, &root, &data(11))), own);
    // What is made of a font is beside it; of the machine's, in the cache.
    let made = |file: &Path| PathBuf::from(keep::instance_place(&file.to_string_lossy()).unwrap().folder);
    assert_eq!((made(&own.join("a.ttf")), made(&shared.join("a.ttf")), made(Path::new("/Library/Fonts/a.ttf"))), (own.clone(), shared.clone(), shared.clone()));
    // Another site's page finds none of these there, and has its own; what is made of each is its site's too.
    let kept = web("kept.ttf", 2, Some(true));
    let name = |file: Option<String>| Path::new(&file.unwrap()).file_name().unwrap().to_string_lossy().into_owned();
    let first = name(woff::font_file("site", &kept));
    assert!(first.starts_with(&"5a".repeat(16)), "{first}");
    keep::set_page("other", keep::Page { private: false, folder: folder.clone(), site: Some([0x5b; 16]) });
    let second = name(woff::font_file("other", &kept));
    assert_eq!((&first[33..], &second[..33]), (&second[33..], format!("{}-", "5b".repeat(16)).as_str()));
    let of = |file: &str| keep::instance_place(&shared.join(file).to_string_lossy()).unwrap().site;
    assert_eq!((of(&second), of("0123456789abcdef-3-fit-1.ttf")), (second[..33].to_owned(), String::new()));
    // One whose site was not said has none of the cache.
    keep::set_page("unsaid", keep::Page { private: false, folder: folder.clone(), site: None });
    assert_eq!(decoded(woff::font_file("unsaid", &kept)), own);
    // A private page, beside the others: nothing in the cache, whatever was said.
    keep::set_page("private", keep::Page { private: true, folder: folder.clone(), site });
    let before = files(&shared);
    assert_eq!(before.len(), 5);
    let later = web("later.ttf", 6, Some(true));
    assert_eq!(decoded(woff::font_file("private", &later)), own);
    assert_eq!(decoded(bytes("private", 1)), own, "one that is in the cache already is not read there");
    assert_eq!(made(Path::new("/Library/Fonts/a.ttf")), own);
    assert_eq!(files(&shared), before);
    assert_eq!(decoded(woff::font_file("site", &later)), shared, "the other page keeps its own");
    std::fs::remove_dir_all(&base).unwrap();
}

/// An address asked twice, with the user's cookies and without (a script, then a module), is known by the answer that may
/// not be kept, whichever came last; each file by its own.
#[test]
fn an_address_with_two_answers_is_kept_only_when_both_may_be() {
    for (name, first, second) in [("a", false, true), ("b", true, false), ("c", true, true)] {
        let address = format!("https://twice.test/{name}.js");
        keep::answered(&address, &format!("/x/{name}-1.js"), first);
        keep::answered(&address, &format!("/x/{name}-2.js"), second);
        assert_eq!(keep::said(&address), Some(first && second), "{name}");
        assert_eq!((keep::said_of_file(&format!("/x/{name}-1.js")), keep::said_of_file(&format!("/x/{name}-2.js"))), (Some(first), Some(second)), "{name}");
    }
}
