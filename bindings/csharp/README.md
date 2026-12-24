# LilyFrame in C#

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, in a C# program: as pixels in memory, or
in a texture of its engine. Two source files, no package, no window or toolkit assumed.

```csharp
using LilyFrame.Embed;

using Page hud = Page.Open("ui/hud.fletx", new ViewOptions { Width = 300, Height = 260, Scale = 2 });
hud.Define("price", (string item) => prices[item]);     // its `extern "app" fun price(item: String): Int`
hud.Define("use", bag.Use);
hud.OnChange<int>("health", Console.WriteLine);         // when the page changes it
hud.Set("health", 73);                                  // the `store` of the page
hud.Set("items", bag.Items);                            // records, classes, or new { name = "Sword", count = 1 }
int now = hud.Call<int>("heal", 10);                    // its `export fun heal(amount: Int): Int`
hud.SetStyle("color.accent", "#2f9e44");                // a MOSS token

byte[] pixels = [];                                     // BGRA, premultiplied by alpha, the top row first
Frame picture = default;                                // which picture `pixels` holds
while (running)
{
    hud.Update(out _);                                  // its turn: your functions are called from here
    if (hud.CopyPixels(ref pixels, ref picture))
    {
        for (int i = 0; i < picture.DirtyCount; i++)
        {
            texture.Write(pixels, picture.Stride, picture.Dirty(i));    // what changed since the last one
        }
    }
}
```

The `.moss` styles come with the page; `"menu.html"` and a folder open too. A wrong name or type is an `EmbedException` at the
call: `the page has no value helth: health?`. The same page is [`../examples/hud.fletx`](../examples/hud.fletx) and
[`hud.moss`](../examples/hud.moss), 54 lines and 78.

**Froglet without a page**, for rules, tools and mods: `Script.Open("mods/rules.flet")`, then `Define`, `Set`, `Get` and `Call` as
above ([`Example/Rules.cs`](Example/Rules.cs)).

**Edit and see**: `new ViewOptions { Watch = true }` loads the page again when one of its files is saved, with its values and the
styles you gave it. A mistake is told on the error stream (Unity: its console; `ViewOptions.Report`: where you say), with its
file, line and column, and the page stays. Froglet's compiler `frog` builds Froglet's pages: from the `PATH`, `$LILYFRAME_FROG`
or `Library.Open(frog: ...)`.

**An HTML page** is bound the same way ([`Example/Menu.cs`](Example/Menu.cs)): `lilyframe.values`, `lilyframe.provide({ heal })`
and `await lilyframe.app.price("Sword")` in its scripts, or `data-value="health"` and `data-call="use"` without a script.

**What a shipped program holds**: the folder that `frog embed --release ui` makes, or the HTML page's own; `lilyframe_embed`; and
`lilyframe_jsbridge` beside it when a page has JavaScript. No compiler.

## Values and functions

- A record of the page's is a record, a class or an anonymous type: its public fields, and the properties that can be set or
  that its constructor takes. The first letter is small in the page: `Count` is `count`, `Rank.Epic` is `epic`. A dictionary's
  names stay as they are. `Get<object>` gives lists and dictionaries, `Get<Json>` a value to look into.
- A whole number keeps all its digits, up to 2^63, in `Set`, `Get` and Froglet's `Int`. JavaScript holds a number as a
  `double`: in an HTML page's script a whole one is exact up to 2^53.
- `Define` takes a lambda whose parameters have types, or a method. What it throws is an error in the page. A `Task` answers
  later, where the page can wait: in JavaScript, not for a Froglet function with a result. `Define(name, null)` takes it back.
- A function runs inside the page's turn: on the thread that calls `Update`, or, with `Threaded`, on the library's. There it
  may `Set` and `Send`, but not `Call`, which would wait for the page that waits for it.
- `Call` waits 10 s at most. `CallAsync` does not hold the thread: its answer comes with the page's next turns.
- A `Threaded` page may be given values and called from any thread. What it changes is told to `OnChange` on the thread that
  calls `Poll`.
- Without reflection: `SetJson`, `GetJson`, `CallJson`, `DefineJson` and `ValueChanged`, with `Json` to read and `JsonWriter`
  to write.

## Input, pixels, and a page without bindings

- **Input**: `PointerMove`, `PointerDown`, `Wheel`, `KeyDown`, `Text`, `Compose`... in CSS pixels. `Keys.FromName("KeyA")`
  numbers a key by its place.
- **A picture in memory of a fixed size** (a locked bitmap, a texture's memory): the `CopyPixels` that takes an address.
  Without a copy: `Acquire` (memory, IOSurface, Metal texture) and `Fill` (OpenGL, Metal, D3D11).
- **An application with an event loop** gives `ViewOptions.Wake`, which only posts to that loop; there it calls `Update`, and
  again after the time `Update` tells. **A page that must not slow the application**: `Threaded = true`, and `Poll` in place of
  `Update`.
- **`View`** is what a `Page` is without the bindings: `LoadFolder`, `LoadFile`, `LoadHtml`, `Post`, and `Poll` for the events
  ([`Example/Plain.cs`](Example/Plain.cs)). A toolkit's control makes a `Page`, and shows it as any view.
- **Dispose a view** on the thread that updates it. Forgotten, a threaded one ends by its finalizer; the other cannot.

## Run

From the repository's root, after `bash bindings/build.sh`:

```bash
dotnet run --project bindings/csharp/Example hud     # a health bar and a bag, Froglet: writes hud.png
dotnet run --project bindings/csharp/Example rules   # the rules of a fight, Froglet, without a page
dotnet run --project bindings/csharp/Example menu    # a settings menu, HTML: writes menu.png
dotnet run --project bindings/csharp/Example plain   # a page only shown, used and heard: writes plain.png
bash bindings/csharp/check.sh                        # exit code 0 or 1, no window
```

The first two need Froglet's compiler, as above; without it the check says so and leaves Froglet out.

In a program, reference `LilyFrame.Embed.csproj` (netstandard2.0 and net10.0), or copy `LilyFrameEmbed.cs` and `LilyFrameBound.cs`
into it, as for Unity: they are C# 9 without unsafe code. The native library is looked for in the path given to `Library.Open`,
`$LILYFRAME_EMBED`, beside the assembly, beside the program, `bindings/lib` when the program is in `bindings`, then where the
runtime looks by itself: for a program of one's own, copy the libraries of `bindings/lib` beside it.

**Unity.** C# 9 does not see the types of a method: write `hud.Define<string>("use", bag.Use)`. IL2CPP removes the members that
no code names: put `[Preserve]` on the classes given to `Set`, `Get` and `Call`, on their constructor and their properties, or
use the JSON members. Dispose every view before Unity reloads its scripts, or the library calls functions that are gone.

`check.sh` restores offline: it needs `netstandard.library` 2.0.3 in `~/.nuget/packages` (one `dotnet restore` of
`LilyFrame.Embed.csproj` with a network puts it there).

## What was run

On 2026-12-24, on a Mac (Apple silicon, macOS 27) with .NET 10, the library's release build and Froglet's compiler written in
Froglet: `check.sh`, 389 checks for each of the two assemblies, none failed, and the four examples, whose pictures were looked
at. The first listing above was compiled and run as it is written. A number set and its picture copied at each frame allocate
0 bytes.

Not run: Windows, Linux; Unity (the two files were compiled as Unity does, in C# 9, against stand-ins for its two types),
IL2CPP, NativeAOT, 32-bit systems; `Fill` with D3D11; a page built with `--release`.

## Limits

- An error thrown by a script that is not built ahead does not say its file and line yet; a mistake found by the build does.
- A net8.0 or net9.0 project that references `LilyFrame.Embed.csproj` gets the netstandard2.0 assembly. That one opens the
  library by its path, then needs the system to find it again by its name: macOS does (run); Windows and Linux should (not run).
  A copy of the two files in the project has no such limit.
- A page of the application's own needs 1 MiB of free stack, another with its scripts 2 MiB. Where the application's thread has
  less, as the main thread of many Windows programs, `Update` says `Unsupported`: use `Threaded`.
- A `Call` of a `Threaded` page goes through another thread: 0.40 ms each in a row, against 0.15 ms on this one (a Froglet page in
  development, 2026-12-24). A `Set` or a `Send` does not wait.
- `Set` of a list or a record, `Get`, `Call` and `Define` use reflection and leave garbage; `Set` of a number, a text or true and
  false does not. NativeAOT warns of the first ones at compile time.
