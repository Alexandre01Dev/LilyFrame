# A minimal app: LilyFrame (FrogLight) against Electron

What a "hello" desktop app costs on each side, on Windows x64, in release builds: the folder you ship, zipped, the
memory at rest and the time to the first frame. Measured on 2026-12-06.

**Status: the Electron column is incomplete.** Running Electron means downloading and executing its official build
(`electron-v45.6.1-win32-x64.zip`, 158.7 MB, from Electron's GitHub releases). That needs the user's approval, which
has not been given yet. Until then the only Electron figure here is the size of that download, read from the release's
`Content-Length` header without fetching it. The steps to complete the column are at the end.

## The results

| | LilyFrame (FrogLight, QuickJS bridge) | Electron 45.6.1 |
|---|---|---|
| Folder shipped, on disk | **33.7 MB** (33,662,595 bytes, 6 files) | not measured (the runtime's zip alone is 158.7 MB) |
| The same, zipped | **12.3 MB** (12,344,000 bytes) | ≥ 158.7 MB (158,652,403 bytes, the runtime without the app) |
| Private memory of the process tree at 10 s at rest | **41.3 MB** (1 process; working set 10.0 MB) | not measured |
| Time to the first frame, median of 3 | **547 ms** (runs: 437, 547, 1,605 ms) | not measured |
| … to the first frame after the page's script ran | **569 ms** (452, 569, 1,617 ms) | not measured |

The first-frame times are unreliable. The PC was at 100 % CPU (other builds), so the spread is wide. In an earlier
run, FrogLight's own clock put the first frame 376 ms after its start (`times: frame 1 at 0.376s`). Rerun them on a
quiet machine before quoting them.

On the user's claim, "native apps for 50 MB against 300 MB": the LilyFrame side is below 50 MB on disk (33.7 MB) and
ships as a 12.3 MB zip. Electron's runtime alone downloads as a 158.7 MB zip, before any app code. Its size unpacked,
its memory and its start are not measured yet.

## What each side ships

### LilyFrame

Everything needed to run on a clean Windows 10 or 11 x64, nothing installed beforehand:

| File | Bytes | What it is |
|---|---|---|
| `froglight.exe` | 12,530,176 | FrogLight: the window, the host (`lilyframe-host`), the page compiler, in one executable. Release build of `native/froglight` at 7cdf4af3 (the scalpel-v4 line, built 2026-12-06 00:33). |
| `Engine.dll` | 16,300,093 | FrogEngine-CPP, the renderer (Direct3D 11 here, with the interface memory profile). FrogEngine-Csharp's prebuilt `Core/runtimes/win-x64/native/Engine.dll` at a797dcf0. |
| `lilyframe_jsbridge.dll` | 4,581,376 | The JS bridge (QuickJS, quickjs-ng 0.18.0), for the page's script. Release build of `native/lilyframe-jsbridge` at a3ce0c23, the one the `lilyframe.jsbridge` package ships. |
| `vcruntime140.dll` | 178,616 | Microsoft's C runtime, which `froglight.exe` and the bridge import. Copied beside them (app-local, as Microsoft allows), since a clean Windows may lack the Visual C++ redistributable. The rest of the C runtime (UCRT) is part of Windows 10 and later. |
| `libwinpthread-1.dll` | 72,032 | MinGW's thread library, which `Engine.dll` imports. |
| `app/index.html` | 302 | The page. |

The imports were checked with `dumpbin /dependents`. Every other DLL they name is part of Windows.

With the V8 bridge (`lilyframe_jsbridge_v8.dll`, 47,416,320 bytes) instead of QuickJS, the folder is 76.5 MB. That
size is computed, not run.

The page is Electron's quick start page, reduced to what both sides run the same way. Its script writes into the page,
so the bridge has to load:

```html
<!DOCTYPE html>
<html>
  <head>
    <meta charset="UTF-8">
    <title>Hello World!</title>
  </head>
  <body>
    <h1>Hello World!</h1>
    <p id="info">Scripts did not run.</p>
    <script>document.getElementById('info').textContent = 'Scripts run: ' + navigator.userAgent;</script>
  </body>
</html>
```

FrogLight runs it with `froglight.exe --site app --page index.html --size 800x600`.

### Electron (to do)

The official build, manually packaged as Electron's "Application Packaging" guide describes:
1. Unzip `electron-v45.6.1-win32-x64.zip`.
2. Put the app in `resources/app/`: `package.json`, `main.js` and the same `index.html`. `main.js` is the quick start's,
   with an 800×600 `BrowserWindow`, `show: false`, and a line printed at `ready-to-show`. Electron fires that event
   once the renderer has drawn the page for the first time, and with `show: false` the window is never shown.
3. Ship the whole folder. Only `electron.exe` may be renamed.

electron-forge and electron-builder add an installer and their own files. The manual packaging is the smallest
official form.

## How it was measured

`scripts/measure-app-size.ps1 -Dir <app folder>` takes about 30 s, under the one-minute rule. It measures four things:

- **Size**: the sum of the folder's files, then `Compress-Archive -CompressionLevel Optimal`.
- **First frame**: the time from starting the process to the first `times: frame N … present` line
  (`FROGLIGHT_TRACE_TIMES=1`). The second figure stops at the first present after `scripts: started`. The window is made
  hidden (`FROG_WINDOW_HIDDEN_ON_CREATE=1`) and FrogLight still draws and presents into it. The process goes through
  `cmd /c … 2>&1` so that its two streams arrive in order, which adds about 10 ms to every run.
- **Memory**: at 10 s, the private bytes (`PrivateMemorySize64`, what Task Manager calls the commit size) of the
  process and all its descendants, without the launcher's `cmd` and `conhost`. FrogLight is one process; Electron
  would be its browser, GPU, network service and renderer processes.
- **No window on the screen**: both sides draw into hidden windows. A hidden window can cost less than a visible one
  (fewer presents, a compositor that may skip work), equally on both sides.

Machine: AMD Radeon RX 7800 XT, Windows 11 Pro 26300. Files in `C:\lf-build\appsize`, removed after the measurement.

## To complete the Electron column

With the user's approval of the download:

```powershell
$v = '45.6.1'   # npm view electron dist-tags.latest
Invoke-WebRequest "https://github.com/electron/electron/releases/download/v$v/electron-v$v-win32-x64.zip" -OutFile electron.zip
Expand-Archive electron.zip electron
# resources\app\: package.json {"main": "main.js"}, main.js (above), index.html (above)
```

Then measure it the same way: the folder, its zip, the tree's private memory at 10 s, and the first `ready-to-show`
line, median of 3, on a quiet machine. Run LilyFrame again in the same session, so that both columns share the
machine's state.
