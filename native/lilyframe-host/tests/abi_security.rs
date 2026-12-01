//! The C ABI's security (host ABI 3, H4.3, rule 6b): null pointers and short tables refused, lengths never overrun,
//! handles checked, a host's callback that calls its own view refused (and a destroy from it waiting), a view used from
//! another thread refused; and the trust model at the ABI: the page's world gets the capabilities the host declares and
//! nothing inferred from the site's folder or a manifest in it, the host's own operations and clipboard out of the
//! page's reach without them, the bridge's entry points no way around that.

#[path = "support/lfh.rs"]
mod lfh;

use std::cell::Cell;
use std::ffi::{c_char, c_void};

use lfh::*;
use lilyframe_host::ffi::*;
use lilyframe_host::grants;

const PAGE: &str = "<!doctype html><html><body><p>some text here</p></body></html>";

#[test]
fn every_export_refuses_null_pointers() {
    let host = LfhHost::new();
    let (mut items, mut clips, mut length, mut count) = (0u32, 0u32, 0u32, 0u32);
    let null = std::ptr::null_mut::<LfhView>();
    let mut out = std::ptr::null_mut();
    // SAFETY: every pointer below is null or valid; the library must not read a null one.
    unsafe {
        assert_eq!(lfh_install_engine(HOST_ABI_VERSION + 1, std::ptr::null()), LFH_ABI_MISMATCH);
        assert_eq!(lfh_install_engine(HOST_ABI_VERSION, std::ptr::null()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_open(HOST_ABI_VERSION, std::ptr::null(), &mut out), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_open(HOST_ABI_VERSION, c"x.lfb".as_ptr(), std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_open_site(HOST_ABI_VERSION, std::ptr::null(), &mut out), LFH_INVALID_ARGUMENT);
        let o = Options::new("C:/nowhere", "index.html", None, "");
        assert_eq!(lfh_view_open_site(HOST_ABI_VERSION, &o.options, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_open_site(2, &o.options, &mut out), LFH_ABI_MISMATCH);
        assert!(out.is_null());
        assert_eq!(lfh_view_destroy(null), LFH_INVALID_ARGUMENT);
        let mut info = LfhViewInfo::default();
        assert_eq!(lfh_view_info(null, &mut info), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_frame(null, &host, 0.0, 0.0, 1.0, 1.0, 1.0, &mut items, &mut clips), LFH_INVALID_ARGUMENT);
        assert!(lfh_view_items(null).is_null());
        assert!(lfh_view_clips(null).is_null());
        assert!(lfh_view_matrices(null).is_null());
        assert!(lfh_view_filters(null).is_null());
        assert!(lfh_view_filter_ops(null).is_null());
        let mut fi = LfhFrameInfo::default();
        assert_eq!(lfh_view_frame_info(null, &mut fi), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_pointer(null, &host, 1, 0.0, 0.0, 0, 0.0, 0), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_key(null, &host, 65, 1, 0, 0, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_text(null, &host, 65), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_set_color_scheme(null, &host, 1), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_cursor(null), 0);
        assert_eq!(lfh_view_animating(null, std::ptr::null_mut()), 0);
        assert_eq!(lfh_view_scroll_y(null), 0.0);
        lfh_view_set_scroll_y(null, 10.0);
        assert_eq!(lfh_view_pinch(null, [0f32; 3].as_mut_ptr()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_take_navigation(null, std::ptr::null_mut(), 0, &mut length), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_take_opened(null, std::ptr::null_mut(), 0, &mut length), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_title(null, std::ptr::null_mut(), 0, &mut length), LFH_INVALID_ARGUMENT);
        let mut app = LfhAppInfo::default();
        assert_eq!(lfh_view_app(null, &mut app), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_title_regions(null, std::ptr::null_mut(), 0, &mut count), LFH_INVALID_ARGUMENT);
        let state = LfhWindowState { size: size_of::<LfhWindowState>() as u32, ..Default::default() };
        assert_eq!(lfh_view_set_window(null, &host, &state), LFH_INVALID_ARGUMENT);
    }
    if !fonts() {
        return;
    }
    // A live view, with each output pointer null in turn.
    let dir = site("nulls", &[("index.html", PAGE)]);
    let view = open(&dir, "index.html", None, "");
    // SAFETY: as above.
    unsafe {
        assert_eq!(lfh_view_info(view, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_frame(view, std::ptr::null(), 0.0, 0.0, 1.0, 1.0, 1.0, &mut items, &mut clips), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 1.0, 1.0, 1.0, std::ptr::null_mut(), &mut clips), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 1.0, 1.0, 1.0, &mut items, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_frame_info(view, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_pointer(view, std::ptr::null(), 1, 0.0, 0.0, 0, 0.0, 0), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_key(view, std::ptr::null(), 65, 1, 0, 0, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_text(view, std::ptr::null(), 65), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_set_color_scheme(view, std::ptr::null(), 0), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_take_navigation(view, std::ptr::null_mut(), 0, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_take_opened(view, std::ptr::null_mut(), 0, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_title(view, std::ptr::null_mut(), 0, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_app(view, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_title_regions(view, std::ptr::null_mut(), 0, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_set_window(view, &host, std::ptr::null()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_set_window(view, std::ptr::null(), &LfhWindowState { size: 40, ..Default::default() }), LFH_INVALID_ARGUMENT);
        // The view still answers.
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips), LFH_OK);
    }
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tables_are_checked_for_their_size_their_reserved_room_and_their_numbers() {
    if !fonts() {
        return;
    }
    let dir = site("tables", &[("index.html", PAGE)]);
    let folder = plain(&dir);
    let refused = |edit: &dyn Fn(&mut Options)| {
        let mut o = Options::new(&folder, "index.html", None, "");
        edit(&mut o);
        let (status, view) = o.open();
        assert!(view.is_null());
        status
    };
    assert_eq!(refused(&|o| o.options.size = 8), LFH_INVALID_ARGUMENT, "a short table");
    assert_eq!(refused(&|o| o.options.flags = 0x80), LFH_INVALID_ARGUMENT, "an unknown flag");
    assert_eq!(refused(&|o| o.options.reserved0 = 1), LFH_INVALID_ARGUMENT);
    assert_eq!(refused(&|o| o.options.reserved[2] = 1 as *mut c_void), LFH_INVALID_ARGUMENT, "reserved room is NULL");
    assert_eq!(refused(&|o| o.options.width = f32::NAN), LFH_INVALID_ARGUMENT);
    assert_eq!(refused(&|o| o.options.height = 0.0), LFH_INVALID_ARGUMENT);
    assert_eq!(refused(&|o| o.options.width = 1.0e9), LFH_INVALID_ARGUMENT);
    assert_eq!(refused(&|o| o.options.folder = c"relative/site".as_ptr()), LFH_INVALID_ARGUMENT, "a relative folder");
    assert_eq!(refused(&|o| o.options.page = c"".as_ptr()), LFH_INVALID_ARGUMENT);
    assert_eq!(refused(&|o| o.options.jsbridge = c"lilyframe_jsbridge.dll".as_ptr()), LFH_INVALID_ARGUMENT, "a bridge found by a search");
    assert_eq!(refused(&|o| o.options.folder = c"\xff\xfe".as_ptr()), LFH_INVALID_ARGUMENT, "not UTF-8");
    let missing = Options::new(&format!("{folder}/missing"), "index.html", None, "");
    assert_eq!(missing.open().0, LFH_OPEN_FAILED);

    let view = open(&dir, "index.html", None, "");
    let (mut items, mut clips) = (0u32, 0u32);
    // SAFETY: a live view; the tables below are as large as the library's or say they are smaller.
    unsafe {
        let mut short = LfhHost::new();
        short.size = 16;
        assert_eq!(lfh_view_frame(view, &short, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips), LFH_INVALID_ARGUMENT);
        let mut reserved = LfhHost::new();
        reserved.reserved[LFH_HOST_RESERVED - 1] = 1 as *mut c_void;
        assert_eq!(lfh_view_frame(view, &reserved, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips), LFH_INVALID_ARGUMENT);
        let host = LfhHost::new();
        assert_eq!(lfh_view_frame(view, &host, f32::NAN, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, -1.0, 300.0, 1.0, &mut items, &mut clips), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 0.0, &mut items, &mut clips), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_pointer(view, &host, 9, 0.0, 0.0, 0, 0.0, 0), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_pointer(view, &host, 1, f32::INFINITY, 0.0, 0, 0.0, 0), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_pointer(view, &host, 2, 0.0, 0.0, 99, 0.0, 0), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_key(view, &host, 65, 7, 0, 0, std::ptr::null_mut()), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_text(view, &host, 0xD800), LFH_INVALID_ARGUMENT, "a surrogate is no character");
        let mut state = LfhWindowState { size: 8, ..Default::default() };
        assert_eq!(lfh_view_set_window(view, &host, &state), LFH_INVALID_ARGUMENT);
        state = LfhWindowState { size: size_of::<LfhWindowState>() as u32, flags: LFH_WINDOW_SCREEN, screen: [f32::NAN; 6], ..Default::default() };
        assert_eq!(lfh_view_set_window(view, &host, &state), LFH_INVALID_ARGUMENT);
        let engine = LfhEngine { size: 8, reserved0: 0, font_fallback_runs: None, font_shape_clusters: None, font_cluster_advance: None, reserved: [std::ptr::null_mut(); 4] };
        assert_eq!(lfh_install_engine(HOST_ABI_VERSION, &engine), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips), LFH_OK);
    }
    destroy(view);
    // A freed handle is refused, never read.
    // SAFETY: the handle is not dereferenced by a library that refuses it.
    unsafe {
        assert_eq!(lfh_view_destroy(view), LFH_INVALID_ARGUMENT);
        assert_eq!(lfh_view_cursor(view), 0);
        let forged = 0x1000 as *mut LfhView;
        assert_eq!(lfh_view_frame(forged, &LfhHost::new(), 0.0, 0.0, 1.0, 1.0, 1.0, &mut items, &mut clips), LFH_INVALID_ARGUMENT);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn buffers_are_never_overrun() {
    if !fonts() {
        return;
    }
    let dir = site("buffers", &[("index.html", "<p>p</p>"), ("app.webmanifest", r#"{"name":"A long application name"}"#)]);
    std::fs::write(dir.join("index.html"), r#"<!doctype html><html><head><link rel="manifest" href="app.webmanifest"></head><body><p>p</p></body></html>"#).unwrap();
    let mut o = Options::new(&plain(&dir), "index.html", None, "");
    o.options.flags = LFH_SITE_APP;
    let (status, view) = o.open();
    assert_eq!(status, LFH_OK);
    let mut buffer = [0xAAu8; 32];
    let mut length = 0u32;
    // SAFETY: a live view, the buffer's capacity given.
    unsafe {
        assert_eq!(lfh_view_title(view, buffer.as_mut_ptr().cast::<c_char>(), 4, &mut length), LFH_BUFFER_TOO_SMALL);
        assert_eq!(length as usize, "A long application name".len());
        assert!(buffer.iter().all(|&b| b == 0xAA), "nothing written into a buffer too small");
        // Its length exactly is still too small (the NUL); one more fits.
        assert_eq!(lfh_view_title(view, buffer.as_mut_ptr().cast::<c_char>(), length, &mut length), LFH_BUFFER_TOO_SMALL);
        assert_eq!(lfh_view_title(view, buffer.as_mut_ptr().cast::<c_char>(), length + 1, &mut length), LFH_OK);
        assert_eq!(&buffer[..length as usize + 1], b"A long application name\0");
        assert_eq!(buffer[length as usize + 1], 0xAA);
    }
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn capabilities_are_the_hosts_explicit_lines_and_nothing_else() {
    let dir = site("declared", &[("index.html", PAGE)]);
    let folder = plain(&dir);
    // Refused: JSON (the other form), fs without its folders (none implied), a relative folder, a share, a device path,
    // a missing one, words after a flag, a line without a name, a megabyte.
    for text in [
        r#"{"pty": true}"#.to_string(),
        "capability fs".into(),
        "capability fs data".into(),
        r"capability fs \\server\share".into(),
        r"capability fs \\?\C:\Windows".into(),
        format!("capability fs {folder}/missing"),
        "capability pty yes".into(),
        "capability".into(),
        "capability net *\n".repeat(80_000),
    ] {
        assert!(grants::declared(&text).is_err(), "{:.60}", text);
    }
    // Taken: this host's names checked and kept, the bridge's own passed on, fs's folders not shown to it.
    let (g, bridge) = grants::declared(&format!(
        "dependency lilyframe_jsbridge 1\ncapability net https://example.com\ncapability fs \"{folder}\"\ncapability pty\ncapability storage\ncapability open-external\ncapability open-external off\n"
    ))
    .unwrap();
    assert_eq!(g.fs.as_ref().map(Vec::len), Some(1));
    assert!(g.pty && !g.open_external && !g.clipboard_read && !g.trusted_bytecode);
    assert_eq!(bridge, "capability storage\ncapability fs\ncapability pty\ncapability net https://example.com\n");
    // The local network is never granted by the lines (as a manifest's); a name that is no name is refused.
    let (g, bridge) = grants::declared("capability net * localNetwork=true LOCALNETWORK=1\n").unwrap();
    assert_eq!(g.net.as_deref(), Some(&["*".to_string()][..]));
    assert_eq!(bridge, "capability net *\n");
    assert!(grants::declared("capability fs\u{0}x").is_err() || grants::declared("capability a;b").is_err());
    assert!(grants::declared("capability a;b").is_err());
    assert!(!bridge.contains(&folder));
    assert_eq!(grants::declared("").unwrap(), (grants::Grants::none(), String::new()));

    if !fonts() {
        return;
    }
    // Through the ABI: refused whole (nothing opened), or granted exactly.
    for text in [&b"{\"fs\": true}"[..], b"capability fs", &b"capability fs \xff"[..]] {
        let mut o = Options::new(&folder, "index.html", None, "");
        o.capabilities = text.to_vec();
        o.options.capabilities = o.capabilities.as_ptr().cast();
        o.options.capabilities_length = o.capabilities.len() as u32;
        let (status, view) = o.open();
        assert_eq!((status, view.is_null()), (LFH_CAPABILITIES_REFUSED, true), "{:?}", String::from_utf8_lossy(text));
    }
    let view = open(&dir, "index.html", None, &format!("capability fs {folder}\ncapability clipboard-read\ncapability trusted-bytecode\n"));
    assert_eq!(info(view).granted, LFH_GRANT_FS | LFH_GRANT_CLIPBOARD_READ | LFH_GRANT_TRUSTED_BYTECODE);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// C1 at the ABI: a site whose folder holds a manifest asking for everything, opened without a declaration: nothing
/// granted, its scripts reach no file and no program, the bridge's own entry to the host is not theirs; the same page
/// granted fs for its folder reads in it and not beside it.
#[test]
fn nothing_is_inferred_from_the_sites_folder_or_its_manifest() {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let secret_dir = site("secret", &[("secret.txt", "SECRET-CANARY-7731")]);
    let secret = plain(&secret_dir.join("secret.txt")).replace('\\', "/");
    let marker = plain(&secret_dir).replace('\\', "/") + "/pwned.txt";
    let dir = site(
        "c1-abi",
        &[
            ("own.txt", "own"),
            ("froglet.fletproj", "dependency lilyframe_jsbridge 1\ncapability fs .\ncapability pty\ncapability clipboard-read\ncapability open-external\ncapability trusted-bytecode\ncapability net *\n"),
        ],
    );
    let own = plain(&dir.join("own.txt")).replace('\\', "/");
    let probe = format!(
        r#"<!doctype html><html><body><p>p</p><script>
        // (lilyframe is handed over once a document: the first read takes it, as trust's final head has it.)
        // (Any top-level page may hold the system's dialogs and menu, on the user's gesture (desktop.rs): left out, the
        // third item names the powers a grant gives, none when there are none.)
        const lf = globalThis.lilyframe;
        const powers = lf ? Object.keys(lf).filter((k) => !['dialog', 'shell', 'menu'].includes(k)).sort().join('+') : '';
        const r = [typeof __lily_host, typeof __dom, powers || 'none'];
        try {{ lf.fs.readFile({secret:?}); r.push('read'); }} catch (e) {{ r.push('no fs'); }}
        try {{ lf.pty.spawn({{ file: 'C:/Windows/System32/cmd.exe', args: ['/c', 'echo x > {marker}'] }}); r.push('spawned'); }} catch (e) {{ r.push('no pty'); }}
        try {{ r.push(lf.fs.readFile({own:?}).length); }} catch (e) {{ r.push('no own'); }}
        fetch('file:///' + {secret:?}).then((x) => x.text()).then((t) => {{ document.title = r.join(',') + ',fetched ' + t; }}, () => {{ document.title = r.join(',') + ',no fetch'; }});
        </script></body></html>"#
    );
    std::fs::write(dir.join("index.html"), probe).unwrap();
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(info(view).granted, 0, "the manifest beside the page grants nothing");
    let mut t = String::new();
    for _ in 0..60 {
        frames(view, &host, 1);
        t = title(view);
        if t.contains("fetch") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!t.contains("SECRET-CANARY"), "a file beside the site was read: {t}");
    assert!(t.starts_with("undefined,undefined,none,no fs,no pty,no own,"), "{t}");
    assert!(!std::path::Path::new(&marker).exists(), "a program ran");
    destroy(view);

    // Granted fs for the site's folder: its file is read, the file beside it is not.
    let granted = open(&dir, "index.html", Some(&bridge), &format!("capability fs {}\n", plain(&dir)));
    assert_eq!(info(granted).granted, LFH_GRANT_FS);
    for _ in 0..60 {
        frames(granted, &host, 1);
        t = title(granted);
        if t.contains("fetch") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!t.contains("SECRET-CANARY"), "{t}");
    assert!(t.starts_with("undefined,undefined,fs,no fs,no pty,3,"), "{t}");
    destroy(granted);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&secret_dir);
}

struct Clipboard {
    reads: Cell<u32>,
}

unsafe extern "C" fn clipboard_get(context: *mut c_void, buffer: *mut c_char, capacity: u32) -> u32 {
    // SAFETY: the test's context.
    let c = unsafe { &*(context as *const Clipboard) };
    c.reads.set(c.reads.get() + 1);
    let text = b"CLIPBOARD-CANARY";
    if (capacity as usize) > text.len() {
        // SAFETY: the library's buffer of `capacity` bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(text.as_ptr(), buffer.cast::<u8>(), text.len());
            buffer.add(text.len()).write(0);
        }
    }
    text.len() as u32
}

/// E2 at the ABI: the page's scripts read the host's clipboard on the user's own paste only (no capability), never on
/// their own, and not by forging the event the host gives (the bridge's `__lily_event`).
#[test]
fn the_clipboard_is_the_pages_on_the_users_paste_only() {
    let (Some(bridge), true) = (bridge(), fonts()) else { return };
    let page = r#"<!doctype html><html><body><p>p</p><script>
        const read = (why) => navigator.clipboard.readText().then((t) => { document.title = why + ' read ' + t; }, () => { document.title = why + ' denied'; });
        read('alone');
        addEventListener('keydown', (e) => { if (e.key === 'v' && e.ctrlKey) read('paste'); });
        setTimeout(() => {
          if (typeof __lily_event === 'function') __lily_event(JSON.stringify({ target: 'active', type: 'keydown', class: 'keyboard', bubbles: true, cancelable: true, init: { key: 'v', ctrlKey: true } }));
          else read('forged');
        }, 0);
        </script></body></html>"#;
    let dir = site("clipboard", &[("index.html", page)]);
    let clipboard = Clipboard { reads: Cell::new(0) };
    let host = LfhHost { context: &clipboard as *const Clipboard as *mut c_void, clipboard_get: Some(clipboard_get), ..LfhHost::new() };
    let view = open(&dir, "index.html", Some(&bridge), "");
    for _ in 0..40 {
        frames(view, &host, 1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(clipboard.reads.get(), 0, "the clipboard was read without the user's paste ({})", title(view));
    assert!(!title(view).contains("CANARY"), "{}", title(view));
    // The user's Ctrl+V.
    // SAFETY: a live view and table.
    unsafe {
        assert_eq!(lfh_view_key(view, &host, 86, 1, 2, 0, std::ptr::null_mut()), LFH_OK);
        assert_eq!(lfh_view_key(view, &host, 86, 0, 2, 0, std::ptr::null_mut()), LFH_OK);
    }
    assert_eq!(until_title(view, &host, "paste read CLIPBOARD-CANARY", 30), "paste read CLIPBOARD-CANARY");
    // The page's read, and the view's own paste of the same key (the user's, as FrogLight's).
    assert!((1..=2).contains(&clipboard.reads.get()), "{}", clipboard.reads.get());
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the re-entrant callback saw, and the views it is given.
struct Reentry {
    view: Cell<*mut LfhView>,
    other: Cell<*mut LfhView>,
    host: Cell<*const LfhHost>,
    statuses: std::cell::RefCell<Vec<(&'static str, u32)>>,
}

unsafe extern "C" fn reentrant_glyph(context: *mut c_void, _: *const c_char, _: i32, _: u32, _: *mut LfhGlyph) -> i32 {
    // SAFETY: the test's context, its views and table alive through the frame.
    let r = unsafe { &*(context as *const Reentry) };
    if !r.statuses.borrow().is_empty() {
        return 0;
    }
    let (view, other, host) = (r.view.get(), r.other.get(), r.host.get());
    let (mut items, mut clips, mut length) = (0u32, 0u32, 0u32);
    let mut info = LfhViewInfo::default();
    // SAFETY: as above.
    let statuses = unsafe {
        vec![
            ("frame", lfh_view_frame(view, host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips)),
            ("pointer", lfh_view_pointer(view, host, 2, 5.0, 5.0, 0, 0.0, 0)),
            ("key", lfh_view_key(view, host, 65, 1, 0, 'a' as u32, std::ptr::null_mut())),
            ("info", lfh_view_info(view, &mut info)),
            ("title", lfh_view_title(view, std::ptr::null_mut(), 0, &mut length)),
            ("items", if lfh_view_items(view).is_null() { LFH_BUSY } else { LFH_OK }),
            ("other view", if other.is_null() { LFH_OK } else { lfh_view_frame(other, host, 0.0, 0.0, 200.0, 100.0, 1.0, &mut items, &mut clips) }),
            ("destroy", lfh_view_destroy(view)),
            ("destroy again", lfh_view_destroy(view)),
        ]
    };
    *r.statuses.borrow_mut() = statuses;
    0
}

/// A host's callback that calls its own view: every call refused while the view is in its call, a destroy done when
/// that call ends; another view answers.
#[test]
fn a_callback_that_calls_its_own_view_is_refused_and_a_destroy_waits() {
    if !fonts() {
        return;
    }
    let dir = site("reentry", &[("index.html", PAGE), ("other.html", "<p>other</p>")]);
    let reentry = Reentry {
        view: Cell::new(std::ptr::null_mut()),
        other: Cell::new(std::ptr::null_mut()),
        host: Cell::new(std::ptr::null()),
        statuses: Default::default(),
    };
    let host = LfhHost { context: &reentry as *const Reentry as *mut c_void, glyph: Some(reentrant_glyph), ..LfhHost::new() };
    let view = open(&dir, "index.html", None, "");
    let other = open(&dir, "other.html", None, "");
    reentry.view.set(view);
    reentry.other.set(other);
    reentry.host.set(&host);
    let (mut items, mut clips) = (0u32, 0u32);
    // SAFETY: a live view and table; the view is not used after this frame (its callback destroyed it).
    let status = unsafe { lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips) };
    assert_eq!(status, LFH_OK, "the frame itself goes on");
    let statuses = reentry.statuses.borrow().clone();
    assert_eq!(
        statuses,
        [
            ("frame", LFH_BUSY),
            ("pointer", LFH_BUSY),
            ("key", LFH_BUSY),
            ("info", LFH_BUSY),
            ("title", LFH_BUSY),
            ("items", LFH_BUSY),
            ("other view", LFH_OK),
            ("destroy", LFH_BUSY),
            ("destroy again", LFH_BUSY),
        ]
    );
    assert!(!lilyframe_host::ffi::is_open(view), "the destroy asked during the call was done when it ended");
    assert!(lilyframe_host::ffi::is_open(other));
    destroy(other);
    let _ = std::fs::remove_dir_all(&dir);
}

struct Handle(*mut LfhView);
// SAFETY: only sent to check that another thread is refused; never dereferenced there by the library.
unsafe impl Send for Handle {}

#[test]
fn a_view_belongs_to_the_thread_that_opened_it() {
    if !fonts() {
        return;
    }
    let dir = site("thread", &[("index.html", PAGE)]);
    let view = open(&dir, "index.html", None, "");
    let handle = Handle(view);
    let statuses = std::thread::spawn(move || {
        let h = handle;
        let host = LfhHost::new();
        let (mut items, mut clips) = (0u32, 0u32);
        let mut info = LfhViewInfo::default();
        // SAFETY: the library refuses another thread's view before reading its contents.
        unsafe {
            [
                lfh_view_frame(h.0, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips),
                lfh_view_info(h.0, &mut info),
                lfh_view_pointer(h.0, &host, 1, 1.0, 1.0, 0, 0.0, 0),
                lfh_view_destroy(h.0),
            ]
        }
    })
    .join()
    .unwrap();
    assert_eq!(statuses, [LFH_WRONG_THREAD; 4]);
    assert!(lilyframe_host::ffi::is_open(view), "not freed from another thread");
    frames(view, &LfhHost::new(), 1);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pages_workers_are_never_served_what_the_page_was_granted() {
    // The host-live audit's M2 (its mutant MB): an operation a worker's script asks of the host goes through the real
    // bridge's callback (jsbridge::host) as that worker's realm's, never as the page's: with fs granted for a folder, the
    // page reads it by fetch, a worker of a file or of a blob gets 404 and cannot import a script from it.
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let granted = site("m2-granted", &[("secret.txt", "GRANTED-CANARY-4410"), ("lib.js", "self.imported = 'IMPORTED-CANARY';")]);
    let folder = plain(&granted).replace('\\', "/");
    let worker = format!(
        r#"fetch('file:///{folder}/secret.txt').then((r) => r.status === 200 ? r.text() : 'status ' + r.status, () => 'failed').then((t) => {{
    let i = 'no import';
    try {{ importScripts('file:///{folder}/lib.js'); i = self.imported; }} catch (e) {{ }}
    postMessage(t + ' ' + i);
}});"#
    );
    let page = format!(
        r#"<!doctype html><html><body><p>p</p><script>
const r = [];
const done = (t) => {{ r.push(t); if (r.length === 3) document.title = r.sort().join('|'); }};
fetch('file:///{folder}/secret.txt').then((x) => x.status === 200 ? x.text() : 'status ' + x.status, () => 'failed').then((t) => done('page ' + t));
const fromFile = new Worker('w.js');
fromFile.onmessage = (e) => done('file ' + e.data);
const fromBlob = new Worker(URL.createObjectURL(new Blob([{source}])));
fromBlob.onmessage = (e) => done('blob ' + e.data);
</script></body></html>"#,
        source = lilyframe_host::json::quote(&worker)
    );
    let dir = site("m2-workers", &[("index.html", page.as_str()), ("w.js", worker.as_str())]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), &format!("capability fs {}\n", plain(&granted)));
    assert_eq!(info(view).granted, LFH_GRANT_FS);
    let mut t = String::new();
    for _ in 0..400 {
        frames(view, &host, 1);
        t = title(view);
        if t.matches('|').count() == 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(t, "blob status 404 no import|file status 404 no import|page GRANTED-CANARY-4410");
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&granted);
}
