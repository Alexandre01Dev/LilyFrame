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

## One hash seed a runtime (2026-12-23)

Comments marked `LilyFrame (one hash seed a runtime)`. Tests: `a_collection_answers_the_methods_of_every_window` and
`a_removed_iframe_inside_an_iframe_is_freed` (`src/tests.rs`).

`Map`, `Set`, `WeakMap` and `WeakSet` hash their keys with a seed that upstream draws for each context. A world's realms
are contexts of one runtime and their objects pass between them: an iframe's `Map.prototype.get` on the page's map
looked in another bucket and found nothing, `Set.prototype.add` put in a second copy, and a table grown by an iframe's
`add` was hashed again with the iframe's seed, where the page's own methods lost their keys. The bridge's own lists suffered
too: an iframe inside an iframe was never freed, the iframe around it not finding in the page's Sets the WeakRefs it had to
take out (`sameWeakList`, 086-frames.js).

The seed is the runtime's: `JSRuntime.hash_seed`, drawn in `JS_NewRuntime2` from the source upstream draws a context's
from (the time in microseconds, through `xorshift64star`). A worker has a runtime of its own, hence a seed of its own.
`map_hash_key` was its one reader. Atoms, shapes and strings are hashed without a seed, upstream as here; `WeakRef` and
`FinalizationRegistry` keep lists and hash nothing.

The seed is not a protection, here or upstream: it is added by an exclusive or once the hash is made, so two keys that
fall in one bucket do so whatever the seed. A page that picks colliding keys only slows itself, and its scripts already
have a time budget. The seed is left as it is, random and not mixed into the hash.

Cost: none measured. A `Map` of 100,000 keys filled then read takes 435.2 M instructions with a seed a context and 435.6 M
with one a runtime (medians of 5 runs, release build, Apple M1 Pro; `cost_of_a_map_of_100_000_keys`, ignored by the suites).

## A module graph (security, 2026-12-23)

Comments marked `LilyFrame (graph)`. Tests: `src/tests/module_graph.rs`, also run under AddressSanitizer.

Upstream's `js_resolve_module` marks a module `resolved` before what it imports is loaded, depth first, each module's
imports loaded as it is compiled (the loader's `JS_Eval`). When one cannot be loaded, the modules under way are freed
(`js_free_modules(ctx, JS_FREE_MODULE_NOT_RESOLVED)`), but one of them that had already been marked stays in the context's
list, with its pointers to those freed. The next import that reached it read them.

- `js_resolve_module` loads the graph from a queue: all the imports of a module, then theirs. When one fails, every module
  the queue reached is unmarked: none is taken for resolved again before each of its imports was.
- The two calls that freed what was not resolved are gone: the modules that came stay for the next import, which asks
  again for what is missing. They go with their context.
- `JS_EVAL_FLAG_LILY_UNRESOLVED`: the loader (`module_loader`, `lilyjs.c`) compiles a module and loads nothing of what it
  imports. Without it each module began a graph of its own inside its importer's.
- `lily_loading_graph`: a graph asked for while another is being loaded (a loader may run scripts) is a TypeError.
- `js_create_module_function` goes through the graph from a queue too, and looks at each module that is not linked yet:
  upstream did not go under one whose function was made, which a failure could leave with imports that had none.

A graph is no longer a chain of native calls, one in the other, for each module under another: 200 modules in a chain
load as before, one of 2,000 is refused by the linking (a RangeError), which still is one.

`JS_SetModuleCompiledFunc`, `JS_GetModuleRequests`: the bridge hears of each module of a graph as soon as it is compiled,
before any of its imports is loaded, and asks its host for all of them at once (`module_compiled`, `lilyjs.c`).

## A Proxy's accessor (2026-12-24)

Comment marked `LilyFrame (a Proxy's accessor)`. Test: `a_proxy_tells_an_accessor_as_one` (`src/tests.rs`).

`js_proxy_get_own_property` kept the fields of the descriptor a `getOwnPropertyDescriptor` trap gives as fields, where its
callers read the property's kind: an accessor was told as `{ value: undefined, writable: false }`, and one that cannot be
reconfigured was refused with a TypeError ("proxy: inconsistent getOwnPropertyDescriptor"), the trap giving it unchanged.
The window of an iframe is such a Proxy (`location`, 086-frames.js). Bellard's QuickJS converts them, and so do we.

## What the allocator has given out (2026-12-31)

`JS_LilyMallocSize` (and in `quickjs-bellard/quickjs.c`): `JSMemoryUsage`'s `malloc_size` alone. `JS_ComputeMemoryUsage`
goes through every object to say the rest, and a window with a memory budget asks for this one number twice a second.
Test: `what_a_world_uses_is_said_without_going_through_it` (`src/tests.rs`).

## A collection before the limit (2027-01-01)

Comments marked `LilyFrame (a collection before the limit)`, and in `quickjs-bellard/quickjs.c`. Tests:
`a_page_that_holds_much_still_has_its_garbage_collected`, `what_is_refused_has_the_garbage_collected`
(`src/tests/memory_grant.rs`).

Upstream collects again once the heap is half as large again as the last collection left it, whatever the limit
`JS_SetMemoryLimit` gave. Under a limit of 64 MB, a world of which a collection had left 43 MB or more had its next one past
the limit: it never came, and from the day its garbage filled the rest each allocation was refused, for good.

- `lily_next_collection`: no further than three quarters of the room that is left.
- `JS_ThrowOutOfMemory`: after a refusal, the next object collects.
- `lily_collect_for`: a buffer that would pass the limit has the garbage collected first.
