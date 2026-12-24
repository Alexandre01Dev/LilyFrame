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
hud.Set("items", bag.Items);                            // records, classes, or new { name = "Sword", count = 1, rank = "epic" }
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

**A page of the web** opens with the same call ([`Example/Site.cs`](Example/Site.cs)):

```csharp
using Page site = Page.Open("https://example.com", new ViewOptions { Width = 900, Height = 600 });
Console.WriteLine(site.Address);                        // whose page is in the picture: show it, at each EventKind.Address
bool back = site.CanGoBack && site.Go(Step.Back);       // the user's buttons: Back, Forward, Reload, Stop
site.Show("ui/menu.html");                              // a page of the application's own in its place: no address
```

**A site is bound** once it is named ([`Example/Bound.cs`](Example/Bound.cs)); any other has nothing of the application's:

```csharp
using var shop = new Page(new ViewOptions { Width = 900, Height = 600 });
shop.Allow("https://shop.example.com", functions: ["buy"], values: ["gold"]);    // first: its scripts look for it as they start
shop.Define("buy", (string item) => purse.Buy(item));   // its `await lilyframe.app.buy("Potion")`
shop.Show("https://shop.example.com");
shop.Set("gold", purse.Gold);                           // its `lilyframe.watch("gold", show)`; Show forgets those set before
int changed = shop.Call<int>("discount", 25);           // what it gives with `lilyframe.provide({ discount })`
string title = shop.Run<string>("document.title", "https://shop.example.com");   // JavaScript, in a page of that site only
shop.Disallow("https://shop.example.com");              // all is taken back
```

`OnChange` and `Post` work as for an own page. Any script the site loads speaks for it: give it small functions, and check what
they are given. A value it writes is as true as it wants: keep what counts, prices and purse, in the program. (What it writes
that is no `int` is not told to an `OnChange<int>`.) When your function throws, the site hears `buy failed` and the program the
reason, as an `EventKind.Console` of value 2. What you say goes to the page whose `Address` you polled last: do what an event
asks for before you take the next one.

A page of the web has a process of its own. It is shown on macOS with Apple silicon only, by the folder `web` beside
`lilyframe_embed`, or the one that `Library.Open(pageHost: ...)` names. Elsewhere `Library.Machine.Web` is false, and the call
throws an `EmbedException` of `Status.Unsupported` that says what is missing. What a site may do:
[`../../docs/embedding.md`](../../docs/embedding.md).

**What a shipped program holds**: the folder that `frog embed --release ui` makes, or the HTML page's own; `lilyframe_embed`; and
`lilyframe_jsbridge` beside it when a page has JavaScript. For pages of the web, the folder `web` beside them too, whole, its
files still executable. No compiler.

## Values and functions

- A record of the page's is a record, a class or an anonymous type: its public fields, and the properties that can be set or
  that its constructor takes. The first letter is small in the page: `Count` is `count`, `Rank.Epic` is `epic`. A dictionary's
  names stay as they are. `Get<object>` gives lists and dictionaries, `Get<Json>` a value to look into.
- A whole number keeps all its digits, up to 2^63, in `Set`, `Get` and Froglet's `Int`. JavaScript holds a number as a
  `double`: in an HTML page's script a whole one is exact up to 2^53.
- `Define` takes a lambda whose parameters have types, or a method. What it throws is an error in the page. A `Task` answers
  later, where the page can wait: in JavaScript, not for a Froglet function with a result. `Define(name, null)` takes it back.
- A function runs inside the page's turn: on the thread that calls `Update`, or, with `Threaded`, on the library's. There it
  may `Set` and `Send`, but not `Call`, which would wait for the page that waits for it. `Disallow`, `Show`, `Define` and
  `Dispose` wait for the end of one that runs: hold no lock that it wants.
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
dotnet run --project bindings/csharp/Example site https://example.com   # a page of the web: writes site.png
python3 bindings/site/serve.py dotnet run --project bindings/csharp/Example bound   # a shop, bound: writes bound.png
bash bindings/csharp/check.sh                        # exit code 0 or 1, no window
```

The first two need Froglet's compiler, as above; without it the check says so and leaves Froglet out. `serve.py` gives the shop
of [`../site`](../site) to this machine alone while the example runs.

In a program, reference `LilyFrame.Embed.csproj` (netstandard2.0 and net10.0), or copy `LilyFrameEmbed.cs` and `LilyFrameBound.cs`
into it, as for Unity: they are C# 9 without unsafe code. The native library is looked for in the path given to `Library.Open`,
`$LILYFRAME_EMBED`, beside the assembly, beside the program, `bindings/lib` when the program is in `bindings`, then where the
runtime looks by itself: for a program of one's own, copy the libraries of `bindings/lib` beside it.

**Unity.** C# 9 does not see the types of a method: write `hud.Define<string>("use", bag.Use)`, and `new[] { "buy" }` for
`["buy"]`. IL2CPP removes the members that no code names: put `[Preserve]` on the classes given to `Set`, `Get` and `Call`, on
their constructor and their properties, or use the JSON members. Dispose every view before Unity reloads its scripts, or the
library calls functions that are gone.

`check.sh` restores offline: it needs `netstandard.library` 2.0.3 in `~/.nuget/packages` (one `dotnet restore` of
`LilyFrame.Embed.csproj` with a network puts it there).

## What was run

On 2026-12-24, on a Mac (Apple silicon, macOS 27) with .NET 10, the library's release build and Froglet's compiler written in
Froglet: `check.sh`, 568 checks for each of the two assemblies, none failed, and the six examples, whose pictures were looked at.
The .NET 10 assembly alone: 512 checks without the compiler, 409 with a library that shows no page of the web, none failed. The
sites are small servers on 127.0.0.1, two of them for a site that is bound and one that is not: none of the internet was opened.
The three listings above were compiled and run, with a site on 127.0.0.1 in the place of theirs. A number set and its picture
copied at each frame allocate 0 bytes.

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
