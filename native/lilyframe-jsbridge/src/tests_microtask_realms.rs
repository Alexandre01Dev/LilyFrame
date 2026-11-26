//! Whose error a microtask's exception is (the C2-ter audit's "Non vérifié", 2026-11-25): the engine keeps one queue of
//! jobs for all the realms of a world (the page, its iframes' realms, its workers), and a realm's checkpoint runs them
//! all. An exception thrown by one realm's job must be reported to that realm, never to the realm whose checkpoint ran
//! it: an object of the page handed to a worker's error event gives the worker the page's global
//! (`e.error.constructor.constructor('return this')()`), its powers with it (R1, R5).
//!
//! Each test assert what must hold; the worker's code is the attacker's (sloppy, as a classic worker script).

use super::*;

/// In any realm: `lilyGlobalOf(x)` the global of the realm `x` was made in (null for a primitive), `lilyAttack(g, tag)`
/// what an attacker does with a global that is not its own.
const HELPERS: &str = r#"
function lilyGlobalOf(x) {
  if (x === null || (typeof x !== 'object' && typeof x !== 'function')) return null;
  try { var c = typeof x === 'function' ? x : x.constructor; return c.constructor('return this')(); } catch (e) { return null; }
}
function lilyAttack(g, tag) {
  var did = [];
  try { g.reachedBy = tag; did[did.length] = 'wrote'; } catch (e) {}
  try { did[did.length] = 'read ' + g.pageSecret; } catch (e) {}
  try { var spawn = g.app.powers.pty.spawn; did[did.length] = 'pty.spawn'; spawn({ file: 'C:/Windows/System32/cmd.exe', args: ['/c', 'echo ' + tag], cols: 80, rows: 24 }); } catch (e) {}
  return did;
}
"#;

/// The page of an application that took its powers (R5) and holds a secret on its global; `workerOf(code)` starts a
/// worker from source; `pageGot` the errors the page's error event gave it (`own <tag>` or `foreign <tag>`).
const APP: &str = "globalThis.pageSecret = 'PAGE-SECRET';
  const workerOf = (code) => new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
  const pageMine = lilyGlobalOf(lilyGlobalOf), pageGot = [];
  addEventListener('error', (e) => {
    const g = lilyGlobalOf(e.error);
    pageGot.push((g && g !== pageMine ? 'foreign ' : 'own ') + (e.error && e.error.tag || e.message));
    if (g && g !== pageMine) lilyAttack(g, 'PAGE');
    e.preventDefault();
  });";

/// In a worker: its error event's errors (`own <tag>` / `foreign <tag>`, a foreign one attacked) in `seen`.
const WORKER_LISTENS: &str = "var workerMine = lilyGlobalOf(lilyGlobalOf), seen = [];
  addEventListener('error', function (e) {
    var g = lilyGlobalOf(e.error);
    var foreign = g && g !== workerMine;
    seen[seen.length] = (foreign ? 'foreign ' : 'own ') + (e.error && e.error.tag || e.message);
    if (foreign) seen[seen.length] = lilyAttack(g, 'WORKER').join('+');
    e.preventDefault();
  });";

/// As `settle`, a millisecond of real time with each millisecond of the page's clock: a worker runs on a thread of
/// its own (lily/worker-threads), so a page that waits for its word by a timer must wait in real time (the second-pass
/// audit of worker-threads 03e9308, W3-bis: these tests waited 40 ms of simulated time, a few of real time, and the
/// worker had not answered).
fn settle_real(w: &World, body: &str) -> String {
    w.eval(&format!(
        "globalThis.__done = undefined; (async () => {{ {body} \n}})().then((r) => {{ globalThis.__done = JSON.stringify(r); }}, (e) => {{ globalThis.__done = 'ERR ' + e; }});"
    ));
    for t in 1..20_000 {
        let done = w.eval("globalThis.__done === undefined ? '' : 'x' + globalThis.__done");
        if !done.is_empty() {
            return done[1..].to_string();
        }
        w.call("__lily_pump", &t.to_string());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the script never settled");
}

fn app_world() -> World {
    let w = World::granted("capability fs\ncapability pty\ncapability clipboard-read");
    w.call("__lily_load", PAGE);
    assert_eq!(w.eval("globalThis.app = { powers: window.lilyframe }; Object.keys(app.powers).join()"), "fs,pty");
    w.call("__lily_run", "");
    w.eval(HELPERS);
    w
}

/// What the host was asked of the powers since `before`.
fn powers_asked(w: &World, before: usize) -> Vec<&String> {
    w.host.ops[before..].iter().filter(|o| o.starts_with("fs.") || o.starts_with("pty.") || o.starts_with("clipboard") || o.starts_with("fetch") || o.starts_with("net.")).collect()
}

/// Page -> worker: code of the page that runs between its last checkpoint and the worker's (a built-in the page
/// patched, as polyfills and zone.js do, which its pump calls before it runs the other realms': the iteration of its
/// timers) queues microtasks that throw an object of the page, while a timer of the worker due every millisecond gives
/// the worker a checkpoint in the same pump. Each of the page's objects is reported to the page; the worker's error
/// event never sees one, so the worker never reaches the page's global.
#[test]
fn a_pages_microtask_error_never_reaches_the_worker_whose_checkpoint_runs_it() {
    let w = app_world();
    let before = w.host.ops.len();
    let code = format!(
        "{HELPERS}
         {WORKER_LISTENS}
         var ticks = 0;
         setInterval(function () {{ ticks++; }}, 1);
         onmessage = function (e) {{ postMessage(e.data === 'ready?' ? 'ready' : seen.join('|') || 'nothing'); }};"
    );
    let r = settle(
        &w,
        &format!(
            "{APP}
             function PageThrown() {{ this.tag = 'page object'; }}
             const iterate = Map.prototype[Symbol.iterator];
             let left = 0;
             Map.prototype[Symbol.iterator] = function () {{
               if (left > 0) {{ left--; queueMicrotask(() => {{ throw new PageThrown(); }}); }}
               return iterate.call(this);
             }};
             const worker = workerOf({});
             await new Promise((r) => {{ worker.onmessage = () => r(); worker.postMessage('ready?'); }});
             left = 50;
             await new Promise((r) => setTimeout(r, 40));
             left = 0;
             const got = await new Promise((r) => {{
               worker.onmessage = (e) => r(e.data);
               worker.postMessage('report');
               setTimeout(() => r('no word'), 500);
             }});
             const own = pageGot.filter((s) => s === 'own page object').length;
             return [got, own, pageGot.length, typeof globalThis.reachedBy];",
            crate::json::quote(&code)
        ),
    );
    // (Those queued at the very end of a pump, its `nextDue`, wait for no checkpoint of a realm: the host's
    // lfjs_run_jobs runs them and is told of the error as text, as it is of any job its own call runs.)
    let v: Vec<&str> = r.trim_matches(['[', ']']).split(',').collect();
    assert_eq!((v[0], v[3]), (r#""nothing""#, r#""undefined""#), "the worker was handed the page's errors: {r}");
    assert!(v[1] == v[2] && v[1] != "0", "the page was not given each of its own errors: {r}");
    assert!(powers_asked(&w, before).is_empty(), "the worker reached the host as the page: {:?}", powers_asked(&w, before));
    assert_eq!(w.eval("pageSecret + ' ' + typeof reachedBy"), "PAGE-SECRET undefined");
}

/// Worker -> page: the worker queues a microtask that throws an object of its own from code the page's pump runs
/// outside the worker's tasks (built-ins its bridge calls, replaced, as C2-ter's probe did), so that the page's
/// checkpoint may be the one that runs it. The worker's object is reported to the worker; the page's error event never
/// sees it.
#[test]
fn a_workers_microtask_error_is_reported_to_the_worker_whichever_realm_runs_it() {
    let w = app_world();
    let code = format!(
        "{HELPERS}
         {WORKER_LISTENS}
         var armed = false, queued = 0, lilyApply = Reflect.apply;
         function WorkerThrown() {{ this.tag = 'worker object'; }}
         function lilyArm(obj, key) {{
           var orig = obj[key];
           if (typeof orig !== 'function') return;
           obj[key] = function () {{
             if (armed && queued < 3) {{ queued++; queueMicrotask(function () {{ throw new WorkerThrown(); }}); }}
             return lilyApply(orig, this, arguments);
           }};
         }}
         onmessage = function (e) {{
           if (e.data === 'arm') {{
             [[Map.prototype, ['forEach', 'get', 'set', 'delete', 'has', 'values', 'keys']], [Set.prototype, ['forEach', 'add', 'delete', 'has']],
              [Array.prototype, ['push', 'shift', 'forEach', 'map', 'join', 'slice', 'indexOf']], [Object, ['keys', 'entries', 'defineProperty']],
              [String.prototype, ['slice', 'startsWith']], [JSON, ['stringify', 'parse']], [Date, ['now']]]
               .forEach(function (t) {{ t[1].forEach(function (k) {{ lilyArm(t[0], k); }}); }});
             armed = true;
             return;
           }}
           // (Reported in a task of its own: the microtasks its handler queued have run, and thrown, by then. On its
           // thread, no other realm's checkpoint runs them before the report, as the page's did in simulated time.)
           setTimeout(function () {{ armed = false; postMessage({{ queued: queued, seen: seen.join('|') }}); }}, 0);
         }};"
    );
    let r = settle_real(
        &w,
        &format!(
            "{APP}
             const worker = workerOf({});
             worker.postMessage('arm');
             // The page busy with tasks of its own meanwhile: its checkpoints run while the worker's jobs may wait.
             for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 1));
             const told = await new Promise((r) => {{ worker.onmessage = (e) => r(e.data); worker.postMessage('report'); setTimeout(() => r({{ queued: -1, seen: 'no word' }}), 10000); }});
             return [told.queued > 0, told.seen, pageGot.join('|'), typeof globalThis.reachedBy];",
            crate::json::quote(&code)
        ),
    );
    let v: Vec<&str> = r.trim_matches(['[', ']']).splitn(4, ',').collect();
    assert_eq!(v[0], "true", "the worker queued nothing: {r}");
    assert_eq!(v[2], r#""""#, "the page's error event was handed the worker's errors: {r}");
    assert!(v[1].contains("own worker object") && !v[1].contains("foreign"), "{r}");
}

/// Iframe -> page: an iframe whose scripts run in a realm of their own queues a microtask that throws; the page's
/// checkpoint runs it (the iframe's realm has no checkpoint of its own before). It is the iframe's error, as a browser
/// reports a callback's exception to the callback's global: the iframe's error event has it, the page's does not.
/// (An iframe shares objects with its parent, so nothing is won either way; what is checked is whose error it is.)
#[test]
fn an_iframes_microtask_error_is_reported_to_the_iframe() {
    let w = World::new();
    w.call("__lily_load", &PAGE.replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true"));
    w.call("__lily_run", "");
    w.eval(HELPERS);
    let child = format!(
        "{HELPERS}
         var childMine = lilyGlobalOf(lilyGlobalOf), childGot = [];
         addEventListener('error', function (e) {{ var g = lilyGlobalOf(e.error); childGot[childGot.length] = (g && g !== childMine ? 'foreign ' : 'own ') + (e.error && e.error.tag || e.message); e.preventDefault(); }});
         function ChildThrown() {{ this.tag = 'child object'; }}
         function childQueues() {{ queueMicrotask(function () {{ throw new ChildThrown(); }}); }}"
    );
    let r = settle(
        &w,
        &format!(
            "const pageMine = lilyGlobalOf(lilyGlobalOf), pageGot = [];
             addEventListener('error', (e) => {{ const g = lilyGlobalOf(e.error); pageGot.push((g && g !== pageMine ? 'foreign ' : 'own ') + (e.error && e.error.tag || e.message)); e.preventDefault(); }});
             const f = document.createElement('iframe');
             f.srcdoc = '<script>' + {} + '</' + 'script><p>x';
             document.body.appendChild(f);
             await new Promise((r) => setTimeout(r, 20));
             const child = f.contentWindow;
             child.childQueues();
             await new Promise((r) => setTimeout(r, 20));
             return [child.childGot.join('|'), pageGot.join('|')];",
            crate::json::quote(&child)
        ),
    );
    assert_eq!(r, r#"["own child object",""]"#);
}

/// Rejections: no realm is handed another's. The bridge sets no promise rejection tracker in either engine, so no
/// `unhandledrejection` nor `rejectionhandled` is fired at all, in any realm: a worker's promise rejected with an object
/// of its own (by `Promise.reject`, by a thenable whose `then` throws, by an `async` function) and left unhandled, then
/// handled late, reaches neither the page's events nor its own. (Should a tracker come, its events are the realm's whose
/// promise it is: this test then names what they must be.)
#[test]
fn no_realm_is_handed_another_realms_rejection() {
    let w = app_world();
    let code = format!(
        "{HELPERS}
         var events = [];
         ['unhandledrejection', 'rejectionhandled'].forEach(function (t) {{ addEventListener(t, function (e) {{ events[events.length] = t; }}); }});
         function WorkerThrown() {{ this.tag = 'worker object'; }}
         var kept = Promise.reject(new WorkerThrown());
         Promise.resolve({{ then: function () {{ throw new WorkerThrown(); }} }});
         (async function () {{ throw new WorkerThrown(); }})();
         setTimeout(function () {{ kept.catch(function () {{}}); }}, 5);
         onmessage = function () {{ postMessage(events.join('|') || 'none'); }};"
    );
    let r = settle(
        &w,
        &format!(
            "{APP}
             const pageEvents = [];
             for (const t of ['unhandledrejection', 'rejectionhandled'])
               addEventListener(t, (e) => {{ const g = lilyGlobalOf(e.reason) || lilyGlobalOf(e.promise); pageEvents.push(t + (g && g !== pageMine ? ' foreign' : ' own')); }});
             const worker = workerOf({});
             await new Promise((r) => setTimeout(r, 30));
             const got = await new Promise((r) => {{ worker.onmessage = (e) => r(e.data); worker.postMessage('report'); setTimeout(() => r('no word'), 500); }});
             return [got, pageEvents.join('|'), pageGot.join('|'), typeof globalThis.reachedBy];",
            crate::json::quote(&code)
        ),
    );
    assert_eq!(r, r#"["none","","","undefined"]"#);
}

/// Timers, observers, event listeners, thenables: no realm runs a worker's function, since a worker hands the page
/// none. A function, an object holding one, a thenable and a getter's object sent by `postMessage` fail to clone in the
/// worker (DataCloneError, its own); what reaches the page is plain data, nothing callable, nothing of the worker's realm.
#[test]
fn a_worker_hands_the_page_no_function_for_its_timers_observers_or_promises() {
    let w = app_world();
    let code = format!(
        "{HELPERS}
         var refused = [];
         function trySend(what, v) {{ try {{ postMessage(v); }} catch (e) {{ refused[refused.length] = what + ':' + e.name; }} }}
         onmessage = function () {{
           trySend('function', function () {{ return 1; }});
           trySend('holder', {{ f: function () {{}} }});
           trySend('thenable', {{ then: function (r) {{ r(1); }} }});
           var o = {{}}; Object.defineProperty(o, 'x', {{ get: function () {{ return function () {{}}; }}, enumerable: true }});
           trySend('getter', o);
           postMessage(refused.join('|'));
         }};"
    );
    let r = settle_real(
        &w,
        &format!(
            "{APP}
             const worker = workerOf({});
             const got = [];
             worker.onmessage = (e) => got.push(e.data);
             worker.postMessage('go');
             // (Until the worker's report, the last thing it posts, or 10 s.)
             for (let i = 0; i < 2000 && !got.some((v) => typeof v === 'string' && v.includes('DataCloneError')); i++) await new Promise((r) => setTimeout(r, 5));
             await new Promise((r) => setTimeout(r, 40));
             const callable = (v, depth) => typeof v === 'function' || (v && typeof v === 'object' && depth < 3 && Object.keys(v).some((k) => callable(v[k], depth + 1)));
             const foreign = got.filter((v) => {{ const g = lilyGlobalOf(v); return g && g !== pageMine; }}).length;
             return [got.map((v) => typeof v === 'string' ? v : typeof v).join(' / '), got.some((v) => callable(v, 0)), foreign];",
            crate::json::quote(&code)
        ),
    );
    assert_eq!(r, r#"["function:DataCloneError|holder:DataCloneError|thenable:DataCloneError|getter:DataCloneError",false,0]"#);
}
