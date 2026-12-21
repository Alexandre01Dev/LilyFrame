//! A live page through the C ABI (host ABI 3, H4.3): a site's page compiled in the process by `lfh_view_open_site`, its
//! scripts run by the JS bridge (`LFH_JSBRIDGE`; skipped without it), the user's input reaching them first, its
//! resize, its navigations and an app's title bar, as FrogLight's `--site` and `--app` show them.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

const PAGE: &str = r#"<!doctype html><html><head><title>start</title></head><body style="margin:0">
<button id=b style="position:absolute;left:10px;top:10px;width:100px;height:40px">go</button>
<div id=w style="width:100%;height:1px"></div>
<script>
document.title = 'ready';
document.getElementById('b').addEventListener('click', (e) => { document.title = 'clicked ' + Math.round(e.clientX) + ' ' + e.isTrusted; });
addEventListener('keydown', (e) => { if (e.key === 'q') { document.title = 'key ' + e.key; e.preventDefault(); } });
addEventListener('resize', () => { document.title = 'width ' + innerWidth + ' box ' + document.getElementById('w').clientWidth; });
</script></body></html>"#;

#[test]
fn a_sites_page_runs_its_scripts_and_hears_the_user_first() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("scripts", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let i = info(view);
    assert_eq!(i.flags & (LFH_VIEW_SITE | LFH_VIEW_SCRIPTS | LFH_VIEW_STARTED), LFH_VIEW_SITE | LFH_VIEW_SCRIPTS, "started after the first frame");
    assert_eq!(i.granted, 0, "nothing granted unless the host says");
    assert_eq!((i.viewport_width, i.viewport_height), (400.0, 300.0));
    assert_eq!(until_title(view, &host, "ready", 50), "ready");
    assert_ne!(info(view).flags & LFH_VIEW_STARTED, 0);

    // A click on the button: to the page's handler, a trusted event at its place.
    click(view, &host, 60.0, 30.0);
    assert_eq!(until_title(view, &host, "clicked 60 true", 20), "clicked 60 true");

    // A key the page cancels: taken, its character not typed; one it leaves: not taken.
    let mut taken = 9u32;
    // SAFETY: a live view and table, a writable flag.
    unsafe {
        assert_eq!(lfh_view_key(view, &host, 81, 1, 0, 'q' as u32, &mut taken), LFH_OK);
        assert_eq!(taken, 1, "the page cancelled q");
        assert_eq!(lfh_view_text(view, &host, 'q' as u32), LFH_OK);
        assert_eq!(lfh_view_key(view, &host, 81, 0, 0, 0, std::ptr::null_mut()), LFH_OK);
        assert_eq!(lfh_view_key(view, &host, 87, 1, 0, 'w' as u32, &mut taken), LFH_OK);
        assert_eq!(taken, 0, "w is not the page's");
    }
    assert_eq!(until_title(view, &host, "key q", 20), "key q");

    // The window resized: the page's resize event, with the new width; the page already laid out for it there, as a
    // browser's is (a box's clientWidth the new width's, not the last frame's: the scalpel's panes stayed a resize late).
    for width in [640, 520] {
        let want = format!("width {width} box {width}");
        let mut t = String::new();
        for _ in 0..30 {
            frames_at(view, &host, 1, width as f32, 300.0);
            t = title(view);
            if t.starts_with(&format!("width {width} ")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(t, want);
    }
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_without_a_bridge_opens_without_its_scripts() {
    if !fonts() {
        return;
    }
    let dir = site("no-bridge", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    frames(view, &host, 3);
    let i = info(view);
    assert_eq!(i.flags & (LFH_VIEW_SITE | LFH_VIEW_SCRIPTS), LFH_VIEW_SITE);
    assert!(i.node_count > 3, "the page's nodes");
    assert!(i.frames >= 3);
    assert_eq!(title(view), "start", "the page's own title: no script set it to 'ready'");
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_page_asks_for_another_page_of_its_site_and_the_host_is_told() {
    let (Some(bridge), true) = (bridge(), fonts()) else { return };
    let page = |target: &str| {
        format!("<!doctype html><html><body><p>p</p><script>setTimeout(() => {{ location.href = {target:?}; }}, 0);</script></body></html>")
    };
    let dir = site(
        "navigate",
        &[
            ("index.html", &page("sub/c.html?x=1#y")),
            ("outside.html", &page("file:///C:/Windows/win.ini")),
            ("web.html", &page("https://example.com/a")),
            ("sub/c.html", "<p>c</p>"),
        ],
    );
    let host = LfhHost::new();
    let wait = |view: *mut LfhView, f: unsafe extern "C" fn(*mut LfhView, *mut std::ffi::c_char, u32, *mut u32) -> u32| {
        for _ in 0..40 {
            frames(view, &host, 1);
            if let Some(t) = take(view, f) {
                return Some(t);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        None
    };
    // A page of the site: its path in the folder, with its query and fragment; a too small buffer keeps it.
    let view = open(&dir, "index.html", Some(&bridge), "");
    let mut got = None;
    for _ in 0..40 {
        frames(view, &host, 1);
        let mut length = 0u32;
        // SAFETY: a live view; no buffer.
        let status = unsafe { lfh_view_take_navigation(view, std::ptr::null_mut(), 0, &mut length) };
        if status == LFH_BUFFER_TOO_SMALL {
            assert_eq!(length as usize, "sub/c.html?x=1#y".len());
            got = take(view, lfh_view_take_navigation);
            break;
        }
        assert_eq!((status, length), (LFH_OK, 0));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(got.as_deref(), Some("sub/c.html?x=1#y"));
    assert_eq!(take(view, lfh_view_take_navigation), None, "taken once");
    destroy(view);
    // A file outside the site: never.
    let view = open(&dir, "outside.html", Some(&bridge), "");
    assert_eq!(wait(view, lfh_view_take_navigation), None);
    destroy(view);
    // A web address without the user's gesture: not opened; with open-external: to the host, to hand the system.
    let view = open(&dir, "web.html", Some(&bridge), "");
    assert_eq!(wait(view, lfh_view_take_opened), None);
    assert_eq!(take(view, lfh_view_take_navigation), None, "a web address never replaces the page");
    destroy(view);
    let view = open(&dir, "web.html", Some(&bridge), "capability open-external\n");
    assert_eq!(info(view).granted, LFH_GRANT_OPEN_EXTERNAL);
    assert_eq!(wait(view, lfh_view_take_opened).as_deref(), Some("https://example.com/a"));
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

const APP_PAGE: &str = r##"<!doctype html><html><head><link rel="manifest" href="app.webmanifest">
<meta name="theme-color" content="#1f1f1f"></head><body style="margin: 0">
<div id="bar" style="position: fixed; top: 0; left: env(titlebar-area-x, 0); width: env(titlebar-area-width, 100%); height: env(titlebar-area-height, 35px); app-region: drag">
<div id="menu" style="width: 100px; height: 20px; app-region: no-drag"></div></div>
</body></html>"##;

#[test]
fn an_apps_window_gives_the_host_its_title_bar() {
    if !fonts() {
        return;
    }
    let dir = site(
        "app",
        &[
            ("index.html", APP_PAGE),
            ("app.webmanifest", r##"{"name":"App","display":"standalone","display_override":["window-controls-overlay"],"theme_color":"#ffffff"}"##),
        ],
    );
    let host = LfhHost::new();
    let mut o = Options::new(&plain(&dir), "index.html", None, "");
    o.options.flags = LFH_SITE_APP | LFH_SITE_OVERLAY;
    o.options.width = 800.0;
    o.options.height = 600.0;
    let (status, view) = o.open();
    assert_eq!(status, LFH_OK);
    frames_at(view, &host, 2, 800.0, 600.0);
    assert_ne!(info(view).flags & LFH_VIEW_APP, 0);
    let mut app = LfhAppInfo::default();
    let mut regions = [LfhTitleRegion::default(); 8];
    let mut count = 0u32;
    let system_buttons = cfg!(target_os = "macos");
    let kinds: &[u32] = if system_buttons { &[1, 0] } else { &[1, 0, 2, 3, 4] };
    // SAFETY: a live view, outputs of the sizes given.
    unsafe {
        assert_eq!(lfh_view_app(view, &mut app), LFH_OK);
        assert_eq!(app.flags & (LFH_APP_WINDOW | LFH_APP_OVERLAY), LFH_APP_WINDOW | LFH_APP_OVERLAY);
        assert_eq!(app.frame_rgba, 0x1F1F_1FFF, "the page's theme colour");
        // The buttons: Windows' on the right, drawn by the host; macOS's on the left, the system's.
        assert_eq!((app.titlebar.x, app.titlebar.w), (app.controls_left, 800.0 - app.controls_left - app.controls_right));
        assert_eq!((app.controls_left, app.controls_right), if system_buttons { (72.0, 0.0) } else { (0.0, 138.0) });
        assert_eq!(app.flags & LFH_APP_BUTTONS_DRAWN == 0, system_buttons);
        assert_eq!(lfh_view_title_regions(view, regions.as_mut_ptr(), 1, &mut count), LFH_BUFFER_TOO_SMALL);
        assert_eq!(count as usize, kinds.len());
        assert_eq!(lfh_view_title_regions(view, regions.as_mut_ptr(), 8, &mut count), LFH_OK);
    }
    let given: Vec<u32> = regions[..count as usize].iter().map(|r| r.kind).collect();
    assert_eq!(given, kinds, "the page's drag and no-drag regions, then the three buttons the host draws");
    assert_eq!(title(view), "App", "the app's name, with no page title");
    // The host's window: the close button hovered, the screen; drawn at the next frame.
    let state = LfhWindowState {
        size: size_of::<LfhWindowState>() as u32,
        flags: LFH_WINDOW_ACTIVE | LFH_WINDOW_SCREEN,
        hovered: 4,
        pressed: 0,
        screen: [1920.0, 1080.0, 0.0, 0.0, 1920.0, 1040.0],
    };
    // SAFETY: as above.
    assert_eq!(unsafe { lfh_view_set_window(view, &host, &state) }, LFH_OK);
    frames_at(view, &host, 1, 800.0, 600.0);
    // A page not shown as an app has none of it.
    let plain_view = open(&dir, "index.html", None, "");
    let mut none = LfhAppInfo { flags: 99, ..Default::default() };
    // SAFETY: as above.
    unsafe {
        assert_eq!(lfh_view_app(plain_view, &mut none), LFH_OK);
        assert_eq!(lfh_view_title_regions(plain_view, std::ptr::null_mut(), 0, &mut count), LFH_OK);
    }
    assert_eq!((none.flags, count), (0, 0));
    destroy(plain_view);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_color_scheme_reaches_the_page_and_its_scripts() {
    let (Some(bridge), true) = (bridge(), fonts()) else { return };
    let page = r#"<!doctype html><html><body><p>p</p><script>
        const q = matchMedia('(prefers-color-scheme: dark)');
        document.title = 'dark ' + q.matches;
        q.addEventListener('change', (e) => { document.title = 'changed ' + e.matches; });
        </script></body></html>"#;
    let dir = site("scheme", &[("index.html", page)]);
    let host = LfhHost::new();
    assert_eq!(lfh_set_color_scheme(1), LFH_OK);
    assert_eq!(lfh_set_color_scheme(7), LFH_INVALID_ARGUMENT);
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "dark false", 50), "dark false");
    // SAFETY: a live view and table.
    assert_eq!(unsafe { lfh_view_set_color_scheme(view, &host, 1) }, LFH_OK);
    assert_eq!(until_title(view, &host, "changed true", 30), "changed true");
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_outside_its_sites_folder_is_not_opened() {
    // The host-live audit's M1: `../`, an absolute page, a stream, a junction of the site leading out of it each opened
    // what they named (LFH_OK, the outside page's scripts run as the site's); now refused before anything is read.
    let dir = site("page-outside", &[("index.html", PAGE)]);
    let outside = dir.parent().unwrap().join(format!("lfh-live-outside-{}", std::process::id()));
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.html"), "<title>OUTSIDE-PAGE-RAN</title>").unwrap();
    let name = outside.file_name().unwrap().to_string_lossy().into_owned();
    let mut pages = vec![
        format!("../{name}/secret.html"),
        format!("x/../../{name}/secret.html"),
        plain(&outside.join("secret.html")),
        "/secret.html".to_string(),
        "index.html:hidden".to_string(),
        "C:secret.html".to_string(),
    ];
    #[cfg(windows)]
    let junction = {
        let junction = dir.join("link");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J", &plain(&junction), &plain(&outside)])
            .output()
            .is_ok_and(|o| o.status.success());
        if made {
            pages.push("link/secret.html".to_string());
        } else {
            eprintln!("(no junction made: that case not run)");
        }
        junction
    };
    for page in &pages {
        let (status, view) = Options::new(&plain(&dir), page, None, "").open();
        assert_eq!((status, view.is_null()), (LFH_INVALID_ARGUMENT, true), "{page}");
    }
    // The site's own page opens, a query of any kind with it.
    if fonts() {
        destroy(open(&dir, "index.html?from=../../x", None, ""));
    }
    #[cfg(windows)]
    let _ = std::fs::remove_dir(&junction);
    let _ = std::fs::remove_dir_all(&outside);
    let _ = std::fs::remove_dir_all(&dir);
}
