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

## Where we are (2026-11-23, the same day)

The native core and the JavaScript surface below are written; the old `dom.js` is gone.

- The todo apps in Preact 10, React 18, Vue 3, Alpine 3, jQuery 3, Lit 3 (a LitElement, ES modules) and Solid 1.9
  (solid-js/html): equal to Edge 158 at each of the 9 steps, 63 of 63, from their sources and from their bytecode.
- WPT e00a7b14 (`LilyFrameWpt`, iframes in realms of their own): 20 249 of 24 617 subtests (82.3 %) before Observable and
  the XML serializer landed; more of each file now runs to its end, so the counts are larger than at the start.

  | folder | start | now |
  |---|---|---|
  | dom (the folder's own files) | 51.8 % | 96.8 % |
  | dom/abort | 0 % | 94.6 % |
  | dom/collections | 14.3 % | 68.3 % |
  | dom/events | 28.2 % | 73.0 % |
  | dom/lists | 57.4 % | 98.4 % |
  | dom/nodes | 21.8 % | 86.6 % |
  | dom/observable | 0 % | 208 of 242 with the page runner |
  | dom/ranges | 0.4 % | 95.8 % |
  | dom/traversal | 3.8 % | 99.3 % |
  | domparsing | 1.9 % | 28.6 % (most of the rest: the streaming methods, which need WritableStream) |

- Left, by size: the streaming HTML methods and Streams; processing instructions in the HTML parser (WICG's
  declarative partial updates, about 900 subtests); brand checks across realms; tests needing WPT's `/common/` (not
  downloaded); real scrolling and layout reads (the core's next ABI); a few dozen exact rules here and there.
- A world with the DOM: 341 KB of bytecode, 11.4 ms and about 2 MB to start (`examples/bench`).

## The split

- **Rust (`src/dom/`)**: the data and the algorithms that are heavy or must be exact.
  - The tree: an arena of compact nodes (`u32` ids; parent, first and last child, previous and next sibling; kind,
    namespace, flags; the local name as an interned atom), texts in their own vector, attributes in small vectors of
    (namespace, prefix, local name atoms, value). Names and common values interned once per world.
  - The WHATWG HTML parser (tokenizer and tree construction, no crate): documents, fragments (`innerHTML`,
    `insertAdjacentHTML`, `DOMParser`, `createContextualFragment`), `<template>` contents, foreign content (SVG,
    MathML), the full named character reference table (`entities.json`, compiled in). Measured with html5lib-tests.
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
  `customElements`, `DOMParser`, `XMLSerializer`, `location`, `history`, `localStorage`, `MessageChannel`), one wrapper
  per node (identity: `===`, WeakMap keys, expando properties such as React's fibers kept), event dispatch with its
  paths, phases, retargeting and listener options, the event loop (microtasks, timers, `requestAnimationFrame` paced by
  the host's frames, `MessageChannel` tasks).

Why this split: the DOM's API surface is large and full of exact little rules that WPT checks one by one; written in
JavaScript over native primitives it stays small, readable and easy to correct test by test, and with the bytecode it
costs nothing to start. The parts that are big, hot or memory-bound are Rust.

## Wrappers and memory

A node's wrapper is created the first time script reaches the node (so expandos survive: React keeps its fiber on the
node), in one table the world's realms share (an iframe's realm and its parent see the same wrapper; the node keeps the
realm it was first given), under `Symbol.for('lily.node')`. Nodes script never touched have no wrapper at all. Today the
table holds its wrappers strongly; planned: a detached node's wrapper held weakly (`WeakRef`), and when it is collected
(`FinalizationRegistry`) the detached node and its subtree freed in the arena. Strings are interned per world (tag and attribute names, class names, common values).

## The host

The host keeps receiving what changed as the same mutation records (`__lily_mutations`), and gives the page either the
tree as before or, now, the page's HTML itself (parsed by the native parser, the same for FrogEngine's host and
FrogLight). Layout answers (`getBoundingClientRect`, `offset*`, `client*`, `scroll*`, `getComputedStyle`,
`elementFromPoint`, ResizeObserver and IntersectionObserver entries) come from the LilyFrame core's layout through the
host (`box`, and the new questions listed in the core's ABI request).

## Phases, each measured with WPT and the todo apps

1. The Rust core (arena, atoms, tree primitives, serialization) and the C glue; the JavaScript surface rewritten over
   it: interfaces and prototypes, identity, live collections, events, `MutationObserver`, the event loop.
2. The HTML parser (html5lib tree-construction tests), `innerHTML` and friends, `DOMParser`, `createHTMLDocument`.
3. Selectors 4.
4. Ranges, traversal, `AbortSignal`, custom elements and Shadow DOM (Lit), forms' reflected state, `location` and
   `history`, ES module loading with import maps (Lit, Solid, Svelte without a bundler).
5. Layout questions from the core; observers of layout.
