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
  `send(channel, payload)` goes where the page's channels say ([Channels](#channels-where-a-send-goes)): by default
  to the main process's `ipcMain` (else the standard output).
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
- **Boxes from the layout.** `clientWidth`/`Height`, `scrollLeft`/`Top`, `offsetLeft`/`Top`/`Width`/`Height` and
  `getBoundingClientRect()` are answered from the layout the JS bridge reads (`scripts.rs` `layout`); 0 for an element
  without a box. The DOMRect is no object of its own: it is the element's handle under another type, and each of its
  members (`left`/`x`, `top`/`y`, `width`, `height`, `right`, `bottom`, ops 142 to 147) reads the box as drawn at that
  moment (transforms included, in the viewport's pixels, rounded), where a browser's DOMRect keeps a snapshot.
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

## Channels: where a send goes

A page's `send(channel, payload)` (both contracts) goes to a transport, chosen as the web build's runtime chooses it
(froglet-page.js): the script's `data-route-<channel>` (the channel's name in lower case), else its `data-channel`,
else `console`. FrogLight's `--channel <transport>` (else the variable `FROGLIGHT_CHANNEL`) takes the place of the
`data-channel`. `lilyframe-host/src/froglet_fetch.rs` reads and runs them:

| Transport | Natively |
|---|---|
| `console` (the default), `ws:<url>`, anything else | the host's default: an unbound-electron app's main process, else the standard output (`froglet: message <channel> <payload>`); a web-only one is said on the standard error |
| `post` | to the page around the page's iframe, whose `message` hears it on the same channel (the web's `parent.postMessage({froglet:"send",channel,payload})`); the host's default for a page in no iframe |
| `frame:<id>` | to the page of the page's `<iframe id="<id>">`, whose `message` hears it on the same channel (the web's `contentWindow.postMessage({froglet:"message",channel,payload})`); what that page sends by `post` comes back to this page's `message` |
| `none` | dropped |
| `fetch:<url>` | `POST <url>` with `{"channel","payload"}` (JSON); the answer, `{"channel","payload"}` or `[[channel, payload]…]`, goes to the page as messages (`onMessage`, or `message(channel, payload)`), at its next pump |

`fetch:` is how a tool's page talks to the tool that opened it: `pond view` serves Tadpole's API on 127.0.0.1, the
page in a browser names `fetch:api/message` beside itself, and natively FrogLight is given
`FROGLIGHT_CHANNEL=fetch:http://127.0.0.1:<port>/api/message`. Natively it is bounded to that use:

- **This machine only, plain http.** The host is `127.0.0.1`, `[::1]` or `localhost`, written so: `localhost` is never
  looked up (127.0.0.1, then ::1); no other spelling of a loopback address (`127.1`, `2130706433`, `[::ffff:127.0.0.1]`),
  no user name, no `%`, `\` or `@` in the host, a port of 1 to 65535, every character of the URL visible ASCII. No TLS,
  no redirect followed, no cookie, no `Origin` sent. A relative URL (a page read from a folder has no address to read
  it against) or another host is refused when the page opens: the channel then goes to the host's default, said on
  the standard error.
- **Bounded.** Four threads per URL, so that a slow request (a large file's graph) does not hold up a quick one (a
  search); 1,024 requests waiting, past which a send is a console error; an answer of at most 64 MiB, its headers 64
  KiB, within 120 s (5 s to connect); a `Content-Length`, a chunked body or one that ends with the connection, each
  checked (two lengths, a size that is no hexadecimal number, a chunk that does not end where its size says, text that
  is not UTF-8: an error). Any status is read, as the web's fetch reads it; an answer that is not JSON brings nothing.
- **On the host's thread.** The threads only put what came back in the transport and wake the host's loop
  (`note_worker_news`, `wake_host_loop`); the page's next pump gives it to the logic, which never runs elsewhere. A
  request that failed is a console error there, as the web build's `console.error`. When the page closes, the
  requests still waiting are dropped unsent.
- **Why it is safe enough.** The logic is native code the user granted (`froglet-native`): it could open a socket
  itself. The bound is for what such a page is meant to do, and keeps a page that names `fetch:` from reaching
  anything but this machine's servers.

**A token.** A server that hands its page a secret keeps it out of every URL: the web build reads it from the
`#token=` of the page's address and sends it in the header the script's `data-fetch-token` names (`X-Pond-Token` for
`pond view`, as its embed protocol asks). A page read from a folder has no such address, so FrogLight takes the token
from the variable `FROGLIGHT_FETCH_TOKEN` (an environment variable, not an argument, which other users can read in the
process list on some systems) and every fetch request carries it in that header:

- only when the page names a header, a letter then letters, digits and `-` (64 at most), as the web build checks it;
- only a token of 1 to 512 visible ASCII characters (no space, no line break that would start another header);
- a page that names a header while the host gives no token, or a token refused, is said on the standard error, and
  its requests go without the header.

```text
FROGLIGHT_CHANNEL=fetch:http://127.0.0.1:52811/api/message FROGLIGHT_FETCH_TOKEN=3q2-7w… froglight --site dist --page tadpole.native.html --app --grant froglet-native
```

Tests: `froglet_fetch`'s unit tests (the URLs taken and refused, the page's attributes, the routes, the answers' JSON,
a loopback server answering with each framing and with broken ones, a full queue, a transport bringing answers back
for the pump, the token's header named and checked, sent on the wire only when both sides agree).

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

These numbers are for a tiny page. Scalpel v3 is the real test ([below](#scalpel-v3-the-page-and-a-script-beside-it)).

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
    (postMessage to the parent or opener), `frame:<id>` (postMessage to the page of its iframe of that id),
    `fetch:<url>` or `ws:<url>`. `message` comes back through the same channel.

Natively, an iframe's page whose logic is Froglet runs it too, in its own world (FrogLight: on the same
`froglet-native` grant, from its own site's `.lily/froglet`): `post` and `frame:<id>` carry the same messages between
the two pages as on the web, so a host embeds a Froglet page (Tadpole in Kassina, pond's embed protocol) the same way
in a browser and in FrogLight.
- **Structure effects.** The native host has them ([Structure effects](#structure-effects)); the web page runtime
  does not, and refuses a batch holding one. `froglet.effects` is the hook a page can register them through meanwhile.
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
  `--cc` wrapper; scalpel v3's build does so) until `frog build --lib` passes it itself.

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

## Scalpel v2 (removed)

Scalpel v2 put the window's logic in Froglet that built its markup as strings (`html`, `insert`) from views a
shared shaper (`scalpel-shape.cjs`) sent as text. That design was rejected (a script beside plain HTML, with a DOM
API, is the model) and its page was removed on 2026-12-02: `v2.html`, `logic.flet`, the shaper and `--v2`. Its history
is on `lily/scalpel-v2`. What it brought to the host stays: the structure effects and their checks, `handleEvent`,
`prevent`, `focus`, `reveal`, `scroll`, `title`, and keys and resizes sent to the body's handler.

## Scalpel v3: the page and a script beside it

v2's logic (removed) built markup in strings and returned effects; v3 is written as a web page with its
JavaScript would be.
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
node tools/scalpel.cjs --window --v3          # or SCALPEL_WINDOW_V3=1; v1 stays as it was
```

- **The name.** The script is `scalpel.flet`, not `logic.flet`: the host takes the library's prefix from the
  script's file name (`<site>/.lily/froglet/<stem>.dll`, the site being the app's folder), and v2's `logic.dll` lived
  there.
- **The transport is JSON.** `main.cjs` sends v3 what it sends v1, as JSON text: each pane's view
  (`{"pane","seq","view"}`, the model's own object), the tiling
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
five interleaved runs (`bench.ps1`, `run.ps1`, `analyze.cjs`). "At rest": the list on recorded data.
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
