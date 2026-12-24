# unbound-webview2: a WebView2 runtime on FrogLight

An app built on WebView2 (Tauri and wry, WinUI/WPF/WinForms' WebView2 controls, any C++ app on the SDK) runs its web
views in FrogLight windows, without being rebuilt or changed: `native/unbound-webview2` builds the DLL a WebView2 runtime
is made of, and the app's own loader picks it.

## How an app reaches it

Every WebView2 app links Microsoft's loader (`WebView2Loader`, statically in wry and in most apps). The loader looks for a
runtime, and takes first the folder that `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` names:

1. it reads the `ProductVersion` of `<folder>\EBWebView\x64\EmbeddedBrowserWebView.dll` and refuses a runtime older than
   its SDK (`build.rs` gives this DLL a version resource, compiled with `llvm-rc`: `158.0.0.1`);
2. it loads the DLL and calls `CreateWebViewEnvironmentWithOptionsInternal`, whose environment it gives the app.

The folder must be written with backslashes: given `C:/x/y`, the loader answers `0x80070002` (file not found).

```powershell
$env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = "C:\lf-build\unbound-scratch\wv2-runtime"   # holds EBWebView\x64\EmbeddedBrowserWebView.dll
$env:UNBOUND_WEBVIEW2_FROGLIGHT = "C:\...\froglight.exe"                              # else froglight.exe in that folder, else beside the app
& "C:\path\to\app.exe"
```

## What it does

- **Environment**: `CreateCoreWebView2Controller` makes a controller for the app's window; `CreateWebResourceResponse`;
  `BrowserVersionString`.
- **Controller**: its web view is a FrogLight process (`--electron tcp:… --net site`), linked to the app by
  unbound-electron's frames. It is started with the controller, before the app has answered its first page: its process
  start, its engine and its graphics device (which FrogLight asks for before it waits on the link) overlap the app's
  navigation; the INIT that names the page (`site`, `page`, the size) is sent once the page is kept
  (`UNBOUND_WEBVIEW2_LATE_START=1`: started with the page instead, to compare). Its window is found by process (GLFW's class), made a child of the controller's
  parent window (`WS_CHILD`, `SetParent`) and placed at the controller's bounds; `SetBounds`, `SetIsVisible`,
  `SetZoomFactor`, `MoveFocus` follow. The processes are in a job object that kills them when the app ends.
- **Pages of the app** (`AddWebResourceRequestedFilter` + `WebResourceRequested`, Tauri's `http://tauri.localhost/*`):
  the page asked of the app's handler (its deferral waited for), kept in a spool folder that mirrors the addresses, and
  FrogLight started on it; each file the page names and each `fetch` of a filtered address goes through the same
  handler. A fetch carries the page's `Origin`.
- **Scripts and messages**: `AddScriptToExecuteOnDocumentCreated` (before the page starts), `ExecuteScript` (the
  result as JSON), `PostWebMessageAsJson`/`AsString` and `window.chrome.webview.postMessage`/`addEventListener('message')`
  (`WebMessageReceived`, `WebMessageAsJson`, `TryGetWebMessageAsString`).
- **Events**: `NavigationStarting` (its `Cancel` honoured), `SourceChanged`, `ContentLoading`, `HistoryChanged`,
  `NavigationCompleted`, `DocumentTitleChanged`, `WindowCloseRequested`. The handlers of the others are kept (their
  tokens remove them) and never called.
- `NavigateToString`: the page is kept as `http://unbound-webview2.invalid/`.
- **Another page** in the same web view (`Navigate` again, or the page's own: a link, `location.href`, a GET form):
  FrogLight takes its page at its start, so the web view's FrogLight is started again on the new page, in the same place
  (as unbound-electron does for a BrowserWindow's `loadURL`); the one before is ended, and what it leaves behind (its
  link's end, its window found late) is not taken for the new one's. Each new page costs a FrogLight start (about
  1.6 s on the loaded PC of 11 December). `GoBack`/`GoForward` and a history are not kept yet.
- **Virtual hosts** (`SetVirtualHostNameToFolderMapping`, `Clear…`): an http or https address of a mapped host is
  answered from its folder (a file's type by its extension, 404 when it is not there, never above the folder), after
  the app's own `WebResourceRequested` handlers, which may still answer it first. The access kind is not applied:
  FrogLight's pages reach only what this process answers.
- **The web** (`net.rs`): an address no filter of the app and no virtual host answers is fetched over WinHTTP (the
  system's proxy settings and certificates, HTTP/2, one session whose connections are reused), on a thread of its own:
  pages (the page of a redirect is the address it ended at), their files and their `fetch`es. The jar's cookies go on
  the request and its `Set-Cookie` come back to the jar (WinHTTP's own cookies are off). `examples/minimal` with
  `MINIMAL_URL=https://example.com/` opens it. UNBOUND_WEBVIEW2_NO_WEB=1 turns the web off. Not done: the cache, the
  intermediate answers of a redirect (their cookies), a request's body streamed.
- **Cookies** (`cookies.rs`): one jar for the process, filled by the app's answers' `Set-Cookie`, the pages'
  `document.cookie` and `ICoreWebView2CookieManager` (`CookieManager`, `GetCookies`, `AddOrUpdateCookie`, the deletes),
  and put on the requests the app's handlers see (`Cookie`). RFC 6265's domain, path, Secure, HttpOnly, Max-Age and
  Expires rules; the persistent cookies kept in the app's user data folder (`unbound-webview2-cookies.json`). Not done:
  the public suffix list, SameSite across sites, the count and size limits.

## Not yet

- The later interfaces (`ICoreWebView2_2`…`_27`, `Environment2`…, `Settings2`…, `Profile`): an app that needs one gets
  `E_NOINTERFACE`. wry asks for most of them with a fallback; `ICoreWebView2_2` to `_4` are implemented (Tauri asks for `_4`
  when it builds a web view).
- `ProcessFailed` is not raised: neither when a page failed and its FrogLight goes on without it (the window shows "This
  page has stopped working.", [froglight](froglight.md#a-page-that-fails); its link says `render-process-gone`), nor when
  the FrogLight itself ended.
- DevTools, `CapturePreview`, host objects, printing, the
  default context menus and script dialogs' settings (kept, not applied), `SetParentWindow` to another window.
- x86 and ARM64 runtimes: the folder holds `EBWebView\x64` only.

## Not built since

Written on macOS, December 2026, without a Windows machine: to build, and to open an app with, before a Windows release.
Each piece was type-checked apart with stand-ins for its crate's own types; the real files were never compiled with these
lines, and none of the three was run.

- `unbound-webview2/src/com.rs`: `may_keep`; `navigate`, which gives `start` the page's answer (`may_keep(&a.headers)`);
  `start`'s `kept` parameter and the window's INIT (`"disk"`); `request`'s answers (`"keep"`).
- `unbound-webview2/src/lib.rs`: `mod disk` (its own tests run on macOS).
- `unbound-tauri/src/lib.rs`: `mod disk`, `may_keep`, `start_window`'s INIT (`"disk"`), `request`'s answers (`"keep"`);
  the `http` crate was a stand-in.
- `unbound-cef` for Windows: `web.rs` and `Inner::navigate` with the real WinHTTP (its macOS tests run).

What only an app opened on Windows shows: that INIT's `disk` arrives. Without it a page of the web has no compiled script
kept, and its fonts are decoded into the shared cache whatever their answers said (`lilyframe_compiler::keep::font_place`).
To look at: a page with a font answered `no-store`, then the new files of `%LOCALAPPDATA%\LilyFrame`: none.

## Measured

`node native/unbound-webview2/tools/measure-webview2.cjs --app <exe> --runtime <folder> --runs 7`, 10 December 2026,
Windows 11, Radeon RX 7800 XT. The same exe, unchanged, alternated between Edge's WebView2 runtime (158) and this one;
from the spawn to the app's ready line (page loaded, a message both ways, a script evaluated). Milliseconds.

| App | Edge WebView2 median | unbound-webview2 median | Edge runs | unbound runs |
|---|---|---|---|---|
| `examples/minimal` | 8346 | 9126 | 3063 1373 7457 12306 10594 8346 9395 | 3258 1870 5606 9126 9993 10762 17747 |
| Tauri `hello` built on wry | 2627 | 3665 | 11675 5894 3514 1633 2627 1636 1419 | 5778 5880 2698 3222 3184 3665 3669 |

The machine was loaded while it ran (other builds): Edge alone spreads from 1.4 to 12 s on the minimal app, so the
minimal row says nothing. The Tauri row does: on this runtime the app is about 1 s slower than on Edge's, its best
run 2.7 s against 1.4 s. The trace of one run (`UNBOUND_WEBVIEW2_TRACE=1`) shows where: FrogLight is linked 220 to
700 ms after the page is answered, and its window opens 1.4 s after it starts (the page is compiled anew in each
process; nothing is cached between runs). Not done yet: starting FrogLight before the page is answered, and keeping
its compiled form between runs the way Edge keeps its own caches.

Making FrogLight's window a child of the app's joins the two processes' input queues; with them joined, each IPC
answer waited about 300 ms in one trace. They are kept apart (`AttachThreadInput(.., false)`); one run each way did
not show a clear difference, and `UNBOUND_WEBVIEW2_ATTACHED_INPUT=1` leaves them joined to compare.

What the trace of those 300 ms more likely showed (found on 11 December): the thread that makes FrogLight's window a
child of the app's held the window's lock while it called `SetParent` and `SetWindowLongPtr`, which wait for
FrogLight's thread; that thread waited for an answer of the UI thread, which waited for the lock. Answers arrived
late, or not before FrogLight's 30 s gave up (a page of the web whose script file was asked during it). The lock is
no longer held over those calls.
