# lilyframe-jsbridge

LilyFrame's JS bridge, the plan's `LilyFrame.JsBridge` (F3): QuickJS (quickjs-ng 0.18.0, MIT, its release amalgamation in
`vendor/quickjs-ng`) and an emulated DOM (`src/dom.js`, embedded), behind a versioned C ABI of UTF-8 strings
(`include/lilyframe_jsbridge.h`). Native, so every host uses the same library: FrogEngine's C# host through a thin
P/Invoke layer (`LilyFrame.JsBridge` in FrogEngine-Csharp), FrogLight from Rust or C without .NET. Optional: an
application has it with `frog add lilyframe-jsbridge`; a LilyFrame page of the site needs none of it.

```sh
cargo build --release        # target/release/lilyframe_jsbridge.dll, liblilyframe_jsbridge.dylib, liblilyframe_jsbridge.so
cargo test --release         # the DOM from Rust alone (page scripts in order, events, timers, selectors, countup.js)
pwsh -File tests/smoke.ps1   # Windows: the library loaded by a plain C program (commands for macOS and Linux in smoke.c)
```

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
