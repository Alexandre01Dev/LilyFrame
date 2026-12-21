# The emulated DOM, rebuilt: native data, a spec-exact JavaScript surface

Goal (the user, 2026-11-23): an emulated DOM good enough that the official, unmodified npm builds of React 18 and 19,
Preact 10 (hooks, compat, signals), Vue 3, Svelte 5's compiled output, Solid, Lit (custom elements, Shadow DOM), htm,
Alpine and jQuery 3 run as in a browser; native, in this crate behind `lfjs_*`, so FrogLight runs it without .NET.
Measured, not assumed: WPT `dom/` and `domparsing/` per folder (`LilyFrameWpt`), and the same todo app in each framework
driven as a user would and compared with Edge 158 step by step (`tests/frameworks`, `LilyFrameWpt --pages`).

## Where we start (2026-11-23)

WPT e00a7b14, the first emulated DOM (`src/dom.js`, a JavaScript tree): 1 665 of 9 646 subtests (17.3 %): nodes 21.8 %,
events 28.2 %, collections 14.3 %, traversal 3.8 %, ranges 0.4 %, abort and observable 0 %, domparsing 1.9 %. The todo
apps: Preact 1 of 9 steps equal to Edge, React 18, Vue 3, Alpine 3, jQuery 3: 0 (no MutationObserver, no
createHTMLDocument, no real interface objects for `instanceof`, nodes not usable as WeakMap keys).

## Where we are (2026-11-23, 15 h)

The native core and the JavaScript surface below are written; the old `dom.js` is gone.

- The todo apps in Preact 10, React 18, Vue 3, Alpine 3, jQuery 3, Lit 3 (a LitElement, ES modules) and Solid 1.9
  (solid-js/html): equal to Edge 158 at each of the 9 steps, 63 of 63, from their sources and from their bytecode.
- WPT e00a7b14 (`LilyFrameWpt`, iframes in realms of their own), eighth run: 23 005 of 24 642 subtests (93.4 %).

  | folder | start | 4th run | 8th run |
  |---|---|---|---|
  | dom (the folder's own files) | 51.8 % | 96.8 % | 84.0 % (a file now running to its end, with more subtests) |
  | dom/abort | 0 % | 94.6 % | 94.6 % |
  | dom/collections | 14.3 % | 68.3 % | 88.3 % |
  | dom/events | 28.2 % | 73.0 % | 81.9 % |
  | dom/lists | 57.4 % | 98.4 % | 98.4 % |
  | dom/nodes | 21.8 % | 86.6 % | 93.9 % |
  | dom/observable | 0 % | 208 of 242 (page runner) | 86.8 % |
  | dom/ranges | 0.4 % | 95.8 % | 95.8 % (eight files out of memory at 64 MB: the WPT runner now gives 1 GB) |
  | dom/traversal | 3.8 % | 99.3 % | 99.4 % |
  | domparsing | 1.9 % | 28.6 % | 86.0 % |

  Since the eighth run (page runner): selectors' pseudo-elements and `|name` (querySelector-All 1975/1975, matches
  669/669), qualified names with colons (createDocument 434/434), DOMParser's own realm URL (four files 45/45),
  XML documents' inert scripts, Observable.from as WICG has it, the page's clock moving at each read.
- Added since the 4th run: listeners run in their own realm and stop with their document; processing instructions in
  the HTML parser (as Edge 158); the parser's scripting flag (noscript in DOMParser's and templates' documents); WHATWG
  Streams (075-streams.js) and bodies as byte streams; the streaming HTML methods (`streamHTML` and the others, Edge
  158's): the native tokenizer pauses at a chunk's end, the tree builder keeps its state and inserts into the live
  tree, logging what it changes for the script side's records, steps, sanitizer and scripts; declarative shadow roots
  (the HTML methods, the page, streams); img load and error events; the window's named properties without a Proxy.
- Left: WPT's `/common/` (about 500 subtests, not downloaded); scoped custom element registries (Edge 158 has them);
  XPath; Attr nodes as range boundaries; freeing a document script made once it reached one of its nodes, and a
  detached shadow host's subtree (see below); speed (createElement and appendChild cost
  tens of microseconds; tests written for a JIT run past their budget); what a rendering host does (computed style,
  CSS animations, network timing).
- A world with the DOM: 397 KB of bytecode, 17 to 25 ms on a loaded machine (11.4 ms before Streams, measured on a quiet
  one), about 2 MB to start (`examples/bench`).

## The split

- **Rust (`src/dom/`)**: the data and the algorithms that are heavy or must be exact.
  - The tree: an arena of compact nodes (`u32` ids; parent, first and last child, previous and next sibling; kind,
    namespace, flags; the local name as an interned atom), texts in their own vector, attributes in small vectors of
    (namespace, prefix, local name atoms, value). Names and common values interned once per world.
  - The WHATWG HTML parser (tokenizer and tree construction, no crate): documents, fragments (`innerHTML`,
    `insertAdjacentHTML`, `DOMParser`, `createContextualFragment`), `<template>` contents, foreign content (SVG,
    MathML), the full named character reference table (`entities.json`, compiled in), processing instructions as Edge
    158 reads them, the scripting flag, and streaming (`stream_open`/`stream_write`: chunks as they come, the tree built
    in place at an insertion point, every change logged for the script side). Measured with html5lib-tests (1780/1792,
    the `#script-off` cases included).
  - The HTML fragment serialization algorithm (`innerHTML`, `outerHTML`, `XMLSerializer` for HTML).
  - Selectors 4 matching (`querySelector(All)`, `matches`, `closest`): compound and complex selectors, attribute
    operators and flags, `:is`, `:where`, `:not`, `:has`, structural pseudo-classes, `:scope`, `:defined`, state
    pseudo-classes answered by the host.
  - Tree mutation primitives (insert, remove, replace with their pre-insertion validity checks), `textContent`,
    `normalize`, `cloneNode`, `compareDocumentPosition`, tree order indexes for ranges and collections.
- **C (`src/dombind.c`)**: the glue, as thin as the C# P/Invoke layer: QuickJS functions that turn their arguments into
  ids and UTF-8 slices, call the Rust functions, and turn the results back into values. No logic.
- **JavaScript (`src/dom/js/*.js`, embedded and compiled to bytecode once per process)**: the interface surface, exact to
  the specifications, over the native core: every interface object (`EventTarget`, `Node`, `CharacterData`, `Text`,
  `Comment`, `Element`, `HTMLElement` and the HTML element interfaces with their reflected attributes, `SVGElement`,
  `Document`, `DocumentFragment`, `ShadowRoot`, `Attr`, `NamedNodeMap`, `DOMTokenList`, `HTMLCollection` and `NodeList`
  (live), `CSSStyleDeclaration`, `DOMStringMap`, `Range`, `StaticRange`, `TreeWalker`, `NodeIterator`, `Event` and its
  subclasses, `CustomEvent`, `AbortController`, `MutationObserver`, `ResizeObserver`, `IntersectionObserver`,
  `customElements`, `DOMParser`, `XMLSerializer`, `location`, `history`, `localStorage`, `MessageChannel`, the Streams,
  `Observable`), one wrapper
  per node (identity: `===`, WeakMap keys, expando properties such as React's fibers kept), event dispatch with its
  paths, phases, retargeting and listener options, the event loop (microtasks, timers, `requestAnimationFrame` paced by
  the host's frames, `MessageChannel` tasks).
- **An opaque origin's page** (an iframe's page in a sandbox without `allow-same-origin`, a `data:` page: the host says
  so with `__lily_load`'s `"opaque": true`, lilyframe-host's scripts.rs) has no storage and no cookies, as in Chromium:
  reading `localStorage`, `sessionStorage` or `caches`, and reading or setting `document.cookie`, throw a
  `SecurityError` DOMException worded as Chromium's; `indexedDB.open` throws one too (src/idb: the world pinned with no
  origin, whatever the address it came from); the host never answers its `cookie.get` / `cookie.set`.

Why this split: the DOM's API surface is large and full of exact little rules that WPT checks one by one; written in
JavaScript over native primitives it stays small, readable and easy to correct test by test, and with the bytecode it
costs nothing to start. The parts that are big, hot or memory-bound are Rust.

## Wrappers and memory

A node's wrapper is created the first time script reaches the node (so expandos survive: React keeps its fiber on the
node), in one table the world's realms share (an iframe's realm and its parent see the same wrapper; the node keeps the
realm it was first given), under `Symbol.for('lily.node')`. Nodes script never touched have no wrapper at all. A node
that got one is marked held (`__dom.hold`), and its wrapper is held strongly while the node is in a document. At the end
of the host's `__lily_mutations`, the arena frees each detached subtree with no held node and no shadow host in it
(`Dom::reclaim`), a template's contents with their template; a live range's boundary or the focused, hovered or pressed
node keeps its subtree for that pass only (`__dom.keep`). A detached subtree kept only by its held nodes is reported
(`__dom.held`) and marked WEAK: its wrappers are held weakly from then on (`WeakRef`), and as one group, each keeping
the others, so that script holding any of its nodes keeps the whole subtree and what every wrapper carries (expandos,
listeners, the cached childNodes or style). Once the engine collects the group (`FinalizationRegistry`), the next pass
unholds its nodes (`__dom.unhold`) and frees the subtree. Engines clear weak references in full collections only, which
V8 may not run for minutes on a busy page (Scalpel's window reached 14,000 nodes in use between two, 769 after each):
once the nodes made WEAK since the last one pass 2048, or half the live ones, the pass asks the engine for one
(`__dom.collect`: V8's moderate memory pressure, which starts an incremental marking; QuickJS's cycle collection), and
the same window then stays between 1,400 and 3,500 nodes in use, its arena flat at 4,942. A change to a WEAK subtree (an
insertion, a removal, a shadow root, a range set in it) makes it strong first (`__dom.promoted`, read after each native
mutator, and `__dom.promote`), before any script runs; the next pass weakens what is still detached. What script gets
for a node (childNodes, children, style, dataset, classList, attributes and Attr nodes, live collections, a sheet, a
StaticRange) holds its wrapper (`pins`) and is cached by it in WeakMaps; a task about to fire at a node (an image's load
or error, a details toggle, a dialog's close) holds it until then; observers do not hold their targets, as in a browser.
Every realm forgets what it kept by the freed ids, and the ids wait out a 5 s quarantine before new nodes get them (a
task queued with a raw id finds its node gone, never another). quickjs-ng holds a FinalizationRegistry's unregister
token strongly: the token is the WeakRef, never the wrapper (which would never be collected). Left: a document script
made once it reached one of its nodes, and a detached shadow host's subtree, stay for the world's life; without WeakRef
or FinalizationRegistry every wrapper stays strong. Strings are interned per world (tag and attribute names, class
names, common values).

## The host

The host keeps receiving what changed as the same mutation records (`__lily_mutations`), and gives the page either the
tree as before or, now, the page's HTML itself (parsed by the native parser, the same for FrogEngine's host and
FrogLight). Layout answers (`getBoundingClientRect`, `offset*`, `client*`, `scroll*`, `getComputedStyle`,
`elementFromPoint`, ResizeObserver and IntersectionObserver entries) come from the LilyFrame core's layout through the
host (`box`, and the new questions listed in the core's ABI request).

`getComputedStyle` gives the resolved values of CSSOM §9 as Chromium writes them (`rgb()`, px, `normal`, `matrix()`), a
pseudo-element's too. The host answers a longhand at a time from its compiled page (`computed`: the compiler's
`resolved.rs`, the used sizes, margins and insets the layout's), kept until something changes; the bridge writes the
shorthands, the logical properties and the aliases from them. A host that does not answer is asked its `style` as before.
Not as Chromium: `oklch()`, `lab()`, `color()` and `color-mix()` are given as the `rgb()` drawn, a transform in 3D as its
`matrix()`, a grid's tracks as declared, a transition's value at its end.

## Phases, each measured with WPT and the todo apps

1. The Rust core (arena, atoms, tree primitives, serialization) and the C glue; the JavaScript surface rewritten over
   it: interfaces and prototypes, identity, live collections, events, `MutationObserver`, the event loop.
2. The HTML parser (html5lib tree-construction tests), `innerHTML` and friends, `DOMParser`, `createHTMLDocument`.
3. Selectors 4.
4. Ranges, traversal, `AbortSignal`, custom elements and Shadow DOM (Lit), forms' reflected state, `location` and
   `history`, ES module loading with import maps (Lit, Solid, Svelte without a bundler).
5. Layout questions from the core; observers of layout.
