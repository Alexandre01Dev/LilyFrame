# unbound_electron

unbound-electron as a Frog package: an Electron app runs on LilyFrame with nothing changed in it. unbound-electron is
the layer of Unbound, LilyFrame's layers for apps built for other shells, that runs Electron apps. It is not Electron,
a trademark of the OpenJS Foundation.

- The app's main process runs in Node.
- Its `require('electron')` (or `import … from 'electron'`) gets LilyFrame's `electron` module, even when the app also
  has Electron's own npm package installed.
- Each `BrowserWindow` is a FrogLight window.

It is installed with `frog add unbound_electron`, the way the JS bridge is installed with `frog add lilyframe_jsbridge`.

## In an Electron app

The package goes into the app's own folder, beside its `package.json`:

```bash
cd my-electron-app
printf '# The Frog packages of this Electron app.\n' > froglet.fletproj
frog add unbound_electron
printf '.frog/\n' >> .gitignore
```

- `frog add` needs a `froglet.fletproj`; a comment line is enough. `frog init` would also add a Froglet program
  (`main.flet`, a README), which an Electron app does not need.
- `frog add` writes the `dependency unbound_electron ^0.0.1` line and `frog.lock`, and unpacks the package into
  `.frog/packages/unbound_electron/`.
- Commit `froglet.fletproj` and `frog.lock`. On another machine, `frog install` recreates `.frog/`.

Then start the app the way `electron .` starts it:

```bash
sh .frog/packages/unbound_electron/cli/unbound-electron .
```

On Windows: `.frog\packages\unbound_electron\cli\unbound-electron.cmd .` The launcher is run through `sh` because
a Frog package keeps no file modes, so it is not executable once unpacked.

You can also add a script to the app's `package.json` and run it with `npm run start:unbound`:

```json
"scripts": {
  "start": "electron .",
  "start:unbound": "sh .frog/packages/unbound_electron/cli/unbound-electron ."
}
```

The arguments are Electron's: `unbound-electron <app folder | main script> [arguments…]`. The app's `package.json` names
its main script (`main`, else `index.js`).

## What it needs

- **No installed Node.** The launcher runs the app's main process in the machine's Node when it is 22.15 or later
  (23.0 to 23.4 do not qualify: they lack `module.registerHooks`). Otherwise it uses the package's own Node,
  `native/<platform>/node`.
- **macOS 26 or later, for the package's own Node.** That Node is Homebrew's build, which needs macOS 26. On an older
  macOS, install Node 22.15 or later.
- **A build of this package for the platform it runs on.** The package carries FrogLight, the engine, the JS bridge
  and a Node in `native/<platform>/` (for example `native/osx-arm64/`), and `froglet.fletproj` lists them.
  `frog install` warns when the package has no build for this machine.

## Environment

- `UNBOUND_ELECTRON_NODE` picks the Node outright: the path of a Node 22.15 or later, or `bundled` for the package's
  own. `UNBOUND_ELECTRON_TRACE_NODE=1` prints which Node was chosen, on stderr.
- `UNBOUND_ELECTRON_FROGLIGHT`, `FROG_ENGINE` and `FROG_JSBRIDGE` replace the package's own FrogLight, engine and bridge.
- `UNBOUND_ELECTRON_FROGLIGHT_ARGS` adds FrogLight arguments for every window (`--hidden`, `--stats`).
- `UNBOUND_ELECTRON_QUIET=1` keeps only the windows' errors in the output.

`docs/electron-compat.md` in the LilyFrame repository lists every variable, what Electron's API covers today, and what
differs from Electron.

## Making the package

In a LilyFrame checkout, once FrogLight, the engine and the JS bridge are built:

```bash
node native/unbound-electron/tools/make-package.cjs     # → native/unbound-electron/target/unbound_electron
cd native/unbound-electron/target/unbound_electron
frog publish                                          # or: frog publish --registry <url | folder>
```

The script copies this machine's builds, and the Node it runs on.
- `--node <file>` names another Node, `--no-node` leaves Node out, and `--build-node <Node's source>` builds a smaller
  one (`tools/build-node.sh`).
- `--add <platform>=<folder>` adds another platform's files, built on that platform.
- On macOS, the script also copies the libraries the natives link outside the system (Homebrew's libpng, libnode and
  its libraries) and points them at `@loader_path`, so the package works on a Mac without Homebrew.
- It replaces ICU's data with an English-only copy (`--icu en`, the default; `lean` keeps every locale, `full` keeps
  the data as it came).
- It strips every Mach-O file of its debug symbols (`--no-strip` keeps them).

## License

For the LilyFrame runtime, choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The assembled package includes `LICENSE` and the full terms in `LICENSES/`. Review `LICENSES/EXCLUSIONS.md`
and the notices for bundled dependencies before redistributing the runtime.
