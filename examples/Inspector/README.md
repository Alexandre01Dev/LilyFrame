# Inspector: a page to inspect

A small dashboard, "Pond analytics", to try the inspector on (see [docs/inspector.md](../../docs/inspector.md)). It has
cards, a list, CSS variables and a script. `static/` is the same page without its script, which shows the inspector
on a page that runs no scripts: then the page is compiled again after each change, and the console, the storage and
the scripts' requests are not offered.

`site/` is made of:

- `index.html`, with `pond.css` and `img/lily.svg` (the logo and the icon): what the Network panel lists as the
  document's files, `(compiled)`, since the host reads them from the folder as it compiles the page;
- `app.js`: at start, it fetches `data/stats.json`, asks `data/events.json` through an XMLHttpRequest and
  `data/missing.json`, which is not there (a 404, so the Network pill shows a red badge); it fills local and session
  storage and two cookies, and an IndexedDB database `pond` with the stores `frogs` (key path `id`, an index on `pad`)
  and `jumps` (auto-increment). The Refresh button fetches the stats again, adds a visitor, writes to local storage and
  to the console.

## Run

Build FrogLight once (`cd native/froglight && cargo build --release`), then, from the repository's root (`--inspect`
opens the inspector with the page, so the requests `app.js` makes at start are listed too):

```bash
native/froglight/target/release/froglight --site examples/Inspector/site --size 1280x760 --inspect
```

The inspector opens docked at the right. It needs the JS bridge, as the page's scripts do (`FROG_JSBRIDGE`, or the
bridge found beside FrogLight): its interface is a LilyFrame page of its own.

| Keys | What they do |
| --- | --- |
| F12, Cmd+Alt+I (Ctrl+Shift+I off macOS) | open or close the inspector |
| Cmd+Shift+C (Ctrl+Shift+C) | pick an element on the page (opens the inspector if it is closed) |
| Escape | leave pick mode |
| Cmd+Z in the inspector | undo the last change |

Things to try:

- **Pick**: Cmd+Shift+C, move over the cards (each box is outlined with its margin, border, padding and content as
  DevTools colours them, with a tag naming it), click one: it is selected in the tree, its rules shown.
- **Styles**: hover a declaration and untick it (it is struck out, the page changes at once), click a value to edit
  it, add a class with "+ class", untick a class.
- **Tree**: hover a row to outline its element; the eye and bin buttons on a row (H, Delete) hide or remove it; the Changes view
  lists everything changed, and Undo takes it back.
- **Console**: `$0` is the selected element, as in DevTools (`$0.textContent`, `$0.style.color = 'red'`).
- **Paint**: what was drawn under a point, each draw item with the element that drew it.
- **Dock**: the dock button moves the inspector to the bottom (`LILY_INSPECT_DOCK=bottom` starts it there) or into a
  window of its own; drag its edge to resize it.
- **Network**: the document's four files, then `stats.json` (fetch) and `events.json` (xhr), their initiator
  `app.js:9` and `app.js:21` (a click opens the line in Sources), and `missing.json` in red. Click a request for its
  headers, its preview (a JSON tree) and its response; press Refresh to see a new one arrive.
- **Application**: Local storage (`theme`, `lastVisit`, `dashboard` shown as a JSON tree under the table), Session
  storage, Cookies, and IndexedDB → `pond` → `frogs` with its four frogs. Double-click a value to edit it, and see the
  page's scripts read the new one.
- **Sources**: the site's files and the page's inline code; `index.html` opens first.
- **Performance**: frame rate, frame time, nodes, draws, layers, memory and requests over the last minute.
- **Device**: Cmd+Shift+M, or the phone button beside the pick button: the page at a phone's or a tablet's size.

The inspector without scripts:

```bash
native/froglight/target/release/froglight --site examples/Inspector/static --size 1280x760 --inspect
```

## Agents

FrogLight serves the inspector to agents with `--inspect-port` (0: any free port). An MCP client, Claude Code for
one, then sees what you pick and can try a fix on the page while you watch:

```bash
native/froglight/target/release/froglight --site examples/Inspector/site --size 1280x760 --inspect-port 0
```

```bash
claude mcp add lily-inspector -- python3 "$PWD/scripts/inspector-mcp.py"
```

FrogLight prints `inspector: agents at ws://127.0.0.1:<port>/inspector?token=…` and writes it to `agent.json`, where
the bridge finds it. Then ask the model, for instance: "look at what I selected in the inspector and make the cards'
corners square". It calls `inspect_context`, then `inspect_toggle_style` or `inspect_set_style`; the change shows at
once and is in the Changes view, where Undo takes it back. The inspector can stay closed: the model's questions are
answered all the same, and what it shows you (a selection, a highlight) opens it. A green "agent" pill in the
toolbar says an agent is connected.

## Plugins

`LILY_INSPECTOR_PLUGINS` names folders of plugin panels (`:`-separated, `;` on Windows); each `.js` file in them adds
a tab to the side pane through `inspector.addPanel`. The built-in Contrast tab is one
(`native/lilyframe-host/inspector/plugins/contrast.js`), a model to copy.

## Without motion

The overlay springs from one element to the next, glows as it arrives and fades in where it appears, and a pick sends
a ripple out from the chosen element. `LILY_INSPECT_MOTION=0` draws it in place at once.
