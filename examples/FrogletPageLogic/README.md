# FrogletPageLogic

A LilyFrame page whose logic is Froglet, not JavaScript: a counter. Its state is a count and a clock. A click on
"Add one" counts, and "Reset" sets the count back to 0. A timer ticks every second. Every fifth count sends a message
to the host. The contract is in [docs/froglet-page-logic.md](../../docs/froglet-page-logic.md).

| Folder | What it is |
| --- | --- |
| `site/` | The page (`index.html`, which names `logic.flet` with `<script type="application/froglet">`) and its logic (`logic.flet`) |
| `js-twin/` | The same page with the same logic in JavaScript, run by the JS bridge: the twin the Froglet page is measured against |

## Build the logic

Froglet's compiler (`frog`, from the C# repository's `Tools/FrogCli`) builds the logic to a native library. It goes
where the host looks for it: `<site>/.lily/froglet/<name>.dll` (`.dylib`, `.so`). A C compiler must be on PATH
(gcc, clang or cl).

```bash
frog build --lib examples/FrogletPageLogic/site/logic.flet -o examples/FrogletPageLogic/site/.lily/froglet --cc gcc
```

`site/.lily/` is ignored by git, because it holds a build.

## Run it

The library is native code, so FrogLight runs it only when the user grants `froglet-native`. Without the grant, the
page shows its HTML with no logic and says why on stderr. `froglight` is [FrogLight 0.0.1](https://lilyframe.dev/froglight/), on your PATH.

```bash
froglight --site examples/FrogletPageLogic/site --grant froglet-native
# hidden, with clicks on "Add one" (six) and a capture:
froglight --site examples/FrogletPageLogic/site --hidden --grant froglet-native \
  --click "88,154;88,154;88,154;88,154;88,154;88,154" --capture clicked.bmp
# the JS twin, for comparison (FROG_JSBRIDGE names lilyframe_jsbridge.dll):
froglight --site examples/FrogletPageLogic/js-twin --hidden --click "88,154;88,154;88,154;88,154;88,154;88,154" --capture js.bmp
```

`--exit-after <s>` ends a run and prints the number of calls into the logic and what they cost.

## Build it for a browser

The same page and logic build to plain HTML, CSS and JavaScript (`frog build --target web`, the C# repository's
`Docs/froglet/web.md`). Any static server can then serve the folder:

```bash
frog build --target web examples/FrogletPageLogic/site -o site-web
```

`site-web/` holds `index.html`, `logic.js` (the logic) and `froglet-page.js` (the page runtime). In both builds the page's
root says where it runs, for its CSS: `data-platform` is `web` in a browser and the operating system in FrogLight
(`windows`, `macos`, `linux`). `data-form-factor` is `mobile`, `tablet` or `desktop` in a browser, and `desktop` in
FrogLight. The section "The same
logic in a browser" of [docs/froglet-page-logic.md](../../docs/froglet-page-logic.md) has the details.

## Tests

`native/lilyframe-host/tests/froglet_logic.rs` drives the page through the host's scripts and times one click in
each twin. Set `FROG_CLI=<frog.exe>` (the test builds the library) or `LFH_FROGLET_LIB=<logic.dll>`, and
`LFH_JSBRIDGE=<lilyframe_jsbridge.dll>` to time the JS twin as well:

```bash
cd native/lilyframe-host
FROG_CLI=... LFH_JSBRIDGE=... cargo test --release --test froglet_logic -- --nocapture --test-threads=1
```

`native/lilyframe-host/tests/froglet_web.rs` checks that the native and web builds return the same effects, and that
the browser's page runtime takes and refuses the same effect batches as the host. It needs `FROG_CLI` and Node:

```bash
cd native/lilyframe-host
FROG_CLI=... cargo test --test froglet_web -- --nocapture --test-threads=1
```
