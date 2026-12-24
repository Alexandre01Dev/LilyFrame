# A libcef.dll whose browsers are FrogLight windows

`native/unbound-cef` builds a `libcef.dll` for the apps built against CEF 127 (the Chromium Embedded Framework's C
API), to put in place of theirs, as `native/unbound-webview2` does for WebView2. The first target is OBS Studio's
browser source and docks (`obs-browser.dll`, `obs-browser-page.exe`).

What was written without a Windows build since: docs/webview2-runtime.md, "Not built since".

## The version it answers to

A CEF app checks, before anything, that the library was made from the same headers as itself: `cef_api_hash(0)`
(the platform's API hash) and `cef_api_hash(1)` (the universal one) must be the strings its own headers hold. The
headers are those of the CEF commit OBS's library was built from:

| What | Value |
|---|---|
| OBS's libcef.dll | `C:\Program Files\obs-studio\obs-plugins\64bit\libcef.dll`, 214 001 712 bytes, 205 `cef_` exports |
| Release | 127.145.7+g2b7d20b+chromium-127.0.6533.120 (`cef_version_info` 0–7: 127, 145, 7, 3039, 127, 0, 6533, 120) |
| CEF commit | `2b7d20b8cdcba6e4e9507a1015b8262515a196c6` (6 Feb 2025, "Fix 250ms stutter for shared textures") |
| CEF_API_HASH_PLATFORM (Windows) | `2e66390b5f0fa21ab4667b503e76164037cd674e` |
| CEF_API_HASH_UNIVERSAL | `d3709fcbd6630817b73287083d5440bffffcfb0b` |

The three hashes were read from OBS's own library (`cef_api_hash(0..2)`) and are the ones `include/cef_api_hash.h`
holds at that commit. The headers (`include/`, 2.9 MB, 82 C API headers under `include/capi`) were fetched on 11
December 2026, with Alexandre's approval, from the public repository `https://github.com/chromiumembedded/cef` at
that commit, by a sparse checkout of `include/` alone (no binary distribution). They are kept outside the repository,
in `C:\lf-build\unbound-scratch\cef-headers`; the crate copies what it needs by hand, with the header it comes from
named, and needs no header to build.

Other CEF apps on this PC, for later: Steam (126.0.0-HEAD.3183), ONLYOFFICE (109.1.18), Ubisoft Connect, the
Rockstar launcher, Adobe's apps. Each answers its own hash: a library answers one.

## What OBS calls

`obs-browser.dll` imports 55 functions of libcef, `obs-browser-page.exe` (the page's process) 39, most of them
the same:

- **Before any browser**: `cef_api_hash`, `cef_version_info`; CEF's strings (`cef_string_utf16_*`,
  `cef_string_utf8_*`, `cef_string_userfree_utf16_free`), lists, maps and multimaps.
- **The process and its loop**: `cef_execute_process`, `cef_initialize`, `cef_run_message_loop`,
  `cef_quit_message_loop`, `cef_shutdown`, `cef_get_exit_code`, `cef_post_task`, `cef_command_line_create`,
  `cef_log`.
- **Browsers and what serves their pages**: `cef_browser_host_create_browser_sync`,
  `cef_request_context_create_context`, `cef_register_scheme_handler_factory`,
  `cef_clear_scheme_handler_factories`, `cef_stream_reader_create_for_file`, `cef_get_mime_type`,
  `cef_process_message_create`.
- **Small helpers**: `cef_parse_url`, `cef_parse_json`, `cef_base64encode`, `cef_uriencode`, `cef_uridecode`.
- **The page's process (V8)**: `cef_v8context_get_current_context`, `cef_v8value_create_*` (the `obsstudio`
  object OBS gives its pages).

Everything else goes through the structures of function pointers these return and the app gives (its
`cef_app_t`, `cef_client_t` and their handlers), reference counted (`cef_base_ref_counted_t`).

## Slices

1. **Done**: the API hash and version, strings, lists, maps and multimaps (`src/version.rs`, `src/strings.rs`), with
   tests.
2. **Done** (`src/process.rs`, `src/command_line.rs`, `src/refcount.rs`): the process.
   - `cef_execute_process`: a sub-process (`--type=...`) exits at once with 0, since FrogLight is the page's process;
     the browser process gets -1.
   - `cef_initialize` keeps the app's `cef_app_t`, gives it the command line (`on_before_command_line_processing`),
     takes its browser process handler and calls `on_context_initialized` on the UI thread.
   - The UI thread is the one that initialized CEF and runs `cef_run_message_loop` (or CEF's own thread with
     `multi_threaded_message_loop`). The loop runs the tasks and dispatches the thread's window messages.
     `cef_do_message_loop_work` runs one pass. The file, launcher and IO threads are made on their first task.
     `cef_post_task` and `cef_post_delayed_task` run an app's task on its thread, then release it.
   - `cef_shutdown` stops the threads and releases the tasks never run, the handler and the app.
   - The command line parses as Chromium's on Windows. `cef_log` and this library's own lines go to the app's
     `log_file`, or to the file `UNBOUND_CEF_LOG` names.
   - `cef_settings_t` is read by its `size`: 448 bytes with `chrome_runtime` (CEF 127 with the Alloy bootstrap, as
     OBS), 440 without.
   - The other 21 functions OBS imports are in `src/pending.rs`: each answers null or 0 and says so in the log, so
     that Windows loads the library. No browser is made yet.
3. A browser, in two parts.
   - **3a, done** (`src/browser.rs`, `src/objects.rs`, `src/values.rs`, `src/win32.rs`, `src/vtables.rs` made by
     `tools/vtables.py` from the headers):
     - `cef_browser_host_create_browser(_sync)` make the `cef_browser_t`, its `cef_browser_host_t` and main
       `cef_frame_t`, then tell the client's life span handler (`on_after_created`) and load handler.
     - A windowed browser gets its own window inside the app's (class `UnboundCefBrowser`), as CEF's does: the app
       sizes it (`get_window_handle`), and FrogLight's window fills it. A local page (`file://`) runs in that
       FrogLight (`--site`, `--page`, `--hidden`, no console). FrogLight's window is the process's `GLFW30` that is
       not the engine's hidden `SharedContext` one. A kill-on-close job ends FrogLight with the app.
     - A page of the web comes with slice 4.
     - Closing (`close_browser`, `try_close_browser`, `cef_shutdown`): `do_close`, FrogLight ended,
       `on_before_close`. The host and frame answer until the app releases the browser, as CEF's do.
     - `cef_process_message_create` and its `cef_list_value_t` keep nulls, booleans, numbers and strings. A frame's
       `send_process_message` gives the message to its page (slice 5).
   - **3b, done** (`src/frames.rs`, `src/d3d.rs`, `src/uri.rs`; FrogLight's `src/frames_out.rs`): windowless
     browsers (OBS's browser source).
     - FrogLight runs hidden with `--frames-out <section> --frames-rate <n> --size WxH`, the view's size from the render
       handler's `get_view_rect`. The section (`Local\unbound-cef-<pid>-<browser>`, made by this library) holds two
       slots of 3840 x 2160 BGRA pixels, each with its width, height, frame number and opacity; FrogLight writes a
       frame into the slot not last published, publishes it, then sets the event `<section>-frame`.
     - FrogLight hands over at most `--frames-rate` frames a second (`windowless_frame_rate`, 30 when 0), which paces
       its loop. A thread of this library waits on the event and posts each new frame to the UI thread.
     - With `shared_texture_enabled` the frame is copied into one of three D3D11 textures (B8G8R8A8, NT handle, no
       keyed mutex), in turn, and `on_accelerated_paint` gets a handle of its own, closed after the call. Without it,
       `on_paint` gets the pixels. `was_resized` sizes FrogLight's window to the new view.
     - FrogLight's window is sized to the view at its first frame, not when it is found (GLFW places the window it
       makes just after making it), in one move that keeps its frame: its client area, a frame's size, made the view's
       by the frame's border (`fit`). Restyled from another process, the window was frameless over its old rectangle
       for a moment, 816x639 for 800x600: FrogLight made its shared texture at that size, then at 800x600 again under
       the same name, and this library, still holding the first one, never gave it back. A frame of a size the window
       was not given has it sized again (once for each such size); made frameless only where a framed window cannot
       be that small.
     - OBS's "local file" pages come as `http://absolute/<path>`: they load as `file://` ones. `cef_uriencode` and
       `cef_uridecode` answer as Chromium's.
     - A frame takes the GPU when it can: with `shared_texture_enabled` this library says so in the section (flag at
       48), and FrogLight's engine copies its back buffer into a texture of its own, shared under the name
       `<section>-gpu-<W>x<H>` with a keyed mutex (`engine_share_framebuffer`, FrogEngine-CPP engine_frame_share.cpp,
       Direct3D 11). The slot then holds no pixels (kind 2); this library opens that texture by its name, takes it
       with key 1, copies it into the ring's next texture on the GPU and gives it back with key 0. FrogLight never
       waits: a frame whose texture this library has not given back yet is skipped. A frame after a gap in the frames'
       numbers is taken from its texture opened again by name (a texture made again under the same name, at a size
       not seen, is never given back otherwise). A frame the engine refuses to share (drawn while the window changes
       size) is read back; 30 refused in a row, and FrogLight reads its frames back from then on.
     - Otherwise FrogLight reads the frame back with the engine's `engine_read_framebuffer` (RGBA with the page's
       alpha), or, from an older engine, through `engine_debug_capture_framebuffer`'s BMP (no alpha: opaque).
     - The page is drawn on a transparent background, as a CEF windowless browser draws one without a background of
       its own (the app's `background_color` is not read yet).
   - **Input, done** (`src/input.rs`; FrogLight's `frames_out.rs` and `push_given`): a windowless browser's
     `send_mouse_move_event`, `send_mouse_click_event`, `send_mouse_wheel_event` and `send_key_event` (OBS's
     Interact window) become FrogLight's own input events: GLFW's buttons, keys and modifiers from CEF's event flags
     and Windows key codes, a wheel notch per 120, RAWKEYDOWN/KEYDOWN as a key press (a repeat while held), CHAR as
     the typed character, KEYUP as the release. Each is a JSON record (`view_link::Input`) in a ring beside the frames'
     section (`<section>-input`, 256 records of 128 bytes, counted after they are written); FrogLight is woken by a
     `WM_NULL` and reads them each turn. A windowed browser's FrogLight has its own window and takes its input there.
   - Still pending: `cef_request_context_create_context`.
4. The pages' sources.
   - **The web, done** (`src/web.rs`, with unbound-webview2's `net.rs`, `link.rs`, `scheme.rs` and `cookies.rs`, the
     same files through `#[path]`): an `http(s)://` page, in a windowed or a windowless browser.
     - Its document is fetched on a thread of its own (WinHTTP, with the cookies the jar holds for it; its
       `Set-Cookie` answers go into the jar), and kept in a spool folder that mirrors the address
       (`%TEMP%\unbound-cef-<pid>\<scheme>\<host>\<path>`). A redirect moves the address the app shows
       (`on_address_change`).
     - FrogLight runs on that file, linked to this library as an Electron window to its main process (`--electron
       <endpoint> --electron-window <id>`, the token in `UNBOUND_ELECTRON_TOKEN`, `--net site`). The link's INIT names
       the spool's folder as the page's origin (`schemeSite`) and says the page is of the network (no native logic,
       no script budget).
     - The page's other files (scripts, sheets, pictures) come as `protocol` requests: fetched into their place in
       the spool, their path answered. Its own requests (`fetch`, `XMLHttpRequest`) come as `protocol-fetch`: made
       with its origin, answered whole. `document.cookie` reads and writes the same jar (`cookie-get`, `cookie-set`).
     - A link followed or `location` set (`navigate`): the browser loads that address again, as the app's `load_url`
       does (a new FrogLight).
     - `on_load_end` gets the web's status. A page that does not come gets `on_load_error` with
       `ERR_CONNECTION_FAILED` (-104).
     - A port other than the scheme's own is part of the spool's folder (`<host>+<port>`): two servers of one host
       never share their files.
     - The jar is kept between runs: `cef_settings_t`'s `cache_path` (else `root_cache_path`) holds
       `unbound-cef-cookies.json`, read at `cef_initialize` and written each time a `Set-Cookie` or `document.cookie`
       changes it, and at `cef_shutdown`. Session cookies end with the process (`persist_session_cookies` off); no
       folder given, the jar lives in memory only, as CEF's profile.
   - **The app's schemes, done** (`src/schemes.rs`): `cef_register_scheme_handler_factory` keeps the app's factory for
     a scheme and domain (every domain when none is named), `cef_clear_scheme_handler_factories` lets them go. Every
     address web.rs fetches (a page, its files, its requests) is asked of a factory registered for it first: its
     handler is driven as CEF drives it, each call on CEF's IO thread (`create`; `open`, or the older
     `process_request`; `get_response_headers`; `read`, or the older `read_response`, until it says it is done), a
     callback waited for 30 s at most, and its answer is the web's (status, headers with its MIME type, bytes, a
     `redirectUrl` followed). A factory that makes no handler leaves the address to the web, as in CEF. The factory
     is given the asking page's browser and main frame (OBS's declines a request of no browser), the handler a
     `cef_request_t` (address, method, headers, flags, referrer), and it fills a `cef_response_t`. `cef_parse_url`
     and `cef_get_mime_type` answer as Chromium's GURL and MIME table, `cef_stream_reader_create_for_file` reads a
     file as OBS's handler serves it (the wrapper's `CefStreamResourceHandler`). OBS's own factory
     (`http://absolute/`) is asked only for files a page of the web names there: a browser source's local file still
     runs from disk.
   - Still pending: `cef_parse_json`, base64.
5. **The page's side, done** (`src/page_messages.rs`): the process messages between the app and its page. CEF runs
   the app's own code in the page's process (OBS's obs-browser-page.exe: `window.obsstudio`); Unbound has no such
   process, so every FrogLight is linked to this library, a page on disk too (its messages only), and the link's INIT
   carries a preload that does that code's work.
   - A windowless browser's page on disk (a browser source's local file) too, unless `UNBOUND_CEF_SOURCE_UNLINKED` is
     set. Linked, the page runs the app's scripts, and OBS's first one adds its stylesheet to every source's page
     (`body { background-color: rgba(0, 0, 0, 0); margin: 0px auto; overflow: hidden; }`). Until 12 December 2026 any
     stylesheet added after the load lost the page's CSS animations in FrogLight (`document.getAnimations()` went from
     1 to 0, the element back to its own values): the cascade made again from its seed forgot the @keyframes of the
     stylesheets it shared (`lilyframe-compiler/src/cascade.rs`, `Cascade::add_all`). Fixed: in OBS, the animated
     local source, linked, and the animated web source both give 30 frames a second, all through FrogLight's texture.
   - `window.obsstudio` for OBS's pages (the app's user agent product names `OBS/`): `pluginVersion` (2.25.3, OBS
     31.1's obs-browser) and its nineteen functions. A call goes on the link (`FROM_PAGE`) and the client's
     `on_process_message_received` hears it as obs-browser-page sends it: the function's name, the callback's id
     first, then its arguments.
   - The app's messages to its page (`frame.send_process_message(PID_RENDERER, …)`) go on the link (`TO_PAGE`):
     `executeCallback` calls the callback with the answer's JSON, `DispatchJSEvent` dispatches a `CustomEvent` on
     `window` (its `detail` the JSON), `Visibility` and `Active` call `obsstudio.onVisibilityChange` and
     `onActiveChange`. `execute_java_script`'s code is run by the preload too. What is sent before the page is
     linked waits for it (before a browser has a FrogLight, for its first, 64 messages at most).

The app is not told of a page that failed (`CefRequestHandler::OnRenderProcessTerminated`): its FrogLight goes on, showing
that the page has stopped working ([froglight](froglight.md#a-page-that-fails)), until the app loads another.

## OBS against it

Checked on 12 December 2026 with a portable copy of OBS 31.1.2 (`H:\lf-build\obs-unbound`, `portable_mode.txt`; the
installed OBS is untouched), its `libcef.dll` swapped for this one, and a scene holding one browser source.

Slice 4, with the browser source on a page of the web (`scripts\obs-web.ps1 -Url <address>` points it there for one
run, then puts the scene back):

- A test site served on `http://127.0.0.1:8777/` (`H:\lf-build\obs-unbound\test-web`: a sheet, an SVG picture, a
  script that sets and reads a cookie, `fetch`es a JSON file and, with `?go`, sets `location` a second later). OBS's
  preview shows the page styled, the picture, `cookie: seen=yes` and the fetched text, over the scene (transparent
  background). The trace has the document, then each file as a `protocol` request, `cookie-set`, `cookie-get`, the
  `protocol-fetch`, FrogLight's `did-finish-load` and the page's title. With `?go`, the `navigate` request: the browser
  loads `next.html` in a new FrogLight, which shows it.
- `https://example.com/` over TLS: the page and its script (`/s.js`, which adds the text in other languages) come and
  show. Windows being in dark mode, its `light-dark()` background is the dark one and, since FrogLight resolves
  `color`'s initial CanvasText against the used colour scheme (lilyframe-compiler `computed::canvas_text`), its text is
  light, as Chromium's.
- The scripts run only with the JS bridge beside FrogLight (`lilyframe_jsbridge.dll`, or `FROG_JSBRIDGE`); without
  it FrogLight says so and the page shows without them.
- Every request carries Chromium's user agent (`Mozilla/5.0 (Windows NT 10.0; Win64; x64) ... Chrome/127.0.0.0
  Safari/537.36`, or the app's `user_agent` / `user_agent_product` from `cef_settings_t`) and an `Accept-Language` made
  from its `locale`, and the page's `navigator.userAgent` is the same. With WinHTTP's own agent, YouTube's live chat
  answered with its "your browser is too old" page.

The real chat docks (`scripts\obs-docks.ps1 -Docks <title>,<address>,...`, run on a second portable copy,
`H:\lf-build\obs-unbound-test`, so as to leave the first one to its user):

- YouTube's live chat (`https://www.youtube.com/live_chat?v=<id>`): with Chromium's user agent, the chat's app comes
  (the document, 2.5 MB of sheets, 10 MB of scripts) and draws its own message in French ("Le chat a été désactivé
  ...", the locale's Accept-Language); its scripts report `InjectionToken(SHEET_CONTROLLER_TOKEN)` and an
  `Uncaught undefined` back to YouTube, and the centred line runs past the dock's right edge.
- Twitch's popout chat (`https://www.twitch.tv/popout/<channel>/chat?popout=`): the document (200 KB) and its 60-odd
  files (sheets, fonts, 3 MB of scripts) come and the chat shows, with Twitch's cookie banner over it. It stayed white
  until the scripts got Chromium's depth of stack: React's commit recursed past the 1 MiB QuickJS had (a frame of
  QuickJS built by MSVC takes about 3 KiB; lilyframe-host's `SCRIPT_STACK`, 32 MiB). Kasada's bot check
  (`k.twitchcdn.net/.../p.js`) answers one GraphQL query "failed integrity check" (`DropChannelCampaignsProgress`);
  the chat itself does not need it. Its five cookies are kept in `plugin_config\obs-browser\unbound-cef-cookies.json`.
- The browser source's Interact window, driven by a Lua script of OBS's (`scripts\interact-test.ps1`,
  `interact-test.lua`, `test-page\input.html`): the page hears the move, the click that focuses its field, "Ab"
  typed with shift held, a wheel notch (`deltaY` 100) and a right click.
- `window.obsstudio` (`scripts\interact-test.ps1 -Page obsstudio.html -Script obsstudio-test.lua -ControlLevel 2`):
  `pluginVersion` 2.25.3, `getControlLevel`, `getStatus`, `getCurrentScene` and `getScenes` answered through their
  callbacks, `onVisibilityChange(true)`, and the event a Lua script dispatches through obs-browser's
  `javascript_event` procedure.

## The package

`tools\package.ps1 -Out <folder> [-Engine <Engine.dll>] [-Obs <OBS folder>]` builds FrogLight, the JS bridge and this
library (release, `-j 4`, FrogLight and the bridge in one target folder) and lays them out as OBS loads them:

```
<OBS>\obs-plugins\64bit\libcef.dll           this library (OBS's own kept once as libcef.cef127.dll)
<OBS>\obs-plugins\64bit\froglight\froglight.exe
                                    \lilyframe_jsbridge.dll   (FrogLight takes it from beside itself only)
                                    \Engine.dll, libwinpthread-1.dll   (FrogEngine-CPP's, MinGW)
```

The library finds FrogLight as `UNBOUND_CEF_FROGLIGHT`, else `froglight\froglight.exe` beside itself, else
`froglight.exe` beside itself. `-Obs` copies into an OBS folder (it must hold `obs-plugins\64bit\obs-browser.dll`);
putting OBS's CEF back is copying `libcef.cef127.dll` over `libcef.dll`. Checked on 12 December 2026: built, installed
into the second copy, OBS showed example.com through the packaged FrogLight with no `UNBOUND_CEF_FROGLIGHT` or
`FROG_ENGINE` set.

Slice 3b, with the browser source showing a local file (`test-page/source.html`: a dot moved by a CSS animation):

- OBS's preview shows the page, moving, painted through `on_accelerated_paint` at 30 frames a second (the log counts
  them every 5 s). OBS exits with 0 and writes no crash report.
- Windows's per-process "Dedicated GPU memory" of OBS grows by a texture at each paint (2.5 GB in 35 s): OBS opens a
  texture made in its own process each time. The process's "Local Usage" (47 MB) and "Total Committed" (78 MB) and
  the adapter's memory stay flat: the counter's accounting, not memory (`src/d3d.rs`).
- Against OBS's own CEF, same scene, 3 runs each (memory 15 s after the start, CPU and GPU over the next 30 s), with
  FrogLight's frames read back through a BMP file: 5 processes instead of 7, working set 240 MB instead of 452, private
  bytes 270 MB instead of 321, GPU local memory 79 MB instead of 64, CPU 30 % of a core instead of 18 %, GPU 3 %
  instead of 2 %.
- With the frames on the GPU (FrogEngine-CPP bb51c7c's `engine_share_framebuffer`, `scripts\obs-perf.ps1 -Engine`),
  same measure: 3 processes instead of 7 (OBS and two FrogLights, no console host left), working set 203 MB instead of
  452, private bytes 247 MB instead of 321, CPU 14 % of a core instead of 18 % (12 to 17 % over the runs), GPU 2 %
  against 1.6 %, GPU local memory 80 MB instead of 65 (committed 106 against 98), started in 2.6 s instead of 4.1 to
  10.9 s, 30 frames a second, all through FrogLight's texture. The page's background is transparent: the scene shows
  under it. (The first run counted three processes that were not OBS's in its memory; the figures are the other two.)
- Again on 12 December 2026 at 19:23 (the second OBS copy, `scripts\obs-perf-root.ps1`, with slice 5, the schemes,
  the input and the cookies in; the machine busy with other builds): 3 processes instead of 7, working set 223 MB
  instead of 462, private bytes 268 MB instead of 328, CPU 15.6 % of a core instead of 21 % (15 to 16 % over the
  runs), GPU 2.1 % against 1.8 %, GPU local memory 81 MB instead of 64, started in 5.4 to 9.3 s instead of 15.9 to
  44.3 s, 27 to 30 frames a second. (One of OBS's own runs drew no source, 413 MB and 0 % GPU: left out.)

Slice 3a, with a custom browser dock (`file:///H:/lf-build/obs-unbound/test-page/index.html`) added:

- The dock shows the page, drawn by FrogLight inside OBS's window (checked on screen), and follows the dock's size.
- OBS's messages to the source's page (`Visibility`, `Active`, `DispatchJSEvent`) are logged.
- Closing OBS's window: both browsers close, FrogLight ends, OBS exits with 0 and writes no crash report.

Slice 2 alone:

- OBS loads `obs-browser.dll`, which reports CEF 127.0.6533.120 from `cef_version_info`.
- The log (`UNBOUND_CEF_LOG`) shows, in order: `cef_initialize` (single-threaded loop), the command line with the
  switches OBS's app added (`--disable-features=...`, `--autoplay-policy=no-user-gesture-required`),
  `cef_register_scheme_handler_factory` (slice 4), `cef_run_message_loop`, `on_context_initialized`, then
  `cef_browser_host_create_browser_sync` (slice 3): the browser source is where slice 2 ends.
- Closing OBS's window: the loop quits, `cef_shutdown` runs, OBS exits with 0 and writes no crash report.
