# Electron API inventory: Code - OSS 1.145.2 desktop (VsCompiled)

The appendix of [electron-compat.md](electron-compat.md): what VS Code's desktop asks of Electron, file by file. unbound-electron's design and status are in that document.

Source tree: `~/RiderProjects/VsCompiled` (branch `vscompiled/main`, upstream base `c4453f8e` = 1.145.2). Every path below is relative to `src/` unless it starts with `build/`, `node_modules/` or `~`. Line numbers come from the tree as it is now.

**Repo state that matters here.**
- The local VsCompiled commits touch only browser/web workbench code. Every `electron-main`, `electron-utility`, `node` and `electron-browser` file is unmodified upstream, so this inventory is upstream 1.145.2.
- `build/next/index.ts` is the exception. It carries two local additions: `--only` (index.ts:64-65, 482-483) and the extension host in the `web` target (index.ts:174). Neither changes the desktop target.
- **No Electron binary is installed.** `.build/electron` is missing (`.build/` holds only `typings/`, `web/`) and so is `node_modules/electron`. Nothing here was run under Electron.

Method:
- `native/unbound-electron/tools/scan-electron-uses.mjs` parses every `import … from 'electron'` and records each `Export.member` use with file:line.
- Event names come from greps for `.on/.once/addListener('…')` and `Event.fromNodeEventEmitter(…, '…')`.
- The key files were then read by hand.
- In the tables, **W** means Windows-only, **L** Linux-only, **M** macOS-only.

---

## 0. Shim checklist (the non-obvious requirements)

| # | Requirement | Where |
|---|---|---|
| 1 | `'electron'` is imported in four styles: 36× named `{ … }`, 9× default `import electron from 'electron'`, 3× default + named, 1× `import * as electron`. The shim must be an ESM module with a **default export object and the same members as named exports**. A CJS file only works if cjs-module-lexer can detect the names (`exports.app = …`). | all electron-main |
| 2 | `mainImpl.ts:7` does `import * as fs from 'original-fs'`. A module named `original-fs` must resolve, for example as a re-export of `node:fs`. | mainImpl.ts:7 |
| 3 | `bootstrap-esm.ts` turns on its ASAR/`fs` hook only if `ELECTRON_RUN_AS_NODE` or `process.versions.electron` is set (bootstrap-esm.ts:42). The hook then maps every ESM `import 'fs'` to **`node:original-fs`** (121-127). Plain Node has no such builtin. Either keep both unset in every VS Code process, or add a `load` hook (via `module.registerHooks` / `--import`) that serves `node:original-fs` as `export * from 'node:fs'` plus a default. When not in dev, the same hook also resolves bare specifiers through `<appRoot>/node_modules.asar` (bootstrap-esm.ts:95-97, 130+), which does not exist in a source tree. | bootstrap-esm.ts:41-211 |
| 4 | The CJS twin of #3 is in `bootstrap-node.ts:79-127` (`_resolveLookupPaths` ASAR patch). Same gate. | bootstrap-node.ts |
| 5 | `process.argv`: `parseMainProcessArgv` drops argv[0] only (argvHelper.ts:65). With `VSCODE_DEV` it also strips the first non-option argument, the "app path" `.` (argvHelper.ts:79-81). Under `node out/main.js …`, argv[1] (`main.js`) would become a file to open in built mode. The shim must rewrite argv to Electron's shape: `[execPath, '.', …args]` in dev, `[execPath, …args]` in built mode. `mainImpl.ts:595` also runs minimist over `process.argv`. | argvHelper.ts:64-81 |
| 6 | The window config is fetched over IPC, not passed in argv. The renderer gets `--vscode-window-config=vscode:<uuid>` through `webPreferences.additionalArguments`, then calls `ipcRenderer.invoke('vscode:<uuid>')`. Main answers with `ipcMain.handle('vscode:<uuid>')`. | windowImpl.ts:787-805, protocolMainService.ts:173-198, preload.ts |
| 7 | `ValidatedIpcMain` drops a message unless: the channel starts with `vscode:`; `event.senderFrame.url` is undefined, `about:blank`, or has host `vscode-app` (or the dev server on localhost); and `senderFrame.parent === null`. The shim must fill `senderFrame.url` and `senderFrame.parent` truthfully. | base/parts/ipc/electron-main/ipcMain.ts:106-148 |
| 8 | Utility processes need **`process.parentPort`** (`on/once('message')` with `e.data` and `e.ports`, `postMessage`) and **MessagePortMain** semantics (`start`, `postMessage`, `close`, `'message'`, `'close'`). `isUtilityProcess` is simply `!!process.parentPort` (base/parts/sandbox/node/electronTypes.ts:75). | §1.9 |
| 9 | Ports only travel **main → renderer** (`webContents.postMessage(channel, nonce, [port])`) and **main ↔ utility**. No renderer ever sends a port to main; `electron-main/ipc.mp.ts:39-58` `connect()` is dead code. | §1.7 |
| 10 | `'electron'` is also imported **inside utility processes**: `net.request` in the shared process (requestService.ts:16, wired at sharedProcessMain.ts:134), and `net.fetch` in the extension host when `http.electronFetch` is on (workbench/api/node/proxyResolver.ts:224). | |
| 11 | The quit and close flow depends on `preventDefault()` working on `'close'`, `'before-quit'` and `'will-quit'`, and on `app.quit()` re-emitting them (§1.10). | lifecycleMainService.ts |
| 12 | `shellEnv` runs `<process.execPath> -p '…JSON.stringify(process.env)…'` in the user's login shell, with `ELECTRON_RUN_AS_NODE=1` (shell/node/shellEnv.ts:103-158). With `process.execPath` = node this works as is. | |
| 13 | `session.defaultSession` and every window API are used only after `app` emits `'ready'`. `mainImpl.ts:178` waits for `app.once('ready')` before importing `vs/code/electron-main/main.js` (mainImpl.ts:247). | |
| 14 | `protocol.registerSchemesAsPrivileged`, `app.commandLine.*`, `app.enableSandbox`, `app.setPath`, `crashReporter.start` and `Menu.setApplicationMenu(null)` are called **before ready**. | mainImpl.ts:48-128 |
| 15 | In dev the window loads `workbench-dev.html` and gets CSS through import maps. The CSS list comes from spawning `rg` (`@vscode/ripgrep`) over the out folder (cssDev/node/cssDevService.ts:35, 49-55). Transpile-mode output **has to** run with `VSCODE_DEV=1` (§4). | |

---

## 1. Main process and utility side

### 1.1 Boot sequence (Electron calls in order)

| Phase | File:line | Electron calls |
|---|---|---|
| `main.ts` | main.ts | `enableNodeCompileCache('main')`, then `import('./mainImpl.js')` (no Electron) |
| bootstrap | bootstrap-esm.ts:16-18 | sets `_VSCODE_PRODUCT_JSON`, `_VSCODE_PACKAGE_JSON`, `_VSCODE_FILE_ROOT = import.meta.dirname` |
| pre-ready | mainImpl.ts:48-50 | `app.enableSandbox()`; `app.commandLine.hasSwitch('no-sandbox' / 'disable-gpu-sandbox')` |
| pre-ready | mainImpl.ts:52-55, 173 (W/L `lang`), 305-395 | `app.commandLine.appendSwitch`: `no-sandbox`, `disable-gpu-sandbox`, `lang`, switches from argv.json, `enable-features`, `disable-features`, `disable-blink-features`, `js-flags`, `xdg-portal-required-version`=`4` (391), `max-active-webgl-contexts`=`32` (395) |
| pre-ready | mainImpl.ts:366/372/379 | `app.commandLine.getSwitchValue('enable-features' / 'disable-features' / 'disable-blink-features')` |
| pre-ready | mainImpl.ts:303 | `app.disableHardwareAcceleration()` (argv.json `disable-hardware-acceleration`) |
| pre-ready | mainImpl.ts:67, 74/76 (L), 84, 106 | `app.setPath('userData', …)`; `app.setDesktopName(…)` (L); `Menu.setApplicationMenu(null)`; `app.setAppLogsPath(…)` (portable only) |
| pre-ready | mainImpl.ts:111-128 | `protocol.registerSchemesAsPrivileged` (§1.5) |
| pre-ready | mainImpl.ts:96-98, 510, 569 | `app.setPath('crashDumps')` and `crashReporter.start({companyName, productName, submitURL, uploadToServer, compress, ignoreSystemCrashHandler})`. **Only** with `--crash-reporter-directory` or argv.json `enable-crash-reporter` |
| pre-ready | mainImpl.ts:149 | `app.getPreferredSystemLanguages()` |
| pre-ready | mainImpl.ts:623, 638-643 | `app.on('open-file')`; `app.on('will-finish-launching')`, which adds `app.on('open-url')`; later `app.removeListener('open-url')`; fills `globalThis.macOpenFiles` and `getOpenUrls` |
| ready | mainImpl.ts:178, 211 | `app.once('ready')`; with `--trace`, `contentTracing.startRecording(opts)` |
| ready | mainImpl.ts:728 | `app.getLocale()` (NLS), then sets `VSCODE_NLS_CONFIG` and `VSCODE_CODE_CACHE_PATH`, then `bootstrapESM()`, then `import('./vs/code/electron-main/main.js')` (247) |
| CodeMain | code/electron-main/main.ts:360 | single instance is a **Node `net` server** on `mainIPCHandle` (no `requestSingleInstanceLock`). On EADDRINUSE it connects as a client and forwards argv. `app.exit(1)` (99); `dialog.showMessageBoxSync` (513) |
| CodeMain services | protocolMainService.ts:55-83 | `session.defaultSession.protocol.registerFileProtocol('vscode-file')`, `protocol.handle('file', → Response.error())`, `protocol.handle('vscode-managed-remote-resource')` |
| CodeApplication ctor | app.ts:281-529 | permission handlers, display-media handler, webRequest hooks, `setCodeCachePath` (§1.6) |
| CodeApplication ctor | app.ts:555-688 | app events (§1.3.1), bootstrap ipcMain channels (§1.7) |
| startup() | app.ts:698-820 | `app.setAppUserModelId` (W, 710); `systemPreferences.get/setUserDefault('NSUseImprovedLayoutPass')` (M, 720-721); `new ElectronIPCServer()` (728); machine id (`@vscode/deviceid`); **shared process `utilityProcess.fork`**; services; channels; protocol URL handlers; `openFirstWindow` → `new BrowserWindow` + `loadURL` |
| after first window | app.ts:1688-1789 | `protocol.handle('vscode-remote-resource')`; `app.runningUnderARM64Translation`; powerMonitor telemetry; `app.getGPULogMessages?` (M, optional); `'network-process-launched'` / `'network-process-gone'` |

### 1.2 Utility-process and node-side imports of `electron`

| File:line | Import | Process |
|---|---|---|
| platform/request/electron-utility/requestService.ts:6,16 | `{ net }`, then `net.request` as the raw request function | main (code/electron-main/main.ts:57) **and** shared process (sharedProcessMain.ts:134) |
| workbench/api/node/proxyResolver.ts:224 | `require('electron').net.fetch` (only when `http.electronFetch` is on) | extension host |
| base/parts/sandbox/node/electronTypes.ts | types only. `isUtilityProcess = !!process.parentPort` (75) | any |
| bootstrap-fork.ts:195 | `process['crashReporter']?.addExtraParameter(…)` (guarded) | utility |
| workbench/api/node/extensionHostProcess.ts:107 | overrides Electron's `process.crash` | extension host |
| `cli.ts`, `bootstrap-cli.ts`, `bootstrap-node.ts`, `bootstrap-meta.ts`, `vs/code/node/**` | **no** electron import | |

### 1.3 Members used, grouped by export

#### 1.3.1 `app`

**Methods and properties**

| Member | File:line (representative) | Notes |
|---|---|---|
| `enableSandbox()` | mainImpl.ts:48 | pre-ready |
| `commandLine.hasSwitch / appendSwitch / getSwitchValue` | mainImpl.ts:49-395; utilityProcess.ts:250 (`js-flags`); encryptionMainService.ts:27 (`password-store`) | |
| `disableHardwareAcceleration()` | mainImpl.ts:303 | |
| `setPath('userData' / 'crashDumps')`, `getPath` | mainImpl.ts:67, 510; updateService.win32.ts:120, 155, 188 (W) | |
| `setDesktopName` | mainImpl.ts:74/76 | L |
| `setAppLogsPath` | mainImpl.ts:106 | portable only |
| `getPreferredSystemLanguages()`, `getLocale()` | mainImpl.ts:149, 728 | |
| `exit(code)` | mainImpl.ts:495/503; code/electron-main/main.ts:99; lifecycleMainService.ts:755 | |
| `quit()` | lifecycleMainService.ts:309, 341, 663 | must re-run `before-quit` → `window-all-closed`/`will-quit` (§1.10) |
| `relaunch({args})` | lifecycleMainService.ts:701 | |
| `focus({steal:true})` | windowImpl.ts:430 (M); launchMainService.ts:63 | |
| `isHidden()` | windowImpl.ts:426 | M |
| `dock.setMenu`, `dock.bounce('informational')` | menubar.ts:297; windowImpl.ts:456 | M (`app.dock` is undefined elsewhere) |
| `setBadgeCount` | windowImpl.ts:136-140 | |
| `setAppUserModelId` | app.ts:710 | W |
| `setAsDefaultProtocolClient(protocol, execPath, args)` | electronUrlListener.ts:57 | W (and L) |
| `addRecentDocument`, `clearRecentDocuments` | workspacesHistoryMainService.ts:117, 576-577, 195, 528 | |
| `getJumpListSettings`, `setJumpList` | workspacesHistoryMainService.ts:424, 478 | W |
| `getFileIcon(path)` | nativeHostMainService.ts:712 | file drag (`webContents.startDrag`) |
| `getAppMetrics()` | electronAgentHostStarter.ts:293 | |
| `getGPUFeatureStatus()` | diagnosticsMainService.ts:113; gpuProcessMainService.ts:55 | |
| `getGPULogMessages?()` | app.ts:1744 | M, optional (feature-tested) |
| `accessibilitySupportEnabled` (prop), `isAccessibilitySupportEnabled()` | windowsMainService.ts:1592; diagnosticsMainService.ts:112; windowImpl.ts:1423 | |
| `runningUnderARM64Translation` | app.ts:1701; nativeHostMainService.ts:910 | |
| `setProxy(cfg)`, `resolveProxy(url)` | windowImpl.ts:1243; nativeHostMainService.ts:1245 | |
| `addListener / on / once / removeListener` | lifecycleMainService.ts:298-337, 704-710; mainImpl.ts:643 | |

**Events**

| Event | File:line |
|---|---|
| `ready` (once) | mainImpl.ts:178 |
| `will-finish-launching` | mainImpl.ts:638 |
| `open-url` | mainImpl.ts:639; electronUrlListener.ts:62 (M) |
| `open-file` (`preventDefault`) | mainImpl.ts:623; app.ts:622 (M) |
| `accessibility-support-changed` | app.ts:555 |
| `activate` (`hasVisibleWindows`) | app.ts:560 (M) |
| `web-contents-created` | app.ts:573 |
| `new-window-for-tab` | app.ts:652 (M) |
| `browser-window-created` | auxiliaryWindowsMainService.ts:58 |
| `browser-window-blur` / `browser-window-focus` | nativeHostMainService.ts:122-134; windowsStateHandler.ts:83 |
| `before-quit` | lifecycleMainService.ts:298 |
| `window-all-closed` | lifecycleMainService.ts:312 |
| `will-quit` (once, `preventDefault`) | lifecycleMainService.ts:316 |
| `quit` (once) | lifecycleMainService.ts:704 |
| `child-process-gone` (`details.type`, `name`, `reason`, `exitCode`) | utilityProcess.ts:345; gpuProcessMainService.ts:44 |
| `gpu-info-update` | gpuProcessMainService.ts:43 |
| `login` (proxy auth: `preventDefault`, callback) | native/electron-main/auth.ts:64 |
| `network-process-launched` / `network-process-gone` (not in typings; cast) | app.ts:1783/1789 |

`app.handleProtocolUrl` (app.ts:857) is CodeApplication's own method, not Electron.

#### 1.3.2 `BrowserWindow`

**Static methods:**
- `getAllWindows()`: windows.ts:459, app.ts:316
- `getFocusedWindow()`: menubar.ts:258, 429, 746; nativeHostMainService.ts:1424
- `fromId(id)`: nativeHostMainService.ts:1337, 1371
- `fromWebContents(wc)`: windowsMainService.ts:1834, auxiliaryWindow.ts:87

**Constructor options.** `defaultBrowserWindowOptions` is at windows.ts:134-270. windowImpl.ts:787-805 adds the extra webPreferences.

| Option | Value / condition |
|---|---|
| `backgroundColor`, `minWidth`, `minHeight`, `title`, `x`, `y`, `width`, `height` | from window state and theme |
| `show` | `false` if maximized or fullscreen (shown later) |
| `experimentalDarkMode` | `true` |
| `webPreferences.preload` | `<out>/vs/base/parts/sandbox/electron-browser/preload.js` (aux windows: `preload-aux.js`, auxiliaryWindowsMainService.ts:98) |
| `webPreferences.additionalArguments` | `['--vscode-window-config=vscode:<uuid>']` |
| `webPreferences.v8CacheOptions` | `'bypassHeatCheck'` if code cache is on, else `'none'` |
| `webPreferences.sandbox` | `true` |
| `webPreferences.spellcheck` | `false` |
| `webPreferences.zoomFactor` | from `window.zoomLevel` |
| `webPreferences.autoplayPolicy` | `'user-gesture-required'` |
| `webPreferences.enableBlinkFeatures` | `'HighlightAPI'` |
| `webPreferences.enableDeprecatedPaste` | `true` |
| `webPreferences.backgroundThrottling` | `false` for sessions windows and when the override is set |
| `accentColor` | W |
| `icon` | L: `resources/linux/code.png`; W in dev |
| `acceptFirstMouse` | M |
| `fullscreen: false` / `fullscreenable: false` | when native fullscreen is disabled |
| `tabbingIdentifier` | M native tabs |
| `titleBarStyle: 'hidden'` (+ `frame: false` on W/L) | custom title bar |
| `titleBarOverlay` | M: `true`; W/L: `{height: 29, color, symbolColor}` |
| overrides | `alwaysOnTop`, frameless, `transparent`, `resizable: false` |

Child windows also come from `new BrowserWindow` in nativeHostMainService.ts:1314 (chrome://gpu, chrome://tracing, `paintWhenInitiallyHidden`) and in webContentExtractorService.ts:50 (offscreen page loader). Aux windows are created by Chromium (`window.open('about:blank')`). Main approves them in `setWindowOpenHandler` and returns `{action:'allow', overrideBrowserWindowOptions}` (app.ts:595-603).

**Instance methods**

| Group | Members (file:line) |
|---|---|
| geometry | `getPosition` (windowImpl.ts:193), `getSize` (194), `getBounds`, `getNormalBounds` (1525), `setBounds` (292, 329), `setSize` (nativeHostMainService.ts:522), `getMinimumSize` / `setMinimumSize` (nativeHostMainService.ts:514/519) |
| state | `maximize` (windowImpl.ts:344), `unmaximize`, `minimize`, `restore` (471), `isMaximized` (1382), `isMinimized` (470), `isVisible` (1329), `isFocused`, `isAlwaysOnTop` / `setAlwaysOnTop` (nativeHostMainService.ts:438-448), `moveTop` (433), `isDestroyed` (windowImpl.ts:451) |
| show / close | `show` (352, 428, 1330), `focus` (474, 480), `close` (1657), `destroy` (1180), `loadURL` (1319) |
| fullscreen | `setFullScreen` (643), `isFullScreen` (577), `setSimpleFullScreen` (586, 652), `isSimpleFullScreen` (578) |
| title bar | `setTitle` (1286), `getTitle` (nativeHostMainService.ts:277), `setTitleBarOverlay` (519, W/L), `setWindowButtonPosition` (528, M), `setSheetOffset` (228, M), `setAccentColor` (nativeHostMainService.ts:501, W) |
| macOS document / tabs | `setRepresentedFilename` (360), `getRepresentedFilename` (368), `setDocumentEdited` (378), `isDocumentEdited` (386), `addTabbedWindow` (1266), `setTouchBar` (1713) |
| menu bar (W/L) | `setMenuBarVisibility` (1622-1632), `autoHideMenuBar` property (1623-1633), `setMenu` (menubar.ts:403) |
| misc | `flashFrame` (448/452, W/L), `setOverlayIcon` (400, W), `getNativeWindowHandle` (1377; sent to the renderer as `handle`), `id`, `webContents` |

**Events**

| Event | File:line |
|---|---|
| `close` (`preventDefault`) | lifecycleMainService.ts:432 (main), 482 (aux); extensionHostDebugIpc.ts:155, 208 |
| `closed` | windowImpl.ts:211; lifecycleMainService.ts:460, 501, 742; utilityProcess.ts:513; auxiliaryWindowsMainService.ts:79 |
| `maximize` / `unmaximize` | windowImpl.ts:191/202; auxiliaryWindow.ts:119 |
| `focus` | windowImpl.ts:216 |
| `enter-full-screen` / `leave-full-screen` | windowImpl.ts:221/222; nativeHostMainService.ts:455 |
| `always-on-top-changed` | windowImpl.ts:223 |
| `system-context-menu` (`preventDefault`, point) | windowImpl.ts:243 (W/L) |
| `unresponsive` / `responsive` | windowImpl.ts:901/902 |
| `swipe` | windowImpl.ts:1251 (M) |
| `ready-to-show` | nativeHostMainService.ts:1318 (gpu/tracing child windows) |

#### 1.3.3 `webContents` (instances and the module)

| Kind | Members (file:line) |
|---|---|
| module | `webContents.fromId(id)` (nativeHostMainService.ts:1715; webviewMainService.ts:48; browserView.ts:1120), `webContents.fromFrame` (browserSessionPermissions.ts:452, integrated browser) |
| props | `id`, `session`, `mainFrame`, `opener` (`.url`, app.ts:576), `debugger` (windowProfiling.ts:24-42; extensionHostDebugIpc.ts:128), `devToolsWebContents` (menubar.ts:753) |
| messaging | `send(channel, …)` (windowImpl.ts:1680; ipc.electron.ts), `postMessage(channel, msg, [ports])` (utilityProcess.ts:495; sharedProcess.ts), `ipc` (browserView.ts:481) |
| devtools | `openDevTools({mode, activate})` (windowImpl.ts:263, 1332), `toggleDevTools()` (app.ts:683; nativeHostMainService.ts:1293), `isDevToolsOpened()` (windowImpl.ts:1054), `isDevToolsFocused()` (menubar.ts:752) |
| misc | `focus`, `isFocused` (menubar.ts:758), `isDestroyed`, `reload` (app.ts:686), `getOSProcessId()` (windowImpl.ts:1791), `setBackgroundThrottling` (nativeHostMainService.ts:538), `capturePage` (988), `startDrag` (713), `paste` (1099), `executeJavaScript` (1360), `isOffscreen` (windows.ts:459), `setIgnoreMenuShortcuts` (webviewMainService.ts:38), `setWindowOpenHandler` (app.ts:595), `removeAllListeners('devtools-reload-page')` (windowsMainService.ts:1643), `mainFrame.collectJavaScriptCallStack()` (windowImpl.ts:1763) |
| session | `session.webRequest.onBeforeSendHeaders({urls}, …)` (windowImpl.ts:958), `session.setProxy` (1242), `session.resolveProxy` (nativeHostMainService.ts:1245), `session.on('will-download')` (webPageLoader.ts:108) |
| `debugger` | `attach`, `sendCommand`, `detach`, `on('message')` (windowProfiling.ts; extensionHostDebugIpc.ts:128-159; webPageLoader.ts:88) |

**Events**

| Event | File:line |
|---|---|
| `did-finish-load` | windowImpl.ts:914; nativeHostMainService.ts:1355 |
| `did-fail-load` | windowImpl.ts:904 |
| `render-process-gone` | windowImpl.ts:903 |
| `will-prevent-unload` (`preventDefault`) | windowImpl.ts:911 |
| `will-navigate` (`preventDefault`) | app.ts:583 (every webContents) |
| `did-create-window` (`(window, details)`, `details.options`) | auxiliaryWindowsMainService.ts:71 |
| `devtools-reload-page` | windowsMainService.ts:1644 |
| `ipc-message` | native/electron-main/auth.ts:269/304 |
| `destroyed` | electronAgentHostStarter.ts:413 (on `event.sender`) |
| `did-start-loading`, `will-frame-navigate`, `will-redirect`, `select-client-certificate` | webPageLoader.ts:91-97 (web content extractor only) |

`WebFrameMain` members: `url`, `parent`, `processId`, `isDestroyed()` (app.ts:425-460, webRequest filter); `framesInSubtree`, `name`, `findInFrame`/`stopFindInFrame` (feature-tested) and `on('found-in-frame')` (webviewMainService.ts:63-108); `collectJavaScriptCallStack()`.

#### 1.3.4 `session`

| Member | File:line |
|---|---|
| `defaultSession.setPermissionRequestHandler((wc, permission, cb, details))` | app.ts:281 |
| `defaultSession.setPermissionCheckHandler((wc, permission, origin, details))` | app.ts:291 |
| `defaultSession.setDisplayMediaRequestHandler((request, cb))` with `request.frame`, `desktopCapturer.getSources`, `screen.getAllDisplays/getDisplayNearestPoint`, `win.getBounds` | app.ts:313-345 |
| `defaultSession.webRequest.onBeforeRequest / onHeadersReceived` | app.ts:425, 468, 497 (§1.6) |
| `defaultSession.setCodeCachePath` (if present) | app.ts:522-529 |
| `defaultSession.protocol.registerFileProtocol / unregisterProtocol / handle` | protocolMainService.ts:55, 62, 83, 87 |
| `session.fromPartition`, `session.fromPath` | browserSession.ts:137-215 (integrated browser only) |

#### 1.3.5 `protocol` (module-level)

| Member | File:line |
|---|---|
| `registerSchemesAsPrivileged` | mainImpl.ts:111 |
| `handle('file', () => Response.error())` / `unhandle` | protocolMainService.ts:58/63 |
| `handle/unhandle('vscode-webview', handler)` (Fetch `Request` → `Response`) | webviewProtocolProvider.ts:26/30 |
| `handle/unhandle('vscode-remote-resource')` | app.ts:1688/1689 |

#### 1.3.6 `ipcMain`, `IpcMainEvent`, `IpcMainInvokeEvent`

Only `ValidatedIpcMain` touches `electron.ipcMain`:
- `on` (36), `once` (46), `handle` (72), `removeHandler` (87), `removeListener` (99), all in base/parts/ipc/electron-main/ipcMain.ts.

The event fields read:
- `event.sender`: `id`, `send`, `postMessage`, `isDestroyed`, `toggleDevTools`, `openDevTools`, `reload`, `once('destroyed')`
- `event.senderFrame`: `url`, `parent`
- `event.ports`: `MessagePortMain[]`

Channels are in §1.7.

#### 1.3.7 `MessageChannelMain` / `MessagePortMain` / `utilityProcess`

| Member | File:line |
|---|---|
| `new MessageChannelMain()` → `{port1, port2}` | utilityProcess.ts:398 |
| `MessagePortMain.start / postMessage(buf) / close / addListener('message', e => e.data) / removeListener / on('close')` | base/parts/ipc/electron-main/ipc.mp.ts; node/ipc.mp.ts |
| `utilityProcess.fork(modulePath, args, {serviceName, env, execArgv, allowLoadingUnsignedLibraries, respondToAuthRequestsFromMainProcess, stdio:'pipe'})` | utilityProcess.ts:261 |
| child: `pid`, `stdout/stderr.on('data')` (309/315), `on('spawn')` (322), `on('exit', code)` (334), `on('message')` (319), `postMessage(msg, [ports])`, `kill()` | utilityProcess.ts |

#### 1.3.8 Other modules

| Export | Members (file:line) |
|---|---|
| `screen` | events `display-added`, `display-removed`, `display-metrics-changed` (app.ts:305-311, `on`/`off`; nativeHostMainService.ts:170-177; windowImpl.ts:281); `getAllDisplays` (windows.ts:290; windowImpl.ts:313, 1550; windowsStateHandler.ts:345), `getPrimaryDisplay` (window.ts:166; windowsStateHandler.ts:368), `getDisplayMatching` (windows.ts:391; windowImpl.ts:1476), `getDisplayNearestPoint` (app.ts:322; nativeHostMainService.ts:406), `getCursorScreenPoint` (nativeHostMainService.ts:405), `screenToDipPoint` (windowImpl.ts:245, W) |
| `nativeTheme` | `on('updated')`, `themeSource` (get/set `'system'/'dark'/'light'`), `shouldUseDarkColors`, `shouldUseHighContrastColors`, `shouldUseInvertedColorScheme`, `shouldUseDarkColorsForSystemIntegratedUI` (log only), themeMainServiceImpl.ts:98-166 |
| `Menu` / `MenuItem` | `new Menu()`, `menu.append`, `menu.popup({x, y, positioningItem, callback})` (contextmenu.ts:14), `Menu.setApplicationMenu` (menubar.ts:399), `Menu.getApplicationMenu` (266), `Menu.sendActionToFirstResponder('undo:'/'redo:'/'selectAll:'…)` (menubar.ts:724-734; nativeHostMainService.ts:1150-1166, M), `new MenuItem({label, type, accelerator, checked, enabled, submenu, role, click})` (menubar.ts; contextmenu.ts:40-60) |
| `dialog` | `showMessageBox(win?, opts)` (dialogMainService.ts:159/161), `showOpenDialog` (235/237), `showSaveDialog` (185/187), `showMessageBoxSync` (code/electron-main/main.ts:513) |
| `shell` | `openExternal` (nativeHostMainService.ts:790; windowsMainService.ts:1296), `showItemInFolder` (703), `trashItem` (823; diskFileSystemProviderServer.ts:49) |
| `clipboard` | `readText`, `writeText`, `readImage().toPNG()`, `writeImage`, `readFindText` / `writeFindText` (M), `readBuffer` / `writeBuffer`, `has`, `write` (nativeHostMainService.ts:1091-1131; browserViewMainService.ts:626) |
| `nativeImage` | `createFromDataURL` (windowImpl.ts:402, W overlay icon), `createFromPath` (1738, Touch Bar), `createFromBuffer` (nativeHostMainService.ts:1107) |
| `powerMonitor` | `getSystemIdleState(60)`, `getSystemIdleTime`, `getCurrentThermalState`, `isOnBatteryPower` (app.ts:1725-1728; nativeHostMainService.ts:1669-1681); events `suspend`, `resume`, `on-ac`, `on-battery`, `thermal-state-change`, `speed-limit-change`, `shutdown`, `lock-screen`, `unlock-screen` (nativeHostMainService.ts:137-163; app.ts:1731/1735) |
| `powerSaveBlocker` | `start`, `stop`, `isStarted` (nativeHostMainService.ts:1685-1693) |
| `systemPreferences` | `getUserDefault` / `setUserDefault` (app.ts:720-721, M), `getMediaAccessStatus` (nativeHostMainService.ts:832-848, M), `subscribeNotification` / `subscribeWorkspaceNotification` / `unsubscribe*` (electronAgentHostStarter.ts:122-132, M) |
| `globalShortcut` | `register`, `unregister`, `isRegistered` (globalKeybindingsMainService.ts, injected at app.ts:1271) |
| `desktopCapturer` | `getSources({types, thumbnailSize})` (app.ts:329/338; nativeHostMainService.ts:847) |
| `contentTracing` | `startRecording` (mainImpl.ts:211; nativeHostMainService.ts:1388/1400), `stopRecording` (1416), `enableHeapProfiling` (1387) |
| `crashReporter` | `start` (mainImpl.ts:569); `process.crashReporter.addExtraParameter` in utility processes (bootstrap-fork.ts:195) |
| `Notification` | `Notification.isSupported()` (nativeHostMainService.ts:1453), `new Notification({title, body, silent, actions})`, `show`, `close`, `removeAllListeners`, events `click`, `action`, `close`, `failed` (1460-1499) |
| `net` | `request` (requestService.ts:16), `fetch` (nativeHostMainService.ts:1003-1055; remoteResourceProtocol.ts:15; ext host proxyResolver.ts:224), `isOnline` (electronAgentHostStarter.ts:46) |
| `safeStorage` | `encryptString`, `decryptString`, `isEncryptionAvailable`, `getSelectedStorageBackend?` (L), `setUsePlainTextEncryption?` (L) (encryptionMainService.ts:29-106) |
| `autoUpdater` | `setFeedURL` (updateService.darwin.ts:102), `checkForUpdates` (135, 203), `quitAndInstall` (208); events `error`, `checking-for-update`, `update-not-available`, `update-available`, `update-downloaded` (25-30), M. Not active without `product.updateUrl` |
| `TouchBar` | `new TouchBar({items})`, `new TouchBar.TouchBarSegmentedControl({segments, mode, segmentStyle, change})` (windowImpl.ts:1713-1722, M) |
| `WebContentsView` | `new WebContentsView(…)` (browserView.ts:160). The integrated browser only; `browserView*.ts` also uses `navigationHistory`, `getTitle`, `getURL`, `isLoading`, `isCrashed`, and many `webContents.on(…)` events. Optional feature |

### 1.4 `process` extensions Electron adds that VS Code reads

| Member | File:line | Where |
|---|---|---|
| `process.versions.electron` | abstractUpdateService.ts:66 (UA string); agentHost appNodeModules.ts:11; agentHostSandboxEngine.ts:70; debugAdapter.ts:280; dialogs/electron-browser/dialog.ts:34 (About box); platform.ts:64 (`isElectron`) | all |
| `process.parentPort` | node/ipc.mp.ts; sharedProcessMain.ts:184, 628-644; extensionHostProcess.ts:202; electronTypes.ts:75 | utility |
| `process.crashReporter` | bootstrap-fork.ts:195 (guarded) | utility |
| `process.crash` (overridden) | extensionHostProcess.ts:107 | extension host |
| `process._debugProcess(pid)` | utilityProcess.ts (inspect) | main (also exists in Node) |
| `process.getProcessMemoryInfo()` | preload.ts (`vscode.process.getProcessMemoryInfo`) | renderer |
| `process.type === 'renderer'` | platform.ts:65; preload sets `type:'renderer'` | renderer |

### 1.5 Schemes

`protocol.registerSchemesAsPrivileged` at mainImpl.ts:111-128:

| Scheme | standard | secure | supportFetchAPI | corsEnabled | allowServiceWorkers | codeCache | Handler |
|---|---|---|---|---|---|---|---|
| `vscode-webview` | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | `protocol.handle` (webviewProtocolProvider.ts:26) |
| `vscode-file` | ✓ | ✓ | ✓ | ✓ | | ✓ | `defaultSession.protocol.registerFileProtocol` (protocolMainService.ts:55) |
| `vscode-remote-resource` | | ✓ | ✓ | ✓ | | | `protocol.handle` (app.ts:1688) |
| `vscode-managed-remote-resource` | | ✓ | ✓ | ✓ | | | `defaultSession.protocol.handle` (protocolMainService.ts:83) |
| `file` | – | – | – | – | – | – | **blocked**: `protocol.handle('file', → Response.error())` (protocolMainService.ts:58) |

How `vscode-file` is served (protocolMainService.ts):
- URL form: `vscode-file://vscode-app/<absolute path>`. `VSCODE_AUTHORITY = 'vscode-app'` is defined at base/common/network.ts:295.
- The handler calls `callback({path, headers})`, or `{error: -3}` when the path is outside a valid root.
- Valid roots: `appRoot`, `extensionsPath`, `globalStorageHome`, `workspaceStorageHome`.
- Extensions allowed outside the roots: `svg`, `png`, `jpg`, `jpeg`, `gif`, `bmp`, `webp`, `mp4`, `otf`, `ttf`.
- Headers: COOP/COEP when cross-origin isolated, Cache-Control when not built, and a Document-Policy on `workbench.html`.

### 1.6 `session.defaultSession.webRequest` hooks

| Hook | File:line | Behaviour |
|---|---|---|
| `onBeforeRequest(cb)` | app.ts:425 | Reads `details.url`, `details.frame` (`isDestroyed`, `url`, `parent`, `processId`), `details.resourceType`. Cancels `vscode-webview:`, `vscode-file:` and `vscode-managed-remote-resource:` requests from frames that are not allowed, and blocks SVG images that are not from trusted schemes. |
| `onHeadersReceived(cb)` | app.ts:468 | Forces `Content-Type: image/svg+xml` for SVG responses. |
| `onHeadersReceived(cb)` | app.ts:497 | CORS headers for the prss CDN. |
| `webContents.session.webRequest.onBeforeSendHeaders({urls}, cb)` | windowImpl.ts:958 | Adds marketplace headers for `*.vsassets.io` and the gallery host. |

### 1.7 IPC channels

Transport (base/parts/ipc). The handshake:
- The renderer opens with `ipcRenderer.send('vscode:hello')` (electron-browser/ipc.electron.ts:23).
- Main keys the client by `event.sender.id` (electron-main/ipc.electron.ts:34).
- Both directions then use `'vscode:message'` with a `Buffer`/`Uint8Array` payload (common/ipc.electron.ts:25; electron-main/ipc.electron.ts:48).
- Shutdown is `'vscode:disconnect'` (common/ipc.electron.ts:32; electron-main/ipc.electron.ts:49).

Every service call, including `nativeHost.notifyReady()`, which runs `window.setReady()` (nativeHostMainService.ts:1181), goes through this binary RPC. **A shim only has to carry the bytes.**

**Renderer → main** (`validatedIpcMain`)

| Channel | Kind | File:line |
|---|---|---|
| `vscode:hello`, `vscode:message`, `vscode:disconnect` | on | electron-main/ipc.electron.ts:34-49 |
| `vscode:<uuid>` (window config) | handle | protocolMainService.ts:185 |
| `vscode:fetchShellEnv` | handle | app.ts:658 |
| `vscode:toggleDevTools` → `event.sender.toggleDevTools()` | on | app.ts:683 |
| `vscode:openDevTools` → `openDevTools()` | on | app.ts:684 |
| `vscode:reloadWindow` → `reload()` | on | app.ts:686 |
| `vscode:notifyZoomLevel` | handle | app.ts:688 |
| `vscode:registerAuxiliaryWindow` (returns `sender.id`) | handle | auxiliaryWindowsMainService.ts:83 |
| `vscode:contextmenu` (`id, items, onClickChannel, options`) | on | contextmenu.ts:11 |
| `vscode:createSharedProcessChannelConnection`, `vscode:createSharedProcessRawConnection` | on | sharedProcess.ts:53/56 |
| `vscode:createPtyHostMessageChannel` | on | electronPtyHostStarter.ts:44 |
| `vscode:createAgentHostMessageChannel`, plus the OTel policy / restart channels | on | electronAgentHostStarter.ts:97-113 |
| unload reply channels `vscode:ok<N>`, `vscode:cancel<N>`, `vscode:reply<N>` | on/once | lifecycleMainService.ts:600-612 |
| diagnostics reply channel | once | diagnosticsMainService.ts:61 |

**Main → renderer** (`webContents.send`):
- Lifecycle: `vscode:onBeforeUnload` and `vscode:onWillUnload` (lifecycleMainService.ts:603/614).
- Fullscreen: `vscode:enterFullScreen` and `vscode:leaveFullScreen` (windowImpl.ts:939/943).
- Workspace: `vscode:openFiles` and `vscode:addRemoveFolders` (windowsMainService.ts:741/766).
- Notices to show:
  - `vscode:showInfoMessage` (windowImpl.ts:1599)
  - `vscode:showArgvParseWarning` (app.ts:1873)
  - `vscode:showResolveShellEnvError` (app.ts:1822)
  - `vscode:showTranslatedBuildWarning` (app.ts:1702)
  - `vscode:reportSharedProcessCrash` (app.ts:1199)
  - `vscode:showCredentialsError`
- Actions: `vscode:runAction` and `vscode:runKeybinding` (menubar.ts:807/810).
- State and dialogs:
  - `vscode:accessibilitySupportChanged` (app.ts:556)
  - `vscode:disablePromptForProtocolHandling` (app.ts:1006)
  - `vscode:openProxyAuthenticationDialog` (auth.ts:262)
  - `vscode:configureAllowedUNCHost` (W, windowsMainService.ts:1287)
- Chat: `vscode:handleChatRequest` (windowsMainService.ts:536) and `vscode:openChatSession` (app.ts:1166).
- Diagnostics: `vscode:getDiagnosticInfo` (diagnosticsMainService.ts:59).
- Onboarding: `vscode:runOnboardingTryout` and `vscode:cancelOnboardingTryout`.
- Context menu: the `onClickChannel` (item index, `-1` on close) and `vscode:onCloseContextMenu` (electron-main/contextmenu.ts:24-25, 62).

**Main → renderer with a MessagePort** (`webContents.postMessage(responseChannel, nonce, [port])`):
- `vscode:createSharedProcessChannelConnectionResult` and `…RawConnectionResult` (sharedProcess.ts)
- `vscode:createPtyHostMessageChannelResult` (electronPtyHostStarter.ts:124)
- `vscode:createAgentHostMessageChannelResult` (electronAgentHostStarter.ts:377)
- `vscode:createUtilityProcessWorkerMessageChannelResult` and `vscode:startExtensionHostMessagePortResult` (utilityProcess.ts:495, WindowUtilityProcess)

In the renderer, the preload's `ipcMessagePort.acquire(responseChannel, nonce)` re-posts the port to the page with `window.postMessage(nonce, '*', e.ports)`. The page code (electron-browser/ipc.mp.ts) waits for a `message` event with `e.source === window` and `e.data === nonce`.

**How the window config is delivered:**
- `createIPCObjectUrl()` (protocolMainService.ts:173-198) registers `validatedIpcMain.handle('vscode:<uuid>', () => obj)`.
- The window gets `--vscode-window-config=vscode:<uuid>` through `additionalArguments` (windowImpl.ts:789).
- `updateConfiguration` fills in `handle` (from `getNativeWindowHandle`), `fullscreen`, `maximized`, `partsSplash`, `zoomLevel` and `perfMarks`, then calls `configObjectUrl.update()` before every `loadURL`.
- The renderer fetches the config with `ipcRenderer.invoke(channel)` (preload.ts).

### 1.8 Lifecycle and quit semantics to reproduce

| Step | File:line |
|---|---|
| `app.addListener('before-quit')` sets "quit requested" | lifecycleMainService.ts:298 |
| `app.addListener('window-all-closed')` → `app.quit()` | lifecycleMainService.ts:309-312 |
| `app.once('will-quit', e => { e.preventDefault(); …await shutdown…; app.quit(); })`. **The second `quit()` must actually exit.** | lifecycleMainService.ts:316-343 |
| window `'close'` → `e.preventDefault()`, then `vscode:onBeforeUnload` (ok/cancel channels) and `vscode:onWillUnload` (reply channel), then `win.close()` again | lifecycleMainService.ts:432-460, 583-614 |
| `relaunch`: `app.once('quit', () => app.relaunch({args}))` | lifecycleMainService.ts:701-710 |
| `kill`: `window.once('closed')`, `window.destroy()`, `app.exit(code)` | lifecycleMainService.ts:742-755 |

### 1.9 Utility processes (`utilityProcess.fork`)

The only fork site is utilityProcess.ts:261. The module path is always `<out>/bootstrap-fork.js`.

The child's env carries:
- `VSCODE_ESM_ENTRYPOINT` (the module below)
- `VSCODE_PARENT_PID`
- `VSCODE_CRASH_REPORTER_PROCESS_TYPE`
- `VSCODE_PIPE_LOGGING` / `VSCODE_VERBOSE_LOGGING` / `VSCODE_HANDLES_UNCAUGHT_ERRORS`, as each case needs
- `NODE_UNC_*` (W)

bootstrap-fork.ts then runs `await import(\`./${VSCODE_ESM_ENTRYPOINT}.js\`)` (236).

| Entry point (`VSCODE_ESM_ENTRYPOINT`) | Started by | Renderer channel |
|---|---|---|
| `vs/code/electron-utility/sharedProcess/sharedProcessMain` (type `shared-process`, `respondToAuthRequestsFromMainProcess`). Config via `parentPort` message; lifecycle messages `ipcReady`, `initDone`, `exit` | sharedProcess.ts:174 | `vscode:createSharedProcess{Channel,Raw}Connection` |
| `vs/platform/terminal/node/ptyHostMain` | electronPtyHostStarter.ts:62 | `vscode:createPtyHostMessageChannel` |
| `vs/workbench/api/node/extensionHostProcess` (type `extensionHost`, `allowLoadingUnsignedLibraries`, window-bound). Sets `ELECTRON_RUN_AS_NODE=1` for its children (118); `parentPort.on('message')` (202) | extensionHostStarter.ts:118 | `vscode:startExtensionHostMessagePortResult` |
| `vs/platform/agentHost/node/agentHostMain` (lazy) | electronAgentHostStarter.ts:209 | `vscode:createAgentHostMessageChannel` |
| `vs/platform/files/node/watcher/watcherMain` (worker) | utilityProcessWorkerMainService.ts:132, requested by renderer watcherClient.ts:37 | `…UtilityProcessWorkerMessageChannelResult` |
| `vs/platform/localTranscription/node/localTranscriptionMain` (worker) | same, localTranscriptionService.ts:77 | same |

The child side:
- A `Server` (base/parts/ipc/node/ipc.mp.ts) takes the port from `process.parentPort.on('message', e => e.ports.at(0))`.
- It then calls `port.start()` and exchanges `port.on('message', e => e.data)` / `port.postMessage(buffer)`, ending with `port.close()` / the `'close'` event.

Main tracks the child through:
- `child.on('spawn' | 'exit' | 'message')` and `child.stdout/stderr.on('data')`
- `app.on('child-process-gone')`, filtered on `type === 'Utility' && name === serviceName` (utilityProcess.ts:345)

### 1.10 `child_process` started from electron-main

| What | File:line | Platform |
|---|---|---|
| user login shell running `process.execPath -p …` with `ELECTRON_RUN_AS_NODE=1` | shell/node/shellEnv.ts:103-158 | M/L |
| `rg --files -g **/*.css` (dev CSS list) | cssDev/node/cssDevService.ts:49-55 | dev |
| `ps` / `exec` helpers | base/node/ps.ts | all |
| `@vscode/sudo-prompt` exec | nativeHostMainService.ts:863-884 | M/L |
| updater processes | updateService.win32.ts:194, 447, 638 (W); updateService.snap.ts (L) | |

---

## 2. Renderer side

### 2.1 `preload.ts` (base/parts/sandbox/electron-browser/preload.ts)

- Electron members used: `require('electron')` → `{ ipcRenderer, webFrame, contextBridge, webUtils }` (preload.ts:10).
  - `ipcRenderer.send / invoke / on / once / removeListener / off`
  - `webFrame.setZoomLevel`
  - `contextBridge.exposeInMainWorld('vscode', globals)`
  - `webUtils.getPathForFile`
  - `process.getProcessMemoryInfo()`
- Channel validation: `validateIPC(channel)` throws unless the channel starts with `vscode:`.
- How the config arrives:
  1. `parseArgv('vscode-window-config')` scans `process.argv` for `--vscode-window-config=`.
  2. It calls `ipcRenderer.invoke(<channel>)`.
  3. It runs `Object.assign(process.env, configuration.userEnv)` and `webFrame.setZoomLevel(configuration.zoomLevel ?? 0)`.
  4. It resolves `context.configuration()` / `resolveConfiguration()`.
  5. Shell env comes from `ipcRenderer.invoke('vscode:fetchShellEnv')` and is merged into `process.env`.

What `window.vscode` exposes:

| Global | Members |
|---|---|
| `ipcRenderer` | `send`, `invoke`, `on`, `once`, `removeListener` (all validated) |
| `ipcMessagePort` | `acquire(responseChannel, nonce)`: one-shot `ipcRenderer.on`, then `window.postMessage(nonce, '*', e.ports)` |
| `webFrame` | `setZoomLevel` |
| `webUtils` | `getPathForFile(file)` |
| `process` | `platform`, `arch`, `env`, `versions`, `type:'renderer'`, `execPath`, `cwd()` (`VSCODE_CWD` or the execPath dir), `shellEnv()`, `getProcessMemoryInfo()`, `on(type, cb)` |
| `context` | `configuration()`, `resolveConfiguration()` |

The renderer's types come from `ISandboxConfiguration` (base/parts/sandbox/common/sandboxTypes.ts): `windowId`, `appRoot`, `userEnv`, `product`, `zoomLevel?`, `codeCachePath?`, `nls{messages, language}`, `cssModules?`.

### 2.2 `preload-aux.ts` (aux windows) and `preload-browserView.ts`

- **`preload-aux.ts`**: `{ ipcRenderer, webFrame, contextBridge }`. It exposes `vscode.ipcRenderer{send, invoke}` (validated to `vscode:`) and `vscode.webFrame{setZoomLevel}`.
- **`platform/browserView/electron-browser/preload-browserView.ts:35`**: `{ contextBridge, ipcRenderer }` (integrated browser, optional; channels at 131-149).

All three preloads are built as standalone, unbundled files (build/next/standalone.ts:15-18).

### 2.3 Other renderer-side Electron dependencies

| Use | File:line |
|---|---|
| Platform detection. `nodeProcess = globalThis.vscode.process`; `isElectron = typeof versions.electron === 'string'`; `isElectronRenderer` also needs `type === 'renderer'`; `_isNative = true` whenever `vscode.process` exists | base/common/platform.ts:56-96; base/common/process.ts:12-14 |
| `navigator.userAgent` containing `Electron/` (`browser.isElectron`) | base/browser/browser.ts:109 |
| ASAR path selection in `amdX` (`isBuilt && isElectron` → `node_modules.asar`) | amdX.ts:244, 257 |
| `webUtils.getPathForFile` for drag-and-drop | platform/dnd/browser/dnd.ts:578-583 |
| `process.shellEnv()` | shellEnvironmentService.ts:25; workbench/electron-browser/window.ts:786 |
| `process.getProcessMemoryInfo()` | timerService.ts:74 |
| `webFrame.setZoomLevel` | workbench.ts:91; sessions.ts:81; window zoom code |
| `ipcRenderer` consumers (12 imports of the sandbox globals) | contextmenu, lifecycle, window.ts, auxiliaryWindowService.ts:163, ipc transport, … |
| `process.versions.electron` shown in the About dialog | platform/dialogs/electron-browser/dialog.ts:34 |

The renderer loads **no native modules** (`sandbox: true`).

### 2.4 `workbench.html` / `workbench.ts`

The URL loaded is `vscode-file://vscode-app/<appRoot>/out/vs/code/electron-browser/workbench/workbench.html`, or `workbench-dev.html` when `VSCODE_DEV` is set (windowImpl.ts:1311-1319). The `VSCODE_DEV_SERVER_URL` override only applies with `VSCODE_DEV`.

| | `workbench.html` (built) | `workbench-dev.html` (dev) |
|---|---|---|
| CSS | `<link rel=stylesheet href="../../../workbench/workbench.desktop.main.css">` (bundle output only) | none; CSS comes from import maps (`cssModules`) |
| script | `<script src="./workbench.js" type="module">` | same |
| CSP `default-src` | `'none'` | `'none'` |
| `img-src` | `'self' data: blob: vscode-remote-resource: vscode-managed-remote-resource: https:` | same |
| `media-src` | `'self'` | same |
| `frame-src` | `'self' vscode-webview:` | same |
| `script-src` | `'self' 'unsafe-eval' blob:` | adds `'nonce-0c6a828f1297'` (import map) |
| `style-src` | `'self' 'unsafe-inline'` | same |
| `connect-src` | `'self' https: ws:` | adds `http://localhost:* http://127.0.0.1:*` |
| `font-src` | `'self' vscode-remote-resource: vscode-managed-remote-resource: https://*.vscode-unpkg.net` | same |
| `require-trusted-types-for` | `'script'` | same |
| `trusted-types` | `amdLoader cellRendererEditorText collapsedCellPreview defaultWorkerFactory diffEditorWidget diffReview domLineBreaksComputer dompurify lit-html editorGhostText editorViewLayer htmlToMarkdown notebookRenderer stickyScrollViewLayer tokenizeToString notebookChatEditController richScreenReaderContent chatDebugTokenizer` | adds `vscode-bootstrapImportMap` |

Because `'self'` is the page origin, the page must really be served from the `vscode-file://vscode-app` origin; a `file://` URL will not do. `file:` is blocked outright (§1.5).

Bootstrap path in `workbench.ts`:
1. `preloadGlobals = window.vscode` (23).
2. Shows the splash from `configuration.partsSplash` (28-476).
3. `await preloadGlobals.context.resolveConfiguration()` (534).
4. Developer keybindings send `vscode:toggleDevTools` / `vscode:reloadWindow` (592-594), and `vscode:openDevTools` on error (625).
5. `setupNLS`: `globalThis._VSCODE_NLS_MESSAGES` / `_VSCODE_NLS_LANGUAGE` (609-610).
6. `baseUrl = vscode-file://vscode-app/<appRoot>/out/` and `globalThis._VSCODE_FILE_ROOT = baseUrl` (499-500). On Windows the path is built with `fileUriFromPath(…, {scheme:'vscode-file', fallbackAuthority:'vscode-app'})`.
7. `globalThis._VSCODE_PRODUCT_JSON = configuration.product` (503).
8. CSS import maps in dev: `globalThis._VSCODE_CSS_LOAD`, a blob module per CSS file, and a `<script type=importmap nonce=0c6a828f1297>` through the trusted-types policy `vscode-bootstrapImportMap` (661-700).
9. `import(new URL('vs/workbench/workbench.desktop.main.js', baseUrl))` (514-517), then `result.main(configuration)` (753).

Globals the page needs: `window.vscode` (above). Globals it sets: `_VSCODE_FILE_ROOT`, `_VSCODE_PRODUCT_JSON`, `_VSCODE_NLS_MESSAGES`, `_VSCODE_NLS_LANGUAGE`, `_VSCODE_CSS_LOAD`. Optional: `_VSCODE_USE_RELATIVE_IMPORTS`, `_VSCODE_DISABLE_CSS_IMPORT_MAP`.

`FileAccess.asBrowserUri` turns `file:` URIs into `vscode-file://vscode-app/…` whenever `isNative` (base/common/network.ts:338-365). `asFileUri` reverses it (378-395).

---

## 3. Native modules

### 3.1 Toolchain and ABI

| Item | Value | Source |
|---|---|---|
| Electron target | **43.8.3** (`runtime="electron"`, `build_from_source="true"`, `disturl=https://electronjs.org/headers`, `ms_build_id=15784459`) | `.npmrc` |
| Node inside Electron 43.8.3 | 24.22.0 | `~/Library/Caches/node-gyp/43.8.3/include/node/node_version.h:25-27` |
| `NODE_MODULE_VERSION` of those headers | **148** | node_version.h:98; config.gypi:461 |
| N-API build version | 10 | config.gypi:36 |
| Homebrew `/opt/homebrew/bin/node` | **26.5.0**, `process.versions.modules` = **147**, napi = 10 | `node -p` |
| `.nvmrc` (build-tool Node) | 24.22.1 | `.nvmrc` |

**Every native module that runs at runtime is N-API.**
- Each exports `_napi_register_module_v1` (`nm -gU`), or registers through `napi_module_register` (fsevents).
- None exports `node_register_module_v<N>`.
- None imports V8 or `node::` C++ symbols (`nm -u` shows only `napi_*` and, for some, `uv_*`).

So the 148 vs 147 mismatch does not matter. I confirmed this by `process.dlopen`ing each binary under Homebrew Node 26.5.0 (`native/unbound-electron/tools/dlopen-natives.cjs`). The result is below.

### 3.2 Per-module table

| Module | Installed | Binary (arch) | Symbol | dlopen under Node 26 | Loaded by (file:line) | Optional? |
|---|---|---|---|---|---|---|
| `@vscode/spdlog` | 0.15.8 | build/Release/spdlog.node (arm64) | napi v1 | OK | every Node process: platform/log/node/spdlogLog.ts:23 | **yes**, try/catch, no file log |
| `@vscode/sqlite3` | 5.1.12-vscode | vscode-sqlite3.node (arm64) | napi v1 (+uv) | OK | main storage: base/parts/storage/node/storage.ts:330 via storageMain.ts; agent host DBs | **yes** in main; storageMain.ts:180 logs and keeps in-memory storage |
| `@vscode/deviceid` | 0.1.5 | JS on macOS (`windows.node` is an empty stub) | – | n/a | main: base/node/id.ts:121 | yes, try/catch → uuid |
| `@vscode/policy-watcher` | 1.7.0 | vscode-policy-watcher.node | napi v1 | OK | main: nativePolicyService.ts:28 (W/M when product has `win32RegValueName` / `darwinBundleIdentifier`; Code - OSS has both, code/electron-main/main.ts:220-227); nativeManagedSettingsService.ts:123 | lazy; error logged and rejected |
| `native-keymap` | 3.3.9 | keymapping.node | napi v1 | OK | main: keyboardLayoutMainService.ts:49 (lazy, first layout request) | no try/catch in main |
| `@vscode/os-proxy-resolver` | 0.4.0 (`-darwin-arm64`) | os_proxy_resolver.node | napi v1 | OK | main: nativeHostMainService.ts:1249/1254 | lazy |
| `kerberos` | 2.1.1 | kerberos.node | napi v1 | **FAIL**: the module itself dlopens `libgssapi_krb5.so.2`, a Linux soname; not an ABI problem | main/shared: platform/request/node/requestService.ts:158 (Negotiate proxy auth only) | lazy; only on Kerberos proxy |
| `native-is-elevated` | 0.9.0 | iselevated.node | napi v1 | OK | main: nativeHostMainService.ts:854 | **W only** (else `process.getuid`) |
| `windows-foreground-love` | 0.6.1 | foreground_love.node | napi v1 | not tried | main: code/electron-main/main.ts:528 | **W only** |
| `@vscode/windows-mutex` | 0.5.3 | CreateMutex.node (empty stub on macOS) | none | n/a | main: main.ts:567; app.ts:1807; updateService.win32.ts:77 | **W only** |
| `@vscode/windows-registry` | 1.3.0 | winregistry.node (empty stub) | none | n/a | nativeHostMainService.ts:1522; base/node/windowsVersion.ts:34; id.ts:108 | **W only** |
| `@vscode/windows-process-tree` | 0.8.0 | windows_process_tree.node (empty stub) | none | n/a | base/node/ps.ts:114; terminal windowsShellHelper.ts:159; debug terminals.ts:33 | **W only** |
| `node-pty` | 1.2.0-beta.18 | pty.node + `spawn-helper` (arm64) | napi v1 | OK | pty host: platform/terminal/node/terminalProcess.ts:23 (static import); agent host: agentHostTerminalManager.ts:150 (lazy) | required for terminals |
| `@parcel/watcher` | 2.5.6 | watcher.node | napi v1 | OK | watcher utility: files/node/watcher/parcel/parcelWatcher.ts:6 (static import) | required for recursive watching |
| `@vscode/native-watchdog` | 1.4.6 | watchdog.node (+uv) | napi v1 | OK | extension host: extensionHostProcess.ts:378 | **yes**, try/catch |
| `@vscode/fs-copyfile` | 2.0.0 | vscode_fs.node (+uv) | napi v1 | OK | agent host: agentHostGitService.ts:8 (static) | agent host only |
| `bufferutil` / `utf-8-validate` | 4.1.0 / 5.0.10 | bufferutil.node / validation.node | napi v1 | OK | optional peers of `ws` | yes |
| `koffi` (`@koromix/koffi-darwin-arm64`) | 3.2.1 (override) | koffi.node | napi v1 (+uv) | not tried | dependency of `@github/copilot-sdk` (agent host) | agent host only |
| `@vscode/ripgrep` | 1.17.1 (bin/rg) | executable, not an addon | – | – | search, CSS dev list (cssDevService.ts:48) | – |
| `fsevents` | 2.3.2 | fsevents.node (x86_64+arm64) | `napi_module_register` | – | build tooling (chokidar/gulp), not the app | – |

`@vscode/sudo-prompt` 9.3.2 and `@vscode/proxy-agent` 0.45.0 are plain JS. `@vscode/proxy-agent` can load `kerberos` and `@vscode/os-proxy-resolver`.

`package.json` lists one `optionalDependencies` entry: `windows-foreground-love` 0.6.1 (package.json:296-298).

---

## 4. Building the desktop output into another folder

### 4.1 `build/next/index.ts` (esbuild 0.27.2 from `build/node_modules`)

Commands and options. There is no `--help` branch: any unknown command, `--help` included, prints usage and exits 1 without building (index.ts:911-913). The usage text is at index.ts:837-876.

| Command | Options | Default out | What it does |
|---|---|---|---|
| `transpile` | `--out <dir>`, `--exclude-tests`, `--watch` (watch always uses `out`, index.ts:735) | `out` | `cleanDir(out)`, writes `out/date` (git commit date), transpiles **every** `src/**/*.ts` one file at a time to ESM `.js` (no bundling), copies **every** non-TS file from `src`, bundles agentHost crypto (index.ts:886-905) |
| `bundle` | `--target desktop\|server\|server-web\|web` (default `desktop`, index.ts:62), `--out <dir>`, `--minify`, `--nls`, `--mangle-privates`, `--source-map-base-url <url>`, `--only <entry>` (VsCompiled addition) | `out-vscode` | esbuild bundles of the target's entry points (below) plus the steps listed after this table |
| `build-fast` | `--force`, `--client-only` | – | incremental lanes `client` / `extensions` / `copilot` (build/next/build-fast.ts) |

What `bundle` does besides the entry-point bundles:
1. bootstrap bundles
2. CSS bundles
3. NLS output (with `--nls`)
4. curated resources (resources.ts)
5. standalone preloads (standalone.ts)
6. the agentHost crypto bundle and the devTunnels web bundle (target ≠ server)
7. SVG optimization (index.ts:458-723)

Desktop entry points for `bundle --target desktop` (index.ts:88-123, 149-157):
- **Bootstrap** (build/lib/esbuild.ts:16): `main`, `mainImpl`, `cli`, `bootstrap-fork`.
- **Workers**:
  - editorWebWorkerMain
  - extensionHostWorkerMain
  - notebookWebWorkerMain
  - languageDetectionWebWorkerMain
  - localFileSearchMain
  - outputLinkComputerMain
  - imageEncoderWorkerMain
  - textMateTokenization worker
  - profileAnalysisWorkerMain (desktop only)
- **Desktop**:
  - `vs/workbench/workbench.desktop.main`
  - `vs/sessions/sessions.desktop.main`
  - `telemetryApp`
  - `watcherMain`
  - `localTranscriptionMain`
  - `ptyHostMain`
  - `agentHostMain`
  - `diffWorkerMain`
  - `extensionHostProcess`
- **Code**:
  - `vs/code/node/cliProcessMain`
  - `vs/code/electron-utility/sharedProcess/sharedProcessMain`
  - `vs/code/electron-browser/workbench/workbench`
  - `vs/sessions/electron-browser/sessions`
- **Keyboard layouts**: linux, darwin, win.
- **CSS bundles** (index.ts:187-191): `workbench.desktop.main.css`, `sessions.desktop.main.css`.
- **Standalone files**: `preload.js`, `preload-aux.js`, `preload-browserView.js`.
- **Resources** (resources.ts:34+):
  - `workbench.html` / `workbench-dev.html`
  - `sessions(.dev).html`
  - webview `pre/*.html|js`
  - `webWorkerExtensionHostIframe.html`
  - terminal shell-integration scripts
  - `vs/base/node/*.sh`
  - `.scpt`
  - media (mp3, svg, png)
  - tree-sitter `.scm`
  - prompts / skills
- With `--nls`: `nls.messages.json`, `nls.keys.json`, `nls.messages.js` (nls-plugin.ts:129-141).
- Also `date` (copied from `out-build/date` when present, index.ts:469).

### 4.2 Pitfalls of `--out`

1. **`--out` is joined, not resolved.** Every use is `path.join(REPO_ROOT, outDir)` (cleanDir index.ts:215; 465, 496, 520…), so an absolute path ends up nested inside the repo (`/repo` + `/tmp/x` → `/repo/tmp/x`). Use a repo-relative path. `../x` normalises fine.
2. **The target is deleted first.** `cleanDir` runs `fs.promises.rm(path, {recursive:true, force:true})` (index.ts:214-219). Never point `--out` at a folder you want to keep.
3. **The output folder must sit directly under the app root:**
   - `bootstrap-meta.ts:13/18` requires `../product.json` and `../package.json` relative to the out folder. In both modes, because `build/next` only patches `/*BUILD->INSERT_PRODUCT_CONFIGURATION*/` in `product.ts`, not bootstrap-meta's `BUILD_INSERT_*` markers.
   - `appRoot = dirname(<out>)` (environmentService.ts:47).
   - `builtinExtensionsPath = <out>/../extensions` (environmentService.ts:117).
   - `node_modules` is resolved from `<out>/..` upward.
   - So use `out-<name>` at the repo root (or copy `product.json`, `package.json`, `node_modules`, `extensions`, `resources` next to it).
4. Transpile output **needs `VSCODE_DEV=1`** at runtime:
   - The built-mode page links `workbench.desktop.main.css`, which only `bundle` produces.
   - Dev mode loads `workbench-dev.html`, builds CSS import maps from `rg` (cssDevService.ts:35-55), and turns off NLS and code-cache.
   - `VSCODE_DEV` also strips the app-path argument (§0 #5).
5. Bundle output can run in built mode (no `VSCODE_DEV`). But if the shim sets `process.versions.electron`, the ASAR resolver points at `<appRoot>/node_modules.asar` (bootstrap-esm.ts:95-97; amdX.ts:244) and the `original-fs` mapping applies (§0 #3).

### 4.3 Exact commands (not run)

```bash
cd ~/RiderProjects/VsCompiled

# Dev layout: one ESM file per source file, ~/RiderProjects/VsCompiled/out-shim/
node build/next/index.ts transpile --out out-shim --exclude-tests
# run with: VSCODE_DEV=1 NODE_ENV=development VSCODE_CLI=1 <shim-node> out-shim/main.js . [args]

# Production-like bundle: ~/RiderProjects/VsCompiled/out-shim-bundle/
node build/next/index.ts bundle --target desktop --out out-shim-bundle --nls
# (add --minify for minified output; run without VSCODE_DEV)
```

`node` here can be Homebrew 26.5.0 or the `.nvmrc` 24.22.1. Both strip TypeScript types by default, which is what `package.json` relies on (`"transpile-client": "node build/next/index.ts transpile"`, package.json:47).

The equivalent npm scripts always write to `out`:
- `npm run transpile-client`
- `npm run watch-client-transpile`
- `npm run compile-client` (gulp compile → `out` as well)

`scripts/code.sh` shows the dev launch environment:
- `NODE_ENV=development`
- `VSCODE_DEV=1`
- `VSCODE_CLI=1`
- `ELECTRON_ENABLE_STACK_DUMPING=1`
- `ELECTRON_ENABLE_LOGGING=1`

and the dev argv `<electron> . --disable-extension=vscode.vscode-api-tests …`. Note that `node build/lib/preLaunch.ts` there also fetches Electron and builtin extensions unless `VSCODE_SKIP_PRELAUNCH` is set.

Output contents:
- **transpile**: a mirror of `src/` as `.js` (+ `.js.map`), with every CSS / HTML / JSON / media / shell script beside it.
  - Includes `main.js`, `mainImpl.js`, `bootstrap-*.js`, `cli.js`.
  - Includes `vs/code/electron-browser/workbench/workbench{,-dev}.html` and the three preloads.
  - No `workbench.desktop.main.css` and no `nls.messages.json`.
  - Plus `date` and the agentHost crypto bundle.
- **bundle**: the bundle list in §4.1. It is self-contained except for `node_modules` (resolved from the repo root), `product.json` / `package.json` (from `<out>/..`) and `extensions/`.
