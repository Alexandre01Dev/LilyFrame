# App identity: FrogLight's name, id and icon

A small installed-web-app page. Its `manifest.json` gives FrogLight the application's name and eight icon sizes, and
its script counts seconds in `document.title`, which an app window's title follows. What FrogLight does with them on
each platform is in [docs/froglight.md](../../docs/froglight.md#the-apps-name-id-and-icon).

## Run

Build FrogLight once (`cd native/froglight && cargo build --release`), then, from the repository's root:

```bash
native/froglight/target/release/froglight --site examples/AppIdentity --app --size 720x420
```

FrogLight prints what the platform took:

```text
froglight: app Lily Identity (dev.froglight.lily-identity); name taken; icon 8 image(s), the application's (the Dock)
```

On macOS:
- the menu bar reads "Lily Identity", with "About / Hide / Quit Lily Identity";
- the Dock shows the lily;
- the title bar reads "Lily Identity — 12 s", one more second each second.

The command-line options win over the manifest:

```bash
native/froglight/target/release/froglight --site examples/AppIdentity --app \
  --app-name "Lily Sample" --app-id dev.lily.Sample --icon my-icon-32.png --icon my-icon-256.png
```

The page's script needs the JS bridge (`frog add lilyframe_jsbridge`, or `FROG_JSBRIDGE`). Without it the title
stays "Lily Identity". The name and the icon need an engine with `engine_set_app_identity` and
`window_set_icon_rgba`; an older engine opens the window as before.

## The icon

`make-icons.py` draws the lily at every size in its `SIZES` list into `icons/`. It is pure Python, with zlib for the
PNGs and no other dependency, so it can redraw a size that is missing:

```bash
python3 examples/AppIdentity/make-icons.py
```
