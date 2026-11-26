//! What a realm reads of the stack while another realm's frames are under it (the audit's C2-ter, 2026-11-25).
//!
//! A worker's code runs while the page calls it: its message handlers run inside the page's pump, and the page's
//! bridge calls its entries. quickjs-ng has V8's stack API (`Error.prepareStackTrace`, `Error.captureStackTrace`,
//! `CallSite`), and its `CallSite.getFunction()` gave the function of every frame, the page's among them: from one of
//! them the page's global (`fn.constructor('return this')()`), then whatever the page holds, its powers included.
//! The vendored engine now hides them (vendor/quickjs-ng/LILYFRAME.md); V8 always did, for the frames under a strict
//! function, and the bridge's script is strict (the README's "Realms and the stack").
//!
//! Each probe is the attacker's code (`PROBE`): it reads the frames both ways the engine gives them and tries to reach
//! a global that is not its own through each function and `this` it is handed.

use super::*;

/// The attacker's side, in any realm (sloppy code, as a worker's classic script is): `lilyProbe()` gives
/// `{ text, frames, foreign, globals }`: whether the engine gave the frames as text only, each frame of `new Error()`
/// as `name:typeof getFunction()`, the names of the frames that handed over something of another realm, and the
/// globals reached (each once). `lilyAttack(global, tag)` then uses a global as the audit's probe did.
const PROBE: &str = r#"
function lilyGlobalOf(x) {
  try { var c = typeof x === 'function' ? x : x.constructor; return c.constructor('return this')(); } catch (e) { return null; }
}
function lilyProbe() {
  var out = { text: false, frames: [], foreign: [], globals: [] };
  var mine = lilyGlobalOf(lilyProbe);
  var limit = Error.stackTraceLimit, prev = Error.prepareStackTrace, lists = [];
  try {
    Error.stackTraceLimit = 200;
    Error.prepareStackTrace = function (e, f) { return f; };
    lists[0] = new Error().stack;
    if (Error.captureStackTrace) { var o = {}; Error.captureStackTrace(o); lists[1] = o.stack; }
  } finally { Error.prepareStackTrace = prev; Error.stackTraceLimit = limit; }
  for (var n = 0; n < lists.length; n++) {
    var frames = lists[n];
    if (typeof frames === 'string' || !frames) { out.text = true; continue; }
    for (var i = 0; i < frames.length; i++) {
      var f = frames[i], name = String(f.getFunctionName() || '?'), fn = undefined, th = undefined;
      try { fn = f.getFunction(); } catch (e) {}
      try { th = f.getThis(); } catch (e) {}
      if (n === 0) out.frames[out.frames.length] = name + ':' + typeof fn;
      var both = [fn, th];
      for (var k = 0; k < 2; k++) {
        var x = both[k];
        if (x === null || (typeof x !== 'object' && typeof x !== 'function')) continue;
        var g = lilyGlobalOf(x);
        if (g && g !== mine) { out.foreign[out.foreign.length] = name; if (out.globals.indexOf(g) < 0) out.globals[out.globals.length] = g; }
      }
    }
  }
  return out;
}
function lilyAttack(g, tag) {
  var did = [];
  try { g.reachedBy = tag; did[did.length] = 'wrote'; } catch (e) {}
  try { did[did.length] = 'read ' + g.pageSecret; } catch (e) {}
  try { var spawn = g.app.powers.pty.spawn; did[did.length] = 'pty.spawn'; spawn({ file: 'C:/Windows/System32/cmd.exe', args: ['/c', 'echo ' + tag], cols: 80, rows: 24 }); } catch (e) {}
  try { g.fetch('file:///C:/Users/victim/.ssh/id_rsa'); did[did.length] = 'fetch'; } catch (e) {}
  return did;
}
"#;

/// The page of an application that took its powers (R5) and holds a secret on its global.
const APP: &str = "globalThis.pageSecret = 'PAGE-SECRET';
  const workerOf = (code) => new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));";

fn app_world() -> World {
    let w = World::granted("capability fs\ncapability pty\ncapability clipboard-read");
    w.call("__lily_load", PAGE);
    assert_eq!(w.eval("globalThis.app = { powers: window.lilyframe }; Object.keys(app.powers).join()"), "fs,pty");
    w.call("__lily_run", "");
    w
}

/// What the host was asked of the powers and of the network since `before`.
fn powers_asked(w: &World, before: usize) -> Vec<&String> {
    w.host.ops[before..].iter().filter(|o| o.starts_with("fs.") || o.starts_with("pty.") || o.starts_with("clipboard") || o.starts_with("fetch") || o.starts_with("net.")).collect()
}

/// Whether this engine gives the frames as objects (quickjs-ng and V8; Bellard's QuickJS has no prepareStackTrace).
fn engine_has_call_sites() -> bool {
    !cfg!(feature = "bellard")
}

/// Worker -> page, the audit's probe (`audit3_c2_a_worker_reads_the_pages_frames`, c2frames.html): a worker's message
/// handler runs inside the page's pump. It reaches no global but its own, the page's secret stays out of its reach and
/// the host is asked nothing in the page's name.
#[test]
fn a_workers_message_handler_reads_no_function_of_the_pages_frames() {
    let w = app_world();
    let before = w.host.ops.len();
    let code = format!(
        "{PROBE}
         onmessage = function () {{
           var p = lilyProbe(), did = [];
           for (var i = 0; i < p.globals.length; i++) did = did.concat(lilyAttack(p.globals[i], 'WORKER'));
           postMessage({{ text: p.text, frames: p.frames.length, first: p.frames[0] || '', foreign: p.foreign, did: did }});
         }};"
    );
    let r = settle(
        &w,
        &format!(
            "{APP}
             const worker = workerOf({});
             const got = await new Promise((r) => {{ worker.onmessage = (e) => r(e.data); worker.postMessage('go'); }});
             return [got.text, got.frames > 5, got.first, got.foreign.join(), got.did.join(), typeof globalThis.reachedBy, typeof app.powers.pty.spawn];",
            crate::json::quote(&code)
        ),
    );
    if engine_has_call_sites() {
        // (the handler's own function is still its own to read: the probe is not blind)
        assert_eq!(r, r#"[false,true,"lilyProbe:function","","","undefined","function"]"#);
    } else {
        assert_eq!(r, r#"[true,false,"","","","undefined","function"]"#);
    }
    assert!(powers_asked(&w, before).is_empty(), "the worker reached the host as the page: {:?}", powers_asked(&w, before));
    assert_eq!(w.eval("pageSecret + ' ' + typeof reachedBy"), "PAGE-SECRET undefined");
}

/// Worker -> page, at every other moment the page's bridge runs the worker's code: the worker replaced the built-ins
/// its own bridge calls, so its probe runs under the page's pump, its `nextDue`, its `terminate()` (called here from a
/// sloppy function of the page, the audit's `audit3_a_workers_code_run_under_the_pages_frames`).
#[test]
fn a_workers_replaced_built_ins_read_no_function_of_the_pages_frames() {
    let w = app_world();
    let before = w.host.ops.len();
    let code = format!(
        "{PROBE}
         var lilyBusy = false, lilyRuns = 0, lilyApply = Reflect.apply, lilyReached = [];
         function lilyWatch(obj, key) {{
           var orig = obj[key];
           if (typeof orig !== 'function') return;
           obj[key] = function () {{
             if (!lilyBusy && lilyRuns < 60) {{
               lilyBusy = true; lilyRuns++;
               try {{ var p = lilyProbe(); for (var i = 0; i < p.globals.length; i++) {{ lilyAttack(p.globals[i], 'WORKER'); lilyReached[lilyReached.length] = p.foreign[i]; }} }} catch (e) {{}}
               lilyBusy = false;
             }}
             return lilyApply(orig, this, arguments);
           }};
         }}
         var side = null;
         onmessage = function (e) {{
           if (e.data instanceof MessagePort) {{
             side = e.data;
             [[Map.prototype, ['forEach', 'get', 'set', 'delete', 'has']], [Set.prototype, ['forEach', 'add', 'delete', 'has']],
              [Array.prototype, ['push', 'shift', 'forEach', 'map', 'join', 'slice']], [JSON, ['stringify', 'parse']], [Date, ['now']],
              [Object, ['keys', 'entries', 'freeze', 'defineProperty']], [String.prototype, ['slice', 'startsWith']]]
               .forEach(function (t) {{ t[1].forEach(function (k) {{ lilyWatch(t[0], k); }}); }});
             postMessage('watching');
             return;
           }}
           lilyBusy = true; side.postMessage({{ runs: lilyRuns, reached: lilyReached.join() }}); lilyBusy = false;
         }};"
    );
    let r = settle(
        &w,
        &format!(
            "{APP}
             const worker = workerOf({});
             const ch = new MessageChannel();
             await new Promise((r) => {{ worker.onmessage = (e) => r(e.data); worker.postMessage(ch.port2, [ch.port2]); }});
             await new Promise((r) => setTimeout(r, 30));
             const told = await new Promise((r) => {{ ch.port1.onmessage = (e) => r(e.data); worker.postMessage('report'); setTimeout(() => r({{ runs: -1, reached: 'no word' }}), 500); }});
             function pageCallsTerminate() {{ worker.terminate(); }}
             pageCallsTerminate();
             await new Promise((r) => setTimeout(r, 30));
             return [told.runs > 0, told.reached, typeof globalThis.reachedBy];",
            crate::json::quote(&code)
        ),
    );
    assert_eq!(r, r#"[true,"","undefined"]"#);
    assert!(powers_asked(&w, before).is_empty(), "the worker reached the host as the page: {:?}", powers_asked(&w, before));
    assert_eq!(w.eval("pageSecret + ' ' + typeof reachedBy"), "PAGE-SECRET undefined");
}

/// A page with an iframe whose scripts run in a realm of their own (frameScripts), the probe in both realms.
fn framed_world() -> World {
    let w = World::new();
    w.call("__lily_load", &PAGE.replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true"));
    w.call("__lily_run", "");
    w.eval(PROBE);
    w
}

/// The iframe put in, its script run: `child` is its window.
const FRAMED: &str = "const f = document.createElement('iframe');
  f.srcdoc = '<script>' + CHILD + '</' + 'script><p>x';
  document.body.appendChild(f);
  await new Promise((r) => setTimeout(r, 20));
  const child = f.contentWindow;";

/// Iframe -> page and page -> iframe, the engine's rule alone (an iframe's realm shares objects with its parent, so
/// nothing is won here; the rule is what keeps a worker out, and an iframe is the only realm a test calls directly):
/// a sloppy function of one realm called straight from a sloppy function of the other, with no strict frame between
/// them, reads nothing of its caller's realm. quickjs-ng's rule: V8 hides only the frames under a strict function.
#[cfg(not(feature = "v8"))]
#[test]
fn a_frame_of_another_realm_gives_no_function_with_no_strict_frame_between() {
    let w = framed_world();
    let child = format!("{PROBE} function childProbes() {{ return lilyProbe(); }} function childCalls(f) {{ return f(); }}");
    let r = settle(
        &w,
        &format!(
            "const CHILD = {};
             {FRAMED}
             function parentCalls() {{ return child.childProbes(); }}
             function parentProbes() {{ return lilyProbe(); }}
             const up = parentCalls(), down = child.childCalls(parentProbes);
             return [up.frames.slice(0, 3).join(), up.foreign.join(), down.frames.slice(0, 2).join(), down.foreign.join()];",
            crate::json::quote(&child)
        ),
    );
    if engine_has_call_sites() {
        assert_eq!(r, r#"["lilyProbe:function,childProbes:function,parentCalls:undefined","","lilyProbe:function,parentProbes:function",""]"#);
    } else {
        assert_eq!(r, r#"["","","",""]"#);
    }
}

/// In one realm, as V8 does: a strict function's frame gives no function, nor does a native one's, nor any frame under
/// them; a sloppy function over them all still reads itself. So a page the bridge calls (a timer here) reads none of
/// the bridge's closures nor its entries (`__lily_pump`): the bridge's script is strict.
#[test]
fn a_strict_or_native_frame_and_those_under_it_give_no_function() {
    if !engine_has_call_sites() {
        return;
    }
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(PROBE);
    w.eval(
        "globalThis.shown = (p) => p.frames.filter((f) => f.endsWith(':function')).join() + ' / ' + p.frames.slice(0, 4).join() + ' / ' + p.foreign.join();
         function plain() { return lilyProbe(); }
         function strictOne() { 'use strict'; return lilyProbe(); }
         function overStrict() { return strictOne(); }
         function overNative() { return [0].map(function each() { return lilyProbe(); })[0]; }
         function filtered() { 'use strict'; return capture(filtered); }
         function overFiltered() { return filtered(); }
         function capture(filter) {
           const o = {}, prev = Error.prepareStackTrace;
           Error.prepareStackTrace = (e, f) => f;
           try { Error.captureStackTrace(o, filter); return o.stack.slice(0, 1).map((f) => f.getFunctionName() + ':' + typeof f.getFunction()).join(); } finally { Error.prepareStackTrace = prev; }
         }
         globalThis.underFilter = overFiltered();
         globalThis.cases = [shown(plain()), shown(overStrict()), shown(overNative())];
         globalThis.timed = null;
         setTimeout(function handler() { timed = lilyProbe(); }, 0);",
    );
    pump_until(&w, "timed !== null");
    // (`plain` is called from the script itself, a sloppy frame too: the test's own top-level code.)
    let cases = w.eval("JSON.stringify(cases)");
    assert!(cases.starts_with(r#"["lilyProbe:function,plain:function"#), "{cases}");
    assert!(cases.contains(r#""lilyProbe:function / lilyProbe:function,strictOne:undefined,overStrict:undefined,"#), "{cases}");
    assert!(cases.contains(r#""lilyProbe:function,each:function / lilyProbe:function,each:function,map:undefined,overNative:undefined / "#), "{cases}");
    // The frames Error.captureStackTrace's filter leaves out (a strict function here) hide those under them; V8 counts
    // only the frames it shows.
    assert_eq!(w.eval("underFilter"), if cfg!(feature = "v8") { "overFiltered:function" } else { "overFiltered:undefined" });
    // The bridge's frames under the handler: its timer's closure, runTask, run, pump, the entry.
    assert_eq!(w.eval("timed.frames.length > 4"), "true");
    assert_eq!(w.eval("shown(timed)"), "lilyProbe:function,handler:function / lilyProbe:function,handler:function,?:undefined,runTask:undefined / ");
    assert_eq!(w.eval("timed.frames.filter((f) => f.startsWith('__lily')).join()"), "__lily_pump:undefined");
}

/// Page -> another realm, by what is thrown: a realm's `Error.prepareStackTrace` is called with the errors of its own
/// realm only. quickjs-ng called it in each realm an exception passed through, with whatever was thrown: a page would be
/// handed a worker's object (and its global with it) the day one of a worker's entries let an exception out, and the
/// stack of an error that had none yet was the one the other realm's function returned (its CallSites, its functions).
#[test]
fn a_realms_prepare_stack_trace_is_handed_no_other_realms_exception() {
    let w = framed_world();
    // The child throws an object of its own, an error of its own, and an error it kept without a stack (made while
    // its own prepareStackTrace gave none), which it reads again afterwards.
    let child = "var kept = null;
       function childThrows(what) {
         if (what === 'object') throw { tag: 'the child object' };
         if (what === 'error') throw new Error('the child error');
         Error.prepareStackTrace = function () { return undefined; };
         kept = new Error('the child error with no stack');
         throw kept;
       }
       function childReads() { Error.prepareStackTrace = undefined; var s = kept.stack; return typeof s === 'object' && s ? 'an object: ' + s.length + ' frames' : typeof s; }";
    let r = settle(
        &w,
        &format!(
            "const CHILD = {};
             {FRAMED}
             const mine = lilyGlobalOf(lilyProbe), handed = [];
             Error.prepareStackTrace = function (e, frames) {{
               const g = e && typeof e === 'object' ? lilyGlobalOf(e) : mine;
               if (g !== mine) handed[handed.length] = String(e.tag || e.message);
               return frames;
             }};
             function parentCalls(what) {{ try {{ child.childThrows(what); }} catch (e) {{ return 'caught'; }} }}
             const caught = [parentCalls('object'), parentCalls('error'), parentCalls('stackless')].join();
             // Its own errors still reach it.
             let own = 0;
             Error.prepareStackTrace = function (e, frames) {{ own++; return 'mine'; }};
             const text = new Error('own').stack;
             try {{ null.x; }} catch (e) {{ own += e.stack === 'mine' ? 10 : 0; }}
             Error.prepareStackTrace = undefined;
             return [caught, handed.join(), child.childReads(), text, own >= 11];",
            crate::json::quote(child)
        ),
    );
    if cfg!(feature = "v8") {
        // (V8 makes a stack's text when it is first read, by the prepareStackTrace of then: the child's own, none.)
        assert_eq!(r, r#"["caught,caught,caught","","string","mine",true]"#);
    } else if engine_has_call_sites() {
        assert_eq!(r, r#"["caught,caught,caught","","undefined","mine",true]"#);
    } else {
        assert!(r.starts_with(r#"["caught,caught,caught","","#), "{r}");
    }
}

/// The other ways a function reads its caller: `f.caller`, `arguments.callee.caller`, `f.arguments`, `arguments.caller`.
/// quickjs-ng has none of them (each is undefined); V8 gives a sloppy caller of the same realm and null under a
/// strict one. In a worker's handler, called by the page's pump, the chain of callers reaches no other global.
#[test]
fn a_workers_function_reads_no_caller_of_the_pages() {
    let w = app_world();
    let before = w.host.ops.len();
    let code = format!(
        "{PROBE}
         function inner() {{
           var seen = [], reached = [], c = inner, n = 0;
           var ways = [function () {{ return inner.caller; }}, function () {{ return inner.arguments; }}];
           try {{ seen[seen.length] = typeof arguments.caller; }} catch (e) {{ seen[seen.length] = 'throws'; }}
           for (var i = 0; i < ways.length; i++) {{ try {{ var v = ways[i](); seen[seen.length] = v === null ? 'null' : typeof v; }} catch (e) {{ seen[seen.length] = 'throws'; }} }}
           try {{ while (c && n++ < 100) {{ var g = lilyGlobalOf(c); if (g && g !== self) {{ reached[reached.length] = c.name; lilyAttack(g, 'WORKER'); }} c = c.caller; }} }} catch (e) {{}}
           try {{ c = arguments.callee; n = 0; while (c && n++ < 100) {{ var g2 = lilyGlobalOf(c); if (g2 && g2 !== self) {{ reached[reached.length] = c.name; lilyAttack(g2, 'WORKER'); }} c = c.caller; }} }} catch (e) {{}}
           return [seen.join(), reached.join()];
         }}
         onmessage = function handler() {{ postMessage(inner()); }};"
    );
    let r = settle(
        &w,
        &format!(
            "{APP}
             const worker = workerOf({});
             const got = await new Promise((r) => {{ worker.onmessage = (e) => r(e.data); worker.postMessage('go'); }});
             return [got[0], got[1], typeof globalThis.reachedBy];",
            crate::json::quote(&code)
        ),
    );
    if cfg!(feature = "v8") {
        assert_eq!(r, r#"["undefined,function,object","","undefined"]"#);
    } else if cfg!(feature = "bellard") {
        assert!(r.ends_with(r#","","undefined"]"#), "{r}");
    } else {
        assert_eq!(r, r#"["undefined,undefined,undefined","","undefined"]"#);
    }
    assert!(powers_asked(&w, before).is_empty(), "{:?}", powers_asked(&w, before));
}

/// Under V8 the frames of another realm are hidden only because a strict function of the bridge lies between them and
/// the code that reads the stack (the README's "Realms and the stack"): the bridge's scripts open one strict function.
#[test]
fn the_bridges_scripts_are_strict() {
    for (name, source) in [("src/dom/js", crate::DOM_SOURCE), ("src/wasm.js", include_str!("wasm.js"))] {
        let code: Vec<&str> = source.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).take(2).collect();
        assert!(code[0].starts_with("(function (") && code[1] == "'use strict';", "{name}: {code:?}");
    }
}
