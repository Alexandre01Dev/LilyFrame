# LilyFrame in Unity

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, bound to a game's own objects: in a Canvas
(`LilyFrameRawImage`) or on a mesh of the scene (`LilyFrameMesh`). A package for Unity 2021.3 LTS and later, on Windows, macOS and
Linux, in the editor and in players. **Not run in Unity**: no editor was at hand. "What was run" says what was.

```csharp
using System.Collections.Generic;
using LilyFrame;
using LilyFrame.Embed;
using UnityEngine;

public sealed class PlayerHud : MonoBehaviour   // Beside a LilyFrame Raw Image whose page is ui/hud.fletx.
{
    private void Start()
    {
        Page hud = GetComponent<LilyFramePage>().Page;
        hud.Define("price", (string item) => item == "Sword" ? 250 : 12);      // Its `extern "app" fun price(item: String): Int`.
        hud.Define("use", (string item) => Debug.Log($"{item} is used"));
        hud.OnChange<int>("health", health => Debug.Log($"health is {health}")); // When the page changes it.
        hud.Set("health", 73);                                                  // The `store` of the page.
        hud.Set("items", new[] { new { name = "Potion", count = 5, rank = "common" } });
        hud.SetStyle("color.accent", "#2f9e44");                                // A token of its MOSS styles.
        Debug.Log(hud.Call<int>("heal", 10));                                   // Its `export fun heal`: 83.
    }
}
```

The page is [`../examples/hud.fletx`](../examples/hud.fletx) with its styles, [`hud.moss`](../examples/hud.moss): 54 lines and 78.
A wrong name or a wrong type is an error at the call: `the page has no value helth: health?`. The sample
[`Hud`](Samples~/Hud/Hud.cs) is the whole of it: a player with a health and a bag ([`Player.cs`](Samples~/Hud/Player.cs)), which
knows nothing of pages. C#'s lists, dictionaries, enums and classes are the page's lists, records and enums
([`../csharp`](../csharp/README.md) says how).

**In the inspector**: the page's *File* is a path in `Assets/StreamingAssets`, such as `ui/hud.fletx`. In the editor, any page of the
project opens too: *Copy Path* gives `Assets/UI/hud.fletx`. *Values* wires a value to the scene without a script: when the page
changes `volume`, an AudioSource's `volume` is set.

**Froglet without a page**, for rules, tools and mods: `LilyFrameFiles.OpenScript("rules.flet")`, then `Define`, `Set`, `Get` and `Call`
as above. Its `Update()` in the component's `Update` lets it be loaded again when it is saved. See [`Rules`](Samples~/Rules/Rules.cs).

**Edit and see**: in the editor, also while the game plays, a page is loaded again when one of its files is saved, with the values it
had. A mistake is told in the Console with its file, line and column, and the page on the screen stays. *Watch* turns it off. Froglet's
compiler, `frog`, does it: it is taken from `$LILYFRAME_FROG`, else from the `PATH`. An editor started from the Hub may not have the
terminal's `PATH`: *Tools > LilyFrame > Choose Froglet's Compiler*, before the first page or before a new start of the editor. Beside a
page, `frog` writes an `.html` file and a folder `.lily`: leave them out of version control.

**An HTML page** opens the same way and is bound the same way. Its scripts have `lilyframe.values`, `lilyframe.provide({ heal })` and
`await lilyframe.app.price("Sword")`; without a script, `data-value="health"` shows a value and `data-call="use"` calls a function. See
[`Menu`](Samples~/Menu/Menu.cs), over [`menu.html`](../examples/menu.html). For a page that is not the game's own, `Post` and
`EventKind.Message` carry JSON both ways ([`Page`](Samples~/Page/LilyFrameExample.cs)).

**A page of the web** opens by its address, in the same component: in *File*, or

```csharp
public sealed class Help : MonoBehaviour        // Beside a LilyFrame Raw Image.
{
    public UnityEngine.UI.Text Whose;

    private void Start()
    {
        var page = GetComponent<LilyFramePage>();
        page.AddressChanged.AddListener(address => Whose.text = address); // Whose page it is: show it to the user.
        page.Show("https://example.com");
    }
}
```

`Address` is the address of the page in the picture, empty for a page of the game's own; in the inspector, *Address Changed* gives it to a
Text without a script. `GoBack`, `GoForward`, `Reload` and `Stop` are for a Button's *On Click*, and `CanGoBack` and `CanGoForward` say
which have a use: *Address Changed* tells of these too. The sample [`Site`](Samples~/Site/Site.cs) is a page under an address bar. The
page runs in a process of its own, which has none of the user's files. On macOS with Apple silicon alone so far: elsewhere `Show` throws
an error that says what is missing, and for the address in *File* the Console does; `LilyFramePage.Machine.Web` says it beforehand.

**A site bound to the game** has what is named for it, and every other site has nothing: in the inspector's *Sites*, or

```csharp
public sealed class Shop : MonoBehaviour        // Beside a LilyFrame Raw Image.
{
    private const string SHOP = "https://shop.example.com";

    private async void Start()
    {
        Page page = GetComponent<LilyFramePage>().Page;
        page.Define("buy", (string item) => $"Sold: {item}");
        page.Allow(SHOP, functions: new[] { "buy" }, values: new[] { "gold" });  // By their names. Disallow(SHOP) takes all back.
        page.Show(SHOP + "/start");
        page.Set("gold", 100);                                                   // After Show, which forgets the values.
        Debug.Log(await page.CallAsync<int>("discount", 25));                    // What the site gives to lilyframe.provide.
        Debug.Log(await page.RunAsync<string>("document.title", SHOP));          // In a page of that site alone.
    }
}
```

The site's own scripts have the `lilyframe` of an HTML page of the game's: `await lilyframe.app.buy("Potion")`, `lilyframe.values.gold`;
a value it writes goes to the inspector's *Values* as well. Any script the site loads speaks for it: give it small functions, and check
what they are given. What it writes in a value is as true as it wants: what counts stays in the game, as the prices and the purse of the
sample [`Bound`](Samples~/Bound/Bound.cs), a shop.

## Which thread

The page runs on Unity's main thread, in `LateUpdate`, and so do the functions given to it: they may use the whole of Unity. `Call`
holds the main thread until the answer is there: for a function that itself awaits something, use `await hud.CallAsync<int>("heal", 10)`.

*Threaded* gives the page a thread of the library's, so that a slow page never slows a frame. **The functions given to it run on that
thread**, where Unity's objects cannot be used. What the page says and what it changes still comes on the main thread.

## Input and pixels

- **In a Canvas** (with its EventSystem), the page has the size and the scale of its rectangle, the mouse, the wheel, the keys, the
  text, the input method and the clipboard. With *Transparent*, it takes the pointer where it is painted; elsewhere the pointer is for
  what is behind.
- **On a mesh**: a quad with a *LilyFrame Mesh*, a *Physics Raycaster* on the camera, an EventSystem in the scene. The page's size is
  *Width* and *Height*. A mesh of one's own must be readable (*Read/Write*) for its texture coordinates.
- **Another shader**: `LilyFramePage.Texture`. Its colours are premultiplied by alpha, sRGB as stored, the first row at the top: take
  `Page.cginc`'s `PageColor` and `Blend One OneMinusSrcAlpha`.
- `Said` gives everything the page says. A link to the web is `EventKind.Open`: whether to open it is the application's to say.
- A disabled page is hidden and keeps its state; a destroyed one is closed. So are all of them when the editor reloads scripts.

## Install

    bash bindings/build.sh        # the native libraries, for the system it runs on
    bash bindings/web.sh          # what shows pages of the web, for a game that opens one: macOS with Apple silicon
    bash bindings/unity/pack.sh   # bindings/out/unity/com.lilyframe.embed

Copy `bindings/out/unity/com.lilyframe.embed` into the project's `Packages` folder. (The package's source is not enough by itself:
`pack.sh` adds the C# binding, the samples' pages, the libraries and the `.meta` files.)

**The samples**: *Package Manager > LilyFrame > Samples > Import*. Then, in a Canvas with an EventSystem, add an empty object and give it
the component *Hud*, *Menu*, *Site* or *Bound*: it brings what it needs and finds its page (*Bound*'s is to be served:
`python3 bindings/site/serve.py`). *Rules* goes on any object. Press Play.

For another system, put its libraries in `Runtime/Plugins/Windows`, `macOS` or `Linux` of the packed folder, and in their import settings
tick that system alone, for the editor and for the player, x86_64 (macOS: any CPU). The library is looked for in `$LILYFRAME_EMBED`, else
in the package (editor) or in the player's plugins.

## What a build ships

No compiler, and no `fletvm_dom`, which runs a Froglet page while it is written. A build holds:

- `lilyframe_embed`, the page, and `lilyframe_jsbridge`, its JavaScript: a game whose pages have no script may leave it out;
- on macOS, the program that shows pages of the web, in `StreamingAssets/LilyFrame/web`: `LilyFrameBuild` puts it there when a player is
  built, from the package's `Runtime/Plugins/macOS/web~`, whose name Unity's importer passes over. A game that opens no address does
  without that folder. It holds a program and libraries: who signs the game for others signs them as well;
- the pages, as `frog embed --release` makes them. Unity leaves out of a build what starts with a dot, such as Froglet's `.lily`: put
  the pages in the built game, once it is made (on macOS, before it is signed):

      frog embed --release Assets/StreamingAssets/ui -o "<the game>_Data/StreamingAssets/ui"

  On macOS that folder is `<the game>.app/Contents/Resources/Data/StreamingAssets/ui`. HTML pages need nothing: Unity copies them.

With IL2CPP, give the classes that the page reads or makes `[Preserve]`, as the samples do: their members are found by their names.
`SetJson`, `CallJson` and `DefineJson` use no reflection.

## Check

**Without Unity**, with .NET 10 and the libraries of `bindings/lib`, no window and nobody at the keyboard:

    bash bindings/unity/check.sh [folder for the pictures]

It packs the package, compiles it as C# 9 in eight sets of the symbols that Unity defines, and runs three of them: a player with the old
input system, the editor with the new one, a player with neither. It runs the package's own tests, then [`check/Run`](check/Run): the
samples, keys and their text, input methods, copy and paste, the mouse, a mesh, ends and errors. What is not here (Froglet's compiler,
pages of the web) is left out, and it says so. The exit code is 0 when nothing fails.

What stands for Unity is [`check/Unity`](check/Unity), written for this check: enough of its objects, events, textures and test framework
to run the components, **and no proof that Unity does the same**.

**In Unity**, with `"testables": ["com.lilyframe.embed"]` in the project's `Packages/manifest.json`:

    Unity -batchmode -projectPath <project> -runTests -testPlatform PlayMode -assemblyNames LilyFrame.Embed.Tests

The exit code is 0 when it passes. The pictures of the pages are saved in `LilyFrame.Tests`, in `Application.temporaryCachePath`.
**These tests were never run by Unity.**

## What was run

On 2026-12-23 and 24, on a Mac (Apple silicon, macOS 27), without Unity:

- `check.sh`, whole, compiled for .NET Standard 2.0 and run on .NET 10. With Froglet's compiler and pages of the web, 32 tests as a player
  with the old input, 38 as the editor with the new one, 31 as a player with neither; without the compiler (`LILYFRAME_FROG=`), 31, 33
  and 30. None failed.
- In it, on a page in Froglet, one in HTML and a script: values, functions and styles, a file saved with and without a mistake. A page of
  the web, from a server of the tests' own on 127.0.0.1: its address, a click, that nothing of the game's reaches it, a refused address.
  Two sites that are two ports, one of them bound: functions, a value and messages both ways, what is not named, back and forward,
  `Disallow`, and that what the game says after a link is followed does not reach the other site. The six samples.
- What `LilyFrameBuild` gives a player for macOS, and a player that finds `web` in its StreamingAssets, where `check.sh` had copied it:
  **no player was built**. A Froglet page that was built before is shown there without a compiler; it was not built with `--release`.
- The pictures of the hud, the menu, the page and the shop were looked at. No site of the internet was opened.
- The package, its tests, its samples and the scripts above were compiled too, in the same eight sets, against the assemblies of a game
  made with Unity 2021.3, for the types alone. The stand-ins for UnityEngine have the signatures they have there, but for 8
  constructors that are public here alone. Those for the Input System, the editor and the test framework were compared with nothing.
- The two shaders' code compiled with `glslc`, with stand-ins for Unity's includes. Their colours were not looked at.
- `pack.sh`, with the libraries of macOS alone. **Windows and Linux were not run**, nor IL2CPP.

## What only a real Unity can show

That its own tests pass there; the order in which it calls components and gives events; the colours of the two shaders, in each render
pipeline; a player that is built, with IL2CPP too. Then these, written from the documentation or from memory, with nothing here to
check them against:

- The Input System package's `Keyboard` (`onIMECompositionChange`, `SetIMEEnabled`, `SetIMECursorPosition`, `leftMetaKey`), that
  it counts the input method's place from the top of the screen as `Input.compositionCursorPos` does, and its UI module
  giving 6 for a notch of the wheel where the older one gives 1.
- That key events reach `Event.PopEvent` in a player that has the new Input System alone.
- The sign of `scrollDelta.x`, and that `Texture2D.Reinitialize` keeps the texture linear.
- The `.meta` files `pack.sh` writes for the libraries, and the plugin folders of a Linux player.
- `BuildPlayerProcessor` and `AddAdditionalPathToStreamingAssets` (Unity 2021.2 and later): that a player for macOS has
  `StreamingAssets/LilyFrame/web` whole, before it is signed, and that `froglight` in it may still be executed.
- `AssemblyReloadEvents`, `AssetDatabase`, `MonoScript`, `EditorPrefs`, `MenuItem`, the test framework's attributes, and the macros of Unity's shader includes.
- That a build leaves out what starts with a dot in `StreamingAssets`, and that *Values* and *Sites* show well in the inspector.

## Limits

- On the main thread, a page of the game's own needs 1 MiB of stack. Unity's player for Windows has just that (read in the file of a
  game made with 2021.3): a page that is refused there, with an error that says so, needs *Threaded*.
- HDRP is not supported. In the universal pipeline the mesh's shader is unlit, and not batched by the SRP Batcher.
- Unity has no cursors of the system's: `EventKind.Cursor` gives the name, for the application to call `Cursor.SetCursor`.
- Keys go by their place on the keyboard from Unity 2022.1, or with *Use Physical Keys* in the project's Input Manager.
- A trackpad's fine steps are told as parts of a notch.
- A page is read from the disk: on the platforms whose StreamingAssets are in an archive (Android, WebGL) there is none, and
  the library is not made for them.
- Each picture is copied whole to the texture. Sharing it on the graphics card (IOSurface) is left out: C# in Unity cannot
  tell when the card has finished with a picture, and so when to give it back.
- A Canvas tint other than white, and soft masks, are approximations.
