//! `lfnet.h` as every consumer meets it:
//! - its structures, compiled by the system's C compiler (as C and as C++), against the Rust mirror in src/api.rs;
//! - a consumer in C (tests/c/smoke.c) loading the stand-in as a shared library, as FrogEngine's P/Invoke will;
//! - `Engine::open` through `dlopen`;
//! - the contract's parts the binding does not exercise (notify, timeouts, refusals, `LFNET_BUSY`), checked against
//!   the stand-in's table, the stand-in's shared library, and Chromium's library when `LILYFRAME_CRONET` names one:
//!   the same checks are the conformance test of lfnet.cc.
//!
//! What needs a C compiler or the `lfnet-stand-in` example skips, saying so, when it is not there.

mod common;

use std::ffi::{c_char, c_int, c_void, CStr};
use std::mem::offset_of;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::{ok, pattern, serve, Answer};
use lilyframe_cronet::api::*;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The system's C compiler (`CC`, else `cc`), if it runs.
fn cc() -> Option<String> {
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".to_string());
    Command::new(&cc).arg("--version").output().ok().filter(|o| o.status.success()).map(|_| cc)
}

fn compile(cc: &str, source: &str, out: &Path, cplusplus: bool) {
    let mut command = Command::new(cc);
    if cplusplus {
        command.args(["-x", "c++"]);
    }
    command.arg("-Wall").arg("-Werror").arg("-I").arg(crate_dir().join("lfnet")).arg(crate_dir().join(source)).arg("-o").arg(out);
    if cfg!(target_os = "linux") && !cplusplus {
        command.arg("-ldl");
    }
    let result = command.output().expect("the compiler runs");
    assert!(result.status.success(), "{source}: {}", String::from_utf8_lossy(&result.stderr));
}

/// `target/<profile>/examples/<the stand-in's library>`, built by `cargo test` with the other examples.
fn stand_in_library() -> Option<PathBuf> {
    let name = if cfg!(target_vendor = "apple") {
        "liblfnet_stand_in.dylib"
    } else if cfg!(windows) {
        "lfnet_stand_in.dll"
    } else {
        "liblfnet_stand_in.so"
    };
    let profile = std::env::current_exe().ok()?.parent()?.parent()?.to_path_buf();
    Some(profile.join("examples").join(name)).filter(|p| p.exists())
}

macro_rules! size {
    ($t:ident) => {
        (format!("size {}", stringify!($t)), size_of::<$t>())
    };
}

macro_rules! field {
    ($t:ident, $f:ident) => {
        (format!("offset {}.{}", stringify!($t), stringify!($f)), offset_of!($t, $f))
    };
}

macro_rules! constant {
    ($c:ident) => {
        (format!("constant {}", stringify!($c)), $c as usize)
    };
}

#[test]
fn the_rust_mirror_matches_the_header() {
    let Some(cc) = cc() else {
        eprintln!("skipped: no C compiler");
        return;
    };
    let rust: Vec<(String, usize)> = vec![
        size!(lfnet_engine_options),
        field!(lfnet_engine_options, size),
        field!(lfnet_engine_options, flags),
        field!(lfnet_engine_options, proxy_mode),
        field!(lfnet_engine_options, cache_mode),
        field!(lfnet_engine_options, proxy_rules),
        field!(lfnet_engine_options, proxy_bypass),
        field!(lfnet_engine_options, pac_url),
        field!(lfnet_engine_options, storage_path),
        field!(lfnet_engine_options, cache_max_bytes),
        size!(lfnet_header),
        field!(lfnet_header, name),
        field!(lfnet_header, name_len),
        field!(lfnet_header, value),
        field!(lfnet_header, value_len),
        size!(lfnet_request_options),
        field!(lfnet_request_options, size),
        field!(lfnet_request_options, flags),
        field!(lfnet_request_options, url),
        field!(lfnet_request_options, method),
        field!(lfnet_request_options, headers),
        field!(lfnet_request_options, header_count),
        field!(lfnet_request_options, body),
        field!(lfnet_request_options, body_len),
        field!(lfnet_request_options, notify),
        field!(lfnet_request_options, notify_context),
        size!(lfnet_endpoint),
        field!(lfnet_endpoint, family),
        field!(lfnet_endpoint, via),
        field!(lfnet_endpoint, port),
        field!(lfnet_endpoint, address),
        size!(lfnet_bytes),
        field!(lfnet_bytes, data),
        field!(lfnet_bytes, len),
        size!(lfnet_head),
        field!(lfnet_head, status),
        field!(lfnet_head, was_cached),
        field!(lfnet_head, status_text),
        field!(lfnet_head, url),
        field!(lfnet_head, protocol),
        field!(lfnet_head, location),
        field!(lfnet_head, headers),
        field!(lfnet_head, header_count),
        field!(lfnet_head, remote),
        constant!(LFNET_ABI_VERSION),
        constant!(LFNET_OK),
        constant!(LFNET_PENDING),
        constant!(LFNET_CONNECTED),
        constant!(LFNET_UPLOAD_PROGRESS),
        constant!(LFNET_BUSY),
        constant!(LFNET_WAIT_FOREVER),
        constant!(LFNET_ENGINE_NO_HTTP2),
        constant!(LFNET_ENGINE_NO_QUIC),
        constant!(LFNET_ENGINE_NO_BROTLI),
        constant!(LFNET_ENGINE_NO_ZSTD),
        constant!(LFNET_PROXY_SYSTEM),
        constant!(LFNET_PROXY_DIRECT),
        constant!(LFNET_PROXY_FIXED),
        constant!(LFNET_PROXY_PAC),
        constant!(LFNET_CACHE_NONE),
        constant!(LFNET_CACHE_MEMORY),
        constant!(LFNET_CACHE_DISK),
        constant!(LFNET_REQUEST_PAUSE_ON_CONNECT),
        constant!(LFNET_REQUEST_BYPASS_CACHE),
        constant!(LFNET_VIA_DIRECT),
        constant!(LFNET_VIA_PROXY),
        constant!(LFNET_VIA_CACHE),
        constant!(LFNET_VIA_CACHE_FROM_PROXY),
    ];
    for cplusplus in [false, true] {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(if cplusplus { "lfnet-layout-cpp" } else { "lfnet-layout-c" });
        compile(&cc, "tests/c/layout.c", &out, cplusplus);
        let printed = Command::new(&out).output().unwrap();
        let printed = String::from_utf8(printed.stdout).unwrap();
        let c: Vec<(String, usize)> = printed
            .lines()
            .map(|l| {
                let (what, n) = l.rsplit_once(' ').unwrap();
                (what.to_string(), n.parse().unwrap())
            })
            .collect();
        assert_eq!(c, rust, "lfnet.h compiled as {} and src/api.rs disagree", if cplusplus { "C++" } else { "C" });
    }
    // Each constant the header defines is compared: a new one cannot be left out of tests/c/layout.c.
    let header = std::fs::read_to_string(crate_dir().join("lfnet/lfnet.h")).unwrap();
    let defined: Vec<String> = header
        .lines()
        .filter_map(|l| l.strip_prefix("#define LFNET_"))
        .map(|l| format!("constant LFNET_{}", l.split_whitespace().next().unwrap()))
        .filter(|name| name != "constant LFNET_EXPORT")
        .collect();
    let compared: Vec<String> = rust.iter().map(|(what, _)| what.clone()).filter(|w| w.starts_with("constant ")).collect();
    assert_eq!(defined, compared, "lfnet.h's constants, in order, against those tests/c/layout.c prints");
}

/// The functions a file marks `LFNET_EXPORT`, in order: `LFNET_EXPORT <type> lfnet_x(`.
fn exported(source: &str) -> Vec<String> {
    let flat = source.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.split("LFNET_EXPORT ")
        .skip(1)
        .filter_map(|after| {
            let signature = &after[..after.find('(')?];
            let name = signature.rsplit([' ', '*']).next()?;
            name.starts_with("lfnet_").then(|| name.to_string())
        })
        .collect()
}

/// Until Chromium's build runs (docs/cronet.md), the draft library is held to the header this way: lfnet.cc defines
/// each function lfnet.h declares, and the export lists name exactly those.
#[test]
fn the_library_and_its_export_lists_cover_the_header() {
    let read = |file: &str| std::fs::read_to_string(crate_dir().join("lfnet").join(file)).unwrap();
    let declared = exported(&read("lfnet.h"));
    assert_eq!(declared.len(), 15, "{declared:?}");
    assert_eq!(exported(&read("lfnet.cc")), declared, "lfnet.cc's definitions, in the header's order");
    let listed: Vec<String> = read("lfnet.exports")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.strip_prefix('_').unwrap_or_else(|| panic!("{l}: Mach-O names start with _")).to_string())
        .collect();
    assert_eq!(listed, declared, "lfnet.exports (macOS)");
    let script: String = read("lfnet.lds").split_whitespace().collect();
    assert!(script.contains("global:lfnet_*;local:*;"), "lfnet.lds (Linux) exports lfnet_* only: {script}");
}

#[cfg(unix)]
#[test]
fn a_consumer_in_c() {
    let (Some(cc), Some(library)) = (cc(), stand_in_library()) else {
        eprintln!("skipped: no C compiler, or the lfnet-stand-in example is not built");
        return;
    };
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lfnet-smoke");
    compile(&cc, "tests/c/smoke.c", &out, false);
    let server = serve(|_| ok(b"from C", "X-Test: c\r\n"));
    let run = Command::new(&out).arg(&library).arg(server.port.to_string()).output().unwrap();
    let printed = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(run.status.success(), "{printed}{}", String::from_utf8_lossy(&run.stderr));
    for line in [
        "abi 1".to_string(),
        format!("chromium {}", lilyframe_cronet::testing::VERSION),
        "name -102 ERR_CONNECTION_REFUSED".to_string(),
        "busy 1".to_string(),
        format!("connected family 4 127.0.0.1 port {}", server.port),
        "status 200 OK".to_string(),
        "header X-Test: c".to_string(),
        format!("remote port {}", server.port),
        "body from C".to_string(),
        "notified 1".to_string(),
        "destroyed 1".to_string(),
        "quiet 1".to_string(),
    ] {
        assert!(printed.lines().any(|l| l == line), "missing {line:?} in:\n{printed}");
    }
    let seen = &server.seen()[0];
    assert_eq!(seen.header("accept"), Some("text/plain"));
    assert_eq!(seen.header("x-empty"), Some(""));
}

#[test]
fn engine_open_through_dlopen() {
    let Some(library) = stand_in_library() else {
        eprintln!("skipped: the lfnet-stand-in example is not built");
        return;
    };
    let engine = lilyframe_cronet::Engine::open(&library).expect("the stand-in's library loads and starts");
    assert_eq!(engine.version(), lilyframe_cronet::testing::VERSION);
    let server = serve(|_| ok(b"through dlopen", ""));
    let mut call = engine
        .start(lilyframe_cronet::Request { url: server.url("/"), method: "GET".into(), headers: Vec::new(), body: Vec::new() })
        .unwrap();
    let head = call.head(&mut |_, _| {}).unwrap();
    assert_eq!(head.remote.map(|r| r.address.port()), Some(server.port));
    let mut body = [0u8; 64];
    let n = call.read(&mut body).unwrap();
    assert_eq!(&body[..n], b"through dlopen");
}

#[test]
fn the_contract_over_the_stand_in() {
    contract(lilyframe_cronet::testing::api(), true);
    if let Some(library) = stand_in_library() {
        contract(load(&library).expect("the stand-in's library"), true);
    }
}

#[test]
fn the_contract_over_chromium() {
    let Some(path) = std::env::var_os("LILYFRAME_CRONET").filter(|p| !p.is_empty()) else {
        eprintln!("skipped: LILYFRAME_CRONET names no Chromium library");
        return;
    };
    contract(load(Path::new(&path)).expect("Chromium's library"), false);
}

/// The crate's table of names (src/error.rs: `Error::name`, the binding's words when it does not ask the library) is
/// the library's: the same name for every number Chromium defines, and none for a number it does not.
#[test]
fn the_crates_error_names_are_the_librarys() {
    let Some(path) = std::env::var_os("LILYFRAME_CRONET").filter(|p| !p.is_empty()) else {
        eprintln!("skipped: LILYFRAME_CRONET names no Chromium library");
        return;
    };
    let api = load(Path::new(&path)).expect("Chromium's library");
    let mut named = 0;
    for net in -1999..=-1 {
        let library = name(api, net);
        named += usize::from(library.is_some());
        assert_eq!(lilyframe_cronet::net_error_name(net).map(str::to_string), library, "net error {net}");
    }
    assert!(named > 200, "the library names Chromium's errors ({named})");
}

/// Chromium's proxy settings over the real library. A fixed proxy's challenge, Basic's realm in Latin-1, is the head:
/// lfnet has no credentials, and //net parses the challenge first (on macOS through the iOS replacements for ICU,
/// patches/0001). Where the system evaluates PAC scripts (macOS, Windows), a PAC script's answer is followed.
#[test]
fn chromiums_proxy_settings() {
    let Some(path) = std::env::var_os("LILYFRAME_CRONET").filter(|p| !p.is_empty()) else {
        eprintln!("skipped: LILYFRAME_CRONET names no Chromium library");
        return;
    };
    let api = load(Path::new(&path)).expect("Chromium's library");
    let port = std::sync::Arc::new(std::sync::OnceLock::<u16>::new());
    let known = port.clone();
    // As a proxy, the server is asked for absolute URLs.
    let server = serve(move |seen| match seen.path.as_str() {
        "/proxy.pac" => {
            let script = format!("function FindProxyForURL(url, host) {{ return host == 'lfnet.test' ? 'PROXY 127.0.0.1:{}' : 'DIRECT'; }}", known.get().unwrap());
            ok(script.as_bytes(), "Content-Type: application/x-ns-proxy-autoconfig\r\n")
        }
        "http://lfnet.test/via-pac" => ok(b"through the PAC script's proxy", ""),
        _ => Answer::Bytes(b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"caf\xe9\"\r\nContent-Length: 0\r\n\r\n".to_vec()),
    });
    port.set(server.port).unwrap();
    let get = |engine: &Engine, url: &str| -> (i32, Vec<u8>) {
        let request = start(api, engine, &mut options(url), 256).expect("started");
        unsafe {
            assert_eq!((api.lfnet_request_wait_head)(request, 10_000), LFNET_OK, "{url}");
            let status = (*(api.lfnet_request_head)(request)).status;
            let (mut all, mut buf, mut got) = (Vec::new(), [0u8; 256], 1);
            while got != 0 {
                assert_eq!((api.lfnet_request_read)(request, buf.as_mut_ptr().cast(), buf.len(), &mut got, 10_000), LFNET_OK, "{url}");
                all.extend_from_slice(&buf[..got]);
            }
            (api.lfnet_request_destroy)(request);
            (status, all)
        }
    };

    let rules = std::ffi::CString::new(format!("http=127.0.0.1:{}", server.port)).unwrap();
    let fixed = Engine::with(api, &lfnet_engine_options { proxy_mode: LFNET_PROXY_FIXED, proxy_rules: rules.as_ptr(), ..Default::default() });
    assert_eq!(get(&fixed, "http://lfnet.test/challenge"), (407, Vec::new()));
    drop(fixed);

    if cfg!(any(target_os = "macos", windows)) {
        let pac = std::ffi::CString::new(server.url("/proxy.pac")).unwrap();
        let scripted = Engine::with(api, &lfnet_engine_options { proxy_mode: LFNET_PROXY_PAC, pac_url: pac.as_ptr(), ..Default::default() });
        assert_eq!(get(&scripted, "http://lfnet.test/via-pac"), (200, b"through the PAC script's proxy".to_vec()));
    }
}

// ---- The contract ----

struct Engine<'a> {
    api: &'a Api,
    raw: *mut lfnet_engine,
}

impl Engine<'_> {
    fn new(api: &Api) -> Engine<'_> {
        let mut raw = std::ptr::null_mut();
        assert_eq!(unsafe { (api.lfnet_engine_create)(std::ptr::null(), &mut raw, std::ptr::null_mut(), 0) }, LFNET_OK);
        Engine { api, raw }
    }

    fn with<'a>(api: &'a Api, options: &lfnet_engine_options) -> Engine<'a> {
        let mut raw = std::ptr::null_mut();
        let mut why = [0u8; 256];
        let started = unsafe { (api.lfnet_engine_create)(options, &mut raw, why.as_mut_ptr().cast(), why.len()) };
        assert_eq!(started, LFNET_OK, "{}", written(&why));
        Engine { api, raw }
    }
}

impl Drop for Engine<'_> {
    fn drop(&mut self) {
        assert_eq!(unsafe { (self.api.lfnet_engine_destroy)(self.raw) }, LFNET_OK, "every request was destroyed");
    }
}

struct Options {
    url: std::ffi::CString,
    method: std::ffi::CString,
    headers: Vec<(Vec<u8>, Vec<u8>)>,
    raw_headers: Vec<lfnet_header>,
    body: Vec<u8>,
    flags: u32,
    notify: Option<NotifyFn>,
    context: *mut c_void,
}

fn options(url: &str) -> Options {
    Options {
        url: std::ffi::CString::new(url).unwrap(),
        method: std::ffi::CString::new("GET").unwrap(),
        headers: Vec::new(),
        raw_headers: Vec::new(),
        body: Vec::new(),
        flags: 0,
        notify: None,
        context: std::ptr::null_mut(),
    }
}

impl Options {
    fn raw(&mut self) -> lfnet_request_options {
        self.raw_headers = self
            .headers
            .iter()
            .map(|(n, v)| lfnet_header { name: n.as_ptr().cast(), name_len: n.len(), value: v.as_ptr().cast(), value_len: v.len() })
            .collect();
        lfnet_request_options {
            size: size_of::<lfnet_request_options>() as u32,
            flags: self.flags,
            url: self.url.as_ptr(),
            method: self.method.as_ptr(),
            headers: self.raw_headers.as_ptr(),
            header_count: self.raw_headers.len(),
            body: self.body.as_ptr().cast(),
            body_len: self.body.len(),
            notify: self.notify,
            notify_context: self.context,
        }
    }
}

/// Starts a request: the request, or the refusal's number and words (cut to `capacity`).
fn start(api: &Api, engine: &Engine, o: &mut Options, capacity: usize) -> Result<*mut lfnet_request, (c_int, String)> {
    let raw = o.raw();
    let mut request = std::ptr::null_mut();
    let mut error = vec![0x55u8; capacity.max(1)];
    let r = unsafe { (api.lfnet_request_start)(engine.raw, &raw, &mut request, error.as_mut_ptr().cast(), capacity) };
    if r == LFNET_OK {
        Ok(request)
    } else {
        let end = error.iter().position(|&b| b == 0).expect("the refusal is NUL-terminated within its buffer");
        Err((r, String::from_utf8_lossy(&error[..end]).into_owned()))
    }
}

fn name(api: &Api, net: c_int) -> Option<String> {
    let p = unsafe { (api.lfnet_error_name)(net) };
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p as *const c_char) }.to_string_lossy().into_owned())
}

/// The notify callback: its context is the caller's counter, given back as it was given.
unsafe extern "C" fn count(context: *mut c_void) {
    unsafe { &*(context as *const AtomicUsize) }.fetch_add(1, Ordering::SeqCst);
}

/// What every library exporting lfnet.h must do. `stand_in`: it has no cache (its refusal is checked).
fn contract(api: &Api, stand_in: bool) {
    assert_eq!(unsafe { (api.lfnet_abi_version)() }, LFNET_ABI_VERSION);
    assert_eq!(name(api, -102).as_deref(), Some("ERR_CONNECTION_REFUSED"));
    assert_eq!(name(api, -3).as_deref(), Some("ERR_ABORTED"));
    assert_eq!(name(api, -9999), None);

    if stand_in {
        let options = lfnet_engine_options { cache_mode: LFNET_CACHE_MEMORY, ..Default::default() };
        let mut raw = std::ptr::null_mut();
        let mut why = [0u8; 64];
        assert_eq!(unsafe { (api.lfnet_engine_create)(&options, &mut raw, why.as_mut_ptr().cast(), why.len()) }, -11);
        assert!(written(&why).contains("cache"), "{}", written(&why));
    }

    let engine = Engine::new(api);

    // Refusals, before anything goes out, with Chromium's numbers and words that fit the caller's buffer.
    let refused = |url: &str, edit: &dyn Fn(&mut Options)| {
        let mut o = options(url);
        edit(&mut o);
        start(api, &engine, &mut o, 256).err().expect("refused")
    };
    assert_eq!(refused("ftp://127.0.0.1/", &|_| {}).0, -301);
    assert_eq!(refused("no scheme", &|_| {}).0, -300);
    assert_eq!(refused("http://127.0.0.1:1/", &|o| o.method = std::ffi::CString::new("GET /").unwrap()).0, -4);
    let (net, why) = refused("http://127.0.0.1:1/", &|o| o.headers = vec![(b"X-Split".to_vec(), b"a\r\nX-Injected: 1".to_vec())]);
    assert_eq!(net, -4);
    assert!(why.contains("X-Split"), "{why}");
    let mut o = options("http://127.0.0.1:1/");
    o.headers = vec![(b"Bad Name".to_vec(), b"x".to_vec())];
    let (net, why) = start(api, &engine, &mut o, 8).err().expect("refused");
    assert_eq!((net, why.len()), (-4, 7), "cut to the buffer, NUL included: {why:?}");
    // The request's framing is the library's: a header it writes itself is not taken from the caller.
    for name in ["Host", "connection", "Content-Length", "Transfer-Encoding", "Keep-Alive", "Proxy-Connection", "TE", "Trailer", "Upgrade"] {
        let (net, why) = refused("http://127.0.0.1:1/", &|o| o.headers = vec![(name.as_bytes().to_vec(), b"x".to_vec())]);
        assert_eq!(net, -4, "{name}");
        assert!(why.contains(name), "{name}: {why}");
    }
    // Chromium writes the Referer itself, from an http(s) URL: anything else, credentials or a second one is refused.
    let referer = |value: &str| (b"Referer".to_vec(), value.as_bytes().to_vec());
    for values in [vec!["about:blank"], vec!["/relative"], vec!["http://user:secret@example.com/"], vec!["http://a.example/", "http://b.example/"]] {
        let (net, why) = refused("http://127.0.0.1:1/", &|o| o.headers = values.iter().map(|v| referer(v)).collect());
        assert_eq!(net, -4, "{values:?}");
        assert!(why.contains("Referer"), "{values:?}: {why}");
    }

    // A slow server: the head waits, with or without a limit.
    let server = serve(|seen| match seen.path.as_str() {
        "/late" => {
            std::thread::sleep(Duration::from_millis(300));
            ok(b"late", "")
        }
        "/stream" => Answer::Stream { head: "HTTP/1.1 200 OK\r\nContent-Length: 10000000\r\n\r\n".into(), total: 10_000_000, piece: 1000, pause_ms: 2 },
        "/upload" => ok(format!("{}", seen.body.len()).as_bytes(), ""),
        _ => ok(b"fine", ""),
    });
    let request = start(api, &engine, &mut options(&server.url("/late")), 0).unwrap();
    unsafe {
        let mut got = 0;
        assert_eq!((api.lfnet_request_read)(request, std::ptr::null_mut(), 0, &mut got, 0), -9, "no body before the head");
        assert_eq!((api.lfnet_request_resume)(request, LFNET_OK), -9, "not paused");
        assert!((api.lfnet_request_head)(request).is_null());
        assert_eq!((api.lfnet_request_wait_head)(request, 0), LFNET_PENDING);
        let t = Instant::now();
        assert_eq!((api.lfnet_request_wait_head)(request, 50), LFNET_PENDING);
        assert!(t.elapsed() >= Duration::from_millis(45), "{:?}", t.elapsed());
        // Still alive: the engine refuses to go.
        assert_eq!((api.lfnet_engine_destroy)(engine.raw), LFNET_BUSY);
        assert_eq!((api.lfnet_request_wait_head)(request, LFNET_WAIT_FOREVER), LFNET_OK);
        assert_eq!((api.lfnet_request_wait_head)(request, 0), LFNET_OK, "the same again");
        let head = &*(api.lfnet_request_head)(request);
        assert_eq!(head.status, 200);
        let mut body = [0u8; 16];
        assert_eq!((api.lfnet_request_read)(request, body.as_mut_ptr().cast(), body.len(), &mut got, LFNET_WAIT_FOREVER), LFNET_OK);
        assert_eq!(&body[..got], b"late");
        assert_eq!((api.lfnet_request_read)(request, body.as_mut_ptr().cast(), body.len(), &mut got, LFNET_WAIT_FOREVER), LFNET_OK);
        assert_eq!(got, 0, "the end");
        (api.lfnet_request_destroy)(request);
    }

    // What goes out is the caller's headers: no user agent, cookie, language or referrer of the library's own. Chromium
    // adds an empty User-Agent to every request (URLRequestHttpJob); lfnet.cc must take it back out, and keep the
    // caller's own, an empty one included.
    let run = |path: &str, headers: Vec<(Vec<u8>, Vec<u8>)>| unsafe {
        let mut o = options(&server.url(path));
        o.headers = headers;
        let request = start(api, &engine, &mut o, 0).unwrap();
        assert_eq!((api.lfnet_request_wait_head)(request, LFNET_WAIT_FOREVER), LFNET_OK, "{path}");
        let (mut body, mut got) = ([0u8; 64], 1);
        while got != 0 {
            assert_eq!((api.lfnet_request_read)(request, body.as_mut_ptr().cast(), body.len(), &mut got, LFNET_WAIT_FOREVER), LFNET_OK);
        }
        (api.lfnet_request_destroy)(request);
    };
    run("/as-is", vec![]);
    run("/empty-agent", vec![(b"User-Agent".to_vec(), Vec::new())]);
    run("/own-agent", vec![(b"User-Agent".to_vec(), b"lilyframe-contract/1".to_vec())]);
    let twice = |name: &str, value: &str| (name.as_bytes().to_vec(), value.as_bytes().to_vec());
    run("/twice", vec![twice("X-Twice", "a"), twice("Cookie", "k=1"), twice("x-twice", "b"), twice("Cookie", "j=2"), twice("X-Once", "")]);
    run("/referer", vec![twice("Referer", "http://example.com/from?q=1#part")]);
    run("/referer-secure", vec![twice("Referer", "https://example.com/page")]);
    let seen = server.seen();
    // The test server lowercases names.
    let sent = |path: &str, name: &str| -> Vec<String> {
        let request = seen.iter().find(|s| s.path == path).unwrap_or_else(|| panic!("{path} reached the server"));
        request.headers.iter().filter(|(n, _)| n == name).map(|(_, v)| v.clone()).collect()
    };
    for name in ["user-agent", "cookie", "accept-language", "referer"] {
        assert_eq!(sent("/as-is", name), Vec::<String>::new(), "{name}: nothing of the library's own");
    }
    assert_eq!(sent("/empty-agent", "user-agent"), vec![String::new()], "the caller's empty User-Agent, kept");
    assert_eq!(sent("/own-agent", "user-agent"), vec!["lilyframe-contract/1".to_string()], "the caller's, once");
    // A repeated name goes out once, its values joined in order ("; " for Cookie), where it first came.
    assert_eq!(sent("/twice", "x-twice"), vec!["a, b".to_string()]);
    assert_eq!(sent("/twice", "cookie"), vec!["k=1; j=2".to_string()]);
    let order: Vec<&str> = seen.iter().find(|s| s.path == "/twice").unwrap().headers.iter().map(|(n, _)| n.as_str()).filter(|n| n.starts_with("x-") || *n == "cookie").collect();
    assert_eq!(order, ["x-twice", "cookie", "x-once"]);
    // The caller's Referer, its fragment left out, and kept from an https: page on an http: request: the referrer
    // policy is the caller's, Chromium's default one (clear on a secure to insecure transition) must not apply.
    assert_eq!(sent("/referer", "referer"), vec!["http://example.com/from?q=1".to_string()]);
    assert_eq!(sent("/referer-secure", "referer"), vec!["https://example.com/page".to_string()]);

    // The upload's progress comes as news before the head.
    let mut o = options(&server.url("/upload"));
    o.method = std::ffi::CString::new("POST").unwrap();
    o.body = (0..200_000).map(pattern).collect();
    let request = start(api, &engine, &mut o, 0).unwrap();
    let mut last = (0, 0);
    unsafe {
        loop {
            match (api.lfnet_request_wait_head)(request, LFNET_WAIT_FOREVER) {
                LFNET_OK => break,
                LFNET_UPLOAD_PROGRESS => {
                    let (mut sent, mut total) = (0, 0);
                    assert_eq!((api.lfnet_request_upload_progress)(request, &mut sent, &mut total), LFNET_OK);
                    assert!(sent >= last.0, "progress only grows");
                    last = (sent, total);
                }
                other => panic!("wait_head: {other}"),
            }
        }
        assert_eq!(last, (200_000, 200_000));
        let mut body = [0u8; 16];
        let mut got = 0;
        (api.lfnet_request_read)(request, body.as_mut_ptr().cast(), body.len(), &mut got, LFNET_WAIT_FOREVER);
        assert_eq!(&body[..got], b"200000");
        (api.lfnet_request_destroy)(request);
    }

    // A cancellation ends the waits with ERR_ABORTED, then again; notify brings news until destroy, never after.
    let notified = AtomicUsize::new(0);
    let mut o = options(&server.url("/stream"));
    o.notify = Some(count);
    o.context = &notified as *const AtomicUsize as *mut c_void;
    o.flags = LFNET_REQUEST_PAUSE_ON_CONNECT;
    let request = start(api, &engine, &mut o, 0).unwrap();
    unsafe {
        assert_eq!((api.lfnet_request_wait_head)(request, LFNET_WAIT_FOREVER), LFNET_CONNECTED);
        let mut at = lfnet_endpoint::default();
        assert_eq!((api.lfnet_request_endpoint)(request, &mut at), LFNET_OK);
        assert_eq!(at.socket_addr(), Some(format!("127.0.0.1:{}", server.port).parse().unwrap()));
        assert_eq!((api.lfnet_request_wait_head)(request, 0), LFNET_CONNECTED, "until resumed");
        assert_eq!((api.lfnet_request_resume)(request, LFNET_OK), LFNET_OK);
        assert_eq!((api.lfnet_request_wait_head)(request, LFNET_WAIT_FOREVER), LFNET_OK);
        let mut buf = vec![0u8; 4096];
        let mut got = 0;
        assert_eq!((api.lfnet_request_read)(request, buf.as_mut_ptr().cast(), buf.len(), &mut got, LFNET_WAIT_FOREVER), LFNET_OK);
        assert!(got > 0);
        // From another thread, during nothing in particular.
        let (cancel, other) = (api.lfnet_request_cancel, request as usize);
        std::thread::spawn(move || cancel(other as *mut lfnet_request)).join().unwrap();
        assert_eq!((api.lfnet_request_read)(request, buf.as_mut_ptr().cast(), buf.len(), &mut got, LFNET_WAIT_FOREVER), -3);
        assert_eq!((api.lfnet_request_read)(request, buf.as_mut_ptr().cast(), buf.len(), &mut got, 0), -3, "the same again");
        (api.lfnet_request_cancel)(request);
        assert!(notified.load(Ordering::SeqCst) > 0, "news came");
        (api.lfnet_request_destroy)(request);
    }
    let after = notified.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(notified.load(Ordering::SeqCst), after, "no news after destroy");

    // A request destroyed mid-body, from the waiting thread's point of view: nothing leaks, the engine can go.
    let request = start(api, &engine, &mut options(&server.url("/stream")), 0).unwrap();
    unsafe {
        assert_eq!((api.lfnet_request_wait_head)(request, LFNET_WAIT_FOREVER), LFNET_OK);
        (api.lfnet_request_destroy)(request);
    }
    drop(engine);
}
