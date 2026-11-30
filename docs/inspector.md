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
| `node.describe {node}` | `{box, layout, computed, rules, inline, classes}`, as below. |
| `style.toggle {node, rule, decl, on}` | A declaration of a rule switched off or back on. |
| `style.set {node, rule, decl, property, value}` | A declaration edited (`decl` -1 adds one). |
| `inline.set {node, text}` | The element's `style` attribute. |
| `class.toggle {node, name, on}` | A class added or removed. |
| `node.hide {node, how}` | `how`: `display`, `visibility` or `opacity`; again to show it. |
| `node.remove {node}` | The element taken out of the document. |
| `undo` | The last change undone. Changes are a stack the UI lists. |
| `paint.at {x, y}` | Every draw item covering the point, topmost first: `{index, kind, rgba, rect, clip, layer, node}`. |
| `stats` | Frame times, nodes, draw items, layers and masks, textures, memory. |
| `console.eval {code}` / `console.read {from}` | Runs JS in the inspected page, reads its console. |
| `device.get` | Device mode's state (below), with `presets`, the devices offered: `[{name, width, height, kind}]`. |
| `device.set {on, device, width, height, rotate, zoom, menu}` | Any of them, applied in that order; answers the state. Event `device` when it changed. |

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

A dark, dense panel, docked on the right by default (Cmd+Alt+I or F12; `--inspect` opens it at start):

- a header with the pick button, the inspected host's kind and title, the undo button and the dock switch;
- the **Elements** tree: indented rows with disclosure triangles, tags in one colour, attributes in another, hidden
  and removed nodes greyed. Hovering a row highlights the element on the page, a click selects it, and a picked
  element is revealed and scrolled into view. The row's eye button hides it and the cross removes it;
- the side panels, as tabs: **Styles** (the rules with a checkbox per declaration, values editable in place, the
  classes as chips you switch), **Computed** (filterable), **Box** (the nested box model with its numbers),
  **Layout** (display, flex or grid, overflow, stacking), **Paint** (what painted the last picked pixel) and
  **Console**;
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

## Plugins and agents

The protocol is the extension surface. Anything that speaks it can inspect and change a page the way the UI does.

- **Panels.** The UI loads panels from `inspector/plugins/*.js` and from the folders named in `LILY_INSPECTOR_PLUGINS`.
  A panel calls `inspector.addPanel({id, title, icon, render(element, api)})` (`icon`, optional: an SVG's markup, drawn
  at 12 px in `currentColor`; a puzzle piece without one). Its `api` has `rpc(op, args)`, `on(event, f)`
  (`selected`, `hovered`, `picked`, `changed`), and the selection. A panel runs in the UI's page with the UI's
  rights, and nothing more.
- **Agents.** `--inspect-port <port>` (or `LILY_INSPECT_PORT`) also serves the protocol on
  `ws://127.0.0.1:<port>/inspector`, on the loopback interface only. Every connection must give the token the host
  prints at start (`?token=`). An external program, such as an LLM agent, gets the same requests as the UI. It also
  gets the events, so it follows what the user picks.
- **`agent.context`** answers what a model needs in one call, kept small:
  - the page's title and address;
  - the selection's path, its outer HTML cut to a few kilobytes, its box, its rules with the overridden
    declarations marked, and its main computed values;
  - its parent and children in one line each;
  - the console's last errors;
  - the changes made so far.
- **The MCP bridge** (`tools/inspector-mcp.py`, standard library only) turns the WebSocket into an MCP server on
  standard input and output. It exposes these tools: `inspect_context`, `inspect_select`, `inspect_describe`,
  `inspect_tree`, `inspect_set_style`, `inspect_toggle_style`, `inspect_hide`, `inspect_undo`, `inspect_paint_at`,
  `inspect_eval` and `inspect_device`. Claude Code, or any MCP client, then sees what the user selected and can try a fix live. Every
  change goes on the same undo stack and shows in the UI's change list.

## Milestones

1. **FrogLight** (this branch): this note; owner marks and `paint.at`; the `inspect` module with the page and core
   providers and the overlay; the compiler's matched rules and edit table; the UI; F12, Cmd+Alt+I and `--inspect`;
   unit tests for the protocol and the changes; a FrogLight test that shoots it. Then the panels from plugins, the
   agent endpoint, `agent.context` and the MCP bridge.
2. **lilyframe-ui**: the core provider serves bundles and documents laid out by lilyframe-ui (read-only: tree, boxes,
   the core style's values, paint). An app built on lilyframe-ui gets the inspector through FrogLight's
   `ViewPages`.
3. **FrogUI and the Studio**: a C# provider over FrogUI's element tree (boxes, layout, its style values, visibility)
   behind a WebSocket endpoint (`FROG_INSPECT_PORT`). The Studio opens FrogLight's UI with `--inspect-remote`.
4. **More**: event listeners, a performance timeline over frames, a network panel, and editing a style sheet's text
   for sheets in the site's folder.
