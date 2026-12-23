//! A page whose logic is Froglet (src/froglet.rs, docs/froglet-page-logic.md): the counter of
//! examples/FrogletPageLogic, its logic.flet built by Froglet's compiler to a native library, run through the host's
//! scripts as a JS world is: its start shows the first state, a click (a press and a release on the button) counts, a
//! press and a release on two buttons click neither, the timer ticks, the console and the messages to the host are
//! heard, and the effects change the page's text and attributes.
//!
//! The library: `LFH_FROGLET_LIB` (a logic.dll/.dylib/.so built from the example), else built here with `FROG_CLI`
//! (`frog`, the C# repository's Tools/FrogCli, with a C compiler on PATH: `frog build --lib … --cc gcc`); skipped
//! without either. With `LFH_JSBRIDGE` too, the JS twin (examples/FrogletPageLogic/js-twin) is timed beside it: the cost
//! of one click from the event to the DOM's changes, in each (`--nocapture` shows it).

use lilyframe_host::froglet::FrogletWorld;
use lilyframe_host::scripts::{JsWorld, Scripts};
use lilyframe_host::view::ViewOptions;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// Froglet's ABI: one runtime of a library at a time, so these tests take turns.
static ONE_RUNTIME: Mutex<()> = Mutex::new(());

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/FrogletPageLogic")
}

fn library() -> Option<PathBuf> {
    if let Some(lib) = std::env::var_os("LFH_FROGLET_LIB") {
        return Some(PathBuf::from(lib));
    }
    let frog = std::env::var_os("FROG_CLI")?;
    let out = std::env::temp_dir().join(format!("lfh-froglet-logic-{}", std::process::id()));
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let lib = out.join(format!("{}logic.{ext}", if cfg!(windows) { "" } else { "lib" }));
    static BUILT: Mutex<bool> = Mutex::new(false);
    let mut built = BUILT.lock().unwrap_or_else(|e| e.into_inner());
    if !*built {
        let status = std::process::Command::new(frog)
            .arg("build")
            .arg("--lib")
            .arg(example().join("site/logic.flet"))
            .arg("-o")
            .arg(&out)
            .args(["--cc", &std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into())])
            .status()
            .expect("frog runs");
        assert!(status.success(), "frog build --lib failed");
        *built = true;
    }
    Some(lib)
}

/// The page's index of the text node that reads `text`.
fn node_reading(view: &lilyframe_host::view::View, text: &str) -> usize {
    view.page.nodes.iter().position(|n| n.text.as_deref() == Some(text)).unwrap_or_else(|| panic!("no node reads {text:?}"))
}

fn page_has(view: &lilyframe_host::view::View, text: &str) -> bool {
    view.page.nodes.iter().any(|n| n.text.as_deref() == Some(text))
}

fn click(scripts: &mut Scripts, world: &mut dyn JsWorld, view: &mut lilyframe_host::view::View, down: usize, up: usize) {
    scripts.pointer_input(world, view, "down", Some(down), (10.0, 10.0), 0, 0, (0.0, 0.0));
    scripts.pointer_input(world, view, "up", Some(up), (10.0, 10.0), 0, 0, (0.0, 0.0));
}

#[test]
fn the_counter_page_runs_its_froglet_logic() {
    let Some(lib) = library() else {
        eprintln!("LFH_FROGLET_LIB and FROG_CLI not set: skipped");
        return;
    };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let site = example().join("site");
    let mut opened = lilyframe_host::open_site(&site.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let dom = opened.dom.take().expect("the page has a script: its DOM is kept");
    let script = lilyframe_host::froglet::script_of(&dom.document).unwrap().expect("the page names its Froglet logic");
    assert_eq!(script.prefix, "logic");
    let mut world = FrogletWorld::open(&lib, &script.prefix).expect("the library loads");
    // (One runtime at a time: a second world of the same library is refused, not made.)
    assert!(FrogletWorld::open(&lib, &script.prefix).err().unwrap().contains("one runtime at a time"));
    let view = &mut opened.view;
    let mut scripts = Scripts::start_with(&mut world, view, &dom, &[], (400.0, 300.0), opened.live.take());
    assert!(page_has(view, "Count: 0") && page_has(view, "Froglet logic running"), "start showed the first state");
    assert!(scripts.messages().iter().any(|(l, t)| l == "log" && t == "froglet: the counter page started"), "{:?}", scripts.messages());
    assert_eq!(world.sent(), [("ready".to_string(), "counter".to_string())]);

    // A press and a release on "Add one": a click on the button, whose data-on-click is "increment".
    let add = node_reading(view, "Add one");
    click(&mut scripts, &mut world, view, add, add);
    assert!(page_has(view, "Count: 1"), "the click counted");
    // A press on "Add one" released on "Reset": the click goes to what both share (the row), which names no handler.
    let reset = node_reading(view, "Reset");
    let skipped = world.stats().skipped;
    click(&mut scripts, &mut world, view, add, reset);
    assert!(page_has(view, "Count: 1") && world.stats().skipped > skipped, "no button was clicked");
    for _ in 0..4 {
        click(&mut scripts, &mut world, view, add, add);
    }
    assert!(page_has(view, "Count: 5"));
    assert_eq!(world.sent().last(), Some(&("milestone".to_string(), "5".to_string())), "every fifth sends a message");

    // Reset: the count back to 0, the button disabled again (an attribute the logic sets), the console told whence.
    click(&mut scripts, &mut world, view, reset, reset);
    assert!(page_has(view, "Count: 0"));
    assert!(scripts.messages().iter().any(|(_, t)| t == "froglet: reset from reset"), "{:?}", scripts.messages());

    // A message from the host: `message("message", payload)`.
    scripts.call_function(&mut world, view, "__lily_message", "hello");
    assert!(scripts.messages().iter().any(|(_, t)| t == "froglet: message message hello"));

    // The clock: a repeating timer of a second, pumped by the frames.
    let started = Instant::now();
    while !page_has(view, "1 s") && started.elapsed().as_secs() < 5 {
        scripts.frame(&mut world, view);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(page_has(view, "1 s"), "the timer ticked");
    let stats = world.stats();
    eprintln!(
        "froglet: library loaded in {:?}, runtime made in {:?}; {} calls in {:?} ({:.0} ns a call), {} events without a handler",
        stats.load,
        stats.create,
        stats.calls,
        stats.time,
        stats.time.as_nanos() as f64 / stats.calls.max(1) as f64,
        stats.skipped
    );
    drop(scripts);
    drop(world);
    // The runtime released with its world: a page can have it again.
    drop(FrogletWorld::open(&lib, "logic").expect("the runtime is free again"));
}

/// The refusals: a library that is not there, a prefix it does not export.
#[test]
fn a_library_without_the_logic_is_refused_by_name() {
    let Some(lib) = library() else {
        eprintln!("LFH_FROGLET_LIB and FROG_CLI not set: skipped");
        return;
    };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let e = FrogletWorld::open(&lib, "other").err().unwrap();
    assert!(e.contains("has no other_abi_version"), "{e}");
}

const CLICKS: u32 = 20_000;

/// One click's cost from the event to the DOM's changes (`__lily_event` then `__lily_mutations`), the world called
/// directly: the Froglet library, and the JS twin when the bridge is there. Prints; asserts only that both counted.
#[test]
fn a_click_costs_this_much_in_froglet_and_in_js() {
    let Some(lib) = library() else {
        eprintln!("LFH_FROGLET_LIB and FROG_CLI not set: skipped");
        return;
    };
    let _turn = ONE_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    let froglet = {
        let mut opened =
            lilyframe_host::open_site(&example().join("site").to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
        let dom = opened.dom.take().unwrap();
        let started = Instant::now();
        let mut world = FrogletWorld::open(&lib, "logic").unwrap();
        let scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
        let start = started.elapsed();
        drop(scripts);
        let button = element_with_id(&dom.document, "increment");
        let event = format!("{{\"target\":{button},\"type\":\"click\",\"class\":\"mouse\"}}");
        let t = Instant::now();
        let mut last = String::new();
        for _ in 0..CLICKS {
            world.call("__lily_event", &event).unwrap();
            last = world.call("__lily_mutations", "").unwrap();
        }
        let each = t.elapsed().as_nanos() as f64 / CLICKS as f64;
        assert!(last.contains(&format!("Count: {CLICKS}")), "{last}");
        let ffi = world.stats();
        eprintln!(
            "froglet: start {:?} (load {:?}, runtime {:?}); a click {each:.0} ns, of which in the library {:.0} ns",
            start,
            ffi.load,
            ffi.create,
            (ffi.time.as_nanos() as f64) / ffi.calls as f64
        );
        each
    };
    let Ok(bridge) = std::env::var("LFH_JSBRIDGE") else {
        eprintln!("LFH_JSBRIDGE not set: the JS twin not timed");
        return;
    };
    let mut opened =
        lilyframe_host::open_site(&example().join("js-twin").to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let dom = opened.dom.take().unwrap();
    let api = lilyframe_host::jsbridge::load(Path::new(&bridge)).expect("the bridge");
    let started = Instant::now();
    let mut world = lilyframe_host::jsbridge::World::open(api, "", None).expect("a world");
    let scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let start = started.elapsed();
    drop(scripts);
    let button = element_with_id(&dom.document, "increment");
    let event = format!(
        "{{\"target\":{button},\"type\":\"click\",\"class\":\"mouse\",\"bubbles\":true,\"cancelable\":true,\"init\":{{\"button\":0,\"detail\":1}}}}"
    );
    let t = Instant::now();
    let mut last = String::new();
    for _ in 0..CLICKS {
        world.call("__lily_event", &event).unwrap();
        world.run_jobs().unwrap();
        last = world.call("__lily_mutations", "").unwrap();
    }
    let each = t.elapsed().as_nanos() as f64 / CLICKS as f64;
    assert!(last.contains(&format!("Count: {CLICKS}")), "{last}");
    eprintln!("js twin: start {start:?}; a click {each:.0} ns ({:.1} times Froglet's)", each / froglet);
}

/// The element id of the element whose `id` attribute is `id`, in the `__lily_load` tree.
fn element_with_id(document: &str, id: &str) -> i64 {
    let needle = format!("\"id\":{}", lilyframe_host::json::quote(id));
    let at = document.find(&needle).unwrap_or_else(|| panic!("no element with the id {id}"));
    let open = document[..at].rfind("{\"i\":").expect("its element");
    let digits: String = document[open + 5..].chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
    digits.parse().unwrap()
}
