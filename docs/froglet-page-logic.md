# A page's logic in Froglet

A page's logic in Froglet is a script beside a plain HTML and CSS page, as JavaScript is: the page's structure is its
HTML file, its look its CSS, and `logic.flet` finds elements, changes their text, classes and attributes, clones
`<template>`s and listens to events with function values, under the web's names (std.dom, the C# repository's
Docs/froglet/dom.md). The host (`lilyframe-host`, hence FrogLight) runs it natively in place of JavaScript; the same
file builds for a browser (`frog build --target web`). The code is `native/lilyframe-host/src/froglet.rs` (the world,
its loading and trust) and `native/lilyframe-host/src/froglet/dom.rs` (the page the script works on); the examples
are `native/lilyframe-host/tests/froglet_dom/todo` and scalpel v3 (`native/unbound-electron/tools/scalpel-window`).

```html
<ul id="list"></ul>
<button id="add" type="button">Add</button>
<template id="item"><li class="item"><span class="label"></span></li></template>
<script type="application/froglet" src="logic.flet"></script>
```

```froglet
include std.dom;

export fun start() {
    document.getElementById("add").addEventListener("click", fun(e: Event) {
        const row = document.getElementById("item").content.cloneNode(true);
        row.querySelector(".label").textContent = "New item";
        document.getElementById("list").append(row);
    });
}
```

Markup is never built in strings, and the script never returns effect text: the older contract below (effects returned
by `handle`, `timer`, `message`) still runs, for the pages written for it, but new pages are scripts.

## The page script (std.dom)

- **The library.** `frog build --lib logic.flet -o .lily/froglet` (Froglet's C ABI 2) exports `<prefix>_start()` and,
  because the logic includes std.dom, `<prefix>_dom_attach`, `_dom_dispatch`, `_dom_message` and `_dom_forget`. The
  host loads it under the `froglet-native` grant only, as before ([Trust](#trust-part-h)). The host lets go of a
  function the script gave once nothing it keeps names it (a timer that ran or was cleared, a listener removed): the
  library releases it with what it captured (a library built before `_dom_forget` keeps them until its runtime ends).
- **One host function.** Every page call the script makes (`getElementById`, `textContent = …`, `classList.add`,
  `append`, `addEventListener`…) is one call of the host's function (`dom::dom_host`), which answers on the world's
  copy of the page (`FrogletWorld::nodes`, built from `__lily_load`) and records each change the page must see as the
  JS bridge does (`__lily_mutations`: `attr`, `prop`, `text`, `data`, `insert`, `remove`). Nodes the script makes
  live in the world, out of the page, until it puts them in.
- **Events as a browser's.** The host's input becomes the page's events, dispatched at their target and bubbling to
  the document and the window: `pointerdown`/`mousedown`, `pointerup`/`mouseup`, `click` (`detail` 1 or 2) and
  `dblclick`, `pointermove`/`mousemove`, `wheel`, `pointerleave`/`mouseleave` (on the root, not bubbling),
  `keydown`/`keyup` on what has the focus (the body when nothing has), `beforeinput` for typed text (cancel it and the
  field does not type it), `change` with the control's value, `resize` on the window. A press released off the page
  ends on the body, so that a drag the script follows ends. An event that reaches no listener costs no call.
- **Timers and messages.** `setTimeout`/`setInterval` are the host's timers, pumped at each frame; `onMessage`
  listeners hear what the host sends the page (an unbound-electron app's main process, `webContents.send`), and
  `send(channel, payload)` goes to the main process's `ipcMain` (else the standard output).
- **Checked as on the web.** Each call is checked as the web build's runtime checks it: no `on…` or `srcdoc`
  attribute, no `javascript:`, `vbscript:` or non-raster `data:` URL, no script URL or CSS expression in a style, no
  script, frame, plug-in, base, meta, link, style, title or SVG animation made or put in the page, no children or text
  for a script, style, frame or title (`dom::check_attribute`, `DOM_REFUSED_ELEMENTS`, `DOM_REFUSED_PARENTS`). Bounded:
  500,000 nodes, trees 512 deep (200 for one insertion), 4,096 timers, 262,144 listeners, 16 MiB of text a call, 64 MiB
  of changes a turn, 20 million steps of work for one call into the script. A refusal fails the listener that asked
  (FLET3305, FLET3304 for a node the world does not have, FLET3306 past a bound), which the console reports; the page
  goes on, as a browser reports a listener's exception.
- **Nodes out of the page.** The host cannot see which handles the script still holds: past 50,000 nodes out of the
  page, the ones out the longest are let go at the end of a call (a later use fails with FLET3304).
- **Selectors.** `*`, types, `#id`, `.class`, attribute tests, `:first-child`, `:last-child`, `:only-child`,
  `:empty`, `:checked`, `:disabled`, `:enabled`, `:not()`, the four combinators and lists; others are refused.

Tests: `native/lilyframe-host/tests/froglet_dom.rs` runs the todo page's script natively and compares what it prints
(console, messages, the page's tree at each dump) line for line with what the web build printed on a small DOM for Node
(the C# repository's Tests/Froglet.Js.Tests/Web/dom); `froglet::dom`'s unit tests drive the host function directly:
the checks, the bounds, and random calls on random pages whose change records, replayed alone, must give the world's
page after every call.

## The older contract: effects

### The contract

A page names its logic with one script element:

```html
<script type="application/froglet" src="logic.flet"></script>
```

The file's name, without `.flet`, is the library's prefix. It must be a lower-case C identifier. The site's build
puts the library in `<site>/.lily/froglet/<prefix>.dll` (`.dylib`, `.so`):

```bash
frog build --lib site/logic.flet -o site/.lily/froglet --cc gcc
```

The library exports these functions; each returns the effects of the call:

| Export | Called when |
| --- | --- |
| `start(): String` | the page is loaded (required) |
| `handle(kind, action, target: String): String` | an event of type `kind` reached an element with `data-on-<kind>="<action>"`, the element itself or its nearest ancestor with one; `target` is that element's `id` (`""` without one) |
| `handleEvent(kind, action, target, detail: String): String` | the same, with the event's detail; when exported, it is called in place of `handle` |
| `timer(id: Int): String` | a timer the logic set is due |
| `message(channel, payload: String): String` | the host sent the page a message: `__lily_message` (channel `message`), or an unbound-electron app's `webContents.send` (its channel; the payload is the argument when it is one string, else the arguments' JSON) |

`handle`, `handleEvent`, `timer` and `message` are optional. The page's top-level code (its `var`s) runs when the
runtime is made.

An event's detail is one line of tab-separated fields:

| Event | Detail |
| --- | --- |
| `click`, `dblclick`, `pointerdown`, `pointerup` | `x  y  button  modifiers` (window pixels; modifiers some of `s`, `c`, `a`, `m`) |
| `keydown`, `keyup` | `key  modifiers` (the DOM's `key`: `ArrowDown`, `a`, `Enter`…) |
| `text` | the text typed, for what has the focus |
| `input`, `change` | the element's value |
| `resize` | `width  height` (the viewport, sent at the start and on each change; on the `body`'s `data-on-resize`) |

A key goes to what has the focus, or to the `body` when nothing has (as `document.activeElement`), so a
`data-on-keydown` on the `body` hears every key. A double click is two clicks within 500 ms on the same element.

Events: `data-on-click`, `data-on-input` and so on, by the event's type. A click is what a browser makes of it: a
press, then a release with button 0, sent to the nearest element that holds both the press and the release. A press
on one button released on another clicks neither. `pointerdown` and `pointerup` go out too. Other events (`keydown`,
`input`…) go by their type to their target.

Effects: one effect per line, its fields separated by tabs. In a field, a backslash, a tab and a line break are
written `\\`, `\t` and `\n`.

| Effect | What it does |
| --- | --- |
| `text <id> <text>` | the element's children replaced by the text, as `textContent` does |
| `attr <id> <name> <value>` | an attribute set; `on…` names and invalid names are refused |
| `rmattr <id> <name>` | an attribute removed |
| `log <text>` | a line in the page's console |
| `timer <n> <ms> <0\|1>` | `timer(n)` called in `ms`, and every `ms` after that when 1; the same `n` replaces it |
| `cancel <n>` | timer `n` cancelled |
| `send <channel> <payload>` | a message to the host: the main process's `ipcMain` in an unbound-electron app, else FrogLight's standard output (`froglet: message <channel> <payload>`) |
| `html <id> <markup>` | the element's children replaced by the markup (see [Structure effects](#structure-effects)) |
| `insert <parent> <before> <markup>` | the markup's nodes put in `parent`, before its child `before` (`""`: at its end) |
| `remove <id>` | the element removed, with what it holds |
| `move <id> <parent> <before>` | the element moved under `parent`, before `before` (`""`: at its end) |
| `prevent` | the event being handled has its default prevented (a key the view would act on, text it would type) |
| `focus <id>` | the element given the focus, at the next frame |
| `reveal <id>` | the element scrolled into sight in what scrolls around it, at the next frame (the nearest edge, as `scrollIntoView({block: "nearest"})`) |
| `scroll <id> <x> <y>` | the element scrolled to x, y, at the next frame |
| `title <text>` | the page's title (the window's) |

Elements are named by their `id` attribute, as with `getElementById`. Setting `id` or a `data-on-*` attribute
updates the host's maps, so a handler can be added or moved. The prelude at the top of `logic.flet` (`setText`,
`setAttr`, `setTimer`, `send`…) writes these lines. It is copied into each page until it becomes a module.

**Bounds, failing closed.** If a call's effects break the format or pass a bound, all of them are refused and none
is applied. The bounds are 1 MiB of text (`MAX_EFFECT_BYTES`), 10,000 effects (`MAX_EFFECTS`) and 1,024 live
timers (`MAX_TIMERS`). A repeating timer runs at least 4 ms apart (`MIN_INTERVAL_MS`), and delays are clamped like
`setTimeout`'s. A call that fails (a Froglet error) is reported on the console, and the page goes on.

**One runtime per library.** Froglet's ABI allows one runtime per library and one thread, so one page per library
at a time. A second world is refused until the first is dropped.

### Structure effects

`html`, `insert`, `remove` and `move` build and change the page's structure. The world keeps a mirror of the page's
tree, so it turns each into the records the host's view applies (`__lily_mutations`: `text` to empty, `insert` with
the nodes, `remove`), the records the JS bridge's DOM writes. Markup is read by the same HTML parser as the page's
compiler, put in a body (`<!DOCTYPE html><html><head></head><body>…</body></html>`), and the whole batch is refused,
nothing applied, when:

- something would land outside the body: a head element, text or an element after the body, an attribute on
  `html`, `head` or `body` (a `<body onload>` would merge into the page's own body);
- an element is foreign or in `REFUSED_ELEMENTS`: `script`, `iframe`, `frame`, `frameset`, `object`, `embed`,
  `applet`, `portal`, `fencedframe`, `base`, `meta`, `link`, `style`, `title`, and SVG's `set`, `animate`,
  `animateMotion`, `animateTransform`, `discard`, `handler`, `listener`;
- an attribute is an `on…` handler, `srcdoc`, an invalid name, or a URL attribute with a script address
  (`javascript:`, `vbscript:`, `data:text/html`…, entities and blanks decoded first);
- the target is in `REFUSED_PARENTS` (`script`, `style`, `iframe`, `frame`, `object`, `embed`, `template`,
  `noscript`, `textarea`, `title`): markup is never put where the browser would read it as code or raw text;
- the markup is past its bounds: 50,000 nodes (`MAX_MARKUP_NODES`) or 200 levels (`MAX_MARKUP_DEPTH`; the records'
  JSON is read with a depth of 512).

Like a missing id, these are skipped with a warning, the rest of the batch applied: an unknown id, a `before` that is
not the parent's child, a move into the element itself or one of its descendants, the document's own parts (`html`,
`head`, `body`) as what is moved or removed, and a moved subtree deeper than the bound. `id` and `data-on-*`
attributes in markup join the host's maps, as `attr` does, and those of what leaves the page are forgotten.

The security tests (rule 6b) are in `froglet.rs`: `hostile_markup_is_refused_whole` (56 hostile pieces, each refused
whole: scripts in every spelling, handlers, script URLs with entities and blanks, `srcdoc`, SVG's animations of
`href`, `<base>`, `<meta http-equiv>`, a style sheet, a body's attributes, markup into a `textarea`…),
`plain_markup_is_read_as_the_html_compiler_reads_it`, `markup_past_its_bounds_is_refused`,
`structure_effects_record_what_the_host_applies`, and `random_structure_effects_keep_the_host_and_the_world_alike`,
a seeded property test: 400 pages times 40 random batches of `html`, `insert`, `remove`, `move`, `text` and `attr`,
each applied to the world and its records replayed on a model of the host's DOM, after which both trees are the same,
no record names a node the host lacks, and ids and handlers name only nodes in the page. Seventeen hand mutants of the
checks were run against them: 16 killed, one survives (the check that the head stays empty, which no markup reaches
with today's compiler; kept as a guard against a compiler change).

## Trust (Part H)

The library is native code. It runs with the user's rights, outside any sandbox, and Froglet's VM budget does not
apply. Part H of the plan says that untrusted code runs on the VM or in WASM, never natively. Here:

- **A grant, never inference.** The host loads the library only with the `froglet-native` grant (`grants.rs`): the
  user's `--grant froglet-native`, or an app manifest's `capability froglet-native` that the user approved, shown to
  them as "run its Froglet logic as native code on this computer, which can do what you can". A library sitting
  beside the content is not a reason to load it. Without the grant the page shows its HTML with no logic, and
  FrogLight says why on stderr.
- **A site's folder only.** The library is looked for only in the `--site` folder the user opened, never in a
  bundle or at a URL. A page can name only a file name in that folder, a lower-case C identifier with no path.
- **Kept from the JS bridge.** The grant is the host's alone: `bridge_lines` never declares it, and no page
  JavaScript can see or ask for it. Mixed pages (Froglet logic and JavaScript) are not supported in this step.
- **What the logic can do through the host is bounded.** It can change text and attributes by id (no `on…`
  handlers), build structure from markup the host parses and checks (see [Structure effects](#structure-effects)),
  log, set timers, and send messages. It has no handle on host memory. But this does not contain native code. The
  grant does, and only the grant.
- **Untrusted Froglet:** the next step runs it on the C# VM, or compiles it to WASM, and the same contract applies
  (the effects are already data). It must never come through this native path.

This is an ABI-level and security-relevant change (rule 6b): it needs its security tests and an independent audit
before merging. The tests so far cover these:
- the grant: it is given only by name or by an approved manifest, and never declared to the bridge;
- malformed and oversized effect batches, the timer and effect bounds, and attribute names (`on…` among them);
- the script's name: no path, no upper case, at most one script;
- a library without the expected exports;
- the one-runtime rule.

The refusal without the grant was checked by hand in FrogLight, and no test covers it yet. The audit should add
tests for it and for the `--site` rule in FrogLight, plus a fuzzer over `parse_effects`.

## Running it

See `examples/FrogletPageLogic/README.md`. In short:

```bash
frog build --lib examples/FrogletPageLogic/site/logic.flet -o examples/FrogletPageLogic/site/.lily/froglet --cc gcc
froglight --site examples/FrogletPageLogic/site --hidden --grant froglet-native --exit-after 3
```

FrogLight prints the library's load and runtime times when it opens the page. At `--exit-after` it prints the calls
into the logic, their time, and the events that reached no handler.

## Tests

- `froglet.rs` unit tests: effects decoded with their escapes, a malformed batch refused whole, bounds, script
  naming, a missing library. `grants.rs`: `froglet_native_is_granted_by_name_only_and_kept_from_the_bridge`.
- `tests/froglet_logic.rs`, the counter page through the host's `Scripts`:
  - start shows the first state, and the console and the `ready` message are heard;
  - a click counts, while a press on one button released on another does not;
  - every fifth click sends `milestone`;
  - reset sets the count back to 0, re-disables the button and logs its target;
  - `__lily_message` reaches `message`;
  - the timer ticks;
  - a second runtime is refused, and one is free again after the drop;
  - a wrong prefix is refused by name;
  - one click is timed in Froglet and in the JS twin.

  It needs `FROG_CLI` (it builds the library) or `LFH_FROGLET_LIB`, plus `LFH_JSBRIDGE` for the twin.
- FrogLight, hidden:
  - six clicks show "Count: 6", re-enable Reset and send `milestone 5`;
  - Reset logs its target;
  - without the grant, the page stays at "Waiting for the logic", with the refusal on stderr;
  - the JS twin's capture after the same six clicks is identical to the Froglet page's, pixel for pixel.

## Measurements

Setup:
- Windows 11, RX 7800 XT, release builds (FrogLight and the tests), 2026-12-01.
- The JS twin runs on the JS bridge prebuilt in FrogEngine-Csharp (`LilyFrame.JsBridge/runtimes/win-x64`).
- Both pages are the same counter with the same logic. The figures are medians of the runs shown.

| | Froglet | JS twin | Ratio |
| --- | --- | --- | --- |
| A click, event to DOM changes (`__lily_event` + `__lily_mutations`, 20,000 clicks, 3 runs) | 3.9 µs | 124 µs | about 32 times |
| of which inside the logic (the FFI call and Froglet's code) | 0.96 µs | — | |
| The logic's start (world opened, scripts started, `start` run; 3 runs) | 3.0 ms (library loaded 0.6 ms, runtime made 3 µs) | 95 ms | about 30 times |
| A call into the logic in FrogLight (start and the timer, 3 calls a run, 5 runs) | 20–30 µs | — | |
| FrogLight's scripts time in the first frame after load (5 runs) | 0.8 ms | 1.9–2.2 ms | |
| FrogLight, page opened (process start to window and page ready, 5 runs) | 144 ms | 146 ms | the same |
| FrogLight, private bytes after six clicks, before the trim (3 runs) | 50.4 MB | 62.0 MB | −11.6 MB |
| the same at rest, three frames after the trim | 48.7 MB | 55.8 MB | −7.1 MB |
| private working set before the trim | 3.1 MB | 5.2 MB | |

The first two rows are from `tests/froglet_logic.rs`'s `a_click_costs_this_much_in_froglet_and_in_js`. The
others are from FrogLight `--hidden`: `FROGLIGHT_TRACE_TIMES=1 --exit-after 3` for start and time, and
`--click … --memory --capture` for memory. The page opens in the same time in both because a window and its device
cost about 140 ms, which the logic does not change.

What the measurements say:
- **What the logic costs.** The library's load (0.3–1.5 ms) and its runtime (2 µs) replace a JS world, which
  takes about 95 ms in the test. In FrogLight the JS twin shows its start-up snapshot meanwhile (until 0.48 s in
  these runs), and the Froglet page has none and needs none.
- **Where a Froglet click goes.** Three quarters of its 3.9 µs are the host's: hit maps, the effect parser and the
  view's mutation records. The FFI call and Froglet's code take under 1 µs.
- **Memory.** It drops by the JS engine's heap and the bridge's DLL.

These numbers are for a tiny page. Scalpel v2 is the real test.

After the same six clicks, the Froglet page's capture and the JS twin's are identical, with 0 differing pixels in
the card's 500x300. The overlay is `overlay.mjs`, run on the two captures.

## The same logic in a browser: the web export

The page and its `logic.flet` also build for any browser, unchanged: no FrogLight, no WebAssembly. Froglet's CLI does
it (C# repository, `Docs/froglet/web.md` is the contract):

```bash
frog build --target web examples/FrogletPageLogic/site -o site-web
```

- **What it writes.** The site's files, with the page's `<script type="application/froglet" src="logic.flet">`
  rewritten to `<script type="module" src="froglet-page.js" data-froglet="logic.js">` (and a `modulepreload` of
  `logic.js`). Also `logic.js`, the logic as an ES module, and `froglet-page.js`, the page runtime. `.lily/` and the
  `.flet` sources are left out.
- **The same contract.** `logic.js` exports `start`, `handle`, `timer` and `message` with the native signatures, and
  each returns the same effect text. `froglet-page.js` plays the host's part:
  - it calls the nearest `data-on-*` handler; a click is a press and a release of button 0 on the nearest element
    holding both;
  - it checks each batch with `froglet.rs`'s bounds and attribute rules (no `on*`, no `srcdoc`, no `javascript:`,
    `vbscript:` or non-raster `data:` address) and refuses a malformed batch whole;
  - it runs the timers with the 4 ms floor;
  - it sends `send` to a channel chosen by the script's `data-channel`: `console` (the default), `none`, `post`
    (postMessage to the parent or opener), `fetch:<url>` or `ws:<url>`. `message` comes back through the same channel.
- **Structure effects.** They are not in either runtime yet (`lily/scalpel-v2`). `froglet.effects` is the hook a page
  can register them through meanwhile.
- **Platforms.** One code base for every target:
  - the logic asks with `std.platform`: `isWeb()`, `isNative()`, `name()` (`web`, or the operating system) and
    `form()` (`mobile`, `tablet` or `desktop`);
  - a module replaces only what differs with `name.web.flet` or `name.native.flet` beside `name.flet`;
  - the page's root carries two attributes, for CSS next to its media queries (LILYFRAME_MOBILE_PLAN.md §9):
    - `data-platform`: the host sets the operating system (`windows`, `macos`, `linux`; `froglet::PLATFORM`), and
      the browser runtime sets `web`;
    - `data-form-factor`: the host sets `desktop` (`froglet::FORM_FACTOR`). The browser runtime sets `mobile` or
      `tablet` for a coarse pointer that cannot hover (a tablet when the screen's shorter side is at least 600 CSS
      pixels), else `desktop`.
- **Size.** For the counter, `froglet-page.js` is 5.0 KB raw, 2.6 KB gzipped, with only the parts the logic uses
  (timers, send). With every part it stays under the 3 KB budget gzipped. `logic.js` is 3.0 KB raw, 1.2 KB gzipped.
  In total the counter ships 3.9 KB of JavaScript gzipped:
  - Preact's version ships 5.7 KB;
  - Vue's ships 22.6 KB;
  - Svelte's ships 21.7 KB.

  It starts as fast, a click costs the same (about 0.06 ms in Chromium), and the JS heap it adds is the smallest
  (30 KB, against Preact's 34, Svelte's 69 and Vue's 88). The figures and the bench are in `Docs/froglet/web.md`.

`tests/froglet_web.rs` holds the two runtimes together:
- `the_native_and_web_builds_of_the_counter_return_the_same_effects`: the native library and `logic.js` (run by
  Node) return the same effects for the same 16 calls;
- `the_web_page_runtime_takes_and_refuses_the_batches_the_host_does`: `froglet-page.js`'s checks and `parse_effects`
  agree on 50,000 seeded batches, well formed or not;
- `the_root_says_which_system_and_form_the_page_runs_on`: the host's `data-platform` and `data-form-factor`.

The tests need `FROG_CLI` (or `LFH_FROGLET_LIB` and `LFH_FROGLET_WEB`) and Node (on PATH, or `LFH_NODE`).

In Chromium, the exported counter clicked six times shows the same card as FrogLight's native page. The overlay
differs only in the text's antialiasing, the clock (each run's own time) and FrogLight's selection highlight on
"Reset" after the repeated clicks.

## Known limits

- The world's clock between pumps is the last pump's time plus real elapsed time. Under a capture's virtual clock,
  a timer set by an event is due relative to an estimate (the next pump corrects it).
- `set_budget` does nothing: native code cannot be interrupted. That is the grant's trust, and it is why
  untrusted logic belongs on the VM.
- One page per library at a time, one thread: the ABI's rule.
- No mixed Froglet and JavaScript page. In an unbound-electron window the app's preload is JavaScript: FrogLight
  says once that this world cannot run it (`script: Uncaught this JS world cannot run a host's script
  (unbound-electron-preload.js)`), and the IPC goes through the world's own `message` and `send` instead.
- A Froglet library built by MinGW's gcc may import `libgcc_s_seh-1.dll` (`__popcountdi2`, from the runtime's maps),
  which the host does not look for outside the library's folder and System32: link it with `-static-libgcc` (a
  `--cc` wrapper; scalpel v2 does so) until `frog build --lib` passes it itself.

## What comes next

### HTML and MOSS

What comes next:

1. **Structure effects.** Done: `html`, `insert`, `remove` and `move` ([Structure effects](#structure-effects)).
2. **Froglet's HTML templates.** A `Html` type built by interpolation that always escapes, so a list or a table is
   rendered by Froglet code, not by string concatenation.
3. **MOSS.** A page's styles from MOSS (docs/moss.md) compiled at the site's build, with the logic switching
   classes through `attr`. No new runtime path is needed.
4. **A prelude module.** The effect helpers as a Froglet module (`lily.page`), not copied into each page.
5. **The VM path for untrusted logic.** The same contract run on the C# VM or in WASM, then a `frog build --page`
   that writes `.lily/froglet/` as part of a site's build.

## Scalpel v2

Scalpel's window (`native/unbound-electron/tools/scalpel-window`) is an unbound-electron app. Its main process holds
the models (`tools/scalpel-ui.cjs`, one per pane) and reads the machine; v1's page (`index.html`, about 2,000 lines of
JavaScript) receives each pane's view as an object, renders it with `innerHTML` strings and sends inputs back. In v2
(`node tools/scalpel.cjs --window --v2`, or `SCALPEL_WINDOW_V2=1`) the page is `v2.html`, the same header and
`scalpel.css` (v1's style sheet, moved out), and its logic is `logic.flet`, run natively under the `froglet-native`
grant that launching scalpel gives its own window. v1 stays as it was, beside it.

```bash
# The logic, built once (and again after each change to logic.flet); -static-libgcc through a --cc wrapper, see
# Known limits.
frog build --lib tools/scalpel-window/logic.flet -o tools/scalpel-window/.lily/froglet --shared --cc <gcc wrapper>
node tools/scalpel.cjs --window --v2
```

### How it is split

| Part | Where | What |
| --- | --- | --- |
| The model | `scalpel-ui.cjs` (unchanged) | `update(state, input)`, `view(state)`, the effects that read the machine |
| The shared part | `scalpel-shape.cjs` (new) | a view shaped into lines of tab-separated fields (`view`, `title`, `glow`, `crumb`, `pill`, `tool`, `hint`, `item`, `row`…), every number and size formatted and every word translated there (`mb`, `pct`, `delta`, the sparklines' slots, the panes' places as CSS `calc()` shares); `inputOf(action)` reads an input back |
| The transport | `main.cjs` | channels `view`, `tiles`, `theme`, `lang`, `platform`, `test` out; `input`, `tiles`, `size`, `ready`, `report` in |
| The page logic | `logic.flet` (new, about 800 lines) | the panes and the tiling, the theme, the language menu, the keys, and the frame, trees and tree screens built as markup through `html`/`insert`/`remove`, each region written again only when its markup changed |

The page never sees a model object, only text, so the logic needs neither a JSON reader nor number formatting, which
Froglet lacks today (no `split`, no text-to-number parsing: the logic splits lines and fields by divide and conquer).

What v2 lays out today: the frame (bar, crumbs, status pills, tools, footer hints, the glow), the tiling (one pane or
several, split from the bar, closed, the keys' pane), the theme and language switches, the keys, the running trees
(the list, the pid field) and a tree (its measures, summary, stack, legend, tables and rows). The other screens (pick,
process, heaps, frames, compare, the unbound run's settings, the log), dragging a pane and the language menu's arrow
keys say "not laid out by scalpel v2 yet" and are v1's for now.

### Same picture

Captures of the real, presented window (off every monitor, PrintWindow; Direct3D 11, 1180x820), v1 and v2 driven by
the same steps (`SCALPEL_WINDOW_TEST`) on the same recorded data (the model's list, memory and sample given back
instead of reading the machine):

| Screen | Differing pixels | Where |
| --- | --- | --- |
| The running trees, light | 0 | — |
| The running trees, dark | 0 | — |
| Three rows down (the selection moved) | 0 | — |
| Two panes (n: a tree opened beside the list) | 0 | — |
| A tree | 86 px | the "sampled hh:mm:ss" pill: the clock of each run |

The overlays (`overlay.mjs`) and the masks were looked at; the first comparison found v1's glow behind the bar missing
from v2, which v2 now draws (two layers, the new colour fading in, as v1). Taken again after merging main (d718833b),
the same: 0 px on four screens, the pill's clock on the tree. A few captures (four of about thirty) had the window's
buttons greyed (the title bar draws them so when the window has lost the focus): whether Windows lets the off-screen window keep
the foreground varies from run to run, and the same screens taken again had them as v1.

### The same logic on the web

The same `logic.flet` builds for browsers (`frog build --target web`, FrogEngine-Csharp `feat/froglet-web-export`):
30.5 KB of JavaScript (8.7 KB gzipped) and the 4.1 KB page runtime. Given the same 17 calls (start, the platform, the
theme, the words, two tilings, three views of the list and of a tree, a resize, keys, clicks), the native library and
the web module return the same effects: 111 effects, 57.7 KB, identical byte for byte. The web build exports
`handleEvent`, but its page runtime (`froglet-page.js`) does not call it yet, nor apply the structure effects,
`prevent`, `focus`, `reveal`, `scroll` and `title`: until it does, v2 runs natively only.

### The seam between targets

One code base for every target; what differs sits behind a narrow interface:

- **The page side.** The root carries `data-platform` (`native desktop`; the web runtime sets `web desktop` or `web
  mobile`) and `data-form-factor`, sent by the main process at `ready` (channel `platform`), so the style sheet can
  follow the platform with `[data-platform~=…]` next to its media queries. The logic asks nothing else of its host.
- **The transport.** The logic only receives texts (`message`) and sends texts (`send`). In an unbound-electron
  window that is IPC; on the web it is the page runtime's channel (`post`, `fetch:<url>`, `ws:<url>`), so the same
  logic can talk to a scalpel server.
- **The request and the answer.** Everything that crosses is two texts: an input (`<pane>\t<action>`, read by
  `inputOf`) and a view (`shape()`'s lines). A server that answers inputs with views (the main process today) can
  move behind HTTP or a WebSocket without the page changing.
- **Reading the machine.** `scalpel-proc.cjs` keeps one interface for Windows and Linux (FrogLight's reader
  `froglight --scalpel-proc`, a request a line, or a PowerShell; `/proc` on Linux); macOS keeps its own tools.

### How far v2 follows the one-project plan (§5)

| §5 part | v2 today | What blocks the rest |
| --- | --- | --- |
| app/: the window in Froglet | the frame, tiling, theme, language, keys, trees and tree screens | the other screens, to port; Froglet's `split` and text-to-number parsing would shorten the logic |
| shared/: view models, filters, size formatting, strings | in one module, `scalpel-shape.cjs`, apart from the page | it is JavaScript: shared code in Froglet needs the main process (Node) to run Froglet, or the model ported |
| server/: the process reading as `server fun` | a request/response contract of two texts over IPC | `server fun` generation and the transports it would choose are compiler work, not started |
| platform/: per-OS readers behind `expect`/`actual` | one JavaScript interface for Windows and Linux, macOS apart | `expect`/`actual` does not exist yet; `name.native.flet`/`name.web.flet` replace modules by target, not by OS |
| The same app on desktop and web | the same logic.flet compiles for both and returns the same effects | the web runtime's `handleEvent`, structure effects and the others above; then a scalpel server for the browser |

### The benchmark, v1 against v2

Windows 11, RX 7800 XT, FrogLight release, Direct3D 11, the window off-screen and presented, 2026-12-01, a machine
loaded by other builds. Medians of five interleaved runs (`bench.ps1`, `run.ps1`, `analyze.cjs`; `start` is node's
start). "At rest": the list on recorded data, nothing moving. "Active": a tree sampled every second on recorded data
(the same data each run), 20 keys at 13 s.

| | v1 (JS) | v2 (Froglet) |
| --- | --- | --- |
| Start to FrogLight's first frame presented (at rest / active) | 1,785 / 1,222 ms | 1,123 / 1,052 ms |
| Start to the page's `ready` (at rest / active) | 3,629 / 1,286 ms | 1,210 / 1,137 ms |
| Start to the first view drawn (at rest / active) | 4,097 / 1,596 ms | 1,269 / 1,166 ms |
| FrogLight's private bytes at rest | 61.8 MB | 54.6 MB |
| FrogLight's private bytes, active | 109.2 MB | 99.9 MB |
| FrogLight's working set at rest (trimmed after 2 s without a frame) / active | 6.2 / 52.9 MB | 5.0 / 54.7 MB |
| The tree's private bytes (Node and FrogLight) at rest / active | 87.6 / 135.9 MB | 81.0 / 126.4 MB |
| A view frame, active: the scripts stage (the call and the page compiled again) | 230 ms | 165 ms |
| A key: input and scripts stages | 0.9 ms | 0.3 ms |
| Calls into the logic, active run (`exit: froglet`) | — | 71 calls, 59 ms, 0.84 ms a call on average |

With live sampling (the tree read from the machine each second, the reader process in the tree) the tree's private
bytes were 183 MB (v1) and 159 MB (v2), FrogLight's 108 and 81 MB, but the data differs from run to run.

What the figures say:

- **The logic is not where the time goes.** A view update costs about 1 ms of Froglet, but 150 to 230 ms in the host:
  the CPU profile of an active run puts 5.6 % of the main thread in `LiveStates::restructure_dom` (the page compiled
  again for the new markup) and 0.4 % in the Froglet world. v1 pays the same restructure for its `innerHTML`. Smaller
  structure changes (only the numbers that changed, by `text` and `attr`) are the next gain, on both sides.
- **Memory.** v2 saves 7 MB of FrogLight's private bytes at rest and 9 MB active: the JS bridge and its heap. The
  10–20 MB target is not met: FrogLight's floor without scripts is about 42 MB (the Direct3D 11 device and driver
  about 22 MB, the page's bundle about 10 MB, the engine and its fonts), and an active window grows with the
  compiler's restructures, not with the logic.
- **Start.** v2 draws its first view sooner (no JS world to make), by 0.4 s in the steady runs.

## Scalpel v3: the page and a script beside it

v2's logic built markup in strings and returned effects; v3 is written as a web page with its JavaScript would be.
`tools/scalpel-window/v3/scalpel.html` is a plain page (v1's header, ids on what the script fills, and `<template>`s
for every repeated piece: a pane, an item of the list, a measure, a card, a row), `v3/scalpel.css` is v1's style sheet,
and `v3/scalpel.flet` is the script, about 2,300 lines of std.dom: it finds the elements (`getElementById`,
`querySelector`), clones the templates, sets their text, classes, attributes and styles, and listens to clicks, double
clicks, keys, typed text (`beforeinput`) and the window's `resize` with function values. No markup is built in a
string anywhere.

```bash
# The script, built once (and again after each change); -static-libgcc through a --cc wrapper (Known limits).
cd tools/scalpel-window
frog build --lib v3/scalpel.flet -o .lily/froglet --shared --cc <gcc wrapper>
node tools/scalpel.cjs --window --v3          # or SCALPEL_WINDOW_V3=1; --v2 and v1 stay as they were
```

- **The name.** The script is `scalpel.flet`, not `logic.flet`: the host takes the library's prefix from the
  script's file name (`<site>/.lily/froglet/<stem>.dll`, the site being the app's folder), and v2's `logic.dll` already
  lives there.
- **The transport is JSON.** `main.cjs` sends v3 what it sends v1, as JSON text: each pane's view
  (`{"pane","seq","view"}`, the model's own object; `scalpel-shape.cjs` is not used), the tiling
  (`{tree, shape, focused, panes}`), the theme (`{theme, system}`) and the words (`{lang, langs, names, dict}`). The
  script reads them with std.json and formats every number itself (fixed-point figures: `dec`, `fixed`, `mb`,
  `pct`, as v1's `toFixed`). It sends v1's input messages and reports back as JSON (`send("input", …)`).
- **Drawn as it changes.** Each region keeps a signature of what it shows: the bar, the tools, the footer and a
  pane's message are rebuilt only when theirs changes; the running trees replace only the items that changed; a tree's
  rows are updated in place (text, classes, data attributes, the bar's width, the sparklines' slots) and made again
  only when a row's shape changes, the cards above them when their content changes. At rest nothing is called: the
  scripts stage of a frame is empty.
- **The screens.** The frame (bar, crumbs, pills, tools of every screen, footer hints, glow), the tiling (one pane or
  several, split, closed, focused with the keys and the mouse, the sizes as CSS `calc()` shares, the entering and
  leaving animations), the theme, the language menu, the running trees (list, pid field, compare picks) and a tree
  (measures, summary with stack and legend, the since-mark card, the role and group tables, the windows' frames card,
  the rows with their sparklines). The other screens (pick, process, heaps, frames alone, compare, the unbound run,
  the log) say "Not laid out by scalpel v3 yet" and are v1's for now.
- **Dragging, as v1.** The script listens to `pointerdown`, `pointermove`, `pointerup` and `pointercancel` on the
  document (v1 needs no pointer capture: the host gives the moves and the release to the page wherever the pointer
  is). A divider (`.gutter`, one per split, in its gap, kept by its split's path from one layout to the next) is pressed
  and dragged: the split's share follows the pointer at once (between 0.12 and 0.88), kept whatever tree the main
  process sends meanwhile, and the main process is told where it was let go (`resize` with the path and the ratio);
  double-clicked, it shares the split evenly. A pane is taken by its grip, or with ⌃ pressed anywhere in it, and
  carried after 4 pixels: it follows the pointer, shrunk around where it was taken, over the others (`lifted`); the
  others make room as the drop under the pointer would leave them (each drop's tree comes with the tiling, `places`),
  the drop shows where it would land with its words ("Move the pane here", "Swap the two panes"), placed where the
  pane does not cover them; let go on a pane's middle the two are swapped, nearer an edge it goes on that side
  (`place`), and it lands there (`landing-from`, `landing`); Esc, or the panes changing under it, gives the move up.
  `body.dragging`, `drag-row` / `drag-column`, `moving` and `ctrl` give the cursors and turn the transitions off, as
  v1's style sheet has them. The tiling's place in the window comes from `offsetLeft` / `offsetTop`, members added to
  std.dom for this (with `offsetWidth` / `offsetHeight`; the host answers them from the layout, as the JS bridge does).

### The same picture as v1

Off-screen captures of the presented window (Direct3D 11, 1180x820, PrintWindow), v1 and v3 driven by the same steps
on the same recorded data (`bench/run.ps1` with a replay of the model's list, memory and sample), compared with
`overlay.mjs` and `diffreport.mjs`:

| Screen | Identical | Where they differ |
| --- | --- | --- |
| The running trees, light | 100 % | — |
| The running trees, dark | 100 % | — |
| Three rows down | 100 % | — |
| A tree | 99.98 % | the "sampled hh:mm:ss" pill (each run's clock, 97 px) and the title bar's window buttons (116 px) |
| Two panes (a tree opened beside the list) | 99.99 % | the title bar's window buttons only: greyed in one run, the off-screen window having lost the foreground |

### The same tree natively and on the web

`frog build --target web v3/scalpel.flet` gives 115 KB of JavaScript (28.6 KB gzipped). LilyFrame's
`tests/froglet_dom.rs` (`scalpel_v3_leaves_the_same_tree_natively_as_on_the_web`) runs the native library on
`v3/scalpel.html` with 43 steps made from recorded views (the theme, the words, the list, a key, a click opening a
tree, its sampling, a measure clicked, a second pane, French; then the divider dragged with the old tree sent
meanwhile, let go, double-clicked; pane 2 carried by its grip to pane 1's bottom edge, let go, landed; a ⌃ move given
up with Esc; a ⌃ move to the other pane's middle, a swap) and compares what it prints, the page's whole tree at each
dump, with what the web build printed on the C# repository's small DOM for Node (`dom-run.mjs`): 12,711 lines,
identical.

### The benchmark, v1 against v3

Windows 11, RX 7800 XT, FrogLight release, Direct3D 11, the window off-screen and presented, 2026-12-01. Medians of
five interleaved runs (`bench.ps1`, `run.ps1`, `analyze.cjs`, as for v2). "At rest": the list on recorded data.
"Active": a tree sampled every second, live, 20 keys at 13 s.

| | v1 (JS) | v3 (Froglet) |
| --- | --- | --- |
| Start to FrogLight's first frame presented (at rest / active) | 417 / 461 ms | 356 / 370 ms |
| Start to the page's `ready` (at rest / active) | 455 / 496 ms | 378 / 388 ms |
| Start to the first view drawn (at rest / active) | 575 / 589 ms | 417 / 427 ms |
| FrogLight's private bytes at rest | 61.3 MB | 52.3 MB |
| FrogLight's private bytes, active | 86.5 MB | 78.0 MB |
| FrogLight's working set at rest / active | 5.8 / 3.4 MB | 4.7 / 3.3 MB |
| The tree's private bytes (Node and FrogLight) at rest / active | 86.1 / 163.2 MB | 76.8 / 153.3 MB |
| A view frame, active: the scripts stage | 135.6 ms | 53.3 ms |
| A view frame at rest (the same view again) | 2.4 ms | nothing to do |
| A key: input and scripts stages | 0.4 ms | 0.3 ms |
| Calls into the script, active run | — | 45 calls, 79 ms, 1.75 ms a call (a view: its JSON read, then the page calls) |

v3 saves 9 MB of FrogLight's private bytes at rest and active (no JS world), shows its first view 160 ms sooner, and
a view update costs 2.5 times less than v1's, because only what changed is written (`text` and `attr` records) instead
of the whole pane's markup compiled again.

### Not done in v3

- The other screens (above).
- While a divider is dragged or a pane carried, v1 holds the panes' new views until the gesture ends; v3 draws them
  as they come (its drawing only writes what changed).
- A tree's rows are kept in sight with `scrollIntoView` (nearest), not v1's 40 px margin.
- The language menu's focus follows the arrows but does not move the keyboard focus into the menu as v1 does.
- A limit of the C backend met on the way: in a function that makes a closure, locals are typed Any, so std.dom
  members on them fail to compile (FLETC1511); the script keeps such work in helper functions (`leaving()`,
  `onTheme()`).
