# Tauri compatibility: unbound-tauri

unbound-tauri runs a Tauri 2 app on LilyFrame:

- the app's **Rust process** stays the app's: its commands, its state, its plugins, its event loop;
- each of its **webviews** is a FrogLight process;
- there is no web view of the system behind it (no WebView2, WKWebView or WebKitGTK).

It is `native/unbound-tauri`, the crate `tauri-runtime-froglight`: a Tauri runtime (`tauri_runtime::Runtime`), as
wry is Tauri's default one. Its windows speak to the app's process over the link unbound-electron's main process
speaks to its windows ([electron-compat.md](electron-compat.md)); FrogLight's end is lilyframe-host's `electron.rs`,
so FrogLight needs nothing new for it.

| Milestone | State |
| --- | --- |
| The runtime: every method of Tauri 2.13's `Runtime`, `RuntimeHandle`, `WindowDispatch`, `WebviewDispatch`, `WindowBuilder` | **Done.** What FrogLight's window does not have yet is accepted and kept (below) |
| A minimal Tauri app (`examples/hello`): its page and files from Tauri's asset protocol, `invoke` of a command, an event from Rust, close and exit | **Done on Windows**, measured against the same app on WebView2 (below) |
| macOS and Linux | Written for them (`tauri://localhost`, the platform's `#[cfg]` methods), **not built there yet**: the Linux methods need `gtk`, which this crate names only for that target |
| An unchanged Tauri binary | Not with this crate: a binary keeps the runtime it was linked with. On Windows, the WebView2 runtime shim would answer one (planned, `native/unbound`) |

## An app on it

```toml
# The app's Cargo.toml: Tauri without wry, and this runtime.
tauri = { version = "2.13", default-features = false, features = ["custom-protocol"] }
tauri-runtime-froglight = { path = "…/native/unbound-tauri" }
```

```rust
type Runtime = tauri_runtime_froglight::FrogRuntime<tauri::EventLoopMessage>;
tauri::Builder::<Runtime>::new()   // instead of tauri::Builder::default()
    .invoke_handler(tauri::generate_handler![greet])
    .run(tauri::generate_context!())
```

Commands that name `tauri::Wry` must be generic over `R: tauri::Runtime` (Tauri's own advice for a custom runtime).

`examples/hello` builds either way: `cargo build --release -p unbound-tauri-hello` (FrogLight) and
`cargo build --release -p unbound-tauri-hello --no-default-features --features wry` (WebView2), the same sources.

## How a webview works

- **Its page.** Tauri gives each webview its address (`http://tauri.localhost/` on Windows, `tauri://localhost/`
  elsewhere) and its protocols (`tauri`, `ipc`, `asset`, the app's own). The runtime asks the protocol's handler for the
  page, writes it to a spool folder that mirrors the addresses (`%TEMP%\unbound-tauri-<pid>\http\tauri.localhost\…`,
  `src/scheme.rs`), and starts FrogLight on it (`--site <spool> --page index.html --electron <endpoint>`). The INIT
  frame's `schemeSite` tells the window which address the folder stands for, so each file the page names is asked of the
  app (REQUEST `protocol`) as it is needed. A handler is given the `<name>://localhost/…` form, as wry gives it: Tauri's
  asset handler strips `tauri://localhost` and answered `index.html` for anything else.
- **`invoke`.** Tauri's IPC is a `fetch` POST to `http://ipc.localhost/<command>`: the window sends it to the app
  (REQUEST `protocol-fetch`), the `ipc` handler answers, the answer goes back to the page's promise. The request carries
  the page's `Origin`, as a browser's request of another origin does: Tauri refuses one without it.
  FrogLight is started with `--net site`: an Electron window's page reaches the whole network directly, and
  `ipc.localhost` would then be looked up as a host name.
- **Tauri's scripts** (`__TAURI_INTERNALS__`, the app's initialization scripts) are the INIT's preload, after the
  runtime's own (`window.ipc.postMessage`, Tauri's fallback when its protocol is refused, and `eval_script`).
- **Events** from Rust reach the page by `eval_script` (TO_PAGE `{t:"eval"}`), as Tauri sends them with wry.
- **The window**: title, bounds, show and hide, focus, minimize, maximize, full screen and close are FrogLight's window
  commands and events (`setTitle`, `setBounds`, `destroy`…, `close`, `resize`, `move`, `focus`…). A close asks the app
  (`CloseRequested`, which it may prevent); the last window gone asks it whether to exit (`ExitRequested`), as wry.

UNBOUND_TAURI_FROGLIGHT names FrogLight (else beside the app's executable, else this checkout's release build);
UNBOUND_TAURI_FROGLIGHT_ARGS adds arguments to every window's (`--hidden` for tests); UNBOUND_TAURI_TRACE=1 says every
request on stderr. FROG_JSBRIDGE and FROG_ENGINE are FrogLight's own.

## Measured (Windows 11, RX 7800 XT, 2026-12-10)

`node tools/measure-start.cjs --frog <hello on FrogLight> --wry <hello on wry> --runs 7`: from the process's spawn to
the page being usable (a command answered by Rust and an event received from it), alternating the two builds.

Windows 11, Ryzen 7 5700X3D, 7 runs each, 2026-12-10, median in ms:

| Runtime | Spawn to ready | Since `main` | Runs (spawn to ready) |
|---|---|---|---|
| FrogLight (tauri-runtime-froglight) | 1104 | 897 | 1155, 2041, 1104, 939, 865, 710, 1337 |
| wry / WebView2 (stock Tauri) | 1545 | 1511 | 1909, 1506, 2523, 1545, 1581, 1219, 1130 |

FrogLight is about 29 % faster to a usable page; the spread is wide on both sides. Nothing is cached between runs.

## Not yet

- **A page of the web** (a dev server, `devUrl`): the runtime serves the app's protocols only; a page's request of
  another origin of the web gets 404. A release build (`frontendDist`) is what it runs.
- **Several webviews in one window** (`Window::add_child`): one webview per window, FrogLight's page.
- **Monitors, the cursor, the taskbar, always on top, decorations, icons, menus and the tray**: accepted and kept,
  not applied. `window_handle` and `display_handle` are unavailable (the window is in another process).
- **Cookies and browsing data** of the webview: empty.
- **The scale factor** is 1: sizes are FrogLight's logical pixels.
- **devtools**: FrogLight's inspector (F12) is there; `open_devtools` does nothing yet.
- **A Windows build of its last lines**: docs/webview2-runtime.md, "Not built since".
