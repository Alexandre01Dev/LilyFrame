# LilyAppNative — the app file, compiled by Froglet itself

`src/app.flet` is an app file (`use lily.app;`, then `app Demo { … }`) that sits among the project's sources: the
compiler lowers it with lily.app's own Froglet (`packages/lily.app/lowering.flet`, then `app/lower.flet`), and the
module holds what `lily gen` writes into `model.fletx` — the roles, the windows, their rules and how to open them.

The project allows it in so many words, and nothing else does:

```
extensions = ["package:lily.app"]
features {
    lily.app = [lowering-code]
}
```

The lowering runs in a virtual machine without capabilities (no file, network, clock, process or native code), within
an instruction and a memory budget; its answer is Froglet that the compiler parses and checks as any source. See the
amendment to Froglet's `FROGLET_PLUGIN_HANDOFFS/04-json-language-modding.md`.

```
frog install --allow-capability fs     (lily.app's generator writes files: the grant frog.lock keeps for it)
frog check src/app.flet
frog run src/main.flet --entry main     (what the app answers, without a page)
python3 tools/parity.py                 (the same program against `lily gen`'s model.fletx: the same lines)
```

What still comes from `lily gen`: plugins, texts (`locales/`), the theme and the view. This example has none of them,
so the lowered module is the whole app model; LilyAppDemo keeps the generator.
