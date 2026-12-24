# LilyFrame in Swift

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, in a Mac application: a view in SwiftUI or
AppKit, or pictures for an application that draws by itself. A Swift package for macOS 13 and later.

```swift
import LilyFrameEmbed
import SwiftUI

struct Game: View {
    @ObservedObject var player: Player

    var body: some View {
        // Its .moss styles come with it; "menu.html" opens too.
        LilyFramePage(file: ui.appendingPathComponent("hud.fletx"), transparent: true) { hud in
            try hud.set("health", player.health)                                 // the `store` of the page
            try hud.set("items", player.bag)                                     // anything Encodable
        } bind: { hud in
            try hud.define("price") { (item: String) in prices[item] ?? 0 }      // `extern "app" fun price(item: String): Int`
            try hud.define("use") { (item: String) in await player.use(item) }
            hud.onChange(of: "health") { player.health = $0 }                    // when the page changes it
        }
    }
}
```

The first closure runs each time the data it reads changes; a value the page has already costs nothing. A wrong name or type is an
error at the call: `the page has no value helth: health?`. The page is [`../examples/hud.fletx`](../examples/hud.fletx) and
[`hud.moss`](../examples/hud.moss), 54 lines and 78; the whole program is [`Sources/Hud/Game.swift`](Sources/Hud/Game.swift).

Without a view, for a program that draws by itself:

```swift
let hud = try Page(file: file, options)
try hud.set("health", 73)
let now: Int = try hud.call("heal", 10)            // its `export fun heal(amount: Int): Int`; `try await` does not hold the thread
try hud.setStyle("color.accent", "#2f9e44")        // a MOSS token
try hud.update()                                   // its turn: your functions are called from here
try hud.refresh(&picture)                          // what changed is in picture.frame.dirty
```

- **Values** are `Codable`. The methods that say `json` take and give the text itself.
- **A function given to the page** takes any number of parameters and returns a value or nothing. The error it throws is thrown in
  the page where it called (a site hears only `open failed`; the event `.console` has the reason). With `await` in it, the page has
  its answer later.
- **Threads**: a view's page runs on a thread of the library's, and the functions given to it are called there: they are
  `@Sendable`, and `await` brings them to the main actor (`DispatchQueue.main.sync` does not: the main thread may be waiting for
  them, in `disallow` or `close`). Listeners and `onEvent` are called on the main thread.

**Froglet without a page**, for rules, tools and mods: `let rules = try Script(file: file)`, then `define`, `set`, `get` and `call`
as above ([`Sources/Rules/main.swift`](Sources/Rules/main.swift)).

**Edit and see**: with `watch: true` the page is loaded again when one of its files is saved, with the values it had. A mistake is
told on the standard error, which Xcode shows, with its file, line and column, and the page stays. A mistake found by `Page(file:)`
is its error. Froglet's compiler `frog` builds the pages, from the `PATH`, `$LILYFRAME_FROG` or `LilyFrame.setUp(frog: .at(url))`.

**An HTML page** is bound the same way: `lilyframe.values`, `lilyframe.provide({heal})` and `await lilyframe.app.price("Sword")`
in its scripts, or `data-value="health"` and `data-call="use"` without a script
([`Sources/Menu/Settings.swift`](Sources/Menu/Settings.swift)).

**Input and pixels**: `LilyFrameView` sees to the mouse, the trackpad, the keyboard, input methods, the cursor, the clipboard, the
size, the screen's scale and the dark appearance, and its layer shows the page's `IOSurface` without a copy. Without a view:
`pointer`, `wheel`, `key`, `insert` and `compose`, then `picture(newerThan:)` for a picture held without a copy
(`Surface.surface`, for Metal), or `refresh(_:)` for a copy in memory. `close()`, or letting the object go on any thread, ends the
page.

**A page of the web** opens with the same view, by its address:

```swift
@State var address = ""
LilyFramePage(file: URL(string: "https://example.com")!, address: $address)    // `address` says whose page it is: show it
```

In AppKit, `view.page.open(url)`, and `view.address`, which can be observed; without a view, `open`, `address` and the event
`.address`. Where no page of the web can be shown, the error says what is missing (`.unsupported`; in SwiftUI,
`.loadFailed` to `onEvent`): for now they are shown on Apple silicon only, and need the folder `web` beside the library.
[`Sources/Site/SiteApp.swift`](Sources/Site/SiteApp.swift) is a window with an address bar.

It runs in a process of its own and has nothing of the application's but what `allow` gives its site:

```swift
LilyFramePage(file: docs, address: $address, canGoBack: $canGoBack) { page in
    try page.set("theme", theme)                                                     // there: lilyframe.values.theme
} bind: { page in
    try page.define("open") { (sample: String) in try await editor.open(sample) }    // there: await lilyframe.app.open("Ball")
    try page.allow("https://docs.example.com", functions: ["open"], values: ["theme"])
}
// Later, with the page that `bind` was given:
try page.send("highlight", 12)                                                       // what the site gives to lilyframe.provide
let title: String = try await page.run("document.title", origin: "https://docs.example.com")    // a script, for that site alone
try page.go(.back)                                                                   // false: nowhere to go
try page.disallow("https://docs.example.com")                                        // all is taken back
```

Any script the site loads speaks for it: give it small functions, and check what they are given. A value it writes is as true as it
wants: what counts stays in the application ([`Sources/Bound/BoundApp.swift`](Sources/Bound/BoundApp.swift)). What the application
says goes to the page whose `.address` it was given last: one that calls `nextEvent` does it at each turn (a view sees to it).

A folder of plain pages is shown by `LilyFramePage(folder:page:)` or `LilyFrame.load`, and talks by messages
([`Sources/Example/ExampleApp.swift`](Sources/Example/ExampleApp.swift)).

## Run

```sh
swift run Hud       # Froglet over a game's scene, in a window
swift run Menu      # HTML
swift run Rules     # a Froglet script, in the terminal
swift run Example   # a plain page
swift run Site https://example.com    # a page of the web, under an address bar
swift run Bound     # a site bound to the application, after python3 ../site/serve.py
swift run Check     # the check, without a visible window: 0 or 1
```

`Hud`, `Menu`, `Example`, `Site` and `Bound` run without a window with `--check picture.png`: the example is used, its picture is
written, 0 or 1. Without a frog, `Check` says what it did not check.

## What a shipped application holds

- `liblilyframe_embed.dylib` and `liblilyframe_jsbridge.dylib` side by side (the second for pages with JavaScript), signed with
  the application. They are looked for in the file given to `LilyFrame.setUp(library:)`, then `$LILYFRAME_EMBED`, then the
  application's `Contents/Frameworks`, the program's folder, and, in a debug build only, `bindings/lib` of this repository, which
  `bash bindings/build.sh` fills.
- For pages of the web, the folder `web` of `bindings/lib`, whole, beside the first library or where
  `LilyFrame.setUp(pageHost:)` says.
- For Froglet, what `frog embed --release ui` makes beside the pages. No compiler: `LilyFrame.setUp(frog: .none)`.

The package reads the C header from `native/`: outside this repository, put `lilyframe_embed.h` in
`Sources/CLilyFrameEmbed/include`.

## What was run

On 2026-12-24, on a Mac (Apple silicon, macOS 27), with the library's release build and Froglet's compiler written in Froglet:
`Check` with Swift 6.4.2 in debug: 251 checks, none failed; 224 without a `frog`, 138 with a library that shows no page of the
web. The sites of these checks are on the machine itself: no page of the internet was opened. On 2026-12-23, before pages of the
web: in release and under the thread sanitizer as well, with a frog and without. The check gives `LilyFrameView` AppKit's own
events in a window that is never shown, and draws the view in a bitmap. `Rules` was run, and `Hud`, `Menu`, `Example`, `Site`
and `Bound` with `--check`, whose pictures were looked at; their windows were not opened. Not run: a page built with
`--release`.

## Limits

- `page["health"] = 73` is not there: a subscript cannot throw when it is set, and a wrong name must be told.
- An answer that comes later needs a page that waits for it: HTML's `await lilyframe.app.price()`. A Froglet
  `extern "app" fun price(item: String): Int` has its answer at once, or an error that says so.
- `call` without `await` holds its thread, ten seconds at most. Under a view, use `await`: a function of yours that needs the main
  actor would wait for it.
- Not run: a real keyboard, input method, trackpad or cursor, the menu of accents of a key held down, dictation, two screens
  of different scales, an Intel Mac, a signed application.
- The library does not say whether the page used a key, nor what a field holds. So a shortcut the page ignores is not passed on
  to the application, and an input method sees no text around the caret; the menu of accents takes one letter back by a
  Backspace.
- VoiceOver sees one view, not the page's own elements.
- `lfe_view_fill`, Metal textures made by the library, RGBA pictures and `lfe_machine_info` are not wrapped.
- The cursors macOS has no public one for ("wait", "help", "move") are the arrow; the diagonal and zoom ones need macOS 15.
