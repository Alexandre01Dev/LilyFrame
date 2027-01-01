# lilyframe-jsbridge

LilyFrame's JS bridge, the plan's `LilyFrame.JsBridge` (F3): QuickJS (quickjs-ng 0.18.0, MIT, its release amalgamation in
`vendor/quickjs-ng`) and an emulated DOM (a native core in Rust, `src/dom/`, and its JavaScript surface, `src/dom/js/`),
behind a versioned C ABI of UTF-8 strings (`include/lilyframe_jsbridge.h`). Native, so every host uses the same library:
FrogEngine's C# host through a thin P/Invoke layer (`LilyFrame.JsBridge` in FrogEngine-Csharp), FrogLight from Rust or C
without .NET. Optional: an application has it with `frog add lilyframe.jsbridge`; a LilyFrame page of the site needs
none of it.

```sh
cargo build --release        # target/release/lilyframe_jsbridge.dll, liblilyframe_jsbridge.dylib, liblilyframe_jsbridge.so
cargo test --release         # the DOM from Rust alone: page scripts, events, timers, selectors, countup.js, bytecode, modules, html5lib
pwsh -File tests/smoke.ps1   # Windows: the library loaded by a plain C program (commands for macOS and Linux in smoke.c)
cargo run --release --example compile -- --site <site folder>                   # a site's build: <site>/.lily/bytecode, no .NET
cargo run --release --example compile -- site/lib.js --out site/.lily/bytecode  # some scripts only
cargo run --release --example page -- <site root> <page.html> [--wpt] [--ms n]  # a page (or a web-platform test) and its console
cargo run --release --example bench -- <library.js>[=dom]...                    # source vs bytecode: time, memory
```

## Capabilities

What a host grants a world's scripts beyond the DOM is data it declares once, right after `lfjs_new`:
`lfjs_set_capabilities(js, text, length)`, JSON or a project manifest's `capability` lines (`src/caps.rs` has the
format). Nothing declared, nothing granted. The bridge enforces the grants natively and answers its own operations
(`lily.*`, `net.*`: `src/world.rs`) before the host's callback is asked, so both hosts get the same rules without code
of their own; an API whose capability is missing throws, or rejects with, a `NotAllowedError` that names it.
`LFJS_CAPABILITIES` in the environment may only narrow the host's declaration: it turns capabilities off, keeps the
origins and limits both grant (an override's zero or negative number narrows nothing), for each boolean the more
restrictive, never adds one (a developer's override). For `net` it is a second policy, checked with the host's at each
request: both must allow the origin, the local network included, and each limit is the smaller of the two.

```text
{"net": {"allow": ["https://marketplace.visualstudio.com", "https://*.vsassets.io"], "idleTimeoutMs": 60000}}
capability net https://marketplace.visualstudio.com https://*.vsassets.io idleTimeoutMs=60000
```

- `net`: `fetch`, `XMLHttpRequest` and `WebSocket` to origins other than the page's site (below).
- The trust model (security audit of 2026-11-25, `src/trust.rs`): `fs`, `pty`, `node`, `clipboard-read`, `clipboard-write`,
  `trusted-bytecode`, `open-external`, refused by default and checked natively for each host operation (the host checks
  them again: lilyframe-host's `grants.rs`). A host grants them on the user's decision only, never because of where the
  page came from. The user's gesture (HTML's transient activation) comes from the host's `__lily_event` calls alone.
- No capability reaches a worker's scope (an isolated realm with its own DOM and copy of the DOM's script; messages
  and MessagePorts cross natively: `src/ports.rs`) nor an iframe's realm (frameScripts, same-origin pages only).
- The host's entry points (`__lily_load`, `__lily_event`...) are registered natively by the DOM, never globals: a page
  cannot call them nor replace them.
- `storage`: IndexedDB (below). `{"storage": {"app": "<application>", "quota": 104857600}}` (the application's data
  folder, made by the bridge), `{"dir": "<absolute folder>"}`, `{"memory": true}` or `capability storage` alone
  (memory only); the page's realm alone (no worker's, no iframe's).
- `scripts`: the memory the page's scripts may use, its world's and all its workers' together (`src/memory.rs`): the
  host's limit (64 MB in FrogLight and the C# host) unless a site raises it, `capability scripts memory=384M` (bytes,
  or a whole number of K, M or G; `{"scripts": {"memory": 402653184}}`). 512 MB at most: a larger value is brought
  down to it and said on the error stream; a grant never lowers the host's limit, and a world without one
  (`LFJS_MEMORY_MB=0`) keeps none. Workers count against it: a page cannot multiply its memory by starting workers.
  An iframe's page gets this line and no other capability (lilyframe-host's `grants::frame_lines`), so never more.
- Next: crypto, the GPU, audio, each a name, its JSON value documented in `caps.rs`, its check where its API
  starts (`hasCapability` / `requireCapability` in `src/dom/js/01-core.js`, `Capabilities::get` / `allows_origin`
  natively, per-world state in `World::slot`).

## The pages of one origin

An iframe's page of the origin of the page around it lives in that page's world (`lfjs_new_page`), as HTML's similar-origin
window agent has it: `parent`, `top`, `frames[0]`, `contentWindow`, `contentDocument` and `frameElement` are the things
themselves, a node goes from one document to the other with its object, an observer of one hears of the other's changes. One
of another origin has a world of its own (`lfjs_new_in_port_hub`) and shares no object: what crosses is a message. The host
says which pages are of one origin, by its own word of their origins; a page never does.

- Each page is a realm of the engine (`src/v8world.rs`, `src/lilyjs.c`) with its own globals, its own host entries, its own
  `World` on this side (its grants, its workers, its gesture) and its own host callback. The host enters the page it calls
  (`lfjs_enter_page`); an operation a script asks goes to the host of the page whose function asked it, whichever page's
  script is under way (`src/tests_pages.rs`).
- The native DOM is one for all. Each document a host shows has its records and its host ids (`Dom::add_page`), so that each
  host is told the changes of its own page alone, whoever made them; a page that another left something to do has its host
  told by `page.wake`.
- What is by document is asked of the page that shows it: a node's box or resolved style, whichever realm asks
  (`awayPage`, `src/dom/js/0869-pages.js`). A node adopted by another page's document takes that page's prototypes (Blink
  keeps the first's, whose methods are native): `instanceof` differs there, and there alone.
- A page without scripts gets its window when the page around it reaches for it (`frame.open`). An iframe with an empty page
  has a realm only once its window is used, and a host page once something is put in it (`frame.blank`, `__lily_attach`,
  `src/dom/js/08695-written.js`: `document.open`, `write` and `close` with it).
- `document.domain` brings no two origins together (Edge 159 does it in a page that is not a secure context). An iframe's
  `contentWindow` is one object wherever the iframe goes, and its own scripts are given their window itself, so
  `parent.frames[0] === window` holds there; the two are not equal once a script keeps one to compare it with the other.

Engines without realms (JavaScriptCore, Hermes) give each iframe's page a world of its own: `lfjs_new_page` answers 0.

## Realms and the stack

A world's realms (the page's, an iframe's under `frameScripts`, each worker's scope) are contexts of one engine, and one
runs while another's frames are under it: a worker's event loop runs inside its page's pump, and the page's bridge
calls its entries. A worker shares no object with its page, so the stack must hand it none: from one function of the
page it would reach the page's global (`fn.constructor('return this')()`), then everything the page holds, its powers
among them (the audit's C2-ter, 2026-11-25: under quickjs-ng a worker made the host spawn a terminal and fetch a file
in the page's name). `src/tests_frames.rs` holds the audit's probe and its variants as tests, run under each engine.

- **quickjs-ng** has V8's stack API (`Error.prepareStackTrace`, `Error.captureStackTrace`, `CallSite`), and upstream
  its `CallSite.getFunction()` gives the function of every frame. The vendored engine is changed
  (`vendor/quickjs-ng/LILYFRAME.md`): `getFunction()` gives `undefined` for a function of another realm, for a strict
  or a native one, and for every frame under such a frame; a realm's `prepareStackTrace` is called only with what its
  own realm threw. Its CallSite has no `getThis`; `f.caller` and `f.arguments` are `undefined`.
- **V8** gives `undefined` from `getFunction()` and `getThis()`, and `null` from `f.caller`, for a strict function and
  for every frame under one; it has no rule about realms that applies here (a world's realms have one security token,
  `src/v8world.rs`, since the page's bridge calls its workers' entries). So under V8 the isolation rests on this: **the
  bridge's script is strict** (`src/dom/js`, one function opened by `'use strict'` in `01-core.js`; `src/wasm.js`
  likewise), and a realm's code is only ever called by its own realm's bridge or natively, so a strict frame of the
  bridge always lies between one realm's code and another realm's frames. A sloppy function added to the bridge on
  that path would be handed to the realm above it. The same rule keeps the bridge's closures and its entries
  (`__lily_pump`...) from a page the bridge calls.
- **Bellard's QuickJS** has no `prepareStackTrace` and no CallSite: a stack is text.

What a realm still reads, under quickjs-ng and V8 alike: the names, files and positions of the frames under it, the
other realm's among them (text and numbers, no object).

**Microtasks.** The engine keeps one queue of jobs for all a world's realms, and a realm's checkpoint (after each of
its tasks) runs them all, the other realms' among them. An exception thrown by a job is its own realm's: under
quickjs-ng, `__lily_microtasks` (`src/lilyjs.c`) gives it to the realm whose job threw it, by that realm's
`__lily_report_exception` entry (its error event), and hands the realm that ran the checkpoint nothing of it (`true`:
another realm's job threw). Before, it was given to the checkpoint's realm: a page's object reached a worker's error
event, and from it the worker reached the page's global and its powers (the C2-ter audit's "Non vérifié",
2026-11-25). Under V8 `queueMicrotask` is the bridge's (`01-core.js`): its callback's exception is caught in its own
realm and reported there. Neither engine has a rejection tracker set: no realm fires `unhandledrejection`. A worker
hands its page no function (`postMessage` refuses one), so no timer, observer or promise of the page runs a worker's
code. `src/tests_microtask_realms.rs` holds these cases, run under each engine.

## A panic in a native function

What the engines call is `extern "C"`, and a panic that reaches the edge of such a function ends the process. So a panic
in a native function a script called (the native DOM's, a canvas's, an image's, an operation of the bridge, `import()`)
is caught inside it (`src/panics.rs`), with every engine, and the script gets a plain `Error` whose message is "internal
error": nothing of the panic's text, which may hold a path or a piece of another page, and which goes to stderr and to
FrogLight's report as every panic's does. The world goes on: borrows and locks are given back as the stack unwinds, the
tree is linked one node at a time, a streamed parse that panicked is over, and a change stopped midway stays as far as
it went. A panic that crosses the engine's entry (`lfjs_eval`, `lfjs_call`; V8, JavaScriptCore and Hermes) is that call's
error.

Not caught, and still the end of the process: the few functions V8's optimised code calls straight (they read a node or
a map), the network's delegate on macOS (`src/net/apple.rs`), and Node-API's functions. A panic on a request's own thread
leaves that request without an answer.

## The network

With the `net` capability, `fetch`, `XMLHttpRequest` and `WebSocket` reach other origins than the page's site over the
system's HTTP stack (`src/net`: WinHTTP on Windows, by hand, `winhttp.dll`; NSURLSession on macOS, `apple.rs`, by the Objective-C runtime, written and type-checked on Windows but not yet run on a Mac: behind the `net-apple` feature, macOS refusing the network meanwhile; refused
elsewhere), with the system's TLS, certificate validation and proxy. A same-origin request, and any request when `net`
is not granted, stays the host's (its `fetch` operation, the site's files), as before. Requests run on threads of their
own; their events wait in the world's inbox and enter the page as tasks at the next `__lily_pump` (while something is
under way `__lily_next` asks the host to come back within 8 ms): the page's thread never waits. Covered: `fetch`
(methods, headers, bodies of every kind, redirections followed natively hop by hop, `manual` and `error`,
`AbortSignal`, status and headers, the body as a stream), `XMLHttpRequest` (asynchronous only, every `responseType`,
`upload` and progress events, `timeout`, `abort`), `WebSocket` (text and binary, `close` with code and reason,
`bufferedAmount`, subprotocols, `binaryType`). No cookies: none sent, none kept, `Set-Cookie` never shown.

Instead of CORS, the host's allow list: a page reads what it may reach. The threat model and every check are at the head
of `src/net/mod.rs`: the origins, the local network (loopback, private and link-local addresses, local names, names
that resolve to them) refused unless named, WHATWG's IPv4 spellings read as addresses, Fetch's bad ports, mixed content,
forbidden request headers and methods, CR/LF in a request, credentials in a URL, response and message sizes (decompressed
bytes counted; a WebSocket message counted in the world's budget as it is assembled, 1009 beyond), a removed iframe's
requests cancelled, timeouts (`connectTimeoutMs`, `idleTimeoutMs`, a watchdog exact to 50 ms). Tests: `src/net/tests.rs`,
against HTTP and WebSocket servers of the test's own on the loopback (no internet), seeded fuzzing of the parsers.

## IndexedDB

IndexedDB 3 with the `storage` capability: the engine is Rust (`src/idb`, no crate: storage, keys' order, indexes, the
transactions' scheduling and undo, one registry per process), the Web IDL surface is `src/dom/js/0866-indexeddb.js`,
which reaches it through one native function (`__dom.idb(op, ArrayBuffer)`). Values are the window's structured clone
written as bytes (`src/idb/value.rs`), keys bytes whose order is IndexedDB's (`key.rs`). Requests run in tasks of the
page's event loop; a transaction commits when its task's microtasks are done and its requests answered.

On disk (`journal.rs`): `<folder>/<origin>-<hash>/<hash of the name>.lfidb` (SHA-256 cut to 128 bits; the folder
holds `.lilyframe-origin`, its owner, an application's folder `.lilyframe-app`: a folder of another, or one with files
and no marker, is refused), a journal of frames (a length, a CRC-32 of the length, a CRC-32 of the frame), one per
committed transaction (synced when it asked for `durability: 'strict'`), compacted into a new file renamed over it; an
interrupted last write is dropped when the database next opens (the cut bytes kept aside in `<hash>.lfidb.damaged`),
any other damage, a lying length in the middle included, refuses it (`UnknownError`, `deleteDatabase` removes it,
with the cut tails); `<hash>.lock` is held while a process has the database loaded (another process gets
`UnknownError`); on Unix the folders are 0700, the files 0600. The origin is the one of the address the host first
loaded (its `__lily_load`), never what the page says, and a world the host loads another origin in has no storage
from then on. An iframe gets a realm of its own (its scripts run) only when it is of the page's origin; another
origin's page is shown with nothing of it running (no script, no inline handler, no `javascript:` link), so a world
has one origin and one quota. The quota counts the records, the index entries, the names and a fixed cost per
database, file and record; a transaction's pending changes (its undo and redo, a range's bounds among them) are
bounded apart, by twice the quota, checked by every operation that adds to them; a key is 1 MB at most. Writes past the quota fail with `QuotaExceededError`; `navigator.storage.estimate()` gives the usage and
the quota. The threat model is at the head of `src/idb/mod.rs`. Tests: `src/tests_idb.rs` (cases after WPT's
IndexedDB files, persistence, a cut write, the quota, origins, names aimed at the disk, damaged files fuzzed, two
processes, hostile values, the audit's probes: the native heap a request makes, the multiEntry rewrite's time, forged
requests) and the modules' own.

## Bytecode compiled ahead of time

A page's scripts (and npm libraries) can be compiled to QuickJS bytecode at build time (`lfjs_compile_to_bytecode`:
`JS_Eval` with `JS_EVAL_FLAG_COMPILE_ONLY`, then `JS_WriteObject`, stripped of source and debug information by
default), in an envelope that carries the QuickJS version, the source's hash and the payload's hash (format in the
header). At run time the host gives a world the envelope of each script source it runs (`lfjs_load_bytecode`); the
script then runs from it (`JS_ReadObject`, `JS_EvalFunction`) with nothing parsed. A script changed since the build has
another hash and runs from its source; an envelope of another QuickJS or damaged is refused and the source runs.
QuickJS's bytecode reader is not safe against hostile input: only bytecode the host produced (its bundle's, its
package's) is ever given, never bytecode from the network. The emulated DOM itself is compiled once per process: the
first world compiles it, every next one runs its bytecode. A site's envelopes live in
`<site root>/.lily/bytecode/<source hash, 16 hex digits>.lfjsbc`, which FrogEngine's host (`LilyScriptBytecode`,
`LilyFrameDesktop --compile-scripts`), `examples/compile --site` and FrogLight (its bundle's JSBC section) read the same
way; the web export keeps the sources.

ES modules too: a module of the page's site is named by its path in the site (`/lib/x.js`) at build and at run time
alike (QuickJS knows a module by its name), so its bytecode serves its imports; the loader uses an envelope only when
the names agree, and `import.meta.url` is the module's address. A module keeps its debug information (no source):
`import.meta` finds its module by the name its functions carry. Compiling a module resolves nothing: QuickJS resolves a
module's imports as it creates it, so placeholders stand in and the bytecode keeps the specifiers.

Measured (`examples/bench`, Windows 11, release build, median of 15 fresh worlds; memory: QuickJS's allocations after
the script, less an empty world's):

| script | source | bytecode (stripped) | start from source | from bytecode | faster | memory after, from source | from bytecode |
|---|---|---|---|---|---|---|---|
| the emulated DOM (a world's start) | 449 KB | 341 KB | 50.8 ms (the first world compiles it) | 11.4 ms | 4.5x | - | 1991 KB |
| countup.js 2.10.1 | 6 KB | 5 KB | 0.53 ms | 0.04 ms | 12.6x | 25 KB | 15 KB |
| lodash 4.17.21 (`lodash.js`, not minified) | 531 KB | 96 KB | 15.39 ms | 2.37 ms | 6.5x | 1365 KB | 608 KB |
| marked 16.4.2 (`marked.umd.js`, minified) | 40 KB | 80 KB | 5.83 ms | 2.70 ms | 2.2x | 392 KB | 317 KB |

The todo apps (below) from their site's bytecode (`examples/compile --site`: 121 envelopes, none failing; `examples/page`,
median of 7): React 18 75 -> 48 ms and 3106 -> 2924 KB, Vue 3 86 -> 35 ms and 3559 -> 3197 KB, Lit 3 (16 modules) about
the same. A minified library's bytecode is bigger than its source, yet it starts faster and takes less memory.

`build.rs` compiles quickjs-ng, `src/lilyjs.c` and `src/dombind.c` with the platform's C compiler through the `cc` crate
(its only dependency, build time only). No quickjs-libc: scripts get no file, network or process access; one world per
page, a memory limit, a stack limit and a time budget per call (an endless loop is stopped, the world goes on).

## Sources in V8's memory

V8 keeps a script's or a module's source for as long as the page lives (lazy compilation, `Function.toString`). Two
things keep that copy small (measured on VsCompiled web, whose workbench bundle is 29.5 million characters):

- **One byte a character** (`src/latin1.rs`). V8 stores a source holding a single character above U+00FF as a two-byte
  string. The workbench bundle, with 1631 box-drawing characters in its comments, took 59 MB instead of 29.5 MB. Those
  characters are given to V8 as `\uXXXX` escapes where an escape means the same as the character: in comments, string
  literals, regular expressions, untagged templates and identifiers. A source where one cannot be escaped (a tagged
  template, U+2028 outside a string, a Unicode space between tokens) is given as it is. It takes about 55 ms for the
  workbench bundle, once a launch. What a page can tell: `Function.prototype.toString` shows the escapes, and a column
  in an error's stack counts each escape's length before it on its line. `LFJS_ESCAPE_SOURCES=0` turns it off.
- **Not in the heap at all** (`code_cache::mapped_source`, Unix). A source of 256 KB or more whose text is Latin-1
  (escaped) or ASCII is written once to the code cache's folder (`latin1-<FNV-1a>-<length>-t.bin`), mapped read-only
  and given to V8 as an external one-byte string. Clean file-backed pages are not counted in macOS's phys_footprint,
  and the system can drop them and read them back. The mapping is compared with the text byte for byte before it is
  used. Files are only ever replaced whole (renamed over) and count in the folder's quota. The workbench bundle
  (28.8 MB) and the DOM's 1 MB in every world and realm are read so. `LFJS_MAP_SOURCES=0` turns it off; without a cache
  folder, or on Windows, the text is copied into the heap.
- **A worker's script, read once** (`workers.rs`'s `without_source`, `v8world.rs`'s `big_source`). A worker's options
  reach its thread without its script's text. Its scope takes the text from the bridge once (`lily.worker.source`), and
  a big one is compiled from its mapped file, as the page's sources are. Before, the options carried the text, and so:
  - its scope kept it in its heap for the worker's life (the parsed options), in the large object space;
  - the bridge kept the options' line for the thread's life (a `malloc`ed copy);
  - that line, unique to each start (its port, its clock), was written to the code cache's folder as a source of its
    own at each start. The shared folder held 24 such files, 40 MB of its 248 MB, pushing real caches out of the quota.

  VsCompiled's two workers (1.7 MB scripts each), at 50 s: their large object spaces 6.6 and 6.9 → 0.0 and 0.3 MB.

A module's code cache file is keyed by the text V8 compiles (escaped or not), so bridges that escape and bridges that
do not, sharing one folder, keep files of their own. Otherwise V8 refuses the other's file, which is then written
again: a cache refused every other launch.

## The pages V8 gives back (macOS)

V8 frees a page of its cage by making it inaccessible and then asking the system to drop it: `mprotect(PROT_NONE)`,
then `madvise(MADV_FREE_REUSABLE)`. macOS refuses that `madvise` for a page that is no longer writable, and V8's
fallback (`MADV_DONTNEED`) drops nothing there. So the page stays in memory, dirty: out of the footprint while it is
resident, back in it once the system compresses it, for as long as the process lives. Chromium's V8 is not affected:
PartitionAlloc drops a page before it protects it.

The bridge links V8 in, so V8's `madvise` is the bridge's (`src/page_discard.rs`). It passes every call on. For that
refusal only, on pages that are all V8's (by their tag) and all inaccessible, it drops them as V8 asked:
- it makes them writable;
- it reads each page still held once (`mincore`), because the protection change took it out of the page tables, where
  the system's discard looks;
- it calls `MADV_FREE_REUSABLE`, then makes the pages inaccessible again.

The mapping is kept (the code range's is MAP_JIT). A world that let go of 40 MB of arrays kept 41 MB of dirty
inaccessible pages before, and 0 now (`the_pages_v8_gives_back_are_dropped`). `LFJS_PAGE_DISCARD=0` turns it off. The
same defect is in Electron's Node, which the bridge does not reach (unbound-electron's docs/electron-compat.md,
"Memory").

For measuring: `LFJS_TRACE_HEAP=1` prints each world's heap at each trim (physical size before and after, each space);
`LFJS_V8_FLAGS` passes V8's own flags; `LFJS_TRACE_CODE_CACHE=1` also says which sources were mapped or written.
`lfjs_heap_stats(js, &length)` (optional; FrogLight's `FROGLIGHT_STATS` asks for it every two seconds, for
unbound-electron's scalpel) gives one JSON object: `{"engine", "at", "worlds": [...]}`, the world's own first
(`"world": "page"`), then each of its workers' and their own workers' (`"world": "worker"`, `"label"`: its name, else
its script's file, a blob's or a data URL's scheme), never another world's. Each has `heap` (`total`, `used`,
`physical`, `malloced`, `external`, `limit`, `contexts`, `detached`, in bytes, the keys of unbound-electron's
`lib/heap-stats.cjs`), `code` (`code`, `bytecode`, `sources`) and each of `spaces` (`name`, `size`, `used`,
`physical`); QuickJS gives `heap.used` only. A worker gives its heap from its thread at each rest, and every two
seconds while it runs once the stats were asked for; the text is the calling thread's until its next call. V8's `code`
walks the whole heap (10 to 36 ms for VS Code's page): what asks often reads `lfjs_heap_used(js)` instead (optional;
FrogLight's memory budget, every 500 ms), the sum of those `heap.used` from the engines' totals only, a running worker's
given every two seconds once it was asked for.

## Pointer compression

On macOS on ARM64 the bridge takes the v8 crate's ptrcomp build (Cargo.toml: the crate's `v8_enable_pointer_compression`
feature, for that target only; its prebuilt library is `librusty_v8_ptrcomp_release_aarch64-apple-darwin.a.gz`, which
the crate's build downloads as it does the other one, or which `RUSTY_V8_ARCHIVE` and `RUSTY_V8_SRC_BINDING_PATH` name
on disk). V8's tagged fields are then 32 bits instead of 64, and every heap is in one cage of 4 GB. On VsCompiled web
(froglight and node, the same machine, two rounds each): 329 to 337 MB at rest at 120 s went to 293 MB, and 505 to
537 MB after use to 462 to 484 MB.

Name both files, or neither. `RUSTY_V8_ARCHIVE` alone, pointed at a full-pointer `librusty_v8.a` (a checkout's
`target/release/gn_out/obj`, which notes once gave), links a bridge that runs but has no cage:
`v8_keeps_its_heaps_in_one_pointer_compression_cage` fails on it. unbound-electron's advice to build a bridge again
(`lib/bridge-check.cjs`) names the ptrcomp pair on this target, when it is on disk.

The other targets keep full pointers. rusty_v8 152.2.0 publishes no ptrcomp prebuilt for Windows (x64 or ARM64) or for
Linux on ARM64; macOS on x86_64 and Linux on x86_64 have one, not measured yet.

The code cache's files of this build have a name of their own (`v8-<version>-ptrcomp-…`): V8 refuses a cache the
other build wrote (its read-only snapshot differs), and two builds sharing a folder would each remove the other's files
and write them again at every start.

Without pointer compression V8 maps each page of its heaps at a random address over 46 bits, and on ARM64 (unlike x64)
does not keep them inside a 4 GB range: after use, VsCompiled web's 530 V8 regions were spread over 368 different 64 GB
spans, each with page tables of its own (17 to 27 MB of page tables). The bridge moved V8's hints into one range for a
while (`src/v8_pages.rs`, an `mmap` of its own); in the cage the pages are together anyway (1.1 MB of page tables), and
that module, which then measured 10 to 14 MB worse at rest, is gone.

## Build stamp

Every build of the library, whatever its engine (QuickJS, `bellard`, `v8`), carries the commit it was built from:
`lfjs_source_stamp()` returns it, and the library's bytes hold it after `lilyframe-jsbridge-source-stamp:`, ended by a
NUL, for a tool that does not load the library. It is one of three forms:

- the 40 hex digits of the last commit that touched `native/lilyframe-jsbridge`, or its HTML parser's `native/lilyframe-html`;
- the same followed by `-dirty`, when that folder had changes not committed (`target/` is ignored, so a build never
  makes it dirty);
- `unknown`, without git (a tarball, a package's build), outside a repository that tracks the folder, or when git
  fails. The build never fails because of the stamp.

`build.rs` reads it with git and gives it to the crate as `LFJS_SOURCE_STAMP` (`src/stamp.rs`). It runs again when HEAD
moves (a commit, a checkout, a merge) by watching `HEAD` and `logs/HEAD` in the checkout's git directory, which for a
worktree is `.git/worktrees/<name>/` (`.git` is a file there). So the next build after a commit is stamped with it, and
recompiles the crate (cargo recompiles whenever a build script runs again), with QuickJS's C too, about 11 s more for a
QuickJS build. An edit of the Rust or the DOM's JavaScript alone does not run it again, so that QuickJS's C is not
compiled again at every edit: `-dirty` is read when it does run, and can be missing on a build after such an edit, or
stay after the edit is undone, until HEAD moves.

unbound-electron reads the stamp before the app's first window (`native/unbound-electron/lib/bridge-check.cjs`): from a
checkout, a bridge that lacks commits that touched this folder, or was built dirty, is a warning, and runs. What the
windows need of the bridge is refused on its own, by lines of the DOM sources the bridge carries
([electron-compat.md](../../docs/electron-compat.md#the-bridges-age)).

## The emulated DOM

Its design is in [DOM.md](DOM.md). Rust holds the data and the heavy algorithms: an arena of compact nodes with
interned names, the WHATWG HTML parser (no crate; html5lib tree construction 1 757 of 1 765), the HTML serialization,
Selectors 4, the records of what changed in the host's document. `src/dombind.c` is the glue (`__dom`). The JavaScript
surface (`src/dom/js/*.js`, one scope, compiled to bytecode once per process) is exact to the DOM, HTML and related
standards: every interface object with its prototype chain and `toStringTag`, one wrapper per node, live collections,
`Attr` and `NamedNodeMap`, `DOMTokenList`, the HTML element interfaces with their reflected attributes, forms (values,
checkedness, selectedness, activation behavior, `FormData`), styles (`CSSStyleDeclaration` over the style attribute,
constructed and element style sheets), `dataset`, focus, `Document`, `DOMImplementation`, `DOMParser` (HTML natively, XML
in a small parser), `XMLSerializer` (DOM Parsing's algorithm), `NodeIterator`, `TreeWalker`, `Range` and `StaticRange`
kept live, the event dispatch algorithm with shadow retargeting, event handlers, `AbortController`, `MutationObserver`
(transient observers, slotchange), `ResizeObserver` and `IntersectionObserver` fed by the host's boxes, `Observable`
(WICG's), custom elements (upgrades and reactions), Shadow DOM and slots, `moveBefore`, `setHTML` and the positional
`*HTML` methods with a Sanitizer, the event loop on the host's clock (a microtask checkpoint after each task,
`requestAnimationFrame` frames, `MessageChannel`), `URL` and `URLSearchParams`, `TextEncoder`/`TextDecoder`, `Blob`,
`fetch` and `XMLHttpRequest` over the host, `location` and `history` (same-document navigation, hashes, `pushState`),
storage, cookies, `matchMedia`, ES modules with import maps, and iframes: each connected iframe has its document, and
its page's scripts run in a realm of their own: that of a page the host shows ("The pages of one origin"), or, for a test
runner that shows none, when it asks for it (`"frameScripts"`), one on the same native DOM.

The host's protocol: it gives the page (`__lily_load`: the tree it parsed, or the HTML itself), runs it (`__lily_run`:
the nodes put in as a parser would, each script seeing what precedes it), sends events and the time (`__lily_event`,
`__lily_pump`, `__lily_next`) and applies what changed (`__lily_mutations`: attr, text, data, raw, insert, remove, and
prop for a control's value or checkedness). The DOM asks it for boxes, focus, scrolls, files and fetches.

Nodes a page takes out are given back. At the end of the host's `__lily_mutations` (09-host.js, `reclaimNodes`), the
arena frees each detached subtree that script cannot reach (`Dom::reclaim`): no wrapper of its nodes is alive, none is a
shadow host, no streaming parse is open. A wrapper is held strongly while its node is in a document; a detached subtree
that only its wrappers keep has them held weakly from the next pass on (`WeakRef`, as one group: script holding one of
its nodes keeps the whole subtree, with every wrapper's expandos and listeners), and the pass after the engine collected
them (`FinalizationRegistry`) frees it. Engines clear weak references in full collections only, which V8 may not run for
minutes on a busy page: once the nodes waiting for one pass 2048 (or half the live ones), the pass asks for it (V8:
moderate memory pressure, an incremental marking; QuickJS: its cycle collection). What script gets for a node
(childNodes, style, dataset, classList, attributes, live collections, a StaticRange) holds its wrapper; a live range's
boundaries and the focused or hovered element keep their subtree pass by pass; a change to a subtree held weakly makes
it strong first. Every realm then forgets what it kept by the freed ids. A freed id waits out a 5 s quarantine before a
new node gets it, so a task queued with a raw id finds the node gone (`__dom.kind` 0) rather than another one.
`LILYFRAME_KEEP_NODES=1` frees nothing; `LILYFRAME_TRACE_RECLAIM=1` prints each pass (nodes freed, in use, in the
arena). An engine without WeakRef or FinalizationRegistry keeps every wrapper strong: a detached node script reached
stays.

Measured: the same todo app in Preact 10, React 18, Vue 3, Alpine 3, jQuery 3, Lit 3 and Solid 1.9, driven as a user
would (`tests/frameworks`), equals Edge 158's serialization at each of its 9 steps: 63 of 63 (1 of 45 for the first
DOM); WPT in [DOM.md](DOM.md). countup.js 2.10.1 counts 0 to 1,234 in about 63 frames of the host's clock.

Not yet: an iframe's realm shares the wrappers of the parent's nodes, but brand checks across realms (`instanceof` of
the other realm's classes) differ from a browser's; WritableStream and the streaming HTML methods; processing
instructions in the HTML parser (WICG's declarative partial updates); layout reads beyond the box (the core's next
ABI); a document script made (DOMParser, `createHTMLDocument`) once script reached one of its nodes, and a detached
subtree hosting a shadow root, stay for the world's life.

## The console

A page's `console` calls and its uncaught exceptions reach the host as the `console` operation (`[level, text]`).
The text is what Chromium gives a console client when DevTools is not attached (Electron's `console-message`): V8's
inspector text, joined by a space (`v8/src/inspector/v8-console-message.cc`'s value builder; `v8-console.cc` gives
each method's default text and level). Nothing the page passes is run:

- strings are kept as they are, with no `%` substitution (DevTools' frontend applies the formats, V8 does not);
- numbers, booleans, `undefined` and `null` as V8 writes them; a symbol as `Symbol(description)`; a BigInt with its
  `n`; boxed primitives unwrapped;
- an array's items joined by commas: `null` and `undefined` are empty, a cycle is empty, at most 10000 items in all
  and 32 levels deep;
- a function, a date or a regular expression as its intrinsic `toString` writes it; a native error as
  `name: message`; a proxy as `[object Proxy]`; any other object as `[object Tag]` (`[object Object]`,
  `[object HTMLDivElement]`, `[object DOMException]`);
- the levels:
  - `debug`, `count` and `timeEnd` are `debug`;
  - `error` and a failed `assert` are `error`;
  - `warn` is `warn`;
  - `log` and `timeLog` are `log`;
  - every other method is `info`;
- `log` and the other methods say nothing when given no arguments. `trace`, `group`, `groupCollapsed`, `groupEnd`
  and a failed `assert` say their own name (`console.trace`). `count` says `label: n`. A label is converted with
  ToString, as in Chromium;
- an uncaught exception's line, and the `ErrorEvent`'s `message`, are `Uncaught ` followed by V8's
  `Object::NoSideEffectsToString`:
  - an error's data `name` and `message` (an accessor counts as empty);
  - a function's source, cut when over 128 characters;
  - `#<Constructor>` for an object whose `toString` is `Object.prototype`'s;
  - a `DOMException` as `name: message` (Blink's `ToStringForConsole`).

  Its line and column come from `v8::Exception::CreateMessage` in V8 builds, and from the error's stack as QuickJS
  keeps it in the others.

V8 itself runs some page code here: a getter on `Symbol.toStringTag`, an array item's getter, a date's or function's
own `toString`, a native error's `name` or `message` getters. In those places this console reads the intrinsics and
data properties instead, so its text can differ from Chromium's for such values, and nothing of the page's runs. Which
values are proxies, errors, dates and so on is told natively (`__lily_value_kind`: `v8::Value`'s `Is*` checks, and in
QuickJS the class ids each realm learns from its own intrinsics), not by `instanceof` or a property read.

One difference remains. A timer's callback that throws an error made elsewhere is placed at the line where the error
was made. Chromium places it at the line of the `throw`. The callback is called from the DOM's script, which catches
the error.

`LFJS_CONSOLE_DETAIL=1` (set, and not `0`) brings back the text this console gave before, for a developer: `%` formats,
objects as JSON, elements' HTML, errors with their stack, and indented groups. That text reads what the page passes, so
getters, `toString`, `stack` and `Error.prepareStackTrace` can run. It is read as each realm is made. The `ErrorEvent`'s
message and position are V8's either way.

Tests:
- `tests::console::console_text_is_v8s_and_runs_nothing_of_the_page` and
  `tests::console::console_detail_is_the_developers_opt_in`;
- lilyframe-host's `tests/console_text.rs`, an uncaught exception through the real bridge (`LFH_JSBRIDGE`).

## Web Crypto

`crypto.getRandomValues`, `crypto.randomUUID` and `crypto.subtle` (W3C Web Cryptography API), the same for both hosts
with no code of theirs: the primitives are the system's, called from Rust through declarations written by hand
(`src/crypto`: CNG's `bcrypt.dll` on Windows, CommonCrypto and Security.framework on macOS; no crate, no cryptography
written here), the JS surface is `src/dom/js/076-crypto.js`. Its threat model is at the head of `src/crypto/mod.rs`:
the page's JavaScript is not trusted, so keys never live in the JS heap (a `CryptoKey` holds a handle, 64 random bits,
into the native store of its realm or worker: one each, named by a token the page never sees), their algorithm, type,
usages and `extractable` are enforced natively, and the surface calls nothing at call time that a page may have
replaced (built-ins taken at start-up, records without a prototype, its own JSON). A key passes from one store to another
only as a structured clone, copied natively. Limits: a key's material 64 KiB, a world's keys 16 MiB and 100,000, an
import 256 KiB, PBKDF2's iterations times blocks 10^8; RSA generation and PBKDF2 run on a thread of their own (four
at once per world), polled from the event loop.

| | algorithms | formats |
|---|---|---|
| digest | SHA-1, SHA-256, SHA-384, SHA-512 | |
| sign, verify | HMAC, ECDSA (P-256, P-384, P-521), RSASSA-PKCS1-v1_5, RSA-PSS | |
| encrypt, decrypt | AES-GCM, AES-CBC, AES-CTR, RSA-OAEP | |
| deriveBits, deriveKey | PBKDF2, HKDF, ECDH | |
| generateKey | AES-*, HMAC, ECDSA, ECDH, RSA-* (exponent 65537) | |
| importKey, exportKey | all of the above | raw, jwk, spki, pkcs8 (as each algorithm allows) |
| wrapKey, unwrapKey | over AES-GCM, AES-CBC, AES-CTR, RSA-OAEP | raw, jwk, spki, pkcs8 |

Not implemented (a NotSupportedError says so): AES-KW, Ed25519, X25519 and the drafts' algorithms; AES-GCM with an iv
of other than 96 bits (CNG's GCM takes 96); IndexedDB does not keep CryptoKeys. macOS (`src/crypto/apple.rs`:
CommonCrypto, Security.framework) refuses besides an elliptic curve private key given without its public point. The
promises settle in a task of the bridge's event loop.

Secure context: `crypto.subtle`, `crypto.randomUUID`, `SubtleCrypto` and `CryptoKey` exist only in one, decided as a
browser does: https:, wss:, file: (the hosts' local sites), localhost, *.localhost, 127.0.0.0/8, [::1], about:blank,
about:srcdoc, data:, blob: by its creator (not blob:null at the top). An iframe's is decided by its parent as it makes
the realm (`__lily_new_realm`'s third argument), and a realm is never secure before. A host may decide it itself:
`"secureContext": true|false` in the first `__lily_load`; a later one can only lower it, the page's workers with it
(a page can call `__lily_load` itself until the host's entry points are its own; `frameScripts` and `secureContext` are
the first load's only). Every `crypto.subtle` method and `randomUUID` checks the context at each call: one taken
before a lowering throws a SecurityError. `isSecureContext` reads it. `getRandomValues` exists everywhere.

Tested by `cargo test` (`src/crypto/tests.rs`, `src/crypto/security_tests.rs`): FIPS 180, RFC 4231, RFC 6070, RFC 5869,
SP 800-38A, the GCM specification's, RFC 5903 and RFC 6979 vectors; the page's `crypto.subtle` against Node 22 on seeded
inputs (`tests/webcrypto/compare.js`, run in both: deterministic outputs byte for byte, ECDSA/RSA signatures, RSA-OAEP
ciphertexts and every key format checked across; `LFCRYPTO_SEED`, `LFCRYPTO_ROUNDS`); the threat model's properties,
with seeded fuzzing of every import format and every operation's parameters (`LFCRYPTO_FUZZ`, `LFCRYPTO_FUZZ_SEED`); the
audit's probes and its counter-check's (`src/crypto/audit_tests.rs`: invalid points and scalars, degenerate RSA keys and
mixed CRT keys, degenerate ECDSA signatures, hostile DER, AES-CTR's counter against Node, prototype pollution, a secure
context a page grants itself or reaches in an iframe's realm before its load, a page that lowers itself, the limits and
jobs, the process's cap on jobs, wiping). Under CI (or `LFCRYPTO_REQUIRE_NODE`), a missing
Node fails the comparison. The macOS backend is type-checked
elsewhere with `RUSTFLAGS="--cfg lfcrypto_apple_check" cargo check`.

## Canvas

A 2D context's bitmap is the bridge's own pixel buffer (`src/dom/js/0864-canvas.js`), straight RGBA as `getImageData`
gives it; the host is given a bitmap drawn into at the end of a call and shows it in the canvas's box. Its pixels go
as they are (`canvas.rgba`: a line of host id, width and height, then the RGBA bytes, `__lily_host`'s third argument
a typed array whose bytes the engine's glue appends to the text, never made text); a host that does not answer `1`
to it is given the base64 form instead (`canvas`: host id, width, height, RGBA in base64), and the bridge does not
ask it again. A sign-in challenge's canvas (1040 x 1140) drawn each frame made some 6 MB of base64 a frame, which
FrogLight's main thread spent most of its time encoding and decoding. No second graphics engine: rectangles, image data, images, image patterns, other
canvases and ImageBitmaps are drawn through the current transform (nearest pixel, no antialiasing); paths, text and
gradients keep their state and draw no pixels. What a script can read back is what it drew.

- `toDataURL(type, quality)`, `toBlob(callback, type, quality)` and `OffscreenCanvas.convertToBlob()` encode natively
  (`src/image`, no crate): PNG (deflate of its own: LZ77 over hash chains with lazy matching, dynamic, fixed or stored
  blocks, the smallest; per-row filters chosen as libpng does), and baseline JPEG for `image/jpeg` (4:2:0, Annex K
  tables scaled by the quality, 0.92 by default, alpha onto black); any other type gives a PNG, as HTML allows. A
  canvas of no pixels gives `data:,` (`toBlob`: null).
- `getImageData`, `putImageData` (dirty rectangles, negative sizes, clipping as HTML's algorithm has them),
  `createImageData` and `ImageData` with read-only attributes; `OffscreenCanvas` and its context, in a page or a worker;
  `transferControlToOffscreen` (the placeholder canvas shows what the OffscreenCanvas draws, in a worker too, once
  transferred with `postMessage(o, [o])`); `ImageBitmap`, `createImageBitmap` (images, canvases, ImageBitmaps,
  ImageData, Blobs; crop, resize, flipY) and `transferToImageBitmap`.
- Between the page and an iframe of its origin (a realm of its own in the same world), canvases, contexts, bitmaps,
  ImageData, patterns, gradients and Path2Ds pass as in a browser, their taint with them: a realm asks the others for
  the slots of an object it did not make, through a list that keeps none of them. A context is of its canvas's document,
  whichever realm's `getContext` made it. (WebGL's objects are still each realm's own: an iframe's WebGL functions
  refuse the page's context.)
- A removed iframe's canvas is blank to whoever draws it, as in Chromium 152. One difference remains: a page that kept
  its context still reads the pixels it had with `getImageData`, and `isContextLost()` says false (Chromium: zeros, and
  true).
- Images (`src/dom/js/03-html.js`), as Blink's `html_image_element.cc` and `image_loader.cc` have them: an img's request
  settles on a record of its image kept by its absolute URL (the HTML Standard's list of available images: at most 256
  records, 64 MiB of bytes held), never by the img's node, whose id a freed node gives up. Its size is read from the
  bytes' header natively (`__dom.imageInfo`, by lilyframe-host's `src/decode.rs`, compiled into the bridge by
  `src/image`): a site's file by the host's `image.size` (a host that does not tell: `resource.exists` first, so that a
  missing file is asked for once, then `fetch`); a `blob:` URL's bytes as the request starts (revoking the URL at once
  does not stop it); a `data:` URL's sniffed whatever type it says (Blink's decoders know a format by its signature);
  another origin's over `net` downloaded, the host keeping it to show (`image.put`, `image.bytes`). `naturalWidth` and
  `naturalHeight` are turned by the EXIF orientation (a JPEG's APP1, a PNG's eXIf); `currentSrc` is the URL chosen
  from `src` and `srcset` (the density nearest at or above `devicePixelRatio`, `src` counting as 1x; widths against
  the viewport); `complete` is true once the request settles; `decode()` resolves once the pixels are had and rejects
  with an `EncodingError` for a broken image, none, or a request another replaced. `load` fires once the size is
  known, `error` for a file the host lacks or one that is no image (Chromium's broken state).
  A lazy one (`loading=lazy`) of a page whose host answers `images.wait` with `1` waits until the host calls
  `__lily_images_near` with its id (a JSON array of them) or it is lazy no more: decided in a microtask, as Blink does,
  since a script gives an img its `src`, then its `loading`. A host that does not answer has them asked for at once.
- Drawing one (`src/dom/js/0864-canvas.js`; `drawImage`, `createPattern`, `createImageBitmap`, as Blink's
  `image_element_base.cc`, `canvas_2d_recorder_context.cc`, `canvas_pattern.cc`, `image_bitmap.cc` and
  `image_bitmap_factories.cc`): its pixels are decoded natively the first time a canvas draws it
  (`__dom.imageDecode`: turned as it shows, and its alpha rounded as Skia's premultiplied pixels give it back, as
  `image_frame.h`'s `SetRGBAPremultiply` makes them: (200, 100, 50, 128) reads back as (199, 100, 50, 128)) into an
  array of the world's own, kept by URL in a cache whose budget is a quarter of what the world's memory has left
  (`__dom.imageRoom`), at most 32 MiB, the least recently drawn let go first and the one being drawn always kept.
  Memory refused, the cache is emptied and the array asked once more; then the image draws nothing and the console
  says so once. The cache's `Map` methods are taken as the DOM starts. A broken img throws an `InvalidStateError`
  ("The HTMLImageElement provided is in the 'broken' state."); one not loaded yet, or with no or an empty `src`, draws
  nothing. `createPattern` keeps the image's pixels and its repetition (`SyntaxError` for an unknown one, `TypeError`
  when it is missing, null and "" meaning `repeat`), and `fillRect` fills with it, tiled from the user space's origin.
  `createImageBitmap(Blob)` decodes the Blob, in a window or a worker (`InvalidStateError`: "The source image could not
  be decoded.", "The ImageBitmap could not be allocated."). Formats are decode.rs's (PNG, JPEG, GIF, BMP, WebP, ICO),
  on macOS (ImageIO, its colours converted to sRGB) and Windows (WIC); elsewhere an image has its size and draws
  nothing.
- An SVG image (`src/image/svg.rs`, by the engine the hosts draw their pages' SVG with, `native/lilyframe-svg`, linked
  in) is drawn as Edge 159 draws one (`src/tests_canvas_svg.txt`): the shapes themselves at the pixels they cover, sharp
  at any size and whatever `imageSmoothingEnabled` says. Its `naturalWidth` and `naturalHeight` are what its root says in
  300 by 150, whole pixels (a percentage says nothing); on a canvas one that says no size takes the canvas's. Its
  drawings are kept with the decoded images, one for each size and place in a pixel; one that moves or grows is drawn at a
  few sizes only after its 32nd, interpolated. `createImageBitmap` draws it at the size asked for; one that does not say
  both its sides needs both of them asked for (`InvalidStateError`), and is no WebGL texture (`INVALID_VALUE`). A Blob is
  one by its type, `image/svg+xml`, alone.
- Not as in Chromium: a file that is not well-formed XML, or has no SVG namespace, may still be an SVG image; an `image`
  of another file in one draws nothing (Chromium: a broken image's icon); one with animations is drawn without them
  (Chromium: as they begin, or as they are when its img is in the page); `createImageBitmap` of one that says no size, both asked for, draws it (Edge 159: a blank bitmap).
  `premultiplyAlpha: 'none'` and `colorSpaceConversion: 'none'` are not honoured (the pixels are always as
  Chromium shows the image); an animated image draws its first frame; images draw at the nearest pixel, whatever
  `imageSmoothingEnabled` says; a pattern's `setTransform` is ignored, and only `fillRect` fills with one; `sizes` is
  not parsed (100vw); the taint looks at every URL of `src` and `srcset` (Blink at the one chosen), so a `srcset`
  naming another origin taints even when the page's own image is chosen; an image of an Electron app's scheme, or of a
  page from the web in unbound-electron, is asked of the main process again the first time a canvas draws it (a
  request its session's `webRequest` listeners see), the host keeping no copy of it for the bridge.
- To a worker (a realm that shares no object with the page: the audit of lily/wasm-canvas, E7), an `ImageData` or an
  `ImageBitmap` (cloned, or transferred: the sender's closed) passes as its size and its pixels, copied by the bridge
  into the message that `src/ports.rs` carries, and becomes an object of the worker's own; an ImageBitmap's taint is
  written by the sending bridge from its own slots beside the message, never in its text. An `OffscreenCanvas` is transferred
  only (`DataCloneError` otherwise; `InvalidStateError` once it has a context): the worker gets an OffscreenCanvas of
  its own of the same size and, when the original was a placeholder's, the id of a native port to the page's realm. At
  the end of each turn of its event loop the worker sends the bitmap it drew there (size, pixels, taint), and the page
  makes it its canvas element's bitmap as it takes it: the host shows it, `toDataURL` and `drawImage` read it, a
  tainted frame taints the placeholder for good. The worker never holds the element. A frame larger than what a world's
  messages may hold at once (64 MiB, a pixel byte of 128 or more counting two: from some 2,900 x 2,900 pixels, less
  when other messages wait) is lost, and the console says so; the element keeps showing the frame before.
- Taint: an image, SVG image or video of another origin drawn into a bitmap (or a pattern of one, or a canvas or
  ImageBitmap it tainted) makes `toDataURL`, `toBlob`, `convertToBlob` and `getImageData` throw a `SecurityError`, as in
  a browser. data: URLs and the page's own origin are clean (a site's files: file: to file:). The host does not say
  whether an image's CORS check passed, so a `crossorigin` image of another origin taints all the same; resizing a
  tainted canvas does not clean it. The pixels and the flag are kept behind WeakMaps whose methods are taken before the
  page's first script, and a message carries a bitmap's taint beside its text (ports.rs), so that a page cannot clean a
  bitmap it sends nor one it receives by what it writes.
- What a page that replaces the realm's built-ins has of them: nothing. An `<img>` of another origin a page from the web
  shows is decoded for the canvas that draws it, in an array of the page's realm. Those arrays are made, copied and
  filled by built-ins taken before the page's first script, read by index for the rest or by native functions, held in
  objects without a prototype and in no array or Map; the page's arguments are converted before the taint is asked, and
  nothing else is drawn while an image is (`InvalidStateError`: only such a page meets it). The rules are the comment
  "Pixels" of `src/dom/js/0864-canvas.js`. Two tests keep them: `src/tests/pixel_sources.rs` reads the sources for a line
  that breaks one (`px.length`, `px.slice()`, an object with pixels and a prototype...; a line that must says why, in a
  comment `(pixels: ...)`), and lilyframe-host's `tests/foreign_answers.rs` plays a page whose built-ins all look at what
  they are given, then fourteen ways to have a picture's pixels from a canvas that says it is clean. This is care, not a
  wall: pixels held natively behind a handle would be out of reach whatever the code does. A film's picture is not
  covered yet: it comes as text (`media.picture`), which a replaced built-in may see.
- Bounds: a bitmap of more than 32767 pixels a side or 2^28 pixels has none (drawing does nothing, `toDataURL` gives
  `data:,`); an ImageData past that, or that the world's memory refuses, is a `RangeError`; a data: URL is at most
  500,000,000 characters.

Images are tested by `cargo test` (the pixel cases on macOS and Windows, where an image decodes): `src/image`'s
`an_images_info_is_its_size_as_it_shows` and `an_image_file_is_decoded_turned_and_rounded_as_chromium_draws_it`;
`src/tests_media.rs`'s `a_site_image_loads_with_its_size_and_draws` (from a host that tells sizes and from one that
does not), `an_images_exif_orientation_turns_it_as_chromium_shows_it`, `blob_and_data_url_images_draw`,
`create_pattern_tiles_an_image`, `create_image_bitmap_decodes_a_blob_in_windows_and_workers`,
`create_image_bitmap_of_an_image_keeps_its_pixels_and_flips`, `a_broken_image_throws_when_drawn_and_decode_rejects_it`,
`a_missing_image_is_not_fetched_when_the_host_says_it_has_no_such_file`,
`srcset_chooses_the_image_and_current_src_says_which` and `decoded_images_past_the_budget_are_dropped_not_the_world`;
`src/net/tests.rs`'s `an_image_of_another_origin_is_drawn_into_a_canvas_and_taints_it` (a loopback server, `net`
granted: drawn, then `getImageData` throws a `SecurityError`); and lilyframe-host's `tests/canvas_images.rs` (the
host's `image.size`, `image.bytes` and image types).

## WebAssembly

Only the V8 bridge has WebAssembly (QuickJS has none, and an interpreter would be a dependency). In the QuickJS
bridges `WebAssembly` stays absent (`typeof WebAssembly` is `"undefined"`, so feature tests take their fallback), and
using it throws a `ReferenceError` that says so: "WebAssembly is not defined: this JavaScript engine (QuickJS) has no
WebAssembly: run the application with the bridge built on V8 ...".

How a host chooses V8 for an application that needs it: the bridge is chosen by the library the host loads, built
with `cargo build --release --lib --features v8` (`RUSTY_V8_ARCHIVE` may point at a local `rusty_v8.lib` so nothing is
downloaded; on Windows with `RUSTFLAGS=-C target-feature=+crt-static`). FrogLight takes it from `FROG_JSBRIDGE`
(`FROG_JSBRIDGE=C:\...\lilyframe_jsbridge_v8.dll`), or from the project's `lilyframe_jsbridge` package when the
project lists one (a package for an application that needs WebAssembly carries the V8 library); VsCompiled's launcher
(`vscompiled.ps1 -Js v8`) does that. The C# host loads the library its build copies (`-p:LilyJsBridgeBuilt=<the V8
build's folder>`).

`LFJS_V8_FLAGS` gives V8 flags to every world of the process, separated by spaces, as Chromium's `--js-flags`
(`LFJS_V8_FLAGS="--expose-gc --max-semi-space-size=1"`). V8 reads them once, before its first world: a heap's sizes are
set when it is made. unbound-electron passes an Electron app's `--js-flags` to its windows' pages this way.
The bridge gives one itself, before them: `--no-turboshaft-loop-unrolling`. A loop V8 15.2 unrolls is no longer
stopped at its budget nor at its memory limit when what it does at each turn is a call to V8's own code
(`for (;;) new Array(1000)`). Its price on loops of numbers is 0 to 11 %, but 77 % on a 4 x 4 matrix product written as
three loops of 4: written flat, that one costs the same as before, and is faster than the loops ever were (2.7 times).
Tests: `a_loop_is_stopped_at_its_time_whatever_it_does`, `a_loop_is_stopped_at_its_memory_whatever_it_keeps`.

Under V8 (`src/wasm.js` over V8's own, run in every context: a page's, an iframe's realm, a worker's; `src/wasm.rs`
reads and changes the module's bytes first):

- `compile`, `instantiate`, `validate`, `Module`, `Instance`, `Memory`, `Table`, `Global`; `compileStreaming` and
  `instantiateStreaming` over the bridge's `Response` (fetch's or one made by script): type exactly `application/wasm`,
  status ok, body unused, as the JS API asks; a `Module` passes to a worker or `structuredClone` (the same compiled
  code, a Module of the receiving realm): its compiled code waits natively under a random token, which is all the
  message carries, and the receiving realm claims it once (counted in the world meanwhile, at most 4096 waiting). A
  message that never arrives gives its Modules back: posted to a port whose peer is closed, waiting for a port that is
  closed (a terminated worker's), dropped unread by its realm; and one that waits more than two minutes is forgotten
  (a `messageerror` if it is taken after all).
  `src/wasm.js` hands that park and claim to its realm's DOM natively (`__dom.wasm()`), never on a global. `compile` and `instantiate` compile in the call (V8 compiles lazily: about
  1.3 ms for vscode-oniguruma's 456 KB), so the entry's time budget covers it and nothing waits on V8's threads.
- The world's limits (`LFJS_MEMORY_MB`; 0 lifts them, as VsCompiled's launcher does; a site's `capability scripts
  memory=` raises the memory limit up to 512 MB, shared with the world's workers), after the audit of 2026-11-25:
  - a module of more than `LFJS_WASM_MODULE_MB` (64 MB by default) or a quarter of the world's memory is a
    `CompileError`; a module counts for three times its bytes while it lives (its bytes, code and metadata);
  - every memory is reserved at its maximum (V8 commits pages only as it grows, but nothing outside a module sees it
    grow): what it declares, brought within half of what the world has left and within its initial size doubled or a
    sixteenth of the limit more, whichever is more (src/wasm.rs rewrites a module's memories so; a module whose memory
    limits this reader does not know is refused, never passed on unclamped). A memory a script makes, an instance (its
    module's memories) or a module that does not fit is a `RangeError`; a module compiled when there was more room is
    made again within the room left when it is instantiated. Growing never passes a reservation. The rule, in one
    sentence: each memory takes at most half of the room left, so the reservations together never pass the limit, no
    module without a maximum can starve the JS heap, and a module that wants to grow further gets a `RangeError`, as
    in a browser out of memory. VsCompiled runs without a limit (`LFJS_MEMORY_MB=0`), so none of this touches its
    modules (vscode-oniguruma's `onig.wasm` keeps its own maximum);
  - in a world with a limit, a resizable `ArrayBuffer` or growable `SharedArrayBuffer` (which V8 reserves outside the
    world's allocator) is not made, by any way to its constructor; JSPI (`WebAssembly.Suspending`, `promising`), whose
    suspended stacks lie outside every count, is not there at all;
  - the JS heap (V8's heap limit: reaching it stops the script, never the process, even for one allocation bigger than
    the heap), the ArrayBuffers (an allocator of the world's) and the reservations are counted together
    (`lfjs_memory_used`); over the limit, checked every 20 ms while a script runs (after a collection) and before each
    entry (after a collection and the tasks it posted, which give back what was collected), the script is stopped and
    the world finished: every later entry answers `LFJS_INTERRUPTED`, "out of memory", and the host frees the world
    (FrogLight and the C# host do so at once), its memory then back.
  - Everything in `src/wasm.js` runs on functions taken before the page's first script, and the counting is native: a
    page that replaces a built-in (`WeakMap`, `Reflect`, `@@toStringTag`...) changes nothing of it; a memory
    descriptor is read once.
- An endless loop in WebAssembly is stopped by the entry's time budget like any script; a module reaches nothing but
  its imports; the bridge's natives are reachable from `src/wasm.js` alone. A module's validation is not interrupted
  (at most a few hundred ms for the largest module allowed).
- `LFJS_TRACE_WASM=1` prints each compilation and instantiation with its time and its exported memories.

## Node programs

Under V8 (unix), the bridge also runs programs written for Node on isolates of its own, each on a thread of its own,
in the host's process: `lfjs_node_start(options, length, on_exit, user)` / `lfjs_node_stop(id)` (`src/node/`). Node's
API is JavaScript over the host's system calls, sockets and processes; native addons load through the part of N-API
in `src/node/napi.rs`. VsCompiled's extension host runs on it (`VSCOMPILED_EXTHOST=inproc`), lent to its plugin by
LilyFrame's host (`lf_plugin_node`).

A host can talk to a program it started as a parent talks to a child process. `lfjs_node_start_piped(…, on_output,
user)` gives back its stdout, stderr, `process.send` messages and disconnect. `lfjs_node_input(id, kind, bytes,
length)` gives it stdin, stdin's end, messages and the host's disconnect. That is what a page granted `node` uses
through `lilyframe.node`: an application's back-end in the window's process (examples/NodeBackend). What it has of
Node, what it lacks, and what it saves: docs/node-isolate.md.

```sh
cargo build --release --features v8 --example node   # the runner: target/release/examples/node <script> [args...]
bash tests/node/run.sh                                # every case of tests/node/cases, in node and in the runtime, compared
```
