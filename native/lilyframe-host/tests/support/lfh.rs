//! What the C ABI's tests share: a site written in a temporary folder, a view opened from it through
//! `lfh_view_open_site`, frames drawn, the page's title read back. The JS bridge is the library `LFH_JSBRIDGE` names
//! (a build of native/lilyframe-jsbridge); a test that needs the page's scripts says so and is skipped without it.
#![allow(dead_code)]

use std::ffi::{CString, c_char};
use std::path::PathBuf;

use lilyframe_host::ffi::*;

/// The JS bridge to run pages' scripts with, when `LFH_JSBRIDGE` names one that exists.
pub fn bridge() -> Option<String> {
    let path = std::env::var("LFH_JSBRIDGE").ok().filter(|p| !p.is_empty())?;
    std::path::Path::new(&path).exists().then_some(path)
}

/// Whether the system's fonts are there (the core lays text out with them).
pub fn fonts() -> bool {
    std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() || std::path::Path::new("/System/Library/Fonts").exists()
}

/// A site's files in a fresh temporary folder (absolute).
pub fn site(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lfh-live-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    std::fs::canonicalize(&dir).unwrap()
}

/// The folder as a plain absolute path (without Windows' `\\?\`).
pub fn plain(dir: &std::path::Path) -> String {
    let s = dir.to_string_lossy();
    s.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or_else(|| s.into_owned())
}

/// The options' strings, kept alive while the options are used.
pub struct Options {
    pub folder: CString,
    pub page: CString,
    pub jsbridge: Option<CString>,
    pub capabilities: Vec<u8>,
    pub options: LfhSiteOptions,
}

impl Options {
    pub fn new(folder: &str, page: &str, jsbridge: Option<&str>, capabilities: &str) -> Box<Options> {
        let mut o = Box::new(Options {
            folder: CString::new(folder).unwrap(),
            page: CString::new(page).unwrap(),
            jsbridge: jsbridge.map(|p| CString::new(p).unwrap()),
            capabilities: capabilities.as_bytes().to_vec(),
            options: LfhSiteOptions {
                size: size_of::<LfhSiteOptions>() as u32,
                flags: 0,
                folder: std::ptr::null(),
                page: std::ptr::null(),
                width: 400.0,
                height: 300.0,
                jsbridge: std::ptr::null(),
                capabilities: std::ptr::null(),
                capabilities_length: 0,
                reserved0: 0,
                reserved: [std::ptr::null_mut(); 4],
            },
        });
        o.options.folder = o.folder.as_ptr();
        o.options.page = o.page.as_ptr();
        o.options.jsbridge = o.jsbridge.as_ref().map_or(std::ptr::null(), |p| p.as_ptr());
        if !o.capabilities.is_empty() {
            o.options.capabilities = o.capabilities.as_ptr().cast::<c_char>();
            o.options.capabilities_length = o.capabilities.len() as u32;
        }
        o
    }

    /// Opens the view: its status, and the view on LFH_OK.
    pub fn open(&self) -> (u32, *mut LfhView) {
        let mut view = std::ptr::null_mut();
        // SAFETY: the options and their strings live through the call.
        let status = unsafe { lfh_view_open_site(HOST_ABI_VERSION, &self.options, &mut view) };
        (status, view)
    }
}

/// Opens `page` of `dir` with the bridge (when given) and `capabilities`; panics unless LFH_OK.
pub fn open(dir: &std::path::Path, page: &str, jsbridge: Option<&str>, capabilities: &str) -> *mut LfhView {
    let o = Options::new(&plain(dir), page, jsbridge, capabilities);
    let (status, view) = o.open();
    assert_eq!(status, LFH_OK, "lfh_view_open_site");
    view
}

/// `n` frames of a 400 by 300 window.
pub fn frames(view: *mut LfhView, host: &LfhHost, n: usize) {
    frames_at(view, host, n, 400.0, 300.0);
}

pub fn frames_at(view: *mut LfhView, host: &LfhHost, n: usize, w: f32, h: f32) {
    let (mut items, mut clips) = (0u32, 0u32);
    for _ in 0..n {
        // SAFETY: a live view, a host table, writable counts.
        let status = unsafe { lfh_view_frame(view, host, 0.0, 0.0, w, h, 1.0, &mut items, &mut clips) };
        assert_eq!(status, LFH_OK, "lfh_view_frame");
    }
}

/// Frames until the page's title is `want` (at most `limit` frames, a few milliseconds apart): the title then.
pub fn until_title(view: *mut LfhView, host: &LfhHost, want: &str, limit: usize) -> String {
    let mut t = String::new();
    for _ in 0..limit {
        frames(view, host, 1);
        t = title(view);
        if t == want {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    t
}

/// The page's title, read through `lfh_view_title`.
pub fn title(view: *const LfhView) -> String {
    let mut length = 0u32;
    // SAFETY: a live view; asked for its length first.
    unsafe {
        let status = lfh_view_title(view, std::ptr::null_mut(), 0, &mut length);
        assert!(status == LFH_OK || status == LFH_BUFFER_TOO_SMALL, "lfh_view_title: {status}");
        let mut buffer = vec![0u8; length as usize + 1];
        assert_eq!(lfh_view_title(view, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut length), LFH_OK);
        buffer.truncate(length as usize);
        String::from_utf8(buffer).unwrap()
    }
}

/// What the view is.
pub fn info(view: *const LfhView) -> LfhViewInfo {
    let mut out = LfhViewInfo::default();
    // SAFETY: a live view, a writable output.
    assert_eq!(unsafe { lfh_view_info(view, &mut out) }, LFH_OK);
    out
}

/// One of `take` (lfh_view_take_navigation, lfh_view_take_opened): the text, None when nothing waits.
pub fn take(view: *mut LfhView, f: unsafe extern "C" fn(*mut LfhView, *mut c_char, u32, *mut u32) -> u32) -> Option<String> {
    let mut length = 0u32;
    let mut buffer = vec![0u8; 4096];
    // SAFETY: a live view, a buffer of its capacity.
    let status = unsafe { f(view, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut length) };
    assert_eq!(status, LFH_OK);
    if length == 0 {
        return None;
    }
    buffer.truncate(length as usize);
    Some(String::from_utf8(buffer).unwrap())
}

pub fn destroy(view: *mut LfhView) {
    // SAFETY: a live view, not used again.
    assert_eq!(unsafe { lfh_view_destroy(view) }, LFH_OK);
}

/// A click (press and release) at a point.
pub fn click(view: *mut LfhView, host: &LfhHost, x: f32, y: f32) {
    // SAFETY: a live view and table.
    unsafe {
        assert_eq!(lfh_view_pointer(view, host, 1, x, y, 0, 0.0, 0), LFH_OK);
        assert_eq!(lfh_view_pointer(view, host, 2, x, y, 0, 0.0, 0), LFH_OK);
        assert_eq!(lfh_view_pointer(view, host, 3, x, y, 0, 0.0, 0), LFH_OK);
    }
}
