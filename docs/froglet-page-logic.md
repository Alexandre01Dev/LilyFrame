# A page's logic in Froglet

Step one of Froglet in LilyFrame. A page's pure logic is written in Froglet and run by the host (`lilyframe-host`,
hence FrogLight) in place of JavaScript. Its parts are state, functions, timers, event handlers and messages to the
host. HTML generation and MOSS are not in this step (see [What comes next](#what-comes-next)). The code is
`native/lilyframe-host/src/froglet.rs`; the example is `examples/FrogletPageLogic`.

## Why this shape

- **One host (H4).** The logic plugs in where a page's JavaScript does: a `JsWorld` (`scripts.rs`). Hit-testing,
  timers pumped at each frame, the DOM's changes compiled into the page, the console and an unbound-electron app's
  IPC are the host's code already, so none of it is written twice. FrogLight picks `FrogletWorld` instead of the JS
  bridge when the page names Froglet logic (`native/froglight/src/js.rs`, `JsBridge::froglet`).
- **A batch per call (H4.7).** One call into the logic per event, timer or message, which returns all its effects
  as one text. There is never a call per element. An event that reaches no element naming a handler costs no call:
  the host walks the DOM, not the logic.
- **Froglet's own C ABI.** The logic is built with `frog build --lib` (C# repository, `Docs/froglet/c-abi.md`,
  ABI 1). The host needs nothing new from Froglet's compiler: four exported functions that take and return Strings.
- **Effects as data.** The logic never touches host memory or the DOM. It returns lines that the host checks and
  applies, so the host is the only one that writes the page, and it bounds what a call can do.
- **Measurable against JS.** `examples/FrogletPageLogic/js-twin` is the same page with the same logic in
  JavaScript, run by the JS bridge, so both can be timed on one host (see [Measurements](#measurements)).

## The contract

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
| `timer(id: Int): String` | a timer the logic set is due |
| `message(channel, payload: String): String` | the host sent the page a message: `__lily_message` (channel `message`), or an unbound-electron app's `webContents.send` (its channel; the payload is the argument when it is one string, else the arguments' JSON) |

`handle`, `timer` and `message` are optional. The page's top-level code (its `var`s) runs when the runtime is made.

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

Elements are named by their `id` attribute, as with `getElementById`. Setting `id` or a `data-on-*` attribute
updates the host's maps, so a handler can be added or moved. The prelude at the top of `logic.flet` (`setText`,
`setAttr`, `setTimer`, `send`…) writes these lines. It is copied into each page until it becomes a module.

**Bounds, failing closed.** If a call's effects break the format or pass a bound, all of them are refused and none
is applied. The bounds are 1 MiB of text (`MAX_EFFECT_BYTES`), 10,000 effects (`MAX_EFFECTS`) and 1,024 live
timers (`MAX_TIMERS`). A repeating timer runs at least 4 ms apart (`MIN_INTERVAL_MS`), and delays are clamped like
`setTimeout`'s. A call that fails (a Froglet error) is reported on the console, and the page goes on.

**One runtime per library.** Froglet's ABI allows one runtime per library and one thread, so one page per library
at a time. A second world is refused until the first is dropped.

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
  handlers), log, set timers, and send messages. It cannot inject markup and has no handle on host memory. But
  this does not contain native code. The grant does, and only the grant.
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
- No mixed Froglet and JavaScript page, and no structural DOM changes (no elements created, moved or removed).

## What comes next

### HTML and MOSS

The logic can change text and attributes; it cannot yet build structure. What comes next:

1. **Structure effects.** `html <id> <markup>`, the element's children replaced by markup compiled by the host's
   HTML compiler (escaped by default, as Part H's `RawHtml` rule asks). Then finer effects:
   `insert <parent> <before> <markup>`, `remove <id>` and `move`. The records already exist (`__lily_mutations`
   carries the bridge's insert, remove and move), so this is the world's side plus the bounds.
2. **Froglet's HTML templates.** A `Html` type built by interpolation that always escapes, so a list or a table is
   rendered by Froglet code, not by string concatenation.
3. **MOSS.** A page's styles from MOSS (docs/moss.md) compiled at the site's build, with the logic switching
   classes through `attr`. No new runtime path is needed.
4. **A prelude module.** The effect helpers as a Froglet module (`lily.page`), not copied into each page.
5. **The VM path for untrusted logic.** The same contract run on the C# VM or in WASM, then a `frog build --page`
   that writes `.lily/froglet/` as part of a site's build.

### Scalpel v2 and the v1/v2 benchmark

Scalpel's window (`native/unbound-electron/tools/scalpel-window`) is an unbound-electron app. Its main process
holds the models; its page (`index.html`, about 2,000 lines of JavaScript) receives each pane's view over IPC
(`view`, `tiles`, `theme`, `lang`), renders it with `innerHTML` strings, and sends inputs back (`input`, `ready`,
`report`). In v2 the page's logic is Froglet:

1. **What this step already gives v2.** The IPC: `message(channel, payload)` receives `webContents.send`, and
   `send` reaches `ipcMain`. Also clicks by `data-on-click`, keys by `data-on-keydown`, timers, and text and
   attribute changes.
2. **What v2 needs first.** The structure effects (item 1 above), since scalpel's panes are rebuilt from views, and
   then a small JSON reader in Froglet for the views (or the views sent pre-shaped).
3. **The benchmark.** The same scalpel window, v1 (JS) and v2 (Froglet), measured with the same scenario
   (`--steps` or the window's test channel). Each figure below is reported as a median of runs, side by side:
   - **Start:** process start to first frame, and to "ready".
   - **Memory:** private bytes and working set at rest. With `FROGLIGHT_STATS`, the JS heap is gone in v2.
   - **Calls:** the cost of one view update (main process send, logic, DOM changes) and of one input. These are
     the `exit: froglet` line and the bridge's `scripts` time in `FROGLIGHT_TRACE_TIMES`.
