//! The memory a page's scripts may use (memory.rs): the host's 64 MB unless a site's grant raises it
//! (`capability scripts memory=384M`, 512 MB at most), one limit for the page's world and its workers together.
//!
//! An allocation past the limit is refused. In QuickJS-ng the refusal is an out-of-memory error no `catch` takes: the
//! script stops there, its world goes on (its next entry runs). V8's ArrayBuffers and WebAssembly memories get a
//! RangeError instead. The tests see either as "refused".

use super::*;

/// The limit of the world's family (its own and its workers').
fn limit(w: &World) -> usize {
    crate::world::World::of(w.js).expect("a world").memory.borrow().limit()
}

/// What the world's family holds now.
fn in_use(w: &World) -> usize {
    crate::world::World::of(w.js).expect("a world").memory.borrow().in_use()
}

/// A page loaded in a world declared `caps`.
fn page(caps: &str) -> World {
    let w = World::granted(caps);
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("globalThis.held = []; globalThis.said = []; globalThis.workers = []; 'ready'");
    w
}

/// The page keeps an array of `mb` MB: "ok", or "refused" when the memory is not there.
fn hold(w: &World, mb: u32) -> &'static str {
    let code = format!("try {{ held.push(new Uint8Array({mb} * 1048576)); 'ok' }} catch (e) {{ 'refused' }}");
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"test.js".as_ptr(), 0) };
    unsafe { lfjs_run_jobs(w.js) };
    if status == LFJS_OK && w.text() == "ok" {
        return "ok";
    }
    assert!(status == LFJS_OK || w.error().contains("out of memory"), "{mb} MB: {}", w.error());
    "refused"
}

/// A worker that keeps an array of `mb` MB as it starts, then says in `said` whether it holds it ('ok', 'refused').
/// Its `onmessage` is set first: a script stopped by a refusal leaves its world answering.
fn start_worker(w: &World, mb: u32) {
    w.eval(&format!(
        r#"{{ const wk = new Worker(URL.createObjectURL(new Blob([`
          let kept;
          onmessage = () => postMessage(kept ? 'ok' : 'refused');
          try {{ kept = new Uint8Array({mb} * 1048576); kept[kept.length - 1] = 1; }} catch (e) {{}}`])));
          wk.onmessage = (e) => said.push(e.data); wk.postMessage(0); workers.push(wk); }} 'started'"#
    ));
}

#[test]
fn without_a_grant_the_page_and_its_workers_have_the_hosts_64_mb() {
    let w = page("");
    assert_eq!(limit(&w), 64 << 20);
    let loaded = in_use(&w);
    assert_eq!(hold(&w, 80), "refused", "past the limit");
    // The array is counted: what the family holds rises by its 24 MB, give or take what the allocation's collection
    // frees of the page's garbage and what the script's own allocations add (a few hundred bytes either way; on the
    // PC, 703 bytes fewer than the 24 MB).
    let before = in_use(&w);
    assert_eq!(hold(&w, 24), "ok", "the world goes on after a refusal");
    let held = in_use(&w);
    let risen = held as isize - before as isize;
    assert!((risen - (24 << 20)).abs() < 1 << 20, "the page's array is counted: {before} then {held}");
    // A worker's array counts against the same 64 MB: the page holds 24, a worker's 48 more are refused, 16 are not.
    start_worker(&w, 48);
    pump_until(&w, "said.length === 1");
    assert_eq!(w.eval("said[0]"), "refused", "a worker does not multiply the page's memory");
    start_worker(&w, 16);
    pump_until(&w, "said.length === 2");
    assert_eq!(w.eval("said[1]"), "ok");
    eprintln!(
        "the page loaded: {} KB; with 24 MB held and two workers: {} KB",
        loaded >> 10,
        in_use(&w).saturating_sub(24 << 20).saturating_sub(16 << 20) >> 10
    );
}

#[test]
fn a_grant_raises_the_limit_of_the_page_and_of_its_workers() {
    let w = page("capability scripts memory=384M");
    assert_eq!(limit(&w), 384 << 20);
    assert_eq!(hold(&w, 160), "ok", "more than the host's 64 MB");
    // A worker of the page has the grant too (the .NET runtime's WebAssembly memory is of this order), counted with
    // the page's: 160 + 192 fit in 384, another 64 do not.
    start_worker(&w, 192);
    pump_until(&w, "said.length === 1");
    assert_eq!(w.eval("said[0]"), "ok");
    start_worker(&w, 64);
    pump_until(&w, "said.length === 2");
    assert_eq!(w.eval("said[1]"), "refused");
    // The same in JSON, as a host may declare it.
    assert_eq!(limit(&page(r#"{"scripts": {"memory": 268435456}}"#)), 256 << 20);
}

#[test]
fn a_grant_past_the_most_is_brought_down_and_a_grant_never_lowers_or_reads_what_is_no_size() {
    assert_eq!(limit(&page("capability scripts memory=4G")), crate::memory::MAX_GRANTED);
    assert_eq!(limit(&page(r#"{"scripts": {"memory": "2048M"}}"#)), 512 << 20);
    let w = page("capability scripts memory=4G");
    assert_eq!(hold(&w, 300), "ok", "512 MB granted");
    assert_eq!(hold(&w, 300), "refused", "not 4 GB");
    assert_eq!(limit(&page("capability scripts memory=16M")), 64 << 20, "the host's limit stands");
    assert_eq!(limit(&page("capability scripts memory=lots")), 64 << 20, "no size: nothing granted");
    assert_eq!(limit(&page("capability scripts")), 64 << 20);
    // A world made without a limit (LFJS_MEMORY_MB=0) keeps none.
    let w = World::with_memory(0);
    let caps = "capability scripts memory=384M";
    assert_eq!(unsafe { lfjs_set_capabilities(w.js, caps.as_ptr().cast(), caps.len()) }, 0);
    assert_eq!(limit(&w), 0);
}

/// The grant is the host's declaration, made before the page runs: once the page ran, a declaration is too late and
/// the limit stays.
#[test]
fn the_grant_is_the_hosts_declaration_before_the_page_runs() {
    let w = page("");
    assert_eq!(hold(&w, 80), "refused");
    let caps = "capability scripts memory=384M";
    assert_eq!(unsafe { lfjs_set_capabilities(w.js, caps.as_ptr().cast(), caps.len()) }, -2);
    assert_eq!(limit(&w), 64 << 20);
    assert_eq!(hold(&w, 80), "refused");
}

/// What the .NET runtime asks for as it starts in a worker: a WebAssembly memory of some 192 MB. Refused under the
/// host's 64 MB, made under a grant of 384 MB (V8 only: QuickJS has no WebAssembly).
#[cfg(feature = "v8")]
#[test]
fn a_worker_under_a_grant_makes_the_webassembly_memory_of_a_dotnet_runtime() {
    let probe = |caps: &str| {
        let w = page(caps);
        w.eval(
            r#"{ const wk = new Worker(URL.createObjectURL(new Blob([`
              let said;
              try { const m = new WebAssembly.Memory({ initial: 3072 }); new Uint8Array(m.buffer)[m.buffer.byteLength - 1] = 1; said = 'ok ' + m.buffer.byteLength; }
              catch (e) { said = 'refused ' + e.name; }
              onmessage = () => postMessage(said);`])));
              wk.onmessage = (e) => said.push(e.data); wk.postMessage(0); workers.push(wk); } 'started'"#,
        );
        pump_until(&w, "said.length === 1");
        w.eval("said[0]")
    };
    assert_eq!(probe("capability scripts memory=384M"), format!("ok {}", 3072 * 65536));
    assert!(probe("").starts_with("refused"), "the host's 64 MB");
}

/// A page of the browser has no limit of ours (`LFJS_MEMORY_MB=0`): its scripts may hold what Chromium lets them hold, half
/// the computer's memory and 4 GB at most, where V8's own limit ended the page's process (1.4 GB; 48 MB here, so that the
/// test is a small one).
#[cfg(feature = "v8")]
#[test]
fn a_page_without_a_limit_goes_past_the_engines_own() {
    crate::tests::passes_in_a_child("tests::memory_grant::child_a_page_without_a_limit", "LFJS_TEST_NO_LIMIT");
}

#[cfg(feature = "v8")]
#[test]
#[ignore = "run by a_page_without_a_limit_goes_past_the_engines_own"]
fn child_a_page_without_a_limit() {
    if std::env::var_os("LFJS_TEST_NO_LIMIT").is_none() {
        return;
    }
    // SAFETY: the only test of this process, before its first world.
    unsafe {
        std::env::set_var("LFJS_MEMORY_MB", "0");
        std::env::set_var("LFJS_V8_FLAGS", "--max-old-space-size=48");
    }
    let w = page("");
    let held = w.eval("held = Array.from({ length: 400 }, (_, i) => Array.from({ length: 5000 }, (_, k) => ({ i, k }))); String(held.length)");
    assert_eq!(held, "400");
    assert_eq!(w.eval("String(held[399][4999].k)"), "4999");
}

/// Makes `mb` MB of garbage that only a collection frees (buffers each in a circle), a little at a time.
fn litter(w: &World, mb: u32) -> String {
    w.eval(&format!(
        "for (let k = 0; k < {mb} * 16; k++) {{ const a = {{ of: new Uint8Array(65536) }}; a.self = a; }} 'littered'"
    ))
}

/// A page that holds two thirds of its memory: its garbage is collected before the limit, not refused at it.
#[test]
fn a_page_that_holds_much_still_has_its_garbage_collected() {
    let w = page("");
    let loaded = in_use(&w);
    for _ in 0..((46 << 20) - loaded) >> 20 {
        assert_eq!(hold(&w, 1), "ok");
    }
    for _ in 0..8 {
        assert_eq!(litter(&w, 40), "littered");
    }
    assert!(in_use(&w) < 64 << 20);
}

/// A refusal, garbage being all that is in the way, is the last: the garbage is collected.
#[test]
fn what_is_refused_has_the_garbage_collected() {
    let w = page("");
    // (More at once than any collection sees coming.)
    for _ in 0..6 {
        w.eval("{ const a = { of: new Uint8Array(20 << 20) }; a.self = a; } 'made'");
    }
    assert_eq!(hold(&w, 20), "ok", "{} MB in use", in_use(&w) >> 20);
}

/// An array counts for what it holds, whatever block the system's allocator gave it: macOS gives a large block that was let go of for a smaller array, up to
/// twice as large (48 MB for 24), and the page was charged for the block. Arrays of a few sizes, taken and let go of in any order.
#[test]
fn an_array_counts_for_what_it_holds_not_for_the_block_it_was_given() {
    let w = page("capability scripts memory=512M");
    w.eval("globalThis.slots = [0, 0, 0, 0, 0, 0]; 0");
    let empty = in_use(&w) as i64;
    let (mut held, mut seed) = ([0i64; 6], 8u64);
    let mut any = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for step in 0..600 {
        let k = any(6) as usize;
        held[k] = if held[k] != 0 { 0 } else { [48, 24, 48, 24, 16, 64][any(6) as usize] };
        w.eval(&format!("slots[{k}] = {} ? new Uint8Array({} * 1048576) : 0; 0", held[k], held[k]));
        let (all, counted) = (held.iter().sum::<i64>(), in_use(&w) as i64 - empty);
        assert!((counted - (all << 20)).abs() < 2 << 20, "step {step}: {held:?}, {all} MB, counted {:.1}", counted as f64 / 1048576.0);
    }
    // One made smaller where it is counts for no less than the block it keeps.
    w.eval("slots = []; globalThis.b = new ArrayBuffer(80 << 20); b = b.transfer(50 << 20); 0");
    let counted = in_use(&w) as i64 - empty;
    assert!((49 << 20..82 << 20).contains(&counted), "{counted}");
}
