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
- `frog add` writes the `dependency unbound_electron ^0.1.0` line and `frog.lock`, and unpacks the package into
  `.frog/packages/unbound_electron/`.
- Commit `froglet.fletproj` and `frog.lock`. On another machine, `frog install` recreates `.frog/`.

Then start the app the way `electron .` starts it:

```bash
node .frog/packages/unbound_electron/cli/unbound-electron.js .
```

You can also add a script to the app's `package.json` and run it with `npm run start:unbound`:

```json
"scripts": {
  "start": "electron .",
  "start:unbound": "node .frog/packages/unbound_electron/cli/unbound-electron.js ."
}
```

The arguments are Electron's: `unbound-electron <app folder | main script> [arguments…]`. The app's `package.json` names
its main script (`main`, else `index.js`).

## What it needs

- Node 22.15 or later.
- A build of this package for the platform it runs on. The package carries FrogLight, the engine and the JS bridge in
  `native/<platform>/` (`native/osx-arm64/`), and `froglet.fletproj` lists them. `frog install` warns when the package
  has no build for this machine.

## Environment

- `UNBOUND_ELECTRON_FROGLIGHT`, `FROG_ENGINE` and `FROG_JSBRIDGE` replace the package's own FrogLight, engine and bridge.
- `UNBOUND_ELECTRON_FROGLIGHT_ARGS` adds FrogLight arguments for every window (`--hidden`, `--stats`).
- `UNBOUND_ELECTRON_QUIET=1` keeps only the windows' errors in the output.

`docs/electron-compat.md` in the LillyFrame repository lists every variable, what Electron's API covers today, and what
differs from Electron.

## Making the package

In a LillyFrame checkout, once FrogLight, the engine and the JS bridge are built:

```bash
node native/unbound-electron/tools/make-package.cjs     # → native/unbound-electron/target/unbound_electron
cd native/unbound-electron/target/unbound_electron
frog publish                                          # or: frog publish --registry <url | folder>
```

The script copies this machine's builds. `--add <platform>=<folder>` adds another platform's FrogLight, engine and
bridge, built on that platform. On macOS, it also copies the libraries they link outside the system (Homebrew's libpng,
for example) and points them at `@loader_path`, so the package works on a Mac without them.
