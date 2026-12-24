# LilyFrame in Unreal Engine 5

An interface in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, in a game: over the viewport, in UMG, or on a
screen in the world. A C++ plugin, for UE 5.3 and later. **Not run in Unreal**, nor compiled by it: no engine was at hand. "What was
run" says what was.

```cpp
#include "SLilyFrameView.h"

TSharedRef<FLilyFramePage> Hud = FLilyFramePage::Open(TEXT("Hud/hud.fletx"), { .bTransparent = true }); // in Content, with its .moss
Hud->Define(TEXT("price"), [this](const TArray<TSharedPtr<FJsonValue>>& Arguments)     // its `extern "app" fun price(item: String): Int`
{
	return LilyFrame::Value(Bag->PriceOf(Arguments[0]->AsString()));
});
Hud->OnValueChanged.AddUObject(this, &AMyHUD::OnHudValue);                             // when the page changes one
Hud->SetInt(TEXT("health"), 73);                                                       // the `store` of the page
Hud->Set(TEXT("items"), Items);                                                        // an array of FJsonValue
Hud->Call(TEXT("heal"), LilyFrame::List(10), [this](const TSharedPtr<FJsonValue>& Now, const FString& Error) // its `export fun heal`
{
	Health = Now ? Now->AsNumber() : Health;                                           // later: the page has its own thread
});
Hud->SetStyle(TEXT("color.accent"), TEXT("#2f9e44"));                                  // a MOSS token
GetWorld()->GetGameViewport()->AddViewportWidgetContent(SNew(SLilyFrameView).Page(Hud));
```

A wrong name or type is refused at the call, and the log says why: `the page has no value helth: health?`. The same page is
[`../examples/hud.fletx`](../examples/hud.fletx) and [`hud.moss`](../examples/hud.moss), 54 lines and 78; the whole game's side, with
a health and an inventory, is [`Examples/HudExample.cpp`](Examples/HudExample.cpp).

The game's functions run on the game thread, between two frames, whatever thread runs the page. `DefineAsync` is for one that answers
later or fails: `Answer.Give(...)`, `Answer.Fail(TEXT("the shop is closed"))`. A function is called until `Undefine`, or the page's
end: call `Hud->Close()` in `EndPlay` when it holds `this`.

**In Blueprints**: put a *LilyFrame Page* in a Widget Blueprint, tick *Is Variable* and set *Source* to `Hud/hud.fletx`. Its nodes are
*Set Int*, *Set Number*, *Set Text*, *Set Bool*, *Set Json*, *Get Int*..., *Call* and *Set Style*; its events *On Value Changed*, *On
Call* and *On Return*. *On Call* gives the name, the arguments as a JSON array and an *Ask* for the *Answer* node. A function whose
answer the page waits for (`price`) is also named in *Functions*. In C++, the widget's `GetPage()` is the page above.

**Froglet without a page**, for rules, tools and mods: `FLilyFramePage::OpenScript(TEXT("Rules/rules.flet"))`, then `Define`, `Set` and
`Get` as above, and `CallNow`, which returns the answer ([`Examples/RulesExample.cpp`](Examples/RulesExample.cpp)).

**Edit and see**: in the editor, a page is loaded again when one of its files is saved, with the values it had, also while the game
plays. A mistake is told in the Output Log, with its file, line and column, and the page stays. Froglet's compiler `frog` does it, from
`LilyFrame::SetFrogFile`, `$LILYFRAME_FROG` or the `PATH`. (An editor started from the Finder has no shell's `PATH`.)

**An HTML page** opens with the same call and is bound the same way: `lilyframe.values`, `lilyframe.provide({ heal })` and `await
lilyframe.app.price("Sword")` in its scripts, or `data-value="health"` and `data-call="use"` without a script
([`Examples/MenuExample.cpp`](Examples/MenuExample.cpp)). Its arguments are what its script gives: check their number and types. A page
that is not the game's own opens with `OpenFolder`: it runs no Froglet, and `Post` and `OnMessage` carry JSON both ways
([`Examples/PageExample.cpp`](Examples/PageExample.cpp)).

**Input**: the widget gives the page the mouse, the wheel, the keys, the text, the input method and the clipboard. Where a transparent
page has painted nothing, the mouse is the game's. **Pixels**: the picture is a `UTexture2D`, sent only where it changed; a CSS pixel is
a Slate unit, drawn at the screen's own scale. **In the world**: a *Widget* component, *Space* World, its *Widget Class* the Widget
Blueprint above, its *Draw Size* the page's in CSS pixels, with *Receive Hardware Input* or a *Widget Interaction* component.

## Install

    bash bindings/build.sh          # the native libraries, for the system it runs on
    bash bindings/unreal/pack.sh    # bindings/out/unreal/LilyFrame

Copy `bindings/out/unreal/LilyFrame` into the `Plugins` folder of a C++ project, add `"LilyFrame", "Json", "Slate", "SlateCore"` to the
module's dependencies in its `Build.cs`, and build. The library is looked for at `LilyFrame::SetLibraryFile`, in `$LILYFRAME_EMBED`, in
the plugin's `Binaries/ThirdParty/LilyFrame/<Platform>`, then in `../lib` beside the plugin.

**The examples**: copy the plugin's `Examples` into the project's `Source/<Module>`, and what `ExampleContent` holds into `Content`. Then
set the game mode's *HUD Class* to `HudExample` or `PageExample`; put a `RulesExample` in a level and read the log; create and show a
`MenuExample` (`CreateWidget`, *Add to Viewport*).

**A packaged game** holds the pages and the libraries, and no compiler. Pages are read from the disk, not from a `.pak`:

1. `frog embed --release Content/Hud` builds the pages of a folder.
2. Name the folder in *Project Settings > Packaging > Additional Non-Asset Directories To Copy*.
3. `LilyFrame.Build.cs` adds the libraries of the platform: `lilyframe_embed` is the page; `lilyframe_jsbridge` its JavaScript;
   `fletvm_dom` runs a Froglet page that was not built with `--release`, and may be left out of the plugin otherwise. For another
   platform than the one `pack.sh` ran on, put its libraries in `Binaries/ThirdParty/LilyFrame/Win64`, `Mac` or `Linux`.

## Check

    bash bindings/unreal/check.sh

builds `check/check.cpp` with a C++20 compiler and runs the part of the plugin that has nothing of Unreal's (`LilyFrameView.h`,
`LilyFrameKeys.h`) with the real library, without a window: `bindings/page`, a bound HTML page and the shared menu, then, when there is a
`frog`, the hud, the rules, the named mistakes and a style that is saved. Its pictures are in `bindings/out/unreal`. 0: all is well.

## How it works

- `FLilyFramePage` is the page and what it shares; `SLilyFrameView` shows one, `ULilyFrameWidget` makes one and shows it.
- A thread of the library's runs the page: the game's frame does not wait for it. When a Froglet page waits for an answer of the game's,
  it is the page that waits, for the game's next frame at most. `bThreaded = false` runs it on the game thread.
- One page runs at a time in a program, scripts aside. So `CallNow` on a page with `bThreaded = false` can meet a threaded page that
  waits for the game thread: neither goes on, and it gives up after a minute. Use `Call` when a level has both.
- Nothing ticks: the page wakes the game thread through the engine's `FTSTicker`. At rest nothing runs.
- The render thread reads the library's own pixels (`lfe_view_acquire`), given back once it has. No texture is shared with the graphics
  card in this version. The texture is sRGB and premultiplied, drawn with `ESlateDrawEffect::PreMultipliedAlpha`.

## What was run

On 2026-12-23, on a Mac (Apple M1 Pro, macOS 27, Apple clang 21), with the library's release build and Froglet's compiler written in
Froglet:

- `check.sh`: passes, with the pages in Froglet. Once more with the thread sanitizer, which found nothing in `LilyFrameView.h`.
- Every file of `Source/LilyFrame` and of `Examples`, and the C++ above, compiled with `-std=c++20 -Wall -Wextra -Wshadow` against
  stand-ins for Unreal's headers written from memory: for macOS, and without linking for Windows and Linux. The stand-ins are not in
  the repository.
- The plugin and the four examples run on these stand-ins with the real library, from this folder and from the one `pack.sh` makes, under
  the address and undefined behaviour sanitizers, and their pictures were looked at: a check of the plugin's logic, not of Unreal's.
- The same as a packaged game would be (`WITH_EDITOR` 0, no compiler), with a page and a script built before.
- `pack.sh`, with the macOS libraries.

Not run: anything in Unreal, UnrealBuildTool with `LilyFrame.Build.cs`, the Header Tool, a Blueprint, a packaged game, the 3D widget, a
system's input method, a page built with `--release`, any of it on Windows or Linux.

Written from memory, to be looked at first if the engine's compiler or a run disagrees:

- the Json module: `TJsonWriterFactory`, `TJsonReaderFactory` and `FJsonSerializer` with an array of `FJsonValue`, `TryGetObject`,
  `TryGetStringField`, `TryGetNumberField` with an `int32`;
- `AddWeakLambda` and `AddSP` on multicast delegates, `Clear` while one is told, `TGuardValue` on a pointer, `AsShared` in the page's wake;
- an `int64` and a `double` in a `UFUNCTION`, a default value for a `const FString&`, `BeginDestroy` as the end of a widget's page, and
  `ReleaseSlateResources` as what UMG calls when a widget is taken out;
- `WidgetTree->ConstructWidget` and `RootWidget` in `NativeOnInitialized`, `UCLASS(Config = GameUserSettings)` with `SaveConfig`,
  `FApp::SetVolumeMultiplier`, in the menu's example;
- whether *Additional Non-Asset Directories To Copy* also takes a folder whose name starts with a dot: Froglet's build is in `.lily`;
- `FGeometry::ToPaintGeometry(FVector2f, FSlateLayoutTransform)`, and the conversions of `UE::Slate::FDeprecateVector2DResult`;
- `FSlateImageBrush(UObject*, FVector2D)`, `TStrongObjectPtr`'s `operator bool`, `FString(int32, const TCHAR*)`;
- `FTCHARToUTF8` and `FUTF8ToTCHAR` made with a length, and the types their `Get` gives;
- `FSlateDrawElement::MakeBox`'s arguments, `SWidget::SetCanTick` called from a constructor;
- `FTSTicker::AddTicker` from any thread, and `RemoveTicker` from inside the delegate it removes;
- `SWidget::RegisterActiveTimer` as what starts an idle editor drawing again;
- `UTexture2D::UpdateTextureRegions`: its cleanup's type, `RHI.h` as the header of `FUpdateTextureRegion2D`, that it does not
  call its cleanup when the texture has no resource (the plugin gives the picture back itself then), and does call it after the RHI
  thread has read the pixels;
- `FPlatformProcess::GetBinariesSubdirectory()` naming the same folder as `Target.Platform` in `LilyFrame.Build.cs`;
- `UWidget::GetPaletteCategory`'s return type, and the path form of `BitmaskEnum`;
- `OnMouseCaptureLost`, which may also come after an ordinary release, and `FKey`'s names;
- `MapVirtualKeyW` and `MAPVK_VK_TO_VSC_EX` reached through `Windows/WindowsHWrapper.h`, and `FKeyEvent::GetKeyCode` as the `VK_` code;
- on a Mac, that Slate calls Command Control, that `FKeyEvent::GetKeyCode` is the virtual key code, that `OnKeyChar` follows its
  `OnKeyDown` at once, that a trackpad comes as `EGestureEvent::Scroll`, and that `GetGestureDelta` is in points;
- the whole of `ITextInputMethodContext`, `ITextInputMethodSystem` and `ITextInputMethodChangeNotifier`: the plugin holds only
  the text being composed, as the engine's web browser does, and does not tell the system that it is gone at the end (`NotifyTextChanged`).

## Limits

- Desktop only: Windows, macOS, Linux; mouse, trackpad and keyboard. A touch is a mouse to it; no screen keyboard.
- `FJsonValue` holds numbers as doubles: a whole one is exact up to 2^53. `SetInt`, `GetInt` and the JSON texts are exact beyond.
- A Froglet page that asks many things as it draws waits for each: up to 4 ms of a frame of the game serve it. Fifty
  prices took 4 frames at 60 a second here, with a page not built with `--release`.
- A page that waits for the game's answer waits for as long as the game thread stands, at a breakpoint for one.
- `SetVisible(false)` is the application's to call: Slate does not tell a widget that it is hidden, and the page goes on.
- One widget at a time shows a page.
- The wheel over a page is the page's, also where it has nothing to scroll.
- On Linux a key is known by what is written on it, not by its place.
- In a 3D widget, half-transparent parts of a page are blended in linear light, a little apart from what a browser shows.
