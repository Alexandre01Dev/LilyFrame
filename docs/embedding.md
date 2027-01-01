# LilyFrame in any application: `lilyframe-embed`

One native library shows a LilyFrame page inside an application written in any language, over any toolkit or engine. The
application gets a finished picture and shows it where it likes; it passes on the mouse, the keys, the text and the size.

- The interface: [`lilyframe_embed.h`](../native/lilyframe-embed/include/lilyframe_embed.h), C functions and plain structures.
  It is the reference: every rule is written there once.
- The library: [`native/lilyframe-embed`](../native/lilyframe-embed), Rust, over the engine's own host crate. No .NET, no
  window, no graphics interface needed.
- The adapters: [`bindings/`](../bindings), one folder each, with a README and examples, all over the pages of
  [`bindings/examples`](../bindings/examples).

`bash bindings/build.sh` builds the library and puts it in `bindings/lib/`. `bash bindings/web.sh` adds the folder `web`, which
shows pages of the web: on a Mac with Apple silicon, with FrogEngine's `Engine.dylib` (`$FROG_ENGINE`, else FrogEngine-CPP's own
build).

## A page bound to a program

A page is written in Froglet with a MOSS style, or in HTML, CSS and JavaScript. Both open with the same call and are bound the
same way:

| | In a Froglet page | In an HTML page | In the program (Python; C) |
|---|---|---|---|
| A value the program gives and reads | `store { health: Int = 100 }` | `lilyframe.values.health`, `data-value="health"` | `page.set("health", 73)`, `page.get("health")`; `lfe_view_set_int`, `lfe_view_get` |
| The page changed it | `setHealth(80)` | `lilyframe.values.health = 80` | `page.on_change("health", f)`; `LFE_EVENT_VALUE` |
| The program calls the page | `export fun heal(amount: Int): Int` | `lilyframe.provide({ heal })` | `page.call("heal", 10)`; `lfe_view_call`, `lfe_view_result` |
| The page calls the program | `extern "app" fun use(item: String);` | `lilyframe.app.use(item)`, `data-call="use"` | `page.define("use", f)`; `lfe_view_define` |
| A colour, a size | `tokens { color.accent: #e5484d }` | `:root { --accent: #2f6fde }` | `page.set_style("color.accent", "#2f9e44")`; `lfe_view_style` |

**How a click reaches a library.** The page never sees the library; the program stands between them:

```text
the window gives the click to the program ─ page.pointer(DOWN, x, y)
  the page finds what is under it        ─ onClick={fun(e: Event): Void { use(item.name); }}
    `use` is the program's               ─ page.define("use", lambda item: inventory.use(item))
      the program calls its library      ─ inventory.use("Sword")
        and gives the page what changed  ─ page.set("items", inventory.items)
```

The function of the program's can answer: `extern "app" fun price(item: String): Int;`. (An HTML page that writes
`await lilyframe.app.price(item)` lets it answer later.) In a toolkit or an engine the adapter gives the clicks itself. A mistake
is said where it is: `page.set("helth", 1)` is "the page has no value helth: health?", and a wrong type is refused before
anything runs.

**Froglet without a page.** `lilyframe.Script.open("rules.flet")` loads a module as a program would load a Lua script: its
functions are called, its `store` values read and set, and it calls the program's functions. No picture, no view.

**By the names it has.** `frog embed --types python,csharp,cpp,rust hud.fletx` writes the page as a type of the language's: `page.set("health",
73)` becomes `page.health = 73`, an enum of the page's an enum of the program's, and a wrong name or a wrong type an error of your
compiler's. [`bindings/typed`](../bindings/typed) is one program in the four languages. A page in HTML says no types, and has none of this.

**Edit and see.** With `watch=True` (`LFE_VIEW_WATCH`), a `.fletx`, a `.moss`, a `.flet` or an HTML page that is saved is there
again in the running program, the values of its `store` and the styles the program gave kept (the state of its components and the
scroll are not). A build that fails leaves the page there and says why, with the file, the line and the column.
A call that never ends is ended after 100,000,000 turns of its loops (6 to 13 s here), one that would hold more than 512 MB at once,
with the file and the line; the next call is answered. (`$FLETVM_STEPS` and `$FLETVM_MEMORY` set other bounds, 0 none. Pages built
with `--release` are native code and have none.)
A page is bytecode while it is written, which `libfletvm_dom` runs: beside the library, beside frog, or named by `$LILYFRAME_FLETVM`. The
public frog does not hold that file yet. With such a frog the library asks for native code instead, which needs clang: some seconds at
each save, ten or so the first time, said once on the console. Native code has none of the limits above: a loop without an end holds the
program. Where a page built as bytecode finds neither the file nor a frog, it does not come, and the call that waits, the event and the
console say why.

**What ships.** `frog embed --release ui/hud.fletx` builds a page ahead (a folder's name does when it holds one `.fletx` alone). The
shipped program holds the page's folder, `lilyframe_embed`, `lilyframe_jsbridge` when a page has JavaScript or it opens an address,
and the folder `web` in the second case: no compiler. A program without Froglet needs none of this.

## Languages, toolkits and engines

| Language or engine | State | How | Limits |
|---|---|---|---|
| C, C++ | Run on macOS | the header, and [`lilyframe.hpp`](../bindings/c) for a bound page; [below](#in-your-own-engine) | |
| An engine of one's own | Run on macOS, in Metal and in OpenGL | [`bindings/engine`](../bindings/engine): a page over a 3D scene | D3D and Vulkan: pixels, not tried |
| Python | Run on macOS | [`bindings/python`](../bindings/python), and a tkinter widget | |
| Rust | Run on macOS | [`bindings/rust`](../bindings/rust): a safe crate, no dependency | |
| C# | Run on macOS | [`bindings/csharp`](../bindings/csharp): two source files, .NET Standard 2.0 and later | |
| Avalonia 11.2 | Run on macOS | [`bindings/avalonia`](../bindings/avalonia): a control, bound to a view model | The whole control is drawn again at each picture |
| Godot 4.8 | Run on macOS, .NET edition | [`bindings/godot`](../bindings/godot): a node, for C# and GDScript | Not the edition without .NET; no exported game tried |
| Unity 2021.3 and later | **Not run in Unity**: compiled against a player's assemblies, its logic run on stand-ins (`bash bindings/unity/check.sh`) | [`bindings/unity`](../bindings/unity): a package, for a Canvas or a mesh | |
| Unreal Engine 5.3 and later | **Not run in Unreal**, nor compiled by it: its logic run on [stand-in headers](../bindings/unreal/check/stand-ins) (`bash bindings/unreal/check.sh`) | [`bindings/unreal`](../bindings/unreal): a plugin, for the viewport, UMG and a screen in the world | |
| Java | Run on macOS | [`bindings/java`](../bindings/java), and a Swing component | |
| Node, Deno | Run on macOS | [`bindings/node`](../bindings/node) | Node's own FFI is still an option to turn on |
| Swift | Run on macOS | [`bindings/swift`](../bindings/swift): SwiftUI and AppKit | |
| Froglet | Run on macOS | [`bindings/froglet`](../bindings/froglet): the package `lilyframe.embed` | No callback: the program calls `update` |

Each opens [a page of the web](#a-page-of-the-web) by the call that opens a page of the program's own, and
[binds a site](#a-site-bound-to-the-application) with one more: `allow`, in the words of each language.

**Windows and Linux: nothing was compiled nor run there yet**, the library included. `bash bindings/run.sh` lists the examples and
starts one. In each folder, "What was run" and "Limits" say the rest.

## What the library does

| | |
|---|---|
| Pictures | Pixels in memory (BGRA or RGBA, premultiplied), always, with the rectangles that changed. macOS: an `IOSurface` or a Metal texture of the engine's own device, without a copy. The engine's own OpenGL, Metal or D3D11 texture, filled. `lfe_machine_info` says which this machine has. |
| Page | A folder, a file, or HTML given as text. Navigation inside the folder. CSS pixels at any scale from 0.25 to 8. Light and dark. |
| Input | Pointer, wheel and trackpad, keys, typed text, an input method's text being composed. The page tells its cursor, its caret's place, what was copied, which address the user asked to open. |
| Messages | JSON both ways: `lilyframe.postMessage` and `lilyframe.onmessage` in the page, `LFE_EVENT_MESSAGE` and `lfe_view_post` in the application. |
| Threads | The application runs the page (`lfe_view_update`), or a thread of the library's does (`LFE_VIEW_THREADED`). |
| Scripts | JavaScript, with `liblilyframe_jsbridge` beside the library (`LILYFRAME_LOG=1` in the environment: which file it is, on the standard error). Without it a page is shown, its scripts do not run. A page's logic may be Froglet instead ([below](#a-page-whose-logic-is-froglet)). |

### What a page may do

A page is not trusted. It reads its own folder and nothing above it; no link in the folder leads out. The network, writing
the clipboard, and storage kept on disk are each closed until the application grants them. The library never reads the
system's clipboard: the application gives the text when the user asks to paste. A script that never returns is stopped
after 1.5 s; a page that floods its application with messages or console lines loses the oldest. A fault inside the library
ends that view alone (`LFE_EVENT_DEAD`).

## A page of the web

The call that opens a page of the application's own opens an address too, and an own page and an address may follow each other in
one view:

```python
page = lilyframe.Page.open("https://example.com", 900, 600)   # C: lfe_view_open(view, "https://example.com")
```

The picture, the mouse, the keys, the size and the threads are as for any page: an application that shows an own page shows a site
without another line, but for one: `LFE_EVENT_ADDRESS` says whose page is in the picture, and that is to be shown to the user. Its
text is empty once a page of the application's own took the site's place.
[`bindings/python/examples/site.py`](../bindings/python/examples/site.py) is a window with an address bar.

**How.** The page runs in a process of its own, `froglight`, LilyFrame's browser program, one for each view; the application starts
it, ends it, and gets its finished pictures in shared memory. The folder `web` beside the library holds it (26 MB), or the one
`lfe_library_options.page_host` names; `lfe_machine.web` says whether this machine shows pages of the web, and `lfe_view_open`
says what is missing (`LFE_UNSUPPORTED`). The last picture stays until the first one of the page that was asked for. When the
process ends by itself, or is killed, the last picture stays, `LFE_EVENT_LOAD_FAILED` says so, and the view opens another page.

**A wall, both ways.** The process of the page has no network, no cookies and none of the user's files: macOS keeps it from
all that (its sandbox). It asks the library, which decides by the origin the library itself fetched, never by what the page says of
itself.

| | For a page of the web |
|---|---|
| The application's functions, values, messages and styles | None reaches it, and none of its own reach the application: one console line says so. A site that `lfe_view_allow` names has what is named with it ([below](#a-site-bound-to-the-application)) |
| The user's files, the clipboard | None. The application gives the text of a paste; a copy is told (`LFE_EVENT_CLIPBOARD`) within a second of a key or a click |
| This machine and the local network | Refused, by name and by the address reached, unless the application itself opened that very origin (`http://localhost:5173`) |
| `http` asked for by an `https` page | Refused, and so is what a server does not share with other origins (CORS) |
| A bad certificate | The page is not shown, and there is no way around it |
| Cookies and storage | In memory, for this view alone, gone with it; never the user's browser's |
| New windows, a file to keep | Not opened: after a click of the user's, `LFE_EVENT_OPEN` tells the address. (A `mailto:` link does nothing yet) |
| A page that goes from page to page before anyone sees it | Stopped after ten |
| Too much (memory of answers, messages, storage, processes) | Each has a limit; past some, the process is ended and `LFE_EVENT_LOAD_FAILED` says which |

`LFE_VIEW_NO_SCRIPTS` and `LFE_GRANT_NATIVE_LOGIC` do not go with an address: `lfe_view_open` refuses. The other grants change
nothing for a site.

**Limits.**

- macOS on Apple's processors only. Elsewhere `LFE_UNSUPPORTED`.
- It is LilyFrame's engine, not Chrome's: a site may look or work otherwise than in a browser. A site whose own script fails in
  `froglight` fails here (the search of DuckDuckGo did).
- Requests say `LilyFrame/1.0` in the browser's name and the languages of the user's system: a server sees both, and some refuse a
  browser they do not know. The application cannot change either yet.
- What goes wrong in the engine and is put right by the library, by a script before the page's (`src/js/mend.js`; the same in the
  application's own pages): a click on a link that a text of several lines goes on after, or on a picture a text flows around, went
  to the paragraph; Tab did not leave a text field. Not put right: `:hover` on such a link, and a click there in an iframe of a
  site, or in a text of more than 20,000 letters. A script of the page sees these clicks with `isTrusted` false. In an own page
  whose logic is Froglet, or in a view with `LFE_VIEW_NO_SCRIPTS`, no script runs, and those links are dead: put them last in
  their text, or in a block of their own (`display: inline-block` does not help).
- No automatic hyphens on a site (`froglight` draws a dash at each place a word could be cut, over the letters), and where a site
  writes such places itself (`&shy;`), the dashes are seen. Arabic vowel signs stand beside their letter.
- The engine writes the fonts it makes of a variable one in the page's temporary folder: 256 MB at most, then the page is ended and
  `LFE_EVENT_LOAD_FAILED` says so. A page that moves a weight for half a minute gets there.
- A script of a site that never ends is cut after 30 seconds. Until then the page does not answer, and nothing says so.
- `<meta http-equiv=refresh>` is followed; the `Refresh` header is not.
- A server that sends the headers of an answer without end is given up after about four seconds. macOS holds all that the
  application asks of the network meanwhile (`NSURLSession`), not this view alone, and keeps those headers in the application's memory.
- An application that holds a picture until it has the next (`lfe_view_acquire`) keeps one picture more in memory for each size in use.
- The pictures the pages keep (images, gradients, shadows, glyphs) have an end together: an eighth of the machine's memory, between 256 MB and 1 GB,
  a sixteenth on a phone. Past it each page gives back what it does not show; what it shows always stays. `LILYFRAME_MEMORY_BUDGET_MB`, read once in the process,
  sets another (0: none).
- No WebSocket, download, file field, `confirm` or `prompt` (the answer is no), camera, place, notification or full screen.
- Back, forward, again and stop are the application's buttons (`page.go(Go.BACK)`, `lfe_view_go`); the value of `LFE_EVENT_ADDRESS`
  says which have a use. Pressed three times at once, back is three pages back. The view keeps the last 64 addresses, not the
  pages: each is fetched again, scrolled to its top, and what a form was answered without the form.
- The engine heeds neither Content-Security-Policy nor `integrity`: what a site forbids to scripts put into it is not forbidden here.
- A page pushed past its end by the wheel comes back by itself, as in a browser: pictures follow one another for a third of a second.
- An application that is killed leaves nothing running; its small folder in the temporary folder goes at the next start.

### A site bound to the application

Opening an address binds nothing. The application names a site, and what it gives it; from then on the pages of that site have the
`lilyframe` object of an own page, for those names alone:

```python
page = lilyframe.Page(1280, 800)
page.allow("https://docs.example.com", values=["theme"], open_sample=lambda name: editor.open(SAMPLES[name]))
page.show("https://docs.example.com/start")
page.set("theme", "dark")
title = page.run("document.title")        # a script of the application's; it needs no allow
page.disallow("https://docs.example.com") # all is taken back
```

```c
lfe_view_define(view, "open_sample", open_sample, editor);
lfe_view_allow(view, "https://docs.example.com", "open_sample", "theme");
lfe_view_open(view, "https://docs.example.com/start");
```

```js
// In the site. In a browser, and where nothing is given, there is no `lilyframe`, and this does nothing.
button.onclick = () => globalThis.lilyframe?.app.open_sample('Ball');
globalThis.lilyframe?.watch('theme', (theme) => { document.body.className = theme; });
globalThis.lilyframe?.provide({ search: (words) => find(words) });     // for page.call("search", "ball")
```

[`bindings/site/shop.html`](../bindings/site/shop.html) is a small shop whose purse and prices are the program's;
`bash bindings/run.sh python bound` shows it in a window ([its 52 lines](../bindings/python/examples/bound.py)), and so for the other
languages.

**Allow a site before you open it.** Its scripts look for `lilyframe` as they start: a page that was there already gets it too late
for them.

**Who has it.** A site is an origin: `https`, a name, a port; `http` for `localhost`, `127.0.0.1` and `[::1]` only.
`https://*.example.com` is every site under that one, not that one. The library compares it with the address it fetched the page
from, after its redirects, for each page anew: a link to another site leads to a page that has nothing, a link back to one that has
it again. Never bound, whatever its address: a frame inside the page, a document that is no HTML, one its server shuts in a sandbox
(`Content-Security-Policy: sandbox`, unless it leaves it both its scripts and its origin), one that came by `http` from another
machine at any step.

**What to be careful of.**

- Any script the site loads speaks for it, those of others it takes in (counters, advertisements) too. Give it small functions, one
  thing each, and check what they are given as any text of the web's: a sample's name that is looked up, not a path that is opened.
- What it sends, answers or writes in a value is as true as the site wants. A value it writes is told, and read by `page.get`, while
  its page is there; it never takes the place of the application's own, which the site's next page is given. What counts (a price, a
  balance) stays in a variable of the application's. (Opening an address or a page forgets the values: set them after it.)
- Any site the user comes to can lead the view to one that is allowed, by an address of its choice, as in a browser: what an address
  of yours does by itself, it does for them.
- `https://*.example.com` gives it to whoever can have a name there. The library knows no list of the endings that are everyone's:
  `https://*.co.uk` is taken as it is written.
- When a function of the application's fails, a page of its own is told why. A site is told only "price failed": why may name a file or
  a person, and comes to the application as a console line (`LFE_EVENT_CONSOLE`, value 2).
- A script given to `lfe_view_run` can be read by the page it runs in: nothing secret in it. Name the site it is for: in a page of
  another it is not run.
- What the application says goes to the page whose address it knows: the last `LFE_EVENT_ADDRESS` it took, or the one it just opened.
  When the user has gone elsewhere since, a call fails ("the page was replaced") and a message is dropped, with a console line. An
  answer goes to the page that asked, or nowhere.
- When the page just asked for does not come, `LFE_EVENT_LOAD_FAILED` says so, and then the address of the one still there if the
  application had not taken it. That page goes on: it has the values set meanwhile, and what is said from then on; what was called
  or posted for the one that did not come is lost, and so is what the page there posted meanwhile. (An own page that stays loses
  nothing: what was said to it meanwhile is for it, and what it says meanwhile comes after that event.) Of several pages asked for in
  a row, only the last one is told of, and the one that stays when that one does not come.

**When it ends.** Once `lfe_view_allow` returns, what it takes back is over: no function of it runs or is called, and its events
that nobody took are gone. The same goes for all of a site once another page is asked for, also when its process ended before. So
these two, and `lfe_view_define`, wait for the end of a function that runs on another thread: hold no lock it wants while you call
them. From inside a function that another page calls, or a `wake`, nothing can be waited for: `lfe_view_allow` and
`lfe_view_define` say `LFE_BUSY`, and what the function uses stays until another try says `LFE_OK`.

**What differs from an own page.** `data-call` and `data-value` are not read, and the page's global functions are not called: only
what it gives to `lilyframe.provide`. The console names each value the application sets and does not give.

**How much.** 256 sites, 1024 names each. Of what a page says, 1024 messages or 8 MB wait at most: then its `postMessage` throws, and
its calls fail. They are read on a thread of the library's: a turn of the application's takes 256 that are read, or 10 ms of them,
and leaves the rest for the next. 1024 of its calls wait for an answer, and one whose event finds no room fails. Its values have
8 MB together. What it nests past 128 levels is not taken: a call fails, a message or a value is a console line.
A page that does not take what it is sent holds nobody: while 1024 answers wait for it, or 8 MB of them, it is not heard; past 4096
words of the application's to it, more are `LFE_TOO_MANY`; another page, a step, a size and input go through all the same.

### What was measured and run

**Figures.** On 2026-12-24, on a Mac (Apple silicon, 16 GB, macOS 27) that other work kept very busy: read them as upper bounds. A
page of 900 bytes (a health bar and two items, a script that changes the bar at a click) served on 127.0.0.1, 300 by 260, scale 2,
in a view the application runs. "First picture" goes from `lfe_view_create` to the pixels in the application's memory; "a change",
from a click to the new pixels, the median of 100; the memory is what the system counts as each process's own, one second after.

| | First picture | A change | The application | `froglight` |
|---|---|---|---|---|
| As a page of the web, at a load of 52 to 80 (9 views) | 0.7 to 2.1 s | 3.7 to 5.8 ms | 8.5 to 11.3 MB | 15 to 28 MB |
| The same at a load of 100 to 160 (15 views) | 1.0 to 3.6 s | 4.7 to 7.8 ms | 8.4 to 11.2 MB | 13 to 27 MB |
| The same file as a page of the application's own, at a load of 52 to 80 (9 views) | 0.24 to 0.31 s, then 0.03 s | 0.8 to 1.2 ms | 27 to 32 MB | |

A site bound to the application (a page of 40 bytes, from Python, at a load of 71 to 95, 10 views): a call of its function there and
back takes 7.6 to 7.8 ms (medians of 100, one after the other), one of the application's by the site 7.1 to 8.0 ms. At a load of 57 to
94 it was loaded after 0.9 to 1.3 s, the same page not bound after 0.9 to 1.4 s (5 views each). A message of 6.4 MB, 800,000 small
objects, takes less than 1 ms of the turn that hears it: it is read on another thread.

Each document is a new process: that is most of its first picture. The process alone, started twice when this Mac was quieter (a load
of 4), had its first picture after 0.6 s. A page that moves gets 60 pictures a second. An application that opens no address starts
nothing, and pays nothing: the bag in Froglet of the table below holds 9.4 to 9.8 MB, 9.4 to 9.7 before (12 runs each), and
a change takes as long.

**What was run.** `native/lilyframe-embed/tests/web.c`, 31 parts, 14,112 checks, none failed (some count what comes
while they wait: the number changes): two small servers on 127.0.0.1, which are two origins, no window.
Eleven parts are on what a site has of the application. A page and a site that change size 400 times held 40 and 60 MB after, 29 and
30 once closed (816 and 879 before pictures had their memory from the system itself). `froglight` was the one built from this tree;
the table above was taken with an earlier build of it.

Six sites of the internet were opened through the library on 2026-12-24, at 1000 by 700, scale 2, with another browser's name than the
library's own and nobody signed in: example.com, Wikipedia (two articles), MDN, docs.python.org, BBC News and DuckDuckGo. Their first
picture came after 0.8 to 2.9 s; what was wrong with them is in the limits above, or is mended since.
**Not run:** a site with the browser's name the library gives; a proxy; the windows of the examples; Intel Macs; a Mac without Homebrew.

## In your own engine

Nothing is assumed of the engine. The calls, in order:

1. `lfe_abi_version`: the library is the header's.
2. `lfe_view_create`: a size in CSS pixels, a scale, `LFE_VIEW_TRANSPARENT` for a page over a scene.
3. `lfe_view_open`: a page's path, or an address. (`lfe_view_load_folder`, `_file`, `_html`: a page of HTML that is not bound by
   names.)
4. `lfe_view_pointer`, `_wheel`, `_key`, `_text`: the input, when it is the page's. `lfe_view_alpha_at` says whether the page
   has something under the pointer: where it answers 0, the click is the scene's.
5. `lfe_view_update`: the page's turn, once a frame, always from the same thread. It costs microseconds when nothing changed.
6. `lfe_view_poll`, until `LFE_NOTHING`: the messages, the cursor, the text copied.
7. `lfe_view_post`: a message for the page.
8. The picture, one of three ways (next table).
9. Draw a rectangle with it: result = page + scene × (1 − page's alpha), on the stored values.
10. `lfe_view_resize` when the size or the scale changes, `lfe_view_destroy` at the end.

| The picture | Call | Who waits for what |
|---|---|---|
| In the engine's memory: any engine, any graphics interface | `lfe_view_copy_pixels`, then upload `frame.dirty` | Nobody: the memory is the engine's. A mapped upload buffer of D3D12 or Vulkan is such memory. |
| In a texture the engine made: OpenGL, D3D11, Metal | `lfe_view_fill` | OpenGL, D3D11: the writes are commands of the engine's context; what is drawn after sees them. Metal: the engine makes sure no command buffer still reads the texture (one texture for each frame in flight). |
| Shared, without a copy: macOS | `lfe_view_acquire`, then `lfe_view_release` | Nobody: the picture is whole when it is given and does not change until its release. Release it once the graphics card has finished reading (the command buffer's completion handler). |

Pixels work everywhere; start there. A texture of 8 bits a channel **without** the sRGB flag gives the colours of a browser.

The complete program below runs as it is, without a window; the tests compile and run it from this page.

```c
/* own_engine.c <site> [picture.ppm]: a page over a scene, in an engine that draws in its own memory. No window, no
 * graphics interface: `scene`, `input`, `blend` and `show` are the engine's. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "lilyframe_embed.h"

enum { WIDTH = 480, HEIGHT = 400, FRAMES = 120 };
static uint8_t screen[HEIGHT][WIDTH][4], page[HEIGHT][WIDTH][4]; /* B, G, R, A */

static void must(uint32_t status) {
    char why[512];
    if (status == LFE_OK || status == LFE_NOTHING) return;
    lfe_last_error(why, sizeof why, NULL);
    fprintf(stderr, "lilyframe: %s\n", why);
    exit(1);
}

/* The engine's own picture: something that moves. */
static void scene(int frame) {
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++) {
            uint8_t *p = screen[y][x];
            p[0] = (uint8_t)(x + frame), p[1] = (uint8_t)(y / 2), p[2] = 40, p[3] = 255;
        }
}

/* The engine's input. The pointer is the page's where the page has something, the scene's elsewhere. */
static void input(lfe_view view, int frame) {
    float x = 100, y = 130;
    uint32_t alpha = 0;
    if (frame != 60) return;
    must(lfe_view_alpha_at(view, x, y, &alpha));
    if (alpha == 0) { must(lfe_view_pointer(view, LFE_POINTER_LEAVE, x, y, 0, 0)); return; }
    must(lfe_view_pointer(view, LFE_POINTER_MOVE, x, y, LFE_BUTTON_LEFT, 0));
    must(lfe_view_pointer(view, LFE_POINTER_DOWN, x, y, LFE_BUTTON_LEFT, 0));
    must(lfe_view_pointer(view, LFE_POINTER_UP, x, y, LFE_BUTTON_LEFT, 0));
}

/* The page over the scene: its colours are multiplied by its alpha already. */
static void blend(void) {
    for (int y = 0; y < HEIGHT; y++)
        for (int x = 0; x < WIDTH; x++)
            for (int c = 0; c < 3; c++)
                screen[y][x][c] = (uint8_t)(page[y][x][c] + screen[y][x][c] * (255 - page[y][x][3]) / 255);
}

static void show(const char *path) {
    FILE *file = fopen(path, "wb");
    if (!file) return;
    fprintf(file, "P6 %d %d 255\n", WIDTH, HEIGHT);
    for (int i = 0; i < WIDTH * HEIGHT; i++) {
        const uint8_t *p = &screen[0][0][0] + i * 4;
        fputc(p[2], file), fputc(p[1], file), fputc(p[0], file);
    }
    fclose(file);
}

int main(int argc, char **argv) {
    if (argc < 2 || lfe_abi_version() != LFE_ABI_VERSION) return 2;       /* 1. the library is the header's */

    lfe_view_options options = { .size = sizeof options };                        /* 2. a view, transparent */
    options.flags = LFE_VIEW_TRANSPARENT;
    options.width = WIDTH, options.height = HEIGHT, options.scale = 1;
    options.format = LFE_FORMAT_BGRA;
    lfe_view view;
    must(lfe_view_create(LFE_ABI_VERSION, &options, &view));
    must(lfe_view_load_folder(view, argv[1], "index.html"));              /* 3. its page: this folder and nothing above */
    must(lfe_view_focus(view, 1));

    lfe_frame picture = { .size = sizeof picture };
    for (int frame = 0; frame < FRAMES; frame++) {
        scene(frame);
        input(view, frame);                                               /* 4. the mouse, the keys, the text */
        must(lfe_view_update(view, NULL));                                /* 5. the page's turn, on this thread */

        lfe_event event = { .size = sizeof event };                               /* 6. what the page says */
        char text[4096];
        uint32_t status;
        while ((status = lfe_view_poll(view, &event, text, sizeof text)) == LFE_OK) {
            if (event.kind == LFE_EVENT_MESSAGE) printf("message: %s\n", text);
            if (event.kind == LFE_EVENT_CURSOR) printf("cursor: %s\n", text);
            if (event.kind == LFE_EVENT_LOAD_FAILED) printf("not loaded: %s\n", text);
        }
        must(status);
        if (frame == 30) must(lfe_view_post(view, "{\"host\":\"my engine\"}", 20)); /* 7. what the engine says */

        picture.since = picture.number;                                   /* 8. its picture: only what changed is written */
        status = lfe_view_copy_pixels(view, &picture, page[0][0], sizeof page);
        must(status);
        if (status == LFE_OK)
            for (uint32_t i = 0; i < picture.dirty_count; i++) {
                lfe_rect r = picture.dirty[i];                            /* (glTexSubImage2D, UpdateSubresource... of r) */
                printf("frame %d: %ux%u at %u,%u\n", frame, r.width, r.height, r.x, r.y);
            }
        blend();                                                          /* 9. the page over the scene */
    }
    show(argc > 2 ? argv[2] : "own_engine.ppm");
    must(lfe_view_destroy(view));                                         /* 10. on the thread that updated it */
    return 0;
}
```

```bash
cc -std=c11 -I native/lilyframe-embed/include own_engine.c -L bindings/lib -llilyframe_embed -Wl,-rpath,"$PWD/bindings/lib" -o own_engine
```

[`bindings/engine`](../bindings/engine) has the same loop with a window, a 3D scene and a graphics interface.

### Threads and frames

- A page that the application runs lives on the thread of its first `lfe_view_update`: another thread gets
  `LFE_WRONG_THREAD`. Every other function takes any thread and returns at once; those that take a function back wait for its end.
- A game whose frame must never wait takes `LFE_VIEW_THREADED`: the page runs at its own pace, and the last whole picture is
  given.
- `wake` tells that something is there. Set a flag or post to your loop from it, nothing more: an update, a wait or a destroy
  from inside it is `LFE_BUSY`.
- `lfe_view_wait` is for tests and captures, not for a loop.

### A page whose logic is Froglet

```html
<script type="application/froglet" src="logic.flet"></script>
```

`frog build --lib logic.flet -o .lily/froglet`, in the page's folder, builds the native library the page runs. It needs no
JavaScript and no Froglet on the user's machine. Any application shows such a page once it gives the view
`LFE_GRANT_NATIVE_LOGIC`; without the grant the page is shown and its logic does not run (a console event says so). It is
**native code with the application's own powers**: for pages the application ships, never for a page it did not write. What
the page sends is `{"channel": …, "payload": …}`, and the same shape posted reaches its `onMessage`. One view at a time in a
process runs a given page's library. [`bindings/froglet/page`](../bindings/froglet/page) is one.

**Why the library itself is not in Froglet.** It was tried, with frog 0.1.2 (Apple silicon, 2026-12-23). A Froglet library
is called from C at 6 ns a call and needs no .NET, but:

- it cannot have this interface: a Froglet library takes no structure by pointer, no function pointer, and wants its
  runtime as each function's first argument: a layer of C or Rust stays in front;
- one runtime a library, one call at a time: four threads calling at once crashed three times out of three, so every
  function would wait for the page's turn, where the header promises that it returns at once;
- pixels: blending 1600 × 1200 takes 8.8 ms against 1.33 ms in C (6.6 times as long); no raw memory is written, so a
  picture is copied once more.

What could be Froglet is the part that decides (checks of options, the queue of events, the names of keys): it was built
and it works, at the price of a lock, 645 KB of runtime source in the repository and a second language to debug. The core
stays in Rust, as the engine it drives.

## Tests and measures

`cargo test --release` in `native/lilyframe-embed` runs the tests of the drawing, of the glyphs and of what a page of the web may do, then three C programs: `tests/interface.c`,
which uses the interface and misuses it, `tests/web.c` where `bindings/web.sh` was run ([above](#what-was-measured-and-run)), and
the listing above. On 2026-12-24, on the Mac named below: 201 tests, and some 3,600 checks of the C interface with the release library,
none failed.

The measures below are of 2026-12-23, on a Mac (Apple silicon, 16 GB, macOS 27) that other work kept partly busy (a load of 12 to
17). The memory is what the system counts as the process's own: what it wrote, compressed and swapped pages included.

### What a small interface costs, and the usual ways beside it

A health bar and a bag of two things, written once as a page of Froglet and MOSS and again the usual way of a few toolkits, at 300
by 260 and scale 2. `bash bindings/measures/run.sh` runs them one after the other; [`bindings/measures`](../bindings/measures) has
the sources. "A change" gives the health another value and ends with the finished picture in memory: the median of 300, in three
runs. The first run after a build is not kept.

| | Open | A change, all drawn again | Memory | Characters written |
|---|---|---|---|---|
| LilyFrame, Froglet and MOSS built ahead (what ships) | 46 to 52 ms | 0.52 to 0.55 ms | 12 MB | 2,003 |
| LilyFrame, HTML, CSS and JavaScript | 208 to 231 ms | 0.52 to 0.54 ms | 32 MB | 2,097 |
| SwiftUI | 79 to 84 ms | 1.30 to 1.36 ms | 15 MB | 1,576 |
| Avalonia 11.2.8 (.NET 10) | 389 to 553 ms | 0.38 to 0.59 ms | 62 to 63 MB | 3,387 |
| Swing (Java 25, its start included) | 338 to 439 ms | 0.66 to 0.91 ms | 73 to 74 MB | 3,237 |

LilyFrame draws again only what changed, and says where. The number and the bar alone, 544 by 64 pixels, take 0.12 ms with
Froglet built ahead, 0.15 to 0.24 ms with JavaScript, and 0.41 to 0.44 ms in development, where Froglet's bytecode is interpreted
and the whole page function runs again (taken on 2026-12-24 at a load of 47; 3.6 to 3.9 ms in the same minutes with the library of the day before,
which let Froglet's collector look at every value after each call: it now waits until enough of them may be cycles). A turn when nothing changes takes less than a microsecond.

What these figures do not say:

- All of it is drawn by the processor, in memory. In a real window SwiftUI and Avalonia draw with the graphics card, and Avalonia
  and Swing too draw only what changed: their own applications would not pay the times above.
- Froglet is not shorter to write here than HTML, and SwiftUI is a quarter shorter than both. The characters leave out comments,
  spaces and line breaks; types and the text's names are in them.
- The memory of LilyFrame and of SwiftUI was taken again that evening, side by side, four runs each: 12.2 to 12.4 MB and 14.6 to
  14.7. The times are the earlier ones: the Mac was busier then (a load of 25 to 40), and both were slower.
- LilyFrame held 25 MB that morning. Three things were in it for nothing: all of the system's font (`SFNS.ttf`, 7.9 MB), read for
  a few kilobytes; a copy of that font's kerning tables, 2.4 MB, now read from the file; and a second copy of the picture, 1.2 MB
  here and 33 MB for a screen of 3840 by 2160. A page the application runs now draws in the picture it gives. One with
  `LFE_VIEW_THREADED`, in `LFE_FORMAT_RGBA`, or read on another thread than the one that updates it, still draws apart. The first
  program to draw a weight of the system's font reads the file whole, once: what it makes of it is kept on the disk.
- JavaScript costs about 20 MB: a page in HTML with scripts takes twice SwiftUI's memory.
- One interface, one Mac. Unity, Godot and Unreal are not installed here: nothing is claimed of their own interfaces.

### A Mac application can take less memory still

Most of what a page holds at rest is not in use: macOS keeps memory in blocks for each processor core, with holes between them. Two
settings, read by the system before the program starts, change that. They hold for the whole application, so only the application
can choose them; a library cannot. In its `Info.plist`:

```xml
<key>LSEnvironment</key>
<dict>
    <key>MallocMaxMagazines</key><string>1</string>
    <key>MallocSpaceEfficient</key><string>1</string>
</dict>
```

| At rest, 300 by 260, scale 1: memory written | As usual | With the two settings | In use |
|---|---|---|---|
| The health bar and bag, in Froglet, built ahead | 9.2 MB | 6.8 MB | 2.7 MB |
| In HTML, without scripts | 7.9 MB | 5.6 MB | 2.1 MB |
| In HTML, with scripts | 28.4 MB | 12.7 MB | 9.0 MB |

macOS 27.0, 23 December 2026, three runs each, 0.2 MB apart at most; "in use" is what the program had asked of `malloc` and not given
back. A change took as long either way: 0.16 ms in Froglet (five runs each), 0.19 to 0.25 ms in HTML (three runs each). What to know:

- "Written" is the pages dirty and swapped, by `vmmap -summary`. The usual figure, the process footprint, reads too low with these
  settings (5.1 MB for the page with scripts, which has 9.0 MB in use): do not compare it.
- `LSEnvironment` is read when the application is opened as one (Finder, `open`): it was tried so, with a small application. Started
  from a terminal, a program takes the settings from its environment instead.
- Apple does not document them (`man malloc` has neither): they are in the sources it publishes of its `malloc`, and a later macOS may
  ignore them. The page then takes its usual memory, nothing else.
- One block of memory serves all processor cores: an application whose threads all ask for memory at once may be slower. Measure it.
- SwiftUI gains as well: 14.8 to 12.6 MB for the interface of the table above, by its footprint.
- macOS only. Not tried on another version of it.

An allocator of the library's own was written and measured, and is not kept: 1.1 MB less at rest, for 1,000 lines of unsafe code in the
programs of others. The rest belongs to the system: a program that only draws a few letters with CoreText holds 4.8 MB.

### Small devices

A page needs no graphics card: the picture is drawn by the processor, behind one Rust module (`paint`). The figures are the Mac's
above; no board was tried, and no build for one exists.

| To ship | Size | Compressed (gzip) |
|---|---|---|
| `lilyframe_embed`, symbols removed | 14.0 MB | 6.5 MB |
| `lilyframe_jsbridge`, for pages with JavaScript | 4.8 MB | 1.9 MB |
| The Froglet page of the table above, built ahead | 0.65 MB | |

| At rest, 300 by 260, scale 1 (the process alone: 2.2 MB) | With scripts | Without (`LFE_VIEW_NO_SCRIPTS`) |
|---|---|---|
| A coloured box | 27 MB | 6.3 MB |
| A line of text | 28 MB | 8 MB |
| The health bar and bag, in HTML | 29 MB | 8.1 MB |
| The same in Froglet, built ahead | 9.5 MB | |

The JavaScript engine is about 20 MB of it. A build for such a device would also leave out the HTML and CSS compiler, the inspector
and WebGL: today `lilyframe_host` depends on `lilyframe_compiler`, so a page compiled beforehand cannot be opened alone. That
needs, in the host: a feature that takes the compiler out, and an entry that opens a compiled page.
