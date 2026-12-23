# unbound: apps built for another shell, on LilyFrame

`native/unbound` is the entry point for any app whose web engine is not known in advance. It asks **unbound-detect**
first: which engine the app embeds, whether LilyFrame can run it unbound, with which backend, or why not. Then it runs
the app on that backend when this checkout has it, and attempts nothing otherwise.

```bash
node native/unbound/bin/unbound.js <app folder | executable | .app> [arguments…]
node native/unbound/bin/unbound.js <app> --detect-only      # the verdict only
node native/unbound/bin/unbound-detect.js <app>… [--json]   # the same verdict, as a command or JSON
```

Exit codes: 0 can be unbound now (or ran), 2 can be once its backend is built, 1 cannot.

## What it reads

unbound-detect runs nothing of the app. It reads (`lib/detect.cjs`, `lib/pe.cjs`):

- the app's files: its folder three levels deep (an executable in a shared folder such as System32: its own file only),
  a macOS bundle's frameworks;
- the PE headers of its executable and of a few libraries: imports (delay-loaded ones too), exports, version strings,
  read from the headers and the sections they point to, never the whole file (chrome.dll is 200 MB);
- a few markers in its main executable and its scripts (the first 96 MB of each): Tauri's `__TAURI_INTERNALS__`, the
  WebView2 loader, Chrome's `--app=` and `--remote-debugging-port`, `CHROME_PATH`…

## The engines and their backends

| Engine (how it is seen) | Backend | State |
| --- | --- | --- |
| Electron (`resources/app.asar`, `resources/app/`, Electron Framework) | unbound-electron | **ready** ([electron-compat.md](electron-compat.md)) |
| Tauri (its scripts in the executable) | unbound-tauri: rebuilt with tauri-runtime-froglight | **ready** for an app rebuilt with it ([tauri-compat.md](tauri-compat.md), branch `lily/unbound-tauri`); an unchanged Windows binary: the WebView2 shim |
| An app that starts the installed Chrome or Edge with `--app` (Chrome launchers, eel, Lorca, Carlo) | unbound-chromium | **ready** for `--app` and URLs; over the DevTools protocol (`--remote-debugging-*`): its next slice |
| WebView2 (WebView2Loader.dll, imported or linked in; Microsoft.Web.WebView2.Core.dll) | unbound-webview2 | **works, set up by hand**, Windows x64: `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` names the folder of its runtime ([webview2-runtime.md](webview2-runtime.md), with what it lacks). `unbound.js` does not start it yet |
| CEF (libcef; CefSharp, JCEF, CEF Python) | unbound-cef | **works, set up by hand**, for the CEF of OBS Studio (127) on Windows: its `libcef.dll` is put in place of the app's ([cef-runtime.md](cef-runtime.md)). One library answers one CEF version. `unbound.js` does not start it yet |
| NW.js (nw.dll, package.nw) | unbound-nwjs | planned: Node and the DOM share NW.js's pages, which FrogLight's JS world does not have yet |
| Qt WebEngine | none | cannot: Chromium behind Qt's C++ ABI |
| A whole Chromium (chrome.dll, msedge.dll: a browser or a fork) | none | cannot: the browser is the app, and chrome.dll's inner ABI is no API |

## unbound-chromium

`bin/unbound-chromium.js` (`.cmd` on Windows) stands in for `chrome.exe` / `msedge.exe` for an app that starts the
installed browser to show its pages. It reads Chrome's command line (`lib/chrome-args.cjs`): `--app=<url>` or a URL or
a path, `--window-size`, `--window-position`, `--headless`, `--kiosk` / `--start-fullscreen`, `--start-maximized`,
`--version`. Chrome's start-up switches (`--no-first-run`, `--user-data-dir`…) change nothing and are left aside. The
page opens in one FrogLight window with no browser around it, as Chrome's app mode shows one: a small Electron app
(`chromium-app/`) run by unbound-electron, whose main process is the page's network.

The DevTools protocol (`--remote-debugging-port`, `--remote-debugging-pipe`), which Puppeteer, Playwright, Lorca and
Carlo drive the browser with, is its next slice: asked for, it says so and ends with code 3, so that the caller does not
wait for an endpoint that will not come.

`unbound <app>` starts a launcher app with `CHROME_PATH` and `PUPPETEER_EXECUTABLE_PATH` set to unbound-chromium and
its folder first on `PATH`.

### Measured (Windows 11, RX 7800 XT, 2026-12-10)

`node native/unbound/tools/measure-chromium.cjs --runs 5`: from the browser's start to the page's load (the page's own
request to the server that measures), the same page, Edge 158 in app mode against unbound-chromium.

Windows 11, Ryzen 7 5700X3D, 5 runs each, median in ms (runs in brackets), 2026-12-10:

| Browser | Median | Runs |
|---|---|---|
| Edge, first start (cold) | 1312 | 791, 844, 1335, 1938, 1312 |
| Edge, already running (warm) | 752 | 752, 458, 645, 1366, 4446 |
| unbound-chromium (Node + FrogLight) | 1431 | 1015, 1109, 1431, 1630, 1771 |

unbound-chromium is about 9 % slower than a cold Edge and nearly twice a warm Edge; the Node main process starts before
FrogLight is spawned, and how much of the gap that costs is not measured yet. Nothing is cached between runs.

These figures predate a fix of the script: msedge.exe relaunches itself at its start, so killing the spawned process's
tree left each cold Edge running, and the "warm" start joined that running browser (a second window of it), not a new
start on the same profile. The script now stops every Edge of a run's profile after it. Edge runs only on temporary
profiles (`unbound-measure-edge-*` in the temporary folder, left there), with `--no-first-run --no-default-browser-check
--disable-sync`: never on the user's own.

To compare by hand, the same way:

```powershell
$p = Join-Path $env:TEMP ("unbound-edge-" + [guid]::NewGuid()); New-Item -ItemType Directory $p | Out-Null
& "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --app=https://example.com --user-data-dir="$p" --no-first-run --no-default-browser-check --disable-sync
```

## Tests

`cd native/unbound && npm test`: detect.test.cjs (each engine's rules on folders made to look like it, the PE reader on
a system DLL, the entry point attempting nothing it cannot run), chromium.test.cjs (Chrome's command line, the refusal
of the DevTools protocol, `--version`).
