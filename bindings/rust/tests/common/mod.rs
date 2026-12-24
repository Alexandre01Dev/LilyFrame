//! What the tests share. A page's texts are never compared as pixels: only messages, sizes and flat colours are.

use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{Duration, Instant};

use lilyframe_embed::{Button, Driver, Event, Library, Mods, Page, Picture, View, ViewOptions};

pub const LONG: Duration = Duration::from_secs(20);

fn bindings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The page every binding shows.
#[allow(dead_code)]
pub fn page() -> PathBuf {
    bindings().join("page")
}

/// The library the tests are for: the one `$LILYFRAME_EMBED` names, else the one of `bindings/lib`.
pub fn library() -> PathBuf {
    let name = format!("{}lilyframe_embed{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    std::env::var_os("LILYFRAME_EMBED").map_or_else(|| bindings().join("lib").join(name), PathBuf::from)
}

/// The options of the tests' views. The first time, names the library when `$LILYFRAME_EMBED` does not: the native crate,
/// built in the same target folder, leaves an older one beside the tests.
#[allow(dead_code)]
pub fn options() -> ViewOptions {
    static LIBRARY: Once = Once::new();
    LIBRARY.call_once(|| {
        if std::env::var_os("LILYFRAME_EMBED").is_none() {
            lilyframe_embed::init(&Library { file: Some(&library()), ..Library::default() }).unwrap();
        }
    });
    ViewOptions { width: 480, height: 400, ..ViewOptions::default() }
}

/// Runs a test on a thread with the stack a page's own needs: a test's has 2 MiB.
#[allow(dead_code)]
pub fn on_a_deep_stack(test: fn()) {
    let thread = std::thread::Builder::new().stack_size(16 << 20).spawn(test).unwrap();
    if let Err(panic) = thread.join() {
        std::panic::resume_unwind(panic);
    }
}

/// The first event `wanted` takes, the others passed over.
#[allow(dead_code)]
pub fn event<D: Driver, T>(view: &View<D>, wanted: impl Fn(Event) -> Option<T>) -> T {
    let start = Instant::now();
    while start.elapsed() < LONG {
        while let Some(event) = view.poll().unwrap() {
            if let Some(found) = wanted(event) {
                return found;
            }
        }
        let _ = view.wait_idle(Duration::from_millis(20));
    }
    panic!("the event did not come");
}

/// The same of a bound page.
#[allow(dead_code)]
pub fn said<D: Driver, T>(page: &Page<D>, wanted: impl Fn(Event) -> Option<T>) -> T {
    let start = Instant::now();
    while start.elapsed() < LONG {
        while let Some(event) = page.poll().unwrap() {
            if let Some(found) = wanted(event) {
                return found;
            }
        }
        // (As an application's loop would: a page that is idle is not waited for.)
        let _ = page.wait_idle(Duration::from_millis(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the page did not say it");
}

#[allow(dead_code)]
pub fn click<D: Driver>(view: &View<D>, x: f32, y: f32) {
    view.pointer_move(x, y, Mods::NONE).unwrap();
    view.pointer_down(x, y, Button::Left, Mods::NONE).unwrap();
    view.pointer_up(x, y, Button::Left, Mods::NONE).unwrap();
}

/// Waits for a message of the page's.
#[allow(dead_code)]
pub fn message<D: Driver>(view: &View<D>, wanted: &str) {
    event(view, |e| matches!(e, Event::Message(json) if json == wanted).then_some(()));
}

/// Red, green, blue and alpha at a point of the page.
#[allow(dead_code)]
pub fn color(picture: &Picture, x: f32, y: f32) -> [u8; 4] {
    let frame = picture.frame();
    let at = (y * frame.scale) as usize * frame.stride as usize + (x * frame.scale) as usize * 4;
    let [b, g, r, a] = picture.pixels()[at..at + 4].try_into().unwrap();
    [r, g, b, a]
}
