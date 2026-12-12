# A libcef.dll whose browsers are FrogLight windows

`native/unbound-cef` builds a `libcef.dll` for the apps built against CEF 127 (the Chromium Embedded Framework's C
API), to put in place of theirs, as `native/unbound-webview2` does for WebView2. The first target is OBS Studio's
browser source and docks (`obs-browser.dll`, `obs-browser-page.exe`).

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
3. A browser: `cef_browser_host_create_browser_sync` starting FrogLight in the window OBS gives (or windowless, the
   browser source: frames painted to the app's `on_paint`), its `cef_browser_t`, `cef_frame_t`, the client's life
   span and load handlers. Also `cef_request_context_create_context`.
4. The pages' sources: scheme handler factories, files, then the web (as unbound-webview2's `net.rs`); the parsers
   (`cef_parse_url`, `cef_parse_json`, base64, URI encoding, MIME types).
5. The page's side: the process messages between the app and its page, and the `obsstudio` object (V8 values).

## OBS against it

Checked on 12 December 2026 with a portable copy of OBS 30 (`H:\lf-build\obs-unbound`, `portable_mode.txt`; the
installed OBS is untouched), its `libcef.dll` swapped for this one, and a scene holding one browser source:

- OBS loads `obs-browser.dll`, which reports CEF 127.0.6533.120 from `cef_version_info`.
- The log (`UNBOUND_CEF_LOG`) shows, in order: `cef_initialize` (single-threaded loop), the command line with the
  switches OBS's app added (`--disable-features=...`, `--autoplay-policy=no-user-gesture-required`),
  `cef_register_scheme_handler_factory` (slice 4), `cef_run_message_loop`, `on_context_initialized`, then
  `cef_browser_host_create_browser_sync` (slice 3): the browser source is where slice 2 ends.
- Closing OBS's window: the loop quits, `cef_shutdown` runs, OBS exits with 0 and writes no crash report.

The browser source shows nothing yet: that is slice 3.
