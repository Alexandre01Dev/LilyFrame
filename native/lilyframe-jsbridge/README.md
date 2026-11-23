# lilyframe-jsbridge

LilyFrame's JS bridge, the plan's `LilyFrame.JsBridge` (F3): QuickJS (quickjs-ng 0.18.0, MIT, its release amalgamation in
`vendor/quickjs-ng`) and an emulated DOM (`src/dom.js`, embedded), behind a versioned C ABI of UTF-8 strings
(`include/lilyframe_jsbridge.h`). Native, so every host uses the same library: FrogEngine's C# host through a thin
P/Invoke layer (`LilyFrame.JsBridge` in FrogEngine-Csharp), FrogLight from Rust or C without .NET. Optional: an
application has it with `frog add lilyframe_jsbridge`; a LilyFrame page of the site needs none of it.

```sh
cargo build --release        # target/release/lilyframe_jsbridge.dll, liblilyframe_jsbridge.dylib, liblilyframe_jsbridge.so
cargo test --release         # the DOM from Rust alone (page scripts in order, events, timers, selectors, countup.js, bytecode)
pwsh -File tests/smoke.ps1   # Windows: the library loaded by a plain C program (commands for macOS and Linux in smoke.c)
cargo run --release --example compile -- site/lib.js --out site/.lily/bytecode   # a build's bytecode, no .NET
cargo run --release --example bench -- <library.js>[=dom]...                     # source vs bytecode: time, memory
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
first world compiles `dom.js`, every next one runs its bytecode. A site's envelopes live in
`<site root>/.lily/bytecode/<source hash, 16 hex digits>.lfjsbc`, which FrogEngine's host (`LilyScriptBytecode`,
`LilyFrameDesktop --compile-scripts`) and FrogLight read the same way; the web export keeps the sources.

Measured (`examples/bench`, Windows 11, release build, median of 15 fresh worlds; memory: QuickJS's allocations after
the script, less an empty world's):

| script | source | bytecode (stripped) | start from source | from bytecode | faster | memory after, from source | from bytecode |
|---|---|---|---|---|---|---|---|
| the emulated DOM (dom.js) | 53 KB | 46 KB | 5.53 ms | 0.85 ms | 6.5x | 335 KB | 239 KB |
| countup.js 2.10.1 | 6 KB | 5 KB | 0.53 ms | 0.04 ms | 12.6x | 25 KB | 15 KB |
| lodash 4.17.21 (`lodash.js`, not minified) | 531 KB | 96 KB | 15.39 ms | 2.37 ms | 6.5x | 1365 KB | 608 KB |
| marked 16.4.2 (`marked.umd.js`, minified) | 40 KB | 80 KB | 5.83 ms | 2.70 ms | 2.2x | 392 KB | 317 KB |

A minified library's bytecode is bigger than its source, yet it starts faster and takes less memory. jQuery 3.7.1 does
not load in the emulated DOM yet (its selector engine finds no `document` where it expects one).

`build.rs` compiles quickjs-ng and `src/lilyjs.c` with the platform's C compiler through the `cc` crate (its only
dependency, build time only). No quickjs-libc: scripts get no file, network or process access; one world per page,
a memory limit, a stack limit and a time budget per call (an endless loop is stopped, the world goes on).

## The emulated DOM

The DOM holds the page's tree; the host gives it the page (`__lily_load`), runs its scripts (`__lily_run`), sends
events and the time (`__lily_event`, `__lily_pump`) and applies the changes it reports (`__lily_mutations`: attribute,
text, insert, remove…) to its own document. The protocol is in the header.

Covered: `window` (the global object, an `EventTarget`), `document` (`getElementById`, `querySelector(All)`,
`getElementsByTagName/ClassName/Name`, `createElement`, `createTextNode`, `createDocumentFragment`, `body`, `head`,
`documentElement`, `title`, `readyState`, `activeElement`, `currentScript`), nodes (tree navigation, `textContent`,
`appendChild`, `insertBefore`, `removeChild`, `replaceChild`, `remove`, `append`, `prepend`, `before`, `after`,
`replaceWith`, `replaceChildren`, `cloneNode`, `contains`, `compareDocumentPosition`, `isEqualNode`), elements
(`tagName`, attributes and their reflected properties, `classList`, `dataset`, `style` over the inline style,
`innerHTML`/`outerHTML` with an HTML fragment parser, `insertAdjacentHTML/Text/Element`, `matches`, `closest`,
`getBoundingClientRect` and the offset/client sizes from the host's layout, `click()`, `focus()`, `value`, `checked`,
`disabled`, `hidden`), selectors (type, universal, id, class, attributes with every operator and `i`, the four
combinators, structural pseudo-classes, `:not`, `:is`, `:where`, `:has`, `:empty`, `:root`, `:scope`, form states),
events (listeners with capture, `once`, `on…` properties and attributes, capture → target → bubble,
`stopPropagation`, `preventDefault`, `Event`, `CustomEvent`, `MouseEvent`, `KeyboardEvent`, `InputEvent`,
`FocusEvent`; a label clicks its control), timers on the host's clock (`setTimeout`, `setInterval`,
`requestAnimationFrame`, `requestIdleCallback`, `queueMicrotask`, `performance.now()`), `console`, `fetch` (what the host
answers: FrogEngine's, the site's own files), `localStorage`/`sessionStorage` (in memory), `location`, `history` (inert),
`navigator`, `screen`, `matchMedia` (never matches), `innerWidth/innerHeight/devicePixelRatio`. Scripts run in document
order, each seeing only the elements before it, their top-level declarations shared; then `defer`/`async`/module
scripts, `DOMContentLoaded`, `load`.

Proof with a real npm library: countup.js 2.10.1 (MIT, no dependency; `tests/npm`) counts 0 to 1,234 in about 63 frames
of the host's clock (`a_real_npm_library_counts_up_in_the_emulated_dom`).

Not covered (yet): `getComputedStyle` (the inline style only), layout reads beyond the box, scrolling positions,
`MutationObserver`, `IntersectionObserver`, `ResizeObserver`, canvas, `XMLHttpRequest`, `WebSocket`, cookies, the shadow
DOM and custom elements, SVG's own interfaces, forms' submission and validation, `Range`/`Selection`, navigation by
script, `window.parent` (the frame's own window) and `postMessage`, ES modules importing other files.
