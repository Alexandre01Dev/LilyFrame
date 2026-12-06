# A minimal app: LilyFrame (FrogLight) against Electron

What a "hello" desktop app costs on each side, on Windows x64, in release builds: the folder you ship, zipped, the
memory at rest and the time to the first frame. Measured on 2026-12-06, both sides in the same session, one after the
other.

## The results

| | LilyFrame (FrogLight, QuickJS bridge) | Electron 45.6.1 |
|---|---|---|
| Folder shipped, on disk | **33.7 MB** (33,662,595 bytes, 6 files) | **375.1 MB** (375,113,919 bytes, 76 files) |
| The same, zipped | **12.3 MB** (12,343,896 bytes) | **158.7 MB** (158,653,429 bytes) |
| Private memory of the process tree at 10 s at rest | **41.5 MB** (1 process; working set 10.2 MB) | **157.1 MB** (4 processes; working set 315.9 MB) |
| Time to the first frame, median of 3 | **470 ms** (runs: 929, 470, 410 ms) | **571 ms** (571, 673, 490 ms) |
| … to the first frame after the page's script ran | **484 ms** (947, 484, 423 ms) | **571 ms** (the same event: see below) |

LilyFrame's folder is 11 times smaller on disk, 13 times smaller zipped, and uses 3.8 times less private memory.
Electron's four processes are its browser process, its GPU process, its network service and the page's renderer.

The first-frame times are unreliable. Other builds kept the PC between 71 % and 100 % CPU during both measurements, so
the spread is wide and the order of the two sides could change on a quiet machine. Rerun them on a quiet machine
before quoting them. An earlier LilyFrame run under the same load gave a median of 547 ms (437, 547, 1,605). In another
run, FrogLight's own clock put the first frame 376 ms after its start (`times: frame 1 at 0.376s`).

On the user's claim, "native apps for 50 MB against 300 MB": on disk it is 33.7 MB against 375.1 MB, and as a
download 12.3 MB against 158.7 MB.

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

### Electron

The official build, `electron-v45.6.1-win32-x64.zip` from Electron's GitHub releases (SHA-256
`e7677a96d51a3c6f4eb6b3d9fc68600f50720e31b9d9ce2f5afab1bbe091348d`, as the release's `SHASUMS256.txt` gives it),
packaged by hand as Electron's "Application Packaging" guide describes:
1. Unzip it.
2. Put the app in `resources/app/`: `package.json`, `main.js` and the same `index.html`.
3. Ship the whole folder. Only `electron.exe` may be renamed.

Where the 375 MB go: `electron.exe` 250.8 MB, the 55 locales (`locales/*.pak`) 51.2 MB, `dxcompiler.dll` 25.8 MB,
`resources.pak` 13.4 MB, `icudtl.dat` 10.8 MB, Chromium's licences (`LICENSES.chromium.html`) 5.7 MB, SwiftShader's
software Vulkan (`vk_swiftshader.dll`) 5.5 MB.

`package.json`:

```json
{ "name": "hello", "version": "1.0.0", "main": "main.js" }
```

`main.js` is the quick start's, with an 800×600 window that is never shown:

```js
const { app, BrowserWindow } = require('electron')
const path = require('node:path')

app.whenReady().then(() => {
  const win = new BrowserWindow({ width: 800, height: 600, show: false })
  win.once('ready-to-show', () => console.log('ready-to-show'))
  win.loadFile(path.join(__dirname, 'index.html'))
  const after = Number(process.env.APP_EXIT_AFTER)
  if (after > 0) setTimeout(() => app.quit(), after * 1000)
})

app.on('window-all-closed', () => app.quit())
```

Electron fires `ready-to-show` once the renderer has drawn the page for the first time. The page's script is inline,
so it has run by then: the same event gives both first-frame figures.

electron-forge and electron-builder add an installer and their own files. The manual packaging is the smallest
official form.

## How it was measured

`scripts/measure-app-size.ps1 -Dir <app folder> [-Kind electron]` takes about 30 s a side, under the one-minute rule.
It measures four things:

- **Size**: the sum of the folder's files, then `Compress-Archive -CompressionLevel Optimal`.
- **First frame**: the time from starting the process to the line that says a frame was presented. For FrogLight it is
  the first `times: frame N … present` line (`FROGLIGHT_TRACE_TIMES=1`), and the second figure stops at the first
  present after `scripts: started`; its window is made hidden (`FROG_WINDOW_HIDDEN_ON_CREATE=1`) and FrogLight still
  draws and presents into it. For Electron it is the `ready-to-show` line that `main.js` prints. The process goes
  through `cmd /c … 2>&1` so that its two streams arrive in order, which adds about 10 ms to every run on both sides.
- **Memory**: at 10 s, the private bytes (`PrivateMemorySize64`, what Task Manager calls the commit size) of the
  process and all its descendants, without the launcher's `cmd` and `conhost`.
- **No window on the screen**: both sides draw into hidden windows. A hidden window can cost less than a visible one
  (fewer presents, a compositor that may skip work), equally on both sides.

To measure again:

```powershell
$v = '45.6.1'   # npm view electron dist-tags.latest
Invoke-WebRequest "https://github.com/electron/electron/releases/download/v$v/electron-v$v-win32-x64.zip" -OutFile electron.zip
(Get-FileHash electron.zip -Algorithm SHA256).Hash   # against the release's SHASUMS256.txt
Expand-Archive electron.zip electron
# electron\resources\app\: package.json, main.js and index.html (above)
.\scripts\measure-app-size.ps1 -Dir .\electron -Kind electron
.\scripts\measure-app-size.ps1 -Dir <LilyFrame folder>
```

Machine: AMD Radeon RX 7800 XT, Windows 11 Pro 26300. Files in `C:\lf-build\appsize`, removed after the measurement.
