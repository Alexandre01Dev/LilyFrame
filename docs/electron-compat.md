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
| Any Electron app installs it as a Frog package | **Done on macOS.** `frog add unbound_electron` in the app's folder, then `sh .frog/packages/unbound_electron/cli/unbound-electron .`. The package carries its own FrogLight, engine, bridge and Node, so the machine needs no Node. The whole loop is tested: publish, add, and run the hello app on a `PATH` without `node` |

Everything here is outside VS Code's sources: VsCompiled's `src/` is built as it is, never edited.

## Running it

From a checkout, Node 22.15 or later is needed (`module.registerHooks`). It was developed on Node 26.5.0 and macOS 27
(Apple silicon). An installed package brings its own Node ([Without an installed Node](#without-an-installed-node)).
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
Electron's: `[executable, app as given, …arguments]`. With `UNBOUND_ELECTRON_PACKAGED=1` the app runs as a packaged
app runs instead: `process.argv` is `[executable, …arguments]`, `app.isPackaged` is true and `process.defaultApp` is
undefined. A built VS Code needs that: outside development mode it takes its first argument for a folder to open, so
as `electron <app>` it would open its own app root beside the folder asked for.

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
- `build --min` bundles it as VS Code's builds are (a few minified bundles, its strings) into
  `…/vscode-desktop-min`, and `run --min` runs that one as they run: packaged, not in development mode.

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
sh .frog/packages/unbound_electron/cli/unbound-electron .
```

- **The manifest.** `frog add` needs a `froglet.fletproj` in the folder, and a comment line is enough. `frog init`
  would also write a Froglet program (`main.flet`, `greeting.flet`, a README), which an Electron app does not need.
- **What `frog add` does.** It writes `dependency unbound_electron ^0.1.0` into the manifest, writes `frog.lock`,
  and unpacks the package into `.frog/packages/unbound_electron/`. Commit the manifest and the lock; on another
  machine, `frog install` recreates `.frog/`.
- **Running the app.** The last line runs the app the way `electron .` runs it. An npm script does the same:
  `"start:unbound": "sh .frog/packages/unbound_electron/cli/unbound-electron ."`.
  - The launcher is run through `sh` because a package keeps no file modes.
  - On Windows it is `.frog\packages\unbound_electron\cli\unbound-electron.cmd .`.
- **Electron's own package.** The app keeps its `electron` dev dependency and its `electron .` script. Under
  unbound-electron, `require('electron')` and `import … from 'electron'` resolve to LilyFrame's module before
  `node_modules` is looked at.
- **What the machine needs.** Nothing. The package carries its natives and a Node, which the launcher uses when the
  machine has no Node 22.15 or later. That Node is Homebrew's build and needs macOS 26 or later
  ([Without an installed Node](#without-an-installed-node)).

The package's own README (`package/README.md`, at the package's root once installed) says the same for the app's
developers.

### What the package holds

```
unbound_electron/
  froglet.fletproj          name, version, and one `native` line per library and platform
  unbound_electron.flet   version(): what `frog publish` compiles (a package must have a .flet)
  cli/unbound-electron         the launcher (sh): the machine's Node 22.15+, else the package's own
  cli/unbound-electron.cmd     the same, for Windows
  cli/unbound-electron.js      the runtime's entry point (bin/ in this repository: frog leaves out folders named bin)
  lib/                      the runtime: register.cjs, the electron module, the link, the codec…
  package.json              the launcher as `bin`, for npm tooling
  README.md, LICENSE
  native/osx-arm64/         froglight, Engine.dylib, liblilyframe_jsbridge.dylib, node, and what they link
                            (libnode, its libraries, ICU's data cut to English…), all stripped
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
- **The Node.** The script bundles the Node it runs on, with libnode and its libraries.
  - `--node <file>` names another Node, and `--no-node` leaves Node out.
  - `--build-node <source>` builds a smaller one with `tools/build-node.sh`.
  - `--icu en | lean | full` chooses how much of ICU's data that Node keeps; `en` is the default.
  - `--no-strip` keeps the debug symbols.
  - [Without an installed Node](#without-an-installed-node) has the numbers.
- **The executable bit.** A Frog package is a zip archive, which keeps no file modes. `froglight` and `node` come out
  of `frog install` without their executable bit. `lib/froglight.cjs` restores FrogLight's on first use, and the
  launcher restores Node's. Each changes only a file in the package's own native folder.
- **Size.** Frog refuses an archive over 50 MB, or over 200 MB unpacked. The macOS arm64 package is 118.4 MB unpacked
  and 43.2 MB zipped. Without a Node it was 77.8 MB unpacked and 24.6 MB zipped, so a second platform with its own
  Node would not fit in the same archive. The script warns past 200 MB.
- **Replacing a folder.** The script replaces its output folder only when that folder is empty or is a
  `unbound_electron` package already.

### Open items

1. Linux and Windows builds have not been made. On those platforms the script copies only the files it is given,
   with no counterpart of the macOS library bundling (`$ORIGIN` rpaths, the DLLs beside the executable).
2. `frog init --bare` (a manifest and nothing else) would replace the `printf` line. That change belongs in Froglet's
   `frog`, in FrogEngine-Csharp.
3. `frog run` could start an Electron app. Today the app runs through `sh …/cli/unbound-electron`.
4. Code signing and notarization for distribution: the package is signed ad hoc only.

## Without an installed Node

The package carries a Node of its own, and the launcher uses it only when the machine has none that will do.
(MB here are MiB, as elsewhere in this document.)

### Which Node

`cli/unbound-electron` (`sh`; `unbound-electron.cmd` on Windows) starts `cli/unbound-electron.js` in the first of
these that exists:
1. `UNBOUND_ELECTRON_NODE`, when it is set: a Node's path, or `bundled` for the package's own. A Node named here
   must still be 22.15 or later.
2. The `node` on `PATH`, when it is 22.15 or later. Versions 23.0 to 23.4 do not count: they lack
   `module.registerHooks`.
3. The package's own `native/<platform>/node`.

If none exists, it stops with an error that says what is missing.

- **The executable bit.** frog's zips keep no file modes, so the launcher makes its Node executable itself.
- **Links.** The launcher follows links to itself (npm links `bin` scripts).
- **Tracing.** `UNBOUND_ELECTRON_TRACE_NODE=1` prints the Node chosen and its path.
- **Windows.** The cmd launcher asks a candidate whether it has `registerHooks` rather than parsing its version. It
  has not been run on Windows yet.

### The Node the package carries

make-package bundles the Node it runs on. On this machine that is Homebrew's 26.5.0: `bin/node`, `libnode.147.dylib`
and the libraries libnode links (ICU, OpenSSL, libuv, nghttp2…). The script points each library at `@loader_path`,
then makes the package smaller in two ways.

**Stripping.** `strip -S -x`, then an ad hoc signature, removes the debug and local symbols and keeps the exported ones
(N-API modules and FrogLight look those up). It saves 49.3 MB across the package:
- the bridge, 59.2 → 43.6 MB;
- libnode, 71.2 → 41.0 MB;
- the engine, 10.2 → 8.6 MB;
- FrogLight, 7.8 → 6.8 MB.

Nothing changes at run time. Crash reports lose the names of local functions.

**ICU's data.** Homebrew's Node loads ICU's data from `libicudata.78.dylib`. `tools/slim-icu.cjs` (`--icu`) rebuilds
that library with fewer items, under the same symbol, install name and versions:

| `--icu` | Data | What JavaScript loses |
| --- | --- | --- |
| `full` | 31.7 MB | Nothing |
| `lean` | 25.4 MB | Nothing. What goes is what Node and V8 never load: transliterators, RBNF, StringPrep, confusables, character names, and the converters no WHATWG encoding uses. An 83-probe report of Intl, `TextDecoder`, `normalize` and `Segmenter` is identical to the full data's |
| `en`, the default | 4.3 MB | Intl in other languages: other locales resolve to `en-US`, collation is root's (`sv` sorts `aåäoöz`), and words are split by character in Chinese, Japanese, Thai, Lao, Khmer and Burmese. Every `TextDecoder` encoding still decodes |

The profile applies to the main process and to the Node processes it starts: VS Code's extension host, agent host and
utility processes. The windows' V8 has its own ICU.

**Package sizes, osx-arm64:**

| Package | Unpacked | Zipped |
| --- | --- | --- |
| Without a Node (before) | 77.8 MB | 24.6 MB |
| With Homebrew's Node 26.5, as it comes | 195.5 MB | 60.1 MB: over frog's 50 MB |
| Stripped | 145.8 MB | 53.9 MB: still over |
| With ICU's data `en` (the default) | **118.4 MB** | **43.2 MB** |

The Node's share of the default package is about 59 MB, against 118.5 MB as Homebrew installs it.

**Memory, the hello app.** Footprint / RSS, medians of 3 runs × 5 samples (`tools/measure.cjs`):

| Main process on | Main process | Window |
| --- | --- | --- |
| Homebrew's Node, from the checkout | 18.0 / 45.5 MB | 56.9 / 115.2 MB |
| The package, with the machine's Node | 18.0 / 36.6 MB | 57.5 / 111.8 MB |
| The package, with its own Node | 18.1 / 37.2 MB | 57.3 / 117.3 MB |
| nodejs.org's 24.22.3, stripped | 17.6 / 36.7 MB | 57.0 / 114.1 MB |

The bundled Node costs no memory. Footprint is the same on every Node. RSS moves with the shared pages of the
libraries a process maps: the checkout's Homebrew Node maps its unstripped libraries and full ICU data.

**Checked on the package's own Node** (stripped, ICU `en`, no `node` on `PATH`):
- The hello app passes its 12 checks, and `DYLD_PRINT_LIBRARIES` shows no library loaded from Homebrew.
- The ICU probe gives the `en` profile's answers.
- VS Code's desktop renders its workbench, and its extension host and agent host start, as on the machine's Node. It
  was run with `UNBOUND_ELECTRON_CLI=<package>/cli/unbound-electron tools/vscode-desktop.sh run`.
- 12 of VS Code's 13 native modules load. `kerberos` fails on the machine's Node too.

**macOS 26 and later only.** Homebrew's bottles are built for macOS 26 (`minos 26.0`), so the package's Node needs
macOS 26 or later. On an older Mac, the launcher uses the machine's Node, or says that it needs one. What would lift
this is a Node built for an older macOS (below), or nodejs.org's build (minos 13.5).

### Other Nodes, and a smaller build

| Node | Its files | Runs from macOS | Intl | Run here |
| --- | --- | --- | --- | --- |
| Homebrew's 26.5, as it comes | 118.5 MB, 26 files | 26.0 | Every locale | Yes |
| Homebrew's 26.5, stripped, ICU `en` (the default) | ≈ 59 MB, 26 files | 26.0 | English | Hello and VS Code |
| nodejs.org's 24.22.3 (static), as it comes | 121.0 MB, one file | 13.5 | Every locale (31.6 MB of data built in) | — |
| nodejs.org's 24.22.3, stripped | 92.7 MB (33.7 MB zipped) | 13.5 | Every locale | Hello: 12 of 12 |
| `tools/build-node.sh`, small-icu | Not built. Expected ≈ 65 MB: nodejs.org's stripped size, less 31.6 MB of ICU data, plus about 4 MB | Node's default, 13.5 | English | — |

- **nodejs.org's build.** A package with it would be about 57 MB zipped (an estimate), over frog's limit. Its ICU
  data is inside the binary, where `slim-icu` cannot reach it.
- **A build from source.** `tools/build-node.sh` builds Node from a folder, a tarball, or `--download <version>`
  (the tarball and `SHASUMS256.txt` from nodejs.org, its sum checked). `make-package --build-node <source>` runs it.
- **Not run here.** A build needs the source, which is a download, and 3–4 GB of disk; this machine had under 1 GB
  free. Its tests run it against a fake source tree.

The options, and what each loses:
- **`--with-intl=small-icu`** (the default): English only, as `--icu en`. Node's documentation lists `TextDecoder` as
  Unicode-only under small-icu. Node 26 decodes the single-byte encodings in JavaScript, so what goes should be the CJK
  ones (Shift_JIS, EUC-JP, ISO-2022-JP, GBK, gb18030, Big5, EUC-KR); no build has checked this. `NODE_ICU_DATA` can
  still load the full data at run time.
- **`--intl none`**: no `Intl`, no `String.prototype.normalize`, no `\p{…}`, no `buffer.transcode`, no IDNA. Not
  for VS Code: its Node-side code uses `Intl.Collator` (`vs/base/common/comparers`), `Intl.Segmenter`
  (`vs/editor/common/core/wordCharacterClassifier`) and `Intl.DateTimeFormat` (`vs/base/common/date`).
- **`--without-npm --without-corepack`**: always passed, and they save nothing. npm and corepack are installed files,
  not part of the binary, and the package carries only the binary.
- **`--no-inspector`**: `--without-inspector`, plus `--without-amaro` and `--without-sqlite` where configure offers
  them. Gone are `node:inspector`, `--inspect`, `--cpu-prof`, test coverage, TypeScript type stripping and
  `node:sqlite`.
  - **Not for VS Code.** Its agent host runs `import * as inspector from "inspector"` as it starts
    (`vs/platform/agentHost/node/agentHostMain.js`), and Node's `inspector` module throws
    `ERR_INSPECTOR_NOT_AVAILABLE` in a Node built without it (seen in Node 26.5's built-in source).
  - Fine for an app such as hello.
- **`--shared`**: libnode beside node, for the next section.

### One V8 for the main process and the windows (studied, not built)

The package carries two V8s: libnode's (V8 14.6.202.34) for the main process, and the JS bridge's (`v8` crate
152.2.0, V8 15.2) for the windows. The idea is to build the bridge against Node's V8 headers and link it to the
package's libnode.

**What it would save**, measured on the current builds:
- **Disk.**
  - The bridge is 43.8 MB stripped (15.7 MB zipped). Rust is 1.7 MB of its code and constants. V8 and its C++
    dependencies take 26.7 MB, and ICU 11.8 MB, 10.4 MB of which is its data.
  - With V8 and ICU taken from libnode, the bridge would be about 3 MB. That saves **≈ 40 MB unpacked and ≈ 14 MB
    zipped**, bringing the package from 118.4 / 43.2 MB to about 78 / 29 MB.
- **RAM: little.**
  - Code pages are clean, and processes that map the same file share them, so no process's footprint changes.
  - In hello, the window has 14.5 MB of the bridge's `__TEXT` resident, and the main process 16.6 MB of libnode's.
    Sharing would save at most about 14 MB for the whole machine, once: windows already share the bridge's pages.
  - The saving applies only when the main process runs on the package's Node.
  - Each window would also load libnode's other parts and its libraries.

**What has to match.**
- **The V8 version, to the minor.** The bridge's binding layer (rusty_v8's `binding.cc`, 5,064 lines) is compiled
  against V8's headers. With `v8` 152.2.0, libnode exports 616 of the 748 symbols its prebuilt `binding.o` needs. Of
  the 132 others:
  - 43 are simdutf, which would be compiled in;
  - 18 are ICU, all exported by Homebrew's `libicuuc` and `libicui18n`;
  - 22 are libc++ and libc: Chromium's `std::__Cr`, which the system's `std::__1` would replace;
  - 33 are callbacks into the crate's Rust, resolved when the bridge links, as today;
  - **16 matter.** 12 are API differences between 15.2 and 14.6: `String::Write*` and `Utf8Length`,
    `Object::GetPrototype` and `SetPrototype`, `Module::GetModuleNamespace(ModuleImportPhase)`, and overloads taking
    a `span`. Two are V8 internals, and two belong to cppgc's caged heap (below).
  - The inspector protocol's `crdtp` (39 symbols in `crdtp_binding.o`) is not exported at all.

  So the bridge would move to `v8` 146.x, the crate for V8 14.6. It exists: 146.0.0 to 146.9.0 are in the local
  index, but none is downloaded. The bridge's Rust code uses 78 distinct `v8::` names, which would have to be
  ported back six minor versions.
- **The flags that shape objects.**
  - Pointer compression, the sandbox and the external code space are off in both: Node's setting and the crate's
    default.
  - cppgc's caged heap is not the same: `binding.o` needs `cppgc::internal::CageBaseGlobal::g_base_`, which libnode
    does not export. The binding must be compiled with Node's defines.
  - `V8::Initialize(build_config)`, which libnode exports, aborts at startup on a mismatch: that is the safety net.
- **The C++ library.** The crate's default feature `use_custom_libcxx`, which uses Chromium's libc++, has to be off.
- **Two internals.** `binding.cc` includes two V8-internal headers (`src/flags/flags.h` and
  `src/libplatform/default-platform.h`). It calls `FlagList::SetFlagsFromCommandLine` and
  `DefaultPlatform::GetZeroSegmentSize`, which libnode does not export. Both have public counterparts that libnode
  exports: `V8::SetFlagsFromCommandLine`, and `platform::NewDefaultPlatform`. The inspector's entry point,
  `v8_inspector::V8Inspector::create`, is exported too.

**What it takes.**
1. Node's source for the bundled version, then `build-node.sh --shared`. The source provides `deps/v8/include`
   (Node's installed headers lack `v8-inspector.h`), the two internal headers and `crdtp`.
2. `binding.cc`, `crdtp_binding.cc` and simdutf, compiled with the system's libc++ and Node's defines into an archive,
   handed to the crate through `RUSTY_V8_ARCHIVE` (the crate's own override).
3. The bridge on `v8` 146.x, which is a download, linked to `@loader_path/libnode.147.dylib` and to the package's
   ICU. make-package would then refuse a bridge whose V8 is not the bundled Node's.
4. What behaves differently, checked:
   - **Typed arrays.** rusty_v8 builds with `v8_typed_array_max_size_in_heap=0`, so array buffers never move. Node
     keeps small typed arrays on V8's heap, which breaks code that keeps a pointer into one.
   - V8's default snapshot, Temporal, and WebAssembly.
   - **The windows' Intl** would become the package's ICU data, English only by default. `--icu lean` brings the
     locales back, and costs 21 of the 40 MB saved.

**Not built.** It needs two downloads (Node's source and the 146 crate), about 4 GB of disk, and a port of the bridge.
After that, every update of the bundled Node is a bridge update too. The package already fits frog's limits (118.4 of
200 MB unpacked, 43.2 of 50 MB zipped) and memory barely moves, so it pays off only if the package must shrink
further, for instance to carry a second platform.

### libnode inside FrogLight (later, not started)

After one V8, the main process could run inside FrogLight rather than in a `node` of its own, through Node's embedder
API: `node::InitializeOncePerProcess`, `CommonEnvironmentSetup` with Node's `MultiIsolatePlatform`, then
`LoadEnvironment` on `unbound-electron.js`. What that would take:

- **One V8 first** (above). Two V8 builds in one process, each with its own platform, would defeat the point.
- **One platform.** The bridge would take Node's `MultiIsolatePlatform` instead of making its own:
  `V8::InitializePlatform` runs once per process.
- **Node's event loop inside FrogLight's loop.** This is how Electron does it:
  - a thread watches libuv's backend descriptor (`uv_backend_fd`, a kqueue);
  - it wakes FrogLight's main loop, which runs `uv_run(UV_RUN_NOWAIT)`.

  If FrogLight's loop cannot be woken from another thread, the engine (FrogEngine-CPP) would need a way, such as
  `glfwPostEmptyEvent`.
- **Windows.** They could keep their own FrogLight processes, with the main process living in the first one, or join
  it. Today's socket protocol could stay at first.
- **What it would save.** One process: the main process's 18 MB of footprint and about 37 MB of RSS in hello. Also a
  socket hop for IPC and `sendSync`, and part of Node's startup.
- **What it would cost.**
  - A crash in the main process takes its first window down with it.
  - FrogLight links libnode even for pages that are not Electron apps.
  - The version lock above.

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
- The title bar options (`titleBarStyle`, `frame: false`, `trafficLightPosition`, `titleBarOverlay`) make the window
  FrogLight's app window: see [the title bar](#the-title-bar).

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
- **Title bar**: `setTitle` sets the window's title; the options are below.

### The title bar

A window keeps the system's title bar unless its `titleBarStyle` is another than `'default'` or its `frame` is
`false`, as in Electron. Without it, the page draws its own title bar (VS Code's custom one) and the window is
FrogLight's app window, as `--app` opens an installed web app: undecorated, its page's `app-region` (or
`-webkit-app-region`) boxes dragging it, a double click there zooming or minimising it as the user's settings say.

- `lib/electron/title-bar.cjs` works out what the options ask on this platform and sends it in the window's `INIT`
  (`titleBar`), then again at each `setWindowButtonVisibility`, `setWindowButtonPosition` (and the older
  `setTrafficLightPosition`) and `setTitleBarOverlay`.
- `native/froglight/src/electron.rs` (`TitleBar`) turns it into the app window's controls and options
  (`lilyframe_host::app_window::TitleBarOptions`); `native/froglight/src/app.rs` places the buttons.

| Option | macOS | Windows, Linux |
| --- | --- | --- |
| `titleBarStyle: 'hidden'` | No title bar; the system's own buttons in the page's top left, centred where the system centres them (a bar of 28 points, 32 from macOS 26) | No title bar and no buttons unless there is an overlay |
| `'hiddenInset'` | As `'hidden'`, the buttons' margin 12, 11 (Electron's) | As `'hidden'` |
| `'customButtonsOnMac'` | As `'hidden'` (the system's buttons, not drawn ones) | As `'hidden'` |
| `frame: false` alone | No title bar, no buttons | No title bar, no buttons |
| `trafficLightPosition`, `setWindowButtonPosition` | The buttons centred in a bar twice their top margin plus their height (the y honoured); see below for the x | Nothing (macOS only, as in Electron) |
| `titleBarOverlay` (`true` or `{color, symbolColor, height}`) | The page sees a Window Controls Overlay (`navigator.windowControlsOverlay`, `env(titlebar-area-*)`); its height centres the buttons when it is the taller | The overlay: the host draws the three buttons in the page's top right, in `color` and `symbolColor`, `height` tall |
| `setWindowButtonVisibility(false)` | The buttons taken out; the page's title bar still drags | Nothing (macOS only) |
| `setTitleBarOverlay` | Changes the overlay's height (and the buttons' bar) | Changes the overlay's colours and height |

- **The page's display mode.** Without `titleBarOverlay` the page sees no overlay and is in Chromium's `browser`
  display mode, as Electron's pages are; it draws its title bar all the same. VS Code's desktop reads the overlay
  only on the web.
- **The buttons' x is the system's.** The engine places the leading button 7 points in (`window_install_system_buttons`
  takes a bar's height, not an origin), where an app may ask for another: VS Code asks for 11 on macOS 26 (10 before),
  so its buttons sit 3 or 4 points left of where Electron would put them. Honouring it needs an x in that export (C++).
- **An engine that cannot** (`window_set_decorated` and the macOS button calls missing, or Linux) leaves the window
  the system's title bar, and says so; the page then draws its own below it.
- Electron's style is chosen when the window is made: a window made with the system's title bar keeps it, and its
  setters do nothing, as in Electron (`setTitleBarOverlay` throws "Titlebar overlay is not enabled").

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
- **V8 flags** (`lib/js-flags.cjs`). A Node does not know Electron's `--js-flags` switch ("bad option"). VS Code passes
  the main process's `--js-flags` to its utility processes that way, from its `argv.json` or its command line. Each
  `--js-flags=…` in an `execArgv` is therefore split into the V8 flags it holds. unbound-electron's own flags
  (`UNBOUND_ELECTRON_JS_FLAGS`) come before the app's, so the app's win.
  - The main process takes the flags of a `--js-flags=…` among its arguments, as Electron's does.
  - Each window's page gets the app's `--js-flags`: those it was started with, or appended with
    `app.commandLine.appendSwitch('js-flags', …)`. They reach the bridge's V8 as `LFJS_V8_FLAGS`.
- **On an Electron's own Node.** When unbound-electron itself runs as `ELECTRON_RUN_AS_NODE=1` on an Electron
  binary, a utility process keeps `ELECTRON_RUN_AS_NODE`, whatever `env` the app gives it. Without it, the fork would
  start that Electron's own app.
- **As threads.** `UNBOUND_ELECTRON_UTILITY_THREADS` runs them as threads of the main process (`worker_threads`), with
  the same `parentPort`, ports and exit codes. What a thread gives up:
  - its own process id (`pid` is the main process's);
  - its own working folder;
  - process-wide flags. The young and old generations' sizes become the thread's `resourceLimits`, and the other flags
    are left out, with a note on stderr;
  - its isolation: a native crash in it ends the main process.

## API coverage

"Real" means it does what Electron's does. "Partial" means it works with the limits listed under
[Not as in Electron](#not-as-in-electron). "Accepted" means it answers as a system without the feature would.

| Module | State |
| --- | --- |
| `app` | Real: lifecycle, quit sequence, paths (`getPath`, `setPath`), name, version, locale, command-line switches, `whenReady`, `focus`, `relaunch` (a new main process). Accepted: the single-instance lock (always granted), badge, Dock menu, jump lists, login items |
| `BrowserWindow`, `BaseWindow` | Real: creation options, bounds, size limits, show and hide, focus, minimize, maximize, full screen, title, close (cancelable), the events, the title bar options (`titleBarStyle`, `frame: false`, `trafficLightPosition`, `titleBarOverlay`, `setTitleBarOverlay`, `setWindowButtonVisibility`, `setWindowButtonPosition`; the buttons' x is the system's, see [the title bar](#the-title-bar)). Not yet: navigation, child windows (see below) |
| `webContents` | Real: `send`, `postMessage`, `ipc`, `loadURL`, `loadFile`, `executeJavaScript`, `insertCSS`, zoom, `getURL`, `getTitle`, `isLoading`, the load events. Accepted: devtools, printing, `capturePage` (an empty image) |
| `ipcMain` / `ipcRenderer` | Real: `send`, `on`, `once`, `invoke`, `handle`, `sendSync`, `postMessage` with ports, `sendTo` |
| `contextBridge` | Partial: `exposeInMainWorld` defines the API on the page's window (no isolated world; see below) |
| `MessageChannelMain`, `MessagePortMain` | Real, across the main process, windows and utility processes |
| `utilityProcess` | Real |
| `protocol` | Real for handlers that answer with a file (`registerFileProtocol`, `protocol.handle` with `net.fetch('file:…')`), and for `registerSchemesAsPrivileged`. Not yet: handlers answering with bytes, a string or a stream |
| `session` | Kept and given back: preloads, permission handlers, `webRequest` listeners, the user agent (`app.userAgentFallback` until it is set; by default `Mozilla/5.0 (…) AppleWebKit/537.36 (KHTML, like Gecko) LilyFrame/… Electron/… Safari/537.36`, or the user's own, `UNBOUND_ELECTRON_USER_AGENT`). Accepted: cookies, cache, proxy (empty answers) |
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
| `UNBOUND_ELECTRON_NODE` | The launcher's Node: the path of a Node 22.15 or later, or `bundled` for the package's own. Default: the `node` on `PATH` when it is recent enough, else the package's own |
| `UNBOUND_ELECTRON_TRACE_NODE=1` | The launcher prints the Node it chose, on stderr |
| `UNBOUND_ELECTRON_JS_FLAGS` | V8 flags for the main process and the utility processes, before the app's own (`lib/js-flags.cjs`). Default: `--max-semi-space-size=1`, a young generation of at most 1 MB a semi-space ([Memory](#memory)). Empty: none. The main process is started again in place (`process.execve`) for the ones its Node lacks |
| `UNBOUND_ELECTRON_UTILITY_THREADS` | Utility processes run as threads of the main process (`worker_threads`) instead of processes of their own: `1` for all, or service names separated by commas (`extensionHost,shared-process,fileWatcher`). A name also stands for the numbered ones VS Code gives (`extensionHost-1`). Off by default ([Memory](#memory)) |
| `UNBOUND_ELECTRON_FROGLIGHT` | The FrogLight executable. Default: the package's own once installed, else this repository's release build, then the main LillyFrame checkout's |
| `FROG_ENGINE` | The engine library. Default: the package's own once installed, else FrogEngine-CPP's `cmake-build-release` on macOS |
| `FROG_JSBRIDGE` | The JS bridge. Default: the package's own once installed, else this repository's V8 build (`lilyframe-jsbridge` built with `--features v8 --target-dir target/v8`), then the main checkout's V8 build, then QuickJS's. VS Code needs V8's (WebAssembly) and a bridge with the fixes listed under M2 |
| `UNBOUND_ELECTRON_FROGLIGHT_ARGS` | More FrogLight arguments for every window: `--wait 20000 --capture shot.bmp`, `--stats`… |
| `UNBOUND_ELECTRON_QUIET=1` | Only the windows' errors in the output |
| `UNBOUND_ELECTRON_HEAP_STATS` | A folder: each isolate (the main process's, each utility process's or thread's) writes its V8 heap there, space by space, every two seconds (`lib/heap-stats.cjs`), for `tools/scalpel.cjs`, which sets it ([Memory](#memory)). Not set: nothing runs |
| `FROGLIGHT_STATS` | FrogLight: a folder where each window writes `<pid>-window.json` every two seconds (its frames, their stages, its GPU textures, the JS bridge's heaps). `tools/scalpel.cjs` sets it to `UNBOUND_ELECTRON_HEAP_STATS`'s folder for its cases and its unbound run, and reads it for its Frames screen. unbound-electron passes its environment to its windows, so setting it for the app is enough; FrogLight builds without `window_stats.rs` write nothing |
| `UNBOUND_ELECTRON_SITE` | The folder the windows serve |
| `UNBOUND_ELECTRON_MAIN` | The main script of an app folder, instead of its `package.json`'s |
| `UNBOUND_ELECTRON_PACKAGED=1` | Runs the app as a packaged app: the app out of `process.argv`, `app.isPackaged` true, no `process.defaultApp` (`vscode-desktop.sh run --min` sets it) |
| `UNBOUND_ELECTRON_MARK_VERSIONS=0` | Leaves `process.versions.electron` out of the main process |
| `UNBOUND_ELECTRON_VERSION` | The Electron version claimed (43.8.3) |
| `UNBOUND_ELECTRON_USER_AGENT` | The user's own user agent, in place of the default one (`LilyFrame/… Electron/…`), as Chromium's `--user-agent=` switch replaces its own (that switch on the app's command line does the same). `app.userAgentFallback`, a session's and a webContents' user agent start from it, and an app still builds on it (Claude appends its name to the fallback). It is the user's setting: scalpel's "User agent" field and its `--user-agent` option set it. unbound-electron supplies no value for it and never will: without it the user agent says what the engine is. Empty: the default |
| `UNBOUND_ELECTRON_LOCALE` | `app.getLocale()` |
| `UNBOUND_ELECTRON_SCREEN` | The display, as `1512x982@2` |
| `UNBOUND_ELECTRON_DARK` | `1` or `0`: dark mode |
| `UNBOUND_ELECTRON_RESOURCES` | `process.resourcesPath` |
| `UNBOUND_ELECTRON_TEST_DIALOG` | Tests only: the paths a file dialog answers (separated as `PATH`'s are), or `cancel` |
| `UNBOUND_ELECTRON_TEST_MESSAGEBOX` | Tests only: the button index a message box answers |
| `VSCOMPILED`, `UNBOUND_VSCODE_ROOT`, `UNBOUND_VSCODE_DATA` | `tools/vscode-desktop.sh`: VS Code's sources, the app root, the scratch data folder |
| `UNBOUND_ELECTRON_CLI` | `tools/vscode-desktop.sh`: the launcher that starts VS Code, to run it through a package's `cli/unbound-electron` |

## Tests

`cd native/unbound-electron && npm test` runs 221 tests (`node --test test/*.test.cjs`; on 2026-11-30, 218 passed, 1 was
skipped, the `frog` loop, and 2 failed: `page-fetch`'s fetch, the main checkout's FrogLight and JS bridge then built
without the page's `net` capability granted, nothing of this folder's, and `scalpel-hardware`'s live CPU reading, which
measures this process busy for 400 ms and read 7 % while every file ran at once, passing alone; the live
`scalpel-unbound` window's run keeps 512 MB of disk free, and fails when the disk has less):

- `codec`: every type the codec carries, and its refusals;
- `transport`: framing, the token, the private socket folder;
- `ports`: channels in one process, a port given to another, relayed between two, closed when its process goes;
- `menu`: templates, roles, the quit role, checkbox and radio clicks;
- `register`: resolution of `electron` for `require` and `import`, `node:original-fs` behind an app's own hook;
- `user-agent`: `webContents.userAgent`, the session's and `app.userAgentFallback`, each following the one above it
  (Bitwarden);
- `user-agent-override`: the user's own user agent (`UNBOUND_ELECTRON_USER_AGENT`, or `--user-agent=`) in place of the
  default, the fallback, a session's and a webContents' following it and an app's addition kept; none by default;
- `utility`: a utility process, its parent port, a port given to it, its exit; the same as a thread
  (`UNBOUND_ELECTRON_UTILITY_THREADS`: which service names, its execArgv as resourceLimits, its pid, its exit code);
- `js-flags`: Electron's `--js-flags` split into V8's flags, unbound-electron's own before the app's, a utility process
  started with them (its young generation's size checked), the main process started again in place with them;
- `hello`: the example app end to end in a real FrogLight window (`UNBOUND_ELECTRON_TEST_DIALOG`). It checks 12 things
  in the page, a menu click and a clean exit.
- `package`:
  - platform names, and how a package's manifest names its native folder;
  - `make-package`'s layout, including another platform's files;
  - its refusal to replace a folder that is not its package;
  - an installed copy finding its own natives, with FrogLight's executable bit restored;
  - a package with no build for this platform, whose error names the platforms it does have;
  - with `FROG=<path to frog>`, the whole loop: `frog publish` to a folder registry, `frog add` in a copy of the
    hello app, and the app run from `.frog/` on a `PATH` without `node`, so its own Node runs it. Without `FROG`,
    this test is skipped.
- `launcher`: the Node the launcher chooses:
  - versions on either side of 22.15, with 23.0 to 23.4 refused;
  - `UNBOUND_ELECTRON_NODE`;
  - the errors when there is no Node;
  - a bundled Node without its executable bit, and links to the launcher;
  - the cmd launcher's line endings.
- `slim-icu`: the items each ICU profile keeps. When this Node loads ICU's data from a library of its own, it also
  checks what JavaScript sees with `lean` and `en`, loaded in place of the full data.
- `build-node`: `tools/build-node.sh`, against a fake Node source tree:
  - configure's options (`--pointer-compression` among them, and none that this Node's configure lacks: Node 26's has
    no `--without-corepack`), and its refusals;
  - the copy and its record, and no second build;
  - a tarball, and `--shared`;
  - `make-package --build-node`.
- `unprompted-port`: a utility process posting to a window's page on a timer of its own (VS Code's pty host and a
  shell's output), with nothing on the page's side to wake it: each message reaches the preload's port and the page's
  promptly, as objects and as bytes (`test/fixtures/unprompted-port`).
- `page-fetch`: a window's page fetching from its main process's HTTP server, as VS Code's workbench fetches its
  gallery: an Electron renderer's network, the local network included; FrogLight's `--net off` still takes it away
  (`test/fixtures/page-fetch`).
- `vscode-builtin-extensions`, `vscode-desktop`: the built-in extensions packaged into the app root from sources left
  unchanged, and the app root `tools/vscode-desktop.sh` builds and runs.
- `vscode-parity`: what `tools/vscode-parity.cjs` reads from its runs (a shot's token colours and buttons, the menu
  bar's Open Recent), the probe extension it packs, its table, the steps (the web's in-page dialog typed into), why an
  install did not activate.
- `scalpel`: `footprint`'s tables read (in bytes or rounded units, one process or several, the "Shared with" sections
  and the `(nofootprint)` categories left out), each category's group (every byte in one), a tree dissected and
  summarized, the tables printed side by side; `lib/heap-stats.cjs` (nothing without its variable, a thread's heap apart
  from its process's); and, on macOS, a live Node dissected, its groups making its footprint and its heap read beside it.
- `scalpel-ui`, `scalpel-hardware`, `scalpel-pick`, `scalpel-frames`, `scalpel-identity`, `scalpel-unbound`,
  `scalpel-i18n`: scalpel's interface, its model driven on fixtures (`ps` and `footprint` outputs, trees, samples): the
  trees listed, named and listed again on their own, scalpel's own among them and cut out of the one around it, a tree opened down to its V8 spaces, the mark and its differences,
  two trees compared, then split into two trees side by side (each side its own lines, Tab, a click, the pivot and the
  measure shared, both sampled), a tree asked for in a pane of its own and adopted there, auto,
  the JSON saved, back and quit, the terminal given back; the hardware's parsers (`proc_pid_rusage` read through
  JavaScript for Automation, ioreg's GPU clients, `nettop`) and their rates; processes picked by hand and compared; a
  FrogLight window's frames; the window's name, title bar and icon; the experimental unbound run on a fake Electron app,
  its settings chosen by key, click and typing, passed to its windows' FrogLight and its main process (the app saying
  `app.getLocale()`), kept for the app's next run, and FrogLight's refusal found in its log;
  every screen drawn in the five languages with no string missing, French's spaces before `: ; ? !`. And, when FrogLight
  is built, the LilyFrame window itself on a live tree, run hidden through `SCALPEL_WINDOW_TEST` (its steps, then one
  report a screen), and tiled: split side by side and one above the other, a divider let go, dragged as a hand would
  (the pointer every 8 ms, the share kept by the main process) and moved from the keyboard, the keys from pane to pane,
  a pane dragged by its grip to the middle of another (carried shrunk, the other making room at once in its place, the
  drop drawn where it will land, saying it swaps; let go, the two swapped and nothing carried any more) then
  near another's edge (put beside it), panes closed back to one, each pane's box measured in pixels, its size classes
  as wide and high as it is, nothing in it wider than it, a new pane at its top (a split's on the running trees, the pane split keeping its tree), a narrow one's last crumb
  whole and its tools on three lines at most, the back button in each head that has somewhere to go back to (a compact
  pane's too) and pressed, back to the running trees; and the window's bar, a press on it dragging the window but on what does something,
  the language's menu over the panes, never clipped by the bar.
- `scalpel-tiles`: the panes' tree: split, closed, resized by its path, each pane's place, the pane beside one, a
  divider moved from the keyboard, the way a pane is best split, two panes swapped, a pane dragged onto another's side
  or middle, a tree read from anywhere made sound.
- `scalpel-run-settings`: an unbound run's settings made sound from a saved file, stepped round, what they pass and how
  it is said, the more arguments read as `UNBOUND_ELECTRON_FROGLIGHT_ARGS` reads them, a refusal found; and every option
  of every window setting given to the real FrogLight, which reads them all before it needs a page: each one accepted.

`tools/vscode-parity.cjs` runs one scenario on VsCompiled's web and desktop editions and prints one table (see
[Parity with the web edition](#parity-with-the-web-edition)); it needs both built.

On the Rust side:
- `lilyframe-host`'s `electron` tests: frames, endpoints, the app's schemes, and a window and its main process over
  a socket pair (IPC, `sendSync`, scheme requests asked once);
- `lilyframe-compiler`'s `site` tests: resolution through an installed scheme authority;
- `lilyframe-jsbridge`'s tests:
  - `window_post_message_hands_over_the_ports_it_transfers`;
  - `an_import_map_a_script_inserts_maps_the_imports_after_it`.
- FrogLight's: `an_electron_page_has_the_network_of_a_renderer`, the scripted steps (`a_last_wait_ends_the_steps_when_it_is_over`,
  `a_chord_names_its_modifiers_and_one_key`), and `tests/shots.rs` (a `--shot` mid-run, read back by pixel).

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
| The bundled build: the extension host never sent its ready message (no file search, no extensions) and the shared process "did not receive configuration within 30s" | A utility process's `process.parentPort` holds the main process's messages until the module listens for `message`, and again after its last listener goes, as Electron's: VS Code posts the payload right after the fork, before a big bundled module has loaded |
| The Extensions view: "Failed to fetch https://open-vsx.org: the host did not grant the 'net' capability" (the workbench fetches its gallery from the renderer) | Runtime: FrogLight's `--electron` gives the page an Electron renderer's network (every origin, the local network, no web page's limits; `--net` still decides). Repro without VS Code: `test/fixtures/page-fetch` (9ef94c50) |

Configuration, not runtime (VsCompiled's own product settings and build, outside `src/`):

| Blocker | Fix |
| --- | --- |
| Built-in extensions failed to activate ("Cannot find module …/out/extension.js"): VsCompiled's tree has only their web build | `tools/vscode-builtin-extensions.cjs` packages them into the app root as VS Code's product build does (each one's `esbuild.mts`, `main` from `/out/` to `/dist/`), from unchanged sources: 29 bundled, 74 linked, 5 left out as the product leaves them (d4833327) |
| No extension gallery (Code - OSS ships none) | `product.json`'s `extensionsGallery`: open-vsx, as the web edition (VsCompiled bfe43b05) |
| "Extension 'ms-python.python' CANNOT use API proposal: testObserver" (debugpy: `portsAttributes`) | `product.json`'s `extensionEnabledApiProposals`, the list the web edition already grants (VS Code 1.148.0's; VsCompiled 584361bb) |
| The Extensions view offered "Install Pre-Release" (Red Hat's YAML) where the web edition offers "Install": VS Code reads a missing `quality` as not stable and then prefers pre-releases | `product.json`'s `"quality": "stable"`, as the web edition's `productConfiguration` declares it (VsCompiled 751b6f65) |

The harness, not the app (FrogLight's scripted runs):

| What it looked like | What it was |
| --- | --- |
| The terminal's output one input late | FrogLight captured as soon as its last step was read, before a trailing `--wait` (cf9003e0). The pty host's output reaches the page within 1–15 ms (`test/unprompted-port`, 63b9dafa) |
| `cmd+p` typed a bare `p` | `--key`/`--chord` knew no `cmd` and dropped unknown names (357b8368) |

### Open items

These are precise; each says whose it is.

1. **Installed extensions show no icon** (runtime, not investigated yet). The gallery's icons (https) are drawn in
   the Extensions view; an installed extension's (a `vscode-file://` image of its own folder, outside the app root)
   is blank. VS Code's protocol handler serves images from any folder, so the request probably never reaches it, or
   FrogLight's image loading does not go through the window's `REQUEST protocol`. Next step: a fixture whose page
   shows an `<img>` of a custom scheme outside its app folder.
2. **VsCompiled's no-chat branch breaks its desktop-only contributions** (VsCompiled's sources, not the runtime; not
   patched here). What the bundled desktop logs at startup:
   - `IChatService.chatModels.read` and `requestInProgressObs.read` are not functions (stubs), several times;
   - `browserView.chatAgentTools`: "Cannot read properties of undefined (reading 'addTool')" (`createToolSet`);
   - missing services: `missionControlSharingService` (`workbench.contrib.tunnelHost`), `computerUseSetupService`
     (`workbench.contrib.chat.computerUseHelperApp`), `ILanguageModelToolsConfirmationService`
     (`chat.nativeBuiltinTools`), and earlier `agentHostAdvertisedAuthenticationResolver`, `agentHostByokLmHandler`.
   The workbench survives them; the web build never instantiates them.
3. **The title bar: the buttons' x** (C++). The options are applied ([the title bar](#the-title-bar)): VS Code's
   desktop draws its own title bar, command center and layout buttons included, at the top of an undecorated window,
   with the system's buttons in its top left (FrogLight's log: "the system's window buttons in the page's title bar
   (34 points)"). What is left: the engine places the buttons 7 points in, as the system does, so VS Code's
   `setWindowButtonPosition({x: 11, y: 10})` moves them vertically only. Honouring x needs an x in
   `window_install_system_buttons`, a FrogEngine-CPP export.
   - Checked by FrogLight's frame captures (dev and `--min`): the page fills the window (1440 × 852 points, as the
     window's bounds), so there is no second bar. AppKit's buttons are not in those captures, and a capture of the
     real window (`screencapture -l`) and a drag by hand need Screen Recording and Accessibility permissions this
     check did not have; the drag is covered by FrogLight's tests (`drags_at`).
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
11. **Glyphs missing from the system's fonts are boxes** (FrogLight's font fallback). The user's zsh prompt (Nerd
    Font symbols) in the terminal, and "⇔" in an extension's name in the Extensions view.
12. **Shared extensions with the web edition: not by default** (a proposal; `vscode-desktop.sh`'s `--extensions-dir`).
    Pointed at a copy of `~/.vscompiled/extensions` (APFS clone), the desktop lists all six of the web's extensions as
    installed, and Python, its debugger and its environments activate on a `.py` file (their darwin-arm64 builds suit
    both editions). But on its first start it wrote its own `extensions.json` into that folder, a manifest the web
    edition does not keep. The two editions would write one folder with two bookkeepings, and nothing serializes an
    install in one against the other running. Proposed: the desktop keeps its own folder, seeded on its first start
    with a copy-on-write clone of `~/.vscompiled/extensions` (no space, nothing written into the web's folder), and
    an explicit option to share it for whoever wants one set.
13. **The web edition's copies of the configuration** (VsCompiled). `lilyframe/workbench.html` keeps its own
    `extensionsGallery` and `quality`, and `lilyframe/extension-api-proposals.js` its proposals. Both now live in `product.json`;
    the copies can go once the web bundle is rebuilt from it.
14. **A utility process exits with 1 when the window is killed** (runtime, to check on a normal quit). VS Code's main
    process logs "[UtilityProcessWorker]: terminated unexpectedly with code 1" when the harness kills the window's
    FrogLight. Electron's main process ends its utility processes first on a normal close.
15. **A FrogLight restyle bug, found while building M1** (FrogLight, not this layer). Removing a class whose rule set
    `font-family` (for example `p.x { font-family: inherit }` over `p { font-family: monospace }`) renders the
    initial serif instead of the restored family. A reproduction is in the session notes
    (`froglight-restyle-type-selector-font-repro.html`). `examples/hello` avoids it: its `.idle` state changes only
    the colour.

### Parity with the web edition

`node tools/vscode-parity.cjs [--only web|desktop] [--out <folder>] [--keep]` runs one scenario on VsCompiled's web
edition (LillyFrame: `lilyframe/workbench.html` in FrogLight, with `launch.sh`'s arguments) and on its desktop edition
(the bundled build on unbound-electron), and prints one table. The keys are FrogLight's scripted steps (`--chord`,
`--type-text`, `--key`), as a person would type them; nothing is injected into either edition. Each check reads a
shot (`--shot`) or a file the editions write:

| Check | What is done | What counts |
| --- | --- | --- |
| colours .ts, .py | Quick Open on each file | Three or more token hues in the editor's region (all `mtk1` gives none) |
| terminal echo | "Terminal: Create New Terminal", then ` echo parity-terminal-ok \| tee <file>` typed | The shell wrote the file |
| extensions search | The Extensions view, "yaml" typed | The gallery's Install buttons in the view (open-vsx answered) |
| install (VSIX) | "Extensions: Install from VSIX" with a VSIX packed by the script (no download) | The probe extension activated and wrote a file into the folder |
| Save As | hello.ts, then ⇧⌘S, the dialog answered | The new file holds hello.ts's text |
| Open Recent | A second run: ⌃R, the folder's name typed | A row's highlighted match in the Quick Pick (and, on the desktop, the folder in File > Open Recent) |

Everything is scratch: the folder, each edition's data (the web's `HOME`, so its `~/.vscompiled`; the desktop's
`UNBOUND_VSCODE_DATA`), the shell's history (`HISTFILE`, an empty `.zshrc`, a leading space on the command).

The run of 2026-11-29, 22:38 (load average 14.4 / 19.1 / 15.9 at the web's start, 5.1 / 14.2 / 14.4 at the
desktop's; each edition two runs, 73 s and 35–36 s):

| Check | Web edition | Desktop on unbound-electron |
| --- | --- | --- |
| colours .ts | ok (9 token hues) | ok (9 token hues) |
| colours .py | ok (9 token hues) | ok (9 token hues) |
| terminal echo | ok (echo came back) | ok (echo came back) |
| extensions search | ok (open-vsx's Install buttons) | ok (open-vsx's Install buttons; "Install", not "Install Pre-Release", since 751b6f65) |
| install (VSIX) | FAIL (in-page dialog: `EACCES` on the folder above the VSIX) | ok (installed, activated) |
| Save As | ok (hello.ts's text) | ok (hello.ts's text) |
| Open Recent | FAIL ("Nothing opened recently") | ok (the folder matched in the Quick Pick, and listed in File > Open Recent) |

The web edition's two failures are its own (VsCompiled's web edition, not this runtime):

- **Open Recent**: "Nothing opened recently". VS Code's browser build drops `file:` folders from its recent list
  (`src/vs/workbench/services/workspaces/browser/workspacesService.ts`: "we cannot support to switch to local
  folders"), although the web edition opens local folders. The folder is in its storage (`recently.opened`).
- **Install from VSIX**: the web edition's open dialog is VS Code's in-page simple file dialog (no system dialog
  answers it, so the script types the path there). As the path is typed, the dialog lists each folder it passes
  through, and `--folder-access limited` refuses the scratch folder above the opened one (`EACCES`). The dialog then
  says "The path does not exist" and does not accept the path, although it lists the VSIX. Putting the VSIX inside
  the opened folder made no difference (tried).

The desktop's were runtime gaps, each fixed in unbound-electron or FrogLight with a reproduction that has no VS Code
in it (see [Fixed on the way](#fixed-on-the-way)), or configuration (the same section's second table).

### Memory

Measured with `tools/measure-tree.cjs` on the night of 2026-11-29 to 30 (macOS 27, Apple M1 Pro). It counts every
process in each tree, language servers included. Every case ran the same scenario:

- **What ran.** VS Code 1.148 (Electron 43.8.10) from `/Applications`, against VS Code's desktop on
  unbound-electron, bundled and minified (`vscode-desktop.sh run --min`, packaged as VS Code's own builds run).
- **Profiles.** Each case had a fresh profile of its own in `$TMPDIR`:
  - VS Code: `VSCODE_PORTABLE`, with `--user-data-dir`, `--extensions-dir` and `--shared-data-dir`;
  - the desktop: `UNBOUND_VSCODE_DATA`, and `VSCODE_PORTABLE` in case it ever started VS Code's own app.

  The user's own VS Code and its profile were not touched.
- **The folder.** A scratch folder holding `hello.ts`, `hello.py`, `package.json` and `tsconfig.json`, opened with the
  first three files on the command line.
  - In every case, TypeScript's two servers, its typings installer and the JSON language server run.
  - Only built-in extensions are installed, so `hello.py` has no language server in any case.
- **Settings.** The same everywhere:
  - no start editor, no secondary side bar, no tips;
  - AI features off;
  - updates, telemetry, extension updates and experiments off;
  - workspace trust off.
- **Runs.** A warm-up of 40 s for each runtime, to warm the disk cache. Then the cases of a series in turn, twice,
  each sampled 3 times from 45 s after start, 3 s apart. Compare cases within a series: between two series the same
  case moved by up to 40 MB.
- **Load.** The load average was 8.0 when the first series began and 1.6 to 6.3 at the start of the others. 5.6 to
  6.0 GB of the 7 GB of swap were in use. Other sessions were working.

#### The Node processes' V8

On unbound, the main process, VS Code's utility processes and the language servers are Node processes. In VS Code they
are Electron's, running the same bundles. What differs most is how each V8 is built:

| V8 | Version | Pointer compression |
| --- | --- | --- |
| Electron 43.8.10 (VS Code's processes) | 15.0.245.31 | On |
| Homebrew's Node 26.5.0 | 14.6.202.34 | Off |
| Electron 44.10.0, run as Node (Node 24.22.1) | 15.2.124.45 | On |
| The `v8` crate 152.2.0 (the bridge: unbound's windows) | 15.2 | Off here. On in `lily/vscompiled-web-memory` (1f340c24) |

With pointer compression, a reference on V8's heap takes 4 bytes rather than 8.

unbound should run on a Node built with pointer compression: `build-node.sh --pointer-compression` builds one. It could
not be built on this machine: the build needs about 8 GB of free disk (its `out/` was past 4 GB before V8 was done),
and there were 4.5 GB. An Electron's own Node stands in for it here:
- **Which.** The Electron 44.10.0 of an app installed on the machine (Fluxer), run with `ELECTRON_RUN_AS_NODE=1` and
  named by `UNBOUND_ELECTRON_NODE`. Its V8 is configured as Chromium's.
- **Native modules.** Every one of VS Code's loads on it but kerberos (`libgssapi_krb5.so.2` is missing), which fails
  on Homebrew's Node too.
- **Why not VS Code's own Electron.** It refuses native modules that Microsoft did not sign (library validation).

#### Series 1: each Node, with and without a small young generation

`--max-semi-space-size=1` caps the young generation at 1 MB a semi-space. V8's default cap is 16 MB without pointer
compression and 8 MB with it, and a busy process grows to it. The flag is `UNBOUND_ELECTRON_JS_FLAGS`'s default.

| | Processes | Footprint (median, range) | / VS Code |
| --- | --- | --- | --- |
| VS Code 1.148 | 11 | **976 MB** (965–987) | 100% |
| unbound, Homebrew's Node, no V8 flag | 9 | 1666 MB (1633–1699) | 171% |
| unbound, Homebrew's Node, `--max-semi-space-size=1` | 9 | 1566 MB (1560–1570) | 160% |
| unbound, pointer compression, no V8 flag | 9 | 1046 MB (1010–1081) | 107% |
| unbound, pointer compression, `--max-semi-space-size=1` | 9 | 1038 MB (1034–1041) | 106% |

By role (median footprint, MB; "pc" is pointer compression):

| Role | VS Code | Homebrew | Homebrew, flag | pc | pc, flag |
| --- | --- | --- | --- | --- | --- |
| The page: Chromium's renderer + GPU process + network service / FrogLight's window | 267 + 172 + 8 | 699 | 710 | 680 | 689 |
| TypeScript's servers (2) | 175 | 393 | 410 | 143 | 144 |
| Extension host | 99 | 225 | 131 | 72 | 58 |
| JSON language server | 74 | 84 | 80 | 27 | 33 |
| Main process | 74 | 78 | 68 | 40 | 34 |
| Shared process | 45 | 95 | 77 | 28 | 27 |
| TypeScript's typings installer | 35 | 61 | 61 | 34 | 33 |
| File watcher | 28 | 32 | 30 | 21 | 20 |

- **Pointer compression settles the Node side.** Those processes take 349 MB, against 530 MB for the same ones in VS
  Code, and 968 MB on Homebrew's Node (34% less than VS Code, where Homebrew's Node was 83% more).
- **The young generation's flag** saves 100 MB on Homebrew's Node, mostly in the extension host (225 → 131 MB). With
  pointer compression it saves 8 MB, within the noise.
- **What it costs.** It was timed with TypeScript checking `hello.ts` three times in one process, three rounds each:
  - on Homebrew's Node, 13% slower (1.47 → 1.66 s; 37 scavenges, then 1100), and 31% smaller (498 → 345 MB);
  - on the Electron's Node, about the same time (1.32 → 1.33 s, within the noise), and 36% smaller (246 → 158 MB).

  It stays on by default. `UNBOUND_ELECTRON_JS_FLAGS=` turns it off.
- **The language servers do not get it.** Extensions fork them with an `execArgv` of their own, so only `NODE_OPTIONS`
  would reach them. `NODE_OPTIONS` would also reach every Node run from the terminal and every program debugged, so
  it is not set. Electron does not pass its V8 flags to those processes either.

#### Series 2: utility processes as threads

With pointer compression and the flag, and utility processes run as processes or as threads
(`UNBOUND_ELECTRON_UTILITY_THREADS=1`):
- **As processes:** 1072 MB (1060–1080), 9 processes.
- **As threads:** 1032 MB (1032–1033), 6 processes.

The main process grows from 37 to 126 MB. The extension host (72 MB), the shared process (32 MB) and the file watcher
(20 MB) are no longer processes of their own. That saves 40 MB, as estimated. It stays opt-in: a native crash in one
thread ends them all.

#### Series 3: the window

FrogLight's window was 680 to 710 MB, against 447 MB for Chromium's renderer, GPU process and network service. Another
session's branch, `lily/vscompiled-web-memory`, already cuts VsCompiled web's window. It was measured here without
merging it, on pointer compression with the flag:
- **Its FrogLight.** It was built in a scratch folder: this branch's sources, with that branch's `renderer.rs`.
- **Its bridge.** That branch's own build was used as it is.

| | Window | Tree (median, range) |
| --- | --- | --- |
| This branch's FrogLight and bridge | 703 MB | 1076 MB (1067–1086) |
| Layer targets shared between layers never open at once (bfa4fab5) | 443 MB | 810 MB (795–825) |
| Also that branch's bridge (pointer compression 1f340c24, Latin-1 sources 5a0ef849, mapped sources 18c53e8e) | 363 MB | 718 MB (701–736) |
| Also the utility processes as threads | 360 MB | **697 MB** (684–711) |

**The best tree, 697 MB, is 71% of VS Code's 976 MB: 29% less.** That branch merges into this one without a
conflict. Merging it is the user's call.

The window's V8 flags (`LFJS_V8_FLAGS`, series 4, on the best tree) gain nothing:
- `--max-semi-space-size=1` measured 723 MB, against 705 MB without.
- `--optimize-for-size`, in the Node processes too, measured 693 MB. In VsCompiled web it has also been seen to end
  FrogLight silently 40 to 95 s in.

#### Where it stands

| | VS Code 1.148 | unbound, best |
| --- | --- | --- |
| The page / the window | 447 MB | 360 MB |
| The Node side: main and utility processes, language servers | 530 MB | 337 MB |
| **Total** | **976 MB** | **697 MB** |

The window by category, in the best tree (`footprint -p`). In the 22:56 run, Chromium's renderer and GPU process gave:

| Category | FrogLight's window | Chromium |
| --- | --- | --- |
| V8's pages (VM tag 255) | 132 MB | 200 MB (renderer) |
| Malloc / PartitionAlloc | 86 MB | 97 + 14 MB |
| Graphics: IOSurface, owned (unmapped), IOAccelerator | 56 + 33 + 16 = 105 MB | 142 MB (GPU process) |

The Node side: TypeScript's servers take 143 MB, the typings installer 34 MB, the JSON server 34 MB, and the main
process with its three threads 126 MB.

#### What the memory is made of (`tools/scalpel.cjs`)

`tools/scalpel.cjs` starts each case as `measure-tree` does and reads every process of its tree with `footprint`, one
process at a time. It sorts each category of memory into one group:

| Group | Categories |
| --- | --- |
| JS heap | V8's pages (VM tag 255, "App-Specific Tag 16") |
| DOM | Oilpan's pages (tag 252) |
| native heap | malloc's zones, PartitionAlloc (tag 253), Chromium's other allocations (tag 254) |
| graphics | IOSurface, IOAccelerator, GPU memory the process owns unmapped, Core Animation, Core Graphics, images |
| code & data | `__DATA` and the other segments of libraries, dyld |
| files, stacks, page tables | mapped files, threads' stacks, page tables |
| other | everything else |

It prints one table a case (role by role, the groups as columns), each role's biggest categories, and the cases side
by side. In unbound's processes it also reads each isolate's V8 heap, space by space: it sets
`UNBOUND_ELECTRON_HEAP_STATS`, and each isolate (the main process's and each utility process's or thread's) writes its
heap there. `--pid <pid>` dissects a tree that is already running, and `--json` writes everything it measured.

**Interactive.** With no case, `node tools/scalpel.cjs` opens its interface (`tools/scalpel-ui.cjs`): in a LilyFrame
window, `tools/scalpel-window`, an app on unbound-electron, when FrogLight is built and there is a terminal to start
from; in the terminal itself with `--menu`, in raw mode, the terminal given back as it was on quitting. One model draws
both: `update(state, input)` takes a key, a click or what an effect brought back, `view(state)` is plain data, and
whatever touches the machine (`ps`, a sample, a file) is only asked for, so the tests drive it on fixtures.
- **The trees running now**: unbound-electron's, FrogLight's (said as what they run, native or unbound-electron's, and
  whether the JS bridge is in them), Electron apps (VS Code one of them, named after its bundle like the others) and
  Chromium apps, each with its processes and its memory: its footprint without the GPU's memory first, then, in
  parentheses (gold in the window), the whole with it, which on Apple silicon is the same RAM. One osascript reads every
  process's footprint from its rusage (`ri_phys_footprint`, top's MEM: about 0.15 s of CPU for 150 processes, where
  `top -l 1` costs 1.5 s), every 10 s at most, beside the list, never holding it up. `footprint -p` reads the GPU's
  part, in the processes that hold it: the main process, Chromium's GPU process and the FrogLights (measured on eight
  apps, every other process held 0.1 MB of it at most), about 0.08 s of CPU each, so every 30 s, a new one with the
  next read. With nine apps open that is about 5% of one core while the list is shown. Until the first read, and off a
  Mac, the list shows RSS, said so: it leaves out compressed and swapped pages (an app idle for long can show 131 MB of
  RSS for a 929 MB footprint). The biggest comes first, by the memory without the GPU's. A tree's screen says the same
  on its Memory tab and its headline: without the GPU's memory, the whole in gold beside it. ↑↓ and ⏎ or `1`–`9` open one, `p` takes a pid (the tree is then named after its program), `s` picks processes
  by hand. The list lists itself again at the trees' interval (5 s, 2 s at least; not while a pid is being typed), the
  selection staying on its tree, which may have moved. Scalpel itself comes last, a FrogLight tree tagged *self*: from
  `node tools/scalpel.cjs` (its `launcher`) down to its window, without the `ps`, `lsof` and `footprint` it runs to read
  the others. Started from a terminal inside another app's tree (Claude's, VS Code's), it is cut out of that tree, in
  the list and in that tree's samples; an app it started on unbound-electron (`x`) is listed on its own in turn.
- **A tree**, as spark opens a profile: its footprint, then by role, process, group, category and, in unbound's
  isolates, V8 space, each line with its MB, its share of the tree and a bar. ⏎ or → opens a line, ← closes it, `e`
  opens all; `g` puts the groups first (who holds the JS heap); `t` shows the role table and the groups' bar.
- **Beyond memory** (`tools/scalpel-hardware.cjs`), `v` and `V`: the same tree sized by CPU (performance and efficiency
  cores apart), GPU time, GPU memory, energy, disk, network or threads, a tab each, and the whole machine's.
- **A process** (`i`): every category, biggest first, with its group, and what it takes of the machine, a tile a measure
  with how it went over the last minute. **The V8 heaps** (`h`). **Frames** (`f`, on a FrogLight window): frames a
  second, those longer than a 60 Hz frame, the work and the gaps between presents at percentiles, the work stage by
  stage, the slowest frames, the GPU textures and the JS bridge's heaps, from what the window writes under
  `FROGLIGHT_STATS`. `?` says what each line means.
- **Picked by hand** (`s`): every process of every tree, filtered by name, role, app or pid (`/`), ticked with space,
  then summed as one tree.
- **Compare** (`c`): two trees, a tree and a pick, or two picks, side by side: memory by group, role and category, the
  difference in MB and %, and every other measure.
- **Split view** (`w`, from a comparison): the two trees side by side, each a tree of its own, with its own lines open and
  its own selection. One side has the keys at a time (Tab, or a click on it, gives them to the other); ⏎, →, ←, `e`
  and `1`–`9` act on that side, `g` and `v` on both, since the two stay grouped and measured alike to be read across.
  Both are sampled together (`r`, auto). `w` or `q` goes back to the table.
- **Panes** (`n` on the list, the tree selected; in the split view, the side that has the keys): the window is tiled as
  i3 tiles a screen (`tools/scalpel-tiles.cjs`, a tree of splits). The tree opens in a new pane beside the one with the
  keys, side by side when that pane is wider than tall, one above the other when taller, its own model and its own keys,
  sampled at once, auto on, with the history it had. The two buttons in the window's title bar split the pane with the
  keys side by side or one above the other, and so does `n` on a tree: the new pane opens on the running trees, the
  pane split keeping its tree. Each pane's head (the window's bar, for a pane alone) has a back button, ‹, before its
  crumbs wherever there is somewhere to go back to: a narrow pane shows its last crumb alone, and the button is then
  the way back (`q` too). Panes are drawn as Hyprland draws
  its windows: gaps around and between them, rounded, a ring round each, the one with the keys in a gradient. A click
  in a pane, or ⌥ and an arrow, gives it the keys; the dividers in the gaps are dragged to share the space again,
  double-clicked to share it evenly, or moved with ⌥⇧ and an arrow. A pane is moved by the grip at the left of its head,
  or pressed anywhere in it with ⌃ held, and dragged: it lifts and follows the pointer, shrunk round the point it was
  taken by (to a third of the window or less), and over another pane the others make room at once, laid out as letting
  go would leave them, with where it would go drawn, half of that pane on the side nearest the pointer (let go, the two
  share that place, the moved one on that side) or all of it in its middle (let go, the two swap). Let go, it flies to
  its place, growing back; Esc, or letting go elsewhere, flies it back where it was. A press on the window's bar
  drags the window, but on its buttons, its fields and a crumb that goes back. A pane's × closes it, or `q` from its
  list: what was beside it takes its place and the keys, the app quitting with the last one; closing stops what the
  pane ran (an experimental run). One pane alone fills the window unframed, as before. Every change of the panes is
  animated: a new pane is drawn in its box first, unseen, then pops in (fading in from a little smaller) while the
  others slide to make room; a closed one pops out the same way; panes moved or resized slide to their places. A divider dragged follows the
  pointer at each frame (its moves read once a frame, the last one laid out), and while a divider is dragged or a pane
  carried, the panes' new views wait for the gesture's end, a screen taking longer to draw than a frame. Each pane
  fits the size it is given: under 820 pixels wide, its list of trees goes to two lines; under 600, its head keeps only
  its last crumb and its tools their names, a tree's bars and histories go and its tables scroll in their cards; under
  400, the shares and the tools that would do nothing go; under 440 pixels high, the tiles' explanations. A window
  under 600 pixels wide shrinks its bar alike (the brand to its icon, the themes to their symbols), under 400 leaves out
  the split buttons. A screen shown anew starts at its top, and the language's menu opens over the panes. Not in the
  terminal.
- **Experimental** (`x`, on an Electron app): the app started a second time on unbound-electron, from its own bundle,
  with a scratch home and profile, and compared with itself (`tools/scalpel-unbound.cjs`); `q` stops that run. VS Code
  is kept further apart, as its confirmation says (`vscodeIsolation`): it runs portable (`VSCODE_PORTABLE`), with
  `--user-data-dir`, `--extensions-dir` and `--shared-data-dir`, all in the run's scratch folder, no extension, and
  user settings that turn off its updates, its extensions' and its telemetry; nothing of the user's VS Code is read.
  Before it starts, its confirmation sets **its settings** (`tools/scalpel-run-settings.cjs`), each at `default` first,
  which passes nothing. For every window of the app, FrogLight's options, appended to `UNBOUND_ELECTRON_FROGLIGHT_ARGS`
  as a JSON array: the network (`--net`: the web, `*`, every origin but the local network; its files, `site`; none,
  `off`; by default an Electron renderer's, every origin and the local network), the page's zoom (`--page-zoom`), the
  trackpad's pinch (`--pinch-zoom`), Ctrl and the wheel (`--wheel-zoom`), the zoom at start (`--zoom`), the wheel's
  scrolling (`--wheel`), whose scroll bars (`--scrollbar`), light or dark (`--color-scheme`, and
  `UNBOUND_ELECTRON_DARK` for `nativeTheme`), the GPU interface (`--renderer`), the whole home folder (`--folder-access
  user`), the page's own clipboard (`--grant clipboard-write`, or `clipboard-read,clipboard-write`), and any other
  option typed (split on spaces, or a JSON array of strings). For its main process, variables: V8's own young
  generation (`UNBOUND_ELECTRON_JS_FLAGS` empty), utility processes as threads (`UNBOUND_ELECTRON_UTILITY_THREADS=1`),
  the locale (`UNBOUND_ELECTRON_LOCALE`), errors only (`UNBOUND_ELECTRON_QUIET=1`), and the user agent, typed
  (`UNBOUND_ELECTRON_USER_AGENT`, which `app.userAgentFallback`, the sessions and the pages start from): empty, LilyFrame's
  own, and the variable is not passed, nor the one scalpel's own environment may hold. Scalpel offers no value for it,
  no preset, no example: the user types theirs. `--user-agent <value>` (or `--user-agent=<value>`, in the terminal or the
  window) gives it for every run until scalpel quits, in place of each app's field, which then shows it read-only and
  keeps its own; `--user-agent ''` keeps LilyFrame's own. `↑` `↓` choose one, `←` `→` or a
  click its value, `0` puts them all back; the card says what each does and what the run will pass, flags and
  variables, to run it again by hand, and so does the run's first log line (`its settings: …`). They are kept for
  each app, by its bundle, and the window saves them in its `userData`, `run-settings.json`, when a run starts after
  they changed. A window's FrogLight refusing an option (it prints `froglight: <problem>` and its usage, then ends) is
  found in the log and said: change the run's settings.

A tree opened samples itself again every 5 s (auto, on from the start: `a` stops it and starts it again, `+` and `−`
change the interval), `r` samples at once, `m` marks a sample and
every line then shows its difference against it (`u` unmarks), `s` saves the JSON (`--json`'s shape, with what each
process took of the machine; `scalpel-<tree>-<time>.json` without `--json`), and `q` goes back (it quits from the list).
The window draws its own title bar, with its title and icon and macOS's buttons, and a glow behind it tinted by where
one is: the accent on the list, unbound-electron's purple, FrogLight's, Electron's or Chromium's colour on a tree, two
colours from left to right on a comparison or a split view (each side of which has the same tint along its top), the
warning colour on an experimental run; it fades from one to the next. Its toolbar holds on one line: saving is an icon
and *JSON*, the experimental run a chip. It follows the system's theme or keeps
a light or a dark one (`d` goes to the next). The keys along its foot are buttons: a click on one is that key (↑ and ↓ apart). Its page keeps
the focus through its redraws: LilyFrame leaves the focus on an element taken out of the page, where the keys then go,
never reaching the page's own listener (a browser gives the focus back to the body, the HTML "focus fixup"), so the page
writes a region again only when what it shows changed and focuses the same control again, or blurs it, after each view.
`SCALPEL_TRACE=1` prints each input the page sends and each view sent back, with the time, on stderr. The interface speaks English, French, Spanish, German and Portuguese (`tools/scalpel-i18n.cjs`,
the translations in `tools/scalpel-strings.cjs`): `--lang fr`, `L` for the next one, or the window's picker, which the
window remembers. What names something (roles, macOS's categories, V8's spaces, a frame's stages, units) stays as it is,
and so do scalpel's printout and its JSON.

It ran at 00:57 on 2026-11-30, twice for each case, 2 samples from 45 s, 3 s apart. The load average was 18.9 at the
start and 7.1 at the end, with 4.0 GB of swap in use. The cases:

- **VS Code 1.148**, isolated as in the series above.
- **unbound.** The Electron's Node, `--max-semi-space-size=1`, utility processes as threads, this branch's bridge, and
  this branch's FrogLight. That FrogLight presents 2 frames a second at rest and gives back the window layer's spare
  drawables ([FrogLight](froglight.md), "Drawing and memory").

| MB (medians of 4 samples) | VS Code (11 processes) | unbound (6 processes) | unbound − VS Code |
| --- | --- | --- | --- |
| JS heap | 557 | 404 | −153 (−27%) |
| native heap | 306 | 177 | −128 (−42%) |
| graphics | 143 | 88 | −55 (−39%) |
| code & data | 29 | 17 | −12 |
| stacks | 8 | 4 | −4 |
| page tables | 11 | 6 | −5 |
| other | 24 | 22 | −2 |
| **total** | **1078** | **719** | **−360 (−33%)** |

The runs gave 1111 and 1045 MB for VS Code, 714 and 722 MB for unbound. VS Code measured about 100 MB more than in
series 1 under a heavier load: compare the cases of one run.

Role by role (MB):

| Role | VS Code | unbound | Its biggest categories |
| --- | --- | --- | --- |
| The page | renderer 293, GPU process 169, network 8 | window 323 | renderer: V8 171, PartitionAlloc 105. GPU process: IOSurface 98, GPU memory 30 unmapped and 14 mapped. Window: V8 112, Malloc Small 91, IOSurface 37, GPU memory 33 unmapped and 15 mapped, "Owned physical footprint (unmapped)" 18 |
| TypeScript's servers (2) | 181 | 169 | V8 138 and 126: the same JS on either side |
| Main process | 88 | 143, with its three threads | VS Code: PartitionAlloc 44, V8 28. unbound: V8 109, PartitionAlloc 26 |
| Extension host, shared process, file watcher | 127 + 76 + 30 | threads of the main process | |
| JSON language server | 72 | 50 | V8 58 and 37 |
| Typings installer | 36 | 35 | V8 22 and 21 |

unbound's isolates' heaps (physical, live in parentheses), in its main process:

| Isolate | Heap | Its largest spaces |
| --- | --- | --- |
| The main process | 13.3 MB (12.5) | old 9.0 |
| The extension host (thread 1) | 39.0 MB (37.2) | old 25.8, trusted 5.3, large objects 4.4, code 2.8 |
| The file watcher (thread 2) | 8.3 MB (7.8) | old 5.5 |
| The shared process (thread 3) | 11.7 MB (10.8) | old 7.7 |

What is left, biggest first:
- **The JS heap** is more than half of either tree. TypeScript's servers alone hold 126 MB of V8 pages on unbound.
- **The main process's V8 pages** come to 109 MB, while its four heaps hold 72 MB: about 37 MB of V8's pages are
  beyond the heaps (pages V8 has reserved or not yet given back). Not studied further yet.
- **The window's Malloc Small, 91 MB**, against the 105 MB of the renderer's PartitionAlloc.
- **The window's V8, 112 MB.** The bridge's isolate is not one of unbound-electron's, so `scalpel` does not read its
  spaces: `LFJS_TRACE_HEAP=1` prints them.
- **The window's graphics, 88 MB.** Given back at rest already: 19 MB of the IOSurface (56 → 37 MB, with and without
  FrogLight's `--trim`, the same night). Then most of the unmapped graphics memory: VS Code's editor part rounds the
  same box twice (7 then 8 pixels), which FrogLight masked at each caret blink, six layers of nearly the editor's size
  in four targets kept for good (26.8 MB). Now one shape the shader cuts, and the targets taken largest first and
  shared ([froglight.md](froglight.md), "Layer targets at rest"). The window at rest, one run on 2026-11-30: footprint
  327 → 276 MB, owned unmapped graphics 33 → 6 MB, IOAccelerator 15 → 10 MB, and the "Owned physical footprint
  (unmapped)" without a graphics tag 18 → 5 MB. The window's graphics are now 37 + 6 + 10 = 53 MB, against the GPU
  process's 141.

#### What 60% would take

60% less than VS Code's 976 MB is 391 MB. The language servers (211 MB) and the window (360 MB) already make 571 MB
before the main process is counted.

| Lever | Saving | What it needs |
| --- | --- | --- |
| Merge `lily/vscompiled-web-memory` (layer targets, the bridge's pointer compression, its sources) | Measured: 358 MB (1076 → 718) | The user's go-ahead: it is another session's branch. It merges without a conflict |
| A Node built with pointer compression, in place of the Electron's | Measured through the Electron's Node: 620 MB (1666 → 1046) | About 8 GB of free disk for `build-node.sh --pointer-compression`, then `make-package --node`. Native modules built on V8's C++ API (NAN) must be rebuilt against it |
| Utility processes as threads | Measured: 40 MB | Opt-in (`UNBOUND_ELECTRON_UTILITY_THREADS`): isolation goes |
| The young generation's flag in the language servers | About a third of each: 36% for the TypeScript check | Only `NODE_OPTIONS` reaches them, and it would reach the terminal's and debugged programs' Node too. Not done |
| The window's remaining malloc and graphics | Some tens of MB | Work in FrogLight. Done: the spare drawables given back once frames are rare (19 MB); no more editor-sized mask layers at each caret blink (window 327 → 276 MB at rest). Left: Malloc Small's 91 MB, textures released at rest ([What the memory is made of](#what-the-memory-is-made-of-toolsscalpelcjs)) |

**60% is out of reach in this scenario.** The best measured is 29% less than VS Code:
- **The language servers alone** take more than half the budget, at Electron's density.
- **The window** would have to fall to about a third of what Chromium's renderer and GPU process take together.
- **What 391 MB would need.** Either VS Code's JS would have to live at well under half of V8's compressed density, or
  fewer processes would run. How many processes run is VS Code's choice, not the runtime's.

These figures replace an earlier measurement of the same scenario (VS Code 1033 MB, unbound 1655 MB on Homebrew's Node
with the bridge and FrogLight of this branch).

The development (transpiled) build was not measured again. In the earlier run it cost about 300 MB more than the
bundled one: one module per source file, `--nolazy`, and `--inspect` on two of its processes. Measure the bundled
build.

## Next steps

1. Done: the built-in extensions, the editor's colours, the terminal, the Extensions view and an install, Save As and
   Open Recent ([Parity with the web edition](#parity-with-the-web-edition)). Next: the SCM view, a debug launch
   (debugpy activates), and an install from the gallery (a download: it needs the user's go-ahead).
2. Memory ([What 60% would take](#what-60-would-take)), about 29% less than VS Code once both are done: merge
   `lily/vscompiled-web-memory` (the window: 703 → 363 MB), then build a Node with pointer compression and bundle it
   (`build-node.sh --pointer-compression`, about 8 GB of free disk; Node 26.5's source is already downloaded, in
   `native/unbound-electron/target/node-ptrcomp/download/`).
3. Route page navigation and `window.open` through the main process (`will-navigate`, `setWindowOpenHandler`,
   `did-create-window`).
4. The buttons' x (open item 3): an x in the engine's `window_install_system_buttons`, then
   `trafficLightPosition` and `setWindowButtonPosition` honoured whole.
5. Startup time against VS Code's desktop and VsCompiled's web build.
6. Handlers answering with bytes (`protocol.handle` returning a `Response` with a body), for apps that serve generated
   content.
7. Windows and Linux: the design is cross-platform (TCP loopback on Windows, desktop.rs's dialogs there, the
   system commands), but only macOS has been run, and the application menu has no menu bar there yet.
