# Unbound

Unbound identifies the web engine an application uses and selects a compatible LilyFrame adapter.
To check the Scalpel preview without launching it, run this from the LilyFrame root with Node.js 22.15 or later.

```sh
node native/unbound/bin/unbound.js native/unbound-electron/tools/scalpel-window/site-preview --detect-only
```

This example should report `electron` and select `unbound-electron`. To check your own app, replace the preview path with its packaged folder or executable.

The [Unbound guide](../../docs/unbound.md) explains the result, exit codes and available adapters.
For an Electron app, see the [Electron adapter](../unbound-electron/README.md) and its [Scalpel tools](../../docs/scalpel-cli.md).

## License

LilyFrame offers [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt), [Community](../../LICENSES/Community.md) for eligible proprietary applications, or [Enterprise](../../LICENSES/Enterprise.md) by written agreement. Check the [exclusions](../../LICENSES/EXCLUSIONS.md) before redistributing a build.

See [Unbound licensing](../../LICENSES/Unbound.md) for applications and content opened with Unbound.
