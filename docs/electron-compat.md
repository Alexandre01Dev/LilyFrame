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
`frog add lilyframe.jsbridge` ([below](#as-a-frog-package-any-electron-app)).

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
3. in a LilyFrame checkout, its own builds; with `LILYFRAME_DEVELOPER=1`, those in a LilyFrame developer's home folder too.

FrogLight finds its engine and bridge through the environment its main process gives it, so a window never reads a
manifest. FrogLight no longer prints its "manifest beside the content is not read" notice for an Electron window,
since the manifest it would find is the app's own.

### The bridge's age

The JS bridge is built apart from unbound-electron, so it can be older. Before the app's first window,
`lib/bridge-check.cjs` checks it at two levels:

- **The features refuse.** Each fix the windows need of the bridge is found by a line of its DOM sources, which the
  bridge carries as text. A bridge without one of them would open the window and fail deep in the app, so
  unbound-electron exits 1 and says what the bridge lacks, which LilyFrame commits brought it, and the command that
  builds it again. make-package refuses to carry such a bridge.
- **The build stamp warns.** Every bridge carries the last commit that touched `native/lilyframe-jsbridge` when it was
  built, with `-dirty` when that folder had changes not committed
  ([the bridge's README](../native/lilyframe-jsbridge/README.md#build-stamp)). From a git checkout, unbound-electron
  asks git which of the checkout's commits touched the folder since then
  (`git log <stamp>..HEAD -- native/lilyframe-jsbridge`, one call per start, about 20 ms). When there are some, or the
  stamp is dirty, it prints a warning with how many there are and their subjects (five at most), then runs the app.
  make-package warns the same way.
  - A note of one line, and no warning, when the age cannot be known: the bridge has no stamp (it was built before
    bridges had one), its stamp is `unknown` (built without git), there is no git, or the commit is not in this
    checkout. `UNBOUND_ELECTRON_QUIET=1` leaves the note out.
  - A package is not a checkout, so it compares nothing.

Most of the bridge's commits are not something the windows need, and refusing a bridge for each would stop every run
on a branch that touched the bridge. So the stamp only warns, and refusing stays the features' job.
`UNBOUND_ELECTRON_BRIDGE_CHECK=0` skips both checks.

What a launch found is kept for the next ones in `unbound-electron/bridge-check.json`, in the user's cache folder
(`%LOCALAPPDATA%` on Windows, `~/Library/Caches` on macOS, else `$XDG_CACHE_HOME` or `~/.cache`). Each bridge's
features and stamp are kept by its file, size and modification time. Git's list of commits is kept by checkout, commit
and HEAD, with HEAD read from the checkout's files. So a launch neither reads a bridge of tens of megabytes again nor
starts git, which took about 150 ms of each start. A new build of the bridge or a new commit is checked again.

### Making and publishing it

In a LilyFrame checkout, once FrogLight, the engine and the JS bridge (V8's) are built:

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
with unbound-electron's module (`lib/electron/index.cjs`), loading each member when first used, as Electron's getters
do. An `import` of `electron` gets Electron's own URL, `electron:electron`, and an ES module made from the CommonJS
one: `default`, and one named export per key of `require('electron')`, as Electron's ESM loader makes it
(`['default', ...Object.keys(module.exports)]`). So a name `require` gives is never missing from an `import`, and a
name Electron does not have fails to link as it would there. Electron 44's main-process names are all there
(`ClipboardItem`, `ServiceWorkerMain` and `sharedTexture` among them, `test/electron-names.test.cjs`).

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

### macOS: an app bundle, and the system's libraries

An Electron app on macOS counts on two things Electron's binary gives it and a bare Node does not.

**An app bundle.** Electron's main process is always the executable of an app bundle (Electron.app's, or the
packaged app's own), so `[NSBundle mainBundle]` is that bundle, and the system frameworks that need one work.
`UNUserNotificationCenter` aborts a process that has none. Claude desktop's Swift addon asks for it as it loads, and
took the main process down: "bundleProxyForCurrentProcess is nil: mainBundle.bundleURL file:///…/bin/". So the
launcher (`bin/unbound-electron.js`, `lib/app-bundle.cjs`) makes a bundle for the app and starts the main process
again from it, once and in place (`process.execve`, the same restart the V8 flags use).
- The bundle is `$TMPDIR/unbound-electron/bundles/<identifier>.app`. Its `Contents/MacOS/<name>` is a symbolic link to
  the Node, and its `Info.plist` names the app: `productName` or `name`, and `version`. Nothing is copied.
- The system takes the main bundle from the path the process was started by, which is the link's. Node, its
  libraries and `process.execPath` stay the link's target, so the app's forks of `process.execPath` run Node as before.
- The identifier is `unbound-electron.<name>`, not the app's own. The app's own would share the real app's
  preferences, notification settings and keychain items, which the system keys by identifier, whatever `HOME` is.
  `UNBOUND_ELECTRON_BUNDLE_ID` sets another (a port that is the app).
- It is an agent (`LSUIElement`): the main process has no Dock icon and no menu bar of its own; its windows' FrogLights
  have them.
- `UNBOUND_ELECTRON_APP_BUNDLE=0` runs the main process from its Node as it is. So does a Node already in a bundle (an
  Electron's own, under `ELECTRON_RUN_AS_NODE`). If the bundle cannot be written, the launcher warns and runs the app
  from its Node.
- Utility processes (`utilityProcess.fork`) and the app's forks of its Node (`child_process.fork` with no `execPath`
  of its own) start from the bundle's executable too (`lib/app-bundle.cjs`'s `startedFrom`), as Electron's start from
  the app's: they have the same main bundle, and an addon that needs one works there as well. A utility process run as
  a thread shares the main process's.

**The system's libraries.** Electron's framework links about sixty system libraries and frameworks (AppKit,
AuthenticationServices, Security, LocalAuthentication…). An addon built with `-undefined dynamic_lookup` can leave
their symbols to the flat namespace and find them in Electron. In a bare Node, dyld refuses it: Bitwarden's
`desktop-napi` failed with "symbol not found in flat namespace '_OBJC_CLASS_$_ASCredentialIdentityStore'". An addon
can also ask the Objective-C runtime for a class as it runs (`objc_getClass`, as Rust's objc2 does) without linking
its framework: in a bare Node it loads and finds nothing. Claude's `@ant/claude-native` aborted the app so when it
started its sign-in: "class ASWebAuthenticationSession could not be found" (objc2's panic).
`lib/macos-libraries.cjs` wraps `process.dlopen`:
- before the first addon outside `UNBOUND_ELECTRON_LINKED_ADDONS`, it loads every library Electron's framework links once. The
  list (67) is the union of what Electron 39.2.6, 44.10.0 and 45.3.3 link;
- then each addon is loaded as it was asked, and its error stands, so an addon is never started twice;
- an app with no native addon never loads them. They cost about 40 ms warm and 265 ms cold, once (measured on an
  M1 Pro), and about 36 MB of resident memory, mostly pages of the system's shared cache.

### Packaged desktop startup on macOS

The bundled build in `tools/vscode-desktop.sh` uses the following settings. Set them in the launch environment to override the defaults.

- `UNBOUND_ELECTRON_PREPARE_WINDOW=1` starts one engine alongside the packaged main script. The page and size arrive with the first local window's INIT. A private pipe gates connection to the main process. A change of site, renderer settings or flags, a remote page, an unsupported renderer or an unused reservation falls back to normal startup. An unused child expires after three seconds. Set this option to `0` for apps that configure their environment dynamically.
  The waiting renderer indexes platform fonts. Once INIT supplies the exact title and size, a local
  first window can be created hidden on the main thread while the page opens on a worker. Windows
  with app manifests, explicit icons, transparent surfaces, test or capture options use the normal path.
  The normal visibility, position and focus requests still apply. `FROGLIGHT_SERIAL_START=1` disables the overlap.
- `FROGLIGHT_OPEN_ANIMATION=0` skips the first focused window's opening animation. Set it to `1` to restore it.
- `FROGLIGHT_STARTUP_SNAPSHOT=0` lets the editor display the current file as soon as it renders. Set it to `1` to show the previous view while loading.
- `UNBOUND_ELECTRON_LINKED_ADDONS` lists comma-separated addon basenames tested with a bare Node. Set it to an empty string for full compatibility loading before the first addon. Other apps default to the empty list.
- `UNBOUND_ELECTRON_COMPACT_HEAP=1` enables memory saver mode, earlier code flushing and memory reduction for Node with V8 14.6. Freed pages leave V8's pool sooner. Collection and recompilation can cost CPU. Set it to `0` for the regular heap policy. An explicit `UNBOUND_ELECTRON_JS_FLAGS` always wins.
- The packaged macOS desktop launcher defaults to `UNBOUND_ELECTRON_UTILITY_THREADS=fileWatcher,shared-process`. Those two built-in services share a process with the main script. A native crash in either can end the application. Extensions and terminals keep their own processes. Set the variable to `0` for process isolation or supply an explicit list of services. A service requiring its own working directory or a startup debugger still gets a process.

On macOS the main and utility processes also request `MallocSpaceEfficient=1` at launch. The runtime removes its own default before running application code. A value supplied by the caller is preserved. Set `UNBOUND_ELECTRON_MALLOC_DEFAULT=1` to use the system policy for these processes and windows.

The compatibility layer loads the HTTP transports on demand and reads the system theme on first use.
When the Cocoa addon is already loaded, Foundation can answer theme and OS version queries directly.
Older addons retain the command-line fallbacks.

### macOS: Cocoa in the main process

Electron's main thread runs Cocoa's run loop, and a window's `getNativeWindowHandle()` is its `NSView`, in the main
process. An app's native addon counts on both: it presents its own UI over that view's window and sends work to the
main dispatch queue. Claude desktop's signs in with `ASWebAuthenticationSession`
(`new AuthRequest().start(url, "claude", hostWindow.getNativeWindowHandle())`, its presentation anchor the view's
window), and refuses a null handle ("null native window handle", a string of its addon's). Then Claude signs in through
the system browser, whose `claude://` callback macOS gives to the installed Claude, not to the run. A bare Node runs
no Cocoa loop, and an unbound-electron window is drawn by FrogLight, another process. So `lib/cocoa.cjs` and its addon
(`lib/cocoa/unbound-cocoa.m`) give the main process:
- **an anchor for each window that is asked for its handle**: a window of the main process at the FrogLight window's
  frame and just above it (found by its process in the window server's list; when it is not there, in front, at
  `getBounds()`), transparent, letting every click through, never in Mission Control, the window cycle or a Window
  menu. `getNativeWindowHandle()` is its content view (`NSView*`, 8 bytes), one per window as Electron's. It is shown
  while its window is shown, follows its moves and sizes, hides with it and closes with it. The window server has it
  once Cocoa's loop turns, not at the moment the handle is returned (Electron's window is there already). macOS asks
  the user before a sign-in over a window that is on screen ("“…” wants to use “…” to sign in"), as it does over
  Electron's. A sheet begun on it brings it back over its window and activates the main process; when the sheet ends,
  the window has the focus again (not checked: on this macOS the sign-in showed in Safari's window, not as a sheet);
- **Cocoa's run loop**: `pump` runs what is ready on it, without waiting (the main dispatch queue, run-loop sources
  and timers, and the application's events once there is an anchor), from a timer of Node's loop: every 8 ms while it
  ran something or a window of its own is on screen, then less often, every 100 ms at most. The timer never keeps the
  process alive. It starts when the app loads a native addon (`process.dlopen`), as Electron's runs before any, or asks
  for a handle. The application (`NSApp`) starts with the first anchor, as an accessory: no Dock icon, no menu bar,
  as the bundle says (`LSUIElement`).
- The addon is built from `lib/cocoa/` with the system's compiler (`xcrun clang`: Xcode or its command line tools; it
  declares the few Node-API functions it calls, so no Node headers are needed), the first time it is needed, into
  `$TMPDIR/unbound-electron/cocoa/<hash of what it is built from>/`: once, in the background when an addon's load asks
  for it, at once when a handle does. A package carries it built (`native/<platform>/unbound-cocoa.node`, made by
  `tools/make-package.cjs`). Without a compiler or a package's build, the handle is eight zero bytes, as before, with a
  warning once. `UNBOUND_ELECTRON_COCOA` names a build to load, or turns all of it off (`0`).

What it was checked against: the `cocoa` test's last case (`UNBOUND_ELECTRON_TEST_WEB_AUTH=1`) builds an addon that
signs in as Claude desktop's does, over `getNativeWindowHandle()`, on a page of its own (`127.0.0.1`, which redirects
to a scheme of the test's), in an ephemeral session (macOS asks nothing first). Run by hand on 2026-12-01 against the
same addon outside the test, it came back with its callback URL in about 2 s: the page opened in Safari's sign-in
window, and the callback came to the process that started the session, not to an app of that scheme. On eight zero
bytes it does not start. A session that is not ephemeral, over an anchor on screen, first showed macOS's question
(drawn by `UserNotificationCenter`); it was not answered by the test. And an app run by unbound-electron, its
window's handle asked for: once the loop had turned, the window server listed the anchor at the FrogLight window's
frame (its title bar included, which `getBounds()` leaves out) and just in front of it.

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
- `swipe` (three fingers on a trackpad, Electron's on macOS alone) is given on Windows, read from the precision touchpad's
  own reports (`touchpad.rs`); what the system does with three fingers is its settings' to turn off.
- What happens to the window comes back as an `EVENT`: the user's close (`close` can be prevented), resize, move,
  focus, blur, `did-finish-load`, a menu click.

A page is loaded from a `file:` URL, or from a URL of a custom scheme whose handler gives a file or bytes (see
[Custom schemes](#custom-schemes)).
- The window serves a folder: `UNBOUND_ELECTRON_SITE`, else the app's folder when the page is in it, else the page's
  folder.
- The title bar options (`titleBarStyle`, `frame: false`, `trafficLightPosition`, `titleBarOverlay`) make the window
  FrogLight's app window: see [the title bar](#the-title-bar).

**Views** (`View`, `WebContentsView`, `ImageView`, a window's `contentView`). The tree is kept as Electron keeps it:
- `addChildView` (a view already in a tree moves), `removeChildView` and `children`;
- bounds (rounded, with `bounds-changed`) and visibility;
- a window's `contentView` is a `WebContentsView` of the window's own webContents (`setContentView`,
  `getContentView`).

A `WebContentsView` has its WebContents from the start, as in Electron. Claude desktop keys a WeakMap on it and
stopped there ("Invalid value used as weak map key") while it had none. `BrowserWindow.fromWebContents` gives the
window the view is in.

**A view's page is shown in its window, at its view's bounds, and gets its input there**, as Electron shows it. On
macOS each view's page runs in a process of its own for its webContents' whole life, and its window shows its frames
(below); so does a page from the web on Windows ([there](#page-hosts-on-windows)). Elsewhere, and where a window cannot show them, the window's own FrogLight draws its views' pages
([the fallback](#a-views-page-drawn-in-its-windows-process-the-fallback)).

What both have in common:
- **The window's commands.**
  - `viewLayout {views: [{id, x, y, width, height, clip, visible, background}]}` places the views bottom to top, in
    the order the view tree paints (a view's children over it, later siblings over earlier ones). Each entry gives
    the view's bounds in the window, the part of it its parents leave (`clip`), whether it and its parents are
    visible, and its background. A plain `View` with a colour is an entry of its own (`plain: true`), drawn in its
    place in that order (Electron's `View.setBackgroundColor`).
  - unbound-electron sends `viewLayout` again, once a turn, whenever the tree changes (`addChildView`,
    `removeChildView`, `setBounds`, `setVisible`, `setBackgroundColor`) and whenever the window is resized.
  - The window's `contentView` fills the window. The other views keep the bounds the app gives them, as in Electron
    (Claude sets them on the window's `resize`).
  - A window that shows only views (no page of its own) is started on a blank page.
- **Each page is its own**: its own document and layout, its own JS world (its iframes' worlds with it), its own
  preload and images, and its own link to the main process (the window's endpoint and token and the view's
  webContents id). So its IPC, `sendSync`, requests, load events and commands are its own, as Electron keeps one
  renderer per webContents. Its background is white unless `setBackgroundColor` gives another (Electron's
  `#AARRGGBB`).
- **Input**, routed by the window (`lilyframe-host`'s `view_pages.rs`):
  - The pointer goes to the topmost visible view's page under it, or to the page a press began on until the buttons
    are up. That page's scripts hear it in their own client area (`clientX` counts from the view's corner).
  - A press focuses the page under it, as `webContents.focus()` does, and each page is told `focus` and `blur`.
    Pressing the window's own page gives the keys back to it.
  - Keys and characters go to the focused page. A key that page cancels types nothing.
  - The wheel (down and sideways), a trackpad's scroll and its pinch go to the page under the pointer. A trackpad
    gesture stays with the page where it began until it ends, momentum included, as Chromium latches it. When the
    pointer leaves the window, the page it was over is told.
  - The cursor is the one of the page under the pointer, and the theme reaches every page. A page works its cursor
    out again where the pointer rests when it changes under it (a hover rule, a script's style, class or stylesheet),
    as Chromium does, and the window shows it with no move (a page host sends it as `CURSOR`); `cursor: none` hides
    the pointer. Over an iframe, the cursor is the iframe page's ([FrogLight](froglight.md), states and cursors).
  - FrogLight's scripted steps (`--click`, `--move`, `--wheel-at`, `--key`, `--type-text`) are routed the same way.
- **Drag regions.** A press on a view's page's `-webkit-app-region: drag` (not on a `no-drag` part of it) moves the
  window when the window has no system title bar (`titleBarStyle` other than the default, or `frame: false`), as
  Electron's: the window starts the system's drag from that very event (`performWindowDragWithEvent:`), and the page
  hears neither the press nor its release. In a window with the system's title bar, the press is the page's.
- **Zoom.** `setZoomLevel` and `setZoomFactor` on a view's contents zoom that page alone. The zoom keys (Ctrl or Cmd
  with `+`, `-`, `0`) and Ctrl with the wheel zoom the page they reach; its FrogLight tells the main process the new
  level (`zoom-level`), which zooms the session's other pages with the same host with it, as Chromium's
  `HostZoomMap` does (its key: the host, or the whole address of a page without one).
- **The pinch** is heard by the page under it (Chromium's wheel with Ctrl held). It magnifies a page, a window's or a
  view's, only once `webContents.setVisualZoomLevelLimits` allows more than 1, as Electron, whose visual zoom is off by
  default (it magnified every page before).

**The decision: each view's page in a process of its own, its frames shared with its window (macOS).** Two designs
were weighed on 2026-11-30:
- **A, out-of-process pages composited by the window.** A view's page runs in a FrogLight of its own (its page
  host) from its first load to its close, whichever window shows it. It draws each frame into a surface it shares
  with its view's window (an IOSurface), and the window puts that surface on screen at the view's bounds. This is
  Chromium's own split (a renderer per page, its frames composited elsewhere).
- **B, one process for all of an app's windows**, every page in it.

A was chosen, on this evidence:
- FrogLight's loop is built around one window: one GLFW window, one renderer, one frame pacing, one event queue. Its
  page state is `Rc` (not `Send`) and each page's V8 isolate is bound to its thread. B therefore means either one
  thread for every window and page, where a busy page holds up every window of the app (worse than before, where it
  held up its own window), or a loop rewritten around threads that this state cannot cross. Neither keeps a busy page
  from holding up the others.
- A's costs, measured on this Mac (macOS 27, Apple silicon) with a probe and the tests:
  - a surface's mach port through the window's bootstrap rendezvous: **0.039 ms** a round trip (the deprecated global
    IOSurface lookup took 5.85 ms, and is not used);
  - an input across the view link (a Unix socket, one thread each end): **9 to 11 µs** median, 80 to 200 µs at the
    99th percentile (`view_link`'s `an_input_crosses_the_link_in_well_under_a_millisecond`);
  - a view's frame on screen **3 to 14 ms** after the press it answers (from the time the window sent the press to the
    Core Animation commit that shows the frame the page host drew for it, the page host's layout and draw included;
    `FROGLIGHT_TRACE_VIEWS=1`: 8.3 and 14.2 ms in the two-views fixture, 2.8 to 7.0 ms in views-alive). The trace
    also counts, from an input that changed nothing (a move), the next frame a timer draws: up to that timer's period;
  - reading a 1600 by 1200 surface on the CPU, which only captures do: 0.84 ms.
- A keeps the in-process code (`view_pages.rs`) as it was, as the fallback.

How A works (`native/froglight/src/view_out.rs`, `view_surface.rs`; `lilyframe-host`'s `view_link.rs`):
- **The page host.** unbound-electron starts a view's webContents' FrogLight with `--view-out <socket>` (a socket
  beside the main link's, in its private folder) and without the arguments meant for the app's windows. It is never
  shown, and draws with Metal, or with OpenGL where Metal cannot be had (`no_window.rs`). When its view is put in a window, the window is told `viewRemote {id, socket,
  session}` (`session`: a number, the same for the pages of one session; again whenever either is started anew), and
  connects: a `HELLO` with the main process's token, its window id and its rendezvous's name. The window that connects last takes the view (its move to another window); the link of the
  one before is closed. Through it all the page goes on: its scripts, timers, state and connections.
- **The link.** The window sends the view's layout (`LAYOUT`: its size in points, the scale, whether it is seen and
  focused, its colour) and the input over it (`INPUT`, each with the time it was sent); the page host lays its page
  out at the view's size and takes the input as its own window's. It sends `FRAME`, `CURSOR` (the pointer's look over
  it) and `REGIONS` (its draggable regions in the view's points) back.
- **Surfaces.** The page host draws each frame into a framebuffer whose colour is an IOSurface (up to three, on the
  view's colour). A view with a side over 16,384 pixels, the most a surface has, is drawn with fewer pixels a point
  (`view_link::density`, reckoned alike by the page and its window). A thread of its own waits for the graphics card to have drawn the frame (`GpuWaiter`), then says
  `FRAME`; the surface's mach port went to the window's rendezvous the first time that window is to show it. The window
  waits for nothing a page controls: a frame the card did not finish within a second is never told of, the window keeps
  the one it shows. A surface is drawn into again only once the window has
  given it back (`RELEASE`) and nothing reads it any more (`IOSurfaceIsInUse`). With none free, the page host draws
  when one comes back, or tries again soon (16 ms, then twice as long each time, up to the heartbeat's 500 ms): a
  surface the last window showed frees without a word from the new one. A page host whose view no window shows lays
  its page out for its scripts (until they have started, then when they or the main process wake it) and draws
  nothing; between two windows, and out of any, its page keeps the size its last window gave it, as a view keeps its
  bounds in Electron (an empty layout, which a window says for a view it has not laid out yet, changes nothing). When
  its window lets it go or hides it with the pointer over it, its page hears the pointer leave.
- **The window's compositor.** Over its content view's layer, a container layer holds, for each view in the paint
  order, a clip layer (the view's colour; a plain `View`'s colour alone) and in it a layer whose contents are the
  view's latest surface (flipped: its rows go up, with Metal as with OpenGL). Each turn the window takes the surfaces that came, shows each
  view's newest frame and places every layer in one Core Animation transaction, then gives back the surfaces it no
  longer shows. A capture blends the same frames into the window's picture, where the screen shows them.
- **Nobody looks.** A window's pages are told they are hidden when the window is covered, and when nothing of it was
  seen for twenty seconds after it was put on screen (opened behind others, or on a locked or sleeping screen): thirty
  seconds after its start, App Nap leaves such a window's process no time on a busy machine, and it gives back no
  surface (`FROGLIGHT_OCCLUDED=0`: never told, for a run whose frames are read on a locked session). A page at rest out
  of sight lets go of all its surfaces. A covered window keeps the last picture of each view still in its place, lent to
  the system meanwhile (`IOSurfaceSetPurgeable`): it counts in no footprint, and is there when the window is seen again
  unless the system took it (the page's colour then). A tab chosen again shows the picture of the one left, in the same
  place and of the same session only, until its first frame, 150 ms at most: a press, a wheel or a scroll on that
  picture reaches neither page, a letter never the hidden one, and a capture leaves it out.
- **Trust.** A page host must say the token to be heard, and the window takes a surface only from the process at the
  other end of that view's link: the mach message's audit trailer gives the sender's pid, checked against the
  socket's `LOCAL_PEERPID`.
- **Scrolling (macOS).** While a page is scrolled with a trackpad, its `FRAME` holds a picture taller than the view (70 %
  more, never past a surface's most) and says so in `moves`: `rows`, the picture that moves; `at`, the row at the view's top,
  where the page's scroll is `scroll`; `up` and `down`, how far the window may move it; `still`, the pieces that stay (what is
  fixed, or stuck to an edge), drawn under those rows, each with its place in the view; `asks`, the boxes over which the page
  hears a gesture before anything moves (a listener that may refuse the wheel, a box that scrolls, a frame); `heard`, when
  the last event the page took was sent; `latched`, that the gesture under way scrolls the page. All in pixels. The window
  moves the picture at once by what came after `heard` (`lilyframe-host`'s `lead.rs`, which knows neither the views nor the
  compositor), and the page hears of each event as ever. As in Chromium, a listener is not obeyed any more once the gesture
  scrolls the page. A page whose still parts lie under what moves, or share a layer with it, is scrolled when it is drawn
  again; so is one of a wheel with notches, and any page on Windows. Under a bar with a `backdrop-filter`, what the page has
  there is drawn with each of its frames: while the window moves the page, the bar shows it a frame or two late. Half a second
  after the last event, the page has surfaces of its view's size again. `FROGLIGHT_LEAD=0` turns it off.
- **Frame sync.** A frame is shown only whole (the page host finished it before saying so), never torn, and never
  drawn into while it is on screen. The window's own page is presented by Metal and the views by the Core Animation
  commit, each when it is ready; they are not presented together. A view resized shows its previous frame, clipped to
  its new bounds on its colour, until its page host's frame at the new size comes (about a frame), as Chromium
  without its surface synchronization.
- `webContents.getProcessId()` is the page host's pid. Its `focus` and `blur` are its view's (the window focused and
  the view's page the focused one), not its never-shown window's. `webContents.focus()` has the view's window give
  that page the keys (`viewFocus`).
- **The fallback.** A window whose FrogLight cannot show page hosts (no layer to put them on: it says
  `view-remote-failed` with `window: true`) draws its views' pages itself, as below, and so does every window with
  `UNBOUND_ELECTRON_VIEWS=inprocess` and every window off macOS. A page host its window could not reach
  (`view-remote-failed` with `window: false`), or one that cannot draw for a window (another renderer than Metal or OpenGL: it
  says `view-out-failed`, gives up its socket, and the windows that connected see their link close), has its view's
  page alone drawn by its window, from then on; the window's other views keep their page hosts.

<a id="page-hosts-on-windows"></a>
**Page hosts on Windows.** A page from the web has its own process there too (`hostedApart` in `windows.cjs`), so that no
script of a site holds the window: its longest turn while a site loads went from 1.5 s to under 25 ms. A page of the
app's own (a menu, a new tab) stays in its window: it is small, and a process is some 60 MB.
- The link is loopback TCP, its port written in the file the socket's name says; the first message names it (HELLO).
- The page draws into a target of its own; each frame is copied by the GPU into one named texture with a keyed mutex
  (`view_surface_win.rs`, the engine's `engine_share_framebuffer`), and the window takes a copy of it, which it draws in
  its own frame at the view's place, under what is over it (`view_pages.rs`, `draw_remote`): no compositor.
- A page out of sight and still for 8 s lets go of its graphics device (`engine_suspend_graphics`), about 40 MB, and
  makes it again when it is seen, in some 70 ms, its last picture shown meanwhile. Not one whose film plays.
- Out of sight and without its device, a page's scripts have their turns and nothing is prepared nor drawn (`blind`,
  `main.rs`): a news page that changes something every half a minute had its device made again each time for no one. The
  8 s count from when it is hidden, whatever its timers do, and its garbage is collected once a minute.
- WebGL at rest gives back its drawing buffer (unless the page keeps it, or drew something not shown yet) and what the
  driver holds for frames to come (`Pages::rest`, `IDXGIDevice3::Trim`). A context made only to read the graphics card's
  name (small, never put in a page, nothing in it, not called for 3 s: `Context::is_a_probe`) is lost as by a browser that
  has too many, and may be restored once, for good; with none left, ANGLE's device is closed: 28 MB on news sites.
- A script's text of 64 KB or more is read by V8 from its file in the code cache's folder, mapped, as on macOS
  (`code_cache::mapped_source`): the first visit has it in the heap while a thread writes the file, the next ones map it.
  What may not be kept (a private window) is never written. `LFJS_MAP_SOURCES=0` copies them all as before.
- The scripts' garbage of a page that moves is collected in steps there too: the v8 crate gives V8 the memory pressure's
  level as a byte where it reads four, which only Apple's ABI makes good (`ask_for_marking`, `v8world.rs`). A page at rest
  gives back the room V8 took while it was used (12 MB or more, once in 30 s at most: `room_enough`).
- The bridge's tests with V8 (`cargo test --release --lib --features v8 -- --skip net::`) are the ones to run for all this:
  the default ones are QuickJS's.
- `limite-images off` (`FROGLIGHT_SWITCHES`, read as the app runs) lets go of the screen's rhythm, to see what a page
  costs: frames follow one another as fast as they are made. For measures only.
- `FROG_TRACE_MEMORY=1` says what is given back and when; `FROG_MEMORY_MAP=1`, where the private bytes are
  ([the CSS control page](css-control.md#how-the-memory-is-counted)).
- WebGL's pictures reach the page by the GPU: ANGLE draws a context into a keyed-mutex texture (`graphic-angle`'s
  `shared_win.rs`) that the engine opens (`engine_open_shared_texture`), where every frame was read back and sent again:
  animejs.com's page took 18 ms a frame, 7 now. `FROGLIGHT_WEBGL_COPIES=1` reads them back as before. A window on
  macOS does the same with IOSurfaces (`canvas_surfaces.rs`), its Metal queue waiting for ANGLE's, and so does a page
  host; one on OpenGL reads them back.
- A page computes no frame while its window has not taken the last one (`ViewOut::room_in`): they share one surface.
- `processus off` (`FROGLIGHT_SWITCHES`) and `UNBOUND_ELECTRON_VIEWS=inprocess` draw the pages in the window.

**A page's files on Windows** (its document, its scripts, its sheets, its pictures) are given by the link (the
transport's `FILE`) before they are on the disk, and written there four seconds later; the window then reads them there
(`WRITTEN`, `lilyframe-compiler`'s `held.rs`) and lets go of its copies. Opening a file just written took some 10 ms, the
time the system's antivirus reads it: 0.8 s of the 1.4 s GitHub's scripts took to start.
`UNBOUND_ELECTRON_FILES_FIRST=1` writes them first, as elsewhere.

<a id="a-views-page-drawn-in-its-windows-process-the-fallback"></a>
**A view's page drawn in its window's process (the fallback).** The window's FrogLight holds its views' pages beside
its own (`view_pages.rs`): `viewPage {id, site, page, width, height}` opens one, `viewPageDrop` drops it. Each frame,
each page's scripts take their turn as that page's; then the window's page is drawn, and each visible view's page over
it, at its bounds, within its clip, on its background. The loop wakes for a page's timers, animations and pending
messages, and sleeps otherwise. There:
- a view whose page loads before it is in a window runs it in a hidden FrogLight of its own (a page host, not one of
  the app's windows: not in `getAllWindows()`, not announced by `browser-window-created`, not counted by
  `window-all-closed`); put in a window, the page moves there and starts again;
- a view taken out of its window leaves its page in that window's process, hidden and running; put back in the same
  window, it shows at once; put in another window, it starts again there; it also starts again when the window's own
  page navigates (the window gets a new FrogLight);
- a page whose view is not shown is laid out unseen until it has loaded (its scripts start after its first frame),
  and once loaded and out of sight it is not laid out and asks for no frame (its timers and messages still run);
- a page out of sight gives back what it can do without (`ViewPages::rest`): two seconds after it was last seen, its
  shadows, its styles' and layout's room, its pictures' textures but the photos', and its scripts' garbage, in steps of
  3 ms; every half a minute from then on, its photos' textures too. So does every page when the window comes to rest or
  the system lacks memory. Before 2026-12-26 only the window's own page did, and each tab kept all it had made;
- a page of the app's own granted its native Froglet logic (`UNBOUND_ELECTRON_VIEW_ARGS` with `--grant froglet-native`) runs it
  there too, on a copy of its library where the window's page has the first, and paints no canvas with
  `FROG_WINDOW_EFFECT=transparent` (`viewPage`'s `grant` and `clear`); a page of the web is given neither, whatever is asked;
- each page has its own fonts by their names, and its scripts are told when nobody sees it;
- while the user drags the window's edge, the pages are drawn at each step, laid out again only when that is quick;
- a view turned (`View.setTransform`) or faded is so in the window's frame: its page is drawn flat into a target, and that
  picture laid down through the plane (`DrawList::push_turned_layer`); `View.animate` takes it there in the window's own
  frames. Not there: a mirror (`View.setMirror`) shows its background alone, and the CPU renderer draws the page flat;
- all of the window's pages share its thread, so a busy page holds up the window and its other pages.

**What is left** (the differences are also in [Not as in Electron](#not-as-in-electron)):
- Off macOS, a view's page is drawn in its window's process, with the fallback's limits above. Sharing frames there
  needs that platform's shared surfaces (a DXGI shared handle, a dma-buf).
- The window's page and its views are presented separately (Metal, then the Core Animation commit), and a resized
  view shows its previous frame for about a frame ("Frame sync" above).
- Each page host is a FrogLight process of its own, with its own V8 and renderer.
- On screen, the views' layers were checked through captures, which blend the same surfaces the screen shows; the
  screen itself could not be captured on this Mac (no screen-recording permission for the session).
- A window that shows page hosts' frames and also draws a view's page itself (one page host it could not reach, or
  that cannot draw for it) puts the page hosts' frames and the plain views' colours over the pages it draws, whatever
  their order in the tree.
- With visual zoom allowed (`setVisualZoomLevelLimits` above 1), a page host's draggable regions are told in its
  unmagnified points: a pinched view's drag regions are where they would be without the pinch.
- The view link queues what it is sent without a bound (a page host stopped, `SIGSTOP`, while its window sends it
  input grows the window's queue for it), and a window's page host reads the `HELLO`s of the windows connecting one
  at a time (each given 3 s).
- The image decoder's worker threads ask the window's link, not the view page's, for files of the app's scheme. This
  matters only for a view of another session whose handlers differ (the fallback only).
- Only an iframe at a web address (http or https) is a frame of the main process's tree (next section): an iframe of
  the app's own files, of a scheme or a `srcdoc` one runs in its page, but no `WebFrameMain` stands for it.

`UNBOUND_ELECTRON_TRACE_VIEWS=1` prints a window's views each time their layout changes: each one's page, whether it is
shown or hidden (by itself or by a parent), its box and its clip. `FROGLIGHT_TRACE_VIEWS=1` prints, in a window, each
view's frame's time on screen after the input it answers. `UNBOUND_ELECTRON_VIEW_ARGS` (a JSON array) gives the page
hosts' FrogLights more arguments, for debugging.

**Pages from the web.** `loadURL('https://…')` (a window's `loadURL`, `webContents.loadURL`, a `WebContentsView`'s)
loads the page as Electron does, and it runs in LilyFrame's engine, so the app's preload and its IPC run in it. The
main process is the page's network, as Chromium's network service is a renderer's (`lib/electron/network.cjs`,
`lib/electron/cookies.cjs`, `protocol.cjs`'s `respond` and `loadPage`):
- **The page** is fetched through the window's session: its user agent, a browser's headers (`Accept`,
  `Accept-Language`, `Referer` by `strict-origin-when-cross-origin`), its `webRequest` listeners (a redirect they ask for
  included), a `protocol.handle('https')` (or `'http'`) of that session in place of the network, and its cookies.
  Redirects are followed (at most 20, then `-310`; a 303, and a `POST`'s 301 or 302, become a `GET`; `Authorization`
  dropped across origins), with `will-redirect` (preventable) and `did-redirect-navigation`. Then `did-navigate` (any
  status: a 403 is a page too) and `did-finish-load`, once its iframes and its pictures have come. A failure is `did-fail-load` with Chromium's code (`-105` name not
  resolved, `-102` refused, `-101` reset, `-118` timed out, `-200` to `-202` certificates, `-3` aborted), and the
  promise rejects as Electron's: `ERR_NAME_NOT_RESOLVED (-105) loading '…'`. `loadURL`'s `httpReferrer`,
  `extraHeaders`, `postData` and `userAgent` are honoured.
- **Its address is kept.** The body is spooled where the spool mirrors its address (`<scheme>/<host>/<path>`, a port
  written `host!port`), and FrogLight started on it: `location` is the address it ended at, its origin that address's,
  a secure context by the usual rule (https, loopback). Relative, root-relative (`/a.js`) and scheme-relative
  (`//cdn/x.js`) names resolve against it.
- **Its files and fetches** are asked of the main process by address, through the same session: classic scripts,
  modules (their imports read against the module's own address), style sheets (another origin's sheet has its `url()`s
  made absolute), images (an iframe's of another origin asked as an img asks, HTML's "potential-CORS request": `no-cors`
  with credentials, or `cors` with its `crossorigin` attribute; an opaque answer's bytes go to the decoder only, and a
  canvas it is drawn into is tainted), fonts (another origin's CORS-checked, as Blink fetches a font: `css_font_face_src_value.cc`),
  `fetch` and `XMLHttpRequest`. A page's fetch gives its credentials
  and mode: another origin's answer is CORS's to let through (refused without `Access-Control-Allow-Origin`, a preflight
  `OPTIONS` for a non-simple request, only the exposed headers kept, `no-cors` opaque), and `Response.url`,
  `redirected` and `type` are the network's.
- **What its requests carry is Chromium's network stack's** (`network.cjs`'s `fetchMetadata`, `acceptEncoding`,
  `send`; test `request-headers`):
  - Fetch Metadata (`services/network/sec_header_helpers.cc`), only to a potentially trustworthy address (https,
    loopback, `localhost`): `Sec-Fetch-Mode` `navigate` and `Sec-Fetch-Dest` `document` (`iframe` for a subframe) for a
    navigation; `no-cors` with `script`, `style`, `image`, `video` or `audio` for those files; `cors` and `font` for a
    font; `same-origin` and `worker` for a worker's script; `cors` (or the page's mode) and `empty` for a page's fetch and
    XHR. A file is of the kind of what asks for it, never of the ending of its address (`site::AskedAs` in the compiler,
    `typeAsked` in `windows.cjs`, which gives `webRequest` its `resourceType` too; test `request-kinds`).
    `Sec-Fetch-Site` is `none` for the app's own `loadURL`,
    and otherwise the furthest of `same-origin`, `same-site`, `cross-site` between the initiator and every address of
    the redirect chain. Two addresses are same-site when they have the same scheme and the same registrable domain, or
    the same host (`SameDomainOrHost`, `INCLUDE_PRIVATE_REGISTRIES`): the public suffix list, vendored unchanged in
    `lib/electron/public-suffix/` (its README gives its source, version and MPL-2.0 licence) and read by
    `public-suffix.cjs` as `net/base/registry_controlled_domains` reads Chromium's copy. So `a.example.co.uk` and
    `b.example.co.uk` are one site, `x.github.io` and `y.github.io` two, and an IP address or `localhost` is compared
    by its host alone. A redirect to an address that is not potentially trustworthy drops the `Sec-` headers;
  - `Accept-Encoding: gzip, deflate, br, zstd` over https and to this machine, `gzip, deflate` otherwise, `identity`
    with a `Range` (`net/http/http_request_headers.cc`); each is decoded, and a body that does not decode fails with
    `-330` (`ERR_CONTENT_DECODING_FAILED`);
  - a reload validates its cache: `reload()`, the page's `location.reload()` and a navigation that posts send
    `Cache-Control: max-age=0`; `reloadIgnoringCache()` sends `Pragma: no-cache` and `Cache-Control: no-cache`
    (`navigation_request.cc`'s `CalculateCacheLoadFlags`, `http_network_transaction.cc`). The page's reload has the page
    as its initiator and its referrer, as Blink's (`local_frame.cc`); the app's reload repeats the navigation's own;
  - what the servers' answers let a browser keep is kept, for a session that keeps its data, without the app asking (`session.setHttpCache({ folder,
    maxBytes })` says where and how much, `null` stops it: not Electron's; `--disable-http-cache` and `--disk-cache-size` are). `http-cache.cjs` follows RFC 9111 as a
    private cache: `Cache-Control`, `Expires`, a tenth of the time since `Last-Modified`, `ETag` and
    `If-Modified-Since` asked again and their 304, `Vary` (the values hashed), `stale-while-revalidate`; one copy per
    page's site, as Chromium partitions its own. Files of mode 0600 in a 0700 folder, 200 MB at most, the least
    recently used gone first. `getCacheSize()` and `clearCache()` are Electron's. A `fetch`'s `cache` modes are
    followed. A preflight's answer is used again for its `Access-Control-Max-Age` (2 hours at most);
  - a navigation that posts sends its initiator's `Origin` (`null` for the app's own);
  - the requests go out with exactly these headers, through Node's `http`, `https` and `http2` (`send`). TLS offers
    ALPN `h2, http/1.1`; when the server picks h2, one connection per origin carries its requests, else HTTP/1.1
    connections are kept alive. Node's fetch (undici), used before, overwrites `Sec-Fetch-Mode` with `cors` or
    `no-cors` and refuses the mode `navigate`, so it cannot send a navigation's headers;
  - kept from before: redirects (by protocol.cjs), cookies, the session's `webRequest` listeners (they see the headers
    above, as Electron's `proxying_url_loader_factory.cc` passes them the network's), `protocol.handle('https')`,
    the 28 s timeout, certificate errors named by Chromium's codes. A request has no abort of its own, a body is sent
    and received whole, and `setCertificateVerifyProc` and proxies are not applied, as before.
- **The main process's own requests go through a session too** (`system.cjs`'s `fetchWithSession` and
  `sessionRequest`; Electron's `lib/browser/api/net-fetch.ts`, `lib/common/api/net-client-request.ts`,
  `shell/common/api/electron_api_url_loader.cc`; test `net-fetch`). `net.fetch` is the default session's
  `fetch`, `session.fetch` its own: the session's user agent, `webRequest` listeners and `protocol.handle('http')` /
  `('https')` (skipped with `bypassCustomProtocolHandlers`, so a handler can hand the request on to the network).
  A fetch Request's credentials (`same-origin` by default) become `include` without an `Origin` header, so the
  session's cookies are sent and what the server sets is kept; `omit` does neither. `net.request` keeps the cookies out
  unless `credentials` or `useSessionCookies` asks for them (`kURLLoadOptionBlockAllCookies`), and refuses
  `credentials: 'same-origin'` without `origin`. The request carries Fetch Metadata with no initiator (`none`, the
  mode `no-cors` unless an `Origin` is given, the destination `empty`), no `Accept` of the browser's, and the session's
  `Accept-Language` and `Accept-Encoding`. Its body comes as the server sends it (a stream, decoded as it comes; no
  timeout once the headers are in, 300 s before, as undici's). `redirect: 'error'` and `'manual'` reject with
  Electron's messages, a signal aborts the request on the wire, a failure rejects with `net::ERR_…`, and the cache
  modes `no-cache` and `reload` add `max-age=0` and `no-cache`, as their load flags do. The response's `Set-Cookie`
  lines stay readable. Before, both were Node's fetch: no cookies, no `webRequest`, no protocol handler.
- **A window's or a view's session is the one its `webPreferences` name**: `session`, else `partition`, else the default
  one. Before, both were ignored and every page had the default session's cookies, storage, caches, protocol handlers
  and `webRequest` listeners, a page of a partition in memory included. An app that gives a `persist:` partition finds
  it empty once: what its pages had kept is in the default session's files, left where they are.
- **Cookies are one store**: the session's (`session.cookies`: `get`, `set`, `remove`, `flushStore`, the `changed`
  event; those with an expiry kept in `unbound-cookies.json` under `userData` for the default session and a `persist:`
  partition, everything in memory for the others). The servers' `Set-Cookie` goes there, `document.cookie` reads and
  writes it (HttpOnly ones neither read nor replaced), and the page's requests carry it. A `Domain` is refused when
  the host and it do not have the same registrable domain by the public suffix list, private registries included
  (`cookie_util.cc`'s `GetCookieDomainWithString`): `co.uk` or `github.io` names no cookie, and a host that is a
  suffix itself keeps one naming itself as its own alone; `session.cookies.set` applies the same rule.
- **`localStorage` and `sessionStorage` are kept across navigations** (`lib/electron/dom-storage.cjs`), each navigation
  being a page in a JS world of its own. A page's items come with its first reading (`storage-get`), each change goes to
  the main process (`storage-set`), and the other pages of the origin are told (their `storage` event). `localStorage` is
  the session's, by origin: a file for each under `unbound-local-storage` in the default session's or a `persist:`
  partition's folder, written a second after a change and at the app's exit, in memory for the others; 5 million UTF-16
  units an origin (`QuotaExceededError` past them). `sessionStorage` is its window's, by origin, and ends with it.
  `session.clearStorageData` (its `origin`, its `storages`) and `flushStorageData` act on them. Not done: a frame already
  loaded in the page is not told of the page's own changes, and a window opened by a page starts with an empty
  `sessionStorage` where Chromium copies its opener's.
- **Its navigations are the main process's**: the page going to another address of the web (`location.href`, a link,
  `location.reload()`) needs no gesture there, emits `will-navigate` (preventable) and loads the new page as
  `loadURL` does, the window's FrogLight started again on it.
- **A page that is left has its last events**, in Chromium 152's order
  ([measured](browser-tests.md#the-last-events-of-a-page)): `beforeunload` when it is asked to
  go, before the next page is asked for and, when a script of its own leaves, before that script goes on; then, as it
  ends, `pagehide` (`persisted` false), `visibilitychange` (`hidden`, unless it already was) and `unload`, each once, a
  document's before its iframes' (the HTML standard's text says the innermost first). So for a link, `loadURL`, a reload,
  and a window or a view that is closed, between `close` and `closed`; `destroy()` runs none, as in Electron.
  - Their scripts have 500 ms together, the page's iframes included; a handler still running then is stopped. A process
    that has not come through them after a second is ended without. The next page is being loaded meanwhile.
  - A window that closes leaves the screen first, and a view whose page has its own process leaves its window: only
    that process goes on, seen by nobody. A view's page that its window draws itself (`UNBOUND_ELECTRON_VIEWS=inprocess`,
    or no process of its own to be had) has them on that window's thread: a handler that works for long holds the whole
    window for as long, 500 ms at most.
  - Nothing of the page runs after them but the promises they settle: no timer, no frame, no message.
  - A page that listens to none of them is ended at once: its bridge tells the main process of the first listener
    (`last-events`), and nothing is asked of a page that has none.
- **A beacon and a `fetch` with `keepalive` outlive their page** (`navigator.sendBeacon`, `{ keepalive: true }`):
  asked while it is left, they are sent, in its name and not in that of the page its window shows by then. Its origin,
  its address and its Referrer-Policy make their `Origin` and `Referer`, its session has their cookies (`SameSite` as
  from that page), CORS is as for any request of it. The bounds are Chromium 152's, measured:
  - 64 KiB of bodies under way for each document, both kinds together (a beacon answers `false` past it, a `fetch`
    fails), and 256 requests for a page, its iframes included;
  - they are heard until the page has ended, then waited for 30 seconds; nobody reads their answers.
  - `webRequest` listeners see them with `details.frame` null once the page is left.

  Any other request of a page that was left is refused.
- **Its iframes are subframes, as Electron has them** (`lib/electron/windows.cjs`; Electron's
  `electron_api_web_frame_main.cc`). The page asks the main process for an iframe's document (`frame-load`). The main
  process makes the frame: `frame-created`, a `WebFrameMain` with its url, origin, name, parent, top, routing id,
  token and `processId`, in `mainFrame.frames` and `framesInSubtree`, found by `webFrameMain.fromId`,
  `fromFrameToken` and `webContents.fromFrame`. It loads the document through the session as a `subFrame` request
  (`webRequest` and protocol handlers see `details.frame`), redirects included, then emits `did-frame-navigate(url,
  code, text, false, processId, routingId)` (or `did-fail-load`), and `did-frame-finish-load(false, …)` once the
  frame's document is up. The frame runs in a JS world of its own at the address it ended at. Its requests, files,
  fetches and cookies are asked as that frame's: its own address is their initiator, and it gets its own origin's
  cookies. It stays that frame when its page is compiled again, and in the sandbox it was in: until 2026-12-23 the page
  compiled again asked as the window's own page, its cookies included (`test/frame-again.test.cjs`, and in the host
  `a_page_compiled_again_keeps_its_origin_and_its_iframes_messages`). `View::replace_page` names each field of the view it
  replaces, so that one added later does not compile until it is said whether it goes on; what else it had left out: the
  cap on MathML's glyphs a page shares with its iframes, the user's grant for their Froglet logic, the films pressed to
  play, where an iframe is in the pages around it until its next turn, and the iframes gone in the same call of a script,
  whose worlds V8 ended the process for (`a_page_compiled_again_keeps_its_grants_its_caps_and_its_place`).
  The jar stays one per profile, scoped by host and path (RFC 6265, as Chromium), never by port. A subframe
  has no preload, as in Electron without `nodeIntegrationInSubFrames`, and `executeJavaScript` in it is refused.
  The page navigating, or the iframe going, detaches it.

The live tests load such a page from a server on 127.0.0.1, in a window and in a `WebContentsView` (`remote-page`),
and a page whose iframe is of another origin, `localhost` on the same server (`cross-origin-frame`).

**Another origin's iframe: what is LilyFrame's, and what is unbound-electron's.** The iframe's world and the rules
between it and its page are LilyFrame's, and work in plain FrogLight without unbound-electron; only the frame tree, its
events and the network are the Electron layer's.
- LilyFrame (`lilyframe_host::frames` and the JS bridge, any host):
  - an iframe's page of another origin than the page around it runs in a JS world of its own (one of the same origin is a
    realm of its page's world, `family.rs`). The host tells it that it is (`crossOrigin` in `__lily_load`): an opaque origin (a
    `sandbox` without `allow-same-origin`) or another origin;
  - the two sides reach each other only as HTML's cross-origin `WindowProxy` and `Location` (`086-frames.js`,
    `09-host.js`; Blink's `v8_cross_origin_property_support.cc` and `binding_security.cc`): `window`, `self`,
    `frames`, `top`, `parent`, `length`, `closed`, `opener`, `location` (set, and `replace`, only), `postMessage`,
    `close`, `focus` and `blur`. Anything else read, written, defined, deleted or asked with `in` throws a
    `SecurityError` with Chromium's message, and `contentDocument` is null. Such a page is never fetched into its
    parent's world. Who may send whom elsewhere is below, "An iframe goes elsewhere";
  - `postMessage` between the worlds is a structured clone with its transfer list (MessagePorts included). The target
    origin is checked. `event.origin` is the sender's origin, and `event.source` is the sender's `WindowProxy`, which
    can post back. Messages waiting for an iframe follow it when its page's nodes move. Every `postMessage` needs its
    message, as Blink's bindings (a `TypeError` when it has none), and an `undefined` message arrives as `undefined`;
  - tests: the bridge's `src/tests/frame_messages.rs` and the host's `tests/frame_ports.rs`, neither with Electron.
- unbound-electron: the subframe in the main process's tree and its events (above), its document loaded through the
  session as a `subFrame` request, and its requests and cookies asked as that frame's, through the main process.

**An iframe goes elsewhere** (sign-in, payment and film embeds do it all the time; until 2026-12-23 such an iframe stayed
where it was, but for its `src` written by the page around it). `test/frame-goes.test.cjs` plays 90 cases on localhost and
compares, for each, what the server was asked and what each page said with what Chromium 152 did: 75 are the same in V8 and
in QuickJS (7 of the 79 there were at first, before), and the 15 others are written in the test, each with why (nine count the
window's own history from each page it opens; the others are a request asked for once the script that asks has ended, a form
not sent again, and what a `javascript:` address writes, which is not shown).
- **The ways**: the iframe's own `location` (`href`, `assign`, `replace`, `reload`, `hash`), a link or a form of it (its
  own `target`, `_self`, `_parent`, `_top`, a name), `<meta refresh>`, `history`; from around it, `src` and `srcdoc`
  written, `contentWindow.location`, a link or a form with its name.
- **Who may** (`lilyframe_host::goes`, `may_go`, HTML's "allowed by sandboxing to navigate"): a page itself and those within
  it; the one at the top, by a page of its own site, or by a click or a key in the page that asks; no other page around
  it. In a sandbox, its flags first: `allow-top-navigation`, `allow-top-navigation-by-user-activation`, `allow-forms`. One
  that may not is told so where Chromium says it (a `SecurityError`, or a line in the console).
  A page and an iframe of its origin share their objects: the `location` an iframe takes of `parent` is that page's own, which
  does not know who writes it. So one with `allow-scripts allow-same-origin` and no `allow-top-navigation` sends the page around it
  elsewhere, where Chromium throws a `SecurityError` (test `window-location`, « from a sandboxed one of our origin »). Such an iframe
  may take its own sandbox away, as HTML warns: nothing is protected by it. Any other sandbox refuses it.
- **What is sent**: the request is the asking document's, not the page around's: its address is the referrer, by its own
  policy or the link's, its site what `SameSite` is judged by, at each address the request is sent on to; `null` for a page
  with no origin. The answer is judged (`X-Frame-Options`, `frame-ancestors`) before a byte of it is read by the page.
- **A page's Content-Security-Policy holds for what this process asks for it.** The policies of its answer's headers judge
  each of its requests, and each iframe's by its own document's: scripts, sheets, pictures, fonts, films, workers, iframes,
  its `fetch`es and its beacons, again at every address a redirect leads to. One that is refused is not made, fails with
  `ERR_BLOCKED_BY_CSP`, and the console says so in Chromium 159's words. A scheme registered `bypassCSP` is out of its
  reach. What the bridge asks over its own network (another site's `fetch` without credentials, every WebSocket) is held to
  the same policies there, natively, at each redirect. So are the scripts of its own markup: an inline one, an `on…`
  attribute, a `javascript:` address run only where the list says `'unsafe-inline'`, has their nonce or their hash (or
  `'strict-dynamic'`, for one a script put in), an iframe's `srcdoc` by its page's policies. The app's own scripts
  (`executeJavaScript`, a preload) run whatever they say. Not yet:
  - `eval`, `Function`, a text given to a timer and WebAssembly run whatever the policy says; a script's file, a sheet or a
    worker whose list has a nonce, a hash or `'strict-dynamic'` is let through; inline styles are not judged; the `nonce`
    attribute can still be read by the page's style sheets;
  - a policy in a `<meta http-equiv>`, `form-action`, `base-uri`, `sandbox`, reports, and the page's
    `securitypolicyviolation`.
- **The document it leaves** is shown and runs until the next one is there; then it has its last events, its world is
  freed, and the iframe's element has one `load`. An answer with nothing to show (204, 205, a file to keep) leaves it there.
  The iframe keeps its `name` and its `contentWindow`.
- **The page around does not wait for it**: until the document has come, what it reaches is what the iframe showed, its
  `about:blank` at first, as in Chromium. (A page from the web asked for each iframe's document of its own origin as it was
  read, and stood still until the answer: "What a page's `load` waits for" in docs/browser-tests.md has the times.)
- **Each document is asked for once**, whichever of the two reads it first. An iframe whose page left in the turn of its
  `load` was an exception until 2026-12-24: the page around, told of that `load`, found it on its way elsewhere, took that for
  a new `src`, and asked for the document again, for nobody (4 times of 8 here). A server saw the page asked for twice.
- **Its address** is the one its redirects ended at, for the page around too (`contentDocument.URL`, what its links are read
  against): it was the one asked for.
- **Where there is no document to ask for** (`mailto:`, an app's scheme that nothing here serves) it stays as it is, without a
  `load`; a page is shown once in itself, and a window has 1,000 iframes at most (docs/browser-tests.md has both).
- **History**: an iframe's documents are entries of the window's one history (`goes::Joint`), 50 of them at most:
  `history.length` counts them, `back`, `forward` and `go` of any of its pages go through them.
  Their addresses take 8 MB at most: past it, the steps the furthest behind are let go of (a page that gives `pushState`
  addresses of 2 MB keeps four of them, Chromium 50). One over 2 MB is the page's to read, and is not kept: the step is at the
  address before it. An iframe sent to an address over 2 MB shows an empty page, as in Chromium (`about:blank#blocked`), a
  `data:` one in its `src` apart, which is shown. What the history holds of an iframe goes with it.
- **A form is sent once.** Going back to a page that one brought (`POST`) shows an empty page and asks for nothing, as
  Chromium (`ERR_CACHE_MISS`), and that page's own `location.reload()` leaves it as it is. Chromium sends the form again for
  the latter, without a question: a known difference, kept until the browser can ask whether to send it again. What a form
  sent is not kept in the history.
- In Electron, `will-frame-navigate` is emitted for the iframe, and `will-navigate` when it sends the window's page, both
  with their `initiator`, and either can be prevented.
- **Not done**: a page left is loaded again when it is gone back to, without its `history.state`; an iframe in which no
  script may run has no world here, so that its links and forms do nothing (its `<meta refresh>` works); a link of an iframe
  to a new window opens none; a `blob:` address is not followed; the browser's own pages for what cannot be
  loaded are empty; a `<meta refresh>` a script puts in goes nowhere; a `srcdoc` resolves its addresses by its page's, not by
  the `<base>` of the page around; `window.name` written in an iframe is not seen from around it; what is written in a
  document is not shown once it is read (`document.write`, the text a `javascript:` address gives), nor in an empty iframe's
  (`f.contentDocument.open()`, `write`, `close`): Chromium shows it, here the page before it stays. There are no Trusted Types
  here: a policy's `require-trusted-types-for` keeps neither such an address nor `innerHTML` from anything.

- **No site isolation.** Chromium puts a frame of another site in a renderer process of its own. Here the frame is a
  world in its page's process: its page's FrogLight, its page host for a view, its window's in the fallback. Its
  `processId` is its page's. The rules above keep the two worlds apart, but a fault in the bridge or the engine is not
  contained by a process boundary.

What is not done, and what differs from Chromium:
- **Some requests of a page wait for their answer on its thread** (a synchronous `XMLHttpRequest`, a worker's: 30 s at most for a
  request, 28 s for the network). Its `fetch` and `XMLHttpRequest` do not, and their bodies are read as they come
  (`test/as-it-comes.test.cjs`).
- **Not through the session, where nothing listens to it**: a page's own `fetch()` and `XMLHttpRequest` of another origin without cookies, and
  WebSocket. They go over the bridge's own network (every Electron window is granted `net`, froglight's `ELECTRON_NET`), which sends none
  of the session's cookies. ("Where a session listens", above, for the others.) There is no `EventSource`. What an application's own page names
  of another origin in its markup (a script, a style sheet, a font, an iframe, a background) is not fetched. A utility process's `net` is Node's fetch, without a session.
- **Missing from the network**: authentication prompts (`login`), client certificates, proxies. The
  public suffix list is a copy of a given day's (its README says which): Chromium's is the one built into it.
- **What the requests do not carry, or carry approximately**:
  - Chromium's TLS: Node's OpenSSL makes the connection, with its own cipher list, extensions and order. Nothing here
    imitates BoringSSL's handshake;
  - client hints (`Sec-CH-UA`, `-Mobile`, `-Platform`): the engine has no `navigator.userAgentData` that they would
    agree with, so none is sent;
  - `Upgrade-Insecure-Requests`: Chromium sends it on navigations because Blink honours the CSP directive
    `upgrade-insecure-requests`. The engine does not honour it, so the header is not sent;
  - `Sec-Fetch-User`: sent for what an iframe or a page within one sends elsewhere by a click or a key; a page's own
    navigations do not say it yet;
  - a file nobody says the use of (`other`) gets no Fetch Metadata rather than a wrong one; `Sec-Fetch-Storage-Access` is never sent;
  - header order is ours (Host, Connection, Content-Length, the cache's, then the request's), not necessarily
    Chromium's.
- **Another origin's iframe** runs in its page's process (no site isolation, above).
- **The main resource is always HTML**, and the charset its `Content-Type` names is lost (the page's own `<meta
  charset>` is read). A window's page and an iframe's document keep one file per path (their address is read back
  from it): two that differ only by their query share it. A page's subresources do not (0e442d26, "The spool").
- **An application's own page reads other origins as it does under Electron** (`test/own-scheme-cors.test.cjs`, beside what Electron 44.10
  answered). A page of its own scheme is held to CORS, its origin `app://host` for a scheme registered as `standard` and `null` for any
  other, whatever its other privileges (`corsEnabled`, `bypassCSP`, `secure` change nothing to it). A `file:` page is held to none, and its
  requests say no origin: Electron's own rule (its fuse `grantFileProtocolExtraPrivileges`, on unless the application turns it off; it is not
  read here). Nor is any page of a window with `webSecurity: false`. Each request takes one of two ways, and CORS is judged on both: the
  system's HTTP stack, from the bridge (`076-net.js`, `src/net/cors.rs`), for one under CORS without cookies, and for a `file:` page; or
  the main process and its session, for one that takes cookies, is opaque, outlives its page or is a picture's or a film's. So are a page from the
  web's, its modules (`test/foreign-modules.test.cjs`) and its iframes' pictures (`test/frame-images.test.cjs`), and what Chromium's Opaque
  Response Blocking keeps from a page is kept from it (`lib/electron/orb.cjs`, `test/orb.test.cjs`).
- **Where a session listens, every request is its own.** With a `webRequest` listener that may hear of the web, or a handler of `http` or
  `https` (`protocol.handle`), all that a page of it asks goes through the main process, whatever the page is, from the moment the listener
  is set: what it cancels does not leave, and what it changes is sent (`test/session-filter.test.cjs`: each road a page has, beside Electron's). A
  WebSocket is asked about first (`onBeforeRequest`, `onBeforeSendHeaders`), then opened by the bridge, with the headers added but for `Cookie`,
  `Origin` and the handshake's own; `onHeadersReceived` does not hear of its answer. What such a page's iframes and workers ask stays as it was:
  a page from the web's goes through its session, an application's own page's is not sent.
- **A picture of another origin may be asked for more than once.** In a page from the web and in its iframes, an `<img>`
  of another origin is asked of the main process for the page's scripts (its record: its size, its bytes for a canvas)
  and again for the file FrogLight draws (the compiler's `scheme_file`). Up to three requests were counted for one picture on
  2026-12-01, before the session's HTTP cache, where Chromium's memory cache makes one.
- **Some requests of a page from the web still wait for their answer.** A page from the web's `fetch`, asynchronous
  `XMLHttpRequest` and iframe's img of another origin are answered later, the page running meanwhile
  (`tests/later_fetch.rs`, `test/slow-fetch.test.cjs`). Its scripts are fetched ahead, at the same time (a module's
  imports as soon as it is compiled, a `<link rel=modulepreload>`, a module or deferred `<script src>`, and its
  @font-face fonts), but each is still read while the window waits for its own answer (`script.load`): a module graph
  takes one answer's time a level, not one a module (`test/module-graph.test.cjs`). A classic `<script src>` the parser
  runs at once, a script a script adds, a style sheet, the page's own origin's images (an img's size and bytes, a style
  sheet's images) and a canvas's first read of an image whose bytes were not kept still ask the main process when they
  are needed, the window waiting (the host's `fetch`, `image.size` and `script.load`), one at a time. unbound-electron
  runs FrogLight without a time budget for a script's call (`LFJS_BUDGET_MS=0`), so these wait as long as the main
  process takes; under the C ABI's budget (250 ms) a call that waits longer is ended at it, its answer lost.

**The system's web view is something else.** FrogLight shows an iframe at a web address through the platform's web
view in one case (`froglight/src/webview.rs`, the `lilyframe_webview` module, `native/lilyframe-webview`). That module
exists for Windows only (WebView2; macOS's WKWebView side never ran), and a system web view runs no preload and no IPC,
and does not share the session's cookies. Pages from the web above do not use it.

### Window animations

A FrogLight window comes, changes and goes as a macOS window does (`native/froglight/src/window_motion.rs`, AppKit
reached through the Objective-C runtime on the `NSWindow` behind GLFW's; no engine change). AppKit animates all of it;
FrogLight lets it, and gives it the right frame first.
- **Opening.** Every window is made hidden and shown once its first frame is presented: AppKit's opening animation (the
  window grows into place in about 0.2 s) shows the page, never an empty window. It is where it was asked to be before
  it appears. Before, it opened at GLFW's default place (centred: 784,276 here) and jumped to its own at the end of the
  animation: the engine moves a window outside AppKit's run loop, and the move reaches the window server only when the
  loop turns. FrogLight now orders the window in right after the poll, Core Animation's transaction flushed first
  (`[CATransaction flush]`), and wakes the loop for it (it slept up to half a second). `show` makes the window key (GLFW's
  show and focus, as Electron's `activate` and `makeKeyAndOrderFront:`); `showInactive` is `orderFrontRegardless`, as
  in Electron, with no `focus` event.
- **`animate`.** `setBounds(bounds, true)`, `setSize(w, h, true)`, `setPosition(x, y, true)`, `setContentBounds` and
  `setContentSize` with it glide: AppKit's `setFrame:display:animate:`, as Electron calls it (0.2 to 0.35 s). The page
  is laid out and drawn at each step from the resize callback, as during a live resize: frames captured mid-glide show
  it at the in-between size, never stretched. The size is kept within the window's limits first (Electron checks them,
  `setFrame` does not). Nothing happens in full screen, as with Electron's `SetBounds`. A hidden or minimized window takes
  its frame at once.
- **Full screen** is AppKit's `toggleFullScreen:` (its own space and transition, the menu bar and the notch as any
  app's), followed through AppKit's notifications, the green button's included. `enter-full-screen` comes at
  did-enter and `leave-full-screen` at did-exit, as in Electron. Before, it was the engine's change of display mode (the
  screen switched to 1920x1200 and took about 4 s to come back). A `setFullScreen` asked during a transition is done
  once it ends, its end told first. No `maximize` or `unmaximize` comes meanwhile: the window fills the screen, and
  Electron sends none.
- **Closing.** The window is ordered out first, and destroyed once the window server no longer shows it (AppKit's fade
  and shrink, about 0.25 s; 0.5 s at most); the start-up snapshot is taken meanwhile. Before, the process ended under
  the animation and cut it. An app that quits at `window-all-closed` exits at once: FrogLight's closing lines are written
  without panicking on a pipe nobody reads any more, which also ended the process under the animation.
- **Hiding, minimizing, zooming** were AppKit's already (`orderOut:` fades the window, `miniaturize:` is the genie).

On Windows and Linux the window managers animate showing, minimizing and maximizing themselves. An Electron window is
shown at its first frame there too (`showInactive` with GLFW's focus-on-show off), `animate` sets the frame at once,
and `setFullScreen` is still the engine's change of video mode. None of it is tested there.

How it is checked: a window-server sampler (`CGWindowListCopyWindowInfo` every 2 ms: bounds, alpha, on screen; it needs
no screen-recording permission) read beside FrogLight's `FROGLIGHT_TRACE_WINDOW=1` lines (each with the time since the
epoch in milliseconds), and `FROGLIGHT_CAPTURE_EACH` frames (those drawn during a glide or a live resize are numbered
from 1000000).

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

### Preloads that are not sandboxed

A preload of a window with `sandbox: false` (or `nodeIntegration: true` without `sandbox: true`), with
`contextIsolation` on, has all of Node in Electron. It does not run in the page: `lib/node-preload.cjs` runs it in
the main process, in a scope of its own for each page the window loads (a navigation starts FrogLight again, and the
preload again).
- `require` gives Node's modules (`fs`, `original-fs`, `child_process`, `https`, `zlib`…) and the app's files, but
  `electron` is the renderer's (`ipcRenderer`, `contextBridge`, `webFrame`, `webUtils`, `crashReporter`,
  `nativeImage`) and `process` is the main process's seen as a renderer's (`type` `renderer`, `sandboxed` false, its
  own events: `loaded` once the preloads ran).
- `window`, `self`, `global` and `globalThis` are a global of the preload's own whose missing names are the main
  process's. `document`, `location` and `navigator` are small stand-ins: no DOM. `window`'s `load` and `document`'s
  `DOMContentLoaded` come with the page's `did-finish-load`.
- `ipcRenderer` reaches `webContents.ipc` and `ipcMain` in the same process, values cloned by the codec;
  `webContents.send` reaches its listeners.
- `contextBridge.exposeInMainWorld` sends its value to the page (`lib/renderer/bridge.cjs`): plain values copied
  (getters read when sent), functions and promises proxied. What is exposed while the preload runs is defined before
  the page's scripts; what is exposed later, when it arrives. The page's call of an exposed function is synchronous (a
  `bridge-call` `REQUEST`, as `sendSync`) and returns its value or throws its error. A function the page passes (a
  callback) is called with a message and returns `undefined` to the preload.

- The files it requires are loaded again for it, as a renderer has its own (its own `require` chain, through
  `require('module')`'s `Module`, `_load` and `createRequire` too: Discord's native module loader makes its own
  `Module`); they get the renderer's `electron`, and see the preload's global as `globalThis.window` while preload code
  runs (only then: the main process otherwise has no `window`). A native addon the main process loaded already is not
  loaded twice (Node aborts on a second registration): the preload's copy gets a copy of its first exports.

Not as in Electron: the preload shares the main process's Node (builtins, `process.env`, uncaught errors and
unhandled rejections, which are the main process's), a native addon's own state is the main process's copy's,
`ipcRenderer.sendSync` answers only what a listener sets before it returns, MessagePorts sent to it by
`webContents.postMessage` do not arrive, and native addons it loads must be built for this Node, not Electron's.

On Windows, native addons get the HandleScope Electron opens around Node's loop (`lib/uv-scope.cjs`): each addon is
prepared before Node loads it, its imports of libuv's callback-taking functions pointed at a small addon of
unbound-electron's (`lib/uv-scope/unbound-uv-scope.c`, built with LLVM's clang at first use, carried built by
`make-package`) that calls the callbacks of Node's loop inside `napi_open_handle_scope`. Without it, an addon making a
JavaScript value straight from a libuv callback (Discord's `discord_utils.node`) aborted the process ("Cannot create a
handle without a HandleScope"). `UNBOUND_ELECTRON_UV_SCOPE=0` turns it off; a path names a build to load.
Without `contextIsolation` the preload runs in the page, sandboxed, as before.

### IPC on the main side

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

**Handlers that answer with a body.** A `protocol.handle` handler may answer with bytes, a string or a stream (a
`Response` built from a body), and the buffer, string and stream protocols always do. Fluxer (Electron 44) serves its
whole app that way: `fluxer-app://app/channels/@me` is an `index.html` written for each request (with a CSP nonce),
its assets are streams, and an API proxy answers `POST`s. unbound-electron serves them as Electron does:
- **The spool.** What a window loads as a file (its page, scripts, style sheets, fonts, images) is written to a
  folder of its user's alone (0700, its files 0600) that mirrors the scheme's addresses:
  `$TMPDIR/unbound-electron-schemes-<pid>-XXXXXX/<scheme>/<host>/<path>` (a page whose path ends in `/` is its
  `index.html`). A page of the web has a mirror of its own, `.documents/<n>/…`, its other files in `.documents/<n>/.files/…`,
  removed when the page is gone; the whole is removed when the main process exits, or by a later one when it crashed.
  What a page of a session in memory loads, or an answer says `no-store`, loses its name as soon as the page's process
  holds it (`lilyframe-compiler`'s `held.rs`: a mapping, read at the path the file had), but for a font and a film,
  which are opened by their names again: those go with the page. A window's document so unnamed stays in the main
  process's memory while its page is there, for another process that opens it (a view drawn by its window). A page's
  subresource (a script, style sheet, image, font… the host asks for) whose address has a query is written beside its
  path's file, `<name>~<16 hex of the query's hash><ext>` (`image~….`, `css/a~….css`): another resource, as a
  browser's cache keys it, so `/image?id=1` and `/image?id=2` are two pictures (before 0e442d26 they were one file, the
  last answer written over the other). A window's page and an iframe's document stay at their path's place: their
  address is read back from it.
- **The caches all pages share** (`~/.cache/lilyframe`: fonts decoded, scripts' compiled code and the text of the big
  ones) take of a page of the web what the answer to each file lets be stored: `keep` in the main process's answer, by its
  `Cache-Control` (`lilyframe-compiler`'s `keep.rs`; what it does not say counts as `no-store`). So a script sent
  `no-store` leaves nothing there, nor an inline one, whatever their page's own answer. A font given as a `data:` URL is
  kept as the file that holds it is, a sheet or the document; one a script writes in the page is not.
  Each entry is one site's (its scheme and registrable domain, `cacheSite`; an iframe's its own site's in its page's),
  as the HTTP cache's: a page cannot tell, by how fast a script compiles or a font shows, what another site loaded. The
  price is a copy of a shared library a site ([browser-benchmarks.md](browser-benchmarks.md), "What each site's own
  files cost"). The other libraries (`unbound-cef`, `unbound-webview2`, `unbound-tauri`) have no list of the public
  suffixes: there a site is a whole host. What is made of the machine's own fonts is every page's.
  A session that keeps nothing (in memory, `setHttpCache(null)` or `setRestFiles(false)`) neither writes nor reads them: its
  pages compile their scripts at each visit, read the big ones from a file without a name, and have their fonts decoded in
  the page's own folder.
- **The HTTP cache** (`session.setHttpCache`, `lib/electron/http-cache.cjs`) keeps an answer by the window's page's site,
  and by the iframe's as well when it is of another (Chromium's network isolation key): neither can tell what the other
  loaded, and a file both use is asked of the server by each. A page and the iframes of its own site share theirs. An
  iframe of an opaque origin (a sandbox's) is kept by its address's site, where Chromium keeps nothing for it.
- **The page keeps its address.** The window's INIT names the folder and the address it stands for (`schemeSite`),
  and `lilyframe-compiler`'s `site::set_scheme_site` maps one to the other. So the page's `location` is
  `fluxer-app://app/channels/@me`, not a file path, and a relative address (`assets/a.js`) goes back to the handler.
- **Scripts added at run time and modules** (`<script src="/assets/x.js">`, `import('/assets/m.js')`) are asked of the
  handler by their address, read against the document's base URL.
- **Whether a file exists** (an image's or a style sheet's `load` or `error`) is the handler's answer too: the host's
  `resource.exists` asks the main process for the address.
- **A page's `fetch` and XHR** of the app's scheme reach the handler whole: `REQUEST {t:'protocol-fetch', url, method,
  headers, body}` → `{status, statusText, headers, body64}`. A `Response` keeps its status and headers, and a request
  its method and body (`request.text()`, `uploadData`).
- **`webRequest` on scheme requests.** `onBeforeRequest` (cancel, `redirectURL`), `onBeforeSendHeaders`,
  `onHeadersReceived` (headers added or removed), `onCompleted` and `onErrorOccurred` run for them, with Chromium's
  match patterns and Electron's details (`id`, `resourceType`, `webContents`, `frame`, `uploadData`).
  `webFrameMain.fromId`, `webFrameMain.fromFrameToken` and `webContents.fromFrame` find a window's main frame: Fluxer
  checks the frame before it adds the secret its handler requires. A frame's `origin` is Chromium's `url::Origin`
  serialized, not the WHATWG URL's: `file://` for a `file:` page, `scheme://host` for a standard scheme, a `blob:`
  address's inner origin, `null` only when opaque (Claude refuses IPC from an opaque origin).
- `UNBOUND_ELECTRON_TRACE_SCHEMES=1` prints each scheme request and its outcome (`GET fluxer-app://app/assets/x.js
  (script) → 200 18728 bytes`).

**Privileged schemes.** `protocol.registerSchemesAsPrivileged` is honoured in the page as Chromium honours it. The
window's INIT carries the schemes registered `standard` and `secure`; the host passes them to the page's first
`__lily_load`.
- An address of a **standard** scheme with a host has an origin of its own (`fluxer-app://app`, as `https://` has),
  not an opaque one. `location.origin`, `URL.prototype.origin` and the history API's same-origin check follow it:
  Fluxer's router replaces `/channels/@me` by `/login` with `history.replaceState`, which threw a `SecurityError`
  while every custom scheme had an opaque origin. Another host of the same scheme is another origin.
- A page of a **secure** scheme is a secure context (`isSecureContext`, `crypto.subtle`).
- `supportFetchAPI` and `corsEnabled` say what a page that is not the app's own may fetch of its scheme (a page of the web, a sandboxed
  one or a `data:` one whoever made it), which is another origin's to it: nothing without the first, nothing it reads without both and an `Access-Control-Allow-Origin` in the handler's answer
  (a `no-cors` fetch is opaque), nothing its own server redirects there. Before, it read all the handler answered. Electron's
  documentation gives the privileges and that each is false unless said; that CORS holds for the answer is Chromium's rule for
  any such scheme, not recorded from Electron. `webSecurity: false` turns it off.
- The app's own pages fetch their app's scheme whatever its privileges say. The others (`stream`, `codeCache`; `bypassCSP` but
  for a policy of a header) are not read.

### Menus, dialogs, zoom, the title bar

- **Menus** (`lib/electron/menu.cjs`): `Menu.setApplicationMenu` sends the template to every window, and to windows
  still to come in their `INIT`.
  - FrogLight's `desktop.rs` makes it the macOS menu bar. Windows and Linux have none yet: there an app draws its
    menus in its page, as VS Code's custom title bar does. Its keys are heard there all the same (`MenuKeys`), before
    the page: an item's accelerator by the letter of the user's keyboard, F11 for full screen; not the editing roles',
    nor the digits and the zoom's signs, which are the page's.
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
- The first `SIGTERM`, `SIGINT` or `SIGHUP` quits the app as `app.quit()` does (`before-quit` can still cancel it), as
  Electron's shutdown detector does on POSIX; the same signal again ends the process. So a stop from scalpel or from
  the terminal runs the app's cleanup and removes the scheme spool, which a bare Node left behind.
- `app.requestSingleInstanceLock()` is a lock between the processes of an app on one profile (lib/electron/single-instance.cjs): a
  file of `userData` that only the first start makes, taken over when its process is gone (its number checked with the moment it
  started). The others are told `false` at once; their arguments, folder and `additionalData` come to the first as
  `second-instance`. `open-file` and `open-url` are never emitted. VS Code needs none of it: it keeps a single instance with its own
  socket in the user data folder.

A page that fails (a panic in LilyFrame, [A page that fails](froglight.md#a-page-that-fails)) leaves its window open, as a
renderer that is gone does in Electron: `render-process-gone` on `app` and on the `webContents`, `{ reason: 'crashed',
exitCode: 101 }`; `isCrashed()` is true, a load under way is refused (`ERR_FAILED`), `executeJavaScript` too, and
`reload()` or `loadURL()` starts a new FrogLight. When the window's whole process ends, the same event comes and the
window closes.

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
- **As threads**, on demand: [below](#utility-processes-as-threads).

### Utility processes as threads

`UNBOUND_ELECTRON_UTILITY_THREADS` runs utility processes as threads of the main process (`worker_threads`): all of
them (`1`), or by service name (`extensionHost,shared-process`; a name also stands for its numbered forms,
`extensionHost-2`). Without the variable nothing changes. The name `UNBOUND_ELECTRON_UTILITY` was already taken: every
utility process gets it in its environment, holding its service name.

The thread runs the same `lib/utility-child.cjs`: `process.parentPort` over the worker's own port, the same `electron`
module, the same ports. A thread spares the memory of a Node process of its own: on VS Code desktop, 29 MB idle, 58 MB
in use and 72 MB with the agent host ([Series 2](#series-2-utility-processes-as-threads)).

**What a utility process uses, and what a thread does with it.** Checked one by one (`test/utility.test.cjs`, the
probes below, VS Code's sources):

| A utility process's | As a thread |
| --- | --- |
| `pid` | `undefined`, as Electron's before the spawn and after the exit. Never the main process's: VS Code's extension host starter kills a pid still alive one second after its extension host exits, so "Restart Extension Host" ended the main process (reproduced in VS Code, fixed in 60edd171). The extension host's debugger on demand (`enableInspectPort`, which signals that pid) is refused: VS Code checks for a number |
| `kill()` | `worker.terminate()`: the thread ends at its next JS instruction. One stuck in a native call ends when the call returns |
| Exit code | Its own `process.exit(code)`, as a process. Killed: 1, as a process killed by a signal here |
| `process.exit` | Ends the thread only. `process.abort()` ends the whole process |
| `cwd` | The main process's. A utility process asked for in another folder runs as a process, with a note on stderr: `process.chdir` throws in a thread. VS Code passes none |
| `env` | Its own `process.env`, also passed to what it spawns. Native code reading the C environment (`getenv`) sees the main process's: `os.homedir()` follows the main process's `HOME`, `os.tmpdir()` the thread's |
| `execArgv` | The young and old generations' sizes become the thread's `resourceLimits`; the Node options a thread accepts are kept; the rest is left out, with a note on stderr. A debugger at the start (`--inspect`, `--inspect-brk`, `--inspect-wait`) makes it a process. The extension host's `--experimental-network-inspection --inspect-port=0` are left out |
| stdout, stderr | Pipes, as a process's (`stdio: 'pipe'`); `'inherit'` writes to the main process's. A raw `fs.writeSync(1, …)` goes to the main process's stdout, not to the pipe. No stdin, as in Electron |
| `process.parentPort`, MessagePorts | The same API. Ports cross by id through the main process, as for a process: a port between two threads, or between a thread and a window's page, takes the same relay |
| Native modules | Every one of VS Code's that loads at all also loads in a thread (table below) |
| `process.pid` inside it | The main process's, shared by every thread. The agent host names a few temporary files after it (its SDK cache, its configuration writes): two threads writing the same one at once would collide. None was seen |
| `process.title`, `process.umask(mask)` | The title is the process's, shared by all; `umask(mask)` throws in a thread. VS Code sets neither in a utility process |
| `inspector.open` | Works in a thread (Node 26): the agent host's own inspector |
| A JS heap out of memory | With `resourceLimits` (from `--max-old-space-size`), only the thread ends (`ERR_WORKER_OUT_OF_MEMORY`, exit 1) |
| A native crash | **Ends the main process, every thread and every window's link.** That is what the isolation of a process was for: a crash in node-pty or sqlite3, or a fatal V8 error without `resourceLimits` |

**Native modules in a worker thread.** Each was loaded on the main thread first (as VS Code's main process does),
then in a thread, then used there; on Homebrew's Node 26.5 and on the Electron 44.10's Node:

| Module | In a thread |
| --- | --- |
| `@vscode/spdlog`, `@vscode/sqlite3`, `node-pty`, `@parcel/watcher` | Load and work, in two threads at once |
| `@vscode/policy-watcher`, `@vscode/native-watchdog`, `@vscode/fs-copyfile`, `@vscode/os-proxy-resolver`, `native-keymap`, `native-is-elevated`, `bufferutil`, `utf-8-validate` | Load |
| `kerberos` | Fails everywhere, on the main thread too (`libgssapi_krb5.so.2`) |

Three busy threads terminated did not bring the main thread down. A terminal's shell ends when its pty host's thread
is terminated or calls `process.exit`, as when its process ends. No service has to stay a process because of a native
module.

**What stays a process.** One asked for in another working folder, or with a debugger at the start: the thread cannot
honour either. Its note on stderr says why. Any other service can be left out by naming only the ones wanted as
threads.

**VS Code desktop as threads** (`UNBOUND_ELECTRON_UTILITY_THREADS=1`, the bundled build, AI features on, 2026-11-30).
Through `tools/vscode-desktop.sh`, with FrogLight's scripted steps:
- the extension host activates the extensions (TypeScript, JSON, Git, GitHub, npm…: 24 activations);
- a terminal runs a shell (`echo … | tee` wrote its file);
- the agent host starts ("Agent Host process started successfully", its Copilot client too);
- "Developer: Restart Extension Host", then "Developer: Reload Window": the main process stays alive, the terminal is
  revived after the reload, TypeScript answers again.

The same steps as processes give the same logs. Both log "[UtilityProcessWorker]: terminated unexpectedly with code 1"
at the reload: the window's file watcher killed, as in open item 14, not a thread's doing.

## API coverage

"Real" means it does what Electron's does. "Partial" means it works with the limits listed under
[Not as in Electron](#not-as-in-electron). "Accepted" means it answers as a system without the feature would.

| Module | State |
| --- | --- |
| `app` | Real: lifecycle, quit sequence, paths (`getPath`, `setPath`), name, version, locale, command-line switches, `whenReady`, `focus`, `relaunch` (a new main process), `userAgentFallback`, `configureWebAuthn` (macOS: its options checked and kept, as Electron's; no platform authenticator behind them). Accepted: the single-instance lock (always granted), badge, Dock menu, jump lists, login items |
| `BrowserWindow`, `BaseWindow` | Real: creation options, bounds, size limits, show and hide, focus, minimize, maximize, full screen, title, close (cancelable), the events, the title bar options (`titleBarStyle`, `frame: false`, `trafficLightPosition`, `titleBarOverlay`, `setTitleBarOverlay`, `setWindowButtonVisibility`, `setWindowButtonPosition`; the buttons' x is the system's, see [the title bar](#the-title-bar)), `contentView` and `setContentView`, the bounds setters' `animate` (macOS glides, [Window animations](#window-animations)). Not yet: navigation, child windows (see below) |
| `View`, `WebContentsView`, `ImageView` | Partial: the tree, bounds and visibility as Electron keeps them; a plain `View`'s background colour; a `WebContentsView`'s page shown in its window at its view's bounds, with its input (the sideways wheel, a trackpad's scroll and pinch latched to the page they began on), its zoom and its drag regions; on macOS each view's page runs in a process of its own for its webContents' whole life (moves between windows, navigations of the window, a busy page beside it), elsewhere in its window's; its page's iframes at web addresses are subframes ([Windows](#windows)) |
| `webContents` | Real: `send`, `postMessage`, `ipc`, `loadURL`, `loadFile`, `executeJavaScript`, `insertCSS`, zoom, `getURL`, `getTitle`, `isLoading`, the load events (a listener that throws is an uncaught exception and the load goes on, as Electron's native emit: `shell/common/gin_helper/event_emitter_caller.cc`), `navigationHistory` (one entry: "Not as in Electron"), `userAgent` (its session's until it is set; its page's `navigator.userAgent` and `navigator.appVersion` as of each load, as a Chromium renderer takes its frame's at commit: the window is told it in `INIT`, a navigation the page makes itself keeps it, an iframe's document has its page's). Accepted: devtools, printing, `capturePage` (an empty image) |
| `webFrameMain`, `WebFrameMain` | Real for a page from the web's frames: the main frame and each iframe at a web address (url, origin, name, parent, top, `frames`, `framesInSubtree`, routing id, token, `processId`), `fromId`, `fromFrameToken`, `webContents.fromFrame`, and the frame events (`frame-created`, `did-frame-navigate`, `did-frame-finish-load`). Partial: `executeJavaScript` in a subframe is refused; an iframe of the app's own files or of a scheme has no `WebFrameMain` |
| `ipcMain` / `ipcRenderer` | Real: `send`, `on`, `once`, `invoke`, `handle`, `sendSync`, `postMessage` with ports, `sendTo` |
| `contextBridge` | Partial: `exposeInMainWorld` defines the API on the page's window (no isolated world; see below) |
| `MessageChannelMain`, `MessagePortMain` | Real, across the main process, windows and utility processes |
| `utilityProcess` | Real. A utility process's `electron` has `MessageChannelMain`, `MessagePortMain`, `net` and `systemPreferences`; not Electron 44's `LanguageModelUtility` and `localAIHandler` (an `import` of them fails to link) |
| `protocol` | Real for handlers that answer with a file (`registerFileProtocol`, `protocol.handle` with `net.fetch('file:…')`), and for `registerSchemesAsPrivileged`. Not yet: handlers answering with bytes, a string or a stream |
| `session` | Kept and given back: preloads, permission handlers, `webRequest` listeners, the user agent (`app.userAgentFallback` until it is set; by default `Mozilla/5.0 (…) AppleWebKit/537.36 (KHTML, like Gecko) <app name>/<app version> LilyFrame/… Electron/… Safari/537.36`, built as Electron's `BuildApplicationUserAgent` (`shell/common/application_info.cc`: the app's name without its spaces, no such token for an app named Electron; LilyFrame where Electron has `Chrome/…`), or the user's own, `UNBOUND_ELECTRON_USER_AGENT`, `--user-agent=` or `LILYFRAME_USER_AGENT`). Real: `cookies` (one store with a page from the web's `document.cookie` and its requests, kept on disk for a persistent session). Accepted: cache, proxy (empty answers) |
| `Menu`, `MenuItem` | Real for the application menu and its roles. `Menu.popup` shows nothing (only its events) |
| `dialog` | Real: `showOpenDialog`, `showSaveDialog` (and the sync forms), `showMessageBox`, `showErrorBox`. Partial: no `filters`, at most three message-box buttons |
| `screen` | Real on macOS (`system_profiler`): displays, scale factor, work area. `UNBOUND_ELECTRON_SCREEN` overrides it |
| `shell` | Real: `openExternal`, `openPath`, `showItemInFolder`, `trashItem` (the system's commands) |
| `nativeTheme`, `systemPreferences` | Real: dark mode read from the system (`UNBOUND_ELECTRON_DARK` overrides it), accent colour, user defaults on macOS |
| `clipboard` | Real for text (`pbcopy`/`pbpaste`, PowerShell, `wl-copy`/`xclip`). Other formats are kept in the process. Electron 44's `clipboard.read()` / `clipboard.write(items)` with `ClipboardItem` (promises, payloads by MIME type), beside the older `read(format)` / `write(data)` |
| `nativeImage` | Images from files and buffers (a PNG's size read), `toPNG` / `toJPEG` of the bytes given, data URLs, empty images; no resizing or conversion |
| `net` | `net.fetch` and `session.fetch` through the session, as Electron's ("The main process's own requests go through a session too", above); `file:`, `data:`, `blob:` and an app's scheme as before. `net.request`, whose response is an `IncomingMessage`, a Readable as Electron's (`setEncoding`, `pipe`, `for await`, `set-cookie` as an array, `abort` and `aborted`), through its `session` or `partition` too; with `redirect: 'manual'` it still answers the redirect itself (Electron emits `redirect` and waits for `followRedirect`). `isOnline` is always `true` |
| `safeStorage` | Accepted: `isEncryptionAvailable()` is `false` (VS Code then stores secrets in plain text, as on a Linux desktop without a keyring) |
| `powerMonitor`, `powerSaveBlocker`, `crashReporter`, `contentTracing`, `Notification`, `globalShortcut`, `Tray`, `TouchBar`, `autoUpdater`, `inAppPurchase`, `pushNotifications`, `desktopCapturer`, `ShareMenu` | Accepted |
| `ServiceWorkerMain`, `sharedTexture` | The names only: `ServiceWorkerMain` cannot be constructed, as in Electron, and no session ever gives one (no service workers run); `sharedTexture`'s calls fail (FrogLight shares no GPU textures) |

## Not as in Electron

- **macOS: a window's native handle is a stand-in.** `getNativeWindowHandle()` is the view of a window of the main
  process just above the FrogLight window ([macOS: Cocoa in the main process](#macos-cocoa-in-the-main-process)), not
  the FrogLight window's own: an addon that presents over it, as a sign-in does, works; one that changes its window
  (its level, its style, its buttons, its vibrancy) changes the stand-in, which shows nothing, and not the window.
- **No isolated worlds.** LilyFrame has one realm per page, so `contextIsolation` is emulated, not enforced: the
  preload runs in the page's realm and `contextBridge.exposeInMainWorld` defines the API on the page's `window` as it
  is. A page that does not trust its own scripts gets no protection from it. `nodeIntegration` in a page is not
  supported.
- **A navigation restarts the window's FrogLight.** A second `loadURL` or a `reload` starts a new process for the
  same window. In-page navigation is routed to the main process (`will-navigate`) only for a page from the web going to
  another address of the web; `window.open` is not, and `setWindowOpenHandler` decides nothing because nothing asks it.
- **`beforeunload` cannot keep the user in a page.** The event runs, and what it answers (`preventDefault()`,
  `returnValue`) is not obeyed: no question can be shown yet, and a page obeyed without one would hold its window.
  `will-prevent-unload` is not emitted. An iframe taken out of a page that stays, or sent elsewhere in it, has no
  last events, and one in a world of its own does not hear `visibilitychange` when its window is hidden.
- **`console-message` is not emitted for a page**: what it writes on its console stays in its window's process.
- **No back and forward list.** `navigationHistory` has Electron's methods over one entry, the page loaded now
  (Chromium's initial entry before any): `canGoBack` and `canGoForward` are false, `goBack`, `goForward`, `goToIndex`
  and `goToOffset` do nothing, `removeEntryAtIndex` never removes the active entry (as Chromium's), and `restore` loads
  the entry it is given.
- **Each window is its own process**, so on macOS each has its own Dock icon and its own menu bar copy.
- **Window animations** ([Window animations](#window-animations)): a glide sends one `resize` and one `move`, at its
  end (Electron's come at each step); of several `setFullScreen` calls during a transition the last one wins (Electron
  queues each); a `show: true` window appears at its first frame, not at once with its background colour.
- **The IPC codec** copies shared references, throws on a cycle, and leaves out functions and symbols inside objects
  (the structured clone throws on them).
- **Custom-scheme handlers** must answer with a file ([Custom schemes](#custom-schemes): what a body would take).
- **A page from the web** (`loadURL('https://…')`) is loaded through the main process's network, and some of its
  requests wait for their answer; another origin's iframe is in its page's process ([Windows](#windows)).
- **macOS: only the main process runs from an app bundle**, not the utility processes
  ([macOS: an app bundle](#macos-an-app-bundle-and-the-systems-libraries)).
- **Dialogs** ignore `filters` and `securityScopedBookmarks`; a message box shows at most three buttons.
- **A `WebContentsView`'s page** ([Windows](#windows)):
  - on macOS it runs in a FrogLight of its own (its page host) and its window shows its frames: the window's page and
    its views are presented separately (Metal, then a Core Animation commit), and a resized view shows its previous
    frame, clipped, for about a frame;
  - off macOS (and with `UNBOUND_ELECTRON_VIEWS=inprocess`) it runs in its window's FrogLight: it starts again when
    its view moves into another window and when the window's own page navigates, and a busy page holds up the whole
    window.
- **No Chromium surface**: no devtools, no printing, no `webview` tag, no `BrowserView`, no service workers, no shared
  textures, no `desktopCapturer`, no WebRTC beyond what LilyFrame has.
- **Images in canvases** (the bridge's README, "Canvas"): `drawImage`, `createPattern` and `createImageBitmap` draw an
  img's pixels (PNG, JPEG, GIF, BMP, WebP, ICO; macOS and Windows), turned by its EXIF orientation and with alpha as
  Chromium's; an SVG image or a video draws nothing, an animated image its first frame, at the nearest pixel. An image
  of the app's scheme, or of a page from the web, is asked of the main process again the first time a canvas draws it
  (a request its session's `webRequest` listeners see): the page host keeps no copy of it for the bridge. One the
  handler does not answer is asked for once.

## Windows file exchange

On Windows, the main process can opt a window into file drops. Only the drop event supplies paths. The hover coordinates are relative to the window's client area.

```js
win.webContents.on('file-drag', ({phase, x, y, paths}) => {
  if (phase === 'drop') console.log(x, y, paths)
})
win.webContents.setAcceptFileDrops(true)
```

The other incoming phases are `over` and `leave`. Validate files in the main process before forwarding any data to the page. The shell adapter accepts CF_HDROP and reads up to 180 paths per drop.

For a drag already in progress, call `win.webContents.startDrag({file: absolutePath})` from the main process. The page can continue moving a pane inside the window. Once the pointer leaves with the primary button held, Windows takes over with a copy operation. The host emits `outside`, then `copied` or `cancel`. Use `win.webContents.cancelDrag()` to disarm an internal gesture. A custom icon and multi-file export are unsupported.

Run `node --test test/file-drag.test.cjs` from `native/unbound-electron` and `cargo test --release --bin froglight file_drag` from `native/froglight`.

## Environment

| Variable | Meaning |
| --- | --- |
| `UNBOUND_ELECTRON_NODE` | The launcher's Node: the path of a Node 22.15 or later, or `bundled` for the package's own. Default: the `node` on `PATH` when it is recent enough, else the package's own |
| `UNBOUND_ELECTRON_TRACE_NODE=1` | The launcher prints the Node it chose, on stderr |
| `FROGLIGHT_SWITCHES=<file>` | Fixes put off and on again while the window runs, a line each (`redimensionnement off`), to compare with and without (lilyframe-host's `switches.rs` names them); all on without it |
| `FROGLIGHT_PAGE_RENDERER=opengl` | macOS: the pages of views drawn with OpenGL, their window going on with Metal, to compare |
| `FROGLIGHT_VIEW_SHOTS=<prefix>` | macOS: each frame of a view's page as it is in its surface when its window is told of it, in `<prefix>-<frame>.bmp` (12 MB each for a view of 1280 by 800 on a Retina screen) |
| `UNBOUND_ELECTRON_TRACE_VIEWS=1` | Each window's views, each time their layout changes, on stderr: each view's page, whether it is shown or hidden (by itself or by a parent), its box and its clip in the window ([Windows](#windows)) |
| `UNBOUND_ELECTRON_TRACE_SCHEMES=1` | Each request of the app's scheme, and of the web for a page from the web, and its outcome, on stderr: method, address, kind, status, size (`streamed` for a main-process request, whose body comes after its answer), each redirect's hop ([Custom schemes](#custom-schemes)) |
| `UNBOUND_ELECTRON_TRACE_POLICY=1` | What each page's Content-Security-Policy would refuse of its requests, on stderr, at each address a redirect leads to. Nothing is refused then: also the way back for an app whose own policy is wrong |
| `LILYFRAME_TRACE_IMAGES=1` | Each window's (and page host's) pictures, on stderr, each line once (`images: …`, marked `[window N]`): the file the main process answered for an address of the web, and for which frame; an image of another origin a realm asked of the network, its answer (status, response type, content type, length) and the bytes a script gave the host (`image.put`); then, in the host's image store, each raster's file, size, decode (or why not: no site, no file, the codec, the page's budget, waiting for a decoder) and texture; and in the view, each node that names a picture, a line each time what would draw it changes (`named`: its tag, whether the core gave its box a fill command, the one its pictures are drawn at, none for a box compiled hidden; its fill, its opacities, its visibility, its box), where it is first drawn, or why it is not (at opacity 0, in an empty box, not in the store, no size yet: a grey box in its place, no texture); and a picture a live page names that the compiler cannot draw at all (`unresolved`: no file nor picture for it, a grey box in its place, which no node then names). The host's side only: nothing of it reaches the page. A spooled file is shown from the spool's folder on (`<spool>/https/host/a.png`) |
| `FROG_TRACE_POINTER=1` | Each window's presses and releases, on stderr (marked `[window N]`): the node and element the page's event targets and what the core hits there; a press the page around its iframes hears, where each iframe of ours was then (its node, its content box in the window, whether the point is inside it, whether it was painted in the last frame and shows a page) and which node the tree has at the point; a press an iframe's page hears, which iframe and where. Host-side geometry and ids only, nothing of the pages |
| `UNBOUND_ELECTRON_JS_FLAGS` | V8 flags for the main process and the utility processes, before the app's own (`lib/js-flags.cjs`), and for the app's forks of its Node (`child_process.fork`: a language server), those a fork is not given already. Default: `--max-semi-space-size=1`, a young generation of at most 1 MB a semi-space ([Memory](#memory)). Empty: none. The main process is started again in place (`process.execve`) for the ones its Node lacks |
| `UNBOUND_ELECTRON_UTILITY_THREADS` | Utility processes run as threads of the main process (`worker_threads`) instead of processes of their own: `1` for all, or service names separated by commas (`extensionHost,shared-process,fileWatcher`). A name also stands for the numbered ones VS Code gives (`extensionHost-1`). One asked for in another working folder or with a debugger at the start stays a process. Off by default ([Utility processes as threads](#utility-processes-as-threads)) |
| `UNBOUND_ELECTRON_APP_BUNDLE=0` | macOS: the main process runs from its Node as it is, not from an app bundle made for the app ([macOS: an app bundle](#macos-an-app-bundle-and-the-systems-libraries)) |
| `UNBOUND_ELECTRON_COCOA` | macOS: a build of Cocoa's addon for the main process to load (`unbound-cocoa.node`), or `0` for none: `getNativeWindowHandle()` is then eight zero bytes and nothing runs Cocoa's loop. Default: the package's build, else one made from `lib/cocoa/` with the system's compiler ([macOS: Cocoa in the main process](#macos-cocoa-in-the-main-process)) |
| `UNBOUND_ELECTRON_TEST_WEB_AUTH=1` | Tests: runs the `cocoa` test's sign-in on a page of its own, which opens the default browser's sign-in window for a few seconds |
| `UNBOUND_ELECTRON_BUNDLE_ID` | macOS: that bundle's identifier. Default: `unbound-electron.<the app's name>`, so the real app's preferences, notification settings and keychain items are not shared |
| `UNBOUND_ELECTRON_CLIPBOARD=process` | The clipboard's text kept in the process, the system's clipboard left alone (tests) |
| `UNBOUND_ELECTRON_FROGLIGHT` | The FrogLight executable. Default: the package's own once installed, else this repository's release build |
| `FROG_ENGINE` | The engine library. Default: the package's own once installed, else none: FrogLight's own search (beside it) |
| `FROG_JSBRIDGE` | The JS bridge. Default: the package's own once installed, else this repository's V8 build (`lilyframe-jsbridge` built with `--features v8 --target-dir target/v8`), then QuickJS's. VS Code needs V8's (WebAssembly) and a bridge with the fixes listed under M2 |
| `UNBOUND_ELECTRON_FROGLIGHT_ARGS` | More FrogLight arguments for every window: `--wait 20000 --capture shot.bmp`, `--stats`… |
| `UNBOUND_ELECTRON_QUIET=1` | Only the windows' errors in the output, and no note on the JS bridge's age (its warnings stay) |
| `UNBOUND_ELECTRON_BRIDGE_CHECK=0` | The JS bridge is not checked before the app starts: neither its features (a bridge without one is refused) nor its build stamp (a bridge that lacks commits of this checkout is a warning) ([The bridge's age](#the-bridges-age)) |
| `UNBOUND_ELECTRON_HEAP_STATS` | A folder: each isolate (the main process's, each utility process's or thread's) writes its V8 heap there, space by space, every two seconds (`lib/heap-stats.cjs`), and each window its frames, drops, GPU and JS heaps, its workers' included (`<pid>-window.json`: FrogLight's `FROGLIGHT_STATS`, [froglight.md](froglight.md)), for `tools/scalpel.cjs`, which sets it ([Memory](#memory)). Not set: nothing runs |
| `FROGLIGHT_STATS` | FrogLight: a folder where each window writes `<pid>-window.json` every two seconds (its frames, their stages, its GPU textures, the JS bridge's heaps). Default for unbound-electron's windows: `UNBOUND_ELECTRON_HEAP_STATS`'s folder, when that is set (`lib/froglight.cjs`). `tools/scalpel.cjs` sets both to one folder for its cases and its unbound run, and reads it for its Frames screen. unbound-electron passes its environment to its windows, so setting it for the app is enough; FrogLight builds without `window_stats.rs` write nothing |
| `UNBOUND_ELECTRON_SITE` | The folder the windows serve |
| `UNBOUND_ELECTRON_MAIN` | The main script of an app folder, instead of its `package.json`'s |
| `UNBOUND_ELECTRON_PACKAGED=1` | Runs the app as a packaged app: the app out of `process.argv`, `app.isPackaged` true, no `process.defaultApp` (`vscode-desktop.sh run --min` sets it) |
| `UNBOUND_ELECTRON_MARK_VERSIONS=0` | Leaves `process.versions.electron` out of the main process |
| `UNBOUND_ELECTRON_VERSION` | The Electron version claimed (43.8.3) |
| `UNBOUND_ELECTRON_USER_AGENT` | The user's own user agent, in place of the whole default one (`<app name>/<app version> LilyFrame/… Electron/…`, the app's token included), as Chromium's `--user-agent=` switch replaces its own (that switch on the app's command line does the same). `app.userAgentFallback`, a session's and a webContents' user agent start from it, and an app still builds on it (Claude's Windows MSIX build appends ` MSIX` to the fallback). A page that looks for the app's token (claude.ai's desktop sign-in does) finds it only if the user's own has it. It is the user's setting: scalpel's "User agent" field and its `--user-agent` option set it. unbound-electron supplies no value for it and never will: without it the user agent says what the engine is. Empty: the default |
| `LILYFRAME_USER_AGENT` | LilyFrame's own user agent setting (FrogLight's `--user-agent` sets it, and the JS bridge reads it for every LilyFrame page, in or out of an Electron app; there a webContents' own comes first): taken as the user's own user agent after `UNBOUND_ELECTRON_USER_AGENT` and `--user-agent=`. The same rules: the user's setting, no value supplied, empty is the default. A run scalpel starts gets neither variable from scalpel's own environment, only its "User agent" field's or `--user-agent`'s value, so that an empty field is LilyFrame's own user agent |
| `LFJS_CONSOLE_DETAIL=1` | The JS bridge: a window's console text and uncaught exceptions as a developer reads them (`%` formats, objects as JSON, errors with their stack), which runs the page's getters and `toString`. Default: V8's inspector text, as Chromium gives `console-message` without DevTools, running nothing of the page's ([the bridge's README](../native/lilyframe-jsbridge/README.md#the-console)). Windows get it from the app's environment |
| `UNBOUND_ELECTRON_LOCALE` | `app.getLocale()` |
| `UNBOUND_ELECTRON_SCREEN` | The display, as `1512x982@2` |
| `UNBOUND_ELECTRON_DARK` | `1` or `0`: dark mode |
| `UNBOUND_ELECTRON_RESOURCES` | `process.resourcesPath` |
| `UNBOUND_ELECTRON_TEST_DIALOG` | Tests only: the paths a file dialog answers (separated as `PATH`'s are), or `cancel` |
| `UNBOUND_ELECTRON_TEST_MESSAGEBOX` | Tests only: the button index a message box answers |
| `VSCOMPILED`, `UNBOUND_VSCODE_ROOT`, `UNBOUND_VSCODE_DATA` | `tools/vscode-desktop.sh`: VS Code's sources, the app root, the scratch data folder |
| `UNBOUND_ELECTRON_CLI` | `tools/vscode-desktop.sh`: the launcher that starts VS Code, to run it through a package's `cli/unbound-electron` |

## Tests

`cd native/unbound-electron && npm test` runs 342 tests (`node --test test/*.test.cjs`; on 2026-12-01, 340 passed and 2
were skipped; in a later run that day, with the machine's load average near 170, `scalpel-hardware`'s live CPU read
failed (7% busy where it asks over 20%), its file passing 21 of 21 alone; on 2026-11-30, of 332, 329 passed and 1 was skipped, the `frog` loop; under the whole suite's load 2 failed that pass alone, `two-views`' first (its right view
still at the window's size) and one of `web-contents-view`'s (`ENOTEMPTY` removing its temporary folder), each file alone
passing 2 of 2 and 16 of 16; the live `scalpel-unbound` window's run keeps 512 MB of disk free, and fails when the disk
has less):

- `codec`: every type the codec carries, and its refusals;
- `transport`: framing, the token, the private socket folder;
- `ports`: channels in one process, a port given to another, relayed between two, closed when its process goes;
- `menu`: templates, roles, the quit role, checkbox and radio clicks;
- `register`: resolution of `electron` for `require` and `import`, `node:original-fs` behind an app's own hook;
- `electron-names`: every name of Electron 44's main-process module links from an `import`, whose keys are the
  CommonJS module's; a name Electron lacks still fails to link; `ClipboardItem` and both forms of the clipboard's
  `read` and `write`; `ServiceWorkerMain` and `sharedTexture` refusing as they should (Fluxer);
- `frame-origin`: a frame's origin as Chromium serializes it: `file://` for a `file:` page, a standard scheme's own,
  `null` when opaque (Claude);
- `ipc-sender-frame`: an IPC event's `frameId` is its sender frame's routing id, `webFrameMain.fromId(event.processId,
  event.frameId)` its `senderFrame`, for every page and not only the first (Claude);
- `frame-images` (live, skipped when not built): an iframe of another origin in a page from the web, in a window and
  in a `WebContentsView`, draws a third origin's images as Chromium does: with `crossorigin` and CORS letting them
  through, loaded and readable from a canvas; without, loaded and tainting it; refused by CORS, their error event;
  `decode()` and an img in the document; the frame's own `no-cors` fetch still opaque and empty (Claude's challenge);
- `slow-fetch` (live, skipped when not built): a page from the web and its iframe of another origin, in a window and in
  a `WebContentsView`, each with a fetch, an asynchronous `XMLHttpRequest` and an img of the other origin, all answered
  800 ms later: everything comes at once, in one answer's time, each realm's 20 ms timer keeps its pace, and the server
  has them under way together (Claude's challenge took each click 5 to 10 s later; before, 3.2 s, the timer standing
  still all along);
- `module-graph` (live, skipped when not built): a page from the web whose fifteen modules (four levels deep, three
  more named by `<link rel=modulepreload>` and imported later) each come 400 ms after their request: every module runs,
  all of it in about one answer's time a level (1.6 s) with a level's six under way at once; before, one after the
  other (5.7 s), never two at once (Claude's sign-in page spent 7 s of a white window on its 174 modules);
- `other-origin-pictures` (live, macOS, skipped when not built): a page from the web and its iframe of another origin,
  in a window and in a `WebContentsView` covering it,
  each showing six pictures of a third origin in a row (a background a script sets once the picture is preloaded, as a
  sign-in challenge's tile; an `<img>`; a canvas it is drawn into; a background the HTML names; an `<img>` of an SVG; a
  background of a `blob:` URL of the picture, fetched and made a Blob):
  each box shows its picture's colour in the window's capture, and the picture server answers a picture shown only to
  a request whose Referer is its realm's origin (Claude's challenge drew blank tiles; before bd468f53, every box stayed
  white but the canvas's; before 9f5d9691, the `blob:` URL's background; before fec5731d, the frame's pictures its HTML
  names and the background its script sets went with the page's Referer and were refused; before 6cf157a1, the page's
  `<img>` and `Image` with none);
- `web-contents-view`: a `WebContentsView` with a WebContents of its own, its page host none of the app's windows
  (`getAllWindows`, `browser-window-created`, `window-all-closed`), `contentView`, views moving between parents
  (Claude). With a FrogLight stand-in (`test/fixtures/fake-froglight.cjs`, which speaks the window's end of the link
  and logs what it is told):
  - two views' pages opened in their window's FrogLight (`viewPage`), each connecting on a link of its own with its
    own preload and IPC, and laid out (`viewLayout`);
  - the layout as the tree paints: nested bounds, clips, hidden parents, removed views; a view loaded before it is in
    a window moving there;
  - a resized window laying its views out again, its root view filling it;
  - two windows loading in the same turn both connecting;
  - each page told its own webContents' user agent in `INIT` (the window's the one set on it, a view's its session's);
  - (macOS) a view's page host started once and kept through its view's moves into two windows and the first
    window's navigation, each window told `viewRemote` with its socket and none `viewPage`, `getProcessId()` the page
    host's, and the page host started without the windows' own arguments;
  - a window that cannot show page hosts (`view-remote-failed`) drawing the view's page itself;
  - a page host its window could not reach (`view-remote-failed` with `window: false`) drawn by the window alone,
    the window's other view kept in its page host (before, every view of the window lost its page host);
  - a page host that cannot draw for a window (`view-out-failed`): its view's page drawn by its window, both for a
    view already in it and for one put in it later, and after a navigation, with no page host started again
    (before, the view stayed empty);
  - `webContents.focus()` of a page host's view telling its window `viewFocus`, and not focusing the page host's own
    window, which is never shown (before, the keys stayed where they were);
  - a plain `View`'s colour in the layout, in its place;
  - the zoom keys' level going to the session's pages of the same host and no others;
  - a page's visual zoom off from the start, `setVisualZoomLevelLimits(1, 3)` told to its FrogLight and kept for the
    page it navigates to;
- `two-views`: live, two `WebContentsView`s side by side in a real FrogLight window (`test/fixtures/two-views`). Each
  page loads with its own preload and IPC at its view's size. The right view is moved and made smaller once both have
  loaded. A scripted press on each is heard by that page alone, at its own client point, and answered over its own
  IPC. The window's picture is read back: each page's colour where its view is, the window's page around them and
  where the right view no longer is;
- `views-alive` (macOS): live, a window with two `WebContentsView`s and a plain `View` (`test/fixtures/views-alive`),
  each view's page in its page host. The counter view's page, loaded in no window, is put in the window, moved to a
  second window and back, and the second window destroyed: it loads once, in one process (not the window's, and its
  `getProcessId()` through each move), its count going on without a gap, its width kept. A press on the other view's
  page blocks it for 2 s: the counter's page ticks on (at least 12 times) and hears a press meanwhile. A press on the
  counter's drag bar is heard by no page, one on its `no-drag` button is. The busy view's `setZoomFactor(1.5)` lays its
  page out 1.5 times smaller, the counter's not. The wheel reaches the counter's page; a sideways trackpad scroll and
  a pinch (a wheel with Ctrl) the busy one's. The window's picture: each page at its view's bounds, the busy page's
  bar at its zoom and not magnified by the pinch, the plain View's colour over it, the window's page around. With
  `UNBOUND_ELECTRON_VIEWS=inprocess` (the fallback, as before) it fails: the counter's page loads four times;
- `window-animate`: the bounds setters carry `animate` only when it is asked for (`setBounds`, `setSize`,
  `setPosition`, `setContentBounds`, `setContentSize`);
- `configure-webauthn`: `app.configureWebAuthn` on macOS only, its options kept and a wrong one refused (Claude);
- `app-bundle`: the bundle's link and `Info.plist`, its identifier, when there is none; and, on macOS, the main process
  started again from it, its arguments and `process.execPath` unchanged (Claude); what a process started from it forks
  (a utility process, a fork of its Node) starts from it too, and nothing else does, units and a live app;
- `macos-libraries`: the libraries loaded before the first addon, once, then each addon as asked, its error left as
  it is and no addon started twice; on macOS, every library of the list the system's, a real addon built with
  `-undefined dynamic_lookup` loading in a registered process when a bare Node refuses it (Bitwarden), and one that
  links only the Objective-C runtime finding `ASWebAuthenticationSession` there when a bare Node's finds nothing
  (Claude);
- `cocoa` (macOS, with a compiler): `getNativeWindowHandle()` an `NSView` in a window of the main process over the
  window's bounds, one per window, following it and gone with it; a shown window's anchor on screen (the window
  server's word) at the frame of another process's window, and off it when hidden; a block sent to the main dispatch queue run once
  Cocoa's loop runs, and never by Node alone; the loop started by the app's loading a native addon, and not with
  `UNBOUND_ELECTRON_COCOA=0`; with `UNBOUND_ELECTRON_TEST_WEB_AUTH=1`, an addon signing in as Claude desktop's over the
  handle, its callback back in the process (Claude);
- `user-agent`: `webContents.userAgent`, the session's and `app.userAgentFallback`, each following the one above it
  (Bitwarden);
- `user-agent-override`: the user's own user agent (`UNBOUND_ELECTRON_USER_AGENT`, `--user-agent=`, or LilyFrame's
  `LILYFRAME_USER_AGENT`, in that order) in place of the default, the fallback, a session's and a webContents' following
  it and an app's addition kept; none by default;
- `net-request`: `net.request`'s response a Readable, against a local server: `setEncoding`, Electron's headers,
  `pipe`, `for await`, a `POST`'s body, an abort under way (Bitwarden);
- `utility`: a utility process, its parent port, a port given to it, its exit; the same as a thread
  (`UNBOUND_ELECTRON_UTILITY_THREADS`): which service names, its execArgv as resourceLimits, its exit code, and
  (`test/fixtures/thread-probe.mjs`):
  - no pid of its own, never the main process's (`process.kill` refuses it), while `process.pid` inside is the main's;
  - a process after all when its working folder is elsewhere, or a debugger starts with it (`processOnly`);
  - its own env, its stdout and stderr as pipes, its exit code;
  - two threads joined by a `MessageChannelMain`, each given one end;
  - a thread whose heap runs out ends alone (exit 1), the main process and another thread still answering;
- `js-flags`: Electron's `--js-flags` split into V8's flags, unbound-electron's own before the app's, a utility process
  started with them (its young generation's size checked), the main process started again in place with them, the
  app's forks of this Node given the ones they lack (every call shape of `fork`, an ES module's import included);
- `quit-on-signal`: SIGTERM quits the app as `app.quit()` does (its quit events, then its exit); a quit the app
  prevents goes on living, and the same signal again ends it at once (`test/fixtures/quit-on-signal`);
- `scheme-bodies`: `protocol.handle`'s `Response` (status, headers, bytes, a stream's, a request's method and body),
  the buffer, string and stream protocols, a window's page spooled and fetched whole; and, live, a page of
  `app-z://` answered with bytes (`test/fixtures/scheme-bodies`): its scripts streamed and added, a module it
  imports, a sheet that loads and one that fails, its `POST` the handler's, its location, its origin
  `app-z://site`, a secure context, the history API within its origin and refused outside it (Fluxer);
- `web-request`: Chromium's match patterns, a scheme request through the session's `webRequest` (headers added and
  filtered, cancelled, redirected, answered), a window's request naming its main frame, found again by
  `webFrameMain.fromId`, `fromFrameToken` and `webContents.fromFrame` (Fluxer);
- `remote-page`: a page from the web (Claude): the cookie store's rules (RFC 6265's domains, paths, `Secure`,
  `HttpOnly`, expiry; a `Domain` that is a public suffix refused, a private registry's too) and `session.cookies` (its `changed` event, a persistent session's file); a request through the
  session against a local server (a browser's headers, the cookies sent and stored, `webRequest` seeing it), redirects
  (303 to `GET`, `Authorization` dropped, 20 at most), Chromium's error codes, `protocol.handle('http')` in place of
  the network, CORS (refused, preflighted, headers filtered, `no-cors` opaque; an img's opaque answer keeping its bytes
  for the decoder and its refusal saying so, a page's fetch getting neither), a failed `loadURL`'s events and
  rejection, the spooled page and its window's cookie and navigation requests; and, live, an app whose window, then
  whose `WebContentsView`, loads a page from 127.0.0.1 behind a redirect that sets cookies
  (`test/fixtures/remote-page`): its classic script, module and the module it imports, style sheet, image, fetch, its
  `location` and origin, `document.cookie` and the session's cookies, the preload and IPC in it, the load events, and
  its own navigation to the next page (`will-navigate`, the preload there again); and a main-process probe of
  subframes: two hosts, the frame events and their arguments, `webRequest`'s `subFrame` and `details.frame`, the frame
  tree and its lookups, each frame's cookies (a forged address included), detaching;
- `dom-storage`: an origin's items in their order, their quota, a persistent session's files read again by the next run,
  whose storage a window's page has; and, live, what a page wrote read after a navigation, in another window (told by its
  `storage` event) and in the next run (`test/fixtures/dom-storage`);
- `request-headers`: what a page's requests carry against local servers, each request kind recorded: Fetch Metadata
  (the app's `loadURL` `none`/`navigate`/`document`; the page's reload `same-origin` with `Cache-Control: max-age=0`
  and the page as its referrer; `reloadIgnoringCache`'s `Pragma` and `Cache-Control: no-cache`; another site's iframe
  `cross-site`/`navigate`/`iframe`; a script, a style sheet, an image `no-cors`; another origin's font `cors`, its
  `Origin` sent and refused without CORS; a page's fetch `cors`/`empty`; a redirect chain's furthest relation; none
  for a file whose type says nothing, nor over plain http to another machine; same-site by the public suffix list:
  subdomains one site, `x.github.io` and `y.github.io` two, an IP address and `localhost` by their host), `Accept-Encoding` (with `br, zstd`,
  `identity` for a `Range`), the reload's initiator and cache in `windows.cjs`; and `send` over TLS with a certificate
  made for the test: HTTP/2 picked by ALPN on one connection per origin, HTTP/1.1 kept alive, ALPN offering
  `h2,http/1.1`, no header added to the request's own, gzip, deflate (zlib or raw), br, zstd and two encodings
  decoded, whole and streamed, an unknown one left as it is, a broken body `-330`, a wrong name `-200`;
- `net-fetch`: the main process's `net.fetch`, `session.fetch` and `net.request` through a session against a local
  server: the cookies sent and kept by `credentials` (`include` by default for a fetch, kept out by default for
  `net.request`, `useSessionCookies`; with `'omit'`, the `Cookie` header the request is given, as Claude's event
  logging sends one), a persistent partition's own cookies and `webRequest` listener, a
  `protocol.handle('http')` answering or handing on with `bypassCustomProtocolHandlers`, Fetch Metadata, `redirect`
  `'error'` and `'manual'`, an abort cutting the request, the cache modes, a gzip body read as it comes, and the scheme
  trace's `streamed`;
- `navigation-history`: a WebContents' `navigationHistory`, Electron's methods over the one entry kept (before any
  page and after one); live, a `WebContentsView` redirected on its first navigation (302 to `/login`, as claude.ai
  answers when signed out) whose `did-navigate` listener reads `getEntryAtIndex(0)` and `removeEntryAtIndex(0)` as
  Claude's does, and two listeners that throw (`did-navigate`, `dom-ready`): the page loads, `loadURL` resolves, the
  events come in order, and each throw reaches the app's `uncaughtException` listener;
- `cross-origin-frame`: live, a page from 127.0.0.1 whose iframe is from `localhost` (`test/fixtures/cross-origin-frame`),
  in a window, in a `WebContentsView`, and in a view in the fallback. The iframe's document, script and cookies are its
  own origin's; it reaches its parent only as a cross-origin window (`SecurityError` for `parent.document` and
  `top.location.href`); its first message reaches the page with its origin and source, and the page's answer reaches
  it; a script the page adds loads; the main process sees the frame events, the tree and the `subFrame` requests;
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
  promptly, as objects and as bytes (`test/fixtures/unprompted-port`). Then the utility exits when asked, with its code.
  All of it as a process and as a thread (its pid's type checked: a thread has none).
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
- `scalpel-cli`: scalpel's commands: durations and command lines read (defaults, usage errors), every `scalpel/1`
  document's keys pinned (list, measure, watch, compare, help, errors), the trends told (growing, flat through jitter,
  noisy, a sawtooth that still grows), `main` on a fake machine (exit codes, JSON only when asked, `--json` files, a
  file's case against a pid, a watch done, interrupted or gone), scalpel's own options unchanged; and, on macOS, each
  command run on a live child that grows.
- `scalpel-ui`, `scalpel-hardware`, `scalpel-pick`, `scalpel-frames`, `scalpel-identity`, `scalpel-unbound`,
  `scalpel-i18n`: scalpel's interface, its model driven on fixtures (`ps` and `footprint` outputs, trees, samples): the
  trees listed, named and listed again on their own, scalpel's own among them and cut out of the one around it, a tree opened down to its V8 spaces, the mark and its differences,
  two trees compared, then split into two trees side by side (each side its own lines, Tab, a click, the pivot and the
  measure shared, both sampled), a tree asked for in a pane of its own and adopted there, auto,
  the JSON saved, back and quit, the terminal given back; an unbound run's home under `/tmp`, short enough for a
  socket an app makes in its caches (Bitwarden); an unbound run's log and reports kept once it stops, each line timed,
  the newest ten runs only; the hardware's parsers (`proc_pid_rusage` read through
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
  a socket pair (IPC, `sendSync`, scheme requests asked once, a `protocol-fetch` round trip);
  `a_scheme_page_keeps_the_address_it_was_loaded_by`, `a_page_is_told_the_privileged_schemes`;
  `each_view_page_has_a_link_of_its_own` (two pages, two INITs, IPC and commands each on its own socket);
- `lilyframe-host`'s view pages:
  - `view_pages`'s own tests: colours read as Electron writes them, a layout's views bottom to top with their clips,
    a page speaking on its own link, the pointer hitting the topmost visible view within its clip; a plain `View`'s
    background drawn in its place (`a_plain_view_s_background_is_drawn_in_its_place`); a trackpad gesture staying
    with the page it began over, the window's page included (`a_gesture_stays_with_the_page_it_began_over`,
    `a_trackpad_gesture_is_not_split_at_a_view_s_edge`); a page host's page shown and given its input in the view's
    points, the sideways wheel and the pinch included (`a_page_host_s_page_is_shown_and_given_its_input`); a press on
    a view's draggable region moving a frameless window and heard by no page, its release neither
    (`a_view_s_draggable_region_moves_a_frameless_window`, `a_click_on_a_draggable_region_is_not_the_page_s`); a
    plain view's colour a compositor's layer only over page hosts' frames, drawn in the window's frame otherwise
    (`a_plain_view_s_background_is_a_layer_only_over_page_hosts_frames`: before, its layer hid the pages drawn in the
    window); `webContents.focus()` giving a page host's page the keys, told by its layout
    (`web_contents_focus_gives_a_page_host_s_page_the_keys`); a page host linked again forgotten first, its surfaces
    with it (`a_page_host_linked_again_is_gone_first`);
  - `view_link`'s tests: every input, a layout, a frame and regions going across as they were given; frames in order
    and the end of a link; a window without the token never handed over; the process at the other end known
    (`a_link_knows_the_process_at_its_other_end`); an input across in well under a millisecond; the last region that
    has a point deciding whether it drags; a listener given up closing the links it had not taken
    (`a_listener_given_up_closes_the_links_it_had_not_taken`: before, a window that connected to a page host that
    could not draw waited on a link nobody read);
  - `tests/view_pages.rs`: two real pages drawn at their bounds and nowhere else, each hearing its own input (focus,
    keys, capture across views, a view moved over another), a page clipped by the views around it, a page not shown
    yet loading unseen, a hidden page's animation asking for no frame;
  - `tests/client_area.rs`: a page drawn away from the window's corner hears the pointer in its own client area;
  - `tests/overlay_bars.rs`: macOS's overlay scroll bar held at rest wakes its view when it fades instead of
    animating, and a page with nothing to scroll draws no bar;
  - `tests/script_focus.rs`: a script's `focus()` on a page compiled again before its layout is given after it, and
    kept through a second compilation (before, a panic in Claude's claude.ai window);
- `lilyframe-compiler`'s `site` tests: resolution through an installed scheme authority,
  `a_folder_that_stands_for_a_scheme_asks_its_authority`;
- `lilyframe-jsbridge`'s tests (V8: `cargo test --release --lib --features v8 --target-dir target/v8`):
  - `window_post_message_hands_over_the_ports_it_transfers`;
  - `an_import_map_a_script_inserts_maps_the_imports_after_it`;
  - `rel_lists_say_the_keywords_they_support_and_other_token_lists_throw` (Claude);
  - `a_style_sheet_link_fires_load_or_error`, `an_http_page_asks_for_its_own_origin_images_by_their_path`,
    `a_standard_scheme_has_an_origin_of_its_own` (Fluxer);
  - `a_long_text_is_parsed_in_linear_time` (a Cloudflare challenge frame's 665 KB inline script held Claude's window
    for about 35 s);
  - images in canvases: `a_site_image_loads_with_its_size_and_draws`, `blob_and_data_url_images_draw`,
    `create_pattern_tiles_an_image`, `create_image_bitmap_decodes_a_blob_in_windows_and_workers`,
    `a_broken_image_throws_when_drawn_and_decode_rejects_it`,
    `a_missing_image_is_not_fetched_when_the_host_says_it_has_no_such_file` (a missing image of an app's scheme was
    asked of its handler twice), `an_image_of_another_origin_is_drawn_into_a_canvas_and_taints_it`, and the others the
    bridge's README lists; with lilyframe-host's `tests/canvas_images.rs` (`image.size` as an image shows, turned by its
    EXIF orientation; `image.bytes`; an image's type in `fetch`);
  - a canvas's pixels: `a_canvas_reaches_the_host_as_its_bytes` (as they are, `canvas.rgba`; base64 for a host that
    does not take them), with lilyframe-host's `tests/canvas_bytes.rs` (the bytes as they came, those of 128 and more
    too) and `tests/canvas_texture_keys.rs` (a page's canvas and its frame's of the same element id each show their own
    pixels: before, the page's showed its frame's).
  - an iframe kept: lilyframe-host's `tests/frame_kept.rs` (its page loaded once whatever the page changes of it or
    around it, its size, attributes, container's class and style, siblings, `scrolling`, `name` and `sandbox`; again
    only when its src changes; before, a `scrolling` or `name` set loaded it again).
  - an iframe's pointer: lilyframe-host's `tests/frame_clicks.rs` (a click in a frame in seven layouts reaches its page
    and not the page around it, a fixed backdrop under the frame's box of a lower z-index among them; the page hears
    the pointer leave for the frame and nothing more, and keeps a press begun in it until its release over the frame;
    before, the backdrop took the press, and the page heard each move, press and release in the frame); and the frame's
    page hears the pointer as a browser gives it (its pointer events and their mouse ones, what it went over and left,
    the right button as 2 with its context menu, Shift; before, only a mousedown, a mouseup and a click, the right
    button as the middle one).
  - requests answered later: lilyframe-host's `tests/later_fetch.rs` (a page whose network is the main process runs
    while its fetch, `XMLHttpRequest` and img of another origin are under way: its 10 ms timer first, an aborted fetch
    rejected at once, the three under way together, then a synchronous `XMLHttpRequest` still answered; before, the
    timer ran 2.4 s late, after the answers, which came one at a time, and the abort came too late) and `electron.rs`'s
    `a_request_answered_later_leaves_the_window_free` (answers taken in any order, one dropped before it came never
    kept, one the main process went before answering said so).
  - files asked ahead: `electron.rs`'s `files_asked_ahead_are_under_way_at_once` (three files asked of the main
    process before any answer, each once; the one the page asks for waited for alone, the others kept as they come,
    nothing sent again) and lilyframe-compiler's `tests/fonts_ahead.rs` (a page from the web's @font-face fonts, each
    face's first source asked before any is read, none of the site's own disk; before, each asked only when read).
- FrogLight's page hosts (macOS): `view_out`'s `the_window_that_connects_last_takes_the_view` (a view moved to another
  window: the new window's layout and input taken, the old link closed, nothing of it kept),
  `an_empty_layout_keeps_the_size_the_page_had` (before, the page was laid out at its hidden window's 800 by 600 in
  between), `the_page_hears_the_pointer_leave_when_its_window_lets_go`, `a_starved_frame_is_drawn_again_soon` and
  `a_colour_is_premultiplied_by_its_alpha`; `view_surface`'s `a_surface_crosses_the_rendezvous_with_who_sent_it` (an
  IOSurface's mach port through the window's rendezvous, with the sender's pid),
  `a_page_host_linked_again_keeps_the_surfaces_it_sends_at_once`, `a_short_message_s_trailer_is_not_read` and
  `a_capture_has_the_views_frames_at_their_bounds`; `electron`'s
  `a_pinch_magnifies_only_once_the_visual_zoom_limits_allow_it` and `the_views_commands_are_the_view_pages`
  (`viewFocus` among them);
- FrogLight's: `an_electron_page_has_the_network_of_a_renderer`, `the_views_commands_are_the_view_pages`, the scripted steps (`a_last_wait_ends_the_steps_when_it_is_over`,
  `a_chord_names_its_modifiers_and_one_key`), and `tests/shots.rs` (a `--shot` mid-run, read back by pixel); the window
  animations (`window_motion`: a frame asked completed and kept within the limits, frames asked one after the other
  merged, top-left bounds flipped into Cocoa's, full screen followed through its transition, a request during one
  waiting for its end, the green button's, a transition never ended, full screen being no maximize, a closing window
  waiting for its animation and no longer, a line said to nobody; `electron`: `a_bounds_command_says_its_sides_and_whether_it_animates`).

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
    FrogLight. Electron's main process ends its utility processes first on a normal close. The same line comes at
    "Developer: Reload Window", when VS Code kills the window's file watcher itself: as a process and as a thread alike,
    since a killed utility reports 1 in both modes (Electron reports the code `waitpid` gives).
15. **A FrogLight restyle bug, found while building M1** (FrogLight, not this layer). Removing a class whose rule set
    `font-family` (for example `p.x { font-family: inherit }` over `p { font-family: monospace }`) renders the
    initial serif instead of the restored family. A reproduction is in the session notes
    (`froglight-restyle-type-selector-font-repro.html`). `examples/hello` avoids it: its `.idle` state changes only
    the colour.

### Parity with the web edition

`node tools/vscode-parity.cjs [--only web|desktop] [--out <folder>] [--keep]` runs one scenario on VsCompiled's web
edition (LilyFrame: `lilyframe/workbench.html` in FrogLight, with `launch.sh`'s arguments) and on its desktop edition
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
- **The language servers get it now, and nothing else does.** Extensions fork them with an `execArgv` of their own,
  so the main process's flags never reached them. `NODE_OPTIONS` would, but it would also reach every Node run from
  the terminal and every program debugged. Instead, unbound-electron's `child_process.fork` (`lib/js-flags.cjs`'s
  `forkOptions`, installed in the main process and in each utility process or thread) gives a fork of its own Node
  (`process.execPath`, which Electron runs as Node) the runtime's flags it is not given already, before its own: a
  flag in its execArgv or its NODE_OPTIONS stays the child's. A fork of another executable and every spawn are left
  alone, so the terminal's and the debugger's Node, the user's own, never get it. A server that forks in turn, as
  tsserver forks its typings installer, does so from its own Node, without this module: that one is left as it is.

  VsCompiled desktop, two runs at 50 s on 2026-11-30 (load 4-8), against five without (ptrcomp bridge):
  - the two TypeScript servers 85 + 83 → 65 + 67 MB (about −36 MB);
  - the JSON language server 58-61 → 33-34 MB (about −27 MB);
  - the typings installer, forked by tsserver, unchanged (33-35 MB);
  - the same errors in the log; the TypeScript check took the same time on the Electron's Node (above).

#### Series 2: utility processes as threads

With pointer compression and the flag, and utility processes run as processes or as threads
(`UNBOUND_ELECTRON_UTILITY_THREADS=1`):
- **As processes:** 1072 MB (1060–1080), 9 processes.
- **As threads:** 1032 MB (1032–1033), 6 processes.

The main process grows from 37 to 126 MB. The extension host (72 MB), the shared process (32 MB) and the file watcher
(20 MB) are no longer processes of their own. That saves 40 MB, as estimated. It stays opt-in: a native crash in one
thread ends them all.

**Measured again, idle and in use, on 2026-11-30 from 04:13** (`lily/utility-threads`). The bundled build on the
Electron's Node (pointer compression), the ptrcomp bridge, a fresh profile for each run, and processes and threads
taking turns (`measure-tree`, 3 samples 5 s apart). Swap stayed at 2647–2671 MB used of 4096 throughout. The load was
13–37, because another session was compiling Rust: the turns share that drift.
- **Idle:** the folder and its three files open, sampled from 50 s; 3 runs each.
- **In use:** from 22 s, a terminal running `ls`, Quick Open, two lines typed into `hello.ts`, a search across the
  files and the symbol picker; sampled from 75 s; 3 runs each.
- **In use, AI features on:** the same steps, and the agent host starts; 2 runs each.

| | As processes | As threads | Saved |
| --- | --- | --- | --- |
| Idle: the tree (median, range) | 686 MB (647–1201), 9 processes | 621 MB (608–628), 6 processes | 65 MB |
| Idle: all but the window | 377 MB | 348 MB | **29 MB** |
| Idle: main, extension host, shared process, file watcher | 39 + 75 + 40 + 21 = 175 MB | main 145 MB | 30 MB |
| In use: the tree | 692 MB (688–701), 10 processes | 634 MB (629–636), 6 processes | **58 MB** (8%) |
| In use: the main process and its utilities (also the pty host, 24 MB) | 200 MB | main 145 MB | 55 MB |
| AI on, in use: the tree | 799 MB (795–806), 12 processes | 727 MB (724–728), 7 processes | **72 MB** (9%) |
| AI on, in use: the main process and its utilities (also the agent host, 62 MB) | 265 MB | main 196 MB | 69 MB |

- **The idle tree's 65 MB is partly the window's.** One run's window, as processes, rose to 564 MB for a sample,
  which is FrogLight's doing, not the utilities'. Leaving the window out gives 29 MB.
- **A process of its own costs a utility some 10 to 15 MB**, Node's runtime beyond its isolate: three to five
  processes fewer save 30 to 72 MB. What its heap holds moves into the main process. The pty host is 24 MB as a
  process and adds nothing measurable to the main process as a thread. The agent host is 62 MB as a process and adds
  51 MB.
- **What stays a process:** the language servers and the typings installer (the extension host's forks), and the
  agent host's `copilot-runtime` (42 MB, a program of its own). Terminal shells stay processes too.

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

**Commands, for scripts and agents.** `node tools/scalpel.cjs list | measure | watch | compare | help` lists the trees
worth measuring, dissects one now, samples one over time to say what grows (a least-squares line through the tree, each
group, role, process and category), and compares two measures, pids or saved files; each prints text, or with
`--format json` one document of a fixed shape (`"schema": "scalpel/1"`), with exit codes an agent can act on. Their
contract is [Scalpel's command line](scalpel-cli.md); `skills/scalpel/` is an agent skill that runs them.

**Scalpel's own memory on Windows.** Measured as private bytes plus GPU memory, at rest, on the same build. The
window's tree (`scalpel --window`) used to take 251 to 252 MB, more than three times what it measures:

| Process | Before | After |
| --- | --- | --- |
| The CLI's Node, left waiting for the window's | 16 MB | gone: the window's main process runs in it |
| The window's main process (Node) | 29 to 33 MB | 32 to 37 MB |
| The process reader | PowerShell, 115 to 118 MB | `froglight --scalpel-proc`, 10 to 11 MB |
| The FrogLight window | 63 MB, and 23 MB of GPU memory | 64 to 73 MB, and 23 MB of GPU memory |
| Two console hosts | 2.4 MB | 2.4 MB |

The tree now takes 133 to 144 MB. The two changes:

- **The reader.** `tools/scalpel-proc.cjs` keeps FrogLight's own reader open (`froglight --scalpel-proc`, in
  [froglight.md](froglight.md)) and falls back to the PowerShell for a FrogLight built before it.
  `SCALPEL_PROC=powershell` forces the PowerShell.
- **The window's main process.** `openWindow` runs the window's main process in the CLI's Node on Windows, where the
  launcher does not restart itself with its V8 flags. Elsewhere it stays a child, and on Windows too with
  `SCALPEL_WINDOW_SPAWN=1`.

The console hosts exist only when no console is inherited. The window is FrogLight's quickjs-ng bridge: the
`lilyframe_jsbridge.dll` beside `froglight.exe`, unless `bridgePath()` finds a V8 build first.

The window itself is the bulk of what is left: about 41.6 MB of private bytes without scripts. That covers:

- the Direct3D 11 device and driver: about 22 MB, plus 19 MB dedicated and 3 to 4 MB shared GPU memory, of which a
  15 to 16 MB write-combined block is the driver's;
- the page's bundle: about 10 MB;
- the engine and its fonts: a few MB.

The scripts add 30 to 34 MB:

- froglight's Rust heap: about 10 MB (the compiler's computed styles, the UI document and its flex nodes, the host's
  page nodes);
- the bridge, QuickJS and the process heap's growth: about 23 MB, of which only 4.7 MB is QuickJS's JS heap.

The main process's V8 holds 11 MB live; the Node floor is about 19 MB, and a 1 MB semi-space saves only about 2 MB.

**Scalpel v3.** `scalpel --window --v3` (or `SCALPEL_WINDOW_V3=1`) opens the same window as a plain HTML page and a
Froglet script beside it (`tools/scalpel-window/v3`), run natively under the `froglet-native` grant scalpel gives its
own window: [A page's logic in Froglet](froglet-page-logic.md#scalpel-v3-the-page-and-a-script-beside-it). (v2, whose
Froglet built its markup as strings, was removed on 2026-12-02; its history is on `lily/scalpel-v2`.)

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
  with a scratch home and profile, and compared with itself (`tools/scalpel-unbound.cjs`); `q` stops that run. What
  it says (scalpel's lines and the app's output, its pages' console among them) is written as it comes to
  `<logs>/<app>-<date>-<time>-XXXXXX/run.log`, each line after its time, and its windows' and isolates' reports are
  copied to `reports/` there as it stops, so a run is read after it, a crash or a stall included. `<logs>` is
  `SCALPEL_LOGS`, or `scalpel-logs` in the system's temporary folder; the newest ten runs are kept (scalpel's tests
  keep theirs in a folder of their own, so as not to push out the user's). VS Code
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
- **The JS heap** is more than half of either tree. TypeScript's servers alone held 126 MB of V8 pages on unbound,
  before they got the runtime's young generation flag (their footprint 168 → 132 MB: series 1, "The language servers
  get it now").
- **The main process's V8 pages** come to 109 MB, while its four heaps hold 72 MB. Of the 37 MB beyond the heaps:
  - **About 30 MB are pages V8 has given back, never dropped.** V8 frees a page of its cage by making it inaccessible
    first, then asking the system to drop it (`MADV_FREE_REUSABLE`). macOS refuses that for a page that is no longer
    writable, and V8's fallback (`MADV_DONTNEED`) drops nothing on macOS. So the page stays dirty: out of the footprint
    while it is resident, back in it once the system compresses it, for the process's life. Chromium's V8 frees through
    PartitionAlloc, which drops a page before protecting it.
  - **About 7 MB are ArrayBuffers** alive in the heaps, whose bytes are outside them.

  The bridge now drops those pages in the window and its workers (lilyframe-jsbridge's README, "The pages V8 gives
  back (macOS)"; a test: 41 MB kept → 0). The main process and the language servers run on Electron's Node, whose V8
  this repository does not build. The same remedy there needs the package's own Node: V8's `platform-posix.cc` dropping
  before protecting, or the bridge's `madvise` linked in.
- **The window's Malloc Small, 91 MB**, against the 105 MB of the renderer's PartitionAlloc.
- **The window's V8, 112 MB.** The window now gives its heaps too (`<pid>-window.json`, FrogLight's
  `FROGLIGHT_STATS`, from the bridge's `lfjs_heap_stats`): the page's world and each worker's, space by space. Reading
  them showed the bridge measured here was not the one this branch means: built with `RUSTY_V8_ARCHIVE` pointed at a
  full-pointer `librusty_v8.a`, as this branch's notes said, it ran without pointer compression (no cage). Built with
  the ptrcomp library and its binding (lilyframe-jsbridge's README, "Pointer compression"), one run at 50 s on
  2026-11-30 (load 9-19): window footprint 276 → 269 MB, V8's pages (Tag 16) about 110 → 101 MB, page tables 3 → 1.2 MB.
  Of those 101 MB the heaps hold 80: the page 57 MB (old space 38.5, code 7.5, trusted 10), `editorWorkerService`
  10.5 MB and `TextMateWorker` 11.8 MB. All 101 MB are accounted for (vmmap's regions grouped by reservation):
  - the cage, 73.4 MB: the heaps but their code;
  - the code range, 8.0 MB;
  - two WebAssembly memories, 18.8 MB (16 MB committed and 2 GB reserved each, mostly compressed at 50 s): VS Code's
    oniguruma, the TextMate grammars' regular expressions, in the page and in its TextMate worker. VS Code's own JS;
  - about 1.5 MB of smaller regions.

  V8's memory pool is not involved (`--no-memory-pool`: 102 MB either way). The pages given back and kept were 0.9 MB
  at 50 s, and 0 since the bridge drops them: the saving grows with a session's garbage collections.

  Each worker kept its script's text for its life (6.6 and 6.9 MB of large objects, plus the bridge's copy), and wrote
  it to the code cache's folder again at each start. Now its scope reads it once and compiles it from its mapped file
  (lilyframe-jsbridge's README, "Sources in V8's memory"). One run at 50 s on 2026-11-30, warm cache (load 6-9):
  - window footprint 269 → 250 MB, V8's pages 102 → 89 MB;
  - the workers' heaps 10.4 and 11.7 → 4.5 and 5.8 MB, their large objects 0.0 and 0.3 MB;
  - Malloc Large 3.5 MB → none (the bridge's copies);
  - no file added to the code cache's folder by a second launch (5 → 5).

  The TextMate worker still colours the code (a capture).
- **The window's graphics, 88 MB.** Given back at rest already: 19 MB of the IOSurface (56 → 37 MB, with and without
  FrogLight's `--trim`, the same night). Then most of the unmapped graphics memory: VS Code's editor part rounds the
  same box twice (7 then 8 pixels), which FrogLight masked at each caret blink, six layers of nearly the editor's size
  in four targets kept for good (26.8 MB). Now one shape the shader cuts, and the targets taken largest first and
  shared ([froglight.md](froglight.md), "Layer targets at rest"). The window at rest, one run on 2026-11-30: footprint
  327 → 276 MB, owned unmapped graphics 33 → 6 MB, IOAccelerator 15 → 10 MB, and the "Owned physical footprint
  (unmapped)" without a graphics tag 18 → 5 MB. The window's graphics are now 37 + 6 + 10 = 53 MB, against the GPU
  process's 141.

#### What 60% would take

**Measured again on 2026-11-30 at 03:10**, the two trees taking turns (`measure-tree`, 2 runs × 3 samples from 45 s,
load 6-8). unbound ran with this branch's bridge (pointer compression, V8's freed pages dropped, the workers' scripts
read once), the language servers' flag, and the utility processes as threads:

| Role | VS Code 1.148 | unbound |
| --- | --- | --- |
| The page | renderer 310, GPU process 120, network 8: 438 MB | window 248 MB |
| TypeScript's servers (2) | 180 MB | 134 MB |
| JSON language server | 71 MB | 35 MB |
| Typings installer | 35 MB | 34 MB |
| Main, extension host, shared process, file watcher | 92 + 141 + 83 + 30 = 346 MB | 149 MB (one process, three threads) |
| **Total** | **1069 MB** (1063–1076), 11 processes | **600 MB** (597–603), 6 processes |

**unbound takes 44% less than VS Code** (it was 29% less in the series above).

60% less than VS Code's 1069 MB is 428 MB: 172 MB below today's 600. The earlier budget, 60% of the series' 976 MB,
was 391 MB, when the language servers (211 MB) and the window (360 MB) already made 571 MB before the main process.

| Lever | Saving | What it needs |
| --- | --- | --- |
| Merge `lily/vscompiled-web-memory` (layer targets, the bridge's pointer compression, its sources) | Measured: 358 MB (1076 → 718) | The user's go-ahead: it is another session's branch. It merges without a conflict |
| A Node built with pointer compression, in place of the Electron's | Measured through the Electron's Node: 620 MB (1666 → 1046) | About 8 GB of free disk for `build-node.sh --pointer-compression`, then `make-package --node`. Native modules built on V8's C++ API (NAN) must be rebuilt against it |
| Utility processes as threads | Measured: 29 MB idle, 58 MB in use, 72 MB with the agent host ([Series 2](#series-2-utility-processes-as-threads)) | Opt-in (`UNBOUND_ELECTRON_UTILITY_THREADS`): isolation goes ([what a thread loses](#utility-processes-as-threads)) |
| The young generation's flag in the language servers | Measured: about 63 MB (TypeScript's servers 168 → 132 MB, JSON's 60 → 33 MB) | Done: unbound-electron's `child_process.fork` gives a fork of its Node the runtime's flags it lacks; the terminal's and the debugger's Node are not touched |
| The window's remaining malloc and graphics | Some tens of MB | Work in FrogLight. Done: the spare drawables given back once frames are rare (19 MB); no more editor-sized mask layers at each caret blink (window 327 → 276 MB at rest); the workers' scripts read once (269 → 250 MB with the ptrcomp bridge). The window's malloc broken down: VS Code's style sheets, held once, their indexes made compact (Malloc Small 83 → 78 MB; [The window's malloc](#the-windows-malloc)). Left: textures released at rest ([What the memory is made of](#what-the-memory-is-made-of-toolsscalpelcjs)) |

**60% is still out of reach in this scenario, by about 170 MB.** The best measured is 44% less than VS Code:
- **The language servers** take 203 MB of the 428 MB budget, nearly all of it VS Code's JS (TypeScript's compiler
  and its program) at V8's compressed density.
- **The window, 248 MB**, would have to lose most of what is left: V8's pages 89 MB (the page's heap and two
  WebAssembly memories of VS Code's), malloc about 80 MB (most of it VS Code's style sheets: [The window's malloc](#the-windows-malloc)),
  graphics about 53 MB.
- **The main process, 149 MB**, holds four isolates: the main, the extension host, the shared process and the file
  watcher. About 30 MB of it are V8's freed pages that macOS keeps. Only a Node of the package's own can drop them
  (the bridge's remedy, linked into it).
- **What 428 MB would need.** Those three remedies would come to some tens of MB, not 170. The rest is VS Code's JS
  in more processes than one: how many processes run is VS Code's choice, not the runtime's.

These figures replace an earlier measurement of the same scenario (VS Code 1033 MB, unbound 1655 MB on Homebrew's Node
with the bridge and FrogLight of this branch).

The development (transpiled) build was not measured again. In the earlier run it cost about 300 MB more than the
bundled one: one module per source file, `--nolazy`, and `--inspect` on two of its processes. Measure the bundled
build.

#### The window's malloc

**Recorded on 2026-11-30 at 03:21.** A wrapper started FrogLight alone with `MallocStackLogging=lite` (FrogLight's
environment is the main process's). At 50 s, `heap` and `malloc_history -callTree -ignoreThreads` read the window's
live blocks: 570,625 blocks and 96 MB, in 95 MB of Malloc Small. So it is live data, not fragmentation. By owner:

| Owner | MB | What |
| --- | --- | --- |
| The cascade's rules | 24 | VS Code's 15,109 rules, 19,739 entries (one a selector): selectors 8.6, declarations 5.3, the entries 3.6, each rule's text 2.5, the ancestor filter's keys 1.8 |
| Their indexes | 9.3 | The rule indexes 4.5 (28,601 small lists), the invalidation indexes 3.5 (25,803), the positional one 1.0 |
| V8's ArrayBuffers | 8.4 | Mostly VS Code's minimap (`ImageData`) |
| AppKit and the system | 9 | |
| The compiler's caches per element | 6 | |
| V8's own | 5 | Its pages' metadata 2.6, the isolate 1, ICU 1.5 |
| The UI tree | 4.7 | |
| The style sheets' texts | 3.7 | `workbench.desktop.main.css` is 1.75 MB of it (10,475 rules) |
| The canvases' pixels | 2.8 | Kept to upload a texture again once the GPU's copy is evicted |

No owner is big and avoidable: it is VS Code's CSS, held once. The indexes are held five times. The page keeps four
cascades besides its own (`KEPT_CASCADES`), with their indexes: when a submenu's style sheet is added or taken out
again, the page takes one back instead of indexing 15,000 rules again (about 20 ms). Their caches per element are
small (165 KB for the four, measured), and they are emptied when the cascade is taken again.

Two cuts, both in `lilyframe-compiler/src/cascade.rs`:
- **The indexes keep every name's list in one array** (`Lists`). Before, each name had a `Vec` in a block of its own,
  most of them holding one to three rules.
- **A rule keeps only its selectors' text.** Its sheet's name, a long address, is shared, where it used to be written
  again in every rule's text. Diagnostics still name a rule `<sheet>: <selectors>`.

Measured with a counting allocator, on the workbench sheet alone (13,431 entries):

| | Before | After |
| --- | --- | --- |
| The rules | 13.76 MB | 12.41 MB |
| The rule index | 652 KB, 4,274 blocks | 371 KB, 43 blocks |
| The state and condition indexes | 88 KB | 52 KB |
| The invalidation index | 689 KB | 445 KB |

The window, before and after in turns (03:43–03:49, load 4 to 12; three runs each, the third with `heap`):

| | Before | After |
| --- | --- | --- |
| Malloc blocks (`heap`) | 539,878 | 488,756 (−51,122) |
| Blocks under 16 KB | 41.2 MB | 38.6 MB |
| Malloc Small, dirty | 82, 83, 84 MB | 74, 80, 81 MB |
| Footprint | 243, 244 MB (and 261 MB with 56 MB of IOSurface) | 233, 239, 241 MB |

The blocks over 16 KB vary from run to run by a few MB: they are V8's ArrayBuffers mostly. So the block count is the
steady measure. The tests `the_rule_indexes_keep_their_lists_in_one_array` and
`a_rule_does_not_keep_its_style_sheets_name_again` count the blocks and bytes held, and fail on the code before
(3,002 blocks for 3,000 rules' index, 4,005 for the invalidation index, 184 KB for a long sheet name over 1,000 rules).

## Other Electron apps: Claude, Bitwarden, Fluxer

Three installed apps, run on unbound-electron through scalpel's experimental run (`tools/scalpel-unbound.cjs`: a
scratch home and profile, the apps' own data never read), with no sign-in, on 2026-11-30. Each fix is what Electron
itself does; none is for one app.

| App | Electron | What stopped it | Fixed by | Where it gets to |
| --- | --- | --- | --- | --- |
| Fluxer 2026.1124 | 44.10.0 | "The requested module 'electron' does not provide an export named 'ClipboardItem'" | The ES module of `electron` made from the CommonJS one's keys; Electron 44's names (`ClipboardItem` and the clipboard's promises, `ServiceWorkerMain`, `sharedTexture`) | — |
| | | Then `ERR_UNKNOWN_URL_SCHEME`, retried, no window shown: its page `fluxer-app://app/…` is a body its handler writes for each request | Handlers that answer with bytes: the spool, the page's scheme address kept, its fetches the handler's, `webRequest` on scheme requests, `webFrameMain.fromId` ([Custom schemes](#custom-schemes)) | — |
| | | Then its runtime chunks failed ("Failed to load the script /assets/…": 7 of its 82 scripts reached the handler) | A scheme page's added scripts and imported modules are asked of the handler by address | — |
| | | Then its React app never mounted: rspack waits for a style sheet link's `load` or `error`, which never fired | A style sheet link fires `load` or `error`, as Chromium's; whether a scheme address exists is the handler's answer | — |
| | | Then "SecurityError" from `history.replaceState` (its router, `/channels/@me` to `/login`): every custom scheme had an opaque origin | A `standard` scheme's address has an origin of its own, a `secure` scheme's page is a secure context ([Custom schemes](#custom-schemes)) | Its first screen, drawn: "Choisir vos paramètres par défaut" (language and theme); nothing chosen |
| Claude 6.28899 | 45.3.3 | "Invalid value used as weak map key", after the warning that a WebContentsView shows nothing | A `WebContentsView` has its WebContents from the start, its page in a hidden page host; the view tree ([Windows](#windows)) | — |
| | | Then the process aborted: "bundleProxyForCurrentProcess is nil" (its Swift addon's notifications) | The main process runs from an app bundle ([macOS](#macos-an-app-bundle-and-the-systems-libraries)) | — |
| | | Then "app.configureWebAuthn is not a function" | `app.configureWebAuthn` on macOS, as Electron 45 has it | — |
| | | Then its page logged "'rel' has no supported tokens" (`link.relList.supports(…)` threw) | A link's `relList` supports Chromium's keywords (`preload`, `modulepreload`, `stylesheet`…) | Its window opens and stays up, blank: its pages are WebContentsViews, run but not drawn (until the row below); it quits cleanly (code 0) |
| | | Then its main view, `https://claude.ai`, failed with `ERR_UNKNOWN_URL_SCHEME`; once loaded, the view's page host was refused when it connected ("the main process closed the connection before INIT") | Pages from the web, the main process their network ([Windows](#windows)); a page host's FrogLight is let in | Its view loads `https://claude.ai` in its hidden page host and runs it: Cloudflare answers 403 with its challenge page, whose scripts run and fetch through the session, but the challenge's frame (`challenges.cloudflare.com`) is another origin's, shown without its scripts, so the challenge never completes; Claude loads the page again after about 20 s. Nothing was signed in to |
| | | Then its window stayed blank: a `WebContentsView`'s page ran in a hidden page host and was not drawn | Each view's page drawn in its window's FrogLight at its view's bounds, with its input ([Windows](#windows)); the parser adds a long text in linear time (the challenge frame's 665 KB inline script held the window about 35 s); an overlay scroll bar at rest and a hidden page's animations no longer keep the window drawing (a core spun) | Its window draws its own page: Claude's "Couldn't connect to Claude" card, retrying, with its Reload button (drawn without its styles). Its `https://claude.ai` view loads in the window's process, its page laid out unseen, and stops at the challenge. Claude keeps that view hidden: it hides it on the load error (Cloudflare's 403) and shows it again only on a subframe's `did-frame-navigate` once a Turnstile frame is there, an event unbound-electron does not emit. At rest its window's FrogLight uses under 1% of a core (it spun one before). Nothing was signed in to, and the challenge was not interacted with |
| | | Then its `https://claude.ai` view's page started again when its view was put in the window (it loads first in a hidden page host), and ran on the window's thread | Each view's page in a page host of its own for its webContents' whole life, its frames shown by its window (macOS, [Windows](#windows)) | Its `https://claude.ai` view's page runs in its page host from its first load on, the window never reloading it: it gets to Cloudflare's challenge, Turnstile's script and frame fetched, and stops at the challenge; Claude loads it again after its own timer (about 15 s). Its window shows its "Couldn't connect to Claude" card and Reload button, styled (the row below). Nothing was signed in to, and the challenge was not interacted with |
| | | Then its window's own page drew without its styles (a serif font, a solid red disc), its "Retrying automatically…" spinner stood still, and it logged "getInitialLocale failed … (origin null) did not pass origin validation" | A style sheet linked by a `file:` URL inside the site is read (Vite's preload helper links one so); a corner radius past the core's largest coordinate (Tailwind 4's `rounded-full`, `calc(infinity * 1px)`) is that largest, instead of the core refusing the whole page; `@supports` answers for the colour properties (Tailwind 4 puts its translucent colours behind `@supports (color: color-mix(…))`); keyframed and transitioned transforms interpolated by their functions, as Blink does (`rotate(360deg)` turns; the compiler's `PORT.md`); a frame's origin serialized as Chromium's `url::Origin` (`file://` for a `file:` page: Node's URL gave `null`, and Claude refuses IPC from an opaque origin) | Its "Couldn't connect to Claude" card drawn as in Electron: its font, the pale disc behind the warning icon, the Reload button, the spinner turning (two captures 150 ms apart show its arc at two angles); no origin error. Its view stops at the challenge. Nothing was signed in to |
| | | Then Claude kept its `https://claude.ai` view hidden: it shows it again only on a subframe's `did-frame-navigate`, and the challenge's frame (`challenges.cloudflare.com`) was another origin's, run without its scripts | A page's iframes are subframes as Electron has them, with their events ([Windows](#windows)); another origin's iframe runs in a world of its own, reached only as HTML's cross-origin `WindowProxy`; messages waiting for an iframe follow it when the page's nodes move; `postMessage` needs its message and an `undefined` one arrives as `undefined`, as Blink's | Its window shows its `https://claude.ai` view: Cloudflare's "Performing security verification" page, with Turnstile's widget drawn in its frame ("Verify you are human", its checkbox, Cloudflare's logo). It **stops at the challenge**: nothing was clicked or typed, no user agent was set, nothing was signed in to |
| | | Then, when claude.ai answered `/` with 302 to `/login` instead of the challenge, its view's page host never started and the window stayed blank: on the first page that loads, its `did-navigate` listener calls `navigationHistory.getEntryAtIndex(0)`, which was missing, and the listener's throw ended the navigation before its page host started (a 403 takes another branch of that listener, so the challenge page had loaded) | Electron's whole `navigationHistory`, over the one entry kept; a navigation's and a load's events emitted as Electron's native code emits them (`event_emitter_caller.cc`, `node::MakeCallback`): a listener that throws is an uncaught exception and the navigation goes on | Not run on Claude after the fix: the `navigation-history` test does what its listener does. Before it (2026-11-30, two runs), `/`, `/login`, `/api/desktop/features` and `/api/bootstrap` were all answered 200, no challenge; nothing was signed in to |
| | | Then, on its login page, "Continue with Google" did not start the desktop app's sign-in: its main process logged no `[Auth]` line. claude.ai takes the desktop flow (its `Auth.doAuthInBrowser` binding, then the app's `claude://` callback) only when `navigator.userAgent` names the app (`/claude(nest|gov)?\/([^ ]+)/i`), and the default user agent had no app token | The default user agent as Electron's `BuildApplicationUserAgent` (`shell/common/application_info.cc`): the app's name and version first, `Claude/<version> LilyFrame/… Electron/…` (`user-agent` test). Claude on macOS does not change the fallback; its Windows MSIX build appends ` MSIX` | Not run on Claude after the fix (a sign-in is the user's). Its next step is in its main process: an `ASWebAuthenticationSession` through its own native add-on, with `BrowserWindow.getNativeWindowHandle()` for its anchor, else the system browser, whose `claude://` callback macOS gives to the installed Claude ("What is left") |
| | | Then (read in its code, not run) its sign-in: its main process starts an `ASWebAuthenticationSession` from its native add-on, `new AuthRequest().start(url, "claude", hostWindow.getNativeWindowHandle())`, over the handle's window. The handle was eight zero bytes, which the add-on refuses ("null native window handle"), and the main process ran no Cocoa loop; Claude then signs in through the system browser, whose `claude://` callback macOS gives to the installed Claude | On macOS, `getNativeWindowHandle()` is an `NSView` of the main process in a window just above the FrogLight window, and the main process runs Cocoa's run loop once an addon loads ([macOS: Cocoa in the main process](#macos-cocoa-in-the-main-process); `cocoa` test) | Not run on Claude (a sign-in is the user's). An addon signing in as Claude's does, over `getNativeWindowHandle()`, on a page of its own: its callback came back to the process that started the session ([macOS: Cocoa in the main process](#macos-cocoa-in-the-main-process)) |
| | | Then, run by the user (a sign-in is theirs), its claude.ai window's page host panicked: "index out of bounds: the len is 0 but the index is 502" in `lilyframe-host/src/document.rs`, a script's `focus()` on a page compiled again before that page was laid out (its new document has no boxes until then). The user saw its captcha's images blank and its loading never end, the panic the last line of the run's log | A script's focus on a page not laid out yet is given right after the layout, as Chromium focuses an element once its style and layout are up to date (`Element::focus`); a page compiled again twice before a layout keeps it (lilyframe-host's `tests/script_focus.rs`) | Not run here: the sign-in and its challenge are the user's |
| | | Its claude.ai view's calls to its main process refused: "Incoming "isHostLoopModeEnabled" call on interface "ClaudeVM" from an unconfirmed sender (process 5384, frame 1) did not pass origin validation", and so `ClaudeCode.resolveLocalSettings` and `LocalPlugins.getDownloadedRemotePlugins`. Every IPC event said frame 1, while a page's main frame is named by its WebContents's id, so only the first page's calls were confirmed | An IPC event's `frameId` is its sender frame's routing id: `webFrameMain.fromId(event.processId, event.frameId)` is `event.senderFrame`, as in Electron (`test/ipc-sender-frame.test.cjs`). The renderer's `webFrame.routingId` still says 1 | Not run here: Claude is run by the user |
| | | Then, run by the user, its sign-in challenge (an iframe of another origin) drew blank pictures, its example and every tile. Each of its images, from a third origin, loaded at 0 x 0: the frame's realm has no network grant, and its img never asked the main process for the bytes, so a canvas drew nothing | An img of another origin in such a realm is asked of the main process as Blink's img asks it (HTML's "potential-CORS request": `no-cors` with credentials, or `cors` with its `crossorigin` attribute, destination `image`); an opaque answer keeps its bytes for the bridge's decoder only (a page's own `no-cors` fetch still gets none), and taints a canvas; one CORS let through leaves it clean; one CORS refused fires its error event (`test/frame-images.test.cjs`, failing before with every image at 0 x 0). Each such image is fetched while the frame's script waits, one at a time | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user, its main process aborted (SIGABRT, its crash report's faulting frames in `claude-native-binding.node`) as its native addon started its sign-in's web authentication session: objc2 asks the Objective-C runtime for the class `ASWebAuthenticationSession` and panics when it is missing ("class ASWebAuthenticationSession could not be found", `src/platform/macos/web_auth.rs:20`). The addon links AppKit, Foundation and Security, not AuthenticationServices, which Electron's framework has loaded; the system libraries were loaded only once an addon failed for a flat-namespace symbol, and this one loads | Electron's system libraries loaded before an app's first native addon, as its framework has them ([macOS](#macos-an-app-bundle-and-the-systems-libraries); `test/macos-libraries.test.cjs`: an addon that links only the Objective-C runtime finds the class in a registered process, failing before). Of the class names in Claude's addon, it was the only class its own links did not bring | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user, its challenge's pictures showed, then went blank as soon as the window was touched, and the window lagged badly. Two causes found in fixtures, not yet in the user's run logs. Each canvas drawn into went to the host after every script call as base64 of its whole bitmap: for a canvas of the challenge's size (1040 x 1140) redrawn each frame, some 6 MB of base64 a frame, and FrogLight's main thread spent about half its time in `base64_decode` (`sample`), some 15% more encoding it and reading its text. And a canvas's texture was keyed by its element's id, which each document numbers from its own start: a page's canvas and its frame's, or two frames', could share one texture, the view that drew last took it, and the other canvas showed its pixels | The pixels go as they are (`canvas.rgba`: the engine's glue appends a typed array's bytes to the operation's text, never made text; base64 still for a host that does not take them). For that canvas, in an iframe of another origin, nine tiles redrawn each frame (a hidden fixture; old and new binaries one after the other at the same load), 27 frames a second before, 59 after (the display's 60). Each canvas picture has a texture key of its own, given back at the next frame once its view goes (a frame navigated or removed); lilyframe-host's `tests/canvas_texture_keys.rs` failed before, the page's canvas showing its frame's pixels. Whether that is what the user saw is for their next run | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with those two fixes, the pictures still went, with the whole challenge (its iframe) as soon as the window was touched. Its log said nothing (a frame's page lost said nothing then); in its view's report, the frames where the user's input came spent 3 to 7.6 s on the input and up to 11 s in the view's stage, as an iframe's page loaded again and its scripts run anew would. A fixture found one cause: lilyframe-host loaded an iframe's page again whenever its `name`, `scrolling` or `sandbox` changed in the document, taking those for another page. Chromium navigates a frame only when its src or srcdoc changes (or its element is inserted again) | A frame keeps its page for as long as its src, srcdoc and web view do, as Chromium's. `scrolling` taken at once (its page compiled again, its DOM, scripts and scroll kept), `sandbox` with its next navigation (HTML §4.8.5), its new `name` its record's (its scripts' `window.name` stays the one it started with). An iframe's page lost on an error now says so in the log, once (`an iframe's page is shown no more (…)`), and one loaded again says what changed, never the address (`an iframe's page is loaded again: its src's fragment changed`; its query, its src, its srcdoc). A src changed in its fragment alone still loads the page again here, where Chromium only moves to the fragment. lilyframe-host's `tests/frame_kept.rs` (fifteen changes of an iframe or around it, its starts counted after each): before, `scrolling:2 name:3 … navigated:4`; now 1 throughout, and 2 after its src changes. Whether that is what the user saw is for their next run | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with that fix, the challenge still went as soon as it was clicked in, its pictures not showing this time. Its log said nothing of its frames (none loaded again, none lost). Two divergences from Chromium's pointer found in fixtures. A box fixed in the window was found at a point before anything else, whatever its z-index: a backdrop fixed under a dialog, of a lower z-index than the dialog's absolute or relative box, took every press meant for the dialog, before it in the tree or after it (such a backdrop closes its dialog when pressed). And the page around an iframe of ours heard every move, press and release made in the frame, at the frame's element, before the frame did; Chromium routes them to the frame alone and tells the page only that the pointer left it | A fixed box of z-index auto or above loses the point to a box of the page's scrolled content painted over it (`paints_over`, the order the page is painted in; a fixed box of negative z-index keeps its own rule). Over an iframe showing a page of ours, or pressed in one until the release, the page around it hears nothing but that the pointer left it (the bridge's `leave`: `mouseout` and `mouseleave` of what it hovered) and gets the press as the user's gesture (HTML's activation goes to the frames around the one pressed in); a press the page heard stays its own until the release, over a frame too (a slider's or a sash's drag), as Chromium's. lilyframe-host's `tests/frame_clicks.rs`: a click in a frame at the same point in seven layouts (a fixed backdrop under the frame's box before and after it, a veil over it that lets the pointer through, a container of the page's width, the page scrolled, the box transformed, the box fixed) reaches the frame's page and not the page around it; before, the two backdrops took the press, and the page heard every one at the frame's element. A frame's `window.name` stays the one it started with when its iframe's `name` changes (the HTML standard names a frame with it when the frame is made; whether Chromium renames it is not checked). Whether either is what the user saw, and why the pictures did not show this time, is for their next run | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with those fixes, the challenge stayed when clicked in, but every click acted 5 to 10 s later, and its next set of pictures did not show. In the window's report, frames of those moments spent up to 24 s in the view's stage (the frames' scripts), nothing drawn meanwhile. Every request of the web that the main process answers for a page from the web (its own origin's `fetch` and `XMLHttpRequest`, all of an iframe's, an iframe's img of another origin) waited for its answer on the window's thread, one at a time, the window with it, its input too: the challenge's pictures are such images, fetched one after the other | Those requests are sent at once and answered later, as Chromium's renderer runs while its network service answers: the link's requests answered later (`electron.rs`'s `Later`), the page's `fetch.later`, `fetch.answers` and `fetch.forget` (lilyframe-host's `scripts.rs`), and the bridge's `fetch`, asynchronous `XMLHttpRequest` (its abort and timeout too) and img of another origin through them, each answer in a task of its own; an answer wakes the window's loop. lilyframe-host's `tests/later_fetch.rs` and the live `test/slow-fetch.test.cjs` (a page and its iframe of another origin, each with a fetch, an `XMLHttpRequest` and an img answered 800 ms later, in a window and in a `WebContentsView`): everything comes in 0.8 s, the 20 ms timer runs every 22 ms, six requests are under way at once; before, 3.2 s, the timer stood still all along, two at once. A synchronous `XMLHttpRequest` still waits, as in Chromium; the page's own origin's images and its scripts still wait for the main process (what is left). Whether this is the delay and the missing pictures the user saw is for their next run | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with that, the window showed its page, went white for about 10 s, then came back; the challenge's tiles were still blank. In the claude.ai view's report, its second frame spent 7.1 s in scripts: its 174 ES modules fetched one after the other (V8's loader asks for each when it reaches it; `<link rel=modulepreload>` was not acted on), and its 38 fonts one at a time while its style was compiled. Later, after the challenge's frame appeared, 137 more modules came one at a time for 10 s on the same thread, the frame standing still, its pictures asked only after them | The files a page from the web will need are asked of the main process at the same time, each read then waiting only for its own answer, as Chromium fetches a module graph: a module's imports as soon as it is compiled (V8's loader, the bridge's `__lily_module_ahead`), a `<link rel=modulepreload>` (or `preload` `as=script`, parsed or added by a script), a module or deferred `<script src>`, each face's first @font-face source (lilyframe-compiler's `resolve_ahead`); the host's `script.ahead` and `electron::scheme_file_ahead` (at most 64 under way). The live `test/module-graph.test.cjs` (fifteen modules, four levels deep, three of them preloaded, each 400 ms late): 1.6 s with six under way at once; before, 5.7 s, one at a time. Each file is still read while the window waits for it (what is left) | Not run here: the sign-in and its challenge are the user's |
| | | Its challenge's tiles stayed blank in every run, though their nine JPEGs were fetched each time. A probe of the same shape (a page from the web, an iframe of another origin, pictures of a third origin) drew only a canvas: no `<img>`, no background a script sets, none the HTML names, in the page or in the frame. The main process keeps a file it fetched for a page in its origin's folder of the spool (`<spool>/http/<host>/…`), and FrogLight read a page's pictures from the page's own folder only (`images.rs`'s `within_root`), so another origin's were refused, the canvas drawing the bytes the page's script was given | A file the main process named for an address (lilyframe-compiler's `scheme_file`, remembered by `scheme_answer`) may be read as a picture too, a raster's (its address, and again by the worker that decodes it) and an SVG's, as Chromium's network service gives a renderer the bytes of any origin. The live `test/other-origin-pictures.test.cjs` (five pictures of a third origin in a page from the web and in its iframe, in a window and in a `WebContentsView`: a background a script sets once the picture is preloaded, an `<img>`, a canvas, a background the HTML names, an `<img>` of an SVG): each box drawn its colour in the window's capture; before, every box white but the canvas's. The probe's JPEGs drawn too | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with that (2026-12-01), its clicks acted at once, but the challenge's grid of pictures stayed blank, its example and its tiles. The challenge's other kinds (a picture to mark an area of, one to drag onto) had shown in earlier runs; the grid never had. Probes of the same shape on that build (a page from the web, an iframe of another origin, a third origin's JPEGs): every canvas drawn (`drawImage` of an img with and without `crossorigin`, of an `ImageBitmap`, of a Blob's img, after `decode()`, scaled, replaced on a click), every img (of a `blob:` URL too), a background of a canvas's `toDataURL`, the pixels a script reads and puts back; only a background whose `url()` names a `blob:` URL stayed blank. The host draws a CSS image from the bytes it was given, and only an `<img>` loading a `blob:` URL gave it a Blob's bytes | `URL.createObjectURL` gives the host a Blob's image under its URL as the URL is made (the bridge's `putBlobImage`), as Blink's style loads a `blob:` URL's image as any other: a raster by its bytes, whatever its type says (Blink's decoders sniff), an SVG typed `image/svg+xml`, at most 8 MB; nothing for a Blob that is no image. Revoking the URL takes nothing back: what was shown stays shown (the host's image store is a 64 MB FIFO). The bridge's `a_blob_urls_image_is_given_to_the_host_for_a_style_to_name` (failing before) and a sixth box in `test/other-origin-pictures.test.cjs` (a background of a fetched picture's `blob:` URL): white before, in the page and the frame, in a window and in a `WebContentsView`; its colour now. Whether the grid draws its tiles so is not known (none of the challenge's code was read): it is the only common way found that did not draw | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with that (2026-12-01, round 21), the grid was still blank, its clicks working: its nine tiles' JPEGs had come, valid, but the host made no picture of them. A probe found every request the host makes for an iframe's files (the pictures its HTML names, a background its script sets) asked as its page's: the page's address their initiator, so their Referer the page's origin and their cookies the page's context, though the frame's script's own preload of the same picture went as the frame's. A server keeping its pictures to its own pages answers the preload and refuses the background, which the host then remembers as no file. Also, a page from the web's `<img>` and `Image` of another origin went over the bridge's own network (granted to every Electron window), with no Referer nor the session's cookies | An iframe's compile and the DOM changes its scripts make ask for their files as its frame's (`electron::in_frame` around the frame's `compile` and its scripts' `apply`), as Chromium's subframe asks them: the frame's address their initiator (fec5731d). A page's `<img>` and `Image` of another origin are asked of the host's network (the main process, its session) before the bridge's own (6cf157a1). `test/other-origin-pictures.test.cjs`'s picture server now answers a picture shown only to its realm's Referer: the frame's four pictures refused before fec5731d, the page's images before 6cf157a1; all drawn now. The bridge's `a_page_from_the_webs_picture_of_another_origin_is_asked_of_its_network_first` (failing before). Whether the challenge's picture server checks the Referer is not known (none of the challenge's code was read, nor its servers asked): it is the one difference found between the requests that were answered and the pictures that did not draw | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with that (2026-12-01, round 22), the grid was still blank; asked again, the challenge's other kind showed its large picture, its small example grey. The spool (names, sizes and types only) held the nine tiles and the example, each a valid JPEG of its own path, all asked as files and answered; the claude.ai view's page host (its window report) held 8 textures throughout, the claude.ai page's own. So the pictures came, as files, to the process that draws them, and no texture was made of them; why is not seen from outside. The large picture that does show did not come as a file (none of its size was spooled): drawn from bytes the frame's script was given, as a canvas's are. The probe and the fixtures of the same shape draw every picture, in a window and in a view's page host | `LILYFRAME_TRACE_IMAGES=1` (host only, [Environment](#environment); 940ca216): each picture followed from the main process's answer to the view's draw, each line once, in the run's log; the run of round 23 has it on. Found on the way, not the cause (each tile has a path of its own): the spool keeps one file a path, its query left out, so two addresses that differ only by their query (`/image?id=1`, `/image?id=2`) share a file, the last answer written over the other, and the host's image store, keyed by that file, shows one picture for both (a follow-up, done in 0e442d26) | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with the trace on (round 23): the small example came twice, as bytes the frame's script was given (an opaque answer, 3807 bytes, 110x110) and as a file the main process answered for the challenge's frame (a valid 110x110 JPEG in the spool); after that, no line of the host's image store or of the view for it: neither drawn nor refused nor waiting. So the view never asked its store for the picture: no fill command of a box that names it, or no box naming it as compiled. Which of the two is not seen from the round-23 trace | The trace says it (969db754): each node that names a picture, what would draw it (`named`: a fill command or none, its fill, opacities, visibility and box), and each picture a live page names that the compiler cannot draw (`unresolved`). And the spool's query (0e442d26): a subresource whose address has a query has a file of its own | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with that (round 24): the small example's box was named `filled by its pictures only` but had no fill command, its box 70 wide and 0 high, so nothing drew it. Its picture had come and been put (110x110), and its frame's file had been answered. Its presses: each logged press was the page around the challenge's (the pointer trace printed none of a frame's), and the challenge went at the first one ("it goes when I click on it"); where the challenge's iframe was then is not in that trace | An img's width and height (b5460278): an img without a box (a preloaded `new Image()`) gave 0 x 0, not its natural size as Blink gives it, so a page sizing a picture by them laid it out 0 high (and one that showed gave its attributes, not its content box). The pointer trace now says, for a press the page hears, where each iframe was and what is under the point, and logs a frame's presses too; `tests/frame_clicks.rs` covers a dialog's box centred by a percentage translate, scaled, moved in place, shown, faded in, or its frame sized after it loaded (all reach the frame) | Not run here: the sign-in and its challenge are the user's |
| | | Then, run by the user with that (round 25): the small example drew (its box 70x70), every press in the challenge was its frame's page's (the trace's `the page of iframe node`), and the challenge stayed. Its pictures showed in part ("a bit but not all"), and a press on its large picture showed no marker where it was pressed; each press of the frame's buttons was answered (a new picture asked) | A frame's page heard the pointer as no browser gives it: a `mousedown`, a `mouseup` and a `click` made by the host, no pointer event (`pointerdown`, `pointerup`, `pointermove`), no move, nothing of what the pointer went over or left, the right button as the middle one, no modifier. A page that draws what is pressed on at `pointerdown` (a canvas's) heard nothing of the press. Its scripts now hear it as the window's page hears its own (the DOM makes the events from the host's moves, presses and releases), in `tests/frame_clicks.rs` | Not run here: the sign-in and its challenge are the user's |
| Bitwarden 2026.2.1 | 39.2.6 | `loadFirstAvailable` in `@bitwarden/desktop-napi`: "symbol not found in flat namespace '_OBJC_CLASS_$_ASCredentialIdentityStore'" | The system libraries Electron's framework links, loaded before an app's first native addon | — |
| | | Then "Cannot read properties of undefined (reading 'replace')", its `cleanUserAgent` reading `win.webContents.userAgent` | `webContents.userAgent`, and the user agents chained as Electron's | — |
| | | Then "response.setEncoding is not a function" (electron-updater's check) | `net.request`'s response an `IncomingMessage`, a Readable | — |
| | | Then "path must be shorter than SUN_LEN" for its IPC socket: scalpel's scratch home was under the system's long temporary folder (113 bytes, past `sun_path`'s 104) | scalpel gives an unbound run a short home, `/tmp/scalpel-home-XXXXXX` (scalpel's, not the emulation's) | Its login page, drawn ("Se connecter à Bitwarden"); nothing typed into it |

What is left:
- **Claude stops at Cloudflare's challenge**, by design of this work: it is never clicked, scripted or bypassed, and
  the engine does not pretend to be another browser to pass it. Nothing would go past its sign-in page here anyway.
  What its frame and Claude needed, each done as Chromium or Electron does it:
  - the app's token in the default user agent (`Claude/<version>`), without which claude.ai signs in with Google as
    a web page would: Electron's `application_info.cc`;
  - the subframe and its events: Electron's `electron_api_web_frame_main.cc` (the frame) and
    `electron_api_web_contents.cc` (`did-frame-navigate`'s arguments);
  - another origin's window and location, both ways: Blink's `v8_cross_origin_property_support.cc` and
    `binding_security.cc`;
  - `postMessage`'s required message: Blink's bindings generated from `window.idl`, `message_port.idl`,
    `broadcast_channel.idl`, `worker.idl` and `dedicated_worker_global_scope.idl`. Before, a `postMessage` without a message reached
    the frame's own handler, which threw "Cannot read properties of null (reading 'source')";
  - an `undefined` message delivered as `undefined`: Blink's `message_event.cc` (`MessageEvent::Create` from the
    message's `SerializedScriptValue`);
  - a frame's cookies, its own origin's, scoped by host and not by port (RFC 6265 §8.5).
  What its frame does here, and Chromium would not:
  - its console probes (objects with their own `toString`, `%c%o` formats) were formatted by LilyFrame's console,
    which called a page's `toString` and read errors' `stack`. Chromium formats nothing without DevTools open. Since
    round 10, the console's text is V8's inspector text, with nothing of the page's run: no getter, `toString`, proxy
    trap, `stack` or `Error.prepareStackTrace`, and no `%` substitution. The `ErrorEvent`'s message is V8's
    `Uncaught ` + `Object::NoSideEffectsToString`. The sources are `v8-console-message.cc`, `v8-console.cc` and
    `objects.cc`; [the bridge's README](../native/lilyframe-jsbridge/README.md#the-console) has the rules and the
    tests. `LFJS_CONSOLE_DETAIL=1` gives a developer the detailed text back ([Environment](#environment));
  - two runs of four logged "Worker blob:https://challenges.cloudflare.com/…: Error: blob:… could not be loaded".
    Not looked into.
- **Claude's sign-in callback** (read in its code, not run: a sign-in is the user's). With the app's token in the user
  agent, "Continue with Google" calls the `Auth.doAuthInBrowser` binding. Its main process then:
  - starts an `ASWebAuthenticationSession` from its own native add-on (`@ant/claude-native`, which loads here), with
    `BrowserWindow.getNativeWindowHandle()` as its anchor. Since 2026-12-01 that handle is an `NSView` of the main
    process over the window, and the main process runs Cocoa's loop
    ([macOS: Cocoa in the main process](#macos-cocoa-in-the-main-process)). macOS should first ask the user whether
    Claude may use claude.ai to sign in, then open the page in its sign-in window; the session's
    `claude://login/google-auth?code=…` comes back to the process that started it, as the test's addon's did. Not
    seen on Claude yet;
  - else, when the session fails, opens the system browser. The browser ends on
    `claude://login/google-auth?code=…&hop_nonce=…`, and macOS gives that link to the installed Claude, not to the
    run. `app.setAsDefaultProtocolClient` and `isDefaultProtocolClient` answer false here, and nothing delivers
    `open-url`. Taking `claude://` for the run's bundle would take it from the installed app as well: that is the
    user's call.
  Its handler of `claude://` links has the email sign-in's magic link too (`claude://claude.ai/magic-link#…`), which
  is opened from an email, not through a session: that one still reaches the installed Claude, not the run.
- **Claude's view in the fallback** (`UNBOUND_ELECTRON_VIEWS=inprocess`): before, the view's page failed to load
  Turnstile's script ("Failed to load the script https://challenges.cloudflare.com/turnstile/…"). In the
  `cross-origin-frame` test, that script (`api.js?render=explicit`, added by a script) loads in the fallback. In a
  run of Claude in the fallback (2026-11-30), its window showed its "Couldn't connect to Claude" card, and the log had
  no line from the view's page at all, that error included. Not looked into.
- **Fluxer's first screen**: its language list draws open and empty, and its flag shows as a missing glyph
  (LilyFrame's rendering: the bridge has `popover`, so the cause is elsewhere, not looked into). When it is stopped
  it logs "The account engine exited unexpectedly" (code 1), at stop only.
- **Bitwarden** logs "No handler registered for 'sshagent.clearkeys'". That is Bitwarden's own behaviour, and
  Electron answers the same: its `MainSshAgentService` registers `sshagent.init` and `sshagent.isloaded` when it is
  made, and `setkeys`, `signrequestresponse`, `lock` and `clearkeys` only in `init()`, which runs on
  `sshagent.init`; a renderer asking `clearkeys` before that gets this error in Electron too.
- **Bitwarden's page**: its checkbox draws as a plain white box, and a dark band shows along the window's bottom
  (LilyFrame's rendering, not looked into).
- None of the three was used past its first page: no sign-in, no vault, no messages.

## Next steps

1. Done: the built-in extensions, the editor's colours, the terminal, the Extensions view and an install, Save As and
   Open Recent ([Parity with the web edition](#parity-with-the-web-edition)). Next: the SCM view, a debug launch
   (debugpy activates), and an install from the gallery (a download: it needs the user's go-ahead).
2. Memory ([What 60% would take](#what-60-would-take)): 44% less than VS Code measured (600 against 1069 MB, 2026-11-30).
   The window's malloc is broken down ([The window's malloc](#the-windows-malloc)): VS Code's CSS, held once.
   Next: the package's own Node with V8's freed pages dropped. Merged already:
   `lily/vscompiled-web-memory` (the window: 703 → 363 MB). Still to do: build a Node with pointer compression and bundle it
   (`build-node.sh --pointer-compression`, about 8 GB of free disk; Node 26.5's source is already downloaded, in
   `native/unbound-electron/target/node-ptrcomp/download/`).
3. Done for a page from the web going to another address of the web (`will-navigate`). Next: route the other pages'
   navigation and `window.open` through the main process (`will-navigate`, `setWindowOpenHandler`,
   `did-create-window`).
4. The buttons' x (open item 3): an x in the engine's `window_install_system_buttons`, then
   `trafficLightPosition` and `setWindowButtonPosition` honoured whole.
5. Startup time against VS Code's desktop and VsCompiled's web build.
6. Done: handlers answering with bytes, standard and secure schemes ([Custom schemes](#custom-schemes)); Fluxer shows
   its first screen. Next: its language list and flag glyph (LilyFrame's rendering).
7. Done: pages from the web (`loadURL('https://…')`, a window's or a view's), the main process their network: its
   session's cookies, `webRequest`, interception, redirects and Chromium's error codes ([Windows](#windows)). Done: a
   `WebContentsView`'s page drawn in its window at its view's bounds, its input routed to it; on macOS each view's
   page in a page host of its own for its webContents' whole life (kept through moves and navigations, not held up by
   a busy page), with its zoom, drag regions, pinch and sideways wheel ([Windows](#windows)). Done: a page's iframes
   as subframes (`did-frame-navigate` and the frame tree), another origin's iframe in a world of its own behind HTML's
   cross-origin `WindowProxy`. Next:
   - page hosts off macOS (a DXGI shared handle, a dma-buf), and drawing them with Metal (an engine export);
   - for the web, an HTTP cache, `SameSite`, streamed responses, and a frame of another site in a process of its own
     (site isolation);
   - a page's own `fetch()` and `XMLHttpRequest` of another origin through the session too, once the main process's
     answers stream and its requests carry a binary body (they go over the bridge's own network now: no Referer, no
     session cookies);
   - the files the host asked for remembered by frame and address (`electron.rs`'s `link.files` keeps one answer per
     address, a failure included, for every frame of the page), and a protocol-relative `url(//…)` of an http page
     read as http (the compiler's `image_address` makes it https).
8. Windows and Linux: the design is cross-platform (TCP loopback on Windows, desktop.rs's dialogs there, the
   system commands), but only macOS has been run, and the application menu has no menu bar there yet.
