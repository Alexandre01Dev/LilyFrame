# Unbound for Electron apps

The adapter runs the app's main process in Node.js. Its `electron` module opens each
`BrowserWindow` in [FrogLight](../froglight/README.md).

Start with the [compatibility guide](../../docs/electron-compat.md) for Node.js versions,
the native libraries and supported APIs. Once those are in place, run the sample from the LilyFrame root.

```sh
node native/unbound-electron/bin/unbound-electron.js native/unbound-electron/examples/hello
```

- [Frog package instructions](package/README.md) cover installing the runtime in an app.
- [Scalpel](../../docs/scalpel-cli.md) inspects process memory and produces [reports](../../docs/scalpel-reports.md).

## License

LilyFrame offers [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt), [Community](../../LICENSES/Community.md) for eligible proprietary applications, or [Enterprise](../../LICENSES/Enterprise.md) by written agreement. Check the [exclusions](../../LICENSES/EXCLUSIONS.md) before redistributing a build.

These choices cover Scalpel too. The [Public Suffix List](lib/electron/public-suffix/README.md) keeps its own terms.
