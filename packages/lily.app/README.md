# lily.app

Describe the workspace, overlays, permissions, themes and translations in an app declaration.
In a project that depends on `lily.app`, validate the declaration before generating the typed Froglet files. Its command
runs from a file of the project, `tools/lily.flet`:

```froglet
include std.cli as cli;
import lily.app.{main};

main(cli.args());
```

```sh
frog run tools/lily.flet -- check app.flet
frog run tools/lily.flet -- gen app.flet
```

See the [setup guide](docs/setup.md) and [role check example](docs/index.md).

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
