# Electron compatibility: unbound-electron

unbound-electron runs an Electron app unchanged:

- its **main process** runs in Node;
- each of its **windows** is a FrogLight process;
- there is no Chromium.

Unbound is the name of LilyFrame's layers that run apps built for other shells; unbound-electron is the one for
Electron apps (an `unbound-tauri` would follow the same pattern). "Electron" names the apps it runs, not the layer:
Electron is a trademark of the OpenJS Foundation.

The layer serves any Electron app. VS Code's desktop workbench is the one it was measured against, and nothing in
`lib/` knows about VS Code: its launcher script is in `tools/`, which the package leaves out. An Electron app installs
unbound-electron as a Frog package, `frog add unbound_electron`, the way a project installs the JS bridge with
`frog add lilyframe_jsbridge` ([below](#as-a-frog-package-any-electron-app)).

| Milestone | State |
| --- | --- |
| Inventory of what VS Code's desktop asks of Electron | Done: [electron-compat-inventory.md](electron-compat-inventory.md) |
| Design | Done: this document |
| M1: a minimal Electron app works, tested | **Done.** `examples/hello` runs (IPC, invoke, sendSync, contextBridge, a MessagePort, a file dialog, the menu), with 32 tests |
| M2: VS Code's desktop main process boots and shows its workbench in a FrogLight window | **Reached.** The workbench renders: Explorer with the folder, Welcome page, activity bar, status bar. The extension host and agent host start. The open items are [below](#m2-vs-code-desktop) |
| Any Electron app installs it as a Frog package | **Done on macOS.** `frog add unbound_electron` in the app's folder, then `node .frog/packages/unbound_electron/cli/unbound-electron.js .`. The package carries its own FrogLight, engine and bridge. The whole loop is tested: publish, add, and run the hello app |

Everything here is outside VS Code's sources: VsCompiled's `src/` is built as it is, never edited.

## Running it

Node 22.15 or later is needed (`module.registerHooks`); it was developed on Node 26.5.0, macOS 27 (Apple silicon).
FrogLight's release build must exist (`native/froglight`: `cargo build --release`), as must the engine
(FrogEngine-CPP's `cmake-build-release/Engine.dylib` on macOS) and a JS bridge (V8's for VS Code; see
[Environment](#environment)).

```bash
# The minimal app (M1)
node native/unbound-electron/bin/unbound-electron.js native/unbound-electron/examples/hello

# The tests (unit tests, plus the hello app end to end: it opens a window for a few seconds)
cd native/unbound-electron && npm test

# VS Code's desktop (M2): build its output once (≈5 s), then run it on a folder
native/unbound-electron/tools/vscode-desktop.sh build
native/unbound-electron/tools/vscode-desktop.sh run ~/some/folder
```

`bin/unbound-electron.js <app folder | main script> [arguments…]` is the counterpart of `electron <app> [arguments…]`.
The app folder's `package.json` names the main script (`main`, `index.js` by default). The app's `process.argv` is
Electron's: `[executable, app as given, …arguments]`.

`tools/vscode-desktop.sh` builds VsCompiled's desktop output, from its unchanged sources, into an app root of its
own. The default root is `~/Library/Caches/unbound-electron/vscode-desktop`.
- VS Code's renderer loads its modules from `<app root>/out/` (`workbench.js` hardcodes it). So the output must be a
  folder named `out`, beside VS Code's `package.json`, `product.json`, `node_modules`, `extensions` and `resources`;
  those are links to VsCompiled's.
- VsCompiled's own `out/` and `lilyframe/out` (the web build in use) are not touched.
- `run` uses a scratch user data folder, `$TMPDIR/unbound-vscode` by default, never `~/.vscode-oss`. It sits under
  `$TMPDIR` because VS Code's IPC socket path inside it must stay under 104 bytes.
- `run` also starts VS Code in its own portable mode (`VSCODE_PORTABLE` set to that folder) and passes
  `--shared-data-dir`. Without them, some of VS Code's state ignores `--user-data-dir`: it derives those paths from the
  home folder. That covers its shared storage (`~/.vscode-oss-shared/sharedStorage/state.vscdb`), `argv.json` and
  the policy file. With them, the scratch folder holds `user-data/`, `extensions/`, `shared-data/` and `argv.json`.

## As a Frog package (any Electron app)

unbound-electron is published as the Frog package `unbound_electron`. The package is unbound-electron's runtime plus a
build of FrogLight, the engine and the JS bridge for each platform it carries. An Electron app installs it into its
own folder and runs on it with nothing changed in its code.

### In an Electron app's project

```bash
cd my-electron-app
printf '# The Frog packages of this Electron app.\n' > froglet.fletproj
frog add unbound_electron
printf '.frog/\n' >> .gitignore
node .frog/packages/unbound_electron/cli/unbound-electron.js .
```

- **The manifest.** `frog add` needs a `froglet.fletproj` in the folder, and a comment line is enough. `frog init`
  would also write a Froglet program (`main.flet`, `greeting.flet`, a README), which an Electron app does not need.
- **What `frog add` does.** It writes `dependency unbound_electron ^0.1.0` into the manifest, writes `frog.lock`,
  and unpacks the package into `.frog/packages/unbound_electron/`. Commit the manifest and the lock; on another
  machine, `frog install` recreates `.frog/`.
- **Running the app.** The last line runs the app the way `electron .` runs it. An npm script does the same:
  `"start:unbound": "node .frog/packages/unbound_electron/cli/unbound-electron.js ."`.
- **Electron's own package.** The app keeps its `electron` dev dependency and its `electron .` script. Under
  unbound-electron, `require('electron')` and `import … from 'electron'` resolve to LilyFrame's module before
  `node_modules` is looked at.
- **What the machine needs.** Node 22.15 or later, and nothing else: the package carries its natives.

The package's own README (`package/README.md`, at the package's root once installed) says the same for the app's
developers.

### What the package holds

```
unbound_electron/
  froglet.fletproj          name, version, and one `native` line per library and platform
  unbound_electron.flet   version(): what `frog publish` compiles (a package must have a .flet)
  cli/unbound-electron.js      the launcher (bin/ in this repository: frog leaves every folder named bin out)
  lib/                      the runtime: register.cjs, the electron module, the link, the codec…
  package.json              the launcher as `bin`, for npm tooling
  README.md, LICENSE
  native/osx-arm64/         froglight, Engine.dylib, liblilyframe_jsbridge.dylib, and what they link
  native/win-x64/ …         another platform's, when it was added
```

`lib/froglight.cjs` finds the natives in this order:
1. `UNBOUND_ELECTRON_FROGLIGHT`, `FROG_ENGINE` and `FROG_JSBRIDGE`;
2. the package's own: the folder that the manifest's `native` lines name for this platform. A line whose path leaves
   the package is skipped;
3. in a LillyFrame checkout, the development builds (as before).

FrogLight finds its engine and bridge through the environment its main process gives it, so a window never reads a
manifest. FrogLight no longer prints its "manifest beside the content is not read" notice for an Electron window,
since the manifest it would find is the app's own.

### Making and publishing it

In a LillyFrame checkout, once FrogLight, the engine and the JS bridge (V8's) are built:

```bash
node native/unbound-electron/tools/make-package.cjs     # → native/unbound-electron/target/unbound_electron
cd native/unbound-electron/target/unbound_electron
frog publish                                          # or: frog publish --registry <url | folder>
```

- **Platforms.** The script copies this machine's builds. `--add <platform>=<folder>` adds the files of another
  platform, built there (`--add win-x64=…/win`). `--no-host` leaves this machine's builds out, and
  `--froglight`, `--engine` and `--bridge` name other builds than the default ones. Platforms are named as .NET
  runtime identifiers name them (`osx-arm64`, `win-x64`, `linux-x64`).
- **Libraries on macOS.** On macOS, the script copies the libraries the natives link outside the system: the
  engine links Homebrew's libpng and brotli by absolute path. It points every reference at `@loader_path` and signs
  the changed files again (ad hoc), so the package works on a Mac without Homebrew. `--no-bundle` turns it off.
  `DYLD_PRINT_LIBRARIES` showed every library loaded from the package and none from Homebrew.
- **The executable bit.** A Frog package is a zip archive, which keeps no file modes, so `froglight` comes out of
  `frog install` without its executable bit. `lib/froglight.cjs` sets it on first use. It changes only a file in
  the package's own native folder.
- **Size.** Frog refuses an archive over 50 MB, or 200 MB unpacked. The macOS arm64 package is 25.5 MiB packed (33
  files), so a second platform still fits; the script warns past 200 MB.
- **Replacing a folder.** The script replaces its output folder only when that folder is empty or is a
  `unbound_electron` package already.

### Open items

1. Linux and Windows builds have not been made. On those platforms the script copies only the files it is given,
   with no counterpart of the macOS library bundling (`$ORIGIN` rpaths, the DLLs beside the executable).
2. `frog init --bare` (a manifest and nothing else) would replace the `printf` line. That change belongs in Froglet's
   `frog`, in FrogEngine-Csharp.
3. `frog run` could start an Electron app. Today the app runs through `node …/cli/unbound-electron.js`.
4. Code signing and notarization for distribution: the package is signed ad hoc only.

## Design

### Processes

```
 Node: the app's main process                  FrogLight: one process per window
 ┌──────────────────────────────────┐   link   ┌───────────────────────────────────┐
 │ bin/unbound-electron.js             │◄────────►│ froglight (lilyframe-host, desktop)│
 │  register.cjs: `electron` module │  frames  │  page: the app's HTML/CSS/JS       │
 │  the app's main script           │          │  preload: renderer runtime + app's │
 │  lib/electron/*: app, windows,   │          └───────────────────────────────────┘
 │   ipcMain, menus, dialogs, ports │   IPC    ┌───────────────────────────────────┐
 │   protocol, utilityProcess…      │◄────────►│ Node: utility processes (forks)   │
 └──────────────────────────────────┘          └───────────────────────────────────┘
```

- **One FrogLight process per window**, started by the window's first `loadURL` / `loadFile`. It is not an
  Electron renderer process: it renders as well (LilyFrame's layout and paint, the engine's Metal or OpenGL backend).
- **The main process is Node itself**: Node's own `fs`, `child_process`, `net`, native modules (N-API).
- **Utility processes** (`utilityProcess.fork`) are Node children with unbound-electron's `electron` module and
  `process.parentPort`.

### How a Node process becomes an Electron main process

`lib/register.cjs` is loaded before the app. It installs a module resolution hook (`module.registerHooks`, for
`require` and `import` alike). The hook answers `electron`, `electron/main`, `electron/common` and `electron/utility`
with unbound-electron's module (`lib/electron/index.cjs`, `index.mjs`), loading each member when first used, as
Electron's getters do.

It also answers Electron's `original-fs` with Node's `fs`. Electron's `fs` reads asar archives and `original-fs` does
not; Node has no asar, so they are the same. An app's own hook can map `fs` to `node:original-fs`, as VS Code's
bootstrap does when it sees `process.versions.electron`; the load hook then serves that URL as a re-export of
`node:fs`.

It adds the `process` members Electron adds:
- `process.type`, `resourcesPath`, `defaultApp`, `getCreationTime`, `getSystemVersion`…;
- `process.versions.electron` (43.8.3: what VS Code is built against; `UNBOUND_ELECTRON_VERSION` changes it),
  `process.versions.chrome` `0.0.0.0` (none, but it parses), and `process.versions.lilyframe`.

The launcher sets `process.argv` as Electron's, loads the main script (CommonJS or ES module), and emits `ready`
once that module has run, its top-level awaits included. An ES module that awaits `app.whenReady()` at its top level
gets it at once, since it would otherwise wait for itself.

### The link between the main process and a window

- `lib/transport.cjs` is the main process's end; `native/lilyframe-host/src/electron.rs` is the window's.
- The server is a Unix domain socket in a folder of its own (mode 0700) on macOS and Linux, and loopback TCP on
  Windows.
- Each window's FrogLight is started with the endpoint and a one-time token in its environment
  (`UNBOUND_ELECTRON_TOKEN`). It must say who it is first (`HELLO` with the token); a connection that does not is closed.

A frame is a `u32` little-endian length (the kind byte and the body), one kind byte, then the body:

| Direction | Kinds |
| --- | --- |
| main → window | `TO_PAGE` 1 (a message for the page's renderer runtime), `COMMAND` 2 (a window operation, JSON), `REPLY` 3 (8-byte request id + JSON), `INIT` 4 (the window's preload, menu, options) |
| window → main | `HELLO` 0, `FROM_PAGE` 1 (the renderer runtime's messages: IPC, ports), `EVENT` 2 (close, focus, resize, menu click, load), `REQUEST` 3 (8-byte id + JSON: `sendSync`, `protocol`) |

On the window's side, the page reaches the link through a built-in LilyFrame plugin, `electron`. Only the preload's
runtime holds it: the runtime takes the page's `lilyframe` object before the page's own scripts run.

### Windows

`lib/electron/windows.cjs` keeps each window's state, so the getters answer at once as Electron's do.
- What changes the window (`setTitle`, `setBounds`, `setSize`, `setPosition`, size limits, `show`, `showInactive`,
  `hide`, `focus`, `minimize`, `maximize`, `restore`, `setFullScreen`, zoom, the window buttons' position) is sent as
  a `COMMAND`.
- `native/froglight/src/electron.rs` applies it through the engine and GLFW.
- What happens to the window comes back as an `EVENT`: the user's close (`close` can be prevented), resize, move,
  focus, blur, `did-finish-load`, a menu click.

A page is loaded from a `file:` URL, or from a URL of a custom scheme whose handler gives a file (see
[Custom schemes](#custom-schemes)).
- The window serves a folder: `UNBOUND_ELECTRON_SITE`, else the app's folder when the page is in it, else the page's
  folder.
- `titleBarStyle`, `trafficLightPosition` and `frame: false` are not applied yet: the window keeps the system's
  title bar, and `setWindowButtonPosition` is accepted but does nothing. FrogLight's app window is what they map to:
  undecorated with a Window Controls Overlay, `app-region` drag regions, and on macOS the system's buttons over the
  page (`native/froglight/src/app.rs`).

### The renderer: preload and IPC

A window's preload is one script (`lib/preload.cjs`), given in `INIT` and run in the page after its document loads and
before its scripts. FrogLight runs it through `lilyframe-host`'s `Scripts::start_with_preload`. It contains:

1. **the codec** (`lib/codec.cjs`): the structured clone's values (`undefined`, `NaN`, BigInt, typed arrays,
   ArrayBuffer, Date, RegExp, Map, Set, Error) written as tagged JSON and read back on the other side. The same
   source runs in Node and in the page;
2. **the renderer runtime** (`lib/renderer/runtime.cjs`): what a sandboxed Electron preload has.
   - `require('electron')`: `ipcRenderer` (`send`, `invoke`, `sendSync`, `postMessage`, `on`, `once`…),
     `contextBridge`, `webFrame` (zoom), `webUtils`, `crashReporter`, `nativeImage`.
   - `require('events' | 'timers' | 'url')`, `process`, `setImmediate`, `clearImmediate`;
3. **the window's renderer init**: what the renderer's `process` answers (platform, versions, environment, `argv`
   with `additionalArguments`, process ids, memory, system version), the zoom level and `contextIsolation`;
4. **each of the app's preloads** (`webPreferences.preload`, a session's `setPreloads`). Each is wrapped in the
   function Electron wraps a sandboxed preload in (`require`, `process`, `module`, `exports`, `__filename`,
   `__dirname`, `global`…). A preload that is missing or does not parse is reported, and the others still run.

On the main side (`lib/electron/ipc.cjs`), a message goes first to the WebContents's own `ipc`, then to `ipcMain`,
as in Electron.
- `handle` answers `invoke`.
- `sendSync` is a `REQUEST` the page blocks on, answered with `event.returnValue`.
- `webContents.send` and `webContents.postMessage` reach the page's `ipcRenderer` listeners.

### MessagePorts

`lib/electron/ports.cjs` implements `MessageChannelMain` and `MessagePortMain`. A port given to another process
(a window's page or a utility process) is carried by an id, and its peer here becomes a remote end for that id.
A port received from one process and sent on to another is relayed by the main process, id to id; a window's port
can reach a utility process this way (VS Code's shared-process and extension-host connections). When a process goes
away, every port it had is closed.

In the page, a port arriving from the main process (`webContents.postMessage(channel, message, [port])`) becomes a
`MessageChannel` of the page, with one end bound to the id. The app's preload usually passes it on with
`window.postMessage(message, '*', [port])`, which VS Code's `ipcMessagePort.acquire` does. LilyFrame's bridge
carries the transfer list for this (`lilyframe-jsbridge`, `07-window.js`).

### Custom schemes

An Electron page names its own files by the app's scheme, for example `vscode-file://vscode-app/<path>`: the page
itself, its modules, style sheets, fonts, images and fetches. The main process is the authority on that scheme:
- `protocol.registerFileProtocol`'s callback with a path;
- `protocol.handle` answering with `net.fetch` of a `file:` URL.

The window asks the main process which file an address is (`REQUEST {t:'protocol', url}` → `{path}` or `{error}`),
once per address, and loads that file:
- **the page**: `loadURL` resolves it in the main process (`resolvePage`);
- **modules and scripts**: the host's script loader (`files::within_site_granted`);
- **style sheets, images, fonts**: `lilyframe-compiler`'s `site::resolve`, through an authority the host installs
  (`site::set_scheme_files`);
- **fetch**: the host's `fetch`. An address of the app's scheme that names no file is a 404.

A scheme counts as the app's when it is not a web scheme (`http`, `https`, `file`, `data`, `blob`, `about`, `lily`…)
and is longer than one letter, since `C:` is a Windows drive.

### Menus, dialogs, zoom, the title bar

- **Menus** (`lib/electron/menu.cjs`): `Menu.setApplicationMenu` sends the template to every window, and to windows
  still to come in their `INIT`.
  - FrogLight's `desktop.rs` makes it the macOS menu bar. Windows and Linux have none yet: there an app draws its
    menus in its page, as VS Code's custom title bar does.
  - A chosen item comes back as its id and its `click` runs in the main process. Checkboxes and radio groups change
    there.
  - The `quit` role is `app.quit()`, not the system's, so `before-quit` and the windows' `close` handlers run.
  - `appMenu`, `editMenu`, `viewMenu`, `windowMenu` and the other roles are spelled out as Electron does.
- **Dialogs** (`lib/electron/dialog.cjs`): file dialogs are shown by the window's FrogLight (desktop.rs), modal to it.
  With no window, the system's own command is used (macOS `osascript`, Linux `zenity`, Windows PowerShell). Message
  boxes are that command's too.
- **Zoom**: `webContents.setZoomFactor` / `setZoomLevel` and `webFrame`'s zoom go to FrogLight's page zoom.
- **Title bar**: `setTitle` sets the window's title. The title bar options are not applied yet (see
  [Windows](#windows)).

### Lifecycle and quit

The process stays alive until `app.quit()` or `app.exit()`, even with no window, as Electron's does.
- `app.quit()` emits `before-quit` (cancelable), closes each window (each `close` cancelable), emits `will-quit`
  (cancelable) and `quit`, then exits.
- `window-all-closed` is emitted when the last window closes. With no listener, the app quits, as in Electron.
- `app.requestSingleInstanceLock()` answers `true`: there is no lock between processes yet, and `second-instance`,
  `open-file` and `open-url` are never emitted. VS Code does not need them: it keeps a single instance with its own
  socket in the user data folder.

### Utility processes

`utilityProcess.fork(module, args, options)` is a `child_process.fork` of `lib/utility-child.cjs` with the
structured clone (`serialization: 'advanced'`).
- The child has `process.parentPort` and the `electron` module of a utility process: `MessageChannelMain`, `net`,
  `systemPreferences`…
- Messages and MessagePorts cross its channel. A port whose peer is a window's page is relayed by the main process.
- `stdio: 'pipe'`, `env`, `execArgv`, `cwd`, `serviceName`, `exit` and `kill` are supported.

## API coverage

"Real" means it does what Electron's does. "Partial" means it works with the limits listed under
[Not as in Electron](#not-as-in-electron). "Accepted" means it answers as a system without the feature would.

| Module | State |
| --- | --- |
| `app` | Real: lifecycle, quit sequence, paths (`getPath`, `setPath`), name, version, locale, command-line switches, `whenReady`, `focus`, `relaunch` (a new main process). Accepted: the single-instance lock (always granted), badge, Dock menu, jump lists, login items |
| `BrowserWindow`, `BaseWindow` | Real: creation options, bounds, size limits, show and hide, focus, minimize, maximize, full screen, title, close (cancelable), the events. Not yet: `titleBarStyle`, `trafficLightPosition`, `frame: false`, navigation, child windows (see below) |
| `webContents` | Real: `send`, `postMessage`, `ipc`, `loadURL`, `loadFile`, `executeJavaScript`, `insertCSS`, zoom, `getURL`, `getTitle`, `isLoading`, the load events. Accepted: devtools, printing, `capturePage` (an empty image) |
| `ipcMain` / `ipcRenderer` | Real: `send`, `on`, `once`, `invoke`, `handle`, `sendSync`, `postMessage` with ports, `sendTo` |
| `contextBridge` | Partial: `exposeInMainWorld` defines the API on the page's window (no isolated world; see below) |
| `MessageChannelMain`, `MessagePortMain` | Real, across the main process, windows and utility processes |
| `utilityProcess` | Real |
| `protocol` | Real for handlers that answer with a file (`registerFileProtocol`, `protocol.handle` with `net.fetch('file:…')`), and for `registerSchemesAsPrivileged`. Not yet: handlers answering with bytes, a string or a stream |
| `session` | Kept and given back: preloads, permission handlers, `webRequest` listeners, the user agent. Accepted: cookies, cache, proxy (empty answers) |
| `Menu`, `MenuItem` | Real for the application menu and its roles. `Menu.popup` shows nothing (only its events) |
| `dialog` | Real: `showOpenDialog`, `showSaveDialog` (and the sync forms), `showMessageBox`, `showErrorBox`. Partial: no `filters`, at most three message-box buttons |
| `screen` | Real on macOS (`system_profiler`): displays, scale factor, work area. `UNBOUND_ELECTRON_SCREEN` overrides it |
| `shell` | Real: `openExternal`, `openPath`, `showItemInFolder`, `trashItem` (the system's commands) |
| `nativeTheme`, `systemPreferences` | Real: dark mode read from the system (`UNBOUND_ELECTRON_DARK` overrides it), accent colour, user defaults on macOS |
| `clipboard` | Real for text (`pbcopy`/`pbpaste`, PowerShell, `wl-copy`/`xclip`). Other formats are kept in the process |
| `nativeImage` | Images from files and buffers (a PNG's size read), `toPNG` / `toJPEG` of the bytes given, data URLs, empty images; no resizing or conversion |
| `net` | `net.fetch` (`file:` and the network through Node's fetch); `isOnline` is always `true` |
| `safeStorage` | Accepted: `isEncryptionAvailable()` is `false` (VS Code then stores secrets in plain text, as on a Linux desktop without a keyring) |
| `powerMonitor`, `powerSaveBlocker`, `crashReporter`, `contentTracing`, `Notification`, `globalShortcut`, `Tray`, `TouchBar`, `autoUpdater`, `inAppPurchase`, `pushNotifications`, `desktopCapturer`, `ShareMenu` | Accepted |

## Not as in Electron

- **No isolated worlds.** LilyFrame has one realm per page, so `contextIsolation` is emulated, not enforced: the
  preload runs in the page's realm and `contextBridge.exposeInMainWorld` defines the API on the page's `window` as it
  is. A page that does not trust its own scripts gets no protection from it. `nodeIntegration` in a page is not
  supported.
- **A navigation restarts the window's FrogLight.** A second `loadURL` or a `reload` starts a new process for the
  same window. In-page navigation and `window.open` are not routed to the main process yet: no
  `will-navigate`, and `setWindowOpenHandler` decides nothing because nothing asks it.
- **Each window is its own process**, so on macOS each has its own Dock icon and its own menu bar copy.
- **The IPC codec** copies shared references, throws on a cycle, and leaves out functions and symbols inside objects
  (the structured clone throws on them).
- **Custom-scheme handlers** must answer with a file.
- **Dialogs** ignore `filters` and `securityScopedBookmarks`; a message box shows at most three buttons.
- **No Chromium surface**: no devtools, no printing, no `webview` tag, no `BrowserView` / `WebContentsView`
  contents, no `desktopCapturer`, no WebRTC beyond what LilyFrame has.

## Environment

| Variable | Meaning |
| --- | --- |
| `UNBOUND_ELECTRON_FROGLIGHT` | The FrogLight executable. Default: the package's own once installed, else this repository's release build, then the main LillyFrame checkout's |
| `FROG_ENGINE` | The engine library. Default: the package's own once installed, else FrogEngine-CPP's `cmake-build-release` on macOS |
| `FROG_JSBRIDGE` | The JS bridge. Default: the package's own once installed, else this repository's V8 build (`lilyframe-jsbridge` built with `--features v8 --target-dir target/v8`), then the main checkout's V8 build, then QuickJS's. VS Code needs V8's (WebAssembly) and a bridge with the fixes listed under M2 |
| `UNBOUND_ELECTRON_FROGLIGHT_ARGS` | More FrogLight arguments for every window: `--wait 20000 --capture shot.bmp`, `--stats`… |
| `UNBOUND_ELECTRON_QUIET=1` | Only the windows' errors in the output |
| `UNBOUND_ELECTRON_SITE` | The folder the windows serve |
| `UNBOUND_ELECTRON_MAIN` | The main script of an app folder, instead of its `package.json`'s |
| `UNBOUND_ELECTRON_MARK_VERSIONS=0` | Leaves `process.versions.electron` out of the main process |
| `UNBOUND_ELECTRON_VERSION` | The Electron version claimed (43.8.3) |
| `UNBOUND_ELECTRON_LOCALE` | `app.getLocale()` |
| `UNBOUND_ELECTRON_SCREEN` | The display, as `1512x982@2` |
| `UNBOUND_ELECTRON_DARK` | `1` or `0`: dark mode |
| `UNBOUND_ELECTRON_RESOURCES` | `process.resourcesPath` |
| `UNBOUND_ELECTRON_TEST_DIALOG` | Tests only: the paths a file dialog answers (separated as `PATH`'s are), or `cancel` |
| `UNBOUND_ELECTRON_TEST_MESSAGEBOX` | Tests only: the button index a message box answers |
| `VSCOMPILED`, `UNBOUND_VSCODE_ROOT`, `UNBOUND_VSCODE_DATA` | `tools/vscode-desktop.sh`: VS Code's sources, the app root, the scratch data folder |

## Tests

`cd native/unbound-electron && npm test` runs 39 tests (`node --test test/*.test.cjs`):

- `codec`: every type the codec carries, and its refusals;
- `transport`: framing, the token, the private socket folder;
- `ports`: channels in one process, a port given to another, relayed between two, closed when its process goes;
- `menu`: templates, roles, the quit role, checkbox and radio clicks;
- `register`: resolution of `electron` for `require` and `import`, `node:original-fs` behind an app's own hook;
- `utility`: a utility process, its parent port, a port given to it, its exit;
- `hello`: the example app end to end in a real FrogLight window (`UNBOUND_ELECTRON_TEST_DIALOG`). It checks 12 things
  in the page, a menu click and a clean exit.
- `package`:
  - platform names, and how a package's manifest names its native folder;
  - `make-package`'s layout, including another platform's files;
  - its refusal to replace a folder that is not its package;
  - an installed copy finding its own natives, with FrogLight's executable bit restored;
  - a package with no build for this platform, whose error names the platforms it does have;
  - with `FROG=<path to frog>`, the whole loop: `frog publish` to a folder registry, `frog add` in a copy of the
    hello app, and the app run from `.frog/`. Without `FROG`, this test is skipped.

On the Rust side:
- `lilyframe-host`'s `electron` tests: frames, endpoints, the app's schemes, and a window and its main process over
  a socket pair (IPC, `sendSync`, scheme requests asked once);
- `lilyframe-compiler`'s `site` tests: resolution through an installed scheme authority;
- `lilyframe-jsbridge`'s tests:
  - `window_post_message_hands_over_the_ports_it_transfers`;
  - `an_import_map_a_script_inserts_maps_the_imports_after_it`.

## M2: VS Code desktop

### What runs

`tools/vscode-desktop.sh run <folder>` runs VsCompiled (Code - OSS 1.145.2, branch `vscompiled/no-chat`), built from
unchanged sources. The run goes like this:

1. VS Code's `main.js` runs under unbound-electron: node-compile-cache, storage, the CSS development loader
   (500 modules), shared storage, every IPC channel, the update service (disabled), the window's configuration.
2. Its first window opens: a FrogLight process on Metal, `vscode-file://vscode-app/…/workbench.html`. The preload
   runs (`vscode.ipcRenderer`, `vscode.process`, `vscode.context`, `vscode.webFrame`) and the window configuration
   comes from the main process over IPC.
3. The workbench loads its modules (one ES module per source file, in development) and its style sheets (an import map
   of `blob:` modules that add a `<link>` each) over `vscode-file://`, through the main process's protocol handler.
4. `DesktopMain.open` → `Workbench.startup` runs the workbench contributions. The capture shows:
   - the Explorer with the opened folder and its file;
   - the Welcome page ("Code - OSS Dev", Start, Walkthroughs, Recent);
   - the activity bar, the status bar, the Restricted Mode banner (workspace trust, as in VS Code for a new folder),
     and notifications.
5. The local extension host starts as a utility process and activates extensions. The agent host gets its
   MessagePort (main → page → `window.postMessage` with the port) and initializes.

Memory, sampled 45 s after start: see [Memory](#memory).

### Fixed on the way

Each fix is outside VS Code's sources:

| Blocker | Fix |
| --- | --- |
| `ERR_UNKNOWN_BUILTIN_MODULE node:original-fs`: VS Code's bootstrap maps `fs` to Electron's `original-fs` | `register.cjs` serves `node:original-fs` as Node's fs |
| `listen EINVAL`: VS Code's IPC socket in the user data folder exceeded 103 bytes | The scratch data folder lives under `$TMPDIR` (`vscode-desktop.sh`) |
| Shared storage written to `~/.vscode-oss-shared` in spite of `--user-data-dir`: VS Code joins it to `os.homedir()` | `vscode-desktop.sh` runs VS Code portable (`VSCODE_PORTABLE`) with `--shared-data-dir`, both in the scratch folder |
| "Failed to fetch the module vscode-file://…/workbench.desktop.main.js": the renderer loads from `<appRoot>/out/` | `vscode-desktop.sh` builds the output into an app root of its own whose `out/` is the desktop build |
| The same: FrogLight had no loading for an app's own scheme | The window asks its main process for the file (`REQUEST protocol`): host script loader, fetch, compiler resolution |
| `SyntaxError: Unexpected token '.'`: a style sheet parsed as a module, because the import map VS Code inserts by script was ignored | The bridge registers inserted import maps and loads `blob:` and `data:` modules |
| Ports from the main process never reached the workbench: `window.postMessage` dropped its transfer list | The bridge carries the transferred ports as the event's `ports` |

### Open items

These are precise; each says whose it is.

1. **Built-in extensions are not built for the desktop** (a VsCompiled build step, not the runtime). VsCompiled
   compiled them for the web (`extensions/*/dist`); the desktop extension host loads `extensions/*/out`.
   `git-base`, `github-authentication`, `merge-conflict` and `debug-auto-launch` therefore fail with "Cannot find
   module …/out/extension.js".
   - Next step: compile them into the app root, not into VsCompiled's folder, which the web build uses. That means
     `extensions` becomes a real folder there, with `out/` built from the unchanged sources.
2. **VsCompiled's no-chat branch breaks its desktop-only contributions** (VsCompiled's sources, not the runtime).
   - `IChatService.chatModels`, `requestInProgressObs` and `ILanguageModelToolsService.createToolSet` are stubs.
   - Services removed with chat are missing: `missionControlSharingService`, `computerUseSetupService`,
     `ILanguageModelToolsConfirmationService`, `agentHostAdvertisedAuthenticationResolver`, `agentHostByokLmHandler`.
   - Desktop contributions (`electron-browser/*`: canvases, agent sessions, tunnel host, native builtin tools)
     therefore throw at startup. The workbench survives them; the web build never instantiates them.
3. **The title bar draws empty, and the window keeps the system's title bar** (runtime, then FrogLight). VS Code
   asks for `titleBarStyle: 'hidden'` and draws its own title bar. unbound-electron does not apply the title bar options
   yet (see [Windows](#windows)): the window has the system's title bar above VS Code's band, and the band shows
   neither the window title nor the command center. Next step: map the options to FrogLight's app window
   (undecorated, the system's buttons over the page, `app-region` drags), then check what the band is missing.
4. **`window.queryLocalFonts` is missing** (LilyFrame bridge). VS Code catches it ("Failed to query fonts"); its
   font picker has no local fonts.
5. **In-page navigation and `window.open`** are not routed to the main process (runtime and host). VS Code opens
   external links through IPC (`shell.openExternal`), which works, but `will-navigate` and `setWindowOpenHandler`
   are never asked.
6. **`Menu.popup`** shows nothing (runtime and desktop.rs). VS Code uses its own HTML context menus unless
   `window.menuStyle` is `native`; the default (`custom`) does not need it.
7. **One Dock icon and menu bar per window** (design: a process per window). A second VS Code window gets its own
   Dock icon. Fixing it needs one FrogLight process hosting several windows, or the app's main process owning the
   Dock and menu bar.
8. **`capturePage` is empty, `safeStorage` is unavailable, dialog `filters` are ignored** (runtime; see
   [API coverage](#api-coverage)).
9. **The `kerberos` native module does not load** (VsCompiled's `node_modules`: its build links a Linux soname).
   VS Code loads it only for Kerberos proxy authentication. The 12 other native modules load under Node 26.
10. **Each scheme address is one round trip to the main process** (performance). It is cached per window. A module
    graph of thousands of files pays one Unix-socket round trip each on first load. Serving the app root as the
    window's site, with the scheme mapped to it, would remove most of them.
11. **A FrogLight restyle bug, found while building M1** (FrogLight, not this layer). Removing a class whose rule set
    `font-family` (for example `p.x { font-family: inherit }` over `p { font-family: monospace }`) renders the
    initial serif instead of the restored family. A reproduction is in the session notes
    (`froglight-restyle-type-selector-font-repro.html`). `examples/hello` avoids it: its `.idle` state changes only
    the colour.

### Memory

Sampled 45 s after `vscode-desktop.sh run` with a folder open (macOS; RSS from `ps`, footprint from `footprint`):

| Process | RSS | Footprint |
| --- | --- | --- |
| Main process (Node, unbound-electron + VS Code's main) | 71 MB | 61 MB |
| The window (FrogLight: layout, paint, Metal, V8 with the workbench) | 213 MB | 616 MB |
| Four VS Code utility processes (`bootstrap-fork.js`: the extension host, the agent host and its services) | 198 MB | 579 MB |
| The agent host's Copilot runtime (a native child) | 19 MB | 43 MB |
| **Total, 7 processes** | **504 MB** | **1.3 GB** |

Three samples gave 595, 660 and 504 MB of RSS in total. They are not a measurement yet: the machine had 9 GB of
10 GB of swap in use, so RSS is held down by compression and swap, and footprint counts the compressed and swapped
pages.

The first window has not loaded any extension (open item 1), and this is a development build: one module per source
file, inspector ports open on the extension host and the agent host. VsCompiled on the web workbench was ~510 MB in
2 processes; VS Code's desktop ~570–640 MB in 7–8.

## Next steps

1. Build the built-in extensions for the desktop into the app root (open item 1), then exercise the editor: open a
   file, type, search, the terminal (pty host), the SCM view.
2. Route page navigation and `window.open` through the main process (`will-navigate`, `setWindowOpenHandler`,
   `did-create-window`).
3. Apply the title bar options (`titleBarStyle`, `trafficLightPosition`, `frame: false`) through FrogLight's app
   window, then check VS Code's title bar.
4. A production-like bundle (`build/next … --minify`, without `VSCODE_DEV`) to measure memory and startup against
   VsCompiled's web build and VS Code's desktop.
5. Handlers answering with bytes (`protocol.handle` returning a `Response` with a body), for apps that serve generated
   content.
6. Windows and Linux: the design is cross-platform (TCP loopback on Windows, desktop.rs's dialogs there, the
   system commands), but only macOS has been run, and the application menu has no menu bar there yet.
