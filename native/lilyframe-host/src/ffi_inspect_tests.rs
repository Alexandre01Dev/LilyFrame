//! Part 4 of the C ABI as a host calls it: an inspector started, served and stopped; an agent answered with the window
//! closed, its highlight handed back as overlay items; pick mode; the reader table; and the checks every call makes.

use super::*;
use crate::inspect::NodeRef;
use crate::inspect::document::key_of;
use crate::inspect::document::tests::{Doc, sample};
use crate::inspect_agent::AgentClient;
use crate::json::{self, Json};
use std::ffi::CString;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// A FrogLight that is not there: a window asked for fails to start, nothing is spawned.
const NO_FROGLIGHT: &CStr = c"/nonexistent/lilyframe/froglight";

/// The tests that free an inspector check its address is refused afterwards: run one at a time, so that another
/// test's inspector is never given the address freed meanwhile.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lfh-inspect-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Options with the strings they point to.
struct Options {
    raw: LfhInspectOptions,
    _strings: Vec<CString>,
}

fn options(dir: &std::path::Path) -> Options {
    let strings = vec![
        CString::new("FFI embedder").unwrap(),
        CString::new("Settings").unwrap(),
        CString::new(dir.to_string_lossy().into_owned()).unwrap(),
    ];
    let raw = LfhInspectOptions {
        size: size_of::<LfhInspectOptions>() as u32,
        flags: LFH_INSPECT_STILL,
        port: 0,
        reserved0: 0,
        host: strings[0].as_ptr(),
        title: strings[1].as_ptr(),
        url: std::ptr::null(),
        info_folder: strings[2].as_ptr(),
        froglight: NO_FROGLIGHT.as_ptr(),
        window_width: 0,
        window_height: 0,
        reader: std::ptr::null(),
        reserved: [std::ptr::null_mut(); 4],
    };
    Options { raw, _strings: strings }
}

fn start(o: &Options) -> *mut LfhInspector {
    let mut out = std::ptr::null_mut();
    assert_eq!(unsafe { lfh_inspect_start(HOST_ABI_VERSION, &o.raw, &mut out) }, LFH_OK);
    assert!(is_inspecting(out));
    out
}

/// The frame as the embed tests draw: bounds (100, 50, 800, 600) at zoom 2, the button at [134, 84, 160, 48].
fn frame_in() -> LfhInspectOverlay {
    LfhInspectOverlay { x: 100.0, y: 50.0, width: 800.0, height: 600.0, zoom: 2.0, scale: 2.0, frame_ms: 4.0, ..Default::default() }
}

fn frame(inspector: *mut LfhInspector, host: *const LfhHost, doc: Option<&Doc>) -> LfhInspectOverlay {
    let mut f = frame_in();
    let document = doc.map_or(std::ptr::null_mut(), |d| d.ptr);
    assert_eq!(unsafe { lfh_inspect_frame(inspector, host, document, &mut f) }, LFH_OK);
    f
}

fn items(f: &LfhInspectOverlay) -> &[Item] {
    if f.item_count == 0 {
        return &[];
    }
    // SAFETY: valid until the next frame, which the caller does not make while it reads them.
    unsafe { std::slice::from_raw_parts(f.items, f.item_count as usize) }
}

fn string(inspector: *mut LfhInspector, f: unsafe extern "C" fn(*mut LfhInspector, *mut c_char, u32, *mut u32) -> u32) -> String {
    let mut length = 0;
    assert_eq!(unsafe { f(inspector, std::ptr::null_mut(), 0, &mut length) }, LFH_BUFFER_TOO_SMALL);
    let mut buffer = vec![0u8; length as usize + 1];
    assert_eq!(unsafe { f(inspector, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut length) }, LFH_OK);
    buffer.truncate(length as usize);
    String::from_utf8(buffer).unwrap()
}

/// A connection to the endpoint, made on a thread of its own while the host's frames run.
struct Client {
    client: AgentClient,
    got: Receiver<Option<String>>,
    seen: Vec<String>,
}

impl Client {
    fn connect(inspector: *mut LfhInspector, doc: Option<&Doc>, name: &str) -> Client {
        let (tx, got) = channel();
        let url = format!("{}&name={name}", string(inspector, lfh_inspect_url));
        let joined = std::thread::spawn(move || {
            AgentClient::connect(&url, move |m| {
                let _ = tx.send(m);
            })
        });
        let until = Instant::now() + Duration::from_secs(5);
        while !joined.is_finished() {
            assert!(Instant::now() < until, "connected");
            frame(inspector, std::ptr::null(), doc);
            std::thread::sleep(Duration::from_millis(2));
        }
        Client { client: joined.join().unwrap().expect("connected"), got, seen: Vec::new() }
    }

    fn wait(&mut self, inspector: *mut LfhInspector, doc: Option<&Doc>, wanted: &str) -> String {
        for _ in 0..400 {
            frame(inspector, std::ptr::null(), doc);
            while let Ok(m) = self.got.try_recv() {
                if let Some(m) = m {
                    self.seen.push(m);
                }
            }
            if let Some(m) = self.seen.iter().find(|m| m.contains(wanted)) {
                return m.clone();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no message with {wanted} in {:?}", self.seen);
    }

    fn ask(&mut self, inspector: *mut LfhInspector, doc: Option<&Doc>, id: u32, request: &str) -> Json {
        let text = request.replacen('{', &format!("{{\"id\":{id},"), 1);
        self.client.send(&format!("[{text}]")).unwrap();
        let answer = self.wait(inspector, doc, &format!("\"id\":{id},"));
        let all = json::parse(&answer).unwrap();
        all.array().iter().find(|a| a.get("id").and_then(Json::num) == Some(f64::from(id))).cloned().unwrap()
    }
}

#[test]
fn started_it_serves_writes_agent_json_and_a_stop_frees_it() {
    let _serial = serial();
    let dir = folder("serve");
    let o = options(&dir);
    let inspector = start(&o);
    let url = string(inspector, lfh_inspect_url);
    assert!(url.starts_with("ws://127.0.0.1:") && url.contains("/inspector?token="), "{url}");
    assert_eq!(string(inspector, lfh_inspect_window_url), format!("{url}&name=window"));
    let info = PathBuf::from(string(inspector, lfh_inspect_info_file));
    assert!(info.starts_with(&dir), "{}", info.display());
    assert!(std::fs::read_to_string(&info).unwrap().contains(&url));
    // A frame with nothing connected and no document: nothing to draw, nothing answered.
    let f = frame(inspector, std::ptr::null(), None);
    assert_eq!((f.flags, f.item_count, f.answered, f.agents), (0, 0, 0, 0));
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    assert!(!is_inspecting(inspector));
    assert!(!info.exists(), "agent.json goes with its endpoint");
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_INVALID_ARGUMENT, "a freed handle is refused, never read");
    let mut length = 0;
    assert_eq!(unsafe { lfh_inspect_url(inspector, std::ptr::null_mut(), 0, &mut length) }, LFH_INVALID_ARGUMENT);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn no_info_writes_no_agent_json() {
    let _serial = serial();
    let dir = folder("noinfo");
    let mut o = options(&dir);
    o.raw.flags |= LFH_INSPECT_NO_INFO;
    let inspector = start(&o);
    assert_eq!(string(inspector, lfh_inspect_info_file), "");
    assert!(!dir.join("agent.json").exists());
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    let _ = std::fs::remove_dir_all(dir);
}

/// The inspector closed (no window ever opened): an agent is answered, and its highlight comes back as the overlay's
/// draw items, in the host's coordinates.
#[test]
fn an_agent_is_answered_with_the_window_closed_and_its_highlight_is_drawn_by_the_host() {
    let _serial = serial();
    let doc = sample();
    let dir = folder("agent");
    let inspector = start(&options(&dir));
    let mut agent = Client::connect(inspector, Some(&doc), "bridge");
    let hello = agent.ask(inspector, Some(&doc), 1, r#"{"op":"hello"}"#);
    let hello = hello.get("result").unwrap();
    assert_eq!(hello.get("document").and_then(Json::boolean), Some(true));
    assert_eq!(hello.get("host").and_then(Json::str), Some("FFI embedder"));
    let f = frame(inspector, std::ptr::null(), Some(&doc));
    assert_eq!((f.agents, f.flags & LFH_INSPECT_WINDOW), (1, 0));
    // The tree, read through the core this library links.
    let root = agent.ask(inspector, Some(&doc), 2, r#"{"op":"tree.root"}"#);
    assert!(json::stringify(&root).contains("Window"), "{}", json::stringify(&root));
    let button = NodeRef::Core(key_of(doc.ids[2])).name();
    agent.ask(inspector, Some(&doc), 3, &format!(r#"{{"op":"overlay.highlight","node":"{button}"}}"#));
    let f = frame(inspector, std::ptr::null(), Some(&doc));
    let drawn = items(&f);
    assert!(drawn.iter().any(|i| i.rect == Rect::new(134.0, 84.0, 160.0, 48.0)), "{drawn:?}");
    // Its clips are the frame's, each item's index into them (or none).
    let clips = f.clip_count as i32;
    assert!(drawn.iter().all(|i| i.clip < clips), "{drawn:?}");
    // The highlight cleared, nothing more is drawn.
    agent.ask(inspector, Some(&doc), 4, r#"{"op":"overlay.highlight"}"#);
    let f = frame(inspector, std::ptr::null(), Some(&doc));
    assert_eq!(f.item_count, 0, "{:?}", items(&f));
    drop(agent);
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pick_mode_takes_the_pointer_through_the_abi() {
    let _serial = serial();
    let doc = sample();
    let dir = folder("pick");
    let inspector = start(&options(&dir));
    let mut taken = 9;
    assert_eq!(unsafe { lfh_inspect_pointer(inspector, doc.ptr, 214.0, 108.0, 1, &mut taken) }, LFH_OK);
    assert_eq!(taken, 0, "not the inspector's while not picking");
    assert_eq!(unsafe { lfh_inspect_set_pick(inspector, 1) }, LFH_OK);
    assert_ne!(frame(inspector, std::ptr::null(), Some(&doc)).flags & LFH_INSPECT_PICKING, 0);
    assert_eq!(unsafe { lfh_inspect_pointer(inspector, doc.ptr, 214.0, 108.0, 0, &mut taken) }, LFH_OK);
    assert_eq!(taken, 1);
    // The hover shows over the button.
    let f = frame(inspector, std::ptr::null(), Some(&doc));
    assert!(items(&f).iter().any(|i| i.rect == Rect::new(134.0, 84.0, 160.0, 48.0)), "{:?}", items(&f));
    assert_eq!(unsafe { lfh_inspect_pointer(inspector, doc.ptr, 214.0, 108.0, 1, &mut taken) }, LFH_OK);
    assert_eq!(taken, 1);
    assert_eq!(frame(inspector, std::ptr::null(), Some(&doc)).flags & LFH_INSPECT_PICKING, 0, "a press ends pick mode");
    // No document: not taken.
    assert_eq!(unsafe { lfh_inspect_set_pick(inspector, 1) }, LFH_OK);
    assert_eq!(unsafe { lfh_inspect_pointer(inspector, std::ptr::null_mut(), 214.0, 108.0, 1, &mut taken) }, LFH_OK);
    assert_eq!(taken, 0);
    assert_eq!(unsafe { lfh_inspect_close_window(inspector) }, LFH_OK);
    assert_eq!(frame(inspector, std::ptr::null(), Some(&doc)).flags & LFH_INSPECT_PICKING, 0, "closing ends pick mode");
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_window_that_cannot_start_is_said_so() {
    let _serial = serial();
    let doc = sample();
    let dir = folder("nowindow");
    let mut o = options(&dir);
    // Asked at start: nothing started.
    o.raw.flags |= LFH_INSPECT_OPEN_WINDOW;
    let mut out = 1usize as *mut LfhInspector;
    assert_eq!(unsafe { lfh_inspect_start(HOST_ABI_VERSION, &o.raw, &mut out) }, LFH_OPEN_FAILED);
    assert!(out.is_null());
    o.raw.flags &= !LFH_INSPECT_OPEN_WINDOW;
    let inspector = start(&o);
    assert_eq!(unsafe { lfh_inspect_open_window(inspector) }, LFH_OPEN_FAILED);
    // Asked by an agent: the frame says so.
    let agent = Client::connect(inspector, Some(&doc), "bridge");
    agent.client.send(r#"[{"id":1,"op":"open"}]"#).unwrap();
    let mut failed = false;
    for _ in 0..400 {
        if frame(inspector, std::ptr::null(), Some(&doc)).flags & LFH_INSPECT_OPEN_FAILED != 0 {
            failed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(failed, "the frame says the window could not start");
    drop(agent);
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    let _ = std::fs::remove_dir_all(dir);
}

/// A host that loaded a lilyframe_ui of its own hands its functions over; this test hands the linked ones, as such a
/// host would its library's.
#[test]
fn a_reader_table_is_taken_checked_and_used() {
    let _serial = serial();
    let doc = sample();
    let dir = folder("reader");
    unsafe extern "C" fn other_abi() -> u32 {
        core::DOCUMENT_ABI + 1
    }
    let cast = |f: *const ()| -> LfhCoreFunction {
        // SAFETY: a function's address, given back as a function pointer of another signature (as a C host casts).
        Some(unsafe { std::mem::transmute::<*const (), unsafe extern "C" fn()>(f) })
    };
    let reader = LfhDocumentReader {
        size: size_of::<LfhDocumentReader>() as u32,
        reserved0: 0,
        abi_version: cast(core::lf_ui_document_abi_version as *const ()),
        read_tree: cast(core::lf_ui_document_read_tree as *const ()),
        read_boxes: cast(core::lf_ui_document_read_boxes as *const ()),
        read_styles: cast(core::lf_ui_document_read_styles as *const ()),
        hit_test: cast(core::lf_ui_document_hit_test as *const ()),
        read_paint: cast(core::lf_ui_document_read_paint as *const ()),
    };
    let mut o = options(&dir);
    let mut out = std::ptr::null_mut();
    // A function missing, a short table: refused.
    let missing = LfhDocumentReader { hit_test: None, ..reader };
    o.raw.reader = &missing;
    assert_eq!(unsafe { lfh_inspect_start(HOST_ABI_VERSION, &o.raw, &mut out) }, LFH_INVALID_ARGUMENT);
    let short = LfhDocumentReader { size: 8, ..reader };
    o.raw.reader = &short;
    assert_eq!(unsafe { lfh_inspect_start(HOST_ABI_VERSION, &o.raw, &mut out) }, LFH_INVALID_ARGUMENT);
    // Another document ABI: refused.
    let other = LfhDocumentReader { abi_version: cast(other_abi as *const ()), ..reader };
    o.raw.reader = &other;
    assert_eq!(unsafe { lfh_inspect_start(HOST_ABI_VERSION, &o.raw, &mut out) }, LFH_ABI_MISMATCH);
    assert!(out.is_null());
    // The core's own: taken, and the document read through it.
    o.raw.reader = &reader;
    let inspector = start(&o);
    let mut agent = Client::connect(inspector, Some(&doc), "bridge");
    let button = NodeRef::Core(key_of(doc.ids[2])).name();
    let described = agent.ask(inspector, Some(&doc), 1, &format!(r#"{{"op":"node.describe","node":"{button}"}}"#));
    let text = json::stringify(&described);
    assert!(text.contains("Apply") && text.contains("\"result\""), "{text}");
    let hit = agent.ask(inspector, Some(&doc), 2, r#"{"op":"paint.at","x":214,"y":108}"#);
    assert!(json::stringify(&hit).contains(&button), "{}", json::stringify(&hit));
    drop(agent);
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bad_arguments_are_refused_and_nothing_starts() {
    let _serial = serial();
    let dir = folder("bad");
    let o = options(&dir);
    let mut out = 1usize as *mut LfhInspector;
    assert_eq!(unsafe { lfh_inspect_start(HOST_ABI_VERSION, &o.raw, std::ptr::null_mut()) }, LFH_INVALID_ARGUMENT);
    assert_eq!(unsafe { lfh_inspect_start(HOST_ABI_VERSION + 1, &o.raw, &mut out) }, LFH_ABI_MISMATCH);
    assert!(out.is_null(), "out is cleared first");
    assert_eq!(unsafe { lfh_inspect_start(HOST_ABI_VERSION, std::ptr::null(), &mut out) }, LFH_INVALID_ARGUMENT);
    let bad = |change: &dyn Fn(&mut LfhInspectOptions)| {
        let mut o = options(&dir);
        change(&mut o.raw);
        let mut out = std::ptr::null_mut();
        let status = unsafe { lfh_inspect_start(HOST_ABI_VERSION, &o.raw, &mut out) };
        assert!(out.is_null());
        status
    };
    assert_eq!(bad(&|o| o.size = 16), LFH_INVALID_ARGUMENT);
    assert_eq!(bad(&|o| o.flags = 1 << 9), LFH_INVALID_ARGUMENT);
    assert_eq!(bad(&|o| o.port = 70_000), LFH_INVALID_ARGUMENT);
    assert_eq!(bad(&|o| o.reserved[2] = 8usize as *mut c_void), LFH_INVALID_ARGUMENT);
    static NOT_UTF8: [u8; 3] = [0xFF, 0xFE, 0];
    assert_eq!(bad(&|o| o.title = NOT_UTF8.as_ptr().cast()), LFH_INVALID_ARGUMENT);
    // A port taken.
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = u32::from(held.local_addr().unwrap().port());
    assert_eq!(bad(&|o| o.port = port), LFH_OPEN_FAILED);
    // On a started inspector.
    let inspector = start(&o);
    let mut f = frame_in();
    assert_eq!(unsafe { lfh_inspect_frame(inspector, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut()) }, LFH_INVALID_ARGUMENT);
    f.size = 8;
    assert_eq!(unsafe { lfh_inspect_frame(inspector, std::ptr::null(), std::ptr::null_mut(), &mut f) }, LFH_INVALID_ARGUMENT);
    let mut short_host = LfhHost::new();
    short_host.size = 8;
    let mut f = frame_in();
    assert_eq!(unsafe { lfh_inspect_frame(inspector, &short_host, std::ptr::null_mut(), &mut f) }, LFH_INVALID_ARGUMENT);
    assert_eq!(unsafe { lfh_inspect_frame(std::ptr::null_mut(), std::ptr::null(), std::ptr::null_mut(), &mut f) }, LFH_INVALID_ARGUMENT);
    let forged = 0x1000usize as *mut LfhInspector;
    assert_eq!(unsafe { lfh_inspect_frame(forged, std::ptr::null(), std::ptr::null_mut(), &mut f) }, LFH_INVALID_ARGUMENT);
    assert_eq!(unsafe { lfh_inspect_pointer(inspector, std::ptr::null_mut(), 0.0, 0.0, 0, std::ptr::null_mut()) }, LFH_INVALID_ARGUMENT);
    let mut length = 0;
    assert_eq!(unsafe { lfh_inspect_url(inspector, std::ptr::null_mut(), 4, &mut length) }, LFH_INVALID_ARGUMENT);
    assert_eq!(unsafe { lfh_inspect_url(inspector, std::ptr::null_mut(), 0, std::ptr::null_mut()) }, LFH_INVALID_ARGUMENT);
    // A buffer one byte short of the NUL: the length, nothing written.
    let url = string(inspector, lfh_inspect_url);
    let mut buffer = vec![b'#'; url.len()];
    assert_eq!(unsafe { lfh_inspect_url(inspector, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut length) }, LFH_BUFFER_TOO_SMALL);
    assert_eq!(length as usize, url.len());
    assert!(buffer.iter().all(|&b| b == b'#'));
    // Odd numbers in a frame are taken as the embed session takes them (no panic, nothing drawn outside).
    let mut f = LfhInspectOverlay { x: f32::NAN, y: f32::INFINITY, width: -5.0, height: f32::NAN, zoom: f32::NAN, scale: -1.0, frame_ms: f64::NAN, ..Default::default() };
    assert_eq!(unsafe { lfh_inspect_frame(inspector, std::ptr::null(), std::ptr::null_mut(), &mut f) }, LFH_OK);
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    drop(held);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn another_thread_is_refused() {
    let _serial = serial();
    let dir = folder("thread");
    let inspector = start(&options(&dir));
    let address = inspector as usize;
    let statuses = std::thread::spawn(move || {
        let inspector = address as *mut LfhInspector;
        let mut f = LfhInspectOverlay::default();
        let mut length = 0;
        unsafe {
            [
                lfh_inspect_frame(inspector, std::ptr::null(), std::ptr::null_mut(), &mut f),
                lfh_inspect_url(inspector, std::ptr::null_mut(), 0, &mut length),
                lfh_inspect_set_pick(inspector, 1),
                lfh_inspect_stop(inspector),
            ]
        }
    })
    .join()
    .unwrap();
    assert_eq!(statuses, [LFH_WRONG_THREAD; 4]);
    assert!(is_inspecting(inspector));
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    let _ = std::fs::remove_dir_all(dir);
}

thread_local! {
    static CALLED_BACK: Cell<*mut LfhInspector> = const { Cell::new(std::ptr::null_mut()) };
    static BACK_STATUSES: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A host's glyph callback that calls the inspector it is drawing for: refused as busy, and a stop from there frees it
/// when the frame ends.
unsafe extern "C" fn glyph_calling_back(_: *mut c_void, _: *const c_char, _: i32, _: u32, out: *mut LfhGlyph) -> i32 {
    let inspector = CALLED_BACK.with(Cell::get);
    let mut f = LfhInspectOverlay::default();
    let statuses = unsafe {
        [
            lfh_inspect_set_pick(inspector, 1),
            lfh_inspect_frame(inspector, std::ptr::null(), std::ptr::null_mut(), &mut f),
            lfh_inspect_stop(inspector),
        ]
    };
    BACK_STATUSES.with(|s| s.borrow_mut().extend(statuses));
    unsafe { out.write(LfhGlyph { texture: 7, width: 6.0, height: 9.0, bearing_x: 0.0, bearing_y: 8.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) }) };
    1
}

#[test]
fn a_host_callback_calling_back_is_busy_and_a_stop_from_there_waits_for_the_frame() {
    let _serial = serial();
    let doc = sample();
    let dir = folder("busy");
    let inspector = start(&options(&dir));
    let mut agent = Client::connect(inspector, Some(&doc), "bridge");
    let button = NodeRef::Core(key_of(doc.ids[2])).name();
    agent.ask(inspector, Some(&doc), 1, &format!(r#"{{"op":"overlay.highlight","node":"{button}"}}"#));
    // The highlight's tag asks the host for glyphs.
    let mut host = LfhHost::new();
    host.glyph = Some(glyph_calling_back);
    CALLED_BACK.with(|c| c.set(inspector));
    let mut f = frame_in();
    assert_eq!(unsafe { lfh_inspect_frame(inspector, &host, doc.ptr, &mut f) }, LFH_OK);
    let statuses = BACK_STATUSES.with(|s| s.take());
    assert!(!statuses.is_empty(), "the tag asked for glyphs");
    assert_eq!(&statuses[..3], &[LFH_BUSY; 3]);
    assert!(!is_inspecting(inspector), "stopped from inside the frame: freed when it ended");
    drop(agent);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_panic_caught_poisons_the_inspector_and_only_a_stop_is_taken() {
    let _serial = serial();
    let dir = folder("panic");
    let o = options(&dir);
    // In start: nothing started.
    crate::ffi::fault::arm();
    let mut out = 1usize as *mut LfhInspector;
    assert_eq!(unsafe { lfh_inspect_start(HOST_ABI_VERSION, &o.raw, &mut out) }, LFH_PANIC);
    assert!(out.is_null());
    // In a call's work: poisoned.
    let inspector = start(&o);
    crate::ffi::fault::arm();
    assert_eq!(unsafe { lfh_inspect_set_pick(inspector, 1) }, LFH_PANIC);
    assert!(!crate::ffi::fault::armed());
    let mut f = frame_in();
    assert_eq!(unsafe { lfh_inspect_frame(inspector, std::ptr::null(), std::ptr::null_mut(), &mut f) }, LFH_POISONED);
    let mut length = 0;
    assert_eq!(unsafe { lfh_inspect_url(inspector, std::ptr::null_mut(), 0, &mut length) }, LFH_POISONED);
    assert_eq!(unsafe { lfh_inspect_open_window(inspector) }, LFH_POISONED);
    // In the stop itself: caught, and the next stop frees it.
    crate::ffi::fault::arm();
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_PANIC);
    assert!(is_inspecting(inspector));
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    assert!(!is_inspecting(inspector));
    // Every other export's work, armed: caught, the inspector poisoned.
    let names = [
        "lfh_inspect_url",
        "lfh_inspect_window_url",
        "lfh_inspect_info_file",
        "lfh_inspect_frame",
        "lfh_inspect_pointer",
        "lfh_inspect_set_pick",
        "lfh_inspect_open_window",
        "lfh_inspect_close_window",
    ];
    for name in names {
        let inspector_now = start(&o);
        let status = match name {
            "lfh_inspect_url" => {
                crate::ffi::fault::arm();
                unsafe { lfh_inspect_url(inspector_now, std::ptr::null_mut(), 0, &mut 0) }
            }
            "lfh_inspect_window_url" => {
                crate::ffi::fault::arm();
                unsafe { lfh_inspect_window_url(inspector_now, std::ptr::null_mut(), 0, &mut 0) }
            }
            "lfh_inspect_info_file" => {
                crate::ffi::fault::arm();
                unsafe { lfh_inspect_info_file(inspector_now, std::ptr::null_mut(), 0, &mut 0) }
            }
            "lfh_inspect_frame" => {
                crate::ffi::fault::arm();
                unsafe { lfh_inspect_frame(inspector_now, std::ptr::null(), std::ptr::null_mut(), &mut frame_in()) }
            }
            "lfh_inspect_pointer" => {
                crate::ffi::fault::arm();
                unsafe { lfh_inspect_pointer(inspector_now, std::ptr::null_mut(), 0.0, 0.0, 0, &mut 0) }
            }
            "lfh_inspect_set_pick" => {
                crate::ffi::fault::arm();
                unsafe { lfh_inspect_set_pick(inspector_now, 0) }
            }
            "lfh_inspect_open_window" => {
                crate::ffi::fault::arm();
                unsafe { lfh_inspect_open_window(inspector_now) }
            }
            _ => {
                crate::ffi::fault::arm();
                unsafe { lfh_inspect_close_window(inspector_now) }
            }
        };
        assert_eq!(status, LFH_PANIC, "{name}");
        assert!(!crate::ffi::fault::armed(), "{name}: its work reached the fault point");
        assert_eq!(unsafe { lfh_inspect_set_pick(inspector_now, 0) }, LFH_POISONED, "{name}");
        assert_eq!(unsafe { lfh_inspect_stop(inspector_now) }, LFH_OK, "{name}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A seeded generator (xorshift).
struct Seeded(u64);

impl Seeded {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n.max(1)
    }
}

/// Requests of any op, node, numbers and shape, and some that are no JSON at all, sent over the endpoint and answered
/// through the C ABI's frames, mixed with the host's own calls (pick, pointer, frames without a document): every
/// request with an id is answered once, every call returns LFH_OK, the document is never changed.
#[test]
fn seeded_random_requests_through_the_abi_are_all_answered() {
    let _serial = serial();
    let doc = sample();
    let dir = folder("random");
    let inspector = start(&options(&dir));
    let agent = Client::connect(inspector, Some(&doc), "fuzz");
    let mut random = Seeded(0x00C0_FFEE_D0C5);
    let ops = [
        "hello", "tree.root", "tree.children", "tree.path", "overlay.highlight", "overlay.pick", "node.select",
        "node.describe", "node.query", "paint.at", "paint.highlight", "stats", "changes", "agent.context", "dock",
        "close", "open", "prefs.set", "device.get", "style.set", "undo", "bogus",
    ];
    let names: Vec<String> = doc
        .ids
        .iter()
        .map(|&id| NodeRef::Core(key_of(id)).name())
        .chain(["e3".into(), "n0".into(), "n99999999999".into(), "".into(), "n\\u0000".into()])
        .collect();
    let revision = doc.revision;
    let mut expected = std::collections::HashSet::new();
    for round in 0..300u32 {
        let op = ops[random.below(ops.len() as u64) as usize];
        let node = &names[random.below(names.len() as u64) as usize];
        let (x, y) = (random.below(1200) as f64 - 100.0, random.below(900) as f64 - 100.0);
        let text = match random.below(6) {
            0 => format!(r#"{{"id":{round},"op":"{op}"}}"#),
            1 => format!(r#"{{"id":{round},"op":"{op}","node":"{node}","x":{x},"y":{y}}}"#),
            2 => format!(
                r#"{{"id":{round},"op":"{op}","node":"{node}","on":{},"rect":[{x},{y},{},{}],"side":"window"}}"#,
                random.below(2) == 0,
                random.below(300),
                random.below(300)
            ),
            3 => format!(r#"[{{"id":{round},"op":"{op}","node":"{node}"}}]"#),
            // No request: answered or not, nothing breaks (and no id is expected).
            4 => ["", "{", "[", "null", "[1,2,3]", "{\"op\":7}", "\u{1F600}"][random.below(7) as usize].to_string(),
            _ => format!(r#"{{"id":{round},"op":"{op}","x":1e308,"y":-1e308,"node":{}}}"#, random.below(1000)),
        };
        let has_id = text.contains(&format!("\"id\":{round},"));
        if has_id {
            expected.insert(round);
        }
        agent.client.send(&text).unwrap();
        // The host's own calls in between.
        match random.below(5) {
            0 => assert_eq!(unsafe { lfh_inspect_set_pick(inspector, random.below(2) as u32) }, LFH_OK),
            1 => {
                let mut taken = 0;
                let press = random.below(2) as u32;
                assert_eq!(unsafe { lfh_inspect_pointer(inspector, doc.ptr, x as f32, y as f32, press, &mut taken) }, LFH_OK);
            }
            2 => {
                frame(inspector, std::ptr::null(), None);
            }
            _ => {
                frame(inspector, std::ptr::null(), Some(&doc));
            }
        }
    }
    // Every id answered once.
    let mut answered = std::collections::HashMap::<u32, usize>::new();
    let until = Instant::now() + Duration::from_secs(10);
    while answered.len() < expected.len() && Instant::now() < until {
        frame(inspector, std::ptr::null(), Some(&doc));
        while let Ok(m) = agent.got.try_recv() {
            let Some(m) = m else { continue };
            let Some(all) = json::parse(&m) else { continue };
            for a in all.array() {
                if let Some(id) = a.get("id").and_then(Json::num) {
                    *answered.entry(id as u32).or_default() += 1;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let missing: Vec<_> = expected.iter().filter(|id| !answered.contains_key(id)).collect();
    assert!(missing.is_empty(), "unanswered: {missing:?}");
    assert!(answered.values().all(|&n| n == 1), "answered twice: {answered:?}");
    assert_eq!(doc.revision, revision, "the document is never changed");
    let info = doc.document().tree_info().unwrap();
    assert_eq!(info.document_revision, revision);
    drop(agent);
    assert_eq!(unsafe { lfh_inspect_stop(inspector) }, LFH_OK);
    let _ = std::fs::remove_dir_all(dir);
}
