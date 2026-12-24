//! What an application may do wrong, or at a bad time: many threads, a view dropped while its page runs or from inside its
//! wake, a wake that panics, pictures held too long, arguments that make no sense.

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use common::{LONG, on_a_deep_stack, options, page};
use lilyframe_embed::{Error, KeyAction, Library, Mods, Picture, Status, ThreadedView, View, ViewOptions};

const BUSY: &str = "<p id=p>busy<script>setInterval(() => { const end = Date.now() + 120; while (Date.now() < end);
    document.getElementById('p').style.width = Date.now() % 100 + 'px'; }, 1)</script>";

fn status<T>(answer: Result<T, Error>) -> Status {
    answer.err().expect("an error").status()
}

#[test]
fn one_view_many_threads() {
    let view = View::threaded(options()).unwrap();
    view.load_folder(page(), "index.html").unwrap();
    std::thread::scope(|threads| {
        for n in 0..4u32 {
            let view = &view;
            threads.spawn(move || {
                let mut picture = Picture::new();
                for i in 0..100 {
                    view.resize(300 + n * 10 + i, 300, 1.0).unwrap();
                    view.pointer_move(i as f32, 130.0, Mods::NONE).unwrap();
                    view.refresh(&mut picture).unwrap();
                    drop(view.acquire(0).unwrap());
                    while view.poll().unwrap().is_some() {}
                }
            });
        }
    });
    view.wait_idle(LONG).unwrap();
}

#[test]
fn dropped_in_the_middle_of_a_frame() {
    for i in 0..5 {
        let wakes = Arc::new(AtomicUsize::new(0));
        let count = wakes.clone();
        let wake = move || {
            count.fetch_add(1, Ordering::SeqCst);
        };
        let view = View::threaded(ViewOptions { wake: Some(Box::new(wake)), ..options() }).unwrap();
        view.load_html(BUSY).unwrap();
        std::thread::sleep(Duration::from_millis(i * 90));
        let start = Instant::now();
        drop(view);
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(Arc::strong_count(&wakes), 1, "the wake is let go with its view");
        let told = wakes.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(wakes.load(Ordering::SeqCst), told, "no wake after the end");
    }
}

#[test]
fn a_panic_in_the_wake_stops_there() {
    on_a_deep_stack(|| {
        let wake = || panic!("a wake of the test's that panics");
        let view = View::new(ViewOptions { wake: Some(Box::new(wake)), ..options() }).unwrap();
        view.load_html("<p>still here").unwrap();
        view.wait_idle(LONG).unwrap();
    });
    let wake = || panic!("a wake of the test's that panics, on the page's thread");
    let view = View::threaded(ViewOptions { wake: Some(Box::new(wake)), ..options() }).unwrap();
    view.load_html("<p>still here").unwrap();
    view.wait_idle(LONG).unwrap();
}

#[test]
fn from_inside_its_own_wake() {
    let slot: Arc<Mutex<Option<ThreadedView>>> = Arc::default();
    let (own, answers) = (Arc::downgrade(&slot), Arc::new(Mutex::new(Vec::new())));
    let (told, done) = (answers.clone(), Arc::new(AtomicBool::new(false)));
    let (at_the_end, over) = (Over(done.clone()), done);
    let wake = move || {
        let _ = &at_the_end;
        // (The test holds the slot while it makes the view: this waits for it.)
        if let Some(view) = own.upgrade().and_then(|slot| slot.lock().unwrap().take()) {
            told.lock().unwrap().extend([status(view.close()), status(view.wait_idle(LONG))]);
            drop(view);
        }
    };
    let mut slot_held = slot.lock().unwrap();
    let view = View::threaded(ViewOptions { wake: Some(Box::new(wake)), ..options() }).unwrap();
    view.load_html("<p>gone soon").unwrap();
    *slot_held = Some(view);
    drop(slot_held);
    let start = Instant::now();
    while !over.load(Ordering::SeqCst) {
        assert!(start.elapsed() < LONG, "the view dropped in its wake did not end");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(*answers.lock().unwrap(), [Status::Busy, Status::Busy]);
}

/// Tells when the wake that owns it is let go.
struct Over(Arc<AtomicBool>);

impl Drop for Over {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn pictures_held() {
    let view = View::threaded(options()).unwrap();
    assert!(view.acquire(0).unwrap().is_none(), "no picture before the first page");
    view.load_html("<style>html{background:#ff8000}</style>").unwrap();
    view.wait_idle(LONG).unwrap();
    let mut held: Vec<_> = (0..4).map(|_| view.acquire(0).unwrap().unwrap()).collect();
    assert_eq!(status(view.acquire(0)), Status::TooMany);
    held.truncate(1);
    let first = held.remove(0);
    assert!(view.acquire(first.frame().number).unwrap().is_none(), "none newer");
    view.load_html("<style>html{background:#00ff00}</style>").unwrap();
    view.wait_idle(LONG).unwrap();
    let second = view.acquire(first.frame().number).unwrap().unwrap();
    drop(view);
    assert_eq!((&first.pixels()[..4], &second.pixels()[..4]), (&[0x00, 0x80, 0xff, 0xff][..], &[0x00, 0xff, 0x00, 0xff][..]));
    std::thread::spawn(move || drop(first)).join().unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn a_surface_the_system_reads() {
    use std::ffi::c_void;

    #[link(name = "IOSurface", kind = "framework")]
    unsafe extern "C" {
        fn IOSurfaceGetWidth(surface: *mut c_void) -> usize;
        fn IOSurfaceLock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceUnlock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceGetBaseAddress(surface: *mut c_void) -> *const [u8; 4];
    }

    let view = View::threaded(ViewOptions { width: 64, height: 32, scale: 2.0, ..options() }).unwrap();
    view.load_html("<style>html{background:#ff8000}</style>").unwrap();
    view.wait_idle(LONG).unwrap();
    let surface = view.acquire_surface(0).unwrap().unwrap();
    // SAFETY: a surface that lives as long as `surface`, locked while it is read.
    let (width, pixel) = unsafe {
        assert_eq!(IOSurfaceLock(surface.as_ptr(), 1, std::ptr::null_mut()), 0);
        let pixel = *IOSurfaceGetBaseAddress(surface.as_ptr());
        IOSurfaceUnlock(surface.as_ptr(), 1, std::ptr::null_mut());
        (IOSurfaceGetWidth(surface.as_ptr()), pixel)
    };
    assert_eq!((width, surface.frame().width, pixel), (128, 128, [0x00, 0x80, 0xff, 0xff]));
}

#[test]
fn arguments_that_make_no_sense() {
    assert_eq!(status(View::threaded(ViewOptions { width: 0, ..options() })), Status::InvalidArgument);
    assert_eq!(status(View::threaded(ViewOptions { scale: f32::NAN, ..options() })), Status::InvalidArgument);
    let view = View::threaded(options()).unwrap();
    assert_eq!(status(view.load_folder("/tmp", "a\0b")), Status::InvalidArgument);
    assert_eq!(status(view.post("{")), Status::InvalidArgument);
    assert_eq!(status(view.compose("é", 1..2)), Status::InvalidArgument);
    assert_eq!(status(view.pointer_move(f32::NAN, 0.0, Mods::NONE)), Status::InvalidArgument);
    assert_eq!(status(view.key(KeyAction::Down, 1, Mods::NONE, None)), Status::InvalidArgument);
    view.key(KeyAction::Down, "NoSuchKey", Mods::NONE, None).unwrap();
    assert_eq!(status(lilyframe_embed::init(&Library::default())), Status::AlreadySet);
    assert!(lilyframe_embed::machine().unwrap().scripts);
    assert!(!lilyframe_embed::version().unwrap().is_empty());
}

#[test]
fn a_wake_that_owns_nothing_of_its_view() {
    // The usual application: the wake has a weak handle at most, and dropping the last strong one ends the view here.
    let view = Arc::new_cyclic(|own: &Weak<ThreadedView>| {
        let own = own.clone();
        let wake = move || drop(own.upgrade().map(|view| view.poll()));
        View::threaded(ViewOptions { wake: Some(Box::new(wake)), ..options() }).unwrap()
    });
    view.load_folder(page(), "index.html").unwrap();
    view.wait_idle(LONG).unwrap();
}
