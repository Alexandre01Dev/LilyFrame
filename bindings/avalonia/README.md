# LilyFrame in Avalonia

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, as a control among Avalonia's own, bound
to the same view model as they are. Avalonia 11.2, .NET 10, no other package.

```xml
<lf:LilyFrameView Name="Hud" Source="ui/hud.fletx">
  <lf:Bind Name="health" Value="{Binding Health}" />         <!-- the `store` of the page, both ways -->
  <lf:Bind Name="items" Value="{Binding Bag}" />             <!-- an ObservableCollection of records -->
  <lf:Define Name="use" Command="{Binding Use}" />           <!-- its `extern "app" fun use(item: String)` -->
  <lf:Define Name="price" Function="{Binding PriceOf}" />    <!-- and `price(item: String): Int`, which answers -->
</lf:LilyFrameView>
```

`lf` is `xmlns:lf="using:LilyFrame.Embed"`. `Use` and `PriceOf` are methods of the view model; a command works too. The rest is
in `Hud.Page`:

```csharp
int now = Hud.Page!.Call<int>("heal", 10);       // its `export fun heal(amount: Int): Int`
Hud.Page!.SetStyle("color.accent", "#2f9e44");   // a MOSS token
```

The `.moss` styles come with the page; `"ui/menu.html"` and a folder open too. A wrong name or type is told on the error stream
and in Avalonia's log: `the page has no value helth: health?`. The same page is
[`../examples/hud.fletx`](../examples/hud.fletx) and [`hud.moss`](../examples/hud.moss), 54 lines and 78; its window is
[`Example/MainWindow.axaml`](Example/MainWindow.axaml), its view model [`Example/Player.cs`](Example/Player.cs).

**Froglet without a page**, for rules, tools and mods: `Script.Open("mods/rules.flet")`, of [`../csharp`](../csharp).

**Edit and see**: with `Watch="True"` the page is loaded again when one of its files is saved, with its values and the styles you
gave it. A mistake is told with its file, line and column, and the page stays. The file watched is the project's, not the copy
that a build puts beside the program. Froglet's compiler `frog` builds Froglet's pages: from the `PATH` or `$LILYFRAME_FROG`.

**An HTML page** is bound the same way ([`Example/MenuWindow.axaml`](Example/MenuWindow.axaml)): `lilyframe.values`,
`lilyframe.provide({ heal })` and `await lilyframe.app.price("Sword")` in its scripts, or `data-value="health"` and
`data-call="use"` without a script.

**A page of the web** is the same control with an address ([`Example/SiteWindow.axaml`](Example/SiteWindow.axaml) has an address
bar):

```xml
<TextBlock Text="{Binding #Site.Address}" />               <!-- whose page is in the picture: show it to the user -->
<Button Content="Back" Command="{Binding #Site.GoBack}" IsEnabled="{Binding #Site.CanGoBack}" />
<lf:LilyFrameView Name="Site" Source="https://example.com" />
```

**A site is bound** once an `Allow` names it ([`Example/BoundWindow.axaml`](Example/BoundWindow.axaml)); any other has nothing of
the application's:

```xml
<lf:LilyFrameView Name="Site" Source="https://shop.example.com">
  <lf:Allow Origin="https://shop.example.com" Functions="buy search" Values="gold" />
  <lf:Bind Name="gold" Value="{Binding Gold, Mode=OneWay}" />     <!-- its lilyframe.watch("gold", show) -->
  <lf:Define Name="buy" Function="{Binding Buy}" />               <!-- its await lilyframe.app.buy("Potion") -->
  <lf:Define Name="search" Command="{Binding Search}" />
</lf:LilyFrameView>
```

```csharp
int changed = await Site.Page!.CallAsync<int>("discount", 25);    // what it gives with lilyframe.provide({ discount })
string title = await Site.Page!.RunAsync<string>("document.title", "https://shop.example.com");   // in that site only
```

Any script the site loads speaks for it: give it small functions, and check what they are given. A value it writes is as true as
it wants. With `Mode=OneWay` it stays in that page of the site: the view model keeps its own, and gives it to the next page. When
your function throws, the site hears `buy failed`, and `ConsoleWritten` has the reason, of value 2.

A page of the web has a process of its own. It is shown on macOS with Apple silicon only, by the folder `web` beside
`lilyframe_embed`; elsewhere `LoadFailed` says what is missing. For a page of the application's own, `Address` is empty. What a
site may do: [`../../docs/embedding.md`](../../docs/embedding.md).

**What a shipped program holds**: the folder that `frog embed --release ui` makes, or the HTML page's own, beside the program;
`lilyframe_embed`; and `lilyframe_jsbridge` beside it when a page has JavaScript. For pages of the web, the folder `web` beside
them too, whole, its files still executable. No compiler. `Watch` is for development: leave it out.

## Values and functions

- **`Bind`** gives the view model's value when the page starts, unless it is null, and at each change: of the property, of the
  collection, and of an item that has `INotifyPropertyChanged`. What the page changes comes back when it is a number, a text,
  true or false, or an enum's name.
- A list or a record that the page itself changes does not come back: `Hud.Page.OnChange<List<Item>>("items", ...)`.
- `Mode=OneWay` keeps the page's changes out; `Mode=OneWayToSource` is for a value that only the page works out.
- **`Define` with a `Command`**: it runs on Avalonia's thread after the page's turn, so it may open a dialog or close the window.
  Its parameter is what the page gives, a list when it gives several.
- **`Define` with a `Function`**: it runs inside the page's turn and its result is the page's. What it throws is an error there.
- **`Ready`** comes with each new `Page`, before the page's first turn: the place to `Set`, `Define` and `OnChange` in code. How
  C# values become the page's: [`../csharp/README.md`](../csharp/README.md).

## The control

- **Its page**: `Source`, a relative path from the program's folder or an address, or `Html`, a page given as text. `Transparent`
  shows what is under the page, and gives it the clicks where the page is empty. A change of these, of `HasScripts`, `Grants`,
  `Watch` or `IsThreaded` starts the page anew.
- **Its life**: the page starts when the control is first seen in a window, and ends when the control leaves it. To keep it, as in
  a tab, hide the control (`IsVisible`) and leave it in the window.
- **Its thread** is Avalonia's. `IsThreaded="True"` gives it one of the library's, so that a slow page does not slow the
  application; a `Function` then runs on that thread. It may not touch Avalonia's objects, nor wait for Avalonia's thread
  (`Dispatcher.UIThread.Invoke`), which may be waiting for it: `Post` to it.
- **Its events**: `PageLoaded`, `LoadFailed`, `PageDied`, `TitleChanged` (and `Title`, `Address`), `Navigated`, `ConsoleWritten`,
  `MessageReceived` (what `lilyframe.postMessage` gives; the other way, `Page.Post`), and `OpenRequested`: a link out of the
  page's site, which the application opens or not.
- **In the web**: `GoBack`, `GoForward`, `Refresh` and `Stop`, with `CanGoBack` and `CanGoForward`. `Reload` starts anew, with
  `Source`.
- **The keyboard** is the page's while the control has the focus. Control+Tab goes to the next control.
- **The clipboard** is read when the user pastes, and written on a copy. `ReadClipboardAsync` and `WriteClipboardAsync` can
  be overridden.

## Run

From the repository's root, after `bash bindings/build.sh`:

```bash
dotnet run --project bindings/avalonia/Example hud    # Froglet over a scene, beside Avalonia's list, slider and buttons
dotnet run --project bindings/avalonia/Example menu   # a settings menu in HTML, bound the same way
dotnet run --project bindings/avalonia/Example page   # a page only shown, used and heard
dotnet run --project bindings/avalonia/Example site https://example.com   # a page of the web, with an address bar
python3 bindings/site/serve.py dotnet run --project bindings/avalonia/Example bound   # a shop, bound to a view model
bash bindings/avalonia/check.sh                       # exit code 0 or 1, no window
```

The first needs Froglet's compiler, as above; without it the check says so and leaves Froglet out. `serve.py` gives the shop of
[`../site`](../site) to this machine alone while the example runs.

In a program, reference `LilyFrame.Avalonia.csproj`, or copy its two files, `LilyFrameView.cs` and `PageBindings.cs`, beside the
two of `../csharp`. Put the libraries of `bindings/lib` beside the program, or give the path of `lilyframe_embed` in
`$LILYFRAME_EMBED`: the examples find them by themselves, a program outside of `bindings` does not.

`check.sh` restores offline: it needs `Avalonia.Desktop` and `Avalonia.Themes.Fluent` 11.2.8 in `~/.nuget/packages` (one
`dotnet restore` of `Example` with a network puts them there).

## What was run

On 2026-12-24, on a Mac (Apple silicon, macOS 27) with .NET 10, Avalonia 11.2.8, the library's release build and Froglet's
compiler written in Froglet: `check.sh`, 403 checks, none failed; 378 without the compiler, 277 with a library that shows no page
of the web. The sites are small servers on 127.0.0.1, two of them for a site that is bound and one that is not: none of the
internet was opened. It uses the control and the five windows of the examples in Avalonia itself, its input, layout, compositor
and Skia, on a platform of its own (`Check/OffScreen.cs`) that opens no window and has its own clipboard and input method. It
covers what is above, for a page run by the library and by Avalonia's thread, sharpness at 1, 1.25, 1.5 and 2 pixel by pixel, and
that a page at rest costs no frame and no call. The windows' pictures were looked at.

Avalonia's own macOS platform was used by hand only: the `page` example, opened in a window, where nothing was checked. Its
Windows and Linux ones were not run. So no real trackpad, input method or clipboard was tried. What the control knows of them (the
wheel's unit on macOS, the order of keys and text) was read in Avalonia's code. Not run either: a page built with `--release`,
trimming, NativeAOT.

## Limits

- On Avalonia's thread a page needs 1 MiB of free stack, and one of `Html` with scripts 2 MiB. A Windows program's main thread may
  have less: `LoadFailed` says so, and `IsThreaded="True"` is the way out.
- The library takes sizes in whole CSS pixels. At a fractional scale the page may be a few pixels larger than the control, which
  cuts it there.
- Only what changed is written in the bitmap, but Avalonia then draws the whole control again.
- `KeyboardEvent.key` names a key that types as a US keyboard does, but on macOS without `IsThreaded`. `code`, shortcuts and the
  text typed are right. On macOS, letters typed in a field give a text and no `keydown`, for Avalonia asks the input method first.
- The page takes every wheel turn over it: a scroller around the control does not go on at the page's end.
- A finger is a mouse: touch does not scroll. Screen readers see nothing of the page.
