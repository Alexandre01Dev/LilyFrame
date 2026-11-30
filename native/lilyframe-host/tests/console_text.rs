//! An uncaught exception as Chromium tells it, with the real bridge (`LFH_JSBRIDGE`, skipped without it): the
//! ErrorEvent's message is V8's "Uncaught " + the exception written without running anything of the page's
//! (v8/src/objects/objects.cc's Object::NoSideEffectsToString: an error's own or inherited data `name` and `message`, an
//! accessor read as nothing), its line and column from where V8 made the error (v8::Exception::CreateMessage), and the
//! console line is that message (Blink's MainThreadDebugger::ExceptionThrown). No getter, `stack` or
//! Error.prepareStackTrace the page set runs, as none does in Chromium.

use lilyframe_host::scripts::Scripts;
use lilyframe_host::view::ViewOptions;

fn site(name: &str, page: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-console-text-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    dir
}

/// Two errors thrown from timers: one whose `message` and `stack` are the page's getters, one plain (made before the
/// page hooks Error.prepareStackTrace, which V8 calls as a `stack` is first read). Both are told as V8 tells them, at
/// their line, and the page's probes never ran.
#[test]
fn an_uncaught_exception_is_told_as_v8_tells_it_running_nothing_of_the_page() {
    let Ok(bridge) = std::env::var("LFH_JSBRIDGE") else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    // Each error is made and thrown from one line: V8 gives the line it was made at for reportError and the line it was
    // thrown from for a throw (Isolate::Throw's location); a timer's callback is called through the bridge's script, which
    // has the first (both are the same here).
    let page = "<!doctype html><html><body><script>\n\
        var ran = [], told = [];\n\
        addEventListener('error', function (e) { told.push(e.message + ' at ' + e.lineno + ':' + (e.colno > 0) + ' ' + (e.error === withGetters || e.error === plain)); });\n\
        var withGetters = new Error('hidden'); Object.defineProperty(withGetters, 'message', { get() { ran.push('message'); return 'from a getter'; } }); \
          Object.defineProperty(withGetters, 'stack', { get() { ran.push('stack'); return 'S'; } }); setTimeout(function () { throw withGetters; }, 0);\n\
        var plain = new TypeError('plain'); setTimeout(function () { throw plain; }, 0);\n\
        Error.prepareStackTrace = function () { ran.push('prepare'); return 'P'; };\n\
        setTimeout(function () { console.log('ran=' + ran.join(',') + ' told=' + told.join('|')); }, 0);\n\
        </script></body></html>";
    let dir = site("uncaught", page);
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let dom = opened.dom.take().unwrap();
    let api = lilyframe_host::jsbridge::load(std::path::Path::new(&bridge)).expect("the bridge");
    let mut world = lilyframe_host::jsbridge::World::open(api, "", None).expect("a world");
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    for _ in 0..30 {
        scripts.frame(&mut world, &mut opened.view);
        if scripts.messages().iter().any(|(_, text)| text.starts_with("ran=")) {
            break;
        }
    }
    let said = scripts.messages();
    let errors: Vec<&str> = said.iter().filter(|(level, _)| level == "error").map(|(_, text)| text.as_str()).collect();
    assert_eq!(errors, ["Uncaught Error", "Uncaught TypeError: plain"], "the console's lines are the events' messages: {said:?}");
    let last = said.iter().map(|(_, text)| text.as_str()).find(|text| text.starts_with("ran=")).unwrap_or_default();
    assert_eq!(last, "ran= told=Uncaught Error at 4:true true|Uncaught TypeError: plain at 5:true true", "{said:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
