# LilyFrame in Godot

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, bound to a game's own objects: an addon with one
node, `LilyFrameView`, a Control that shows a page over a 2D or a 3D scene. For Godot 4's .NET edition; run in Godot 4.8 on a Mac.

Put a `LilyFrameView` named `Hud` in a scene, give it a size and a *File* (`res://hud/hud.fletx`), and to its parent:

```csharp
using Godot;
using LilyFrame;
using LilyFrame.Embed;

public partial class Main : Node
{
    public override void _Ready()
    {
        Page hud = GetNode<LilyFrameView>("Hud").Page!;
        hud.Define("price", (string item) => item == "Sword" ? 250 : 12); // Its `extern "app" fun price(item: String): Int`.
        hud.Define("use", (string item) => GD.Print($"{item} is used"));
        hud.OnChange<int>("health", health => GD.Print($"health is {health}")); // When the page changes it.
        hud.Set("health", 73);                                            // The `store` of the page.
        hud.Set("items", new[] { new { name = "Potion", count = 5, rank = "common" } });
        hud.SetStyle("color.accent", "#2f9e44");                          // A token of its MOSS styles.
        GD.Print(hud.Call<int>("heal", 10));                              // Its `export fun heal`: 83.
    }
}
```

The same from GDScript, with the node's own methods and signals:

```gdscript
extends Node

@onready var hud = $Hud

func _ready() -> void:
	hud.Define("price", func(item): return 250 if item == "Sword" else 12)
	hud.Define("use", func(item): print(item, " is used"))
	hud.ValueChanged.connect(func(name, value): print(name, " is ", value))
	hud.SetValue("health", 73)
	hud.SetValue("items", [{"name": "Potion", "count": 5, "rank": "common"}])
	hud.SetStyle("color.accent", "#2f9e44")
	print(hud.CallFunction("heal", [10]))
```

The page is [`../examples/hud.fletx`](../examples/hud.fletx) with its styles, [`hud.moss`](../examples/hud.moss): 54 lines and 78.
A wrong name or a wrong type is an error at the call: `the page has no value helth: health?`. The example
[`hud`](hud/World.cs) is the whole of it: a 2D scene, and a player with a health and a bag ([`Player.cs`](hud/Player.cs)), which knows
nothing of pages. [`hud.gd`](hud/hud.gd) is the same in GDScript. C#'s lists, dictionaries, enums and records are the page's lists,
records and enums ([`../csharp`](../csharp/README.md) says how); so are GDScript's arrays and dictionaries.

**Froglet without a page**, for rules, tools and mods: `LilyFrameFiles.OpenScript("res://rules/rules.flet")`, then `Define`, `Set`, `Get`
and `Call` as above. Its `Update()` in `_Process` lets it be loaded again when it is saved. See [`rules`](rules/Rules.cs).

**Edit and see**: in a game run by the editor, a page is loaded again when one of its files is saved, with the values it had. A mistake
is told in the Debugger's errors with its file, line and column, and the page on the screen stays. *Watch* turns it off. Froglet's
compiler, `frog`, does it: it is taken from `$LILYFRAME_FROG`, else from the `PATH`. An editor started from the Finder may not have the
terminal's `PATH`: name `frog` in the project's setting `lilyframe/frog`, for one machine alone in a file `override.cfg` beside
`project.godot`:

    [lilyframe]
    frog="/path/to/frog"

Beside a page, `frog` writes an `.html` file and a folder `.lily`: leave them out of version control.

**An HTML page** opens the same way and is bound the same way. Its scripts have `lilyframe.values`, `lilyframe.provide({ heal })` and
`await lilyframe.app.price("Sword")`; without a script, `data-value="health"` shows a value and `data-call="use"` calls a function. See
[`menu`](menu/Menu.cs), over [`menu.html`](../examples/menu.html). For a page that is not the game's own, `Post` and the signal
`Message` carry JSON both ways ([`Main.cs`](Main.cs)).

## The node

- **From C#**, `Page` is the page itself, with C#'s values. It is there once the node is in the tree: in the `_Ready` of a parent, it is.
- **From GDScript**: `SetValue`, `GetValue`, `CallFunction` (waits for the answer), `Send` (does not), `Define`, `Undefine`, `SetStyle`,
  `Post`, `Open(file)`. The signals are `ValueChanged(name, value)`, `Loaded`, `Failed(why)`, `Message(json)`, `OpenRequested(address)`
  and `Called(function, arguments, ask)`. An error is told in the Debugger, with the line of the GDScript, and the call gives null.
- **A function that answers later**, or that `await`s: do not define it. The page's call is then the signal `Called`; give its answer
  with `Answer(ask, value)` or `AnswerError(ask, why)`. A page in Froglet cannot wait for a function with a result: define that one.
- **Which thread**: the page runs on the main thread, in `_Process`, and so do the functions given to it: they may use the whole scene.
  *Threaded* gives the page a thread of the library's, so that a slow page never slows a frame. **The functions given to it run on that
  thread**, where the scene cannot be used. The signals still come on the main thread.
- **Input**: the mouse, the wheel, a trackpad, the keys, the text, the input method and the clipboard. With *Transparent*, the page takes
  the mouse where it is painted; elsewhere it is for what is behind. Turn *Keyboard* off for a hud: the keys stay the game's.
- **Pixels**: as many as the window shows, or *Page Scale*. The node's material blends colours premultiplied by alpha. To fade the page,
  give `Modulate` the same value in its four channels.
- A node that is hidden or out of the tree keeps its page. The page ends with the node.

## Install

`bash bindings/run.sh godot hud` does what follows and starts the example.

    bash bindings/build.sh        # the native libraries, for the system it runs on
    bash bindings/godot/pack.sh   # bindings/out/godot, a whole project: the examples

    godot --path bindings/out/godot                              # after `dotnet build bindings/out/godot`: the hud
    godot --path bindings/out/godot res://hud/hud_gdscript.tscn  # the same from GDScript; also res://menu/menu.tscn,
                                                                 # res://rules/rules.tscn, res://main.tscn (a plain page)

For a project of one's own, copy its `addons/lilyframe`, and add to the project's `.csproj`, for the libraries to be in what Godot
exports:

```xml
<Import Project="addons/lilyframe/LilyFrame.props" />
```

For another system, put its libraries in `addons/lilyframe/bin/windows`, `macos` or `linuxbsd`. The library is looked for in
`$LILYFRAME_EMBED`, else in that folder (editor) or beside the game's assemblies (exported). An application that keeps it elsewhere calls
`LilyFrame.Embed.Library.Open(path)` before its first page.

## What an exported game ships

No compiler, and no `fletvm_dom`, which runs a Froglet page while it is written. It holds:

- `lilyframe_embed`, the page, and `lilyframe_jsbridge`, its JavaScript, which `LilyFrame.props` puts beside the assemblies;
- the pages. An exported game has no `res://` on the disk, and the library reads a page from the disk alone: `res://hud/hud.fletx` is
  looked for beside the game's executable, in `hud/`, or on macOS in the application's `Contents/Resources/hud`. Put there what
  `frog embed --release` makes, or an HTML page as it is:

      frog embed --release hud -o "<the game's folder>/hud"

## Check

    bash bindings/godot/check.sh    # exit code 0 or 1, no window; $GODOT names the engine

builds the project, then runs the examples and the node, and saves their pictures in the project's `user://check`. Without a `frog`,
Froglet's pages are "not checked".

## What was run

On 2026-12-23 and 24, on a Mac (Apple silicon, macOS 27), in Godot 4.8, the official .NET edition, with .NET 10, the library's release build
and Froglet's compiler written in Froglet:

- `check.sh`, headless, exit code 0: 89 checks with a `frog`, 64 without one. The hud from C# and from GDScript, the menu, the rules, a
  page saved with and without a mistake, values, functions, signals and styles, the mouse, a trackpad, keys and their text, the node
  taken out of the tree and put back, its end; on the main thread and on the library's. The pictures of the pages were looked at.
- The two listings above, as they are written, and each scene of the project.
- An input method's text, given to the node's own functions by hand.
- In a window, `hud`, `hud_gdscript` and `menu`, a few seconds each, the pictures taken by Godot's own `--write-movie`: the page is over
  the 2D scene, blends with it, and its health falls as the player burns. A Froglet page that is not built yet was there
  0.8 to 2.5 s after the scene (three runs, a loaded Mac), the frames going on meanwhile; a built one, 0.4 to 1.3 s, in one long frame.

**Not run**: a hand on the mouse and the keyboard in that window, so the system's cursor, its clipboard and a real input method were not
seen. Copy and paste ran against a stand-in for Godot only, in an earlier form of the node. Not run either: a game that Godot exported, a
page built with `--release`, Windows, Linux, Godot before 4.8.

## To look at first

- `InputEventPanGesture.Delta`: points multiplied by 0.03 on macOS, positive towards the end of the page.
- `NotificationOsImeUpdate`; that an input method's final text comes as key events without a physical key; the place
  `Window.SetImePosition` counts from.
- That an exported game's assembly knows its own folder, where `LilyFrame.props` puts the libraries, and that signing and
  notarising on macOS take them.

## Limits

- The .NET edition alone. A GDExtension, for the other one, was left out.
- The code is C# 12, for .NET 8 and later, and was compiled for .NET 10 alone, with Godot 4.8. `Godot.NET.Sdk` in the example's
  `.csproj` is to be the version of the engine.
- On the main thread, a page of the game's own needs 1 MiB of stack: a page that is refused, with an error that says so, needs
  *Threaded*.
- Not for 2D in HDR, where Godot would take the page's colours for linear ones.
- Each picture is copied whole to the texture.
- "zoom-in", "copy" and the like, which Godot has no cursor for, are the arrow.
