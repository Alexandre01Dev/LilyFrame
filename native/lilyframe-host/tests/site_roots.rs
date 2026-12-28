//! R1 and R2 of the host-live audit's check (2026-11-25), after H2 and V1 (`site_files.rs`).
//! R1: a root that is no site's folder confines nothing. `froglight page.lfb` named its bundle's folder `.`, which the
//! host's paths make the drive's root: an iframe of the bundle then read any file of the drive
//! (`open_frame(".", ".", None, Some("\Users\…\frame.html"))`). Now a site's root is an absolute folder below a drive
//! (`files::site_root`), and nothing is read under any other.
//! R2: an SVG image a bundle names by its address was read as written, an absolute path or a share's included (any
//! local SVG drawn; a connection to a server of the bundle's choosing). Now it is read inside the store's root only.

use std::collections::HashMap;
use std::path::Path;

use lilyframe_compiler::site::full_path;
use lilyframe_host::files::{inside_site, page_of_site, site_page, site_root, within_site};
use lilyframe_host::images::ImageStore;
use lilyframe_host::live::{LiveSite, read_site_file};

const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="77" height="33"><rect width="77" height="33" fill="red"/></svg>"#;

/// A folder with a site in it and a file beside the site.
fn folders(name: &str) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("lilyframe-host-roots-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (site, outside) = (base.join("site"), base.join("outside"));
    std::fs::create_dir_all(&site).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(site.join("frame.html"), "<!doctype html><title>INSIDE</title><p>in</p>").unwrap();
    std::fs::write(site.join("in.svg"), SVG).unwrap();
    std::fs::write(outside.join("frame.html"), "<!doctype html><title>OUTSIDE-PAGE</title><p>out</p>").unwrap();
    std::fs::write(outside.join("secret.svg"), SVG).unwrap();
    (base, site, outside)
}

fn plain(p: &Path) -> String {
    let s = p.to_string_lossy();
    s.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or_else(|| s.into_owned())
}

/// A path as the drive's root sees it: without its drive (`\Users\…`).
fn without_drive(p: &Path) -> String {
    let s = plain(p);
    if s.as_bytes().get(1) == Some(&b':') { s[2..].to_string() } else { s }
}

#[test]
fn a_sites_root_is_an_absolute_folder_below_a_drive() {
    for root in ["", " ", ".", "..", "./site", "site", "\\", "/", "\\site", "/site", "C:", "c:", "C:\\", "C:/", "C:\\.", "C:\\site\\..", "C:site", r"\\server\share", r"\\server\share\site", "//server/share", r"\\?\C:\site", r"\\.\C:\site", "C:\\si\0te"] {
        // Off Windows a folder below `/`, in the system's form or the compiler's, is one.
        let site = matches!(root, "/site" | "\\site") && !cfg!(windows);
        assert_eq!(site_root(root).as_deref(), site.then_some("\\site"), "{root:?}");
    }
    assert_eq!(site_root("C:\\site").as_deref(), Some("C:\\site"));
    assert_eq!(site_root("c:/site/sub/../pages/").as_deref().map(|s| s.trim_end_matches('\\').to_ascii_lowercase()), Some("c:\\site\\pages".to_string()));
    assert_eq!(site_root("D:\\a\\.\\b").as_deref(), Some("D:\\a\\b"));
}

#[test]
fn nothing_is_read_under_a_root_that_is_no_sites_folder() {
    let (base, site, outside) = folders("r1");
    // (Files as the host names them to `read_site_file`: the compiler's form.)
    let inside = full_path(&plain(&site.join("frame.html")));
    let out = full_path(&plain(&outside.join("frame.html")));
    // The site's own root: its file is read, the one beside it is not.
    assert!(read_site_file(&plain(&site), &inside).is_ok());
    assert!(read_site_file(&plain(&site), &out).is_err());
    // The roots the audit measured (the drive's root under one name or another): nothing, by any name of the file.
    for root in [".", "", "\\", "/", "C:", "C:\\", &plain(&site)[..2], &format!("{}\\", &plain(&site)[..2])] {
        for file in [out.clone(), without_drive(&outside.join("frame.html")), inside.clone(), without_drive(&site.join("frame.html"))] {
            assert!(read_site_file(root, &file).is_err(), "root {root:?}, file {file:?}");
            let frame = LiveSite::open_frame(root, root, None, Some(&file), "", false, 300.0, 200.0, None);
            assert!(!matches!(frame, Ok(Some(_))), "root {root:?}: an iframe's page read from {file:?}");
            assert!(LiveSite::open(root, &file, 300.0, 200.0).is_err(), "root {root:?}: a page opened from {file:?}");
        }
    }
    // A frame of the site still opens.
    assert!(matches!(LiveSite::open_frame(&plain(&site), &plain(&site), None, Some(&inside), "", false, 300.0, 200.0, None), Ok(Some(_))));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_bundles_svg_is_read_from_its_root_only() {
    let (base, site, outside) = folders("r2");
    let inside = plain(&site.join("in.svg"));
    let secret = plain(&outside.join("secret.svg"));
    // Without a root, no file at all; a data: URL carries its own text.
    let store = ImageStore::new(HashMap::new());
    assert!(!store.has(&inside) && !store.has(&secret));
    let data = format!("data:image/svg+xml,{}", SVG.replace('#', "%23").replace('"', "'"));
    assert!(store.has(&data));
    // With the site as its root: the site's file by its path or its file: URL, nothing outside by any name.
    let mut store = ImageStore::new(HashMap::new());
    store.set_root(Some(&plain(&site)));
    assert!(store.has(&inside));
    assert!(store.has(&format!("file:///{}", inside.replace('\\', "/"))));
    let drive = &secret[..2];
    let share = format!(r"\\127.0.0.1\{}$\{}", &drive[..1], &secret[3..]);
    let outside_names = [
        secret.clone(),
        secret.replace('\\', "/"),
        format!("file:///{}", secret.replace('\\', "/")),
        format!(r"\\?\{secret}"),
        format!("{}\\..\\outside\\secret.svg", plain(&site)),
        without_drive(&outside.join("secret.svg")),
        share.clone(),
        share.replace('\\', "/"),
        format!("file:{}", share.replace('\\', "/")),
        r"\\192.0.2.1\share\x.svg".to_string(),
        "//192.0.2.1/share/x.svg".to_string(),
    ];
    let started = std::time::Instant::now();
    for name in &outside_names {
        assert!(!store.has(name), "{name}");
    }
    // (A share is refused before the disk or the network is touched: TEST-NET-1 would take 21 s to give up.)
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    // A root that is no site's folder is none: nothing read under it.
    for root in [".", "", "\\", "C:\\", &plain(&site)[..2]] {
        let mut store = ImageStore::new(HashMap::new());
        store.set_root(Some(root));
        assert!(!store.has(&inside) && !store.has(&secret) && !store.has(&without_drive(&site.join("in.svg"))), "root {root:?}");
    }
    // A junction of the site leading out of it (made without privileges): not through it.
    #[cfg(windows)]
    {
        let link = site.join("link");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &plain(&link), &plain(&outside)]).output().is_ok_and(|o| o.status.success());
        if made {
            assert!(std::fs::read(link.join("secret.svg")).is_ok(), "the junction leads out");
            assert!(!store.has(&plain(&link.join("secret.svg"))));
            std::fs::remove_dir(&link).unwrap();
        } else {
            eprintln!("(no junction made: that case not run)");
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The file of an image is given to copy or to save by the rule its pixels are read by: an address of the page's own choosing
/// names no other file of the disk.
#[test]
fn an_images_file_is_read_as_it_is_drawn() {
    let (base, site, outside) = folders("r3");
    std::fs::write(site.join("in.png"), b"\x89PNG in").unwrap();
    std::fs::write(outside.join("secret.png"), b"\x89PNG out").unwrap();
    let address = |folder: &Path, name: &str| plain(&folder.join(name));
    let of = |store: &ImageStore, address: &str| store.file_of(address).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    // (A bundle's page, whose pictures are its writer's.)
    assert_eq!(of(&ImageStore::new(HashMap::new()), &address(&site, "in.png")), None);
    let mut store = ImageStore::new(HashMap::new());
    store.set_root(Some(&plain(&site)));
    store.set_site(Some(plain(&site)));
    assert_eq!(of(&store, &full_path(&address(&site, "in.png"))).as_deref(), Some("\u{FFFD}PNG in"));
    assert_eq!(of(&store, &address(&site, "in.svg")).as_deref(), Some(SVG));
    assert_eq!(of(&store, "data:image/png;base64,aGVsbG8=").as_deref(), Some("hello"));
    for name in ["secret.png", "secret.svg"] {
        let secret = address(&outside, name);
        let climbs = format!("{}/../outside/{name}", plain(&site));
        for address in [&secret, &full_path(&secret), &format!("file://{secret}"), &format!("file:///{secret}"), &climbs, &without_drive(&outside.join(name))] {
            assert_eq!(of(&store, address), None, "{address}");
        }
    }
    for address in ["", "/etc/hosts", "file:///etc/hosts", "//server/share/a.png", "https://a.test/a.png"] {
        assert_eq!(of(&store, address), None, "{address}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// N1 of the check of 9de4820: `within_site`, `site_page`, `page_of_site` and the compiler's `site::resolve` still took
/// `.`, an empty root or `\` for a site (the drive's root to their paths): a file anywhere on the drive was "of the
/// site". They ask `site_root` first now, as `read_site_file` and the image store do.
#[cfg(windows)]
#[test]
fn every_site_function_refuses_a_root_that_is_no_sites_folder() {
    use lilyframe_compiler::site::resolve;
    let (base, site, _) = folders("n1");
    let inside = plain(&site.join("frame.html"));
    let url = format!("file:///{}", inside.replace('\\', "/"));
    // The site's own root: its file, by every function.
    let root = plain(&site);
    assert_eq!(within_site(&root, &inside).as_deref(), Some(inside.as_str()));
    assert!(within_site(&root, &url).is_some() && inside_site(&root, &inside).is_some());
    assert_eq!(site_page(&root, &url).as_deref(), Some("frame.html"));
    assert!(page_of_site(&root, "frame.html"));
    assert_eq!(resolve(&root, &root, "frame.html").as_deref(), Some(inside.as_str()));
    assert_eq!(resolve(&root, &root, "/frame.html").as_deref(), Some(inside.as_str()));
    // The roots that are none: nothing, by any name of the file, the names that reached it from the drive's root too.
    let drive = &root[..2];
    let from_drive = without_drive(&site.join("frame.html"));
    let roots = [".".to_string(), String::new(), " ".into(), "\\".into(), "/".into(), "..".into(), "site".into(), drive.to_string(), format!("{drive}\\"), format!("{drive}/"), without_drive(&site)];
    for root in &roots {
        for file in [inside.clone(), url.clone(), from_drive.clone(), "frame.html".to_string()] {
            assert_eq!(within_site(root, &file), None, "within_site, root {root:?}, {file:?}");
            assert_eq!(inside_site(root, &file), None, "inside_site, root {root:?}, {file:?}");
            assert_eq!(site_page(root, &file), None, "site_page, root {root:?}, {file:?}");
            assert_eq!(resolve(root, root, &file), None, "resolve, root {root:?}, {file:?}");
            assert_eq!(resolve(root, &plain(&site), &file), None, "resolve from the page's folder, root {root:?}, {file:?}");
        }
        // (A page named from the drive's root, as `C:\` took it: `Users/…/site/frame.html`.)
        for page in ["frame.html".to_string(), from_drive.trim_start_matches('\\').replace('\\', "/")] {
            assert!(!page_of_site(root, &page), "page_of_site, root {root:?}, {page:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}
