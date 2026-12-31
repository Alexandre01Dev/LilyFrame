# The inspector: one protocol, three hosts

LilyFrame draws pages in three places: FrogLight (HTML, CSS and JS through `lilyframe-host`), lilyframe-ui documents
(the core's own tree, a bundle or a retained document), and FrogEngine's C# UI (FrogUI and the Studio). The inspector
is one tool for all three, in the spirit of a browser's "Inspect element". You pick an element on screen and see its
tree, its rules, its boxes and what painted each pixel. You switch a declaration off, edit it, hide or remove the
element, and undo all of it.

This note is the design. [froglight.md](froglight.md#the-inspector) says how to use it.

## Pieces

```
 inspected host                                          inspector UI (one web app)
 ┌──────────────────────────────┐   JSON messages   ┌──────────────────────────────┐
 │ provider: tree, styles,      │ ◀──────────────── │ tree · styles · computed ·   │
 │ boxes, paint, mutations      │ ────────────────▶ │ box model · paint · console  │
 │ overlay: drawn by the host   │                   │ (lilyframe-host/inspector/)  │
 └──────────────────────────────┘                   └──────────────────────────────┘
```

- **The UI** is a small web app (`native/lilyframe-host/inspector/`: `index.html`, `inspector.css`,
  `inspector.js`). LilyFrame draws it like any other page, so the tool is built with the engine it inspects. It holds
  no host knowledge. It sends requests and draws the answers.
- **A provider** answers the requests for one host. `lilyframe_host::inspect` has the page provider, for pages
  compiled in the process (the DOM, the cascade, the core's boxes, the draw list), and the core provider, for bundles
  and lilyframe-ui documents (the core's nodes and their styles, with no DOM and no rules). FrogUI's provider is C#.
- **The overlay** (the boxes of the element under the pointer, its size tag) is drawn by the inspected host over its
  own frame, after the page and before the inspector, so it never changes the page. It keeps DevTools' colours (margin
  orange, border yellow, padding green, content blue), lighter, with the margin and padding hatched as design tools
  draw spacing; the rest of the page is dimmed a shade; the element's outline follows its rounded corners and glows; a
  flex or grid container's items are dashed. The tag is a dark pill pointing at the box: the label (tag, `#id`,
  `.class` in their colours), the size, and a `flex` or `grid` chip. With motion on (FrogLight: unless
  `LILY_INSPECT_MOTION=0`), the box springs from one element to the next in 260 ms (an ease-out that overshoots by
  under 4 %), glows brighter as it arrives, fades in where it appears (the tag rising into place), and a pick sends two
  rings rippling out from the chosen element. The selection at rest is only outlined, tinted and given corner handles.
- **The transport** carries the same JSON both ways:
  - *In the process* (FrogLight). The UI is a page in a `ViewPages` of its own, docked beside the inspected page or in
    its own window. It queues its requests in `__lilyInspectorOutbox`. Each frame, the host takes them with
    `ViewPages::call_function`, answers them with full access to the view, the scripts and the last frame's draw list,
    and hands the answers back through `__lilyInspectorReceive`. The UI page gets no grant: it cannot reach files, the
    network or the plugins. The inspected page sees nothing of it, and no page can drive the inspector.
  - *Over a WebSocket* (FrogUI and the Studio, or any host in another process). The host serves
    `ws://127.0.0.1:<port>/inspector`. `froglight --inspect-remote ws://…` opens the same UI alone, connected to it.
  - *From an application that draws a lilyframe-ui document itself* (FrogEngine's C# host, any C, C++ or Rust
    embedder). `lilyframe_host`'s C ABI serves the protocol for the document on the same kind of endpoint, and the UI
    runs in another FrogLight, `froglight --inspector-window`, connected back to it. See
    [Embedding a document](#embedding-a-document).

## Protocol

Every request is `{"id": n, "op": "…", …}`. Every answer is `{"id": n, "result": …}` or `{"id": n, "error": "…"}`.
The host also pushes events, `{"event": "…", …}`, with no id. Nodes are named by strings that stay valid across
recompilations wherever the host can keep them so:

- `e<id>`: a DOM node, by the id the JS bridge gives it (`LiveSite::js_id`);
- `n<index>`: a core node, by its index in the page (a bundle, a lilyframe-ui document);
- `f<id>`: a FrogUI element.

| Request | Answer |
|---|---|
| `hello` | `{host, title, url, kind: "page"/"core"/"frogui", features: […]}`. The UI shows only what `features` lists. |
| `tree.root` | The root node and its first levels. |
| `tree.children {node}` | `[{node, kind, tag, id, classes, attrs, text, children, hidden, box}]`, `children` being a count. |
| `tree.path {node}` | The ancestors' ids, root first, to reveal a picked node. |
| `overlay.highlight {node, show}` | Draws (or clears) the node's boxes on the inspected screen. |
| `overlay.pick {on}` | Pick mode: the host follows the pointer, highlights what is under it and swallows the click. Events `hovered {node}` and `picked {node}`. |
| `node.select {node}` | The selection, outlined quietly on the page. An agent's raises `select {node, by}`, so that the UI follows it (the UI's own raises nothing). |
| `node.query {text, limit}` | The Elements search: a CSS selector's matches, or else every element and text node containing the text, ignoring case. `{nodes: [{node, label}], count, how}`. |
| `node.describe {node}` | `{box, layout, computed, rules, inline, classes}`, as below. |
| `style.toggle {node, rule, decl, on}` | A declaration of a rule switched off or back on. |
| `style.set {node, rule, decl, property, value}` | A declaration edited (`decl` -1 adds one). |
| `inline.set {node, text}` | The element's `style` attribute. |
| `class.toggle {node, name, on}` | A class added or removed. |
| `attr.set {node, name, value}` | An attribute set (no `value`: removed). |
| `node.hide {node, how}` | `how`: `display`, `visibility` or `opacity`; again to show it. |
| `node.remove {node}` | The element taken out of the document. |
| `undo` / `changes` | The last change undone; the changes' labels. Changes are a stack the UI lists. |
| `paint.at {x, y}` | Every draw item covering the point, topmost first: `{index, kind, rgba, rect, clip, layer, node}`. |
| `paint.highlight {rect}` | A draw item's rectangle outlined on the page (none: cleared). |
| `stats` | Frame times, nodes, draw items, layers and masks, memory, `requests` (the Network log's length), and `performance` ("Performance", below). |
| `program.watch {on}` | The Performance panel shows the program's own figures, or no more: the window's program is told. |
| `console.eval {code}` / `console.read {from}` | Runs JS in the inspected page, reads its console. |
| `device.get` | Device mode's state (below), with `presets`, the devices offered: `[{name, width, height, kind}]`. |
| `device.set {on, device, width, height, rotate, zoom, menu}` | Any of them, applied in that order; answers the state. Event `device` when it changed. |
| `network.list {since, epoch}` / `network.body {request}` / `network.clear` / `network.record {on}` | The Network panel, below. |
| `storage.list {kind}` / `storage.usage` / `storage.set {kind, key, value, old}` / `storage.remove {kind, key}` / `storage.clear {kind}` | The Application panel's storage, below. `kind`: `local`, `session` or `cookies`. |
| `idb.start {action, db, store, …}` / `idb.result {ticket}` | IndexedDB, below. |
| `sources.list` / `sources.read {path}` or `{node}` | The Sources panel, below. |
| `prefs.set {key, value}` / `dock {side}` / `close` | The UI's remembered settings, where it is docked (`right`, `bottom`, `window`), closing it. |
| `open` | Opens the inspector (an agent's request: the UI is open already when it asks). |
| `agent.context {node}` | What a model needs in one call, below. |

The events, besides those above: `changed {label, count}` (a change made or undone), `device` (device mode's state),
`docked {side}`, `pick {on}` (pick mode turned on or off by the host), `agent {connected, name}` (an agent came or
left; `connected`: whether one still is), `select {node, by}` and, from a FrogLight started with `--watch`,
`hotreload {status, kind, ms, files, fieldsKept, logicStatePreserved, needsRestart?, error?, capture?, captured?}` (a
save of the site brought up on screen: froglight.md, "Hot reload"). `hello` also answers `agents`, how many are
connected, and `selected`, what the host has selected, so that a UI opened later shows both.

`node.describe` gives:

- `box`: the CSSOM boxes (the border box where it is drawn, and its margin, border and padding widths, its client
  and scroll sizes, its scroll offset), as `getBoundingClientRect` and `getComputedStyle` read them.
- `layout`: display, position, the flex or grid container's lines, overflow and clip, whether it scrolls, its stacking
  (z-index, opacity, filter, blend, mask, transform).
- `rules`: the rules that match, highest precedence first. Each is `{rule, selectors, sheet, origin, layer, media,
  specificity, pseudo, declarations: [{property, value, important, overridden, disabled}]}`. A declaration that
  another one beats is `overridden`, as DevTools strikes it through.
- `computed`: each property's value. The used value where the layout has one (sizes, margins), otherwise the value
  that won the cascade, with the rule it came from.

### Changes

A change goes where a script's change would go, so the page, its scripts and the next recompilation all agree:

- **On a page with scripts**, the host installs a small helper in the page's world (`world.eval`, once) and calls it
  with `Scripts::call_function`. It finds the element by its path of child indexes, which the host computes from the
  compiler's DOM, the same tree as the bridge's, and checks the tag. It sets an attribute, takes the element out (kept
  to be put back) or evaluates the console's code. The DOM's changes then come back as any script's do.
- **On a page without scripts**, the host keeps the page's `LiveSite` while the inspector is open, applies the same
  changes to its DOM as mutation records (`LiveSite::apply`) and compiles it again.
- **A rule's declaration** is switched off or edited in the cascade. The compiler keeps a table of edits, keyed by
  the rule's order and the declaration's index (`lilyframe_compiler::cascade::set_edits`). `Cascade::cascade` applies
  it when it collects what matches, and the page is compiled again. The style sheets' text is never rewritten: the
  compiler keeps no spans, and a sheet loaded from a file stays untouched.
- **Hide** sets `display: none !important` (or `visibility`, or `opacity`) in the element's own style, so it wins
  over any rule. Undo restores the attribute as it was.
- **A bundle** (no DOM) is read-only. The UI says so and offers no edits.

Undo is a stack of inverse changes: the attribute's previous value, the removed element (its parent, the sibling it
was before) and the edit table's previous entry.

### Paint attribution

`DrawList` keeps owner marks while the inspector is open: `(first item, node)`, pushed by `View::frame` before each
command it paints. Any other view's items, and the inspector's own, are marked with no owner. `paint.at` walks the
last frame's items from the top, keeps those whose rectangle (through their matrix and clip) covers the point, and
names their node. Chrome cannot do this: for any pixel it gives the rectangle, glyph, image or layer that painted it,
its colour and its clip, and the element that asked for it. It replaces the hand-written probes of the draw list.

## The UI

A dark, dense panel, docked on the right by default (Cmd+Alt+I or F12 where the application gives it its keys, see
"An optional module"; `--inspect` opens it at start):

- a header with the pick button, the inspected host's kind and title, the undo button and the dock switch;
- the **Elements** tree: indented rows with disclosure triangles, tags in one colour, attributes in another, hidden
  and removed nodes greyed. Hovering a row highlights the element on the page, a click selects it, and a picked
  element is revealed and scrolled into view. The row's eye button hides it and the cross removes it;
- the side panels, as tabs: **Styles** (the rules with a checkbox per declaration, values editable in place, the
  classes as chips you switch), **Computed** (filterable), **Box** (the nested box model with its numbers),
  **Layout** (display, flex or grid, overflow, stacking), **Paint** (what painted the last picked pixel) and
  **Console**;
- beside Elements, as DevTools has them: **Console**, **Sources**, **Network**, **Performance**, **Application** and
  **Changes** (the list of what was changed, see "Changes" above). A narrow inspector shows the views' icons only, the current one with its name;
- a footer with the frame time, the node and draw counts and the memory.

### Device mode

As DevTools' device toolbar (Cmd+Shift+M, or the phone-and-tablet button beside the pick button), the page is laid out
at a phone's or a tablet's size, or at any size, and shown at that size in the page's part of the window:

- **The state** is the host inspector's (`Inspector::device`), so the UI, the device bar and agents all drive it the
  same way: `{on, device, kind, width, height, landscape, zoom, scale}`. `device` is a preset's name (iPhone SE,
  iPhone 14 Pro, iPhone 15 Pro Max, Pixel 7, Galaxy S8+, iPad Mini, iPad Air, iPad Pro, Surface Pro 7, Laptop) or
  `Responsive`; `zoom` is `"fit"` or a fraction (0.25 to 2); `scale` is what the host last drew it at. A size set by
  hand makes it Responsive. `rotate` swaps the width and the height. Sizes are kept between 50 and 4096 CSS pixels.
- **It is remembered** as it was left (the settings' `device`). It ends when the inspector closes and comes back when
  it opens, as in DevTools.
- **The device bar** is a page of its own (`inspector/device.html`), above the page, in the inspected window even when
  the inspector is in a window of its own. It has the device menu, the size fields (Enter or leaving the field sets
  them, Up and Down step them, by 10 with Shift, Escape puts them back), the zoom menu (fit, 50 % to 150 %), rotate
  and close. While a menu is open, the bar's page covers the stage, veiled, so that the menu can open over the page.
- **FrogLight** lays the page out at the device's size (`Panel::split` gives the view that size at the origin) and
  draws it centred in the room under the bar, scaled through a matrix pushed on the draw list (`begin_page`,
  `end_page`). The page's text is rasterized at the drawn size. Every pointer position bound for the page goes
  through `Panel::page_point`, and the stage around the device is not the page's (a press held on the page keeps it).
  Pick mode and the overlay work in the device's coordinates.
- **Responsive** shows handles beside the device's right and bottom edges and at their corner. Dragging one resizes
  the device. The page is centred, so the width grows by twice what the pointer moved and the handle stays under it.

### Network

DevTools' Network panel: a table (name, status, type, initiator, size, time, waterfall), filters by type (Fetch/XHR,
Doc, CSS, JS, Font, Img, Media, WS, Other) and by text, and a request's details in tabs (Headers, Payload, Preview,
Response, Messages for a socket). Two sources feed it:

- **What the document loads.** The host compiles the page itself: the HTML, its style sheets, scripts, images and
  fonts are read from the site's folder, and no request is made. They are listed from the compiled DOM
  (`inspect_panels::document_resources`, then each style sheet's `url()`s and `@import`s), with their size on disk,
  and marked `(compiled)` in the Time column; their General section says "Loaded: from the site's folder, as the page
  was compiled". Their body is read from the site when it is opened. An address outside the site is refused, as the
  compiler refuses it; another origin's is listed with no size.
  A page from the web lists what the browser answered it, marked `(page)`: a file and its size, no answer, or
  `(not asked for)` (a script linked ahead that nothing ran).
- **What the page's scripts ask for.** A helper in the page's world (`inspector/page-world/panels.js`,
  `__lilyInspectNet`) wraps `fetch`, `XMLHttpRequest` and `WebSocket` and records each request: method, address,
  headers both ways, the request's body (64 kB at most), the response's first megabyte, its timings, its state, a
  socket's last 200 messages, and its **initiator**: the first frame of the stack that is not the helper's nor the
  wrapper's, `app.js:9` for a `fetch` on line 9. Clicking it opens that line in Sources.
- **When it starts recording.** The helper is installed when the inspector opens. Opened with the page (FrogLight's
  `--inspect`), it is installed before the page's scripts run, so their first requests are listed. Opened later, the
  requests made before are not: reload the page with the inspector open to see them, as in DevTools.
- **What goes wrong.** A request that failed, or answered 4xx or 5xx, is red in the table and its waterfall bar, and
  counted in the badge on the Network pill ("N requests went wrong").
- **The log** keeps the last thousand requests (`NetLog`). `network.list {since, epoch}` answers what changed since the
  `seq` the UI last read: the UI polls it while the panel is shown, and reads everything again when `epoch` moved
  (cleared, or trimmed past its oldest). `network.record {on}` pauses recording, `network.clear` empties the log.

### Application

DevTools' Application panel, for what the page keeps: **Local storage**, **Session storage**, **Cookies** and
**IndexedDB**. A tree on the left (with an overview of each area's count and size, `storage.usage`), a table of keys
and values on the right, edited in place (double-click a key or a value, or Enter on the selected row; Enter keeps
it, Escape puts it back; the + button adds an entry, Delete removes the selected one), the selected value shown under the table (as a JSON tree when it is JSON), and buttons to
delete a row or clear an area. IndexedDB lists each database's version and stores (key path, auto-increment,
indexes) and a store's entries, a page at a time, each value previewed as a JSON tree (Map, Set, Date and binary
values shown as such, six levels at most); an entry can be deleted, a store cleared, a database deleted.

All of it runs in the page's world (`__lilyInspectApp`), where the storage is: a page that runs no scripts has none
and the panel is not offered. IndexedDB answers later: `idb.start` gives a ticket, `idb.result {ticket}` is asked
until it is done.

### Sources

The site's files as a tree (folders first; hidden folders, `node_modules`, `target`, `bin` and `obj` left out; 3000
files and twelve folders deep at most), and the page's inline `<script>` and `<style>` elements. A file opens in a tab, its lines numbered and
coloured by its language (HTML with its `<style>` and `<script>` bodies coloured as CSS and JavaScript, CSS,
JavaScript, JSON); an image is shown, any other file named with its size. The page's own file opens first. The site
is found from what the page was compiled from (its real path, so a site opened through `..` or a link is found too).
Read-only: editing a sheet's text is a milestone below.

### Performance

What the page costs, and what slows it. Sampled from `stats`, twice a second while the panel is shown and once a second
otherwise (the status line's own reading), so its charts are already filled when it opens. In English, or in French where
the system is.

- **Four figures at the top**: the memory the page's process **reserved** (what it asked the system for: its RAM is less, and
  moves with what the system needs), its **graphics memory** (with what its images and its layers take of it), the pictures
  shown in the last second and those that were late, the processor (100 % is one core). A press on one charts it, large; so
  does one on a figure of "What the page holds".
- **What to look at**, in words: slow frames and what took their time, reserved memory that goes up without coming down, a
  page at work while nothing moves, layers or images that hold much graphics memory, JavaScript's objects, a page of very
  many elements. Nothing to say is said too.
- **Where a frame's time goes**: scripts, style and layout, drawing, the screen (mostly the wait for its next picture), the
  mouse and the keys, as a mean over the last second; then the last **slow frames** of the minute: more than 16.7 ms of work,
  or a present of more than two frames.
- **What the page holds**: JavaScript's objects, images, layers' pictures, elements, drawn items, layers, requests.
- **The whole browser**, where the window's program says it (`program`): each page and what runs it, with the memory it
  reserved, its graphics memory and its processor time.

The process measures it itself (`froglight/src/performance.rs`), while the inspector attends the page and not otherwise:
`stats` answers `performance: {reserved, peak, graphics, images, layers, script, cpu, frames, late, work, stages, slow}`, in
bytes, ms and % of a core, `null` for what the platform does not say. On Windows the graphics memory is DXGI's count for the
process (`QueryVideoMemoryInfo`), a card's own and the computer's that it takes; on macOS it is in the footprint, which is
what `reserved` is there. A host that measures none of it (FrogUI, an embedded document) has its own figures shown under the
same names.

A program asks for it by `win.inspector.toggle({ view: 'performance' })` (`openDevTools {view}` on its link). The panel asks
the program for its figures while it is shown (`program.watch {on}`, told as `inspector-watch`), and gets them by
`win.inspector.figures(…)` (`inspectorFigures`), as the event `program {figures}`. On Windows, `win.inspector.processes()`
reads every process, its reserved and its graphics memory through `froglight --scalpel-proc`, a process of 10 MB that
lives while the panel is shown.

## Plugins and agents

The protocol is the extension surface. Anything that speaks it can inspect and change a page the way the UI does.

- **Panels.** The UI loads panels from `inspector/plugins/*.js` and from the folders named in `LILY_INSPECTOR_PLUGINS`.
  A panel calls `inspector.addPanel({id, title, icon, render(element, api)})` (`icon`, optional: an SVG's markup, drawn
  at 12 px in `currentColor`; a puzzle piece without one). Its `api` has `rpc(op, args)`, `on(event, f)`
  (`selected`, `hovered`, `picked`, `changed`), and the selection. A panel runs in the UI's page with the UI's
  rights, and nothing more.
- **Agents.** `--inspect-port <port>` (or `LILY_INSPECT_PORT`; 0 for any free port) also serves the protocol on
  `ws://127.0.0.1:<port>/inspector`, on the loopback interface only. Every connection must give the token FrogLight
  makes at start (`?token=`, or `Authorization: Bearer`); it prints the address with its token (`inspector: agents at
  ws://…`) and writes both to `agent.json` in the inspector's folder (`LILYFRAME_CACHE/inspector`, else
  `~/.cache/lilyframe/inspector`, LilyFrame's local application data on Windows), a file only the user can read,
  removed when FrogLight ends. A handshake with an `Origin` header is refused, so no web page can reach it. An agent
  gets the same requests as the UI, on the same undo stack, and the events, so it follows what the user picks.
  - *The inspector closed*, agents are answered all the same, against the page as it was just drawn: a model can
    read, query and change the page without the panel. What would show the user something opens the inspector,
    which then shows it: `node.select`, `overlay.highlight` of a node, `paint.highlight`, `overlay.pick`, device mode
    turned on, `dock`, `open`. Closing the inspector leaves the endpoint up.
  - *The UI shows the agents*: a green "agent" pill in its toolbar while one is connected, and an agent's selection
    is selected in the tree as a pick would be.
  - With an agent connected, the host keeps which element drew each item (`paint.at`) even while the inspector is
    closed; with none, it costs nothing.
  - `--inspect-port` also installs the Network recorder before the page's scripts run, as `--inspect` does.
- **`agent.context`** answers what a model needs in one call, kept small:
  - the page's title and address;
  - the selection's path, its outer HTML cut to a few kilobytes, its box, its rules with the overridden
    declarations marked, and its main computed values;
  - its parent and children in one line each;
  - the console's last errors;
  - the changes made so far.
- **The MCP bridge** (`scripts/inspector-mcp.py`, Python's standard library only) turns the WebSocket into an MCP
  server on standard input and output. It connects at its first tool call (it can be started before FrogLight) and
  again, from `agent.json`, when FrogLight was run again. Claude Code takes it with
  `claude mcp add lily-inspector -- python3 <repository>/scripts/inspector-mcp.py`; `--url ws://…` (or
  `LILY_INSPECT_URL`) names an endpoint, `--info <agent.json>` another file. Its tools:

  | Tool | What it does |
  |---|---|
  | `inspect_context` | `agent.context`: what the user is looking at. A model calls it first. |
  | `inspect_events` | The events since the last call; with `wait_seconds`, waits for the user to pick an element. |
  | `inspect_hot_reload` | After a save (FrogLight with `--watch`): waits for the change to be on screen and answers its `hotreload` events. |
  | `inspect_select`, `inspect_highlight` | Shows the user an element (the inspector opens), by `node` or `selector`. |
  | `inspect_query`, `inspect_tree`, `inspect_describe` | Finds elements, walks the tree, describes one (boxes, rules, computed values). |
  | `inspect_set_style` | A property set: inline by default, `where: "rule"` in the rule that applies, or a named `rule` and `decl`. |
  | `inspect_toggle_style` | A declaration switched off or on, by `property` or by `rule` and `decl`. |
  | `inspect_set_class`, `inspect_set_attribute`, `inspect_hide`, `inspect_remove` | The other changes. |
  | `inspect_undo`, `inspect_changes` | Undo (any number of steps), the changes left. |
  | `inspect_paint_at` | What was drawn at a point, and by which element. |
  | `inspect_eval`, `inspect_console` | JavaScript in the page (`$0` the selection), its console. |
  | `inspect_device` | Device mode: its state and presets, or a device, a size, a rotation, a zoom. |
  | `inspect_network`, `inspect_storage`, `inspect_sources`, `inspect_stats` | The panels' data. |
  | `inspect_open` | Opens the inspector, docked at a side or in a window. |
  | `inspect_request` | Any other request of the protocol (IndexedDB, `tree.path`…). |

  Where a tool takes `node` or `selector`, neither means the selection. An answer is cut at 60,000 characters.
  `scripts/inspector-mcp.test.py` tests it: its WebSocket frames, its MCP messages, each tool against a stand-in, a
  stand-in endpoint over a socket (fragments, pings, a restart with another token), seeded random input for its
  decoders, and, with `FROGLIGHT` naming a FrogLight binary, a session against FrogLight itself.

## An optional module

The inspector is a module an application takes or leaves, twice over.

**At build time**, the Cargo feature `inspector` (on by default) of `froglight`, `froglight-core`,
`froglight/android` and `lilyframe-host`. `cargo build --no-default-features` gives a FrogLight with no inspector: no
provider, no endpoint, none of the UI's files, and F12 is a key like any other. `froglight/src/inspector_off.rs`
stands in for the module, so the callers are the same. The C ABI's inspector functions are gone too: an application
that draws its own document (below) needs the feature.

**At run time**, one binary for every application, what opens it being the application's choice:

| | `off` | `program` | `keys` |
|---|---|---|---|
| F12, Cmd+Alt+I, Cmd+Shift+C, Cmd+Shift+M (Ctrl+Shift elsewhere) | the page's | the page's | the inspector's |
| `openDevTools()`, the menu's *Toggle Developer Tools* | nothing | opens it | opens it |

- `froglight --inspector off|program|keys`. FrogLight run by hand has `keys`.
- The web app manifest the page links (`<link rel="manifest">`): `"inspector"`, `true`, `"program"` or `false`
  (LilyFrame's key, not the Web App Manifest's). Absent, a packaged application is `off`, a site run by FrogLight
  `keys`.
- unbound-electron: `webPreferences.devTools`. `false` is `off`, as in Electron. Absent is `program`: as in Electron,
  F12 is the page's, and the application's menu or its own `openDevTools()` opens the inspector. `true`, said
  outright, also gives the window its keys.

An inspector that is `off` or closed costs a frame one test and holds no page: its UI is loaded the first time it opens.
A page cannot open, close or point the inspector: these commands are taken from the program's link alone. One exception: an
application whose manifest says `"inspector": true`, for its own page's Froglet logic. `send("window", "inspector")` opens the
inspector, or closes it: a button beside F12. `send("window", "{\"do\":\"inspector\",\"select\":\"#frog\"}")` opens it on the first
element the selector matches (`openDevTools` takes the same `select` from the program's link); nothing is said when it matches
none. A page of the web that the application shows has no such channel, and is not what
the inspector looks at.

Its panel is a page with scripts: an application that opens it carries the scripts' library, whether its own page has scripts or
not (`--modular` sees to it).

## Several pages

A window whose program shows several pages (an Electron window's `WebContentsView`s, a browser's tabs) has **one**
inspector, the window's, which shows one page at a time and lists the others above its views.

Each of these pages runs in a FrogLight of its own, so the panel reaches it as a remote client does:

1. the program tells the window its pages: `{"op":"inspectorPages","pages":[{"id","title","url"}],"current":id,
   "insets":{"top","right","bottom","left"}}`. `insets` is what it keeps around them (a browser's bar): the panel docks
   within, never under;
2. for the page shown, and only while the panel is open, the program asks its process for an endpoint
   (`{"op":"inspectorServe"}`), which answers `{"ev":"inspector-endpoint","url"}` on its private link;
3. the program hands that address to the window (`{"op":"inspectorConnect","id","url"}`), whose panel connects. The page's
   process answers the requests and draws the overlay over its own frame; the window keeps the dock, the preferences and
   the list;
4. a page that navigates has a new process: the program asks it again and the panel goes on, its side and view kept. A
   page that closes leaves the list. Choosing one in the list sends `{"ev":"inspector-select","id"}`; the program shows
   it (a browser changes tab) and says the new `current`.

The address is a port of 127.0.0.1 with a token of its own; it is on no command line, in no log and never given to a
page, and a handshake with an `Origin` (any web page's) or without the token is refused.

In unbound-electron this needs nothing: the views' pages are listed by themselves. A program that has its own idea of
the list (`lib/electron/devtools.cjs`):

```js
win.inspector.provide({
  pages: () => tabs.map((t) => ({ webContents: t.webContents, title: t.title })),
  current: () => active.webContents,
  select: (webContents) => show(webContents),
  insets: () => ({ top: 84 }),
  changed: ({ open, side, size }) => layOutPages(), // leave the panel its place
});
win.inspector.refresh(); // a tab opened, closed, or changed its title
```

A view drawn by its window's own process (Windows and Linux today) is not listed: the panel shows the window's page there.

## Embedding a document

An application that builds a lilyframe-ui retained document (`lf_ui_document`) and draws its paint list itself gets
the inspector FrogLight's pages get: the tree, Computed and Layout, the paint attribution, pick mode, the agents and
the MCP bridge. Part 4 of `native/lilyframe-host/include/lilyframe_host.h` (`lfh_inspect_*`) is the whole API, and the
header documents each field. `native/lilyframe-host/examples/inspect_embed.c` is the smallest embedder that uses it.

```c
lfh_inspect_options options = { .size = sizeof options, .host = "My app", .title = "Settings" };
lfh_inspector *inspector;
lfh_inspect_start(LFH_ABI_VERSION, &options, &inspector);      /* once: the endpoint, agent.json */
/* each frame, after the document was drawn at (x, y), zoom units of the host per unit of the document: */
lfh_inspect_overlay overlay = { .size = sizeof overlay, .x = x, .y = y, .width = w, .height = h,
                                .zoom = zoom, .scale = pixels_per_unit, .frame_ms = last_frame_ms };
lfh_inspect_frame(inspector, host, document, &overlay);        /* requests answered, events sent */
/* draw overlay.items over the document (lfh_draw_item, as a view's frame gives them) */
/* while overlay.flags & LFH_INSPECT_PICKING, each pointer event first: */
lfh_inspect_pointer(inspector, document, px, py, pressed, &taken); /* taken: the application ignores it */
lfh_inspect_stop(inspector);
```

- **Nothing to hand over but the document.** The inspector reads the tree, the boxes, the styles and the paint list
  from the document itself, through the core (`lf_ui_document_read_tree`, `_read_boxes`, `_read_styles`,
  `_hit_test`, `_read_paint`), and maps them to where the application drew it. It does not need the application's
  draw list. `paint.at` names the node that painted each command of the document's own paint list.
- **Agents are answered with the window closed**, at each `lfh_inspect_frame`, as FrogLight's are. What an agent
  shows the user (a highlight, pick mode) is drawn in the overlay even then. `overlay.agents` counts them.
- **The window** is another FrogLight, `froglight --inspector-window`, started with the endpoint's window address in
  `LILY_INSPECTOR_REMOTE`. It opens with `LFH_INSPECT_OPEN_WINDOW`, `lfh_inspect_open_window`, or an `open` request
  from an agent, and closes with `lfh_inspect_close_window` or by its user (agents stay connected). FrogLight comes
  from `options.froglight`, else `LILY_FROGLIGHT`, else the `PATH`. To start it by hand, give it
  `lfh_inspect_window_url`:
  `LILY_INSPECTOR_REMOTE='ws://127.0.0.1:<port>/inspector?token=…&name=window' froglight --inspector-window`.
  The overlay's flags say whether it is connected (`LFH_INSPECT_WINDOW`), starting, or could not be started.
- **Read-only.** The UI's header says "document · read-only". The Styles pane says the document keeps no style
  sheets. Edits, `undo`, `console.eval` and device mode are refused with a reason. The window cannot dock into the
  application, since it is another process.
- **Which core reads the document.** The document must be read by the copy of the core that made it.
  `liblilyframe_host` carries the core's `lf_ui_*` exports, and an application that makes its documents with them
  passes `reader` NULL. An application that loads a `liblilyframe_ui` of its own (FrogEngine's C# host does) passes
  that library's six functions in an `lfh_document_reader`. Their document ABI must be this library's
  (`LFH_ABI_MISMATCH` otherwise).
- **`agent.json`.** By default it is written in the user's inspector folder, where FrogLight writes its own and the
  MCP bridge looks first. The last process started wins, and the file goes when its endpoint goes. `info_folder`
  puts it elsewhere and `LFH_INSPECT_NO_INFO` writes none; an agent then takes the address
  (`inspector-mcp.py --url`, printed by `lfh_inspect_url`).
- **Threads and failures**, as for a view: every call comes from the thread that started the inspector
  (`LFH_WRONG_THREAD`). A call from inside a host callback is `LFH_BUSY`, and a stop made there waits for the frame to
  end. A panic is caught and poisons the inspector (`LFH_POISONED`): only `lfh_inspect_stop` is taken after it. The
  document is read only during the call it is passed to, and never changed.

Tests:

- `src/ffi_inspect_tests.rs`: the ABI. Serving, `agent.json`, an agent answered with the window closed and its
  highlight in the overlay, pick mode, a window that cannot start, a reader table checked and used, bad arguments,
  another thread, a callback calling back, a panic, and 300 seeded random requests.
- `src/inspect_embed_tests.rs` and `src/inspect_document_tests.rs`: the session and the provider underneath.
- `tests/inspect_embedder.rs`: a C embedder (`tests/c/inspect_embedder.c`) loads the library with `dlopen` and is
  inspected by an agent over the endpoint, end to end. It runs once with this library's core and once with a
  `liblilyframe_ui` loaded beside it, read through a reader table. The same test builds and runs the example.
- `inspector/inspector.test.js` (under Node, run by `src/inspect_panels_tests.rs`): the UI loaded on a made-up DOM,
  its requests answered as a page, a bundle and a document answer them. A document's Styles pane says it keeps no
  style sheets, and its Paint pane asks for a pixel of the document.

## Milestones

1. **FrogLight** (this branch): this note; owner marks and `paint.at`; the `inspect` module with the page and core
   providers and the overlay; the compiler's matched rules and edit table; the UI; F12, Cmd+Alt+I and `--inspect`;
   unit tests for the protocol and the changes; a FrogLight test that shoots it. Then the panels from plugins, the
   agent endpoint, `agent.context` and the MCP bridge (done: `--inspect-port`, agents answered with the inspector
   closed, `scripts/inspector-mcp.py`).
2. **lilyframe-ui**: the core provider serves bundles and documents laid out by lilyframe-ui (read-only: tree, boxes,
   the core style's values, paint). An application that embeds a document in its own process gets the inspector
   through `lfh_inspect_*` in `lilyframe_host`'s C ABI: the endpoint, agents answered with the window closed, the
   overlay drawn by the application, pick mode, the UI in `froglight --inspector-window`, and a reader table for a
   document made by another copy of the core (done on `lily/inspector-embed`, see
   [Embedding a document](#embedding-a-document)).
3. **FrogUI and the Studio**: a C# provider over FrogUI's element tree (boxes, layout, its style values, visibility)
   behind a WebSocket endpoint (`FROG_INSPECT_PORT`). The Studio opens FrogLight's UI with `--inspect-remote`.
4. **More** (done on this branch: the Network, Application, Sources and Performance panels): event listeners, a
   timeline of each frame's work, throttling the network, and editing a style sheet's text for sheets in the site's
   folder.
