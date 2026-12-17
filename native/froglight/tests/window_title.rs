//! The window of an app shows no other title than the app's, from the moment it is on screen: through the built
//! froglight, in a real window on Windows. The window is made with the title its page gives it (its `<title>`, else its
//! manifest's name; without a manifest the name it was started as) and shown once its first frame is in it, so neither
//! "FrogLight — <folder>" nor an empty window is ever seen. Needs the engine in FROG_ENGINE and a desktop; without the
//! engine it says so and passes.
#![cfg(windows)]

use std::ffi::c_void;
use std::process::{Command, Stdio};

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(each: unsafe extern "system" fn(*mut c_void, isize) -> i32, param: isize) -> i32;
    fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
    fn IsWindowVisible(window: *mut c_void) -> i32;
    fn GetWindowTextW(window: *mut c_void, text: *mut u16, max: i32) -> i32;
}

/// What `visible_titles` looks for and finds.
struct Seen {
    process: u32,
    titles: Vec<String>,
}

unsafe extern "system" fn each(window: *mut c_void, param: isize) -> i32 {
    // SAFETY: `param` is the `Seen` of the `visible_titles` call this runs in; the window is one EnumWindows gave.
    unsafe {
        let seen = &mut *(param as *mut Seen);
        let mut process = 0u32;
        GetWindowThreadProcessId(window, &mut process);
        if process == seen.process && IsWindowVisible(window) != 0 {
            let mut text = [0u16; 512];
            let n = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
            seen.titles.push(String::from_utf16_lossy(&text[..n]));
        }
    }
    1
}

/// The titles of the process's top-level windows that are on screen now.
fn visible_titles(process: u32) -> Vec<String> {
    let mut seen = Seen { process, titles: Vec::new() };
    // SAFETY: the callback gets `seen`, which outlives the call.
    unsafe { EnumWindows(each, &mut seen as *mut Seen as isize) };
    seen.titles
}

/// Every title a window of froglight's showed while it was on screen, in the order they were first seen, for a site
/// of these files opened as an app with these extra arguments; and what froglight wrote. None without the engine.
fn titles_shown(name: &str, files: &[(&str, &str)], extra: &[&str]) -> Option<(Vec<String>, String)> {
    let Some(engine) = std::env::var_os("FROG_ENGINE") else {
        eprintln!("FROG_ENGINE not set: froglight not run");
        return None;
    };
    let site = std::env::temp_dir().join(format!("froglight-window-title-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&site).unwrap();
    for (file, text) in files {
        std::fs::write(site.join(file), text).unwrap();
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_froglight"))
        .arg("--site")
        .arg(&site)
        .args(["--page", "index.html", "--size", "420x260", "--app", "--exit-after", "2"])
        .args(extra)
        // (The engine writes its window log where it runs: in the site's folder, removed below.)
        .current_dir(&site)
        .env("FROG_ENGINE", engine)
        .env("FROGLIGHT_TRACE_WINDOW", "1")
        // (No picture of an earlier start: the page itself is what the first frame shows.)
        .env("FROGLIGHT_STARTUP_SNAPSHOT", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut shown: Vec<String> = Vec::new();
    while child.try_wait().unwrap().is_none() {
        for title in visible_titles(child.id()) {
            if !shown.contains(&title) {
                shown.push(title);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let out = child.wait_with_output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&site);
    assert!(out.status.success(), "{:?}: {text}", out.status);
    Some((shown, text))
}

const MANIFEST: &str = r#"{ "name": "Manifest Probe", "display": "standalone" }"#;

#[test]
fn an_apps_window_shows_its_pages_title_and_no_other() {
    let page = r#"<!doctype html><html><head><title>Title Probe</title><link rel="manifest" href="manifest.json"></head><body><p>probe</p></body></html>"#;
    let Some((shown, text)) = titles_shown("page", &[("index.html", page), ("manifest.json", MANIFEST)], &[]) else { return };
    assert_eq!(shown, ["Title Probe"], "{text}");
    assert!(text.contains("first frame presented: show"), "the window is shown once its first frame is in it: {text}");
}

#[test]
fn without_a_title_it_shows_its_manifests_name_and_no_other() {
    let page = r#"<!doctype html><html><head><link rel="manifest" href="manifest.json"></head><body><p>probe</p></body></html>"#;
    let Some((shown, text)) = titles_shown("manifest", &[("index.html", page), ("manifest.json", MANIFEST)], &["--app-name", "Started As"]) else {
        return;
    };
    assert_eq!(shown, ["Manifest Probe"], "{text}");
}

#[test]
fn without_a_manifest_it_shows_the_name_it_was_started_as() {
    let page = "<!doctype html><html><head><title>probe page</title></head><body><p>probe</p></body></html>";
    let Some((shown, text)) = titles_shown("started", &[("index.html", page)], &["--app-name", "Started As"]) else { return };
    assert_eq!(shown, ["Started As"], "{text}");
}
