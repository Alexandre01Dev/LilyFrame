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
- **Controller**: its web view is a FrogLight process (`--site <spool> --page … --electron tcp:… --net site`), linked to
  the app by unbound-electron's frames. Its window is found by process (GLFW's class), made a child of the controller's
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

## Not yet

- **The web**: an address no filter of the app takes is not opened (`NavigationCompleted` with `IsSuccess` false); the
  runtime has no network of its own. A Tauri app's pages are all the app's.
- **A second navigation** in the same web view: FrogLight takes its page at its start.
- The later interfaces (`ICoreWebView2_2`…`_27`, `Environment2`…, `Settings2`…, `Profile`): an app that needs one gets
  `E_NOINTERFACE`. wry asks for most of them with a fallback; it needs `ICoreWebView2_4` only for a download handler.
- `ProcessFailed` (not raised), DevTools, `CapturePreview`, host objects, printing, cookies (`CookieManager`), the
  default context menus and script dialogs' settings (kept, not applied), `SetParentWindow` to another window.
- x86 and ARM64 runtimes: the folder holds `EBWebView\x64` only.

## Measured

MEASURE_TABLE
