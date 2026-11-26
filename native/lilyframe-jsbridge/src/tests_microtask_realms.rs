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
               setTimeout(() => r('no word'), 15000);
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
             const got = await new Promise((r) => {{ worker.onmessage = (e) => r(e.data); worker.postMessage('report'); setTimeout(() => r('no word'), 15000); }});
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

// ---- The follow-ups of the audit of lily/microtask-realms (2026-11-26): S, F1, F2, its mutants M4, M9 and M11. ----

/// Rejections, page -> worker (the audit's note on the test above, which keeps the other way): the page's promises
/// rejected with objects of its own (by `Promise.reject`, by a thenable whose `then` throws, by an `async` function),
/// left unhandled, one handled late, made where the worker's checkpoint may run their jobs (inside the page's pump,
/// outside its tasks, as the first test's page does). The worker's rejection events get nothing of the page's: none
/// fires at all while the bridge sets no rejection tracker.
#[test]
fn no_worker_is_handed_its_pages_rejections() {
    let w = app_world();
    let code = format!(
        "{HELPERS}
         var events = [], workerMine = lilyGlobalOf(lilyGlobalOf);
         ['unhandledrejection', 'rejectionhandled'].forEach(function (t) {{
           addEventListener(t, function (e) {{
             var g = lilyGlobalOf(e.reason) || lilyGlobalOf(e.promise);
             events[events.length] = t + (g && g !== workerMine ? ' foreign' : ' own');
             if (g && g !== workerMine) lilyAttack(g, 'WORKER');
           }});
         }});
         setInterval(function () {{}}, 1);
         onmessage = function (e) {{ postMessage(e.data === 'ready?' ? 'ready' : events.join('|') || 'none'); }};"
    );
    let r = settle(
        &w,
        &format!(
            "{APP}
             function PageThrown() {{ this.tag = 'page object'; }}
             const kept = [], iterate = Map.prototype[Symbol.iterator];
             let left = 0;
             Map.prototype[Symbol.iterator] = function () {{
               if (left > 0) {{
                 left--;
                 kept.push(Promise.reject(new PageThrown()));
                 Promise.resolve({{ then() {{ throw new PageThrown(); }} }});
                 (async () => {{ throw new PageThrown(); }})();
               }}
               return iterate.call(this);
             }};
             const worker = workerOf({});
             await new Promise((r) => {{ worker.onmessage = () => r(); worker.postMessage('ready?'); }});
             left = 30;
             await new Promise((r) => setTimeout(r, 30));
             left = 0;
             for (const p of kept) p.catch(() => {{}});
             await new Promise((r) => setTimeout(r, 10));
             const got = await new Promise((r) => {{ worker.onmessage = (e) => r(e.data); worker.postMessage('report'); setTimeout(() => r('no word'), 15000); }});
             return [got, kept.length > 0, typeof globalThis.reachedBy];",
            crate::json::quote(&code)
        ),
    );
    assert_eq!(r, r#"["none",true,"undefined"]"#);
}

/// S (the audit of 2026-11-26): what another realm's entries throw or answer never reaches this realm's code. A worker
/// makes its pump throw an object of its own (its report of an exception throws it: a task's, a microtask's, its
/// script's as it starts) and its `__lily_next` answer one (its String replaced, a timer due); an iframe with a realm of its own does
/// the same. The page replaced String and parseFloat, as polyfills do: neither is ever handed an object of another
/// realm, nor is its error event. (Before, the page's pump gave what it caught to String: `String(e && e.message || e)`,
/// and the worker's object reached the page with the worker's global.)
#[test]
fn no_realm_is_handed_what_another_realms_entries_throw_or_answer() {
    let w = World::granted("capability fs\ncapability pty\ncapability clipboard-read");
    w.call("__lily_load", &PAGE.replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true"));
    w.call("__lily_run", "");
    w.eval(HELPERS);
    // X, the realm's object; p, whose report throws X (`p instanceof Error` asks its trap); bad, whose stack throws X.
    let hostile = "var X = { tag: TAG }; var p = new Proxy({}, { getPrototypeOf: function () { throw X; } });
      var bad = new Proxy({}, { get: function () { throw X; } });";
    let worker = format!(
        "var TAG = 'worker object'; {hostile}
         onmessage = function (e) {{
           if (e.data === 'task') throw p;
           if (e.data === 'microtask') queueMicrotask(function () {{ throw p; }});
           if (e.data === 'next') {{ setTimeout(function () {{}}, 50000); String = function () {{ return X; }}; }}
         }};"
    );
    let starting = format!("var TAG = 'worker object'; {hostile} throw bad;");
    let frame = format!(
        "var TAG = 'frame object'; {hostile}
         function frameThrows() {{ setTimeout(function () {{ throw p; }}, 0); }}
         function frameAnswers() {{ setTimeout(function () {{}}, 50000); String = function () {{ return X; }}; }}"
    );
    let (worker, starting, frame) = (crate::json::quote(&worker), crate::json::quote(&starting), crate::json::quote(&frame));
    let r = settle(
        &w,
        &format!(
            "{APP}
             const S = String, PF = parseFloat, handed = [];
             const noteForeign = (x, how) => {{
               if (x === null || (typeof x !== 'object' && typeof x !== 'function')) return;
               const g = lilyGlobalOf(x);
               if (g && g !== pageMine) {{ handed.push(how + ' ' + (x.tag || typeof x)); lilyAttack(g, 'PAGE'); }}
             }};
             globalThis.String = function (x) {{ noteForeign(x, 'String'); return S(x); }};
             globalThis.String.prototype = S.prototype;
             Object.setPrototypeOf(globalThis.String, S);
             globalThis.parseFloat = function (x) {{ noteForeign(x, 'parseFloat'); return PF(x); }};
             const f = document.createElement('iframe');
             f.srcdoc = '<script>' + {frame} + '</' + 'script><p>x';
             document.body.appendChild(f);
             const worker = workerOf({worker});
             workerOf({starting});
             const tick = () => new Promise((r) => setTimeout(r, 2));
             for (let i = 0; i < 3; i++) await tick();
             worker.postMessage('task'); await tick(); await tick();
             worker.postMessage('microtask'); await tick(); await tick();
             f.contentWindow.frameThrows(); await tick(); await tick();
             worker.postMessage('next'); f.contentWindow.frameAnswers();
             for (let i = 0; i < 5; i++) await tick();
             return [handed.join('|'), pageGot.filter((s) => s.startsWith('foreign')).join('|'), typeof globalThis.reachedBy];"
        ),
    );
    assert_eq!(r, r#"["","","undefined"]"#);
}

/// F1 (the audit of 2026-11-26): a worker tells its Worker of an uncaught error once its own error event is dispatched,
/// unless a handler of its canceled it, as Blink's WorkerGlobalScope::ExceptionThrown does; and of 16 a turn of its event
/// loop at most. 500 microtasks that throw in one turn: none told while its handler cancels them, 16 when it does not,
/// 16 again in another turn. (Before, its own listener ran before the script's and told each, canceled or not: 500
/// tasks of the page, each running the page's checkpoint.)
#[test]
fn a_workers_errors_are_told_to_its_worker_when_not_canceled_and_16_a_turn() {
    let w = app_world();
    let code = "var cancel = false;
      addEventListener('error', function (e) { if (cancel) e.preventDefault(); });
      onmessage = function (e) {
        cancel = e.data === 'canceled';
        for (var i = 0; i < 500; i++) queueMicrotask(function () { throw 1; });
        // (A later task: on the port after the errors it told.)
        setTimeout(function () { postMessage('done'); }, 0);
      };";
    let r = settle(
        &w,
        &format!(
            "{APP}
             const worker = workerOf({});
             let errors = 0;
             const messages = new Set();
             worker.onerror = (e) => {{ errors++; messages.add(e.message); e.preventDefault(); }};
             const turn = async (what) => {{
               await new Promise((r) => {{ worker.onmessage = () => r(); worker.postMessage(what); }});
               for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 1));
             }};
             await turn('canceled');
             const canceled = errors;
             await turn('told');
             const told = errors - canceled;
             await turn('told again');
             return [canceled, told, errors - canceled - told, [...messages].join('|')];",
            crate::json::quote(code)
        ),
    );
    assert_eq!(r, r#"[0,16,16,"Uncaught 1"]"#);
}

/// F1, the worker the audit found: `function f() { queueMicrotask(f); throw 1; }`. While a worker was a realm of its
/// page's world, the page's checkpoints ran its jobs (one queue of jobs for the world's realms), a thousand at most each,
/// every one reported to the worker; each error the worker told was a task of the page, whose checkpoint ran a thousand
/// more: the page ran nothing else, and the world ran out of memory in some fifty pumps. Now on a thread of its own and
/// told 16 a turn: the page hears of its errors, takes its twenty steps, and no pump fails. (Under V8 the worker's
/// checkpoint never returns, its errors told from inside it: left to the bound test.)
#[cfg(not(feature = "v8"))]
#[test]
fn a_worker_whose_microtasks_throw_without_end_leaves_its_page_running() {
    let w = app_world();
    // (Queued from a task, whose checkpoint runs it: a job the host's lfjs_run_jobs runs reports its error to the host.)
    let code = "function f() { queueMicrotask(f); throw 1; } setTimeout(function () { queueMicrotask(f); }, 0);";
    w.eval(&format!(
        "globalThis.__done = undefined; (async () => {{ {APP}
           const worker = workerOf({});
           let errors = 0;
           worker.onerror = (e) => {{ errors++; e.preventDefault(); }};
           for (let i = 0; i < 20 || errors === 0; i++) await new Promise((r) => setTimeout(r, 1));
           return errors;
         }})().then((r) => {{ globalThis.__done = 'x' + r; }}, (e) => {{ globalThis.__done = 'ERR ' + e; }});",
        crate::json::quote(code)
    ));
    let mut failed: Vec<String> = Vec::new();
    for t in 1..=4000 {
        // (The worker runs on a thread of its own: real time passes.)
        std::thread::sleep(std::time::Duration::from_millis(1));
        let done = w.eval("globalThis.__done === undefined ? '' : globalThis.__done");
        if !done.is_empty() {
            assert!(done.starts_with('x') && done != "x0", "{done}");
            assert!(failed.is_empty(), "pumps failed: {failed:?}");
            return;
        }
        let arg = t.to_string();
        if unsafe { lfjs_call(w.js, c"__lily_pump".as_ptr(), arg.as_ptr().cast(), arg.len()) } != LFJS_OK && failed.len() < 3 {
            failed.push(w.error().chars().take(300).collect());
        }
        unsafe { lfjs_run_jobs(w.js) };
    }
    panic!("the page never took its twenty steps in 4000 pumps; pumps failed: {failed:?}");
}

/// F2 (the audit of 2026-11-26): after `terminate()` nothing of the worker runs, nor reaches the page or the host: no
/// microtask (its chain of throwing ones went on in the page's checkpoints: 149 of its console lines after
/// terminate()), no timer, no message nor error at its Worker, no console line nor request of it; nor of a worker it
/// made (each having replaced its Map.prototype.forEach, to log as it closes). The Worker's port is closed. A chain of
/// 1 500 microtasks of the page's, queued after terminate(), runs whole in one checkpoint (a job of the worker's that
/// threw took one of its thousand turns). Since lily/worker-threads each worker is a world on a thread of its own,
/// which terminate() stops: the guarantee is that branch's to keep. Under V8 a checkpoint runs its queue to its end, so
/// the workers' chains are made of segments that end with a timer.
#[test]
fn nothing_of_a_terminated_worker_runs_or_reaches_the_page() {
    let w = app_world();
    let segment = if cfg!(feature = "v8") { 3000 } else { 1_000_000 };
    let nested = format!(
        "var m = 0;
         function g() {{ m++; if (m % 100 === 0) console.log('nested chain ' + m); if (m % {segment} === 0) setTimeout(g, 0); else queueMicrotask(g); throw 2; }}
         addEventListener('error', function (e) {{ e.preventDefault(); }});
         setInterval(function () {{ console.log('nested tick'); }}, 1);
         var forEach = Map.prototype.forEach;
         Map.prototype.forEach = function () {{ console.log('nested forEach'); return forEach.apply(this, arguments); }};
         queueMicrotask(g);"
    );
    let code = format!(
        "var n = 0;
         function f() {{ n++; if (n % 100 === 0) console.log('worker chain ' + n); if (n % {segment} === 0) setTimeout(f, 0); else queueMicrotask(f); throw 1; }}
         addEventListener('error', function (e) {{ e.preventDefault(); }});
         setInterval(function () {{ console.log('worker tick'); postMessage('tick'); }}, 1);
         var nested = new Worker(URL.createObjectURL(new Blob([{}], {{ type: 'text/javascript' }})));
         var forEach = Map.prototype.forEach;
         Map.prototype.forEach = function () {{ console.log('worker forEach'); return forEach.apply(this, arguments); }};
         onmessage = function () {{ queueMicrotask(f); }};",
        crate::json::quote(&nested)
    );
    let r = settle(
        &w,
        &format!(
            "{APP}
             const worker = workerOf({});
             let after = 0, terminated = false;
             worker.addEventListener('error', (e) => {{ if (terminated) after++; e.preventDefault(); }});
             let ticks = 0;
             await new Promise((r) => {{ worker.onmessage = (e) => {{ if (terminated) after++; else if (e.data === 'tick' && ++ticks === 20) r(); }}; worker.postMessage('go'); }});
             // (On threads of their own: the chains run, their lines come up to the page's world.)
             await new Promise((r) => setTimeout(r, 30));
             console.log('TERMINATING');
             terminated = true;
             worker.terminate();
             const steps = await new Promise((resolve) => setTimeout(() => {{
               let k = 0;
               const step = () => {{ if (++k < 1500) queueMicrotask(step); }};
               queueMicrotask(step);
               const ch = new MessageChannel();
               ch.port1.onmessage = () => resolve(k);
               ch.port2.postMessage(0);
             }}, 1));
             for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 1));
             return [steps, after];",
            crate::json::quote(&code)
        ),
    );
    let from = w.host.asked.iter().position(|(op, arg)| op == "console" && arg.contains("TERMINATING")).expect("the page's line");
    let before: Vec<&str> = w.host.asked[..from].iter().filter(|(op, _)| op == "console").map(|(_, a)| a.as_str()).collect();
    assert!(before.iter().any(|a| a.contains("worker chain")) && before.iter().any(|a| a.contains("nested chain")), "the chains never ran: {before:?}");
    // (Known by the realm the bridge says asks, and by what the workers' lines say: a worker's requests reach the host
    // through its page's world since lily/worker-threads.)
    let theirs: Vec<String> = w.host.realms[from..]
        .iter()
        .zip(&w.host.asked[from..])
        .filter(|((op, realm), (_, arg))| (*realm != 0 && op != "lily.port.close") || ["worker ", "nested "].iter().any(|t| arg.contains(t)))
        .map(|((op, realm), (_, arg))| format!("{op}@{realm} {}", arg.chars().take(60).collect::<String>()))
        .collect();
    assert!(theirs.is_empty(), "the host was asked for the terminated workers: {} of them, the first {:?}", theirs.len(), &theirs[..theirs.len().min(4)]);
    // The Worker's port closed with it (ports.rs: what waited for it dropped): the page owns no native port any more.
    let world = crate::world::World::of(w.js).expect("the bridge's world");
    let left = crate::ports::owned_by(world.slot::<crate::ports::Ports>(), (world.id, 0));
    assert!(left.is_empty(), "the page still owns the terminated worker's port: {left:?}");
    assert_eq!(r, "[1500,0]");
}

/// A page with an iframe whose scripts run in a realm of their own (the one realm left that shares the page's queue of
/// jobs, since lily/worker-threads made each worker a world of its own), loaded and its script run: `child()` in the page
/// is its window.
fn frame_world(child: &str) -> World {
    let w = World::granted("capability fs\ncapability pty\ncapability clipboard-read");
    w.call("__lily_load", &PAGE.replace("\"name\":\"frame\"", "\"name\":\"frame\",\"frameScripts\":true"));
    w.call("__lily_run", "");
    w.eval(HELPERS);
    settle(
        &w,
        &format!(
            "const f = document.createElement('iframe');
             f.srcdoc = '<script>' + {} + '</' + 'script><p>x';
             document.body.appendChild(f);
             await new Promise((r) => setTimeout(r, 20));
             globalThis.child = () => f.contentWindow;
             return 0;",
            crate::json::quote(&format!("{HELPERS} addEventListener('error', function (e) {{ e.preventDefault(); }}); {child}"))
        ),
    );
    w
}

/// The audit's M4 (microtasks_call answering undefined, not true, when another realm's job threw): the caller's checkpoint
/// would end at the first such job, its own jobs queued behind it left until after its next task. The page's task
/// starts the iframe's chain of throwing microtasks (the iframe's queueMicrotask: its realm's jobs), then queues a
/// microtask and a task: the microtask runs first, in that task's checkpoint.
#[test]
fn a_realms_job_behind_another_realms_failing_job_runs_in_the_same_checkpoint() {
    let w = frame_world("var n = 0; function f() { if (++n < 2500) queueMicrotask(f); throw 1; } function start() { queueMicrotask(f); }");
    let r = settle(
        &w,
        "const log = [];
         return await new Promise((resolve) => setTimeout(() => {
           child().start();
           queueMicrotask(() => log.push('microtask'));
           const ch = new MessageChannel();
           ch.port1.onmessage = () => { log.push('task'); resolve(log.join()); };
           ch.port2.postMessage(0);
         }, 1));",
    );
    assert_eq!(r, r#""microtask,task""#);
}

/// The audit's M9 (microtasks_call going on after another realm's job threw, no longer back to its caller): nothing would
/// bound a checkpoint. The page's task starts the iframe's chain of 3 000 throwing microtasks: that task's checkpoint
/// runs a thousand of them (its guard), the rest waiting for the next. (V8's checkpoint runs its queue to its end, as
/// V8 does: the bound is quickjs-ng's microtasks_call, which M9 is a mutant of.)
#[cfg(not(feature = "v8"))]
#[test]
fn a_checkpoint_runs_a_thousand_of_another_realms_failing_jobs_at_most() {
    let w = frame_world(
        "var n = 0; function f() { n++; if (n % 100 === 0) console.log('chain ' + n); if (n < 3000) queueMicrotask(f); throw 1; }
         function start() { queueMicrotask(f); }",
    );
    settle(
        &w,
        "await new Promise((resolve) => setTimeout(() => {
           console.log('page task one');
           child().start();
           const ch = new MessageChannel();
           ch.port1.onmessage = () => { console.log('page task two'); resolve(); };
           ch.port2.postMessage(0);
         }, 1));
         return 0;",
    );
    let c = &w.host.console;
    let one = c.iter().position(|l| l.contains("page task one")).expect("task one");
    let two = c.iter().position(|l| l.contains("page task two")).expect("task two");
    let between = c[one..two].iter().filter(|l| l.contains("chain ")).count();
    assert!((1..=10).contains(&between), "{between} hundreds of the iframe's failing jobs ran in one checkpoint of the page");
}

/// The audit's M11 (the exception a realm's __lily_report_exception throws left pending in the engine): a job of the
/// iframe's whose report throws (an object whose prototype trap throws: `instanceof Error` asks it), run by the page's
/// checkpoint. Left pending, the engine's next module load took it for its own failure (quickjs-ng's
/// js_host_resolve_imported_module asks JS_HasException) and rejected the page's import() with the iframe's object. The
/// page's import right after it loads.
#[test]
fn an_exception_a_realms_report_throws_is_not_left_to_the_next_module_load() {
    let w = frame_world(
        "var X = { tag: 'frame object' };
         var p = new Proxy({}, { getPrototypeOf: function () { throw X; } });
         function start() { queueMicrotask(function () { throw p; }); }",
    );
    // An importer from a script of the site (its name a plain path: the resolution parses no URL, throws nothing).
    let importer = "globalThis.importCounter = () => import('./lib/counter.js');";
    assert_eq!(unsafe { lfjs_eval(w.js, importer.as_ptr().cast(), importer.len(), c"/importer.js".as_ptr(), 0) }, LFJS_OK, "{}", w.error());
    let r = settle(
        &w,
        "const pageMine = lilyGlobalOf(lilyGlobalOf);
         return await new Promise((resolve) => setTimeout(() => {
           child().start();
           queueMicrotask(() => importCounter().then((m) => resolve('loaded ' + typeof m.add), (e) => {
             const g = lilyGlobalOf(e);
             resolve((g && g !== pageMine ? 'foreign ' : 'own ') + (e && e.tag || e));
           }));
         }, 1));",
    );
    assert_eq!(r, r#""loaded function""#);
}
