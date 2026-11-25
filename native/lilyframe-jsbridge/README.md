# lilyframe-jsbridge

LilyFrame's JS bridge, the plan's `LilyFrame.JsBridge` (F3): QuickJS (quickjs-ng 0.18.0, MIT, its release amalgamation in
`vendor/quickjs-ng`) and an emulated DOM (a native core in Rust, `src/dom/`, and its JavaScript surface, `src/dom/js/`),
behind a versioned C ABI of UTF-8 strings (`include/lilyframe_jsbridge.h`). Native, so every host uses the same library:
FrogEngine's C# host through a thin P/Invoke layer (`LilyFrame.JsBridge` in FrogEngine-Csharp), FrogLight from Rust or C
without .NET. Optional: an application has it with `frog add lilyframe_jsbridge`; a LilyFrame page of the site needs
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
when the host asks for it (`"frameScripts"`) a realm of its own (a QuickJS context on the world's runtime, the same
native DOM, its own globals) where its page's scripts run.

The host's protocol: it gives the page (`__lily_load`: the tree it parsed, or the HTML itself), runs it (`__lily_run`:
the nodes put in as a parser would, each script seeing what precedes it), sends events and the time (`__lily_event`,
`__lily_pump`, `__lily_next`) and applies what changed (`__lily_mutations`: attr, text, data, raw, insert, remove, and
prop for a control's value or checkedness). The DOM asks it for boxes, focus, scrolls, files and fetches.

Measured: the same todo app in Preact 10, React 18, Vue 3, Alpine 3, jQuery 3, Lit 3 and Solid 1.9, driven as a user
would (`tests/frameworks`), equals Edge 158's serialization at each of its 9 steps: 63 of 63 (1 of 45 for the first
DOM); WPT in [DOM.md](DOM.md). countup.js 2.10.1 counts 0 to 1,234 in about 63 frames of the host's clock.

Not yet: an iframe's realm shares the wrappers of the parent's nodes, but brand checks across realms (`instanceof` of
the other realm's classes) differ from a browser's; WritableStream and the streaming HTML methods; processing
instructions in the HTML parser (WICG's declarative partial updates); layout reads beyond the box (the core's next
ABI); a detached node's memory is not given back yet.

## Canvas

A 2D context's bitmap is the bridge's own pixel buffer (`src/dom/js/0864-canvas.js`), straight RGBA as `getImageData`
gives it; the host is given a bitmap drawn into at the end of a call (`canvas`: host id, width, height, RGBA in base64)
and shows it in the canvas's box. No second graphics engine: rectangles, image data, other canvases and ImageBitmaps are
drawn through the current transform (nearest pixel, no antialiasing); paths, text and gradients keep their state and
draw no pixels. What a script can read back is what it drew.

- `toDataURL(type, quality)`, `toBlob(callback, type, quality)` and `OffscreenCanvas.convertToBlob()` encode natively
  (`src/image`, no crate): PNG (deflate of its own: LZ77 over hash chains with lazy matching, dynamic, fixed or stored
  blocks, the smallest; per-row filters chosen as libpng does), and baseline JPEG for `image/jpeg` (4:2:0, Annex K
  tables scaled by the quality, 0.92 by default, alpha onto black); any other type gives a PNG, as HTML allows. A
  canvas of no pixels gives `data:,` (`toBlob`: null).
- `getImageData`, `putImageData` (dirty rectangles, negative sizes, clipping as HTML's algorithm has them),
  `createImageData` and `ImageData` with read-only attributes; `OffscreenCanvas` and its context, in a page or a worker;
  `transferControlToOffscreen` (the placeholder canvas shows what the OffscreenCanvas draws, in a worker too, once
  transferred with `postMessage(o, [o])`); `ImageBitmap`, `createImageBitmap` (canvases, ImageBitmaps, ImageData;
  crop, resize, flipY) and `transferToImageBitmap`.
- Taint: an image, SVG image or video of another origin drawn into a bitmap (or a pattern of one, or a canvas or
  ImageBitmap it tainted) makes `toDataURL`, `toBlob`, `convertToBlob` and `getImageData` throw a `SecurityError`, as in
  a browser. data: URLs and the page's own origin are clean (a site's files: file: to file:). The host does not say
  whether an image's CORS check passed, so a `crossorigin` image of another origin taints all the same; resizing a
  tainted canvas does not clean it. The pixels and the flag live behind WeakMaps, out of the page's reach.
- Bounds: a bitmap of more than 32767 pixels a side or 2^28 pixels has none (drawing does nothing, `toDataURL` gives
  `data:,`); an ImageData past that, or that the world's memory refuses, is a `RangeError`; a data: URL is at most
  500,000,000 characters.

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

Under V8 (`src/wasm.js` over V8's own, run in every context: a page's, an iframe's realm, a worker's; `src/wasm.rs`
reads and changes the module's bytes first):

- `compile`, `instantiate`, `validate`, `Module`, `Instance`, `Memory`, `Table`, `Global`; `compileStreaming` and
  `instantiateStreaming` over the bridge's `Response` (fetch's or one made by script): type exactly `application/wasm`,
  status ok, body unused, as the JS API asks; a `Module` passes to a worker or `structuredClone` (the same compiled
  code, a Module of the receiving realm). `compile` and `instantiate` compile in the call (V8 compiles lazily: about
  1.3 ms for vscode-oniguruma's 456 KB), so the entry's time budget covers it and nothing waits on V8's threads.
- The world's limits (`LFJS_MEMORY_MB`; 0 lifts them, as VsCompiled's launcher does), after the audit of 2026-11-25:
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
