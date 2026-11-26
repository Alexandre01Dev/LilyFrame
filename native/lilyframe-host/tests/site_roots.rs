//! R1 and R2 of the host-live audit's check (2026-11-25), after H2 and V1 (`site_files.rs`).
//! R1: a root that is no site's folder confines nothing. `froglight page.lfb` named its bundle's folder `.`, which the
//! host's paths make the drive's root: an iframe of the bundle then read any file of the drive
//! (`open_frame(".", ".", None, Some("\Users\…\frame.html"))`). Now a site's root is an absolute folder below a drive
//! (`files::site_root`), and nothing is read under any other.
//! R2: an SVG image a bundle names by its address was read as written, an absolute path or a share's included (any
//! local SVG drawn; a connection to a server of the bundle's choosing). Now it is read inside the store's root only.

use std::collections::HashMap;
use std::path::Path;

use lilyframe_host::files::site_root;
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
        if cfg!(windows) || !root.starts_with('/') || root == "/" || root.starts_with("//") {
            assert_eq!(site_root(root), None, "{root:?}");
        }
    }
    assert_eq!(site_root("C:\\site").as_deref(), Some("C:\\site"));
    assert_eq!(site_root("c:/site/sub/../pages/").as_deref().map(|s| s.trim_end_matches('\\').to_ascii_lowercase()), Some("c:\\site\\pages".to_string()));
    assert_eq!(site_root("D:\\a\\.\\b").as_deref(), Some("D:\\a\\b"));
}

#[test]
fn nothing_is_read_under_a_root_that_is_no_sites_folder() {
    let (base, site, outside) = folders("r1");
    let inside = plain(&site.join("frame.html"));
    let out = plain(&outside.join("frame.html"));
    // The site's own root: its file is read, the one beside it is not.
    assert!(read_site_file(&plain(&site), &inside).is_ok());
    assert!(read_site_file(&plain(&site), &out).is_err());
    // The roots the audit measured (the drive's root under one name or another): nothing, by any name of the file.
    for root in [".", "", "\\", "/", "C:", "C:\\", &plain(&site)[..2], &format!("{}\\", &plain(&site)[..2])] {
        for file in [out.clone(), without_drive(&outside.join("frame.html")), inside.clone(), without_drive(&site.join("frame.html"))] {
            assert!(read_site_file(root, &file).is_err(), "root {root:?}, file {file:?}");
            let frame = LiveSite::open_frame(root, root, None, Some(&file), false, 300.0, 200.0, None);
            assert!(!matches!(frame, Ok(Some(_))), "root {root:?}: an iframe's page read from {file:?}");
            assert!(LiveSite::open(root, &file, 300.0, 200.0).is_err(), "root {root:?}: a page opened from {file:?}");
        }
    }
    // A frame of the site still opens.
    assert!(matches!(LiveSite::open_frame(&plain(&site), &plain(&site), None, Some(&inside), false, 300.0, 200.0, None), Ok(Some(_))));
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
