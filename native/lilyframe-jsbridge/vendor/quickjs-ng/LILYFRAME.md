# LilyFrame's changes to quickjs-ng 0.18.0

`quickjs-amalgam.c` is quickjs-ng's release amalgamation with LilyFrame's changes, each marked by a comment that starts
with `LilyFrame` (search for it). Taking a newer quickjs-ng means carrying them over, then running the bridge's tests.

The earlier ones are described where they are: the bodies of the functions read from bytecode, read on their first
call (`lily_lazy`), `JS_ReadModuleAs`, the memory dump (`LFJS_MEMORY_DUMP`), the message a script that uses WebAssembly
gets.

## The stack between realms (C2-ter, security, 2026-11-25)

Comments marked `LilyFrame (C2-ter)`, the guards `LilyFrame C2-ter guard G1` to `G5`. Tests: `src/tests_frames.rs`
(each guard removed fails one of them; the bridge's README, "Realms and the stack", has the model).

A world's realms are contexts of one runtime, and one runs while another's frames are under it: a worker's code
inside its page's pump. Upstream has V8's stack API (`Error.prepareStackTrace`, `Error.captureStackTrace`, `CallSite`)
and its `CallSite.getFunction()` gave the function of every frame, with no exception: a worker read the page's
functions, reached the page's global from one (`fn.constructor('return this')()`), and acted as the page.

- `lily_frame_func_shown`, `build_backtrace`, `js_new_callsite_data`: `getFunction()` gives a frame's function only
  when it is a sloppy function of the realm the trace is made in (G1: no function of another realm; G2: no strict
  function, as V8; G3: no native function, V8's built-ins being strict) and no frame above it was hidden (G4, as V8
  hides the frames under a strict function). The frames that `Error.captureStackTrace`'s filter function leaves out
  count. Otherwise it gives `undefined`. This engine's CallSite has no `getThis`, `getTypeName` or `getEvalOrigin`:
  the function was the only object of a frame it held; the name, the file and the position are strings and numbers
  made in the realm that asks.
- `lily_thrown_in_realm`, in `JS_CallInternal` after `exception:` (G5): upstream makes a backtrace, and calls the
  realm's `Error.prepareStackTrace` with the thrown value, in each function an exception leaves, when the value has no
  stack yet or the realm has not seen it. That is now done only for a primitive or an object whose prototype chain
  reaches the realm's own `Object.prototype`: a realm's function is not handed what another realm threw, and what it
  returns (its CallSites, with its own functions) is not stored as the stack of another realm's error.

Not changed: a stack's text and its CallSites still name the other realm's frames (function name, file, line), as
under V8. `Function.prototype.caller` and `arguments` are not supported by this engine (always `undefined`).

## A terminated worker's jobs (microtask-realms-suite, security, 2026-11-26)

`JS_LilyDropPendingJobs(rt, ctx)`, after `JS_ExecutePendingJob`: the pending jobs of one context removed from the
runtime's queue unrun (their values freed), the others kept in order. Upstream has no way to take a job out of the
queue but to run it. The bridge (`src/lilyjs.c`, `run_pending_job`) drops those of a terminated worker's realm, whose
chain of microtasks went on in its page's checkpoints after `terminate()`. Tests: `src/tests_microtask_realms.rs`.
