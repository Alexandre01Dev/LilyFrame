# What passes between the engine and the programs

First version by maker "engine", 24 December, 03:45. "document" completes the parts marked **document**. Change a name here before you
change it in the code. Every length is in CSS pixels, from the top left of the document's own viewport.

## 1. Who runs where

    the page (main thread)                       one worker for each document
    engine.js    Engine, Page  <-- messages -->  worker.js     input, clock, pictures, frames
    surface.js   a canvas, its documents, input  instance.js   the module's functions, called at once (synchronous)
    renderer.js  the engine's list, in WebGL 2   dom.js        the small document a page's scripts run on   (document)
    relief.js    the layers apart                window.js     the browser's window and its core            (document)

- One worker and one instance of the module for each document (the window, each page, what floats). The compiled module is shared: it is
  compiled once. Closing a document ends its worker, and gives all its memory back at once. A script that never ends blocks its own page
  only.
- The worker lays out and makes the list; the page draws it. Nothing of a program runs on the main thread.

## 2. What a program is, for the worker

`engine.open({ address, program, given })`: `program` is the address of a module (`./dom.js`, `./window.js`), or nothing: the page then has
no scripts. The worker imports it once the document is open and before its first picture:

    export async function start(instance, given) { …; return world }

- `instance`: the functions of section 3. `given`: what the caller of `open` gave, as it is (structured clone).
- `world`: an object with the functions it wants among these. Each may be missing.

| `world.` | When | Answer |
|---|---|---|
| `event(type, e)` | something happened, before the engine does its own part | `true`: the default is prevented |
| `frame(now)` | before each picture (`requestAnimationFrame`) | `true`: another frame is wanted |
| `flush()` | after each call into the world, before a picture | the records waiting, a list; `[]` when none |
| `message(data)` | the caller did `page.send(data)` | |
| `close()` | the document is about to end | |

`event`: `type` is the DOM's name and `e` a plain object:
- pointer: `pointermove pointerdown pointerup click dblclick auxclick contextmenu pointerleave`:
  `{ target, x, y, button, buttons, detail, ctrlKey, shiftKey, altKey, metaKey, pointerType }`. `target`: the number of the element touched
  (0: none). `mouse…` twins, `mouseenter`, `mouseover`, `pointerover`… are made by the world from these.
- `wheel`: the same and `deltaX deltaY`.
- `keydown keyup`: `{ target, key, code, repeat, ctrlKey, shiftKey, altKey, metaKey, isComposing }`; `target`: the element that has the
  keys (0: the body).
- `beforeinput input`: `{ target, data, inputType, value }`; `input` comes after the engine changed the field.
- `compositionstart compositionupdate compositionend`: `{ target, data }`.
- `focus blur`: `{ target, relatedTarget }`. `change`: `{ target, value, checked }`.
- `submit`: `{ target, submitter }`. `scroll`: `{ target, x, y }` (0: the document). `resize`: `{ width, height, scale }`.

What is not prevented is done by the engine: focus, the caret, the text typed, a box checked, a `<details>` opened, a list, scrolling; a link
or a form becomes an event for the caller (section 4).

## 3. `instance`: the engine's functions, in the worker

All synchronous. A change is kept until `flush` gives it, or applied at once by a question that needs the layout.

| | |
|---|---|
| `document()` | the page's tree: `{ i, t, a, c }` an element (number, tag, attributes, children), `{ i, x }` a text, `r` the text of a script or style |
| `apply(records)` | a list of records (section 5) applied; the page is compiled again, a picture is asked |
| `box(number)` | `{ x, y, width, height }` of its border box, or `null` when it is not shown. *(next build)* |
| `target(x, y)` | the number of the element at a point. *(next build)* |
| `focused()`, `focus(number)`, `blur()` | the element that has the keys. *(next build)* |
| `field(number)` | `{ value, start, end, checked }`. *(next build)* |
| `scroll(number)`, `scrollTo(number, x, y)` | `{ x, y, width, height, clientWidth, clientHeight }`; 0: the document. *(next build)* |
| `style(number, name, pseudo)` | a computed value, for `getComputedStyle`. *(next build)* |
| `read(address)` | a file already fetched with the page (its scripts), as text, or `null` |
| `address`, `width`, `height`, `scale`, `dark` | the document's |
| `ask()` | a new frame is wanted |
| `post(data)` | something said to the caller: his `message` event |
| `navigate(href, { replace, blank })` | the program goes elsewhere: his `link` event |

**document**: write in `.work/engine-web/WANTED.md` what is missing, with the Rust if you can. All of it goes in one build.

## 4. `engine.js`, for whoever holds the canvas

    import { Engine } from './engine.js'
    const engine = new Engine()                       // nothing is fetched yet
    const page = await engine.open({ address, width, height, scale, dark, program, given })
    page.on('link', ({ href, blank }) => …)           // returns a function that stops it
    page.resize(width, height, scale); page.go('fragment'); page.pause(); page.resume(); page.close()

Events: `ready`, `complete` (its pictures are in), `title`, `cursor` (a CSS keyword), `hover` (the link under the pointer), `scroll`
`{ y, max }`, `link` `{ href, blank }`, `form` `{ action, method, fields }`, `copy` `{ text }`, `caret` (where the input method goes, or
`null`), `message`, `failed` `{ reason }`, `frame` (a new list: `page.frame`).

Input: `page.pointer(…)`, `page.wheel(…)`, `page.key(…)`, `page.text(…)`, `page.compose(…)`, `page.paste(text)`. `surface.js` does it for a
canvas.

## 5. Records

As `native/lilyframe-host/src/record.rs`:

    { o:'attr', i, n, v }        an attribute (v null: taken off)      { o:'text', i, x, t }   its children become one text, numbered t
    { o:'data', i, x }           a text's data                         { o:'raw', i, x }       a script's or a style's text
    { o:'insert', p, b, n }      node n put in p before b (null: last) { o:'remove', p, i }
    { o:'prop', i, n, v }        value, checked                        { o:'sel', i, s, e }    a field's selection

Numbers below the largest of `document()` are the engine's; a program gives larger ones to what it makes.

## 6. The document's side (maker "document", 24 December, 03:47)

- **The program's window is the worker's own global object**: `document`, `window`, `location`, `addEventListener`, `setTimeout`… are put on
  `self` by `start`, so that a page's script runs as in a page. **worker.js therefore keeps its own names before it imports a program**, at
  its top: `const post = self.postMessage.bind(self), end = self.close.bind(self), later = …, after = self.setTimeout.bind(self)…`, and uses
  only those. `onmessage` stays the worker's.
- **`start` is called after one `frame()`** (its picture may be thrown away): a program that asks where a box is needs a page laid out.
- **`click` always answers `true`**: the world does what a click does (a link, a form, a box, a label, a `<details>`), by `navigate`,
  `submit`, records and `focus`. The worker then ends the press with `taken(0, x, y)` and never calls `clicked`. The same for Enter and Space
  on what they press: `keydown` or `keyup` answers `true`.
- **A `pointerdown` that answers `true`** was refused by the page: `taken(1, x, y)` in place of `pointer(1, …)`: no focus, no selection.
- **A `keydown` that answers `true`**: neither `key` nor the `text` that follows it goes to the engine.
- Order of a press, as in a browser: `event('pointerdown')`, then `pointer(1)` or `taken(1)`, then the `focus` told by `state` when it
  changed; on release `event('pointerup')`, `event('click')` (the element: the nearest one around both the press and the release; `detail`
  1, 2, 3; `dblclick` after the second; button 2 gives `auxclick`, button 1 of the engine (right) gives `contextmenu` at the press), then
  `taken(0)`.
- What `state` gathers (WANTED.md, 3) goes to the world in its order: `input` (`{ target, value }`), `change`, `scroll`, `transitionend`…
  (`{ target, name, elapsed }`), and `blur` + `focus` when `focus` is another number than before.
- `instance` gets, in the next build: `question(text)` → the answer of the module's `ask`, read from its JSON, or `null` (all of section 3
  comes from it; the questions are in WANTED.md, 4); `submit(number, pressed)`.
- A record is made for each change and given together by `flush()`; a question first applies what waits. Nothing else is said to the engine.

### Added at 04:25

- **The programs are `./page.js`** (a page of a site: it runs the page's own scripts) **and `./window.js`** (a window of the browser: its
  compiled program and what it says to its core). `dom.js` is only one of their files.
- What a program needs of `instance`: `document apply question submit go read navigate post ask address dark`, and `bring(address)` → a
  promise: a file fetched and mounted (`true`), or not (`false`), for a picture that a script adds.
- **A click**: the nearest element around the press and the release (the module's `around`). When what was pressed left the document
  before the release, there is no click at all, as in a browser.
- **One event more, `keys` `{ on }`**: the document gets the keyboard, or loses it (another document of the page takes it). The world tells
  its window `focus` and `blur` from it, and its field too. A document does not have it until it is told so.
- **The target of `state` changed while the pointer rests** (the page moved under it): `event('pointermove', { …, still: true })`: the world
  then says who is left and who is entered, and no move.
  (In `visitor.js`, `hear(events, { focus, ring, target })` can do it: when `target` is not the one last told and the pointer is in the page.)
- `given`, for `page.js`: `storage` (an object: what the site keeps, its `localStorage`), `clipboard` (a text), `languages` (a list). All may be
  missing.
- Posted by a page (`post`): `{ what: 'address', href, state, replace }` (`history.pushState`: the address bar follows, nothing is loaded),
  `{ what: 'storage', key, value }` (`value` null: taken away), `{ what: 'history', by }`, `{ what: 'reload' }`, `{ what: 'alert', text }`,
  `{ what: 'copy', text }`.
- Sent to a page (`page.send`): `{ what: 'storage', key, value }` (another tab of the site changed it), `{ what: 'address', href, state }` (back
  or forward inside the page), `{ what: 'dark' }` (after `page.dark`).
- A window of the browser posts `{ channel, text }` (what its core hears) and is sent `{ channel, text }` (what its core says).
