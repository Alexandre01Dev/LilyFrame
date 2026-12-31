# LilyFrame documentation

The map of the repository, with its build and test commands, is in [repository.md](repository.md). This page lists the documents by subject.

**For whoever updates an application:** [release-notes.md](release-notes.md), what changes its behaviour and what is not there yet.

## The Rust core (`native/lilyframe-ui`)

- [rust-ui-retained-abi.md](rust-ui-retained-abi.md): the retained document's C ABI, the C# binding, measured costs.
- Layout:
  - [flexbox](rust-ui-flex.md), [grid](rust-ui-grid.md), [tables](rust-ui-tables.md), [floats](rust-ui-floats.md);
  - [inline formatting](rust-ui-inline.md), [writing modes](rust-ui-writing-modes.md), [text measurement](rust-ui-text.md).
- Painting and interaction: [the display list](rust-ui-paint.md), [input](rust-ui-input.md),
  [focus and keyboard](rust-ui-focus.md), [the accessibility tree](rust-ui-accessibility.md).
- Measured against others:
  - [layout conformance against Chromium](rust-ui-layout-conformance.md);
  - [layout speed against Taffy](rust-ui-layout-speed.md);
  - [fidelity against Edge](fidelity.md);
  - [the CSS control page](css-control.md): every property and value against Edge, what each costs in time and memory.
  - [what we take of CSS](css-support.md), beside Chrome, Safari and Firefox: every entry of MDN's table.
  - [a build against another, and against Edge, on Windows](bench.md): opening, animations, scripts, memory, pictures.

## Hosts and applications

- [froglight.md](froglight.md): FrogLight, a page in a FrogEngine window. It also describes the bundle format, the
  scripts and the web view.
- [embedding.md](embedding.md): a page in any application (`lilyframe-embed`): languages, toolkits, engines, what was run.
- [inspector.md](inspector.md): the inspector, one protocol for three hosts.
- [cronet.md](cronet.md): Chromium's network stack as a package.
- [node-isolate.md](node-isolate.md): Node programs on a bridge isolate.
- [electron-compat.md](electron-compat.md) and [its inventory](electron-compat-inventory.md): unbound-electron.
- [vscompiled-web-memory.md](vscompiled-web-memory.md): VsCompiled web's memory on FrogLight.
- [app-size-vs-electron.md](app-size-vs-electron.md): a minimal app on FrogLight and on Electron: size, memory, start.
- [mobile.md](mobile.md): pages on phones and tablets.
- Unbound Browser on macOS: [what was measured, and how](browser-benchmarks.md) (memory, first picture, scrolling, against
  Brave, Chromium and WebKit) and [what is tested](browser-tests.md) (the suites, WPT, fidelity to Chromium, safety).
- [scalpel-cli.md](scalpel-cli.md): Scalpel's command line.
- [scalpel-reports.md](scalpel-reports.md): Scalpel reading what a process left behind (reports, traces, logs).

## The C# side

- [moss.md](moss.md): the MOSS style language.
- [moss-native.md](moss-native.md): one MOSS source for the web and for native.
- [web-emitter.md](web-emitter.md): the static HTML emitter.
- [css-assets.md](css-assets.md): ordered stylesheet planning.
- [markup-import-spike.md](markup-import-spike.md): the XML-compatible markup importer.
- [froglet-page-logic.md](froglet-page-logic.md): a page's logic in Froglet.

## Historical

These documents record earlier designs and first experiments. Code still cites some of them, so they stay here. Read
them as history, not as the current state:
- [spec.md](spec.md) and [studio-spec.md](studio-spec.md): the original specifications. The C# model cites their
  section numbers.
- [rust-ui-spike.md](rust-ui-spike.md): the first Rust layout spike. `lilyframe_ui.h` and the scripts cite its path
  policy.
- [rust-ui-retained-spike.md](rust-ui-retained-spike.md): the first retained model.
- [rust-ui-reuse.md](rust-ui-reuse.md): the reusable scratch experiment.
