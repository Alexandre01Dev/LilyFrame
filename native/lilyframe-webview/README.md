# lilyframe-webview

LilyFrame's web view, native, for every host (FrogEngine's C# host through a thin P/Invoke layer, FrogLight in Rust or
C without .NET): the platform's web view off screen, its pictures decoded to straight RGBA for the host's texture, the
pointer and keys sent to it, its events polled, and the lazy life cycle that decides when it starts, sleeps and goes.
The C ABI is `include/lilyframe_webview.h` (`lfwv_*`, ABI 1).

**No third-party crate**: the standard library and FFI written by hand. WebView2's COM interfaces are called through
their vtables (`src/webview2_slots.rs`, the slots and interface ids generated from the SDK's `WebView2.h` by
`tools/webview2-slots.mjs`); `WebView2Loader.dll` (Microsoft's redistributable, beside the library in the package) is
loaded at the first view; Win32 is declared by hand; the screencast's PNG pictures are decoded by our own inflate and
PNG decoder (`src/png.rs`).

| File | What |
|---|---|
| `src/lib.rs` | the C ABI: views (`lfwv_view_*`) and life cycles (`lfwv_life_*`) |
| `src/view.rs` | a view as the host sees it, whatever the platform: source, pictures, events, the backend trait |
| `src/webview2.rs` | WebView2 (Windows): a STA thread with its message loop, a STATIC popup at -32000, the controller, the DevTools screencast (`Page.startScreencast`), input through `Input.dispatch*`, a virtual host `lilyframe.site` for a site's files, `TrySuspend` with `MemoryUsageTargetLevel` low |
| `src/wkwebview.rs` | WKWebView (macOS): the Objective-C runtime by hand (`objc_msgSend` cast per method, blocks laid out by hand, a delegate class made at run time), work on the main dispatch queue, a borderless window outside the screens, `takeSnapshotWithConfiguration:` drawn through Core Graphics, AppKit events; **not run** |
| `src/webkitgtk.rs` | WebKitGTK 4.1 or 4.0 (Linux, X11 and Wayland): GTK, GDK, GLib, cairo and JavaScriptCore by `dlopen`, a `GtkOffscreenWindow` on a GTK thread painted in software, its cairo surface copied, GDK events; **not run** |
| `src/life.rs` | the life cycle: Cold, Live, Suspending, Suspended, Unloaded; commands Create, Suspend, Resume, Unload, Restore |
| `src/png.rs`, `src/text.rs` | PNG and deflate; JSON fields, base64 |
| `examples/shot.rs` | a page off screen to a BMP, then suspend, resume and unload with the browser's memory measured |
| `tests/smoke.c`, `tests/smoke.ps1` | a plain C program: the life cycle, then a real view (a pixel, a script's result) |

## Build and test

```powershell
cargo build --release
cargo test
powershell -ExecutionPolicy Bypass -File tests\smoke.ps1
cargo run --release --example shot -- page.html shot.bmp 1000 800
```

`smoke.ps1` and the example need `WebView2Loader.dll` beside the built library or example (copy it from
`Microsoft.Web.WebView2`'s `runtimes\win-x64\native`, or from FrogEngine-Csharp's `LilyFrame.WebView\runtimes`).

## The life cycle

Nothing starts before the view is first shown (no library loaded beyond this one, no browser process). Hidden (not
drawn on the last frame) for `suspend_after` (5 s) it is suspended: memory target low, scripts and timers stopped, the
host keeps drawing its last picture. Hidden for `unload_after` (60 s) it is unloaded: the host remembers its address
and scroll, frees the view, and its processes end. Shown again it is resumed, or restored at its address and scroll
(the profile's folder keeps cookies and storage). A refused suspension (WebView2 refuses while a page plays sound) is
tried again later; `keep_alive` never suspends nor unloads; `idle_after` (off by default) suspends a shown view nobody
touches and wakes it on input.

## Measured (Windows 11, WebView2 157, the iframe site's page at 1000 x 800)

| | |
|---|---|
| picture vs Edge 158 | 99.958 % of all pixels identical (text included); the rest are the scrollbar arrows of 157 vs 158 |
| first picture | 0.6 s after `lfwv_view_new` (the browser starting) |
| browser processes, no view yet | none |
| shown | 6 processes, 194 MB private (403 MB working set) |
| suspended | 174 MB private (339 MB working set) |
| unloaded | none, 0.7 s after `lfwv_view_free` |

The library itself is 381 KB. An unloaded view costs its last picture (a texture) and a few bytes.

## Not done yet

- macOS and Linux are written (ported from FrogEngine-Csharp's C# backends, behind the same ABI) and type-checked on
  Windows (`cargo check --features check-backends`), but never built nor run on their platforms: build there with
  `cargo build --release` and run `tests/smoke.c` (its commands are at its top). Neither WKWebView nor WebKitGTK can
  suspend a view: the suspension is refused and the life cycle unloads it after its delay. Their pages' scroll is not
  read back (a restored page starts at its top).
- Pictures go through PNG on Windows (the screencast): a texture shared with the engine (WebView2's DirectComposition or a
  D3D11 surface) would avoid the encoding, with the engine's D3D backend.
