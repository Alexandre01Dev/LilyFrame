# FrogLight: a LilyFrame page in a FrogEngine window, in Rust, without .NET

FrogLight is LILYFRAME_PLAN.md §2's `desktop-light` host. It is a Rust program with no .NET runtime and no NativeAOT
in its process. It shows a LilyFrame page the way the C# host (`desktop-managed`, FrogEngine-Csharp
`LilyFrame.FrogEngine`) shows it, pixel for pixel:

- the LilyFrame core (`native/lilyframe-ui`) is linked in and lays the page out;
- the behaviour of the C# host is ported to a shared Rust crate (`native/lilyframe-host`);
- FrogEngine's C ABI (`Engine.dll`, `engine.h`) opens the window and draws.

## Run it

```powershell
# Once: build FrogLight, and the C# tool that compiles a page into a bundle (it may use .NET; FrogLight does not).
cd native\froglight; cargo build --release
cd <FrogEngine-Csharp, branch lily/froglight-bundle>; $env:LILYFRAME_ROOT = "<this repository>"
dotnet build Tools\LilyFrameDesktop\LilyFrameDesktop.csproj -c Release -p:SkipNativeEngineBuild=true
# Copy native\lilyframe-ui\target\release\lilyframe_ui.dll next to LilyFrameDesktop.exe (it lays the page out once,
# to rasterize SVG images at the size they are shown at).

# A page, compiled ahead of time, then shown:
LilyFrameDesktop.exe --site <site folder> --size 1000x800 --bundle page.lfb
native\froglight\target\release\froglight.exe page.lfb
```

Or with no C# step at all: the page compiled in the process by the HTML/CSS compiler in Rust
(`native/lilyframe-compiler`, see its `PORT.md`), and again whenever its scripts change it:

```powershell
native\froglight\target\release\froglight.exe --site <site folder> [--page index.html] --size 1000x800
```

A page compiled in the process is identical to the C# bundle's (hidden captures of states, borders, forms, tables and
html5-test-page: 100.00 %), compiled in 48-83 ms. Images are not decoded yet: `--site` shows none (a bundle still
carries them).

A page compiled in the process is compiled as Edge shows it: its scripts on (a noscript not rendered), prefers-color-scheme
from the system's theme (the Windows apps' theme), as LilyFrameDesktop compiles it since lf-lily-desktop-host 188ed84d.

Its states come from its compilation, kept with the page, as the C# host's `LilyPageStates` does a page it compiled:
`:hover`, `:active`, `:focus`, `:focus-visible` and `:focus-within` restyle it in place, and a resized window
restyles its media queries and viewport units (width and height) before it is laid out. Where a resize would add or
remove boxes (which a restyle in place cannot do, in either host), the page is compiled again for the window's size.
The element with the focus keeps it when scripts make the page compile again. Hidden captures against the C# bundle
(hovered, pressed and focused at 45 places on states, 12 on forms): identical; resized from 1000x1000 to 480-1300 px
wide: identical to the page compiled at that size. The cost: the compilation stays in memory (about 10 MB on
bootstrap-cheatsheet's 2,328 nodes, 40 MB on big-wikipedia-earth's 26,913: the compiler's nodes, its computed values
for the elements with children, the DOM, the cascade). A page without scripts keeps nothing else of its site: when a
resize adds or removes boxes it is read again from its file and compiled for the window's size.

FrogLight looks for its engine (`Engine.dll`, `Engine.dylib`, `libEngine.so`) where `FROG_ENGINE` says, then beside the
executable. A debug build, or any with `LILYFRAME_DEVELOPER=1`, also looks where LilyFrame's developers build theirs. If the engine has
Direct3D 11 and the interface memory profile (FrogEngine-CPP `lf-ui-d3d`), FrogLight asks for both:

- `engine_request_backend(4)`: Direct3D 11, no OpenGL context at all;
- `engine_set_ui_memory_profile(1)`: one shared glyph atlas, no depth buffer, the working set given back.

Without them it draws on OpenGL. `--renderer opengl` and `--memory-profile off` go back to the old behaviour, and
`FROG_RENDERER` and `FROG_MEMORY_PROFILE` still take precedence.

### Options

The options are LilyFrameDesktop's, so that one capture command runs on both hosts:

- **Scripts**: the page's scripts run through the JS bridge (below); `--scripts off` shows the page as compiled.
- **Video**: `<video>` plays through Media Foundation's Media Engine (`media.rs`, the GPU's decoder with a fallback
  on the CPU), drawn by `lilyframe-host`'s `video` with Edge's controls at rest. What it plays is a file of its page's
  folder only (`video::playable`, the video audit of 2026-11-25): an absolute local path, links resolved, inside the
  site's or the bundle's folder up to a separator, an MP4 or a WebM file by its first bytes and its extension; never a
  `data:` URL, a web address, a `file:` URL, a share or a device path, which the engine would open itself (any file of
  the drive, the network outside the host's policy, SMB and the user's NTLM hash). The compilers resolve a video's
  `src` and `<source>`s as files of the site only, and FrogLight checks the file again before the engine. A view plays
  16 videos at most, 256 MB of pictures, near the window only (1250 px, as a lazy image); a video autoplays only
  muted (Chromium's policy without the user's gesture); one whose address changes, whose node goes or that gives
  nothing in the time waited is let go, its texture given back. COM's multithreaded apartment is a thread of its own:
  the window's thread enters none.
- **What the page may do beyond the DOM (the trust model, "Trust" below)**: nothing by default, whatever path the page
  came by. `--grant fs=<folder>[;<folder>…],fs-read=<folder>[;…],pty,node,clipboard-read,clipboard-write,trusted-bytecode,open-external` grants
  what it names (`--allow-clipboard-read` is `--grant clipboard-read`); `--project <folder>` names an application's
  project, whose `froglet.fletproj` may ask for capabilities, granted once the user approved them at its first start. An
  answer is kept; a box left without one (Escape) grants nothing and keeps nothing: the next start asks again.
  `--folder-access limited|user` chooses how far `fs` reaches, on every system: `limited` (the default) is the folders
  granted plus each one the user picks in the system's own open or save dialog (`lilyframe.dialog`, below), granted
  for the window's life, carried to the windows it opens and kept for the app's next starts; `user` adds the user's own folder (`$HOME`,
  `%USERPROFILE%` on Windows), as desktop VS Code reads every folder its user can. Neither reaches past the rules
  below (LilyFrame's own folders, what runs at the next start).
- **frog's project window** (`--grant project`, an app's only, by name only; the user answered Q25 yes on 2026-12-07):
  with `--app --grant froglet-native,project`, the page's Froglet logic may have the frog given by `--project-frog
  <absolute path>` run a fixed list of its commands, for `--project-mode new|config|browse`, in `--project-dir
  <folder>` (`--project-folder`, `--project-name`, `--project-root <project>` for the library `add`,
  `--project-result <file>`: what `frog new --gui`, `frog config --gui` and `frog install --gui` pass; lilyframe-host's
  `froglet/project.rs` holds the whole list: the settings, the catalogue, the extension store, the registry's search and
  info, `frog add`). Refused without the grant, without `--app`, without the frog (on Windows a file named `frog.exe`
  only), for another program, for a verb or an argument off the list. A creation runs `frog new --from-json --json
  --base-dir <dir> [folder]`, `<dir>` the launcher's `--project-dir` or a folder chosen in the folder dialog (the page's
  `location` only picks between them, any other is refused, and neither it nor `trustGenerator` reaches frog). An
  extension is installed from a registry release `owner.name@1.2.3` or a file the user chose in the file dialog, and
  updated one at a time, each with the integrity `inspect` (or `update --check`) showed, as `--expect-integrity`
  (`LILYFRAME_DIALOG_ANSWER` answers the dialogs in tests). A run is bounded: input 64 KiB, output 4 MiB each of
  standard output and error (the page's budget is charged by the answer's length), 120 s (then frog and what it
  started are stopped), 1.5 s of waiting for the output of a frog that has exited (an IDE it started may keep the
  pipes), a result file of 8 MiB. The grant restricts that bridge only: the window's native code is trusted, with the
  user's rights.
- **A window's border** (`--lf-window-border`, `--lf-window-border-inactive`, `--lf-window-radius`, in MOSS
  `window-border`, `window-border-inactive`, `window-radius` among the tokens): **by default a window has the system's
  own frame**, as any native or Tauri app's with nothing configured: the standard title bar, the OS border, the corners
  and the shadow Windows gives it, no accent line, and not one DWM attribute or region set by FrogLight (a dark title bar
  is not forced either). A window is frameless only when its manifest asks (`display_override:
  ["window-controls-overlay"]`). The border is an option: an app that gives `window-border` (active) and/or
  `window-border-inactive` has that colour, 1px, in that state (the system's colour for a state it gave none for), one
  that gives `window-radius` has those corners (0 for square); each key works alone and the others stay the system's.
  The project window asks for all three, Froglet's green and a muted gray. Hidden when the window is maximized; DWM
  on Windows 11, a drawn one on Windows 10 (a region for the radius). A page that stops asking (a reload) gets the
  system's values back. Tests: `win_polish.rs` (no ask, no polish, in the plan and on a real window; each option).
- **Typing into a field**: a Froglet page's `onInput` hears it (an `input` event with the field's whole value).
- **Network**: by default the page's scripts reach only its own site. The project's `froglet.fletproj` asks for more with
  `capability net <origin>…` lines (the bridge's capabilities: `native/lilyframe-jsbridge/src/caps.rs`), granted once
  approved, and `--net` over it: `--net https://marketplace.visualstudio.com,https://*.vsassets.io` (those origins),
  `--net *` (every origin but the local network), `--net off` (none, whatever the manifest says). `fetch`,
  `XMLHttpRequest` and `WebSocket` then go over the system's HTTP stack, in the bridge (no code in FrogLight).
- **Local tools (`--net-local <port>[,<port>…]`)**: this machine's loopback on those ports only, for a page that talks
  to a tool of the user's (the Studio's `fetch:http://127.0.0.1:8770/message`): `127.0.0.1` (all of 127.0.0.0/8),
  `[::1]` and `localhost`, over http, https, ws and wss. Nothing else: no LAN address (192.168.x.x, 10.x…), no other
  port, no other name of the machine (`printer`, `x.localhost`). It is the bridge's `net` capability's
  `loopbackPorts` (`capability net loopbackPorts=8770,8771`), added to the `net` line that stands (the manifest's or
  `--net`'s; with `--net off`, the loopback ports alone). Checked natively (`net/policy.rs`) at each request and each
  redirection hop, and against DNS rebinding: `localhost` must resolve to loopback addresses only, and the address the
  system really connected to must be the loopback, before anything is sent past the head. A refusal is the page's
  `TypeError: Failed to fetch: NotAllowedError: …`, naming the ports granted and `--net-local <port>` for a loopback
  port that is not; a server that is not listening is a `NetworkError` (connection refused) instead.
- **Scripts' memory**: a page's scripts, its workers included, have 64 MB together. The project's `froglet.fletproj`
  asks for more with `capability scripts memory=384M`, granted once approved: 512 MB at most (a larger value is
  brought down to it, and said); the page's iframes get the same, never more (`native/lilyframe-jsbridge/src/memory.rs`).
  It is where a script is stopped, not the most it ever takes: a burst may pass it for a few milliseconds, three times over.
- **A script that V8 does not stop**: one that passed its time or its memory, was told to stop, and runs still after two
  seconds of a processor of its own (what the engine does for it not counted) ends its page's process, where the page has
  one: a code of its own (102 for its time, 103 for its memory), what happened on the errors' output first. A window of
  FrogLight's opens again on a page that says so, with a link for the application, which does not start by itself
  (`native/lilyframe-host/src/last_resort.rs`). An Electron application hears `render-process-gone`, `killed` or `oom`.
- **User agent**: `--user-agent <value>` is the user's own user agent for every page of the run, as Chromium's
  `--user-agent` switch (content_switches.cc, `kUserAgent`): `navigator.userAgent`, `navigator.appVersion` (past the
  first `/`, as Blink's) and the `user-agent` header of the page's requests (`fetch`, `XMLHttpRequest`), unless the
  page sets one. It sets `LILYFRAME_USER_AGENT`, which the JS bridge reads as each page starts, so the variable does
  the same for any LilyFrame host (the C# host, unbound-electron, where a webContents' own user agent comes first).
  Trimmed; blank or not given, the bridge says its own (`Mozilla/5.0 (…) AppleWebKit/537.36 (KHTML, like Gecko)
  LilyFrame/1.0 Safari/537.36`). It is the user's setting: FrogLight and LilyFrame never supply a value for it.
- **Images**: `--images displayed` uploads a raster no larger than it is drawn (box-filtered down): far less texture
  memory for photos shown smaller than they are, pixels that differ slightly from the GPU's own minification (off by
  default). `LILYFRAME_TRACE_IMAGES=1` prints, on stderr and once each, what becomes of every picture a page names:
  its file, size, decode, texture and first draw, or the step it stopped at (`images::trace_image!`; in an Electron
  app's window also the files and bytes its main process answered: docs/electron-compat.md, "Environment"); each
  node naming a picture, what would draw it, a line each time that changes (`named`: whether its box has a fill
  command, its fill, opacities, visibility and box); and a picture a live page names that cannot be drawn at all
  (`unresolved`). `FROG_TRACE_POINTER=1` prints each press and release: the node and element the page's event targets;
  for a press the page around its iframes hears, where each iframe was (its content box, whether the point is inside,
  whether it was painted in the last frame) and what the tree has at the point; for a press in an iframe, which iframe
  hears it. Geometry and ids only. It also says when a page's lock takes the system's pointer and gives it back
  (`pointer hold:`).
- **No context menu**: `--no-context-menu` keeps the system's menu closed at a right click (macOS, "What macOS does with a
  text" below), for an application that has its own or wants none.
- **The app's name, id and icon**: `--app-name <name>`, `--app-id <id>` and `--icon <file.png>` (up to 32), over
  what an app's manifest says ("The app's name, id and icon" below).
- **Window and look**: `--size WxH`, `--scroll y`, `--scrollbar chrome|win11|win10|macos|linux|custom`,
  `--wheel chromium|instant|<px>|<pct>%`, `--states on|off`, `--color-scheme light|dark|system` (prefers-color-scheme;
  system, the platform's theme, by default as Edge; a bench against headless Edge, which answers light, passes light),
  `--reduced-motion on|off|system` (prefers-reduced-motion, in style sheets and `matchMedia`; system, the default, is the
  user's setting on macOS and Windows, looked at once a second while the page runs; Linux and Android answer
  no-preference).
- **Device and phone layouts** ([mobile.md](mobile.md)): `--device mobile|tablet|desktop` (the root's
  `data-form-factor`, and `pointer: coarse` / `hover: none` for mobile and tablet), `--platform
  android|ios|windows|macos|linux|web` (the root's `data-platform`; the machine's by default), `--layout-width
  device|<px>` (on a phone or a tablet, `--device mobile` on a desktop: the page laid out at that width and zoomed to
  fit the window, the "desktop scaled" mode; `device` lays it out at the screen's width whatever the page asks; a
  page's `<meta name="viewport" content="width=1280">` and a manifest's `"layout_width": 1280` ask the same). A window
  run marks the root by default; `--capture` and `--batch` runs only with `--device` or `--platform`, so benches
  against Edge see the pages as before.
- **Zoom, as Chromium's**: Ctrl (Cmd on a Mac) and `=` `-` `0` zoom the page whatever has the focus (a textarea being
  edited too: VS Code's editor is one), and so do Ctrl and the wheel; `--zoom 125%` starts there. A trackpad pinch
  reaches the page first as Chromium sends it, a `wheel` event with Ctrl held, `deltaY` -100 ln(scale) in pixels and
  the legacy `wheelDeltaY` a notch: a page that calls `preventDefault` on the gesture's first event keeps it (Monaco
  zooms its own font with `editor.mouseWheelZoom`), and FrogLight magnifies the page only otherwise. `--pinch-zoom off`
  never magnifies the page (the page still hears the pinch), `--wheel-zoom off` leaves Ctrl and the wheel to the page,
  as an Electron window does (VsCompiled passes both, as desktop VS Code).
- **Drawing and memory**: `--redraw needed|always` (needed by default), `--trim on|off`.
  - **The picture on screen is not drawn again.** A frame laid out as the picture already on screen is not drawn or
    presented, whatever asked for it: the half-second heartbeat, a page's timer that changed nothing, the frames that
    settle a change. The picture is the draw list's items and what they point into: the clips they are cut to (a clip
    pushed for an element that drew nothing is no part of it), the matrices, the shapes and the filters, and the
    framebuffer's size and scale.
  - **VS Code at rest** presented four frames a second before this: its caret's blink, twice a second, and after each
    blink a frame whose only change was an unused clip. It now presents the blinks only.
  - **Spare drawables.** On Metal each present takes a drawable, 18.7 MB at 2880x1704. A frame presented soon after
    another (VS Code presents two 10 to 30 ms apart every five seconds) can find the last one not on screen yet, and
    the layer's pool grows to three. The engine gives the spares back only after seconds without a frame, which a
    blinking caret never leaves. So once frames have been at least 100 ms apart for three seconds, FrogLight asks for
    the engine's at-rest release (`engine_trim_working_set`) once, between two frames. VS Code's window at rest keeps
    two drawables (37 MB of IOSurface) instead of three (56 MB). An engine whose `engine_trim_working_set` does not
    run its at-rest listener only gives its allocator's free pages back then.
  - **Layer targets at rest.** VS Code's caret blink drew six layers of nearly the editor's size each time, in four
    targets kept for good: 27 MB of GPU memory, each cleared at every blink. Three fixes, measured on VS Code's window
    at rest (one run each, 2026-11-30): targets kept 26.8 MB → 0.2 MB, owned unmapped graphics memory 33 → 6 MB,
    IOAccelerator 15 → 10 MB, footprint 327 → 276 MB. The picture is the same (its corners checked by capture).
    - *A box rounded twice is one shape.* VS Code's editor part rounds the same box by 7 pixels, then by 8 inside it.
      Neither holds the other's rectangle, so the inner one was masked, for everything that reached its corners: the
      editor itself. What both let through is that box with the larger radius at each corner, which the shader cuts
      like any rounded clip (`DrawList::push_rounded_clip`, `same_box` in `draw.rs`). No mask is opened any more.
    - *A mask layer's target holds its picture only*: where its mask and what it masks meet (`masked_box` in
      `renderer.rs`), not all of its mask. A layer inside that draws nothing (alpha 0) no longer counts. A glyph in
      such a layer made an editor-sized clip-path layer.
    - *The largest layers take their targets first, and a frame shares the targets it took already.* Layers are
      planned innermost first, so they asked for targets smallest first: each larger size found none it fit and took
      one more, and every size stayed busy because each layer then found its own. Their targets are now taken once all
      are planned, largest first (`Renderer::take_targets`), and `LayerTarget::pick` prefers one the frame took
      already. Those no frame takes go: after 120 frames, or as soon as frames are rare
      (`release_unused_targets`, with the drawables above).
    - What a matrix only moves (`translate3d(0, 0, 0)`) under a rounded clip is cut by the shader too: the renderer
      takes the clip back by the translation (`run_round`). Only what a matrix turns, scales or flips is masked.
  - **The scripts' garbage** (V8). A page at rest for two seconds gives it back in steps of 3 ms, between which an input or a
    frame comes; one that always moves (an animation, a film) is asked for it every 45 s at most. V8 ends a collection in
    one go, 20 to 26 ms for a heap of 200 MB. Neither comes before an eighth of the heap is garbage, or half a minute
    later 4 MB.
  - **The files of its pictures**, once it rests or at a warning, are put in a file of the temporary folder made for this
    process alone (mode 0600, its name removed at once, so gone with the process) and read from there. Never those an
    answer sent `no-store`, nor any of a page sent so. A web view's page puts its own there only when its session keeps
    answers on a disk (`session.setHttpCache`), or says so (`session.setRestFiles`).
  - **Short of memory**, the system warns FrogLight. A page seen then gives its garbage back in the same steps, between its
    frames, and the glyphs, images, shadows and layer targets its last frame did not draw (a picture is decoded again
    when it is drawn again: nothing shows in its place meanwhile). A page nobody sees has its heap collected whole at
    once, and so has any page at the critical level.
    A limit: at a warning too, a heap with less garbage than said above gives nothing back.
  - `LILY_TRACE_MASKS=1` prints each rounded clip the renderer cannot cut, and why, and each mask opened.
    `FROG_UI_LAYER_TRACE=1` prints each layer of each frame drawn, its mode and its target.
  - `--capture`, `--shot`, `--capture-steps`, `--bench`, `--self-test` and `--redraw always` still draw every frame.
    `--exit-after` says how many frames were presented and how many were not drawn again.
- **Hidden captures**: `--capture shot.bmp [--frames n]` draws off screen in a hidden window and waits for scroll
  animations to finish before reading the picture; `--memory` prints the working set and private bytes before the
  trim, right after it, and three frames later.
- **Scripted input for captures**: `--tab n`, `--click x,y[;x,y…]`, `--wheel-at x,y,n`, `--key NAME`, `--move x,y`,
  `--hover x,y`, `--press x,y`, `--select-all`, `--select-word-at x,y`, `--select x0,y0,x1,y1`, `--edit name=text`,
  `--type text`; `--resize-window WxH` resizes the window itself (its client area, as the system does when the user
  drags its border; one step each, so several make a drag), `--viewport WxH` lays the page out at that size inside it;
  `--menu "Top>Item"` chooses an item of the macOS menu bar as the user would (validated first, refused when off) and
  prints `menu: Top>Item: chosen` or `no such item`; `--context x,y[,item]` right-clicks there and prints the menu macOS
  would open, an item a line with its action, without opening it, and chooses one by its title or its action;
  `--look-up x,y` prints the word whose definition would open, its place and its font; `--chord meta+equal` presses keys together; `--pinch
  scale,steps[,hold]` (`--pinch-at x,y`) pinches the trackpad through the engine, as the system sends it.
  While a page has the pointer locked, `--move x,y` is a movement from where the pointer was, and may go past the
  window's edges; `--click` presses without moving it, and `--key Escape` gives it back. A capture and a `--hidden` run
  never touch the system's pointer.
- **The system's dialogs, answered**: `LILYFRAME_DIALOG_ANSWER` (paths separated as the system's PATH, empty for a
  cancelled dialog) answers `lilyframe.dialog` as the user would, for tests and headless runs: the user's gesture is
  still required (one dialog a gesture), and what it gives is granted and kept as a real choice. It answers `confirm` and
  `prompt` too: its text is typed, empty cancels; and a file input, which is given these files. froglight's
  `tests/dialogs.rs` uses it; `LILYFRAME_CHOSEN` names the file the choices are kept in (below) in a test's place.
- **Benches**: `--bench scroll[:N]` and `--bench resize[:N]` (LilyFrameDesktop's): every frame drawn, from the fifth
  the pointer at the window's centre, then N frames (300 by default) scrolled 40 px each (back at the ends) or the window
  8 px wider or narrower (700 to 1300 px); printed: the frame's own time (scripts, layout, painting, the draw list
  rendered) and the frame-to-frame time (median, p90, p99, max, mean), the frames over 16.7 and 33 ms, the private
  working set's peak over those frames (Task Manager's Memory column), the peak working set and private bytes, the
  engine faces loaded. The bench starts from rest: the at-rest trim done first, as after two seconds without input
  (LilyFrameDesktop's reference figures are measured so); `--trim off` measures without it. While the page only scrolls nothing is laid out or read again: the hover waits until the scroll
  has rested 100 ms (as Chromium), the paint order and the text's lines are kept with their display list (the lines
  read only while a selection, a field or a drag uses them), and only what is in the window is drawn.
- **Diagnostics**: `--stats` (frames drawn and skipped, and memory, every second); `--hidden --exit-after s` (the real
  loop in a hidden window, for memory at rest); `--self-test` (Win32 messages posted to the hidden window — the
  pointer, the wheel, End, Home, Tab — go through GLFW's callbacks to the page and are checked);
  `FROGLIGHT_TRACE_MENU=1` prints the macOS menu bar as AppKit holds it (titles, keys, hidden and alternate items)
  each time it changes, read every 500 ms; `FROGLIGHT_CAPTURE_EACH=prefix` captures every frame drawn as
  `prefix-<frame>.bmp` once the scripted steps reach `FROGLIGHT_CAPTURE_FROM` (a step's index, 0 by default), cut to
  `FROGLIGHT_CAPTURE_CROP=x,y,w,h` (physical pixels from the top left) when it is given, one frame in
  `FROGLIGHT_CAPTURE_EVERY` (1 by default: a read-back waits for the GPU, so frames left alone in between keep what
  goes wrong only while earlier frames are in flight): what flashes for a single frame, which one capture at the end
  never shows (`frame_shots.rs`; froglight's `tests/canvas_uploads.rs` uses it).
  `FROGLIGHT_TRACE_FRAMES=1` prints each frame something asked for, those
  not drawn again, and when the spare drawables are given back. `FROGLIGHT_TRACE_CHANGES=1` prints what each frame
  presented changed in the last one's draw list: how many items differ, the first three as they were and are, and the
  tables that differ (for the clips: how many there were and are, the first that differs, and whether an item is cut
  to it). That is how the caret's extra frame was found.
  `FROGLIGHT_TRACE_ANIMATING=1` prints, for each frame the view asked for because it animates, why: which of
  motion, bounce, arrows, selecting, bars, frames, rasters, transitions, animations, adoption, videos and dates holds
  it, and the first running transitions (node, properties, start, duration). A frame that animates but comes out as the
  picture on screen waits for input or for what is due, 16 ms at most: with no present to pace it, a text selection
  held still went round about a thousand times a second.
- **The window's stats for scalpel** (`window_stats.rs`): `FROGLIGHT_STATS=<folder>` (unbound-electron sets it to
  `UNBOUND_ELECTRON_HEAP_STATS`'s folder) has FrogLight write `<pid>-window.json` there every two seconds, whole (a
  file beside it, renamed over it; the loop sleeps no longer than until the next one):
  - `frames`: presented and skipped (laid out but not drawn: the picture on screen, or a hidden window) since the start;
  - `interval`: the same over the last interval; its frames' work (input to present, not the wait) and the gaps
    between presents at p50, p90, p99 and max, in ms; how many frames worked more than 16.7 and 33.3 ms (a 60 Hz and a
    30 Hz frame missed); each stage's total (input, steps, scripts, view, draw, present); its 8 slowest frames;
  - `slowest`: the 8 slowest frames since the start, each with its stages and its number of events;
  - `gpu`: the layer targets and their bytes, the images' textures and bytes, the faces and glyphs rasterized;
  - `process`: the footprint and the resident size;
  - `js`: the bridge's heaps (`lfjs_heap_stats`): the page's world, then each running worker's under its name or its
    script's file, each with V8's totals, code and bytecode, and every space. An older bridge gives none.

  Nothing is measured without the variable. With it, `FROGLIGHT_TRACE_TIMES=1`'s lines also count a frame laid out as
  the picture on screen ("not drawn"), where its time went to the next frame drawn before.
- **Scalpel's reader on Windows** (`proc_server.rs`): `froglight --scalpel-proc` opens no window and no page. It reads
  requests on stdin, one a line (`<id> processes|gpu|engines|modules <pid>|machine`), and answers each one as the
  PowerShell of `tools/scalpel-proc.cjs` did, ended by `<<end id>>`. Its sources are NtQuerySystemInformation for
  the process table and NtQueryInformationProcess for the command lines. PDH's GPU counters give memory and engines
  by pid. It also reads a process's modules and SetupAPI's display adapters. Scalpel keeps one open in place of the PowerShell: it holds 10 to 11 MB of private bytes
  (PDH is about 7.5 MB of them) where the PowerShell held 100 to 125 MB, and the table takes 10 to 15 ms instead of
  about 0.15 s.
- **The Rust heap at the end of a run**: with `FROG_HEAP_PROFILE=1` (`heapprof.rs`), a `--hidden --exit-after s` run
  prints the live samples by allocation site as it exits, as a capture does; an Electron window's run does so too, with
  `UNBOUND_ELECTRON_QUIET=0` so that its stdout is shown. Only froglight's own allocator is sampled: the JS bridge's
  and QuickJS's allocations are not.
- **The start-up snapshot** (`snapshot.rs`): a page with scripts (VS Code: 2.6 s of script before its first frame) is
  shown at once as it last was, its DOM compiled into a picture-only bundle once it settled and when the window
  closed, one per site, page (with its query: each folder VS Code opens has its own, a new one none) and window size,
  the 32 most recently written kept; it gives way when the page has caught up with it and stopped growing (a live page, its clock or spinner changing it, is not waited for to hold still), at a key or a press, the window resized,
  or after 20 s. A capture never uses it; `FROGLIGHT_STARTUP_SNAPSHOT=0` turns it off.
  The packaged macOS desktop editor disables it by default so a stale file cannot cover the current one.
- **Native Froglet startup** in a packaged app keeps the initial layout for script queries. When that layout
  has nothing to draw, FrogLight can run the next turn before presenting the first frame. On macOS, AppKit
  starts while a worker validates a visible `--app` bundle and discovers the engine. Native code still loads
  after validation and the usual permission checks. FrogLight installs the application menu directly,
  without first building GLFW's temporary menu. Set `FROGLIGHT_GLFW_MENU=1` for the GLFW menu during
  startup. Set `FROGLIGHT_SERIAL_START=1` to disable parallel startup and the empty first frame shortcut.
  When native Froglet window controls are known at creation, FrogLight can request a borderless window
  immediately and restore native resizing. It leaves events queued for at most two hidden layout turns.
  Set `FROGLIGHT_SYSTEM_FRAME=1` to start with the system title bar or `FROGLIGHT_POLL_ON_OPEN=1` to
  dispatch events immediately. Exploration and capture windows use the regular creation path.
- **A long page by its top first** (`first_screen.rs`, Windows). In a window of FrogLight's own, a page of 6,000 tags or
  more shows what fills its window while a thread compiles all of it: 226 ms from the launch instead of 546 for one of
  12,000 tags, from its folder or its `.lfb`, whose stored tree is read as far as needed (`html/prepared.rs`:
  `decode_top`). Not for a page whose head runs a script first, nor one opened at a place in it, captured, or an app's
  window. The window takes what is done in it once the whole is there, as before.
- **Overlapping desktop startup**. When the graphics library supports it, FrogLight asks for the device
  after setting the renderer and memory profile. Metal can prepare its queue, upload buffers and internal
  shaders while AppKit finishes launching. The main thread still creates the window and attaches its layer.
  The engine releases an unused device on an early return. Set `FROG_PREPARE_CONTEXT=0` to compare with
  synchronous device creation. For visible packaged macOS apps with native Froglet permission, the page
  worker also indexes the system UI font and its axes before the first script produces text.
  With `FROGLIGHT_TRACE_START=1`, subtract `window creation requested` from `engine window made` for the
  first window call including a possible transparency retry. On macOS these timestamps start at the first
  trace marker. Presentation, ordering the window in and visibility on screen are separate events.
- **Local Mac distribution**. Run `python3 scripts/compact-macos.py INPUT NEW_OUTPUT` on a standalone
  release binary before packaging it. Keep the original with its diagnostic symbols. The tool requires
  Apple command line tools, a plain ad hoc signature and no entitlements. It signs the smaller copy ad hoc
  and checks its code, exports, imports and UUID per architecture. Sign the enclosing app after assembly.
- **Memory at startup**. The loader mounts assets from the validated bundle buffer. A cached native
  library still has to match every byte. Packed pages skip encoding new dynamic styles for read-only
  storage. Each stylesheet shares identical declaration values within that sheet, keeping imports separate.
  A visible packaged macOS app with idle trimming enabled returns spare Metal surfaces once after
  300 ms without a presentation. Each new presentation moves that deadline. The visible surface stays
  in place. The usual longer idle pass also releases redundant styles in small live trees.
- **First appearance on macOS**. A packaged app shows its first rendered frame without an opening
  animation by default. Set `FROGLIGHT_OPEN_ANIMATION=1` to keep AppKit's normal animation or `0`
  to request an immediate first show in another app. Subsequent window animations are unchanged.
- **Font metrics**. When several sizes need kerning for the same font file, the host can reuse the
  measured pairs of a larger character set. It skips this shortcut for empty results and tables
  loaded from a bundle. Font sizes and the limits on retained tables stay the same.
- **Comparing pictures**: `froglight --diff a.bmp b.png [--diff-out d.bmp] [--rows y0,y1]` compares the engine's BMP
  captures and PNG screenshots over their common area: the share of identical pixels, the share within 8, the mean
  difference, and a picture of where they differ.

### Choosing an emoji font

FrogLight uses the system's font selection by default. Pass `--emoji-font system` to request it explicitly,
or give the path to a local TrueType or OpenType face for this launch. For a collection, append `#` and
the zero-based face number. The file stays local and FrogLight does not install it.

```sh
froglight --site ./app --page index.html --emoji-font system
froglight --site ./app --page index.html --emoji-font "./fonts/Emoji.ttf"
froglight app.lfb --emoji-font "./fonts/Faces.ttc#1"
```

For a live page FrogLight chooses the font before layout. A sequence stays together, including skin tones,
flags and joined characters. If the file lacks a visible character, the entire sequence keeps its usual
font selection. Text presentation (U+FE0E) also keeps the usual selection. The engine shapes the chosen
face and draws colour when it supports the font's colour format. An unreadable file stops startup with
an error. Restart with `--emoji-font system` to undo the choice.

With a custom font FrogLight skips saved startup pictures and recomputes text runs from the application's
page when available. In a legacy bundle containing only prebuilt text nodes, a node changes face only
when all its text is covered emoji. Text and emoji baked into one mixed node keep their original face.

## Choosing what to compile at launch

A site can put `lilyframe.launch.json` in the folder passed to `--site`. Each field is optional.
This project prepares its markup and its first paint order, then watches its external style sheets.

```json
{
  "html": "compiled",
  "styling": "hot",
  "render": "compiled"
}
```

| Component | `compiled` reuses | `hot` watches |
| --- | --- | --- |
| `html` | Parsed initial DOM, checked against the source, XML mode and scripting mode | HTML, HTM and XHTML |
| `styling` | Parsed stylesheet rules and declarations | CSS files |
| `render` | First paint order, checked against the stacking tree, layers, command kinds and owners | Image assets including SVG, PNG and JPEG |

`runtime` is the default for an omitted field. It builds from source at launch without a watcher.
`hot` also builds from source and uses the reload rules below. A style block in the HTML belongs to the HTML
file when watching for edits. Native Froglet logic still needs a restart for markup changes. The VM can reload it.
Switching a component to `compiled` never freezes state, text layout, the DOM or styles set by scripts.
Selectors and the cascade still respond to the environment. The first draw may need a new plan if scripts
changed the page. GPU resources, shader programs and font sizes are created on the target device.

```sh
froglight --site dist --app --size 1200x800 --prepare
froglight --site dist --app --size 1200x800
froglight --site dist --app --compiled all --live styling
froglight --site dist --app --runtime all
```

`--prepare` builds locally for the chosen page and size without opening a window or running app scripts.
It prepares all three components unless excluded with `--runtime`. It leaves the preferences unchanged.
Run it on the target machine. A normal compiled launch also builds missing or invalid entries. The private
cache lives under `LILYFRAME_CACHE` or the normal FrogLight cache directory, in `compiled-v1`. Its files
include source text. The cache keeps up to 512 files or 256 MiB, with limits of 16 MiB per input and
64 MiB per entry. Use `FROGLIGHT_TRACE_COMPILED=1` to see which components were reused or built.

`--live`, `--compiled` and `--runtime` take a comma-separated list or `all`. They override the file for this
launch only, last choice per component wins. `--watch` starts with all components hot and includes scripts
and other files. Component flags then take precedence. `--hot <dll>` continues to reload the engine itself.
Changing the launch preferences takes effect on the next launch.

## Building a single-page application ahead of time

```sh
froglight --site dist --page index.html --app --size 1200x800 --build dashboard.lfb
froglight dashboard.lfb
froglight dashboard.lfb --size 900x600
```

Use a dedicated distribution folder. The builder reads one local HTML entry point and writes a
versioned application section after its LFB page picture. The result can be moved away from the
site. It needs a compatible FrogLight runtime and graphics engine. A JavaScript application also
needs its bridge. Choose the app's usual window size for the first command. `--app` may be left out when the page's
manifest asks for a window of its own (`display`, `display_override`): the bundle then opens as that
application, with its name, its icon and its title bar.

The bundle holds the parsed DOM, linked and embedded style rules, selector programs, inline
declarations, the initial node records and a paint plan. It can reuse the node records directly
for an eligible inert page with matching environment, fonts and viewport. Scripts, controls or
images can require the full live tree: such a page is compiled as it opens, and its bundle keeps
the record of its root alone. A new viewport, theme or DOM can require new style, layout and paint
decisions. A changed stacking order invalidates the plan.

The builder prepares bounded font metrics, glyph advances, kerning pairs and raster images,
including static SVG sizes. Other sizes and dynamic images still use the original assets. System
fonts and the GPU remain device-dependent. The distribution includes supported local scripts,
media, fonts and web manifests, and the files a page fetches or adds while it runs: every `.css`,
`.html`, `.vtt`, `.pdf`, `.glb`, `.gltf` and `.hdr`, and the data files, `.json`, `.geojson`, `.txt`, `.csv`,
`.tsv`, `.xml` and `.bin`, whether the page reads them or not. A `.yaml`, `.yml`, `.toml` or `.md` goes in only
when a page or a script of the folder names it in quotes (`fetch('words.md')`), or with `--carry words.md`
(its path in the folder, or `*.md`; the option may be repeated): these hold a project's settings and notes more
often than a page's data. Hidden directories, test files, symlinks, unrelated native libraries and the
project's own `package.json` are skipped. The build prints the data files it carries and what it leaves out:
whoever has the bundle can read them. Keep private data outside the distribution. A link opens another page of
the bundle; only the first page is prepared ahead, the others are compiled from their files when
they open. External services need separate provisioning. The format is limited to
256 MiB per application and 96 MiB per component. It does not conceal source code.

With the corresponding QuickJS or V8 bridge, the build prepares the DOM bootstrap and eligible
local external scripts of at least 16 KiB, including the module named by the Froglet web loader.
The host does not run the app to build it. Script bytecode lives in the bridge's private cache
on the build machine. A cold machine uses the packaged JavaScript. Inline, small and dynamically
imported scripts can still compile at runtime. Use `LFJS_TRACE_CODE_CACHE=1` to check reuse.

A native Froglet page needs its prebuilt library for the target system. Only run trusted
applications with `--grant froglet-native`. A package cannot issue its own grant. On macOS
the host may keep a verified copy under `native-sites-v1` in the user's private cache.
The bundle checksum detects accidental damage. It does not authenticate the publisher.

For a macOS application with a single signed Froglet dylib, the packager can put the library
directly in the application before signing it. This avoids extracting and validating a new copy
of executable code on the first launch of each profile.

```sh
python3 scripts/stage-macos-logic.py dashboard.lfb Dashboard.app/Contents/Resources
```

Run this on your own build with a new Resources directory. Sign the library before building
the original bundle. Leave its bytes unchanged when signing the outer application. The tool
retains the original bundle and creates a matched pair under Resources, `app.lfb` and the
library in `.lily/froglet/`. Use the matching macOS host in `Contents/MacOS` and the same
explicit native grant. The host checks the canonical paths and SHA-256 before using the
library. Distribute the complete application. For an older runtime or a portable single file,
use the original bundle.

`FROGLIGHT_TRACE_COMPILED=1` prints lookup counts when the app exits. To edit the original
site, use `--site` and the launch modes above. After editing, run `--build` again. Opening a
compiled application directly never starts a source watcher.

### Reusing an earlier build

Set `FROGLIGHT_BUILD_BASE` to a trusted local `.lfb` from the same toolchain when invoking
`--build`. The compiler reuses matching stylesheet, selector, inline style, paint and font
metric entries. It still rebuilds the document and picture data. It writes a new bundle
containing only referenced entries and logs the reuse count. A missing or unreadable
base falls back to a normal build. Keep the output path separate from the base.

On Unix an embedding browser can set `FROGLIGHT_OPEN_SOCKET` to a private datagram
socket outside the imported site. Gesture-approved HTTP(S) links go to that socket.
An adjacent file with extension `.url` supplies the top-level document URL for a
browser-managed page. In that mode the browser also receives location changes as
`link`, `redirect` or `replace`, followed by a tab and the destination. The receiver
must validate every request, restrict remote resources and bound redirect chains.
This channel grants neither filesystem access nor direct network access to page scripts.

### What a packaged application leaves on a disk

No report of the black box: a packaged application turns it off (`FrogEngine/traces` in the user's logs had one, with the
application's path, each time a picture took over 50 ms). Its maker asks for them with `FROG_TRACE=1` in its launcher, or in
its Info.plist under `LSEnvironment`. The processes of the pages of the web it shows write none either.

A page of an Electron application (unbound-electron) has a report for a crash or a panic alone, never for a slow picture, unless
`FROG_TRACE_HITCH_MS` or the project's `blackbox` line says from how many milliseconds. What a page of the web writes in its
console is in no report, and an address in one has no query; the name of the site is there.

It keeps the fonts it made in `~/.cache/lilyframe/fonts` (`LILYFRAME_CACHE`), and macOS keeps the compiled shaders of any
application that draws with Metal.

### Choosing a desktop package

The output name follows `--build`. Use a separate output directory outside the site.
The three switches are mutually exclusive. Omitting them keeps the historical
`--build name.lfb` format.

| Mode | Output | Deployment |
|---|---|---|
| `--shared` | One application file | Keep one compatible runtime per OS and architecture. Start it with the file as its argument. |
| `--modular` | A new directory | Start `FrogLightApp`. Move the whole directory together. |
| `--standalone` | A new Windows executable, Linux executable or macOS app bundle | Uses the Lite profile. No external runtime to install. |

Build both binaries for the target desktop. The following commands run from the
repository root. Place the resulting executables alongside one another in the SDK.
The full host also needs the target's Engine library. Only applications that use
scripts require a JS bridge. Add the target's ANGLE libraries for WebGL where needed.

```sh
cargo build --locked --release --manifest-path native/froglight/Cargo.toml
cargo build --locked --release --manifest-path native/froglight-lite/Cargo.toml
```

On MSVC, to also include the C runtime in Lite, build the release template with
`RUSTFLAGS=-C target-feature=+crt-static` set in the environment for all dependencies.
In PowerShell, set `$env:RUSTFLAGS = "-C target-feature=+crt-static"` for the Lite
build only, then restore its previous value.

A compiler leaves the paths of its sources in a program. For an SDK whose runtimes you
give to others, add `--remap-path-prefix` to the flags of both builds ("What a package
says of its maker", below):

```sh
RUSTFLAGS="--remap-path-prefix=$HOME=home" cargo build --locked --release --manifest-path native/froglight-lite/Cargo.toml
```

Use `--auto` with either `--modular` or `--shared` for conservative selection:

```sh
froglight --site dist --app --modular --auto --build HelloFolder
froglight --site dist --app --shared --auto --build hello.lfb
froglight --check-shared hello.lfb
froglight hello.lfb
```

The compiler reports the selected runtime. It chooses Lite only if its template
is present, the compiler's DOM, cascade and node checks find nothing in the page that
changes by itself, Lite draws all it has, and there are no signs of conditional styling,
viewport units, linked sheets or advanced effects. A page in the system's font can be one
of them. A possible match in ordinary text can keep the full runtime.
Controls, scripts and uncertain cases keep the full runtime. This is a conservative
heuristic. Check the rendered result before distributing the app. A full SDK
forwards a Lite file passed as the first argument, or to `--check-shared`, to
the adjacent `froglight-lite`. If the target only has Lite, invoke it directly.
Without a profile flag, shared and modular builds always use the full host.

For static applications, install only `froglight-lite` once. Each additional application
consists of its own compressed page. Here and below, the Windows executable suffix
is optional when invoking the tools. Give a standalone output the suffix `.exe` on
Windows, `.app` on macOS and no suffix on Linux.

```sh
froglight --site dist --app --size 640x400 --shared --lite --build hello.lfb
froglight-lite --check-shared hello.lfb
froglight-lite hello.lfb
froglight-lite hello.lfb --click 68,218 --capture preview.bmp
froglight-lite hello.lfb --scale 2 --capture retina.bmp
froglight --site dist --app --size 640x400 --modular --lite --build HelloFolder
froglight --site dist --app --size 640x400 --standalone --build Hello.exe
```

Lite uses the LilyFrame layout engine and the CPU painter. The DOM, script runtime,
live CSS compiler and GPU engine are absent at run time. It lays out the compiled
tree at the window's current size. It supports text, boxes, basic controls,
scrolling and simple local raster images where a decoder is available at build time.
No live media-query changes, general CSS state updates, animation, external navigation,
editable fields, media or scripts.

`--lite` and `--standalone` refuse a page that has something Lite does not draw, and say
what: a script, a font the page brings (`@font-face`), a gradient or a background picture,
a shadow, an opacity, a filter, a clipping shape, a blend mode, vertical text, an ellipsis,
a transition, a field, a list, a `details`, a frame, a link to another page. They accept a page with
`:hover` or `@media` rules, which Lite shows as the page is at rest at the size it was built
for. The look of a button or a checkbox is simpler than the full host's. Check the actual
rendering of a page before selecting Lite. For full CSS, JS or Froglet functionality use a
full shared or modular package.

Text is drawn in the target's own fonts, with the letters where the full host has them. The
file names a system font by its path, and any other by what it is ("What a package says of
its maker"). On macOS the system's font (`system-ui`, `-apple-system`) is one variable font:
Lite makes it at each weight and size of the page the first time the page is opened, and
keeps it in the user's `~/.cache/lilyframe/fonts` (the user's temporary folder where that
cannot be written). A font the target does not have is replaced by the page's default font.
Emoji and other scripts need the Engine library beside `froglight` when the page is built:
it chooses the font of each character. Without it, a page that has such a character is
refused rather than drawn with boxes.

```sh
froglight --site dist --app --shared --build dashboard.lfb
froglight --check-shared dashboard.lfb
froglight dashboard.lfb
froglight --site dist --app --modular --build Dashboard
```

A full modular build copies the host, Engine and `app.lfb`. It includes the JS
bridge for pages with JavaScript or frames. Use `--with-js` to include it explicitly
and `--with-angle` to include EGL and GLES libraries. The application receives no
extra grants. A standalone output, a Lite page and a modular folder must be new.

Only the parts the page needs are copied, and the build says each one it kept or left
out, why, and its size:

| Part | File beside `froglight` in the SDK | Kept when |
|---|---|---|
| The runtime without the inspector | `froglight-app` | Nothing opens the inspector: the manifest's `inspector` is absent or `false`. `--with-inspector` keeps FrogLight whole. |
| The engine | the target's Engine library | Always, unless the runtime has it linked in. |
| The script engine | the JS bridge (QuickJS), and `lilyframe_jsbridge_v8` with the same prefix and suffix | The page, a frame or another page of the site has a script. V8 when a script names WebAssembly, `Intl`, a `toLocale…` method or `localeCompare`, or comes from the network, as a frame may, and when a page of native Froglet names a frame. QuickJS otherwise: it is smaller, and slower with heavy scripts. `--js none`, `--js quickjs` or `--js v8` decides. |
| ANGLE | the target's EGL and GLES libraries | `--with-angle`. |

An SDK without `froglight-app` or without a second bridge copies what it has, as before.
A site's scripts are searched as text: when one of these words is found, even in a
comment, the larger part is kept.

On a Mac with Apple silicon, `native/release.sh` makes the smallest builds of these files:

```sh
sh native/release.sh froglight
sh native/release.sh froglight-lite
sh native/release.sh lilyframe-jsbridge
FROG_ENGINE_STATIC=<folder of libfrogengine.a> sh native/release.sh froglight --no-default-features --features webgl,static-engine
```

The last one is `froglight-app`: no inspector, and FrogEngine linked in with only the
functions FrogLight calls. `libfrogengine.a` is FrogEngine-CPP's target `frogengine-static`,
configured with `-DFROG_UI_ONLY=ON`.

The engine must be FrogEngine-CPP 3ae1d7e or later: with it the process of each page shown in a window draws with Metal. With an
older one linked in, the build stops and names what is missing; with an older one beside FrogLight, those pages are drawn with
OpenGL, and FrogLight says so when it starts.

Keep Lite and full runtimes in separately versioned directories. A full application
uses the original LFA1 archive. A Lite file contains a zlib-compressed LFB picture,
its size, initial window dimensions, checksum and the FLSTAT01 format tag.
These two .lfb formats require their respective runtime. Run its `--check-shared`
against each file before updating a shared installation. The check validates
the archive format and integrity. It does not check all fonts, platform dependencies,
script behaviour or publisher identity. Keep the previous runtime for rollback.

#### What a package says of its maker

What FrogLight writes in a package names no folder of the machine it was built on, neither
the user's, nor the project's, nor the font cache's:

- a font is named by its path only where every machine of its system has it
  (`/System/Library/Fonts`, Windows' `Fonts` folder, `/usr`). Any other is named by the
  platform's face it is or was made of, and by what was done to it: `lily-face:system-ui`,
  then `weight 700` and `optical 36 auto` (`lilyframe_compiler::told_face`). The runtime does
  the same again with its own font. A runtime earlier than these names sets that text in the
  page's default font, and a file built before them still opens;
- a page's own files are named by their place in the site, a Lite page's pictures by number.

What is copied as it is may name one: a script's source map, a library a compiler left its
sources' paths in, the runtime itself. The build then says which file and which folder, and
changes nothing: build that file again without the path (Rust: `--remap-path-prefix`, C:
`-ffile-prefix-map`, a macOS library: `strip -S` before it is signed).

The Lite window uses Win32/GDI, AppKit or X11 (including XWayland). macOS keeps
the page in Contents/Resources before signing. Windows and Linux read the page
from the end of the executable. Do not append further data or strip a packaged
executable. Use a modular installation when signing would append a certificate.
To exercise the desktop SDK with a JS bridge installed, run
`python native/froglight/tests/packages.py /path/to/sdk`.

## Hot reload (`--watch`)

`froglight --site <folder> --watch [--watch-capture shot.bmp]` watches the site's files while the page runs and
brings each save up in the same window, without starting FrogLight again (`hotreload.rs`). Hidden files and folders
(`.git`, `.lily`, an editor's), logs (`*.log`), `node_modules`, `target`, `bin` and `obj` are not watched; the files are polled every
100 ms, and a save is taken once nothing more changed for 60 ms. A file up to 1 MB written again with the same bytes
is no change (a build that writes every file brings up only what it changed).

| What changed | How it is brought up | What stays |
| --- | --- | --- |
| A style sheet, an image, a font (any file that is not markup or script) | **restyle**: the page compiled again from its DOM as it is, as a resize does | Everything: the scripts' and the Froglet logic's state, the DOM they built, the scroll, the focus, what was typed |
| The HTML of a page without scripts | **reopen**: the same, its file read again | The scroll, the focus, running transitions, what was typed in fields the page still has |
| The HTML or the scripts of a page with JavaScript | **reload**: a fresh page and a fresh JS world in the same window | The scroll, and the text of its fields (by `id`, else by rank) |
| The markup or the logic of a page whose logic is Froglet | **restyle** only; the line names the files and says FrogLight must be started again | Everything; the change itself is not shown |
| The markup or the logic's bytecode (`.lily/froglet/<name>.fletbc`) of a Froglet page run on FletVm (`--fletvm`) | **reload**: a fresh page and a fresh world, which opens the bytecode as it is now | The scroll, and the text of its fields |

Each change, once drawn, prints one line on stdout:

```
HOTRELOAD {"event":"reloaded","kind":"restyle","ms":41.3,"files":["css/site.css"],"fieldsKept":0,"logicStatePreserved":true,"capture":"shot.bmp","captured":true}
```

`ms` runs from the save seen to the frame drawn. `event` is `failed`, with `error`, when the page cannot be opened
again; the page as it was stays. `--watch-capture` captures the window after each change (the same file each time),
for an agent that edits the site and looks at the result. With `--inspect-port`, the same report goes to the
agents on the inspector's endpoint as a `hotreload` event, and the MCP bridge's `inspect_hot_reload` waits for it
(inspector.md, "Plugins and agents").

A Froglet page's native `logic.dll` is loaded once. In development, `--fletvm <runner>` (else `FROGLIGHT_FLETVM`) runs
its logic from its bytecode instead: `<site>/.lily/froglet/<name>.fletbc`, which `frog build --bytecode` writes (with
the page, in a project with a site folder), run by FletVm, the Froglet machine written in Froglet, whose page runner is
built once as a library (`frog build --lib Tools/FletVm/PageLogic.flet --name fletvm_page` in Froglet's repository,
Froglet main a1e5b5b8 or later on Windows: LLVM's clang for MSVC, no `--cc`; 6 MB, 1 to 2 minutes). The runner speaks
the page logic's contract (froglet-page-logic.md, ABI 1) and opens the bytecode; the bytecode is found and refused as
the library is (`locate`),
and runs with the same grant (`froglet-native`). The watcher sees that one file of the hidden `.lily` folder; a new
build of it reloads the page, without compiling native code (the logic's sources saved, `.flet`, change nothing until
their build lands). Measured on the counter page (2026-12-12): `frog build --bytecode` 0.5 to 0.7 s, the reload 31 to
34 ms, the runtime made in 1 to 2 ms. `lily dev --site <folder> --logic logic.flet --fletvm <runner>` runs that loop.
Without a `.fletbc`, the native library runs, as without `--fletvm`. A page script's logic (std.dom, ABI 2: the page
drives its document itself, as Tadpole's do) runs on FletVm's std.dom runner, `fletvm_dom.dll` beside the page runner
given to `--fletvm` (`frog build --lib Tools/FletVm/PageDom.flet --name fletvm_dom`, the same build): FrogLight picks it
when the bytecode names a `std.dom.` native, attaches the page to it as to a native page script, and its `open` reads the
bytecode. Each std.dom call of the page is the runner's own std.dom call (Froglet's
`Tools/FletVm/StandardLibrary/PageDomModule.flet`, generated from its DomApi), so the page behaves as its native library
would; its listeners, timers and onMessage are wrapped in the runner's functions, which call the page's on FletVm. A new
build reloads the page as for a page logic: a fresh page and a fresh world, which opens the new bytecode and starts.

Both runners give each bytecode they open FletVm's native tier (Froglet's Docs/froglet/tiered-loading.md): the page
runs on FletVm at once, while `frog tier` compiles in the background the functions of its bytecode that may leave the
machine (pure ones: Int, Float and Bool in and out, no global, no host call; a handler that touches the document or
the page's state stays on FletVm) into a library, cached by the bytecode's hash (`FLETVM_TIER_CACHE`, else
`~/.frog/cache/native-tier`). At their first call after the build, those functions run natively, the page still
running: no restart, nothing reloaded. A newer bytecode stops the build of the one it replaced, compiler included; the
same bytecode opened again keeps its build. `FLETVM_FROG` names the frog that builds it (one with `frog tier`, Froglet
main a38e4218 or later; `lily dev` passes its own), `FLETVM_TIER=off` keeps the page interpreted, `eager` waits for the
library before the page starts, and `FLETVM_TIER_VERBOSE=1` writes `#fletvm-tier` lines on stderr, which `lily dev`
turns into `tier` events. The runners import `fletvm_tier.dll`, which `frog build --lib` copies beside them.
Measured on Windows with `lily dev --fletvm` (2026-12-12, a page whose timer calls three pure functions, on a machine
busy with other builds): a save reloads the page 0.8 to 1.4 s later (the bytecode build, then a 40 to 55 ms reload), its
ticks take 400 to 700 ms on FletVm, and 10 to 25 s after the save they take 3 to 5 ms natively, with the same results.
`frog tier` alone takes about 2 s on a quiet machine (0.7 s starting frog, 1.2 to 1.5 s of clang, about half of it
parsing Froglet's C runtime). Two saves in a row stop the first build (`tier` event `stale`) and the second goes
native; bytes already built go native at once.

`node scripts/lily-dev.mjs` (`lily dev`) is the loop in one command: `--site <folder>` opens a site, `--project
<folder>` builds a Froglet project (`frog build --target web`, into `<project>/.lily/dev-site` or `--out`) at the start
and after each change of its sources, FrogLight watching what the build wrote; `--site <folder> --logic <file.flet>
--fletvm <runner>` (else `FLETVM_PAGE`) builds a native Froglet page's logic as bytecode into the site after each save
of a `.flet`, `.fletx` or `.moss` file of its folder, FrogLight running it on FletVm. Its MOSS classes are stable
(`FROGLET_MOSS_CLASSES=stable`, moss.md "Classes"): a value edited in a `.moss` file restyles the page, its state
kept. It starts FrogLight with `--watch`, a capture and the inspector's endpoint, and says what happens as one JSON
object per line: `ready` (the site, the
page, the endpoint's address, the capture's path), `build` (status, ms, the output's last lines), `hotreload` (the
HOTRELOAD line), `tier` (with `--logic`: when the page went native, `buildMs` after its build started, or a build
stopped as `stale`), `log` (FrogLight's errors and warnings; all its lines with `--verbose`) and `exit`.

`--site <folder> --both <folder>` also writes the site for a server, at the start and after each change (`build` events
with `both`): each page names its logic twice, the JavaScript frog makes of its `.flet`, for the browsers, and the
`.flet` itself, which Unbound Browser compiles and runs on FletVm without loading the JavaScript. The files are
`unbound-browser --double`'s (unbound-web's README; `--unbound`, else `UNBOUND_BROWSER`, else `~/.frog/bin`). Its tests:
`node --test scripts/lily-dev.test.mjs` (with `FROGLIGHT` set, also against FrogLight).

## Engine hot reload (`--hot`)

`froglight --hot <froglight_core.dll> <the usual arguments>` runs FrogLight from a DLL and takes each new build of it
in the same process: a fix to the compiler, the core's layout, the host's draw list or the renderer's paint seen
without starting FrogLight again (`hot.rs`; `FROGLIGHT_HOT=<dll>` does the same for every FrogLight a script starts).
The DLL is FrogLight itself, its very sources built as a library by `native/froglight-core`, in a profile made for
editing (incremental, no link-time optimisation, optimised as release, so pictures and timings are release's):

```
cargo build --profile hot --manifest-path native/froglight-core/Cargo.toml   # → <target>/hot/froglight_core.dll
```

The executable must be a FrogLight that knows `--hot` (this one or later); it only hosts the DLL, copied aside first
so that the next build can be written. The DLL asks whether a newer build is ready at its safe points: between two
shots of `--batch`, and once a turn of the window's loop. A build is taken once it has not changed for 400 ms and
loads (a build that does not is refused and said, `HOTCORE {"event":"failed",…}`, the running one going on). The
old DLL then lets go of what it holds, its documents dropped by its own code, and the new one starts as `main` does,
except that it adopts the engine, the window and its render target instead of starting them:

| Mode | What the new build does | What stays |
| --- | --- | --- |
| `--batch <plan>` | goes on from the shot the old one stopped before | the engine, the hidden window, the render target |
| A window (`--site`, with or without `--watch`) | opens the page again, reports it as a change (`HOTRELOAD`, `"kind":"engine"`, captured under `--watch-capture`) | the engine, the window, the page's scroll |

The executable says each switch on stdout: `HOTCORE {"event":"reloaded","generation":2,"loadMs":…,"dll":…}`. What a
build wants the next one to find it keeps through the executable as bytes (`hot::keep`, `hot::kept`), never as its own
structs, which the next build may lay out differently: a compiled bundle (`Bundle`'s bytes) can be kept so. An old DLL
is never unloaded (a thread it started may still run in it): a few MB of code a reload. Not under `--hot`: the
inspector's port (`--inspect-port`, held by the first build), `--resident`.

Measured 2026-12-12 on this machine (16 threads under a 50 % CPU cap, other builds running), for a change touching
one file: release `froglight.exe` (thin LTO) 3 min 24 after a change to `lilyframe-ui`, 2 min 42 to `lilyframe-host`;
the `hot` DLL 25 s, 11 s and 3 s (`lilyframe-ui`, `lilyframe-host`, FrogLight's own files); 3 min 06 from nothing
(release: 4 min 33). Starting FrogLight again to capture a page took 1.1 to 1.4 s. Under `--hot`, a build is taken about 1 s after it
lands (400 ms to settle, then the 14 MB DLL copied and loaded: 0.4 s on that disk, while the old build goes on); a
window's page is then drawn and captured again in about 0.1 s, a batch goes on at its next shot (the first one
after a reload 0.3 s, the engine's glyphs made again). Tested: 48 shots of a batch, the build switched at the 14th,
none lost or drawn twice and every page's picture the same before and after; watch.mjs on a page, two builds taken
in its window, the same share of pixels as Edge each time; `watch.mjs --build` with a real edit of the renderer
(red and blue swapped) saved: built in 27 s, taken and compared 31 s after the save (100 % to 96.02 % of pixels
within 8 of Edge), the edit undone: back to 100 % 14 s after the save. One difference seen: after a reload, one pixel of
`vertical-text` came out 8 levels apart on one channel from what a fresh process draws (the engine, its glyphs and
faces, stays from build to build); a run of `all.mjs --hot` never switches builds midway, its copy of the DLL fixed.

`node scripts/fidelity/watch.mjs <site> --froglight froglight.exe --build native/froglight-core/Cargo.toml` is the loop
for one page against Edge: the DLL built at start and again at each save of a `.rs` under `native/`, FrogLight taking
each build in its window, Edge kept, a `FIDELITY` line a build (`--hot <dll>` instead, to build elsewhere). `node
scripts/fidelity/all.mjs <config> --hot <dll> [--watch]` runs every suite's FrogLights from a copy of the DLL, and with
`--watch` runs them again at each new build, each report compared with the run before.

## The pieces

| Piece | Role |
|---|---|
| `LilyBundle.cs` (FrogEngine-Csharp `lily/froglight-bundle`, `LilyFrameDesktop --bundle`) | Compiles the page with `HtmlCssCompiler` exactly as LilyFrameDesktop does, and writes everything the host needs: the `LilyNode` tree, its CSS states and width variants computed in advance, its images, its fonts' files, its scripts' QuickJS bytecode. |
| `lilyframe_host::bundle`, `page` | Read the bundle. The page model is the C# `LilyNode` (the core's style plus what the host draws beside it). States come from the precomputed patches. |
| `lilyframe_host::document` | Port of `LilyDocument`: one core font per face and size, measured from the font file (`truetype`, the port of `TrueTypeMetrics` and `TrueTypeKerning`); the page built in one batch, later changes sent as patches; the display list and the scene read back. |
| `lilyframe_host::view`, `input` | Port of `LilyFrameView`, its `.Selection` and `.Fields` parts, and the input handling described below. |
| `lilyframe_host::draw` | The draw list: rounded rectangles, rings, images and glyphs under rectangular clips, the shape of FrogUI's DrawList. |
| `lilyframe_host::ffi` (`include/lilyframe_host.h`) | Host ABI 3, for the C# host to become a thin layer. A bundle's page (`lfh_view_open`) or a site's live page (`lfh_view_open_site`: compiled here, its scripts run by the JS bridge the host names, with the capabilities it declares as the bridge's manifest lines and nothing inferred from the folder); `_frame`, the whole draw list (`_items`, `_clips`, `_matrices`, `_filters`, `_filter_ops`, `_frame_info`), the input (`_pointer`, `_key`, `_text`: the page's scripts first), `_cursor`, `_animating`, `_scroll_y`, the page's requests (`_take_navigation`, `_take_opened`), `_title`, `_set_color_scheme`; an app's window (`_app`, `_title_regions`, `_set_window`). The engine calls are a table of callbacks with its size: glyphs, texture uploads, the clipboard, colour glyph pages, the iframes the host shows itself, reserved room (media); the engine's font fallback and emoji shaping once (`lfh_install_engine`). Each call is checked: a live handle, the opening thread, not from inside a call on the same view (a destroy then waits), not after a caught panic. |
| `lilyframe_host::jsbridge`, `session` | The JS bridge loaded from the library a host names (FrogLight's search, the ABI's absolute path) and its worlds; the user's input given to the page's scripts first, as a browser's DOM gets it, and the scripts' turn before each frame for a host without FrogLight's loop. |
| `froglight` | The program, described below. |

What `view` and `input` do, as the C# host does it:

- **Painting**: the display list in CSS 2 Appendix E's order (`paint_order`, port of `LilyPaintOrder`), boxes snapped
  to device pixels, borders per side and every line style (`paint`, port of `LilyBorderPainter`), images sized, placed
  and repeated with rounded corners (port of `LilyImagePainter`), outlines, the focus ring, Edge's form controls,
  underlines, the selection and the caret.
- **Scrolling**: Chromium's wheel and keyboard scrolling and easing (`scroll`), and the scrollbar in its six looks
  (`scrollbar`, arrows rasterized by `raster`). A scrolling box's bars are drawn over everything it clips, its
  positioned descendants too: where its clip closes for the last time (`paint_order::last_clip_closes`), as Chromium
  reorders its overlay overflow controls, and still inside that clip, so a styled track stops at the box's border and
  follows its rounded corners. The stock macOS overlay look follows what is behind the bar, as AppKit and
  Chromium do: over a background whose lightness is at most a half, a light thumb on a dark hovered track
  (`ScrollbarStyle::on_dark`). A box's own bars come from its record (`SCROLLBAR`, 53): `scrollbar-width: none` or a
  `::-webkit-scrollbar` that is not drawn hides them (the box still scrolls), `thin` and `scrollbar-color` restyle the
  look, and `::-webkit-scrollbar-thumb` gives a bar of the page's own (`ScrollbarStyle::styled`).
- **Text**: selection as Blink places it (`selection`) and field editing (`field`).
- **States and cursors**: `:hover`, `:active`, `:focus`, `:focus-visible`, `:focus-within` from the precomputed
  patches, and the CSS cursor. The cursor follows the page where the pointer rests, as Chromium's
  (`EventHandler::ScheduleCursorUpdate` after `LayoutObject::StyleDidChange`): a state rule's cursor, over its
  element's text too (the compiler gives a state's cursor to the texts it inherits to), and one a script gives by an
  inline style, a class, a stylesheet or `pointer-events` show with no other move (`View::update_cursor`, at the end
  of each frame, hit-tests the last pointer position again when the page changed; `Page::assign` tells the core a
  node's cursor, field, `user-select` and `pointer-events`). Over an iframe of ours its page's cursor shows, as
  Chromium's `CursorManager` shows the view's under the mouse. `cursor: none` hides the pointer (a transparent cursor
  of the engine's, `frog_cursor_from_rgba`; the arrow with an engine without it). Chromium waits 50 ms; here the next
  frame.
- **Pointer lock**: `requestPointerLock` holds the system's pointer (`pointer_hold.rs`, by the engine's
  `glfw_set_cursor_captured`, the same on macOS, Windows and Linux; not tried on the last two yet): hidden and still,
  its movement alone goes to the page, without end, as `movementX`/`movementY` in the page's pixels
  (`lilyframe-host/src/pointer_lock.rs`). Every press, move and wheel is the locking page's then, whatever is under the
  pointer: title bar, inspector and iframes hear none. `exitPointerLock`, Escape, another window coming forward or the
  page going gives it back, and the page hears `pointerlockchange`. An iframe's page can hold it; one with a `sandbox`
  cannot (its record does not keep `allow-pointer-lock`). A page host (`--view-out`) and the processor's loop
  (`cpu.rs`) do not hold it: the page has its events, the pointer stays the system's.
- **Keyboard and links**: Tab, Enter and Space, `#id` links, Ctrl+A and Ctrl+C, the caret's blink at the system's rate.

What `froglight` does:

- loads `Engine.dll` at run time (no import library) and runs everything on one thread;
- draws the list with the engine's `ui` übershader as FrogUI's UIRenderer draws it (20 floats a vertex, one upload a
  frame, one draw per run of quads sharing a texture and a clip);
- rasterizes glyphs from the engine's FreeType fonts and uploads images as engine textures;
- draws only when needed: after input or a resize, while something animates, at the caret's next blink, and twice a
  second besides; while the user drags the window's border (Windows keeps the thread in its modal loop, inside the
  poll), it lays the page out and draws it from the resize callback, so the page follows the drag instead of the last
  frame being shown stretched; between frames it waits for input (`MsgWaitForMultipleObjectsEx`) and gives the working set back
  after two quiet seconds.

## The bundle (`.lfb`, format 13)

All numbers are little-endian. A file is:

- the magic `LFBUNDLE`, then the version (u32, 13: the core's style, 936 bytes at document ABI 40 (904 before ABI 38,
  read zero-extended), its transformation at 824, its text-indent at 904, word spacing at 920, font-kerning at 928; a text style's font size a double, fractional as CSS computes it; a replaced element's natural size, tag 28;
  align normal as at ABI 24; a gauge, tag 29; a list box's choice, tag 30, and since 9 a checkbox's, radio button's and
  drop-down list's; an iframe, tag 31; a radio button's group, tag 32, and a label's `for`, tag 33, since 9; an
  element's transitions, tag 34, and animations, tag 35, since 10, with their lengths since 11 and their fonts since 12;
  an element's group opacity, tag 36, and a text leaf's fixed line height (FLAGS 16) since 12; every background layer
  chained since 13; FrogLight reads 6 to 13
  (an animation record of 11 read with its kinds renumbered, of 10 without lengths), the 784-byte styles of 6
  and 7 and the 824-byte ones of 8 and 9 zero-extended), then a reserved u32;
- sections up to `END\0`. Each section is a 4-byte tag, a reserved u32, a u64 length, then its bytes. A reader skips
  any section it does not know.

A string is an i32 UTF-8 length followed by its bytes.

| Section | Contents |
|---|---|
| `META` | Key/value strings: `viewport.width`, `viewport.height`, `selection.*`, `states`, `site`, `page`, `platform`, `scroll`, `wheel.*`. |
| `SBAR` | The window's scrollbar style, the page's own colours merged in (`LilyScrollbarStyle`). |
| `FACE` | (face, font file) pairs; the first is the page's own font, face "". In a package, a font that is not at the same path on every machine has the name `lily-face:` and what it is in place of a path ("What a package says of its maker"). |
| `NODE` | The nodes in pre-order (the core's insertion order): i32 parent (-1 for the root), then a record. |
| `STAT` | The states: deltas, then four per-node maps (hover, active, focus visible, focus hidden), each giving a delta's index or -1. |
| `MDIA` | Window-width ranges (from, to), each with its patches packed apart with zlib. |
| `IMGS` | Images by address: RGBA decoded and bled as `LilyImages` decodes them, packed with zlib. An SVG is stored at its natural size, and at `address|WxH` for each size it is shown at in the compiled viewport. |
| `JSBC` | The scripts' QuickJS bytecode. |
| `DOMS` | The page's DOM for its scripts: its URL, the JS bridge's `__lily_load` NODE tree (JSON), (element id, node index) pairs, and its `<script src>` texts by `src` (the site's own files). |

More detail on the record-based sections:

- **Records.** A record is a u16 property count, then for each property a u16 tag, a u32 length and its bytes. The
  tags are listed in `page::prop`: the core's 768-byte style (document ABI 17), the text and its style, the strut,
  flags, the cursor, a field, a control, the tab index, an outline, a grid, borders by side, images, radii in percent,
  hover and pressed colours, a counter, the name, the tag, the label, the link, the z-index, the selection colours, a
  video, a replaced element's natural size (two doubles), a gauge (value, minimum, maximum, low, high, optimum,
  indeterminate, a colour well's colour), a list box's, option's, checkbox's, radio button's or drop-down list's choice
  (chosen or checked, disabled, multiple, the list's text colour), an iframe (`page::Iframe`, the C# `LilyIframe`: a byte saying which of src, the site's file it names, the
  web address it names, srcdoc, name, title, and a web view's two delays follow; a byte of flags: scripts allowed,
  scrolling="no", loading="lazy", data-lily-webview, kept alive; then those strings and doubles), a radio button's
  group and a label's `for` (UTF-8, `page::FormLink`), an element's transitions (a count, then each a property, its
  duration and delay in milliseconds and a timing function: a byte 0 linear and its points, 1 cubic-bezier and its four
  numbers, 2 steps and their count and position) and its animations (a byte saying whether its own opacity follows, it,
  a count, then each its name, duration, delay, iterations, direction, fill, paused, the fields its keyframes give, the
  lengths they move since 11 (an i32 count, then each kind as a byte: `lilyframe_compiler::motion::length`, numbered as
  the C# `LilyTransitionRunner.Kind`: width 8 to the bottom-left radius 35 since 12, 4 to 31 in 11), and its keyframes:
  offset, background, border and text colours, the ten numbers of the transformation, opacity, timing function, since
  11 its lengths (an i32 count, then each unit and value, in the order of the kinds, or none), and since 12 its font (a
  byte, then its size, line height as a multiple of it, and letter spacing)), an element's group opacity (a double).
  An image record (a picture, a background) is its address (a gradient's is `lily-gradient:` and its normalized text),
  whether it is a background, its size, position and repeat, its alpha, and since 13 a byte saying whether the layer
  under it follows, then it.
  An element's box-shadow (BOX_SHADOW, 50) is a byte, how many shadows (255 at most), then each, the first on top: its
  offsets x and y, its blur radius and its spread (doubles, CSS pixels), its colour (a u32, straight 0xRRGGBBAA,
  currentcolor resolved) and a byte, 1 for an inset shadow; both writers write it after DATE_INPUT.
  A state whose only change is an element's animations has its delta too (the bundle writer goes by the nodes patched).
- **Form controls** (format 6, as the C# host since lf-lily-desktop-host 46cc14d1): a list box's options are rows of
  boxes and texts in the records (a chosen one white on #767676); a click chooses one (Ctrl adds or takes one away in a
  multiple list), the arrows move the choice while it has the focus. A slider, a colour well, a progress bar and a meter
  are drawn from their gauge as Edge 158 draws them (an 8 px round track, its fill by value or a meter's region, a
  slider's thumb, a colour well's swatch); a drop-down list's face and frame are a control's.
  A slider follows the pointer and the keys (its gauge's `low` and `high` are its step, 0 for any value, and where its
  steps start from): where a page's scripts run, its DOM moves it as the default action of the mouse's and the keys'
  events, and asks the host where the pointer is on its track (`slider`); elsewhere the view does, a Froglet page hearing
  `input` at each value and `change` at the release.
- **Replaced elements** (format 5, as the C# host since lf-lily-desktop-host a4babebe): an image, a canvas, an inline
  svg or an iframe with a natural size is a leaf the core measures (`LF_UI_CONTENT_MEASURED`, its content a key per
  natural width, height and ratio, its text fields zero); the host answers the core's measure requests as the C#
  `NaturalSizes.Answer`: a side the core fixed gives the other by the ratio (none: the natural length), both fixed as
  given, none the natural size.
- **Big pages**: a document holds up to 2^20 nodes; the page is inserted in preorder batches of at most 10,000
  operations, a parent from an earlier batch named by its id.
- **States.** A delta is a list of (node, record) entries: what the state patches, as the C# compiler's own
  restyling computes it (`ILilyStates.Patched`), from rest.
- **Combining states.** The host applies, from rest, the width variant, then hover, then active, then focus.
  Properties combine one by one, and style fields one by one (`style::Style::copy_fields`). Where two states change
  the same property, the later one wins: an approximation of the cascade for rules that combine states, such as
  `:hover:focus`.
- **Width variants.** A range starts exactly where a media condition flips. A page sized in viewport units changes at
  every pixel, so it is sampled besides: every 10 px from 320 to 2560 px, and every 40 px elsewhere.
- **Bytecode.** `JSBC` holds an i32 count, then for each script a u64 source hash (`lfjs_source_hash`), an i32 length
  and the JS bridge's envelope verbatim (`lilyframe_jsbridge.h`: the 48-byte LFJSBC header, then the payload). Only the
  envelopes the site's own build wrote into `<site>/.lily/bytecode` go in, each checked twice:
  - **When written**: the magic, the version, the payload's length and FNV-1a 64 hash, and a file name equal to the
    source hash.
  - **When read**: the same checks again (`bytecode::Bytecode::parse`).

  A host passes `Bytecode::for_source(source)` to `lfjs_load_bytecode` before running that source. QuickJS's
  bytecode reader is not safe against hostile input, so nothing from the network is ever loaded.

## Scripts

The DOM's host questions FrogLight answers include `layout` (the JS bridge since lily/jsbridge 5cbc375): a node's boxes
as the core reads them (document ABI 26, `lf_ui_document_read_boxes`) for offset*, offsetParent, client* and scroll*,
as 26 numbers (`[]` for an element without a box), the root standing for itself as an offset parent.

`alert`, `confirm` and `prompt` show a box of the system's (AppKit's, Windows' own, zenity's or kdialog's), titled as the
page, or as its site for a page of the web; the script waits for the answer, and that time is not counted in the time it
may run. Where nobody can answer (`--capture`, `--hidden`, `--exit-after`, a test, Linux without zenity or kdialog) the
question is said in the console, and answered as if closed. An iframe with a `sandbox`, or from another site, shows none, nor
does a page being left (`beforeunload`, `pagehide`, `unload`).

A form is checked before it is sent, as HTML says (`required`, `type`, `pattern`, `min`, `max`, `step`, `minlength`,
`maxlength`, `setCustomValidity`; `novalidate` and `formnovalidate` turn it off): the first wrong field gets the focus and
a message under it, in English or in French as the system is, and `:invalid`, `matches` and `validity` say the same thing. A
right one opens the page its `action` names: with `method=get` its data is in the address (`two.html?mail=…`); a `post` to
a page of the site opens it without its data, as a browser does with a file, and a `post` to the web is refused from a page
of the disk, with a console warning.

`<input type="file">` opens the system's dialog on the user's click, on its label's, and on a script's `click()` or
`showPicker()` within a click (`accept`, `multiple`, `webkitdirectory`), and shows the file's name or how many there are. The page is
given the files' names, sizes, types and dates, never where they are; a file's bytes are read from the disk each time they
are asked for, and refused (`NotReadableError`) once it has changed since it was chosen.

A bundle compiled from HTML carries the page's DOM (`DOMS`). A page that cannot run a script (no `script` element,
no `on…` handler attribute) gets no JS world as it opens: its DOM and bytecode are given back at once. It answers
its presses itself where it can (`lilyframe-compiler/src/press.rs`, `lilyframe-host/src/ticks.rs`): a checkbox, a radio
button or their label, drawn or hidden, is ticked in the DOM its states keep, and `:checked`, `:has(:checked)` and
`:user-valid` follow in place; a press nobody listens to (a button outside a form, a `tabindex`, a disabled control) asks
for nothing. Its world is made at its user's first gesture that needs one (`Reopen::wakes`: a press on a link, a list, a
field, a `summary`, a popover's or a form's button, Tab, a key for what has the focus), from the page shown, neither read
nor compiled again, told what was ticked, then given that gesture: links, lists, `details`, popovers and forms work as in a
page with scripts. Three kinds of page still go the old way for a tick: one with a declarative shadow root and a large one
with parts asleep (`LiveStates::holds_all`) have their world, their file read and compiled again; a bundle (`.lfb`), which
keeps no DOM here, has its world alone. A page that is only read pays nothing (measured on 2026-12-28 on a page of 33
nodes: 106 MB of working set before and after this change, 132 MB once a control was used, as with an empty script). Two
kinds of page without a script have a world from the start: one whose animations follow a scroll (`animation-timeline`),
and one opened at a fragment (`page.html#part`). Otherwise FrogLight loads
the JS bridge (`lilyframe_jsbridge.dll`,
ABI `lfjs_*`: QuickJS-ng and the emulated DOM) at run time; it is an optional module, and nothing is linked at build
time. Where it comes from:

- **A project** (`project.pad` or `froglet.fletproj` at or above `--project <folder>`): only what the project lists
  and has installed is turned on. `frog add lilyframe.jsbridge` puts the package in
  `.frog/packages/lilyframe.jsbridge/`; FrogLight reads what `frog install` resolved, never `project.pad` itself: the
  packages the project requires (`frog.lock`) and this platform's library of each (`.frog/native/index.json`), loaded
  from the package's folder. A `froglet.fletproj` project (the line format, while frog keeps the old names as
  aliases) lists `dependency lilyframe_jsbridge`, and the package's own manifest has a
  `native lilyframe_jsbridge <rid> <path>` line. Both manifests in one folder: the modules are `project.pad`'s, with a
  warning; a package listed under both names is taken under `lilyframe.jsbridge`, with a warning. The bridge built on
  V8, `lilyframe.jsbridge_v8`, on JavaScriptCore, `lilyframe.jsbridge_jsc` (its package ships WebKit's
  JavaScriptCore.dll and ICU beside the bridge or in a `jsc` folder), or on Static Hermes, `lilyframe.jsbridge_hermes`
  (the same C API and library name), is taken the same way instead; a project that lists two bridges is refused at
  start with an error naming them, never given one of them. Not listed: the
  scripts do not run (`scripts: … need the JS bridge (frog add lilyframe.jsbridge)`). Listed but not installed, or a
  package without this platform's library: a warning. The `capability` and `blackbox` lines are read from
  `froglet.fletproj` only, which `project.pad` has no form for yet. Shared code: `lilyframe_host::project`.
- **No project**: `FROG_JSBRIDGE`, beside the executable, then the bridge's own build.

Checked with the real `frog publish` (a folder registry), `frog add` and `frog remove` on a sample project: the
script runs from the package's library after `frog add`, not before nor after `frog remove`.

**What scripts change, with `--site`** (the page compiled in the process, `live.rs`):

- **The site's bytecode.** A script `script.load` reads from the site (a `<script src>`, a module) whose envelope its
  build wrote (`<site>/.lily/bytecode/`) is answered with the envelope's marker, the envelope given to the world by
  file before the answer (`scripts::take_bytecode_files`, `lfjs_load_bytecode_file`): it runs unparsed, its text never
  read. VS Code's 21.7 MB workbench was parsed at every start before (about 100 MB more at its peak).
- **Stylesheets parsed once.** Each compilation after the scripts' changes starts from the last one's stylesheets
  (`CompileOptions::cascade_seed`, `cascade::CascadeSeed`): the ones added the same, in the same order from the first,
  keep their rules and indexes (shared, not copied); a stylesheet changed or added re-parses only from there. On the
  workbench (1.8 MB of CSS, 16,000 rules) a compilation takes 110-200 ms instead of 250-340, and 5-15 MB more while it
  runs instead of 35-55. The records are those of a page compiled from scratch.
- **Every change compiled into the page in place** (the page is never compiled again for its scripts). `LiveSite`
  notes what each batch changed (`DomChanges`: the elements whose children changed, whose attributes changed, whether a
  style sheet did); `LiveStates::restructure` compiles that into the page's tree (`CompiledPage::restructure`, the
  compilation kept for any page with scripts):
  - what a change can reach is built again in the page's states: each changed element's nearest element with a node,
    what is under it and its next siblings' subtrees (a style sheet changed: the cascade made again from the seed, the
    whole document);
  - the fresh nodes are reconciled with the tree's: an element's node by its element, a text or a generated or
    anonymous box by its place between elements; one that corresponds keeps its id and takes the fresh content whole,
    a new one is adopted with what is under it, one that no longer corresponds is taken out; the tree is compacted
    once it carries too many unused nodes;
  - `View::rebase` numbers the page's nodes again in pre-order (`Page::rebase`: a kept node moved to its new place with
    what the host keeps in it, a new or changed one made from its record) and tells the core's document
    (`Document::rebase`: `OP_REMOVE_SUBTREE` for each subtree taken out, `OP_INSERT` for the new nodes in pre-order,
    each before the next kept sibling, fonts made for new faces and characters, the changed nodes sent again whole);
    what the view keeps by node follows its node (fields, iframes, hover and press, transitions and animations; the
    selection goes).
  When it cannot be done (the root element replaced, the html element's or the body's overflow or background, the
  viewport's, changed, a kept node under a new one): the page compiled again, as before. Checked against the same DOM
  compiled again: `lilyframe-compiler/tests/incremental.rs` (records, node for node: attributes, displays, positions,
  generated boxes, nodes inserted, removed and moved, texts, style sheets added, changed and removed, 60 changes in a
  row) and `lilyframe-host/tests/structure.rs` (the host's page node for node, and the same draw list).
- `FROG_TRACE_COMPILES=1` prints each batch's kinds of change, how long compiling it in place took (the compiler's part
  apart), how many nodes are new and sent again, the process's private bytes; and, when a page is compiled again, why.

## A page that fails

A panic in the work on a page's content (its opening, its scripts' changes compiled, its styles, its layout, its
drawing, the input it is given) ends that page, not the program (`lilyframe-host/src/failed.rs`). The page's view, half
changed perhaps, is dropped with its scripts and their world, and never shown again. "This page has stopped working." is
shown in its place, the window's title, title bar and zoom kept, until something loads a page there: a reload, `--watch`
at its next change, the main process of an Electron app. Nothing is loaded again by itself; if the page shown instead
fails too, nothing is drawn any more, and a third failure is not a page's and ends the program. The black box report is
written as for any panic.

- **Under a script**: a panic in a function of the DOM is an error of the script's (the bridge's README); one in the
  page's own compilation or layout, asked by the script (`offsetHeight`), lets the script go on, and its turn is the
  page's last.
- **What goes with it**: its iframes, which are laid out in its document, as an iframe of the same process goes with its
  page in Chromium. A `WebContentsView`'s page drawn in its window's process fails alone.
- **Who is told**: the main process of an Electron app, by `render-process-gone` ([electron-compat](electron-compat.md)).
- **Not covered**: the inspector's own UI; the program's work outside a page (its window, its menus, its network
  threads). A capture, a test, `--bench` and `--batch` still end at the first panic: what they would say after it is
  worth nothing.
- **A test asks for one** with `LILYFRAME_FAULT="<stage> <after> <times>"` (`opening`, `recompile`, `restyle`, `layout`,
  `frame`), which only a build with debug assertions knows (`native/froglight/tests/failed_page.rs`,
  `lilyframe-host/src/failed_tests.rs`).
- **The other programs**: a host of the C ABI (`lfh_*`) is told `LFH_PANIC` and its view takes no more calls;
  `unbound-browser` runs the compiler as WebAssembly, where a trap fails that page only; `unbound-cef` and
  `unbound-webview2` show their pages through FrogLight, which goes on, and do not tell the app
  ([cef-runtime](cef-runtime.md), [webview2-runtime](webview2-runtime.md)).

## The web view (`frog add lilyframe.webview`)

`froglight/src/webview.rs` loads `lilyframe_webview.dll` (ABI `lfwv_*`, with WebView2Loader.dll beside it) the same way:
the project's package (`native lilyframe_webview <rid> <path>`), else `FROG_WEBVIEW` or beside froglight without a project.
It shows what the C# host gives its web view: `<iframe data-lily-webview>` (its `srcdoc` as HTML, its `src` as a site
file) and iframes whose `src` is a web address; an iframe of our own site without the attribute is not its (FrogLight
shows those natively: next section). A view starts the first time its iframe is drawn (`lfwv_view_new`, `resize`, then `load`).

- **Drawing**: `Host::frame_texture(node, content box, scale)`, asked by `View::paint_fill` for an iframe node: its newest
  picture (`lfwv_view_frame`, straight RGBA) uploaded as a texture and drawn in the content box in the page's painting
  order. The hook is generic: a nested view of our own pages can draw through it too.
- **Pointer**: `Host::frame_pointer`, asked by `View::pointer` over an iframe node: moves, presses, releases and the
  wheel (100 CSS pixels a notch, as Chromium on Windows), in CSS pixels from the content box. Keys are not given yet.
- **Frames and captures**: frames keep being drawn while a view may still repaint (`lfwv_view_animating`); scripted
  steps and `--capture` wait for each started view's page and first picture (up to 15 s), and a capture for the views
  to repaint after the last step (up to 3 s).
- **Which iframes**: each node's IFRAME record (`page.nodes[n].iframe`, bundle format 7), read again each time the page
  is compiled again (`View::page_serial`), so iframes a script adds, repoints or removes are followed. The source as the
  C# `LilyWebSource.FromIframe` takes it: the `srcdoc`, else the site's file, else the web address. A view whose iframe
  only moved to another node (a script put something before it) keeps its page, unreloaded, as Edge does; one repointed
  or removed ends. The module is loaded the first time a page has a web view iframe. A format 6 bundle has no IFRAME
  record: its iframes are not shown by the web view (compile it again).

Checked: a page with a `srcdoc` and a site-file web view iframe, 100.0000 % of the pixels as Edge 158; after a click in
one (its page turns blue), 100.0000 %; a page whose script, on a click, puts a node before its iframes, repoints one,
removes one and adds one, after a click in the first (kept blue, unreloaded), 100.0000 % (48.6 % against the page before
the script); the real `frog add lilyframe.webview` / `frog remove` turn it on and off.

## An address opened in the user's browser, by a native page

A native page's links go to its logic alone. `send("window", "{\"do\":\"open\",\"url\":\"https://example.com/\"}")` opens an
address in the user's own browser: `http` and `https` alone, no user name in it, 2,048 characters at most, within the 5 seconds
after a press or a key, one address for each. Anything else is dropped. (`{"do":"star","url":…}` on `sites` is the same.) A
page of the web shown by `web-views` has no such channel. Test: `froglight/tests/opens.py`, which opens no browser.

## Pages of the web in a native page's window (`--grant web-views`)

macOS on Apple's processors, and a FrogLight built with `--features web-views` (off by default: an application that shows
none carries none of it). The page's Froglet logic says where they stand, and FrogLight shows them over the page:

```
send("sites", "{\"do\":\"stand\",\"list\":[{\"id\":1,\"url\":\"https://example.com/\",\"x\":40,\"y\":60,\"w\":800,\"h\":600}]}");
onMessage(fun(channel: String, payload: String) { if (channel == "sites") { ... } });
```

| The page sends (`do`) | |
|---|---|
| `stand` | `list`, the furthest first, 16 at most: `{id, url, x, y, w, h, turn, seen, round}`, in the page's points. `turn`: the 16 numbers of a CSS matrix3d about its centre; a page that is turned takes no pointer. `seen`: its opacity, 0 to 1. `round`: its corners. One named for the first time is opened at `url` |
| `go` | `{id, url}` |
| `back`, `ahead`, `again` | `{id}` |
| `shut`, `away` | `{id}`; all of them |
| `whole` | the text of the field the user is in is selected |

It hears `{id, url, title, back, ahead}` with `busy`, `failed`, `focus` or `compiled: {from, reused, total, ms}` when they change.

Each is a process of its own, this same program started again behind a wall (`lilyframe-embed/src/web/page-host.sb`): no network,
no file but its own folder, no other program, nothing of the application's page. FrogLight asks the web for it, by the rules
of `lilyframe-embed` (`docs/embedding.md`): the document that asks is the library's own record, its Content-Security-Policy
holds for each request and each address it is sent on to, cookies and storage are in memory for as long as the page stands.
Refused, whatever the page asks: this machine and the local network, the clipboard, files to keep, permissions, other
programs. Links that would open a window open in place. `--web-views-near` lets a test reach its own server, with `--site`
only.

An iframe of another site is in the process of the page around it: a page that takes its process over can speak as that frame,
with its cookies.

Not judged: a policy written in the document (`<meta http-equiv>`), a nonce or a hash, a form sent with GET. Test:
`froglight/tests/web_views.py`, against a server on this machine.

## Transforms, transitions and animations

As the C# host since 4e8b440d, e9973449, 421d29ed, 1a33e6d0, 0693f6fb, f8936d9f and d3bc279a (document ABI 37):

- **Transforms**: the compiler folds `transform`, `translate`, `rotate`, `scale` and `transform-origin` into the core's
  ten numbers (`compiler::transform`, the C# `CssTransform`: percentages as terms of the border box, 3D flattened); the
  core draws a box that only moves and scales along the axes through it (its text at its drawn size, `PaintCommand::font_size`:
  the host rasterizes it there); a rotation, a skew or a flip comes as `PAINT_PUSH_TRANSFORM` (its matrix in the radii
  and the rectangle's position) before the box's commands, laid out, and `PAINT_POP_TRANSFORM` after what is inside it. So
  does a scale that is not the same both ways, where there is a text in the box: a text has one size, its letters' height, and
  is squashed by the matrix (`UiDocument::is_mapped`).
  The paint order pushes it before everything of the context and pops it after its layers; the view pushes the matrix
  on the draw list (`DrawList::push_matrix`, composed with those around it, clips as their transformed bounds), draws
  everything inside it (no culling, no snapping), and a turned text off the grid at twice its size when the engine draws
  text corrected (`FROG_TEXT_RENDERING=edge`, Edge's weight), three times otherwise (`LILY_TURNED_TEXT_SCALE`
  overrides). A turned image is nine quads, its outer ring fading over one device pixel. The renderer
  draws a run of quads through its matrix by giving the Frame block the projection times the matrix (in physical pixels),
  the quads in their own space (their rounded corners, textures and antialiasing turned with them, a rounded quad
  grown by 1.5 px so that its edges antialias): no new shader. A transformed box is painted as a positioned one.
  Hit-testing reads the untransformed boxes, as the C# host's.
- **Group opacity** (CSS Color 4 §4, the C# host's b2bd4e11): an element of opacity under 1, or whose opacity an
  animation moves, is compiled at opacity 1, everything inside it unfaded, its opacity on its node
  (`page::Node::group_opacity`). It is a stacking context, painted as if positioned at z-index 0, its commands between
  a layer's push and pop (`paint_order::Step::layer`, `DrawList::push_layer`). The renderer draws a layer whose items
  overlap into a render target of its own (blend mode 12: the colour as usual, the alpha as coverage), then lays it
  over what is under it premultiplied at its alpha (mode 4); a layer whose items do not overlap gets its alpha folded
  into them, an empty or invisible one is not drawn, and an engine without render targets folds every layer
  (`FROG_UI_LAYER_TRACE=1` prints the decisions). Another node's drawing inside a positioned context's run is drawn
  before the context, outside its transformation and its layer. The composite quad is drawn in shader mode 6 (a
  premultiplied picture, texture × colour as it is; engine f684537, the C# host's 2ff21a71): in mode 0, text drawn as
  Edge (ui_lcd.frag) premultiplied the layer's colour again, a card at opacity 0.4 coming out at 0.16.
- **Line heights as lengths** (the C# host's 529e75d5): a box or a text whose line height the page gave as a length
  (the compiler's `line_height_unit` Length) is sent to the core as a length (ratio × font size, LF_UI_LINE_HEIGHT_LENGTH,
  `Document::style_of`), which the core rounds to 1/64 px as Chromium; a <br>'s strut too.
- **Text decorations** (the C# host's e44dbf9b): underline, overline and line-through, placed as Edge 158 places them
  (`View::paint_glyphs`): with s the size, t = max(1, s/10), a thickness of max(1, ⌊t⌋) and a the document font's
  ascent rounded (`Document::ascent_of`), the underline's top at the baseline + ⌈t/2⌉, the overline's at the baseline
  − a − the thickness, the line-through's at round(baseline − a/3 − t/2); the underline and the overline leave a gap
  where a glyph's box crosses them, the thickness on each side (skip-ink, `skipping_ink`); in the text style's
  `decoration_rgba` (bundle prop DECORATION_RGBA 39) when not 0, else the text's colour.
- **Arabic shaping** (the C# host's 365e63fc): the compiler gives a text leaf's Arabic letters their contextual
  presentation forms (`lilyframe_compiler::arabic`), so the text drawn a character at a time joins; a text a script
  changes in place is shaped the same (`Scripts::in_place`). Still in logical order (the core's bidi will order it).
- **Boxes of the page that scroll** (overflow auto or scroll; the C# host's 90a02fdd): the wheel over one moves the
  innermost under the pointer that can still go that way (`View::box_wheel`: a notch as the window's, from its
  scrollport's height; a precise scroll's pixels; the sideways wheel too), then the next one out and the page (scroll
  chaining, as Chromium; a precise gesture latched to the window stays there). It goes through the core's offsets
  (`Document::scroll` and `scroll_state`, document ABI 18): the display list is read again although the document's
  revision stays, and what was made from it (the paint plan while the list keeps its shape, the text's lines) follows
  the reads (`Document::paint_read`), not the revision. Its bars are drawn in the window's style in its scrollport right
  after its content (at its POP_CLIP: over its content, under what follows; `View::paint_box_bars`), and the pointer
  drags their thumbs, presses their arrows (a step) and tracks (a page of the box), lights them and leaves the page's
  hover (`box_bar_pointer`). The arrows, Page Up and Down, Home and End move the innermost box that scrolls around the
  node last pressed (or the focused one after Tab) before the page (`box_key`, the C# host's b81b94c1: Chromium scrolls
  the scroller of the last click). An auto box takes no gutter yet (the core reserves one only for scroll): its bar lies over
  its content's edge, as in the C# host. Hit-testing reads the scene, which keeps a scrolled box's content where it is
  laid out (both hosts).
- **List markers** (the C# host's cb1285f7): the compiler puts a list item's marker in its first line (a node named
  "::marker": a disc, circle or square as a shape, a number or a string as text); the view leaves a marker's fills and
  borders unsnapped (`View::frame`), a circle's ring then stroked half a pixel off the grid about its square's edge,
  as Chromium.
- **background-clip** (the C# host's 89a4d633, bundle prop BACKGROUND_CLIP 38): a padding-box background is filled inside
  the border box less its border widths, a content-box one less its pixel paddings too (a percentage counts 0); the
  fill's corners are the outer radius less the larger of the left and top borders; the background images are drawn in
  a clip of that box (`View::clip_background`).
- **Blur and drop shadows** (the C# host's d44241af, engine mode 8: `engine_ui_shader_modes` 9 or more): a layer whose
  filter has a blur or a shadow (bundle FILTER_STEPS 40, `page::Node::filter` a `NodeFilter`) is drawn into a target grown
  by how far the filter reaches (3σ a blur, plus the offset a shadow, scaled by the window and the layer's matrix;
  bounded to the window plus that reach) with two more targets; its items in the clip it was opened in are drawn
  unclipped. Each step is a pass from one target into another (`write_filter_steps`): a colour matrix in mode 7, a blur
  two mode 8 passes (across, then down), a shadow those, tinted and offset by whole pixels, then the picture over it in
  mode 6; the last picture laid over what is under it at the layer's alpha (through the last matrix when the list ends
  with one), within the clip it was opened in. On an older engine only the colour matrices are drawn.
- **Grayscale text in filtered layers** (the C# host's e7a4bfaa, engine e3f6690): inside a layer pushed with a filter (an
  empty one included: `DrawList::in_filtered_layer`) a face drawn corrected gives its grayscale glyphs
  (`Host::place_glyph_variant`, FrogLight's EngineHost over `font_get_glyph_info_variant`); a folded glyph keeps its
  colour before the filter in its halo slot (its coverage table); a filtered layer whose items overlap takes a target even
  at full alpha. A filter of brightness(1) or opacity() alone writes nothing in the bundle: its text stays subpixel there.
- **text-shadow** (the C# host's bc2aa088, bundle prop TEXT_SHADOW 42): drawn under a text's glyphs and lines, the first
  shadow on top, the text then drawn over them as it is (`View::paint_glyphs` keeps its glyphs and lines for after): a
  shadow without a blur is the glyphs and lines again in its colour, moved; with one, their silhouette (grayscale
  glyphs, opaque) goes into a layer whose filter is the text shadows (`FilterOpKind::TextShadow` steps: each the same
  picture's silhouette blurred, tinted and moved into the third target, the picture not laid over them); on a renderer
  that cannot blur (`Host::blurs_layers`), the sharp ones only.
- **box-shadow** (the C# host's LilyShadowPainter, bundle prop BOX_SHADOW 50, both writers since `lily/host-paint`,
  plan §2.3b H4.2): `lilyframe-host/src/shadow.rs`, the C# arithmetic in single precision in the same order, so both hosts
  upload the same textures. An outer shadow (the last first, the first on top, under the box's background) is the
  border box moved by its offsets and grown by its spread, its radius grown with it, blurred by a Gaussian of half its
  blur radius: one white texture per size, corner, deviation and margin (`Textures::texture` keys `box-shadow:…`), no
  larger than its corners need, laid in nine slices whose middle stretches; without a blur, the moved rectangle. An
  inset shadow (over the background and images, under the border) is the padding box less a hole (moved by the offsets,
  shrunk by the spread), blurred, cut to the padding box's rounded shape. Unlike the C# host, an outer shadow is left
  out of its border box when the box's background colour is not opaque (transparent, translucent), as Blink decides it
  (by the colour alone: an opaque background clipped to its padding keeps the shadow under a translucent border, as Edge
  158 draws Bootstrap's menus): its slices cut around the box (`shadow::around`; a rounded corner's square
  kept, a few pixels inside its curve). A box with shadows is culled 256 px out of the window, as the C# host's.
- **mask-image** (the C# host's 188d523e, bundle prop MASK 41): a node with a mask (not a control, not text-clipped) is
  drawn in a mask layer: its mask's picture in white, its alpha the coverage (the image store's `|mask` keys: a raster,
  an SVG or a gradient whitened, cached apart), then its background (colour and images) multiplied by it
  (`View::paint_image_list` with `mask`). A raster mask is not in the C# bundle (its ImagesOf leaves masks out), and
  `--site` decodes no rasters: SVG and gradient masks are drawn.
- **background-clip: text** (the C# host's 3fd9d1de): a mask layer (`DrawList::push_mask_layer`, `begin_masked_content`):
  the glyphs of the element's text and its descendants' in white, grayscale, with the black text's table
  (`View::paint_text_mask`), then its background multiplied by them (engine blend mode 2), composed in mode 6. Text of
  alpha 1 there is drawn only as the mask (`clip_text_only`).
- **Filters** (CSS filter's colour functions, the C# host's 5e096178): the compiler makes an element's invert, brightness,
  contrast, grayscale, sepia, saturate and hue-rotate one colour matrix (`page::Node::filter`, bundle prop FILTER 37), its
  opacity() its group opacity. A filtered element is a stacking context drawn as a layer (`Node::is_layer`,
  `DrawList::push_layer_filtered`). The renderer folds a filtered layer into its items' colours (an image's tint left as
  it is; nested ones the inner matrix first); one holding images or an inner target layer is drawn into a target
  composed through the matrix in UI shader mode 7, only when Engine.dll exports `engine_ui_shader_modes` (else folded,
  images unfiltered; `FROG_UI_FILTER_COMPOSITE=0` folds anyway); Engine.dll from FrogEngine-CPP lf-unified 80c5c81 (the
  C# host's e0eff7d7) does: lily-tests/layerfilter 100.00 % against LilyFrameDesktop as a bundle. Edge draws a filtered
  layer's text in grayscale (with opacity alone it keeps ClearType): neither host does yet. blur(), drop-shadow() and
  url() are not drawn.
- **Text spacing** (document ABIs 38 to 40, the C# host's 5c5d5bcb): text-indent on every box with a font (the
  compiler sets it on boxes; `Document::style_of` clears it on a replaced leaf and on a box sent without a strut font,
  whose text fields the core refuses), word-spacing and font-kerning on text leaves, a selection measuring a space or a
  no-break space with its word spacing (`Document::advance`). A text or strut of font size 0 is sent as it is, set in
  its face's 1 px font (`Document::key_of`, `create_font`), and its text commands draw nothing (`paint_glyphs`; drawn at
  the font's own size it showed at 1 px).
- **Transitions** (`lilyframe_host::motion::Transitions`, the C# `LilyTransitionRunner`): a change of state (or a resize)
  that gives an element's background, border or text colour, its transformation, a length, its group opacity
  (`intercept_opacity`) or a text leaf's font size, letter spacing or line height another value where its transitions
  name the property moves it there over their duration (colours in premultiplied sRGB, font sizes on quarter pixels,
  a reversed transition shortened as CSS Transitions 1 §3.1 says); `page::Changed` carries the values before the
  change. A line height given as a length keeps its pixels while the size moves, and the element's own font (its
  strut) follows its text.
- **Lengths** (the C# `LilyLengths`): sizes, padding, margins and insets side by side, gaps, border widths and corner
  radii move as the colours do (`Style::length_of`, by the core's offsets): two of one unit by number (not below zero,
  but for margins and insets), auto or pixels against a percentage at once for a transition, at halfway in keyframes.
- **Animations** (`lilyframe_host::motion::Animations`, the C# `LilyAnimationRunner`): started with the page's first
  frame, each animated element given its keyframes' values of the moment (delay, iterations, direction, fill, a text's
  font size, letter spacing and line height with its box's strut); an animated opacity moves the element's group
  opacity, its layer's alpha (nothing inside it is restyled). The last animation listed wins
  over the earlier ones of a node; an ended one filling forwards stays under the running ones; `animation-play-state:
  paused` holds an animation's time, running goes on from there. A state giving an element animations or taking them
  away (`page::Changed::animations`, a `:hover`'s) starts the new names, carries on those still listed and cancels the
  others, their values gone (`Animations::restyle`).
- **A page compiled again** (its scripts changed it, `View::adopt` from `live::recompile_into`): its transitions go
  on on their elements' new nodes (an element's text leaves by their order), and with its first frame, after its
  states, its animations carry on by element and name (started, ended-filling and done ones are not started again;
  new names start, gone ones are cancelled), then what the change restyles moves over the transitions its elements
  now have, from how the previous nodes were drawn.
- **Events** (`motion::CssEvent`, the C# `LilyCssEvent`): `animationstart`, `animationiteration` (one a frame),
  `animationend`, `animationcancel`, `transitionrun`, `transitionstart`, `transitionend`, `transitioncancel`, each
  once a frame for its element and name, with its elapsed time (a border colour's are its four longhands', a text
  colour's its element's); `View::take_css_events` gives them, and the next frame sends them to the page's scripts
  before their timers (`Scripts::css`: `__lily_event` with the class `animation` or `transition`, which the JS bridge
  makes an `AnimationEvent` or a `TransitionEvent`; `lily/jsbridge` f03c8e5 and later), an iframe's to its own.
- **Out of the window**: what they move far from the window is not sent to the core until it comes within a screen of
  it (a spinner scrolled away does not lay the page out at every frame); meanwhile the paint order reads, for a node
  that became transformed or stopped being so, what the core has (`paint_order::plan`'s `core_transformed`), so that its
  stacking contexts stay the core's: bootstrap-cheatsheet, with 16 spinners running, scrolls from rest in 4.9 MB as a
  bundle and 6.5 MB with `--site` (4.6 and 6.3 before animations ran).
- **Turning keeps the plan**: the document notes what it last sent of a box under Position (that field's members but
  the transformation's numbers, transformed or not, its z-index: `Document::same_paint_position`). A Position patch
  that keeps them neither reorders the paint nor moves a box (the C# host's a0c04e7e): the order revision and the
  geometry revision stay, so the view keeps its paint plan for a display list read again whose commands are the same
  nodes' and kinds' (`View::same_shape`), and its sticky boxes and content height. Becoming transformed, or no longer,
  still plans again. bootstrap-cheatsheet scrolled from its spinners with the pointer away: the list read 45 times in
  50 frames, the plan made once instead of 45 times (1.3-2.1 ms each: as much less on each of those frames).
  `--bench` prints both counts and the time planning took.
- **Clock**: the system's, or for a capture a 60th of a second a frame (`View::motion_virtual_clock`), as
  LilyFrameDesktop's; a capture is taken at its frame whatever transitions and animations still run. A capture's
  scripts run on that clock too (`View::script_clock`: their timers as LilyFrameDesktop's, which draws at the screen's
  rate, where FrogLight's hidden frames come much faster), and an iframe's page on its parent's (its animations,
  transitions and scripts).

Checked against LilyFrameDesktop (lf-lily-desktop-host 1a33e6d0, same Engine.dll): `lily-tests/rotate` (rotations, a rounded
bordered one, a skew, a rotation with a scale, a flip, a rotation inside a rotation, an origin at the top left) 100.00 %
in a bundle and with `--site`; `lily-tests/transforms` 100.00 % in
a bundle and with `--site`; `lily-tests/animations` at 10, 30 and 75 frames 100.00 %; `lily-tests/transitions` hovered,
at 12 and 40 frames, 99.6 % with the same colours at every pixel (the scaled border's inner edges differ: the C#
host's border drawing since 534fa760, not ported). Against lf-lily-desktop-host 0693f6fb: `lily-tests/lengths` (paused
animations of width, height, padding, margins, radii, border widths, insets and a gap) at 10 and 30 frames,
`hoverwidth` (width and padding transitioned on hover) at 10, 20 and 40 frames and `hoveranim` (an animation given by
`:hover`) at 6, 12 and 40 frames 100.00 % in a bundle and with `--site`; `cssevents` (an iframe whose script starts
a transition and an animation and logs their events) gives the same events with the same elapsed times, 100.00 % at
60 frames (at 20 the animation is a frame apart: the C# host's timers run on the system's clock). Against
lf-lily-desktop-host f8936d9f: `hoveropacity` (cards at opacity 0.4 with a box inside, an opacity animation given by
`:hover`: drawn through render targets), `fonts` (paused animations of font size, letter spacing and line heights),
`rotimg` (turned and skewed images) and the earlier pages 100.00 % in a bundle (`rotimg` 91 % with `--site`, which does
not decode raster images yet).

## Backgrounds, gradients and text

As the C# host since d3bc279a:

- **Background layers**: every layer of `background` (or `background-image` with its `-size`, `-position` and
  `-repeat` lists, the shorter ones repeated) is an image chained under the one above it (`page::Image::under`),
  painted lowest first, each with its own size, position and repeat (`View::paint_images`).
- **Gradients** (`lilyframe_compiler::gradient`, the C# `LilyGradient`): linear, radial and conic, repeating or not,
  their stops fixed up as CSS fixes them, interpolation hints as Blink approximates them, colours mixed in premultiplied
  sRGB. The compiler writes one as `lily-gradient:` and its normalized text (colours `#rrggbbaa`, lengths in px or %);
  the host draws it at the size it is shown at, a pixel for a pixel at the screen's density (a linear one along an
  axis as a strip one pixel thick, stretched), through the image store (`address|PWxPH|WxH`).
  Its colours come from a table of 8 192 exact ones over the line (exact beside a hard edge; a raster under 32 768
  pixels exact throughout), the linear loop incremental; one of 65 536 pixels or more is made on a worker thread, its
  other size drawn meanwhile (the view redraws, a capture waits). A raster's size a pixel away from the last is kept
  beside it (a scroll by a fraction of a pixel moves its snapped edges), the others let go here and on the GPU
  (`View::show_raster`, `Host::forget_image`); `LILY_GRADIENT_TRACE=1` prints each one made (the C# host's d42c1e0c).
  One of 16 384 pixels or more (`images::SETTLE_PIXELS`) already shown at another size is made at a new size once that size has been asked for 120 ms in a
  row (`images::SETTLE`): a window resized live asks for one at every frame (scalpel v3, 506 sizes: 1 534 rasters made,
  1.6 GB uploaded, a core busy; then 416 rasters of its bars, made at once), and its last size is drawn stretched until then, as it is while a worker makes one.
  `FROGLIGHT_TRACE_UPLOADS=1` prints each texture a page's image uploads, its size and key.
  fx-gradients-backgrounds scrolls with its paint at p99 7-8 ms (24-71 before), at most 39-52 ms (87-157).
- **text-overflow: ellipsis** (the C# host's 6453d461, bundle prop TEXT_OVERFLOW 47): a text leaf's line block (its nearest
  ancestor that is not an inline box) that ellipsizes and whose line (every run of the block on that baseline, read
  once a frame: `View::ellipsis_lines`) passes its content edge: the glyphs that end past the edge less the ellipsis's
  width are not drawn, and U+2026 is drawn after the last one that fits, in the block's own text's font and colour
  (`View::ellipsis_cut`, `ellipsis_block`); not in a field.
- **clip-path, backdrop-filter, mix-blend-mode** (the C# host's 9f49e900, db85b9ba, 75fb4adb, 41466609; bundle props
  CLIP_PATH 44, BACKDROP 45, BLEND 46; Engine.dll with UI shader modes 9 and 10, `engine_ui_shader_modes` 11):
  - clip-path: the shape (`lilyframe_compiler::clip_path`) rasterized as a white coverage image on the pixel grid
    (`View::paint_clip_shape`: its SVG through `svg::render`, twice its size under a million pixels and averaged, the
    last 48 kept as textures), then a mask layer holding it and an isolated layer (`DrawList::push_isolated_layer`: the
    element and all it holds, one picture) multiplied once by the mask;
  - the page's root: as soon as a backdrop or a blending layer has a target, the whole page is drawn into a target of
    the surface's size, laid down at the end;
  - backdrop-filter (`DrawList::add_backdrop`, item kind 7): the target drawn into set aside (`Batch::Suspend`), what lies
    under the box copied into the backdrop's first target, its steps applied with blurs mirrored at the box's edges
    (mode 9), its corners multiplied in, the target taken up again (`Batch::Resume`), the picture laid under the element;
  - mix-blend-mode (`DrawList::push_blend_layer`, its mode in the LayerBegin's `uv.x`): an isolated layer with a second
    target twice as wide; at its end its picture is copied to the left (through its colour matrix when it has one), what
    is under it to the right, and a mode 10 instance blends the two in place (blend mode 10: ONE, ZERO). Its text is in
    grayscale, as in a filtered layer.
- **The canvas's images** (the C# host's d3979b61): the compiler moves the body's background images to the root element
  when the root has no background (the canvas's colour is the viewport's); the view paints the root element's
  background images over the whole canvas that is seen (the window's area, moved by the sideways scroll), positioned in
  its box (`paint_image_list`'s `canvas`: it clips and bounds the repeats).
- **Dithered gradients** (the C# host's 4baaf022): drawn as Edge's GPU raster draws them
  (`Gradient::render_dithered`): each pixel's exact premultiplied colour (a linear gradient's position plus Skia's
  1e-5), plus Skia's 8×8 ordered dither (`dither_at`) at its place on the page's raster tiles, clamped to its alpha and
  cut to a half float before its byte. The tiles are those Chromium cuts a view of that size into (`raster_tiles`:
  1022×254 at 1000×600, so rows 255 and 509 start tiles and the table steps back there; `tile_coordinate`). The view
  passes each box's place on the page (`Placement`: less the view's corner and the box's scroll shift); a gradient's key
  carries its phase (`address|PWxPH|WxH|d…`: `V` or `H` and `start.next.tile` for a band, `F` for a full raster,
  `L` for a repeated tile, a picture of its own dithered from its corner). An axis-aligned background is a band of 8
  to 32 table columns (or rows) drawn in runs that each start on their table index (`add_band`); masks are not
  dithered. `LILY_GRADIENT_DITHER=0` keeps the undithered strips.
- **Sideways range**: the vertical bar's gutter counts only while the page is taller than its view, or with
  `overflow: scroll` (`View::vertical_gutter`, the C# host's 49435a85): a page as wide as its window does not scroll
  sideways by the bar's width.
- **Paint plan**: a positioned box's run that holds other boxes' commands (the core's list is not always in tree
  order) is walked command by command instead of skipped, and another box's command found in a run is left to that
  box's own context (the page draws what has no node).
- **Text**: as Edge draws it by default (the engine's `font_set_render_preset("edge")`: DirectWrite ClearType with
  Skia's gamma tables, quarter-pixel pens), unless `FROG_TEXT_RENDERING` chooses otherwise.

Checked against LilyFrameDesktop at d3bc279a (`lily/froglight-bundle`, Engine.dll from FrogEngine-CPP `lf-unified`):
`lily-tests/gradients` (linear at angles and to corners, hard stops, hints, repeating, radial, conic, layered) and the
earlier pages identical above the 15 px band where LilyFrameDesktop now draws a horizontal scrollbar (its c7bc9cb0,
not ported).

## SVG images and form controls

`lilyframe_host::svg` re-exports LilyFrame's SVG engine, the crate `native/lilyframe-svg` (its README), which the C#
host calls too, through the core's `lf_svg_*` exports: one code for both hosts. It began as the C# host's LilySvg in
Rust (FrogUI's SvgPathParser: curves in 16 segments, arcs in 6 a quarter turn; its small XML reader): paths, rectangles
(rounded too), circles, ellipses, lines, polylines, polygons; fills and strokes with their opacities, `fill-rule`,
`stroke-width` (butt caps, round joins); transforms; groups and `use`; `<style>` rules by element, class and id, and
`style` attributes; the root's `viewBox` and `preserveAspectRatio`; antialiased with five samples down each row and
exact spans across, in the C#'s arithmetic (single-precision points and transforms as System.Numerics, opacities in
double, rounding half to even), transparent pixels bled from their neighbours as `LilyImageData.Bled`. Since
`lily/svg`: linear and radial gradients, clip paths, `currentColor`, and text and tspans in the platform's fonts (on
Windows each glyph drawn by DirectWrite as Edge draws an image's text).

- **SVG images of a page compiled in the process** (`--site`, an iframe's page): read from their file or `data:` URL
  the first time (`ImageStore`), drawn at each size they are shown at; a bundle's page takes the bundle's pictures
  first and draws a size the bundle does not carry the same way.
- **Inline svgs sized by CSS** (the C# host's 0e5a24f9): an SVG with no width, height nor view box (Bootstrap's
  placeholders) is kept, 300×150 where a natural size is needed, and drawn in the box it fills, a user unit to a CSS
  pixel (`svg::render_in`: an SVG image is asked for as `address|PWxPH|WxH`, its pixels and that box); a shape's
  lengths in percent are of the viewport (SVG 2 §8.9: `<rect width="100%" height="100%">` was empty); the compiler
  resolves `var()` in an inline svg's attributes and CSS fill with the svg's custom properties. bs5-carousel 45.72 to
  97.07 % against LilyFrameDesktop with `--site`, bs4-album 73.41 to 97.42, bs5-album 76.17 to 98.76, bs5-masonry 83.60
  to 100.00.
- **Checkboxes and radio buttons** (the C# LilyTogglePainter): their SVG at rest, under the pointer or pressed, checked
  or not, disabled or not, drawn at the device's density (`Host::texture`); a click toggles a checkbox, checks a radio
  button and unchecks the others of its group, and a click on a label does it to its control (its `for`'s, else the
  one in it); a press on them, or on a label, does not start a text selection.
- **A drop-down list's chevron** (black, or grey when it is disabled), and its frame and a field's at the screen's own
  density as four crisp edges, each corner's pixel left out (the C# host's 534fa760).

Checked: the 41 SVG images LilyFrameDesktop drew into the bundles of the corpus (Wikipedia's icons, Bootstrap's data
URLs, a 1280×720 poster) drawn again here are identical byte for byte; a page of checkboxes, radio buttons (default
size, 24 px, 30×16, disabled) and drop-down lists 100.00 % against LilyFrameDesktop in a bundle and with `--site`,
and after clicks on a checkbox, a label and a radio button's label 100.00 %. With the shared engine (`lily/svg`): the 118
SVG images the C# host drew through `lf_svg_*` into five bundles (svg-features, media-svg, orig-ecommerce-cart,
bs5-heroes, tw3-saas-landing) drawn again by the linked crate are identical byte for byte (`svg_check`).

## Iframes of our own pages

An iframe whose `srcdoc` or `src` names a page of the site, or whose `src` is a `data:` URL of HTML (and without
`data-lily-webview`) is shown natively, as the C# host's `LilyFrameView.Iframes` (35aa94b7) shows it:
`lilyframe_host::frames`, shared by every host.

- **Its page**: compiled in the process by the Rust compiler for the iframe's content box (`LiveSite::open_frame`, the
  C# `LilyIframePages.Compile`): its `srcdoc` in standards mode, its addresses starting in its parent page's folder,
  else the site's file (`site::page_options`, the C# `StaticSite.Options`), else the document of a `data:text/html`
  (or `application/xhtml+xml`) src, decoded from base64 or percent-encoding, its fragment set aside, at its data:
  address (`frames::data_kind`, `LiveSite::open_data_frame`; Chromium's relative addresses there resolve to nothing,
  here in the parent page's folder; a `data:` image or text shows nothing yet), in a box that fills the frame
  (`site::viewport_root_in`: a transparent canvas unless the page has one, no scrolling with `scrolling="no"`). Where
  the site is: `View::frame_site`, from `--site`, else the bundle's `site` and `page` (LilyFrameDesktop writes them),
  else the bundle's folder.
- **Drawing**: a view of its own (`View`, nested: its own core document, scrolling and scrollbar, its fonts read once
  and shared with the page's), drawn into the page's draw list inside the content box, clipped there, where the page
  paints the iframe (the core's fill of its box). Out of the window it is not drawn.
- **Loading**: as Edge 158 (the C# `IframeLoading.Browser`): every iframe once the page is laid out, a `loading="lazy"`
  one once within 2,500 px of the window, on each side (Chromium 152's distance on a fast link, by its own table);
  none with an empty box (`display: none`).
- **Scripts**: an iframe's page runs its scripts (without a `sandbox` that forbids them) in its page's JS world when it is
  of the same origin, a realm of its own there: `parent.x`, `contentWindow.x`, `contentDocument`, `frameElement` are the
  objects themselves, both ways, and each page's changes are its own view's to show (`family.rs`, the bridge's
  `0869-pages.js`). Of another origin, it has a world of its own (`View::worlds`, FrogLight's JS bridge). They start once
  the scripts of the page around have, and have their turns after its own and before the drawing (`View::frames_turn`), drawn or
  not; their DOM changes compile their page again (`LiveSite`), as the page's own. Its `window.name` is the iframe's
  `name`. A capture waits for the iframes' timers too. An empty iframe a script writes in (`document.write`, nodes put in
  its body) shows it.
- **Which pages share a world**: those of a window whose origin, the host's word (`family::key_of`), is the same; the files
  of a site's folder are one; a `srcdoc`'s page is of the page's around it, and so are the iframes in it that show that
  origin's pages, though `about:srcdoc` names none. Not a page of an opaque origin, nor one with a power beyond a web
  page's (`Grants::powers`), which its iframes would reach through `parent`.
- **Pointer and keys**: the pointer over an iframe, or pressed in one until the release, goes to its page; its scripts
  hear it first as the window's page hears its own (`session::script_input`): its moves once a frame, what it goes
  over and leaves, the pointer events and their mouse ones, clicks, double clicks and the context menu, the button the
  DOM numbers and the modifiers held, and a press they cancel gives its view no focus and no selection; the wheel scrolls the innermost page that can scroll that way (Chromium's
  scroll chaining); a press in an iframe focuses it in the page around it, and the keys and typed characters then go
  to its page.
- **Recompiled pages**: a page compiled again (its scripts, or a resize) keeps the iframes still showing the same page
  (the same element, the C# `LilyIframe.SamePage`) with their page, scripts and scroll; the others are loaded anew.
  An iframe's page that a resize must compile again is compiled again for its new box.
- **Origins**: an iframe whose page is of another origin than the page around it (a `sandbox` without
  `allow-same-origin`, or a `data:` URL's document, whose origin is opaque, as HTML §7.1.1 gives it) and its page reach each other only as HTML's cross-origin `WindowProxy`
  and `Location`, both ways: `parent.document`, `contentWindow.document` and the like throw a `SecurityError`, and
  `contentDocument` is null. Their messages carry the sender's origin and its window as `source`, and messages waiting
  for an iframe follow it when the page's nodes move. The host tells the iframe's page (`crossOrigin` in the load);
  the bridge keeps the rules (`086-frames.js`, `09-host.js`). There is no site isolation: the iframe's world runs in
  its page's process, as every iframe here does. `tests/frame_ports.rs` checks it without any Electron layer.
  ([Electron compatibility](electron-compat.md#windows): what unbound-electron adds for a page from the web.)

Checked against LilyFrameDesktop (lf-lily-desktop-host a8137a7c, same Engine.dll, hidden captures): the `iframe` site
(7 iframes: a site file, a srcdoc, one that scrolls, one with a script, `scrolling="no"`, one nested, one hidden, one in
a line) 99.99 % in a bundle and with `--site`, after a click in the scripted one and wheel turns in three 99.99 %, the
rest being border corners and scrollbar thumb ends that differ outside iframes too; `iframe-dynamic` (a frame's
script adds, repoints and removes iframes of its own) 100.00 % (LilyFrameDesktop with `--frames 600`, its default
capture being taken before the kept iframe's interval ends); `media-video-iframe` scrolled to its iframes 98.8-99.2 %,
what is left being checkboxes, radio buttons and SVG images. The `iframe` page at rest: 4.6 MB private working set.

Then, through `lilyframe_host::scripts` (shared, behind the `JsWorld` trait a host implements):

- **After the first frame**: the DOM goes to `__lily_load`, the bundle's bytecode envelopes to `lfjs_load_bytecode`,
  then `__lily_run` runs the scripts. The load gives the colour scheme the page was compiled for (`colorScheme`: a
  `--site` page's options, else the system's; a bundle, the system's, as LilyFrameDesktop compiles one; the C# host's
  8fc8de90): `matchMedia('(prefers-color-scheme: dark)')` answers as the style sheets, and a page that picks its theme
  in script (Bootstrap's color-modes.js: bs5-album) is drawn dark on a dark system, as Edge draws it.
- **Each frame**: `__lily_pump(now)` runs the timers due, `requestAnimationFrame` among them; the window wakes when the
  next one is due.
- **Between two frames**: a timer due before the screen's next beat, or news for the scripts (the network, a worker),
  has its turn without a frame; the frame comes at the beat, which is the one of the page's animation frames
  (`Scripts::beat_after`). Timers of no delay that follow each other have a turn each millisecond.
- **A busy screen (macOS)**: a picture made while the window's three drawables are all on their way to the screen is not
  drawn, for drawing it would wait for one; the scripts and the input go on, and a picture is drawn as soon as there is
  room, or at the next beat. A thread waits for the drawable (`screen_room.rs`). After a tenth of a second without a
  picture the loop waits as it did.
- **Input**: presses and releases become `mousedown`, `mouseup` and `click` on the element under the pointer; keys
  become `keydown` and `keyup` on the focused element.
- **Host operations**: `console`, `box`, `script.load` (from the bundle), `focus` and `active` are answered.
  `fetch` gets no answer: nothing comes from the network.
- **Mutations**: a text that an element's box holds alone is changed in place. The box may hold it directly or
  through boxes of one child each, such as a button's centred block. That is the C# host's rule, which covers the
  countup.js case. Handler attributes change nothing on screen.

Everything else needs the HTML/CSS compiler, which the C# host runs again: an attribute that may restyle, an inserted
or removed element, a style sheet's text. FrogLight counts those records and reports them once. A page whose
scripts build their own interface (TodoMVC and frameworks) therefore shows only its static part until the cascade
runs without .NET. A natural base for that is the JS bridge's native DOM (`lfdom_*`: WHATWG parsing and
Selectors 4 in Rust).

## The desktop around the window (`lilyframe-host` `desktop.rs`)

What an app's page gets from the system it runs on, in Electron's shapes (an app written for Electron's `dialog`,
`shell` and `Menu` finds the same options and answers). LilyFrame has no Electron or Tauri runtime: these are its own,
handed in `lilyframe` (the global taken once, "Trust" below) to a page granted `fs`, `pty` or a plugin, or whose host
offers dialogs or a menu. An iframe's realm and a worker get none.

- **The system's open and save dialogs**: `lilyframe.dialog.showOpenDialog({properties: ['openFile' | 'openDirectory',
  'multiSelections'], title, message, buttonLabel, defaultPath})` answers `{canceled, filePaths}`,
  `showSaveDialog({…})` answers `{canceled, filePath}`; on the user's gesture only (else a `NotAllowedError`). macOS:
  `NSOpenPanel` / `NSSavePanel` on the main thread; Windows: the Common Item Dialog (`IFileOpenDialog`,
  `IFileSaveDialog`) through COM; Linux: zenity, else kdialog, started without a shell (neither installed: no
  `dialog`, the page keeps its own). What the user chooses there is granted to the page (`fs`) for the window's life,
  whatever `--folder-access`, and carried to the windows it opens. It is also kept for the app (`remembered.rs`, as a
  sandboxed macOS app keeps the bookmarks of what its open panel gave it): `chosen.txt` beside the approvals, the 32
  most recent an app (its project's folder, else its site's), granted again at its next start when they are still
  there, so a folder opened from the dialog last week (VS Code's Open Recent) is still the app's in limited access.
  Only a window the user sees keeps or reads them (a capture or a hidden run: with `LILYFRAME_CHOSEN` named only);
  deleting the file forgets them.
- **The file manager**: `lilyframe.shell.showItemInFolder(path)`, for a path the page may read: Finder's Reveal
  (`open -R`), Explorer's `/select,`, the folder in `xdg-open` on Linux.
- **New windows**: `window.open` of a page of the site, on the user's gesture (VS Code's New Window), starts another
  FrogLight beside this one, each window its own process: the same arguments with `--page` replaced, the folders
  picked in the dialogs granted again, without `--resident` and without the scripted options (`--capture`, steps,
  benches). A navigation to another page of the site restarts this FrogLight on it the same way.
- **The menu bar (macOS)**: every FrogLight window gets the system's menu bar, named after the app's manifest: the app
  menu (About, Services, Hide, Hide Others, Show All, Quit), File (Close Window), Edit (Undo, Redo, Cut, Copy, Paste,
  Paste and Match Style, Delete, Select All, which press the keys the page handles), View (zoom, full screen), Window
  (Minimize, Zoom, Bring All to Front) and Help, as Electron's default menu; AppKit adds what it adds to every app
  (AutoFill, Dictation, Emoji & Symbols) and shows the keys in the user's layout. An app
  (`--app` only) sets its own with `lilyframe.menu.setApplicationMenu(template)`: Electron's templates (`label`, `role`,
  `type: 'separator' | 'checkbox' | 'radio'`, `accelerator` such as `CmdOrCtrl+Shift+P`, `enabled`, `checked`,
  `visible`, `submenu`, `click`; the roles `appMenu`, `fileMenu`, `editMenu`, `viewMenu`, `windowMenu`, `help`,
  `services`, `hide`, `hideOthers`, `unhide`, `quit`, `minimize`, `zoom`, `front`, `togglefullscreen`, `close`, the
  edit roles and the zoom roles); a `click` is called when the user chooses the item, as the user's gesture (an item
  with an `id` and no `click` goes to `lilyframe.menu.onClick(fn)`); `registerAccelerator: false` shows the key and
  leaves it to the page (VsCompiled: VS Code's own keybindings). Windows and Linux: no `menu` (the page keeps its
  own, as VS Code's custom title bar does).
- **The page's own title bar**: on Windows, `--app` with a manifest's `display_override: ["window-controls-overlay"]`
  (the window's frame drawn by the page, the system's buttons over it, `app_window.rs`); on macOS the same: the window
  undecorated with the system's three buttons installed in the page's title bar (`window_install_system_buttons`, at
  its height), `env(titlebar-area-x)` past them (72 points), its corners rounded as the system's. FrogLight moves the
  window when the user presses a drag region (`app-region: drag`, `window_begin_drag`) and a double click there does
  what the user chose in Desktop & Dock (zoom, minimise or nothing). An engine without those exports keeps the
  system's frame.
- **The screen** (`screen.width`, `height`, `availLeft`, `availTop`, `availWidth`, `availHeight`): the one the window
  is on, as a browser tells every page, for every window: an app's (`--app`) or not, shown or hidden (a capture shows
  what the window would show on this machine), its views' pages included (an Electron window's). Pages tell a full
  screen window by it: VS Code takes a window as high as its screen (`innerHeight === screen.height`) for a full screen
  one, which hides a `classic` menu bar and the Window Controls Overlay's container. The engine's `window_get_screen`
  gives the monitor and its work area (without the menu bar, the Dock or the taskbar) in the unit of the window's size,
  points on macOS and desktop pixels on Windows, and FrogLight makes them the page's CSS pixels as it does the window's
  size (`screen.rs`: times the window's pixels per unit, over the page's pixel scale): on a 1512 by 982 points Retina
  display at 100 %, 1512 by 982, its work area below the menu bar and above the Dock; at 200 %, half that, as the
  viewport. On Windows that is the desktop pixels over the zoom. The viewport stands for the screen only when the
  engine cannot say (no such export, no monitor), and in `--batch`. Outside Windows the engine names GLFW's primary
  monitor, whichever the window is on.

## What macOS does with a text

A page's text is one to the system, as in Safari (`froglight/src/mac_text.rs`); lilyframe-host tells what is under a point
for any host (`text_at.rs`: `View::word_at`, the word, its box, its baseline, its font and the text around it;
`View::take_menu`, what a right click is on) and draws the misspelled words (`spelling.rs`).

- **The definition of a word**: a harder press, or three fingers where the user chose them, opens the system's bubble on the
  word, written as the page writes it.
- **The right click** (or Control and a click) opens the system's menu, in the user's language: look up, translate, search,
  copy, share, services and speech for the text selected, or for the word under the pointer, which it selects; in a field
  the suggestions for a misspelled word first, ignore and learn, then cut, copy, paste and select all; on a link, copy its
  address; on an image, copy it or save it. What the user chooses there is the page's own edit: its scripts hear
  `beforeinput` (`insertReplacementText`) and Command and Z undoes it. Nothing under the pointer: no menu.
- **The page decides**: `contextmenu` comes at the press, as in every browser on macOS, and `preventDefault()` keeps the menu
  closed, for a page that draws its own; `--no-context-menu` does it for a whole application.
- **Spelling**: the misspelled words of the text field the user is in are underlined, but for the one being typed, by
  `NSSpellChecker` with the user's dictionaries; `spellcheck="false"` on the field or around it stops it. A hidden window
  checks nothing unless `FROG_SPELLING=1`.
- **While the menu is open** the page waits, its timers and its animations with it.
- **Not done**: a word is underlined in fields only, not in a `contenteditable` (its menu has the suggestions), and only while
  the field has the focus; `::spelling-error` does not style the line. An Electron app (its main process has its own menu)
  and a page drawn in another process's window have none of this.
- **Windows and Linux**: nothing yet. `word_at`, `take_menu`, the underlining and the correction are the same there; what is to
  write is the menu itself and the checker (`ISpellChecker` on Windows, Hunspell or Enchant on Linux).

## The app's name, id and icon

FrogLight gives the platform three things before it opens its window:
- the app's **name**;
- its **id**;
- its **icon**.

The engine underneath is FrogEngine's (`engine_set_app_identity`, `window_set_icon_rgba`), so the platforms behave as
they do for a C# game. FrogEngine's `Docs/window-identity.md` has the details and the measurements; this section is
what FrogLight adds. The sample is [examples/AppIdentity](../examples/AppIdentity/README.md).

**Where each one comes from**, the first found winning:

| | From the options | From an Electron app | From the manifest (`--app`) | Otherwise |
|---|---|---|---|---|
| Name | `--app-name` | `app.name` | `name`, else `short_name` | none: "FrogLight" in the macOS menu |
| Id | `--app-id` | | | derived from the name: `dev.froglight.` and the name in lower case, each run of other characters as one `-` ("Lily Identity" → `dev.froglight.lily-identity`) |
| Icon | each `--icon` | | its `icons` | none: the platform's default |

- **Names** are cut to 64 characters and stripped of controls, as titles are.
- **Ids** are 1 to 128 letters, digits, `.`, `_` or `-`, not starting or ending with `.`. FrogLight refuses any other
  `--app-id` at start.
- **The window's title** is not part of this: an app window's title follows `document.title`, else the manifest's
  name ("The desktop around the window" above). The window is made with that title: the page's `<title>` is read as
  the page is opened, before any script runs, so the window is never titled "FrogLight — <folder>" first. Without a
  manifest it is made with `--app-name`. On Windows, as on macOS, it comes on screen once its first frame is in it:
  no empty frame, and no system title bar before the page's own. To see it:

  ```powershell
  # Every title the window shows as it starts, hidden or on screen, with the time; exit code 1 if FrogLight's own showed.
  $env:FROG_ENGINE = '<folder>\Engine.dll'
  .\scripts\froglight-window-titles.ps1 -FrogLight <folder>\froglight.exe --site <site> --page <page>.html --app
  #    181 ms  hidden     "Scalpel"
  #    304 ms  on screen  "Scalpel"
  ```

**The manifest's icons**: the W3C Web App Manifest's `icons`. FrogLight takes an entry that is:
- for any purpose (`purpose` absent or containing `any`: a `maskable` or `monochrome` icon is drawn for a mask);
- a PNG (`type` `image/png`, or no type and a `.png` file);
- a file of the site. `src` is relative to the manifest's folder, or to the site's root when it starts with `/`.
  A web address, a `data:` URL, a share and anything outside the site are not read.

At most 32 entries are read.

**Each image** is checked before it is decoded:
- a regular file of at most 4 MB;
- a PNG signature;
- a header that says at most 1024 pixels a side.

The system's decoder then decodes it (WIC on Windows, ImageIO on macOS: `lilyframe-host`'s `decode`). An image that
fails is skipped with a line on stderr, and the others are kept: one image per size, at most 32 sizes.

**What each platform does with them:**
- **macOS:** the name goes to the menu bar's application menu ("About / Hide / Quit Lily Identity") and to
  LaunchServices. A `.app` whose Info.plist names itself keeps that name. The icon becomes the Dock's.
  - The Dock's *tooltip* is the executable's file name ("froglight") for a FrogLight run from a folder, and the
    bundle's name for a `.app`. macOS offers no way to change it at run time.
- **Windows:** the id becomes the AppUserModelID the task bar groups by. The icon goes to the window: its title bar,
  task bar button and Alt-Tab.
- **Linux X11:** the id becomes `WM_CLASS`; the icon would go to `_NET_WM_ICON`.
- **Linux Wayland:** the id becomes `app_id`. The compositor takes the icon only from the `<app_id>.desktop` entry.
- **Linux, both:** **FrogLight shows no icon yet**, because `lilyframe-host` has no image decoder there. Each `--icon`
  says so on stderr. The name and the id work.

**An older engine** without those exports opens the window as before: no name, no id, no icon. FrogLight says so on
its start line:

```text
froglight: app Lily Identity (dev.froglight.lily-identity); name taken; icon 8 image(s), the application's (the Dock)
```

**What was checked** (macOS 27, 2026-11-30):
- **By eye**, the sample run from a bare `.app`:
  - the menu bar reading "Lily Identity", with its items;
  - the lily in the Dock;
  - the title counting seconds.
- **From its output**, the options over the manifest, run from a folder: `--app-name "Frog Override"` reached
  LaunchServices (`lsappinfo`), two `--icon`s went to the Dock, and a missing file was skipped.
- **Headless:** `froglight`'s `identity` tests and `lilyframe-host`'s `app_window` tests cover:
  - image selection and packing;
  - PNG checks;
  - ids;
  - the order of the sources;
  - an engine without the exports;
  - the manifest's icons and which files are the site's.
- **Not run:** Windows, X11 and Wayland.

## Measured (this machine: Windows 11, RX 7800 XT, 2026-11-23)

### Pixels against the C# host (LilyFrameDesktop, same commits)

The C# host was captured hidden, with `FROG_WINDOW_HIDDEN_ON_CREATE=1`. Both ran at 1000×1000, FrogLight on
Direct3D 11 and the C# host on OpenGL.

- **The seven sites at rest** (states, borders, tables, forms, html5-test-page, agency, bootstrap-cheatsheet): 100.00 %
  identical pixels.
- **22 interaction cases**:
  - 20 at 100.00 % identical: hovering a link, a button and agency's navigation; pressing a button; Tab 3 and 8 times;
    Tab then Enter; scrolling to 1000, 2000, 3000 and 5000 px; three wheel notches (animated); Page Down then Down; End;
    clicking an `#id` link; clicking a field then typing; selecting all; selecting a word; selecting by dragging; the
    window widened to 1300 px across a media query.
  - 2 below: agency at 700×900 (99.76 %), because of `vh` units shown at the compiled height; and the cheatsheet at
    700×900 (100 % at a sampled width, 98.5 % at 705 px between two samples).
- **Against Edge 158**: FrogLight gives exactly the same figures as the C# host. For example agency at the top: 60.88 %
  identical, 95.48 % within 8; the cheatsheet at the top: 97.36 %. The remaining difference is the core's and the
  compiler's, not the host's.

### Memory

Measured on a hidden window, in the real loop, at rest after the trim (`--hidden --exit-after 5`):

| Page | Direct3D 11 + profile: working set / private | OpenGL: working set / private |
|---|---|---|
| states | 5.6 / 37.8 MB | 5.6 / 230 MB |
| agency | 11.9 / 119 MB | 12.0 / 276 MB |
| bootstrap-cheatsheet | 28.3 / 86.8 MB | 27.1 / 254 MB |

For comparison, the C# host after its trim was at 19.8 MB working set and 301 MB private on agency (OpenGL), and
41 MB working set on the cheatsheet (Direct3D 11, from the D3D session).

After the next round (lf-ui-d3d 49c0d0b with its LeanDriver option), private MB at rest, before → after:

| Page | Before | After | With `--images displayed` |
|---|---|---|---|
| states | 33.6 | 33.3 | — |
| agency | 86.3 | 77.2 | 59.6 |
| cheatsheet | 88.5 | 80.6 | — |

The gains came from two changes:

- Images are read again from the bundle file when first shown, instead of being kept packed in memory.
- The CPU copy of the vertices and the draw list are given back at rest.

`--images displayed` keeps agency's pixels 99.88 % within 8 of the C# host's, but takes it a little further from Edge
(58.4 % identical against 60.9 %).

The target is 20 to 25 MB. FrogLight is under it in working set on small pages, and not yet in private bytes. Where
the private bytes go (`FROGLIGHT_TRACE_MEMORY=1`, `examples/memory_probe`):

- **Direct3D 11**: about 27 MB for the device and the swap chain.
- **The engine's fonts**: several MB for each face and size `font_load` opens, 27 of them on the cheatsheet.
- **Images**: agency uploads 26.8 MB of RGBA.
- **The core document**: about 16 MB for the cheatsheet's 2,439 nodes, about 6.8 KB a node, whatever the reserve
  passed to `lf_ui_document_create` (the core's own structures).
- **FrogLight's own page**: 7 MB for the cheatsheet, down from 13 MB.

Two traps found along the way:

- A frame that is never presented leaves the vertex buffer's renames queued: 4.5 MB of private bytes a frame on
  Direct3D 11. Captures therefore present every frame too.
- Building each font from the C# host's ~250 common characters multiplies the kerning pairs; FrogLight uses printable
  ASCII plus the page's own characters, which measures nothing differently.

**Layer targets.** Each layer of the display list (its items between a `LayerBegin` and its `LayerEnd`) is drawn
into a render target, then laid down with its opacity, filter or blend. A target remembers the spans of items it is in use for in the frame (a layer's from its
`LayerBegin` to its `LayerEnd`, a backdrop's at its own item, the root's the whole frame), and a layer whose span does
not meet them takes it again: siblings share, a layer inside another never does (`LayerTarget::pick` in
`renderer.rs`). Before, every layer took a target of its own: VsCompiled's workbench held ten of 1888 x 1506 each
frame, 114 MB of GPU memory, where three are ever in use at once. Targets are taken once a frame's layers are all
planned, the largest first, and a target the frame took already is shared before another is kept busy
(`Renderer::take_targets`): those no frame takes go after 120 frames, or as soon as frames are rare. A mask layer's
target holds only where its mask and what it masks meet (see *Layer targets at rest* under "Drawing and memory"). VsCompiled web's memory
as a whole is in [vscompiled-web-memory.md](vscompiled-web-memory.md). Scalpel's window (its 50 MB budget, what
Direct3D 11 costs against the CPU renderer, the inspector's frame loop) is in [scalpel-memory.md](scalpel-memory.md).

### Scrolling and resizing big pages (the user's target: 30-40 MB)

Task Manager's Memory column (the private working set), its peak over 100 frames of `--bench` in a hidden 1100x720
window (Direct3D 11 and the memory profile, lf-ui-d3d 0704e71): without the at-rest trim, before → after this round;
then from rest after the trim, as a page opened a few seconds ago is (what the frames touch again).

| Page | Scrolling, bundle | Scrolling, `--site` | Resizing, bundle | Resizing, `--site` |
|---|---|---|---|---|
| big-wikipedia-earth (26,913 nodes) | 183 → 149; 35 from rest | 321 → 213; 103 | 226 → 192; 156 | 363 → 261; 204 |
| big-bootstrap-docs-navbar (14,833) | 114 → 92; 20 | 206 → 138; 29 | 112 → 91; 57 | 252 → 175; 160 |
| bootstrap-cheatsheet (2,343, scripts) | 50 → 48; 6 | 79 → 72; 9 | 76 → 60; 32 | 107 → 83; 60 |

What was FrogLight's own, and was cut:

- **The host's page**: one copy of each distinct style (`SharedStyle`, interned as the bundle is read: big-wikipedia-earth
  has a few hundred), the rare members boxed (a node 1,384 → 432 bytes): big-wikipedia-earth's page 43.5 → 13.6 MB.
  The document's build buffers are given back after the build.
- **The JS world**: none for a page that cannot run a script until its user acts on it (QuickJS and the DOM in it: 3 MB on an empty page).
- **The compilation kept for a `--site` page's states** (the compiler, `lily/compiler-rs` PORT.md): a compiler node
  2,528 → 536 bytes, styles interned, no room kept that it does not use: about 100 → 40 MB on big-wikipedia-earth.
- **The engine's faces**: given back when the display list no longer draws with them (`Host::fonts_in_use`,
  `font_unload`); a window resized through font sizes in vw loaded one per width (bootstrap-cheatsheet 410 → 11).

What remains is mostly not FrogLight's (counted with a counting allocator in a probe of the same crates):

- **The core document**: about 51 MB on big-wikipedia-earth once laid out since document ABI 33 (`lily/moss-on-core`
  307c6ae: one copy of its slots and styles, an undo journal, the memory session's style table; 95 MB at ABI 26), and
  up to 36 MB more while resizing (the layouts it reserves ahead, touched one after the other). With it, scrolling
  big-wikipedia-earth without the at-rest trim went 149 → 100 MB as a bundle and 209 → 168 MB with `--site`, resizing
  it from rest 155 → 104 and 204 → 138 MB.
- **The engine, Direct3D 11 and the driver**: 19 MB on an empty page (a window and a swap chain alone take 8 MB).
- **The JS world of a page with scripts**: 7 MB on the cheatsheet (QuickJS running bootstrap.bundle.min.js).
- **A `--site` page's states at work**: a hover restyles through the kept compilation (40 MB on big-wikipedia-earth)
  and lays the page out again: from rest, scrolling it touches 103 MB against 35 for its bundle (that bundle has no
  states). Precompiling the states' effects would let the compilation go, as the C# host plans.
- **FrogLight's page**: 13.6 MB on big-wikipedia-earth, 5 MB on the cheatsheet; the display list and scene read from
  the core 5 MB.

### Scripts against Edge 158

The page is `conformance-data/sites/js-countup`, written for this: it counts up to 12,345 with
`requestAnimationFrame` and eases out like countup.js, and has a click counter. Edge was driven over DevTools in real
time, at 1000×800:

- **End state**: 98.97 % identical pixels, 99.50 % within 8 (98.43 % with `--scripts off`).
- **After two clicks**: 98.99 %.

The difference left is the text's rasterization.

### Speed

- A bundle opens in 0.2 to 0.35 s.
- A frame takes 0.2 ms (states) to 4 ms (cheatsheet, 8,078 quads).
- At rest, two frames a second are drawn and the CPU otherwise sleeps.

### Start-up (Scalpel v4, Ryzen 7 5700X3D, RX 7800 XT, Direct3D 11, 2026-12-17)

`FROGLIGHT_TRACE_START=1` prints when each start-up stage was reached, counted from the process's creation by the
system; `FROGLIGHT_TRACE_TIMES=1` prints each frame's phases. `scripts/froglight-start-times.mjs` starts one command
several times with both and prints the table by phase:

```powershell
$env:FROG_ENGINE = '<folder>\Engine.dll'
# Five starts as the user's (the start-up snapshot of the start before is shown first):
node scripts/froglight-start-times.mjs --froglight <folder>\froglight.exe --runs 5 --seconds 4 -- --site C:\lf-build\scalpel-v4-run\dist.screens --page scalpel.html --app --grant froglet-native,system --size 1180x820
# Five starts each with an empty cache (no snapshot: what a first start shows):
node scripts/froglight-start-times.mjs --froglight <folder>\froglight.exe --runs 5 --seconds 4 --fresh-cache -- --site C:\lf-build\scalpel-v4-run\dist.screens --page scalpel.html --app --grant froglet-native,system --size 1180x820
```

Medians of five starts, in milliseconds; "before" is c6be8adb, "after" has the counters' warm-up below:

| Phase | With the snapshot, before | after | No snapshot, before | after | Driver's shaders not cached (one start) |
|---|---:|---:|---:|---:|---:|
| Process to `main` | 15 | 13 | 13 | 13 | 23 |
| Engine library and start, the page compiled beside | 48 | 53 | 55 | 50 | 101 |
| Window and graphics device | 142 | 120 | 157 | 135 | 136 |
| First layout | 136 | 146 | 12 | 4 | 19 |
| First frame drawn and presented | 2 | 2 | 1 | 1 | **1299** |
| **First frame on screen** | 367 | 342 | 241 | 202 | **1582** |
| Longest frame after it (the page's first read of the machine) | 640 | 264 | 702 | 382 | 1290 |
| **Last frame over 50 ms done** | 1131 | 683 | 1063 | 749 | **3034** |

- **A start is slow when the graphics driver has no compiled shaders for this executable.** AMD's cache
  (`%LOCALAPPDATA%\AMD\DxCache`) is one file per executable name and driver: the same `froglight.exe` copied as
  `froglight-renamed.exe` drew its first frame in 1299 ms instead of 1 ms and its first text in 640 ms instead of 2,
  once, and a new cache file appeared; a CPU profile (`FROG_CPU_PROFILE=0`) has 56 % of the main thread's samples in
  the driver's shader compiler, under the engine's first draws. Every start after it is a normal one. It comes back
  whenever the driver changes its cache's key (on this machine: 11-10, 11-24 and 12-17, the last one a driver
  reinstalled that morning) and for a FrogLight shipped under a new name. The window is not on screen before that
  first frame: nothing is seen for those two seconds, where an empty window was. The cure is the engine's (its
  shaders compiled before the first frame needs them, or smaller ones): not done.
- **A new copy of the files** costs 40 to 200 ms once (the engine library read and checked by the system).
- **A build running beside** (cargo on four cores) adds 100 to 150 ms to the first frame, not seconds.
- **The window and its graphics device** are the longest fixed phase of an ordinary start: 110 to 170 ms.
- **std.system's counters**: the first PDH counter of a process costs 340 ms (530 to 670 ms in a process that loaded
  nothing). It was paid by Scalpel's first read, on the thread that draws; it is paid from the grant on a thread of
  its own (`process_windows::warm`), and the page's first long frame went from 640 to 264 ms.

### Tests

`cargo test` in `native/lilyframe-host` runs 23 tests:

- **Unit tests**: inflate, styles, TrueType against Arial, the scroll curves, the polygon raster, fields, shades,
  image placement, bytecode envelopes.
- **End-to-end tests** (`tests/end_to_end.rs`, no window): a bundle written in Rust is opened, laid out and drawn;
  they cover a precomputed hover, the wheel and keys, selection and copy, the C ABI, a refused file, bytecode carried
  with a tampered envelope dropped, and scripts' mutations through a fake world (a text in place, what needs the
  compiler counted).
- **Through the built froglight** (`native/froglight/tests`, a hidden window and scripted input; they need the bridge
  in `FROG_JSBRIDGE` and the engine in `FROG_ENGINE`, and say so and pass without them): `page_zoom.rs` (the zoom keys
  with a field focused, the pinch's wheel kept or taken, `--pinch-zoom off`), `dialogs.rs` (a dialog on the user's
  gesture only, one a gesture, the chosen file the page's, a cancelled one, a folder chosen kept for the app's next
  start and no other app's), `user_agent.rs` (`--user-agent` is the page's `navigator.userAgent` and `appVersion`,
  trimmed; blank or absent, the bridge's own), `failed_page.rs` (a panic at each stage of a page's work: the program
  goes on, its report written, "A page that fails").
- **A real window's titles** (`native/froglight/tests/window_title.rs`, Windows, the engine in `FROG_ENGINE`): an
  app's window is watched from its process's start to its end, and the only title it has on screen is its page's
  `<title>`, else its manifest's name, else `--app-name`; it is shown at its first frame.
- **Cursors**: `tests/cursor_updates.rs` (a hover rule's cursor over a box and its text, with and without another
  move; a script's inline style, class, stylesheet and click handler; `pointer-events` given back; an iframe's hover
  rule and its script's cursor), `tests/data_iframes.rs` (a `data:` iframe percent-encoded and in base64, its cursor
  and its opaque origin), the compiler's `tests/cursor_states.rs` (a state's cursor on its element's texts) and
  froglight's `cursor_tests` (`cursor: none` hides the pointer).

## Not yet (FrogLight debt)

- **Video**: the pointer and keys on its controls, their fading, the menu, full screen; one D3D11 device and a
  Media Foundation thread of their own for all videos (each has its own device, made on the window's thread); the
  streams' codecs checked before playing (H.264, VP9, AV1; AAC, Opus), and decoding out of the process; a video from the
  network through the host's network layer (`SetSourceFromByteStream`).
- **Smaller C# features**: middle-click autoscroll, cursor `url()` images (the keyword shows instead,
  as Chromium's until the image loads; the image needs the host's raster decoder, its hotspot and its scale, through
  the engine's `frog_cursor_from_rgba`, and the core drops the image's id today).
- **An iframe's page hears no wheel**: its scripts get no `wheel` event (its view scrolls it, or the page around it).
- **A `data:` iframe that is not HTML** (an image, a text): Chromium shows it as a document, here it shows nothing.
- **Work still done by the build tool**: decoding raster images (PNG and JPEG): a page compiled in the process shows
  its SVG images (`svg::render`) but none of its raster ones yet.
- **Viewport units on resize** (a bundle's page): lengths in `vh` stay at the compiled height; `vw` is sampled every
  10 px. A page compiled in the process follows the window exactly.
- **State changes the C# host also cannot apply**: a state that adds or removes boxes (a `::before` it gives content).
- **Scripts while the window is dragged**: their timers wait for the drag to end (the frame drawn meanwhile is the
  page's, not the scripts').
- **Script changes in a bundle's page**: structural changes and restyling need the compiler; with `--site` the page is
  compiled again at each such change (the whole page: fast for small pages, not incremental yet).
- **Inside a box that scrolls**: what the pointer is over is found in the scene, where the box's content stays as laid
  out (hovers and clicks inside a scrolled box land where it was; the C# host the same); an auto box's bar has no
  gutter (the core's layout); a page compiled again starts its boxes at the top.
- **The C# host's drawing since lf-lily-desktop-host 534fa760**: border corners and dashes as Chromium draws them,
  select menus, iframes (rectangles now snap half up, as its SnapToPixels): 99.85-100 % against LilyFrameDesktop at
  6768379a (same Engine.dll), what is left in dashed and dotted borders and field corners.
- **Platform and modules**: the accessibility tree is not yet handed to the system; only Windows has been run (the engine loader and `sys` are Windows-only).
- **Core ABIs**: FrogLight is on document ABI 37 (`lily/css-transforms` f7e5e0e, the Rust compiler at the C# host's
  0693f6fb; replaced elements sent as replaced, ABI 35; direction, size containment, sticky, last baseline, subgrids, line clamping, flex-wrap balance since 33,
  justify-self baseline at 36, transforms at 37; the fonts' removal of 34 not used yet) but still scrolls the page and
  places `position: fixed` and `position: sticky` itself, as the C# host does (a sticky box not inside another scroll
  container, with what is under it, held by its top or bottom inset inside the window without leaving its parent's
  content box; drawn and hit there first; the C# host's b9d492c7); ABI 18 (`lf_ui_document_set_scroll`) and 19 would
  move them into the core.

## Trust: refused by default, granted explicitly

A page is content. Opening a folder (`--site`), a bundle, or a page someone else made must never run a program of
theirs, nor read or change the user's files: before the security audit of 2026-11-25 it did (any `--site` had the whole
disk and could start any program, its iframes and workers too, a manifest beside it chose the native library FrogLight
loaded, its bytecode was run unchecked, it read the clipboard and opened the system's browser unasked).

- **Capabilities** (lilyframe-host `grants.rs`, the JS bridge's `caps.rs`), all refused by default:

  | Capability | What it grants |
  |---|---|
  | `fs` | `lilyframe.fs` and `fetch` of `file:` addresses, in the folders granted only: `..`, links, junctions and short names resolved, compared by component; never a share or a device path (no `stat` reaches the network) |
  | `fs-read` | the same, read only (`--grant fs-read=<folder>[;<folder>…]`): an application's own code (VsCompiled's site) |
  | `pty` | `lilyframe.pty`: programs on pseudo-terminals, the process's environment |
  | `node` | `lilyframe.node`: Node programs (an application's back-end) on isolates of the JS bridge in this process, talked to by stdin, stdout, stderr and messages (docs/node-isolate.md); they do what the user can, as `pty`'s programs |
  | `clipboard-read` | a script reads the clipboard during the user's gesture (the user's own Ctrl+V needs nothing) |
  | `clipboard-write` | a script writes it during the user's gesture (the user's own Ctrl+C needs nothing) |
  | `trusted-bytecode` | the content's QuickJS bytecode (a bundle's, the site's `.lily/bytecode`) is run; without it the sources are compiled. The bridge's own sealed code cache is unaffected |
  | `open-external` | `location` and `window.open` hand a web or mail address to the system without a gesture (with a gesture none is needed; only http, https and mailto ever) |
  | `net` | the bridge's own network (above) |

- **Granted by the host only**, on a decision of the user's: `--grant` on the command line (an application's launcher
  passes it), or the `capability` lines of the `froglet.fletproj` of the project named by `--project`, once the user
  approved them in a dialog at the application's first start (kept in `%LOCALAPPDATA%\LilyFrame\approvals.txt` for that
  folder and that exact request; a capture or a hidden run cannot ask and grants nothing). A manifest found beside the
  content or above it is not read at all: neither its modules nor its capabilities.
- **No inheritance**: an iframe's page (srcdoc, a file of the site, `sandbox` or not) is granted nothing, and is out of the
  world of a page that has a power (`Grants::powers`: any but the network and the scripts' memory); a `sandbox`
  without `allow-scripts` runs no script; a bundle's own `site` is not taken (its iframes read the bundle's folder).
- **Native libraries** (the JS bridge, the web view) come from beside froglight.exe, `FROG_JSBRIDGE` / `FROG_WEBVIEW`,
  or the packages of the `--project` named, whose `native` lines must name a file inside the package (no absolute
  path, `..`, share or junction leading out).
- **Checked twice**: lilyframe-host answers each host operation by the world's grants (whatever the page's scripts did to
  the bridge), and the bridge refuses the same operations natively for a world, an iframe's realm or a worker without
  the capability, its error naming it.
- **One rule of confinement** (lilyframe-compiler `site.rs`: `lexically_within`, `within_root`, `confine`), for the
  site's own addresses (compiled images, fonts, iframes; `script.load`, `fetch`) and the granted folders: by component
  (`site-secret` is not `site`), links, junctions and short names resolved; a link of the site leading out of it is
  followed only into a granted folder (VsCompiled's site, whose `extensions` is a junction: its launcher grants it).
  LilyFrame's own folders (`%LOCALAPPDATA%\LilyFrame`: the code cache and its key, the start-up snapshots, the user's
  approvals and the folders they chose in the dialogs) are in no grant, even a grant of a folder around them.
- **Nothing that runs at the next start is changed** through `fs`, whatever the grant (`files::loaded_as_code`): the
  site's own folder (the application's code), FrogLight's folder and those of `FROG_JSBRIDGE` / `FROG_WEBVIEW`, a
  project's `.frog` packages and its `froglet.fletproj`, any native library (`.dll`, `.so`, `.dylib`); nor an `fs-read`
  folder. They are read.
- **The page's own powers**: the host's entry points (`__lily_load`, `__lily_event`...) are not the page's to call; a
  worker runs in a realm of its own (its own DOM and copy of the bridge's script), messages and ports carried natively.
  `lilyframe` is handed once a document: the first script that reads it takes it and the global is gone (a script
  injected later, a timer's string, a same-origin frame find none); one nobody took is gone once the document has
  loaded. An application takes it in its first script and keeps it to itself. What its calls send the host (files,
  programs, keys typed into a shell) is written by the bridge from primitives, with JSON's and the strings' functions
  as they were when the DOM started, the options read as their own members: a script that replaces `JSON.stringify`,
  `Array.from`, `String`, an iterator or puts a `toJSON` or an `env` on `Object.prototype` changes nothing the host
  receives (the arguments are strings, numbers or booleans; anything else is refused). The clipboard's text and the
  addresses opened are written the same way.
- **Which realm asks**: the bridge tells the host (`lfjs_calling_realm`: the page's, an iframe's realm, a worker's) and
  the host serves another realm than the page's nothing it was granted: a worker's `fetch` or `importScripts` of a
  granted folder's file is not found, its site's files are (lilyframe-host's `with_calling_realm`). A bridge without
  `lfjs_calling_realm` (an older one) is served no grant at all.
- **A bundle chooses no file off this machine and no root**: its `meta["site"]` is not one, a font it names on a share
  is not read.
- **VsCompiled**: its launchers (VsCompiled's `lilyframe/launch.ps1` on Windows, `lilyframe/launch.sh` on macOS and
  Linux) pass `--app --grant fs-read=<site>;<site>/extensions;<site>/node_modules,fs=<folder>;~/.vscompiled,pty,
  clipboard-read,clipboard-write --folder-access user` (`-Access limited` / `--access limited` for the opened folder
  and what the user picks);
  VS Code's Workspace Trust decides whether the folder's settings choose the terminal's program, a program that is not
  one of the shells found here starts once the user lets it, and an extension writes no setting that chooses one.
- **Tests start no program**: lilyframe-host's `tests/trust.rs` notes the programs asked (`pty::record_spawns`).

## Shared launchers on Windows x64

From the project directory, build a new launcher and its page together.

```bat
set "SDK=C:\FrogLight\sdk"
"%SDK%\froglight.exe" --site dist --app --shared --auto --build Hello.exe
"%SDK%\froglight.exe" --check-shared Hello.lfb
set "FROGLIGHT_RUNTIME_HOME=%SDK%"
Hello.exe
```

Ship `Hello.exe` and `Hello.lfb` together. Keep their base names identical.
`--auto` selects Lite for eligible static pages. Omit it for Full, or use
`--lite` to require Lite. A bare `--build Hello.lfb` creates no launcher.

The Windows 10/11 x64 launcher uses the system UCRT and a statically linked
compiler runtime. It reads the profile, JavaScript requirement and minimum version
from PE resource 417. Lite needs `froglight-lite.exe`. Full needs
`froglight.exe` and `Engine.dll`, plus `lilyframe_jsbridge.dll` for JavaScript
or frames. The launcher checks file sizes and SHA-256 hashes against its
embedded catalog, then runs the selected runtime's `--check-shared` before
opening the page. A failed page check stops the launch.

`FROGLIGHT_RUNTIME_HOME` selects one absolute runtime directory. With it
unset, the launcher searches `FrogLight\runtimes\<version>\win-x64` under
`%LOCALAPPDATA%` and `%ProgramFiles%`. Users can choose a local executable
or approve installation of missing components under `%LOCALAPPDATA%`.
For offline installation, set `FROGLIGHT_PACKAGE_HOME` to the absolute
local SDK directory. The proposed `froglet.run/download/runtime` page and
`/download/runtime/<version>/win-x64/<file>` endpoints are unpublished.

**Building a release.** This development kit is unsigned. For distribution,
sign the four runtime binaries first. Put their final bytes and an ASCII
`runtime.version` file (for example `0.1.0`) in the SDK directory. From the
shared host source directory, use an x64 MSVC developer prompt with Node.js.

```bat
set "SDK=C:\FrogLight\sdk"
call build.cmd "%SDK%" "%SDK%\host-build"
copy "%SDK%\host-build\froglight-launcher.exe" "%SDK%\"
```

Rebuild the template whenever a runtime binary changes. Each catalog pins
one release. `--min-runtime X.Y.Z` defaults to the SDK version and cannot
authorize a newer release by itself. Generate the application pair, then sign
the final `.exe` after FrogLight writes its resource. That signature does
not cover the sibling `.lfb`. Distribute both files through a trusted channel.

Run `python tests/packages.py "%SDK%"` from `native/froglight`. In an x64 MSVC
prompt, `install-tests\run.cmd "%SDK%" "%SDK%\host-build"` checks the installer
against the generated catalog in temporary folders. It blocks network access
in the test build and exercises failed verification and partial publication.
