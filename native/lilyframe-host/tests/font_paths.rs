//! The audit of lily/cambria-collection (2026-11-26), B4 (medium, older than that branch): a bundle's font files were
//! refused only when they began with `//` (after `\` became `/`). `\??\C:\Windows\win.ini` was read by `std::fs::read`,
//! and `\??\UNC\server\share\x.ttf` from a bundle reached a share, which N1 of the video's counter-check meant to
//! prevent. A font file is now an absolute path on a local disk, closed by default (`files::local_font_file`), and the
//! bundle's faces go through it before the document reads any (`open_bundle`). B2: a name a page gives is said on stderr
//! with its control characters escaped (`files::printable`).

use lilyframe_host::files::{local_font_file, printable};

#[test]
fn a_font_file_is_an_absolute_path_on_a_local_disk() {
    if cfg!(windows) {
        for ok in [r"C:\Windows\Fonts\times.ttf", "C:/Windows/Fonts/times.ttf", r"c:\Windows\Fonts\cambria.ttc#0", r"C:\Windows\Fonts\cambria.ttc#1", r"C:\a b\x.ttf"] {
            assert!(local_font_file(ok), "{ok}");
        }
    } else {
        for ok in ["/System/Library/Fonts/Helvetica.ttc#0", "/usr/share/fonts/x.ttf"] {
            assert!(local_font_file(ok), "{ok}");
        }
    }
    let refused = [
        // Shares.
        r"\\server\share\x.ttf",
        "//server/share/x.ttf",
        r"\/server\share\x.ttf",
        r"/\server\share\x.ttf",
        // The NT and device prefixes, in every spelling.
        r"\??\C:\Windows\win.ini",
        r"\??\UNC\server\share\x.ttf",
        r"\??/UNC/server/share/x.ttf",
        r"\\?\C:\Windows\Fonts\times.ttf",
        r"\\?\UNC\server\share\x.ttf",
        "//?/C:/Windows/Fonts/times.ttf",
        r"\\.\C:\Windows\Fonts\times.ttf",
        r"\\.\pipe\x",
        "//./C:/x.ttf",
        r"\Device\HarddiskVolume1\x.ttf",
        r"\GLOBAL??\C:\x.ttf",
        // Relative, drive-relative, without a drive, an alternate stream, `..`, NUL, nothing.
        r"fonts\x.ttf",
        "x.ttf",
        r"C:x.ttf",
        r"\Windows\Fonts\times.ttf",
        r"C:\Windows\Fonts\times.ttf:stream",
        r"C:\Windows\Fonts\times.ttf:stream#0",
        r"C:\Windows\..\Windows\Fonts\times.ttf",
        "C:\\Windows\\Fonts\\ti\0mes.ttf",
        "",
        "#0",
        "C:",
        "1:\\x.ttf",
    ];
    for name in refused {
        assert!(!local_font_file(name), "{name:?}");
    }
    // The NT prefix in `/`: elsewhere a folder like any other.
    assert_eq!(local_font_file("/??/C:/Windows/win.ini"), !cfg!(windows));
    // A drive letter that is no local disk: none of them, whichever letters this machine has.
    #[cfg(windows)]
    {
        let none = (b'A'..=b'Z').map(char::from).find(|d| !std::path::Path::new(&format!("{d}:\\")).exists());
        if let Some(d) = none {
            assert!(!local_font_file(&format!(r"{d}:\x.ttf")), "{d}: is no drive here");
        }
    }
}

#[test]
fn a_bundles_font_off_this_disk_is_never_read() {
    // A page compiled for real, its bundle's faces then named by a hostile writer: each refused one is taken as the
    // page's default font (times.ttf), none is read.
    let dir = std::env::temp_dir().join(format!("lilyframe-host-font-paths-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><p style=\"font-family:Georgia\">x</p><p style=\"font-family:Cambria\">y</p>").unwrap();
    let Ok(mut opened) = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 300.0, 200.0, None) else {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    };
    let mut bundle = opened.live.as_mut().unwrap().compile().unwrap();
    let hostile = [r"\??\C:\Windows\win.ini", r"\??\UNC\192.0.2.1\share\x.ttf", r"\\?\UNC\192.0.2.1\share\x.ttf", r"\\192.0.2.1\share\x.ttf", r"Z:\nowhere.ttf"];
    let named: Vec<String> = bundle.faces.iter().filter(|f| !f.0.is_empty()).map(|f| f.0.clone()).collect();
    assert!(!named.is_empty(), "{:?}", bundle.faces);
    for (k, face) in bundle.faces.iter_mut().filter(|f| !f.0.is_empty()).enumerate() {
        face.1 = hostile[k % hostile.len()].to_string();
    }
    let started = std::time::Instant::now();
    let opened = lilyframe_host::open_bundle(bundle, None).expect("the bundle opens");
    for face in &named {
        let file = opened.view.doc.fonts.file_of(face);
        assert!(!hostile.contains(&file), "{face}: {file}");
    }
    // (Refused before any access: a share at TEST-NET-1 would take some 20 s to give up.)
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_name_said_on_stderr_forges_no_line_and_no_escape() {
    let said = printable("a.ttc#1\n\u{1b}[2Jfroglight: forged line\r\u{7}\u{0}");
    assert!(!said.chars().any(char::is_control), "{said:?}");
    assert!(said.contains("\\n") && said.contains("\\u{1b}") && said.contains("\\r"), "{said:?}");
    assert_eq!(printable(r"C:\Windows\Fonts\Cambria.ttc#0"), r"C:\Windows\Fonts\Cambria.ttc#0");
    assert_eq!(printable("Ünïcödé 中文"), "Ünïcödé 中文");
    // A long name: cut, never the whole of it.
    let long = "x".repeat(1 << 20);
    assert!(printable(&long).chars().count() <= 301);
}

/// H3 of the check of main after the merge of 26/11 (a mutant that survived: a network drive accepted): only a drive
/// letter of no root was tested. The system's drive types: a remote one (a network drive mapped to a letter) is a share.
#[test]
fn a_network_drive_is_no_local_disk() {
    use lilyframe_host::files::local_drive_type;
    for local in [2, 3, 5, 6] {
        assert!(local_drive_type(local), "type {local}");
    }
    for refused in [0, 1, 4, 7, u32::MAX] {
        assert!(!local_drive_type(refused), "type {refused}");
    }
}

/// F-1 of the check of main after the merge of 26/11: TrueType::load read a font file whole, without a bound. A real
/// font made longer than MAX_FONT_FILE (its tables untouched, zeros after them): not loaded, nothing of it read; the
/// same font at its own length is.
#[test]
fn a_font_file_past_256_mb_is_not_read() {
    use lilyframe_host::truetype::{MAX_FONT_FILE, TrueType};
    let font = std::path::Path::new("C:/Windows/Fonts/arial.ttf");
    if !font.exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-big-font-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("big.ttf");
    std::fs::copy(font, &copy).unwrap();
    let name = copy.to_string_lossy().into_owned();
    assert!(TrueType::load(&name).is_some(), "the font at its own length");
    // A sparse file: its 256 MB of zeros take no room on the disk (fsutil marks it; without it, not run).
    let sparse = std::process::Command::new("fsutil").args(["sparse", "setflag"]).arg(&copy).output().is_ok_and(|o| o.status.success());
    if !sparse {
        eprintln!("(the file could not be made sparse: not run)");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    // (Removed however the test ends.)
    struct Gone(std::path::PathBuf);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _gone = Gone(dir.clone());
    std::fs::OpenOptions::new().write(true).open(&copy).unwrap().set_len(MAX_FONT_FILE + 1).unwrap();
    assert!(TrueType::load(&name).is_none(), "a font file past 256 MB loaded");
    assert!(TrueType::load(&format!("{name}#0")).is_none());
}
