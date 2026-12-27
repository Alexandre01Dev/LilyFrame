# What passes between the engine and the programs

First version by maker "engine", 24 December, 03:45; sections 1 to 5 brought up to date with the module of LilyFrame's main on 24 December at 12:45.
"document" keeps section 6. Change a name here before you change it in the code. Every length is in CSS pixels, from the top left of the
document's own viewport.

## 1. Who runs where

    the page (main thread)                              one worker for each document
    engine.js     Engine, Page          <- messages ->  worker.js     input, clock, frames, what is said
    surface.js    a canvas, its documents, flat         instance.js   the module's functions, called at once (synchronous)
    input.js      pointer, wheel, keys, text            load.js       the page and its files, fetched, in one archive
    renderer.js   the engine's list, in WebGL 2         pictures.js   what the browser decodes and draws (pictures, emoji)
      sheet.js passes.js layers.js shaders.js weights.js  list.js     the list, packed for the page
    relief.js     the layers apart                      borrowed.js   the letters no font here has, as a font traced from the browser's
                                                        visitor.js    what the visitor does, as the DOM names it, for a program
                                                        choices.js    the list of a <select>, for a program
    space.js      a document seen in space              page.js       the program of a site's page           (document)
    state.js      in a scene that was there before      window.js     the program of a browser's window      (document)

- One worker and one instance of the module for each document (the window, each page, what floats). The compiled module is shared: it is
  compiled once. Closing a document ends its worker, and gives all its memory back at once. A script that never ends blocks its own page
  only.
- The worker lays out and makes the list; the page draws it. Nothing of a program runs on the main thread.
- Static files only: `engine.wasm.gz` is unpacked by the browser, whatever the server says of it. `fonts/` holds the three fonts the engine
  falls back on. Nothing is fetched before `open` or `load`.

## 2. What a program is, for the worker

`engine.open({ address, program, given })`: `program` is the address of a module, seen from worker.js (`./page.js`, `./window.js`), or
nothing: the page then has no scripts. The worker imports it once the document is laid out and before it is `ready`:

    export async function start(instance, given) { …; return world }

- `instance`: the functions of section 3. `given`: what the caller of `open` gave, as it is (structured clone).
- `world`: an object with the functions it wants among these. Each may be missing.

| `world.` | When | Answer |
|---|---|---|
| `event(type, e)` | something happened, before the engine does its own part | `true`: the default is prevented |
| `frame(now)` | before each picture (`requestAnimationFrame`) | `true`: another frame is wanted |
| `flush()` | after each call into the world, before a picture | the records waiting, a list; `[]` when none |
| `message(data)` | the caller did `page.send(data)`; `{ what: 'dark' }` after `page.dark(…)` | |
| `close()` | the document is about to end | |

`event`: `type` is the DOM's name and `e` a plain object:
- pointer: `pointermove pointerdown pointerup click dblclick auxclick contextmenu pointerleave`:
  `{ target, x, y, button, buttons, detail, ctrlKey, shiftKey, altKey, metaKey, pointerType }`. `target`: the number of the element touched
  (0: none). `mouse…` twins, `mouseenter`, `mouseover`, `pointerover`… are made by the world from these.
- `wheel`: `{ target, x, y, deltaX, deltaY }`.
- `keydown keyup`: `{ target, key, code, repeat, ctrlKey, shiftKey, altKey, metaKey, isComposing }`; `target`: the element that has the
  keys (0: the body).
- `beforeinput input`: `{ target, data, inputType, value }`; `input` comes after the engine changed the field.
- `compositionstart compositionupdate compositionend`: `{ target, data }`.
- `focus blur`: `{ target, relatedTarget }`. `change`: `{ target, value }`. `keys`: `{ on }`.
- `scroll`: `{ target, x, y }` (0: the document). `resize`: `{ width, height, scale }`. `transition…`, `animation…`: `{ target, name, elapsed }`.

What is not prevented is done by the engine: focus, the caret, the text typed or being composed, a box checked, scrolling; a link or a form becomes
an event for the caller (section 4). In a page without a program it also opens a `<details>`, and Enter and Space press what has the keys. The list
of a `<select>` is made of the page's own elements, by its program (`choices.js`): without one it does not open.

## 3. `instance`: the engine's functions, in the worker

All synchronous. A change is kept until `flush` gives it, or applied at once by a question that needs the layout.

| | |
|---|---|
| `document()` | the page's tree: `{ i, t, a, c }` an element (number, tag, attributes, children), `{ i, x }` a text, `r` the text of a script or style |
| `apply(records)` | a list of records (section 5) put in the page |
| `question(text)` | an answer of the engine's, or `null`: `box n`, `layout n`, `window`, `at x y`, `scroll n x y`, `focus n [1]`, `blur`, `field n`, `checked n`, `style n property [pseudo]`, `text n from to`, `caret x y`, `selection`, `media query`, `supports condition`, `title text`, `parse tag markup`, `picture n`, `moment` (`.work/engine-web/module/host/program.rs` says what each answers) |
| `give(pixels, at => api.canvas(number, width, height, at))` | what a `<canvas>` of the program's holds now (four bytes a pixel, not multiplied by their alpha), shown from the next picture on; a size of 0: it is gone |
| `submit(form, button)` | a form sent, by the button that was pressed when there is one: the caller's `form` event |
| `go(fragment)` | scrolls to an element, by its id |
| `read(address)` | a script fetched with the page, as text, or `null` |
| `bring(address)` | a file fetched now, for a picture a script adds: a promise of `true`, refused when it does not come |
| `address`, `width`, `height`, `scale`, `dark` | the document's |
| `ask()` | a new frame is wanted |
| `frame()` | the page laid out and painted at once, for its measures (how far it goes: `window`); what it drew goes with the next picture |
| `post(data)` | something said to the caller: his `message` event |
| `copy(text)` | a text for the clipboard: his `copy` event |
| `navigate(href, { replace, blank })` | the program goes elsewhere: his `link` event |

## 4. `engine.js`, for whoever holds the canvas

    import { Engine } from './engine.js'
    import { Surface } from './surface.js'
    const engine = new Engine(), surface = new Surface(canvas)     // nothing is fetched yet
    const page = engine.open({ address, width, height, scale, dark, clear, fragment, program, given, owners })
    surface.add(page, { x, y, paper, radius, still })              // over those already there
    page.on('link', ({ href, blank }) => …)                        // returns a function that stops it
    await page.ready                                               // its first picture; refused when it cannot be
    page.resize(width, height, scale); page.go('fragment'); page.pause(); page.resume(); page.close()

`Engine.possible`: whether this browser has all it takes (WebAssembly, WebGL 2, OffscreenCanvas, DecompressionStream). `engine.load()` fetches
and compiles the module ahead. `clear`: nothing is painted under a page that has no ground of its own (white otherwise). `still`: the address of a picture of the page, shown until its first list comes.
`new Surface(canvas, { scale })`: so many device pixels are drawn in a CSS pixel; without it, as many as the screen has. The caller resizes the
documents himself: `surface.onsize = (width, height, scale) => page.resize(width, height, scale)`.
Out of sight, a canvas lets its documents sleep. A finger or a wheel moves the page around once the document has nothing left to scroll that way.
When the browser takes the canvas's context away (`webglcontextlost`: a phone short of memory), the documents are to be opened again.

Events: `ready`, `complete` (its pictures are in), `title`, `cursor` (a CSS keyword), `hover` (the link under the pointer), `scroll`
`{ y, max }`, `editing` (a text is), `caret` (`[x, y, width, height]`, or `null`), `link` `{ href, blank }`, `form` `{ action, method,
fields }`, `secret` (a form with a password was sent: nothing of it leaves), `copy` `{ text }`, `message` `{ data }`, `failed` `{ reason }`,
`closed`, `frame` `{ list, width, height, scale }` (a new list: whoever takes it says `page.drawn()` once it is drawn, or no more than two
come). What they say is kept on `page` too: `title cursor link y max editing caret room zoom`.

Input, done by `input.js`: `page.pointer(what, x, y, button, mods)`, `leave()`, `scroll(x, y, dx, dy)` (pixels), `notches(x, y, amount)`
(a wheel, animated), `scrollTo(y)`, `keys(on)`, `key(key, action, mods, name, code)`, `text(text)`, `compose(text, done)` (a text of an
input method: each step is shown in the field), `paste(text)`, `magnify(zoom)`, `dark(value)`, `send(data)`.

**In a scene** (`tests/scene.html` is a whole one): `const renderer = new Renderer(gl), sheet = renderer.sheet()`; at each `frame`,
`sheet.take(list, { width, height, scale })` (device pixels), then one of
- `renderer.texture(sheet, { smaller: true }).texture`: the page's picture, to put on anything; its first row is at the bottom;
- `renderer.draw(sheet, { width, height, x, y })`: flat, to the pixel; or with `view` (a matrix) in space;
- `renderer.draw(relief(sheet), { width, height, view, step })`: its layers apart (`open({ owners: true })`), each step `8 * step` high.
  A box that holds others is a sheet of paper with a thickness and a shadow; a text or a drawing on a clear ground floats over it.

`kept(gl, () => …)` around them puts back what they change in the context. `new Input(canvas, find, place)` gives the documents the pointer,
the wheel and the keys: `find(x, y, held)` says which page is at a point of the window and where in it, `at(matrix, x, y)` (space.js) helps.

## 5. Records

As `native/lilyframe-host/src/record.rs`:

    { o:'attr', i, n, v }        an attribute (v null: taken off)      { o:'text', i, x, t }   its children become one text, numbered t
    { o:'data', i, x }           a text's data                         { o:'raw', i, x }       a script's or a style's text
    { o:'insert', p, b, n }      node n put in p before b (null: last) { o:'remove', p, i }
    { o:'prop', i, n, v }        value, checked                        { o:'sel', i, s, e }    a field's selection
    { o:'img', i }               its picture's file has come

Numbers below the largest of `document()` are the engine's; a program gives larger ones to what it makes. A file of the site is named by its
path (`/en/a.png`): the engine does not know its full address.

## 6. The document's side (maker "document"; written again on 24 December, 12:52)

    page.js       the program of a site's page: runs its scripts        window.js     the program of a window of the browser
    globals.js    the window: its names, clock, storage, addresses      gestures.js   what the visitor does, given as the DOM's events
    document.js   the document, its changes told to the engine          events.js     events, their way through the tree, mistakes
    dom.js        nodes, elements, shadow trees                         elements.js   the kinds of elements: links, fields, forms, dialogs
    selectors.js  `querySelector`, `matches`                            style.js      `style`, `classList`, computed values
    boxes.js      where things are, scrolling                           ranges.js     ranges and the selection
    svg.js        the shapes of an <svg>: lengths, points, matrices     animations.js `element.animate`
    observers.js  mutations, sizes, what comes in view                  canvas.js     what scripts draw in a canvas, given to the engine
    fonts.js      the page's own fonts, for canvases                choices.js    the list of a `<select>` (maker "engine")

**The program's window is the worker's own global object**: `document`, `window`, `location`, `addEventListener`, `setTimeout`… are put on `self`
by `start`, so that a page's script runs as in a page. worker.js therefore keeps its own names before it imports a program.

**The visitor** (visitor.js calls `world.event`; `true`: the program refused it, or did it itself)
- A press: `pointerdown`, then the engine's `pointer(1)`, or `taken(1)` when it was refused (no focus, no selection); on release `pointerup`,
  `click` (the nearest element around the press and the release; none when what was pressed left its place, or was moved), then `taken(0)`. The world does
  what a click does (a link, a form, a box, a label, a `<details>`), by `navigate`, `submit`, records and `focus`: the engine never does it too.
- A `keydown` that answers `true`: neither the key nor the text that follows it goes to the engine. Enter and Space on what they press are the world's.
- `keys` `{ on }`: the document gets the keyboard, or loses it. The world tells its window, then its field, `focus` and `blur` from it. While it has not
  got it, an element may take the focus and nothing is said of it, as in a browser.
- An element that called `setPointerCapture` hears every event of the pointer until the release, wherever it goes; the engine knows nothing of it.
- `pointermove` with `still`: the page moved under a pointer at rest. Who is left and who is entered is said, and no move.
- `input` and `change` come from the engine (a field typed in, a slider); a field's `change` is made by the world, when the keys leave
  it or at Enter, if the value is another one than before the visitor's first edit.
- The list of a `<select>` is made of elements of the page, over everything (choices.js, after LilyFrame's own script); while it is open the pointer and the keys are its own.
- Tab is the world's: from what has the keys, or had them last, was pressed, or was reached by a link; once in a group of radio buttons, never in a part that is `inert` nor out of a
  modal dialog, and after the last place the first again.
- The fragment of an address, at the start and later, is the world's: it brings the element in sight, with `scroll-margin` and `scroll-padding`.

**What the world tells the engine**: a record for each change, given together by `flush()`; a question first applies what waits. A file of the page's own
site is named by its path (`/lilyframe/…`), whatever the script wrote.
- `attr text data raw insert remove prop sel img`: section 5. An inserted node is `{ i, t, a, c }` or `{ i, x }`.
- `{ o: 'shadow', i }`: an element hosts a shadow tree; in an inserted node, `s` is its host's number and `h: []` says that it hosts one. `mode` open or closed, no slots.
- A node that is moved is taken out, then put: what had the keys in it loses them.
- `{ o: 'anim', k: 'set', u, i, f, t, s }`: an animation made by a script (`u` its name, `f` its keyframes, `t` its timing, `s` where it is);
  `k: 'state'` when it is played, paused, moved in time; `k: 'cancel'` when it is taken away. The engine plays it; its ends are told by `frame`.

**`given`, for `page.js`**, all may be missing: `storage` (what the site keeps, its `localStorage`), `clipboard` (a text), `languages` (a list).

**Posted by a page** (`message` of section 4): `{ what: 'address', href, state, replace }` (`history.pushState`: the address bar follows, nothing is
loaded), `{ what: 'storage', key, value }` (`value` null: taken away), `{ what: 'history', by }`, `{ what: 'reload' }`, `{ what: 'alert', text }`,
`{ what: 'copy', text }`, `{ what: 'part', name, said }`.
**Sent to a page** (`page.send`): `{ what: 'storage', key, value }` (another tab of the site changed it), `{ what: 'address', href, state }` (back or
forward inside the page), `{ what: 'dark' }` (after `page.dark`), `{ what: 'part', name, code, address, given }`: what the browser itself does in a page
(`../page/find.js`, `../page/reader.js`: the body of a function of `tell` and `location`); it answers by `part`.
**A window of the browser** posts `{ channel, text }` (what its core hears) and is sent `{ channel, text }` (what its core says).

**A page's scripts** run in a browser's order: those met on the way, then modules and `defer`; a module is waited for up to its first `await`. An animation
made by a script tells its end before the picture; it asks `moment` first (WANTED.md 8), so that who hears of it finds the boxes where they ended.

**A canvas** is drawn by one of the worker's own (`OffscreenCanvas`: 2D, WebGL, WebGL 2). After the program's part of a picture, the pixels of those that
were drawn in are given to the engine (`api.canvas(number, width, height, at)`; its size 0: it is gone), their corners cut as the page's sheets round them; one more
than a screen away waits. `webgpu` is `null`. Another canvas can be drawn in it, and an `<img>` once it said `load`, but not an SVG. The page's `@font-face` are
known to it once a script asks for a 2D context (fonts.js); a text written before they came is not written again.

**A style sheet or a picture a script adds** is fetched, given to the engine, then says `load` or `error`.

**Its checks**: `.work/engine-web/compare-next/` plays the same gestures in Chrome and on this document and prints what differs; `tests/program.html` and
`tests/moved.html` are two of its pages.

**What is not there.** No frames (the window of an `<iframe>` is `null`), `canvas.toDataURL`, slots, `adoptedStyleSheets`, `insertRule`, `document.write`, `document.getAnimations`, sound or video. What a classic script declares by
`let`, `const` or `class` at its top is not seen by the next one. A script that asks for what is missing is stopped alone and named in the console.
